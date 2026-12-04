use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dbx_core::connection::AppState;
use dbx_core::db::mongo_driver::{MongoDocumentResult, MongoIndexSpec};
use dbx_core::db::redis_driver::{
    RedisCommandResult, RedisDatabaseInfo, RedisScanResult, RedisValue,
};
use dbx_core::document_ops::{CollectionInfo, ElasticsearchIndexMetadataKind};
use dbx_core::models::connection::{
    ConnectionConfig, DatabaseType, SshTunnelConfig, TransportLayerConfig,
};
use dbx_core::persistence::history::{
    HistoryEntry, load_history_entries, save_history_entry,
};
use dbx_core::persistence::saved_sql::{SavedSqlFile, SavedSqlLibrary};
use dbx_core::persistence::secret_codec::SecretKeyPolicy;
use dbx_core::query::{QueryExecutionMode, QueryExecutionOptions};
use dbx_core::sql_dialect::dialect_loader::register_core_dialects;
use dbx_core::storage::{
    AppAppearanceSettings, AppAppearanceSettingsPatch, DesktopSettings, Storage,
};
use dbx_gpui_ui::SqlDialect;
use dbx_types::types::{
    ColumnInfo, ConstraintInfo, DatabaseInfo, ExtensionInfo, ForeignKeyInfo, FunctionInfo,
    IndexInfo, ObjectSourceKind, QueryResult, SequenceInfo, TableInfo, TriggerInfo,
};
use gpui::Global;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::structure_view::TableStructureSnapshot;

/// Global bridge exposing DBX's pure-Rust `AppState` inside GPUI without any IPC layer.
pub struct DbxCoreGlobal {
    pub state: Arc<AppState>,
    pub data_dir: PathBuf,
}

impl Global for DbxCoreGlobal {}

/// User-defined or customizable SQL snippet entry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SqlSnippet {
    pub id: String,
    pub label: String,
    pub trigger: String,
    pub body: String,
    #[serde(default)]
    pub description: String,
}

/// GPUI-specific workspace preferences persisted alongside `dbx.db` in `data_dir/gpui_prefs.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuiWorkspacePrefs {
    pub floating_panels: bool,
    pub default_max_rows: usize,
    /// V1 `editorSettings.pageSize`: rows per result page.
    pub result_page_size: usize,
    pub show_welcome_on_start: bool,
    pub welcome_page_mode: String, // "workspace" | "intro"
    pub accent_palette: String,
    pub ui_palette: String,        // one of 14 v1 palettes ("cobalt", "pearl", "vscode", ...)
    pub editor_theme: String,      // one of 20 v1 editor themes ("auto", "github-light", ...)
    pub layout_mode: String,       // "classic" | "separated"
    pub corner_style: String,      // "none" | "small" | "large"
    pub language: String,
    pub ui_scale_pct: u16,
    pub editor_font_family: String,
    pub editor_font_size: u16,
    pub editor_tab_size: u8,
    pub show_line_numbers: bool,
    pub word_wrap: bool,
    pub autocomplete_enabled: bool,
    pub execute_at_cursor_default: bool,
    pub auto_commit: bool,
    pub sql_uppercase_keywords: bool,
    /// V1 `showInsertValueHints` / `sqlSemanticDiagnosticsMode` toolbar toggles.
    pub v1_insert_value_hints: bool,
    pub v1_semantic_diagnostics: bool,
    pub sql_indent_spaces: u8,
    pub double_click_opens_table: bool,
    #[serde(default = "default_sidebar_activation")]
    pub sidebar_activation: String, // "single" (V1 default) | "double"
    pub sidebar_hover_reveal: bool,
    pub cell_color_coding: bool,
    pub block_dangerous_redis_commands: bool,
    pub null_display_text: String,
    pub mounted_sql_dir: Option<String>,
    pub shortcut_overrides: HashMap<String, String>,
    pub custom_snippets: Vec<SqlSnippet>,
}

impl Default for GpuiWorkspacePrefs {
    fn default() -> Self {
        Self {
            floating_panels: false,
            default_max_rows: 1000,
            result_page_size: 100,
            show_welcome_on_start: true,
            welcome_page_mode: "workspace".to_string(),
            accent_palette: "blue".to_string(),
            ui_palette: "pearl".to_string(),
            editor_theme: "auto".to_string(),
            layout_mode: "classic".to_string(),
            corner_style: "small".to_string(),
            language: "English".to_string(),
            ui_scale_pct: 100,
            editor_font_family: "Menlo".to_string(),
            editor_font_size: 13,
            editor_tab_size: 2,
            show_line_numbers: true,
            word_wrap: false,
            autocomplete_enabled: true,
            execute_at_cursor_default: true,
            auto_commit: true,
            sql_uppercase_keywords: true,
            v1_insert_value_hints: true,
            v1_semantic_diagnostics: false,
            sql_indent_spaces: 2,
            double_click_opens_table: false,
            sidebar_activation: "single".to_string(),
            sidebar_hover_reveal: true,
            cell_color_coding: true,
            block_dangerous_redis_commands: true,
            null_display_text: "NULL".to_string(),
            mounted_sql_dir: None,
            shortcut_overrides: HashMap::new(),
            custom_snippets: Vec::new(),
        }
    }
}

fn default_sidebar_activation() -> String {
    "single".to_string()
}

/// Sidebar connection group (folder) persisted in `data_dir/connection_groups.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectionGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub connection_ids: Vec<String>,
    #[serde(default)]
    pub expanded: bool,
}

pub fn load_connection_groups(data_dir: &Path) -> Vec<ConnectionGroup> {
    let path = data_dir.join("connection_groups.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<ConnectionGroup>>(&s).ok())
        .unwrap_or_default()
}

/// Load sidebar groups from DBX v1's shared `sidebar_layout` table in `dbx.db`,
/// falling back to `connection_groups.json` if no layout exists yet.
pub async fn load_connection_groups_from_storage(
    state: &Arc<AppState>,
    data_dir: &Path,
) -> Vec<ConnectionGroup> {
    if let Ok(Some(layout)) = state.storage.load_sidebar_layout().await {
        let mut group_meta: HashMap<String, (String, bool, Option<String>)> = HashMap::new();
        if let Some(arr) = layout.get("groups").and_then(|v| v.as_array()) {
            for g in arr {
                let Some(id) = g.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let name = g
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Group")
                    .to_string();
                let collapsed = g
                    .get("collapsed")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let color = g.get("color").and_then(|v| v.as_str()).map(str::to_string);
                group_meta.insert(id.to_string(), (name, !collapsed, color));
            }
        }
        let mut children_by_group: HashMap<String, Vec<String>> = HashMap::new();
        let mut ordered_group_ids: Vec<String> = Vec::new();
        if let Some(order) = layout.get("order").and_then(|v| v.as_array()) {
            for node in order {
                if node.get("type").and_then(|v| v.as_str()) == Some("group") {
                    if let Some(gid) = node.get("id").and_then(|v| v.as_str()) {
                        ordered_group_ids.push(gid.to_string());
                        let mut cids = Vec::new();
                        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
                            for ch in children {
                                if ch.get("type").and_then(|v| v.as_str()) == Some("connection") {
                                    if let Some(cid) = ch.get("id").and_then(|v| v.as_str()) {
                                        cids.push(cid.to_string());
                                    }
                                }
                            }
                        }
                        children_by_group.insert(gid.to_string(), cids);
                    }
                }
            }
        }
        for gid in group_meta.keys() {
            if !ordered_group_ids.contains(gid) {
                ordered_group_ids.push(gid.clone());
            }
        }
        let groups: Vec<ConnectionGroup> = ordered_group_ids
            .into_iter()
            .filter_map(|gid| {
                let (name, expanded, color) = group_meta.remove(&gid)?;
                Some(ConnectionGroup {
                    connection_ids: children_by_group.remove(&gid).unwrap_or_default(),
                    id: gid,
                    name,
                    color,
                    expanded,
                })
            })
            .collect();
        if !groups.is_empty() {
            return groups;
        }
    }
    load_connection_groups(data_dir)
}

pub fn save_connection_groups(
    data_dir: &Path,
    groups: &[ConnectionGroup],
) -> Result<(), String> {
    let path = data_dir.join("connection_groups.json");
    let raw = serde_json::to_string_pretty(groups).map_err(|e| e.to_string())?;
    std::fs::write(&path, raw).map_err(|e| e.to_string())
}

/// Persist sidebar groups into DBX v1's `sidebar_layout` table in `dbx.db` as well as `connection_groups.json`.
pub async fn save_connection_groups_to_storage(
    state: &Arc<AppState>,
    data_dir: &Path,
    groups: &[ConnectionGroup],
    all_connection_ids: &[String],
) {
    let _ = save_connection_groups(data_dir, groups);
    let mut assigned = std::collections::HashSet::new();
    let groups_json: Vec<serde_json::Value> = groups
        .iter()
        .map(|g| {
            serde_json::json!({
                "id": g.id,
                "name": g.name,
                "collapsed": !g.expanded,
                "color": g.color,
            })
        })
        .collect();
    let mut order_json: Vec<serde_json::Value> = groups
        .iter()
        .map(|g| {
            let children: Vec<serde_json::Value> = g
                .connection_ids
                .iter()
                .map(|cid| {
                    assigned.insert(cid.clone());
                    serde_json::json!({ "type": "connection", "id": cid })
                })
                .collect();
            serde_json::json!({
                "type": "group",
                "id": g.id,
                "children": children,
            })
        })
        .collect();
    for cid in all_connection_ids {
        if !assigned.contains(cid) {
            order_json.push(serde_json::json!({ "type": "connection", "id": cid }));
        }
    }
    let payload = serde_json::json!({
        "groups": groups_json,
        "order": order_json,
    });
    let _ = state.storage.save_sidebar_layout(&payload).await;
}

// ───────────────────── Exact 11-Engine v1 Catalog ─────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum V1EngineCategory {
    All,
    Relational,
    Analytics,
    KeyValue,
    DocumentSearch,
    MessageQueue,
}

impl V1EngineCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Relational => "Relational",
            Self::Analytics => "Analytics",
            Self::KeyValue => "Key-Value",
            Self::DocumentSearch => "Document & Search",
            Self::MessageQueue => "Message Queue",
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::All,
        Self::Relational,
        Self::Analytics,
        Self::KeyValue,
        Self::DocumentSearch,
        Self::MessageQueue,
    ];
}

#[derive(Clone, Copy, Debug)]
pub struct V1EngineSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub short_desc: &'static str,
    pub db_type: DatabaseType,
    pub driver_profile: Option<&'static str>,
    pub mq_system_kind: Option<&'static str>,
    pub default_port: u16,
    pub default_user: &'static str,
    pub default_database: &'static str,
    pub category: V1EngineCategory,
}

/// The exact 11 supported engines in DBX v1 local-only desktop scope.
pub const V1_ENGINES: &[V1EngineSpec] = &[
    V1EngineSpec {
        key: "postgres",
        label: "PostgreSQL",
        short_desc: "Advanced relational SQL database",
        db_type: DatabaseType::Postgres,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 5432,
        default_user: "postgres",
        default_database: "postgres",
        category: V1EngineCategory::Relational,
    },
    V1EngineSpec {
        key: "mysql",
        label: "MySQL",
        short_desc: "Popular open-source relational database",
        db_type: DatabaseType::Mysql,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 3306,
        default_user: "root",
        default_database: "",
        category: V1EngineCategory::Relational,
    },
    V1EngineSpec {
        key: "mariadb",
        label: "MariaDB",
        short_desc: "Community-developed MySQL fork",
        db_type: DatabaseType::Mysql,
        driver_profile: Some("mariadb"),
        mq_system_kind: None,
        default_port: 3306,
        default_user: "root",
        default_database: "",
        category: V1EngineCategory::Relational,
    },
    V1EngineSpec {
        key: "sqlite",
        label: "SQLite",
        short_desc: "Embedded local file SQL database",
        db_type: DatabaseType::Sqlite,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 0,
        default_user: "",
        default_database: "main",
        category: V1EngineCategory::Relational,
    },
    V1EngineSpec {
        key: "sqlserver",
        label: "SQL Server",
        short_desc: "Microsoft SQL Server (TDS)",
        db_type: DatabaseType::SqlServer,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 1433,
        default_user: "sa",
        default_database: "master",
        category: V1EngineCategory::Relational,
    },
    V1EngineSpec {
        key: "clickhouse",
        label: "ClickHouse",
        short_desc: "Column-oriented OLAP analytics engine",
        db_type: DatabaseType::ClickHouse,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 8123,
        default_user: "default",
        default_database: "default",
        category: V1EngineCategory::Analytics,
    },
    V1EngineSpec {
        key: "redis",
        label: "Redis",
        short_desc: "In-memory key-value & stream store",
        db_type: DatabaseType::Redis,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 6379,
        default_user: "",
        default_database: "0",
        category: V1EngineCategory::KeyValue,
    },
    V1EngineSpec {
        key: "mongodb",
        label: "MongoDB",
        short_desc: "JSON / BSON document database",
        db_type: DatabaseType::MongoDb,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 27017,
        default_user: "",
        default_database: "admin",
        category: V1EngineCategory::DocumentSearch,
    },
    V1EngineSpec {
        key: "elasticsearch",
        label: "Elasticsearch",
        short_desc: "Distributed REST search & analytics",
        db_type: DatabaseType::Elasticsearch,
        driver_profile: None,
        mq_system_kind: None,
        default_port: 9200,
        default_user: "elastic",
        default_database: "",
        category: V1EngineCategory::DocumentSearch,
    },
    V1EngineSpec {
        key: "kafka",
        label: "Apache Kafka",
        short_desc: "Distributed event streaming broker",
        db_type: DatabaseType::MessageQueue,
        driver_profile: Some("kafka"),
        mq_system_kind: Some("kafka"),
        default_port: 9092,
        default_user: "",
        default_database: "",
        category: V1EngineCategory::MessageQueue,
    },
    V1EngineSpec {
        key: "rabbitmq",
        label: "RabbitMQ",
        short_desc: "AMQP message broker & management API",
        db_type: DatabaseType::MessageQueue,
        driver_profile: Some("rabbitmq"),
        mq_system_kind: Some("rabbitmq"),
        default_port: 15672,
        default_user: "guest",
        default_database: "/",
        category: V1EngineCategory::MessageQueue,
    },
];

pub fn v1_engine_by_key(key: &str) -> &'static V1EngineSpec {
    V1_ENGINES
        .iter()
        .find(|e| e.key.eq_ignore_ascii_case(key))
        .unwrap_or(&V1_ENGINES[0])
}

pub fn is_mariadb_config(conn: &ConnectionConfig) -> bool {
    conn.db_type == DatabaseType::Mysql
        && (conn
            .driver_profile
            .as_deref()
            .is_some_and(|p| p.to_ascii_lowercase().contains("maria"))
            || conn.name.to_ascii_lowercase().contains("maria"))
}

pub fn is_mq_kafka_config(conn: &ConnectionConfig) -> bool {
    if conn.db_type != DatabaseType::MessageQueue {
        return false;
    }
    let ext = conn
        .external_config
        .as_ref()
        .and_then(|v| v.get("systemKind"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if ext.eq_ignore_ascii_case("kafka") {
        return true;
    }
    if ext.eq_ignore_ascii_case("rabbitmq") {
        return false;
    }
    conn.driver_profile
        .as_deref()
        .is_some_and(|p| p.eq_ignore_ascii_case("kafka"))
        || conn.name.to_ascii_lowercase().contains("kafka")
        || conn.port == 9092
        || conn.port == 19092
}

pub fn is_mq_rabbitmq_config(conn: &ConnectionConfig) -> bool {
    conn.db_type == DatabaseType::MessageQueue && !is_mq_kafka_config(conn)
}

pub fn v1_engine_for_config(conn: &ConnectionConfig) -> &'static V1EngineSpec {
    if is_mariadb_config(conn) {
        return v1_engine_by_key("mariadb");
    }
    if conn.db_type == DatabaseType::MessageQueue {
        return if is_mq_kafka_config(conn) {
            v1_engine_by_key("kafka")
        } else {
            v1_engine_by_key("rabbitmq")
        };
    }
    V1_ENGINES
        .iter()
        .find(|e| e.db_type == conn.db_type && e.driver_profile.is_none())
        .unwrap_or(&V1_ENGINES[0])
}

pub fn sql_dialect_for_config(conn: &ConnectionConfig) -> SqlDialect {
    match conn.db_type {
        DatabaseType::Postgres => SqlDialect::Postgres,
        DatabaseType::Mysql => SqlDialect::Mysql,
        DatabaseType::Sqlite => SqlDialect::Sqlite,
        DatabaseType::SqlServer => SqlDialect::SqlServer,
        DatabaseType::ClickHouse => SqlDialect::ClickHouse,
        DatabaseType::Elasticsearch => SqlDialect::Elasticsearch,
        DatabaseType::MongoDb => SqlDialect::MongoShell,
        _ => SqlDialect::Generic,
    }
}

pub fn dialect_key_for_db_type(db_type: DatabaseType) -> &'static str {
    match db_type {
        DatabaseType::Postgres => "postgres",
        DatabaseType::Mysql => "mysql",
        DatabaseType::Sqlite => "sqlite",
        DatabaseType::SqlServer => "sqlserver",
        DatabaseType::ClickHouse => "clickhouse",
        DatabaseType::Elasticsearch => "elasticsearch",
        DatabaseType::MongoDb => "mongodb",
        DatabaseType::Redis => "redis",
        DatabaseType::MessageQueue => "mq",
        _ => "generic",
    }
}

/// Parsed fields from a connection URI (`postgres://`, `mysql://`, `redis://`, `mongodb+srv://`, `jdbc:...`).
#[derive(Clone, Debug)]
pub struct ParsedConnectionUrl {
    pub engine_key: &'static str,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub database: String,
    pub ssl: bool,
    pub raw_connection_string: Option<String>,
}

pub fn parse_connection_url(raw: &str) -> Result<ParsedConnectionUrl, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a connection URL to parse".to_string());
    }
    let normalized = trimmed.strip_prefix("jdbc:").unwrap_or(trimmed);
    let Some((scheme_raw, rest)) = normalized.split_once("://") else {
        return Err("URL must include a scheme such as postgres://, mysql://, or redis://".to_string());
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    let (engine_key, mut ssl) = match scheme.as_str() {
        "postgres" | "postgresql" => ("postgres", false),
        "mysql" => ("mysql", false),
        "mariadb" => ("mariadb", false),
        "sqlite" | "file" => ("sqlite", false),
        "sqlserver" | "mssql" => ("sqlserver", false),
        "clickhouse" => ("clickhouse", false),
        "clickhouses" => ("clickhouse", true),
        "redis" => ("redis", false),
        "rediss" => ("redis", true),
        "mongodb" => ("mongodb", false),
        "mongodb+srv" => ("mongodb", true),
        "elasticsearch" | "http" => ("elasticsearch", false),
        "https" => ("elasticsearch", true),
        "kafka" => ("kafka", false),
        "amqp" => ("rabbitmq", false),
        "amqps" => ("rabbitmq", true),
        other => return Err(format!("Unsupported URL scheme '{other}'")),
    };

    let spec = v1_engine_by_key(engine_key);
    if engine_key == "sqlite" {
        let path = rest.split('?').next().unwrap_or(rest).to_string();
        return Ok(ParsedConnectionUrl {
            engine_key,
            host: path,
            port: 0,
            username: String::new(),
            password: String::new(),
            database: "main".to_string(),
            ssl: false,
            raw_connection_string: None,
        });
    }

    let (before_query, query_part) = rest.split_once('?').unwrap_or((rest, ""));
    let query_lc = query_part.to_ascii_lowercase();
    if query_lc.contains("ssl=true")
        || query_lc.contains("sslmode=require")
        || query_lc.contains("sslmode=verify")
        || query_lc.contains("tls=true")
    {
        ssl = true;
    }

    let (authority, path_part) = before_query.split_once('/').unwrap_or((before_query, ""));
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };

    let (username, password) = match userinfo {
        Some(u) => match u.split_once(':') {
            Some((user, pass)) => (percent_decode_basic(user), percent_decode_basic(pass)),
            None => (percent_decode_basic(u), String::new()),
        },
        None => (String::new(), String::new()),
    };

    let first_hostport = hostport.split(',').next().unwrap_or(hostport);
    let (host, port) = if let Some((h, p)) = first_hostport.rsplit_once(':') {
        let parsed_port = p.parse::<u16>().unwrap_or(spec.default_port);
        (h.trim_matches(['[', ']']).to_string(), parsed_port)
    } else {
        (first_hostport.trim_matches(['[', ']']).to_string(), spec.default_port)
    };

    let database = percent_decode_basic(path_part.trim_start_matches('/'));
    let raw_connection_string = if scheme == "mongodb+srv" || hostport.contains(',') {
        Some(trimmed.to_string())
    } else {
        None
    };

    Ok(ParsedConnectionUrl {
        engine_key,
        host: if host.is_empty() {
            "127.0.0.1".to_string()
        } else {
            host
        },
        port,
        username,
        password,
        database,
        ssl,
        raw_connection_string,
    })
}

fn percent_decode_basic(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Resolve the exact brand logo key (`postgres`, `mariadb`, `kafka`, `rabbitmq`, `mongodb`, `redis`, `clickhouse`, ...)
/// for any DBX `ConnectionConfig`.
pub fn db_logo_key_for_config(conn: &ConnectionConfig) -> &'static str {
    let name_lc = conn.name.to_ascii_lowercase();
    let profile_lc = conn
        .driver_profile
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    match conn.db_type {
        DatabaseType::Postgres => "postgres",
        DatabaseType::Mysql => {
            if profile_lc.contains("maria") || name_lc.contains("maria") {
                "mariadb"
            } else {
                "mysql"
            }
        }
        DatabaseType::Sqlite => "sqlite",
        DatabaseType::SqlServer => "sqlserver",
        DatabaseType::Redis => "redis",
        DatabaseType::MongoDb => "mongodb",
        DatabaseType::ClickHouse => "clickhouse",
        DatabaseType::Elasticsearch => "elasticsearch",
        DatabaseType::MessageQueue => {
            if is_mq_kafka_config(conn) {
                "kafka"
            } else {
                "rabbitmq"
            }
        }
        _ => "postgres",
    }
}

pub fn db_logo_key_for_type(db_type: DatabaseType) -> &'static str {
    match db_type {
        DatabaseType::Postgres => "postgres",
        DatabaseType::Mysql => "mysql",
        DatabaseType::Sqlite => "sqlite",
        DatabaseType::SqlServer => "sqlserver",
        DatabaseType::Redis => "redis",
        DatabaseType::MongoDb => "mongodb",
        DatabaseType::ClickHouse => "clickhouse",
        DatabaseType::Elasticsearch => "elasticsearch",
        DatabaseType::MessageQueue => "kafka",
        _ => "postgres",
    }
}

pub fn load_gpui_prefs(data_dir: &Path) -> GpuiWorkspacePrefs {
    let path = data_dir.join("gpui_prefs.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<GpuiWorkspacePrefs>(&s).ok())
        .unwrap_or_default()
}

pub fn save_gpui_prefs(data_dir: &Path, prefs: &GpuiWorkspacePrefs) -> Result<(), String> {
    let path = data_dir.join("gpui_prefs.json");
    let raw = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::write(&path, raw).map_err(|e| e.to_string())
}

/// Resolve DBX's macOS application data directory (reusing existing DBX connections if present).
pub fn resolve_macos_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("DBX_DATA_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("com.dbx.app")
}

/// Boot DBX's `Storage`, SQL dialect registry, and `AppState` on the shared Tokio runtime.
pub async fn init_dbx_core(data_dir: &Path) -> Result<Arc<AppState>, String> {
    init_dbx_core_with_policy(data_dir, SecretKeyPolicy::PlatformDefault).await
}

pub async fn init_dbx_core_with_policy(
    data_dir: &Path,
    policy: SecretKeyPolicy,
) -> Result<Arc<AppState>, String> {
    std::fs::create_dir_all(data_dir).map_err(|err| {
        format!(
            "Failed to create DBX data directory {}: {err}",
            data_dir.display()
        )
    })?;

    register_core_dialects();

    let db_path = data_dir.join("dbx.db");
    let storage = Storage::open_unmigrated(&db_path)
        .await
        .map_err(|err| format!("Failed to open DBX storage at {}: {err}", db_path.display()))?
        .with_secret_key_policy(policy);

    let plugin_dir = data_dir.join("plugins");
    let state = AppState::new_with_plugin_dir_and_app_version(
        storage,
        plugin_dir,
        env!("CARGO_PKG_VERSION"),
    );

    Ok(Arc::new(state))
}

/// Load all saved DBX connections directly from `Storage` (zero IPC) and register them in `AppState`.
pub async fn load_saved_connections(state: &Arc<AppState>) -> Result<Vec<ConnectionConfig>, String> {
    let connections = state.storage.load_connections().await?;
    {
        let mut configs = state.configs.write().await;
        for conn in &connections {
            configs.insert(conn.id.clone(), conn.clone());
        }
    }
    Ok(connections)
}

/// Full connection form draft supporting General, SSH Tunnel, SSL/TLS, and Advanced tabs.
#[derive(Clone, Debug)]
pub struct ConnectionFormDraft {
    pub id: Option<String>,
    pub name: String,
    pub db_type: DatabaseType,
    pub driver_profile: Option<String>,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub save_password: bool,
    pub database: Option<String>,
    pub color: Option<String>,
    pub read_only: bool,
    pub is_production: bool,
    // SSH Tunnel
    pub ssh_enabled: bool,
    pub ssh_host: String,
    pub ssh_port: u16,
    pub ssh_user: String,
    pub ssh_password: String,
    pub ssh_key_path: String,
    pub ssh_key_passphrase: String,
    pub ssh_auth_method: String,
    // SSL / TLS
    pub ssl: bool,
    pub ca_cert_path: String,
    pub client_cert_path: String,
    pub client_key_path: String,
    // Advanced & Engine-Specific
    pub connect_timeout_secs: u64,
    pub query_timeout_secs: u64,
    pub connection_string: Option<String>,
    pub init_script: Option<String>,
    pub external_config: Option<serde_json::Value>,
}

/// Build a canonicalized `ConnectionConfig` preserving all SSH, SSL/TLS, Engine-Specific, and Advanced settings.
pub fn build_full_connection_config(
    draft: &ConnectionFormDraft,
    base: Option<&ConnectionConfig>,
) -> Result<ConnectionConfig, String> {
    let mut cfg = if let Some(existing) = base {
        existing.clone()
    } else {
        let db_type_str = serde_json::to_value(draft.db_type)
            .map_err(|e| format!("Failed to encode db_type: {e}"))?;
        serde_json::from_value::<ConnectionConfig>(serde_json::json!({
            "id": draft.id.clone().unwrap_or_else(|| format!("conn-{}", uuid::Uuid::new_v4())),
            "name": draft.name.trim(),
            "db_type": db_type_str,
            "host": draft.host.trim(),
            "port": draft.port,
            "username": draft.username.trim(),
            "password": draft.password,
            "database": draft.database.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        }))
        .map_err(|err| format!("Invalid connection config: {err}"))?
    };

    if let Some(id) = &draft.id {
        cfg.id = id.clone();
    }
    cfg.name = draft.name.trim().to_string();
    cfg.db_type = draft.db_type;
    cfg.driver_profile = draft.driver_profile.clone();
    cfg.host = draft.host.trim().to_string();
    cfg.port = draft.port;
    cfg.username = draft.username.trim().to_string();
    cfg.save_password = draft.save_password;
    cfg.password = if draft.save_password {
        draft.password.clone()
    } else {
        String::new()
    };
    cfg.database = draft
        .database
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    cfg.color = draft.color.clone().filter(|c| !c.trim().is_empty());
    cfg.read_only = draft.read_only;
    cfg.is_production = draft.is_production;

    // SSL / TLS
    cfg.ssl = draft.ssl;
    cfg.ca_cert_path = draft.ca_cert_path.trim().to_string();
    cfg.client_cert_path = draft.client_cert_path.trim().to_string();
    cfg.client_key_path = draft.client_key_path.trim().to_string();

    // Advanced
    cfg.connect_timeout_secs = draft.connect_timeout_secs.clamp(1, 300);
    cfg.query_timeout_secs = draft.query_timeout_secs.min(86_400);
    cfg.connection_string = draft
        .connection_string
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    cfg.init_script = draft
        .init_script
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ext) = &draft.external_config {
        cfg.external_config = Some(ext.clone());
    }

    // SSH Tunnel transport layer
    cfg.transport_layers
        .retain(|layer| !matches!(layer, TransportLayerConfig::Ssh(_)));
    if draft.ssh_enabled && !draft.ssh_host.trim().is_empty() {
        let ssh_layer = SshTunnelConfig {
            id: format!("ssh-{}", uuid::Uuid::new_v4()),
            name: "SSH Tunnel".to_string(),
            enabled: true,
            host: draft.ssh_host.trim().to_string(),
            port: if draft.ssh_port == 0 {
                22
            } else {
                draft.ssh_port
            },
            user: draft.ssh_user.trim().to_string(),
            password: draft.ssh_password.clone(),
            key_path: draft.ssh_key_path.trim().to_string(),
            key_passphrase: draft.ssh_key_passphrase.clone(),
            connect_timeout_secs: cfg.connect_timeout_secs.max(10),
            expose_lan: false,
            local_port: None,
            use_ssh_agent: draft.ssh_auth_method == "agent",
            ssh_agent_sock_path: String::new(),
            ssh_agent_key_fingerprint: String::new(),
            auth_method: draft.ssh_auth_method.clone(),
            allow_exec_channel_proxy: false,
            proxy_command: String::new(),
            profile_id: String::new(),
        };
        cfg.transport_layers
            .insert(0, TransportLayerConfig::Ssh(ssh_layer));
    }

    Ok(cfg.canonicalized())
}

/// Convenience helper for simple connection construction (used by Demo SQLite & tests).
#[allow(clippy::too_many_arguments)]
pub fn build_connection_config(
    id: Option<String>,
    name: &str,
    db_type: DatabaseType,
    host: &str,
    port: u16,
    username: &str,
    password: &str,
    database: Option<&str>,
) -> Result<ConnectionConfig, String> {
    build_full_connection_config(
        &ConnectionFormDraft {
            id,
            name: name.to_string(),
            db_type,
            driver_profile: None,
            host: host.to_string(),
            port,
            username: username.to_string(),
            password: password.to_string(),
            save_password: true,
            database: database.map(str::to_string),
            color: None,
            read_only: false,
            is_production: false,
            ssh_enabled: false,
            ssh_host: String::new(),
            ssh_port: 22,
            ssh_user: String::new(),
            ssh_password: String::new(),
            ssh_key_path: String::new(),
            ssh_key_passphrase: String::new(),
            ssh_auth_method: "password".to_string(),
            ssl: false,
            ca_cert_path: String::new(),
            client_cert_path: String::new(),
            client_key_path: String::new(),
            connect_timeout_secs: 15,
            query_timeout_secs: 30,
            connection_string: None,
            init_script: None,
            external_config: None,
        },
        None,
    )
}

/// Save or update a connection in DBX `Storage` and register it in `AppState`.
pub async fn save_connection_config(
    state: &Arc<AppState>,
    config: ConnectionConfig,
) -> Result<Vec<ConnectionConfig>, String> {
    if config.db_type == DatabaseType::Sqlite && !config.host.trim().is_empty() {
        let path = Path::new(&config.host);
        if !path.exists() {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            std::fs::File::create(path)
                .map_err(|e| format!("Failed to create SQLite file {}: {e}", path.display()))?;
        }
    }

    let mut all = state.storage.load_connections().await.unwrap_or_default();
    if let Some(slot) = all.iter_mut().find(|c| c.id == config.id) {
        *slot = config.clone();
    } else {
        all.push(config.clone());
    }
    state.storage.save_connections(&all).await?;
    state
        .configs
        .write()
        .await
        .insert(config.id.clone(), config);
    Ok(all)
}

/// Duplicate a saved connection with a fresh UUID and "(Copy)" suffix.
pub async fn duplicate_connection_config(
    state: &Arc<AppState>,
    source: &ConnectionConfig,
) -> Result<(ConnectionConfig, Vec<ConnectionConfig>), String> {
    let mut cloned = source.clone();
    cloned.id = format!("conn-{}", uuid::Uuid::new_v4());
    cloned.name = format!("{} (Copy)", source.name.trim());
    let all = save_connection_config(state, cloned.clone()).await?;
    Ok((cloned, all))
}

/// Delete a saved connection from DBX `Storage`.
pub async fn delete_connection_config(
    state: &Arc<AppState>,
    connection_id: &str,
) -> Result<Vec<ConnectionConfig>, String> {
    disconnect_connection(state, connection_id).await;
    let mut all = state.storage.load_connections().await.unwrap_or_default();
    all.retain(|c| c.id != connection_id);
    state.storage.save_connections(&all).await?;
    state.configs.write().await.remove(connection_id);
    Ok(all)
}

/// Close all cached pools and MQ adapters for a connection.
pub async fn disconnect_connection(state: &Arc<AppState>, connection_id: &str) {
    state.drop_connection_pools_without_close(connection_id).await;
    #[cfg(feature = "mq-admin")]
    state.mq_registry.drop_connection(connection_id).await;
    state.write_unlock_windows.lock(connection_id).await;
}

/// Test a live connection directly through `dbx-core` and report latency.
pub async fn test_connection_config(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<String, String> {
    let started = std::time::Instant::now();
    let probe_id = format!("probe-{}", uuid::Uuid::new_v4());
    let mut probe = config.clone();
    probe.id = probe_id.clone();

    state
        .configs
        .write()
        .await
        .insert(probe_id.clone(), probe.clone());

    if probe.db_type == DatabaseType::MessageQueue {
        #[cfg(feature = "mq-admin")]
        let outcome = dbx_core::mq::service::mq_test_connection_core(state, &probe_id).await;
        #[cfg(not(feature = "mq-admin"))]
        let outcome: Result<String, String> = Err("MQ admin feature is disabled".to_string());

        state.configs.write().await.remove(&probe_id);
        #[cfg(feature = "mq-admin")]
        state.mq_registry.drop_connection(&probe_id).await;

        return outcome.map(|info| {
            let ver = info.server_version.unwrap_or_else(|| "online".to_string());
            format!("Connected ({ver}) in {} ms", started.elapsed().as_millis())
        });
    }

    let db = probe
        .database
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| (probe.db_type == DatabaseType::Sqlite).then_some("main"));

    let outcome = state.get_or_create_pool(&probe_id, db).await;
    state.drop_connection_pools_without_close(&probe_id).await;
    state.configs.write().await.remove(&probe_id);

    outcome.map(|_| format!("Connected in {} ms", started.elapsed().as_millis()))
}

// ───────────────────── SQL Safety, Risk & Parameter Detection ─────────────────────

#[derive(Clone, Debug)]
pub struct SqlRiskReport {
    pub is_write: bool,
    pub is_dangerous: bool,
    pub risk_label: String,
    pub reason: String,
}

/// Inspect SQL text for write operations and high-risk statements (DROP, TRUNCATE, unguarded DELETE/UPDATE).
pub fn assess_sql_risk(sql: &str, db_type: DatabaseType) -> SqlRiskReport {
    let dialect_name = dialect_key_for_db_type(db_type);
    let risk = dbx_core::sql_risk::classify_sql_risk(sql, dialect_name)
        .unwrap_or(dbx_core::sql_risk::SqlRisk::Write);
    let is_write = !matches!(risk, dbx_core::sql_risk::SqlRisk::ReadOnly);

    let stripped = strip_sql_comments_and_strings(sql);
    let upper = stripped.to_ascii_uppercase();

    let mut is_dangerous = false;
    let mut reason = String::new();

    if upper.contains("DROP TABLE")
        || upper.contains("DROP DATABASE")
        || upper.contains("DROP SCHEMA")
        || upper.contains("DROP INDEX")
        || upper.contains("DROP VIEW")
    {
        is_dangerous = true;
        reason = "Statement drops a database object permanently.".to_string();
    } else if upper.contains("TRUNCATE ") {
        is_dangerous = true;
        reason = "TRUNCATE removes all rows from the target table.".to_string();
    } else if upper.contains("DELETE FROM") && !upper.contains("WHERE") {
        is_dangerous = true;
        reason = "DELETE statement has no WHERE clause and will delete every row.".to_string();
    } else if upper.contains("UPDATE ") && upper.contains(" SET ") && !upper.contains("WHERE") {
        is_dangerous = true;
        reason = "UPDATE statement has no WHERE clause and will modify every row.".to_string();
    } else if upper.contains("FLUSHALL") || upper.contains("FLUSHDB") {
        is_dangerous = true;
        reason = "Command flushes Redis database contents.".to_string();
    }

    SqlRiskReport {
        is_write,
        is_dangerous,
        risk_label: format!("{risk:?}"),
        reason,
    }
}

fn strip_sql_comments_and_strings(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let chars: Vec<char> = sql.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        if ch == '-' && next == Some('-') {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        if ch == '/' && next == Some('*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            out.push(' ');
            continue;
        }
        if ch == '\'' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' {
                    if chars.get(i + 1) == Some(&'\'') {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str("''");
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// Detect named SQL parameters (`:name`, `${name}`) outside comments and string literals.
pub fn extract_sql_parameters(sql: &str) -> Vec<String> {
    let stripped = strip_sql_comments_and_strings(sql);
    let mut found = Vec::new();
    let bytes = stripped.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // Skip PostgreSQL type casts `::type`
        if bytes[i] == b':' && bytes.get(i + 1) == Some(&b':') {
            i += 2;
            continue;
        }
        if bytes[i] == b':' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
            {
                end += 1;
            }
            if end > start && !bytes[start].is_ascii_digit() {
                let name = stripped[start..end].to_string();
                if !found.contains(&name) {
                    found.push(name);
                }
            }
            i = end;
            continue;
        }
        if bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{') {
            let start = i + 2;
            if let Some(rel_end) = stripped[start..].find('}') {
                let name = stripped[start..start + rel_end].trim().to_string();
                if !name.is_empty() && !found.contains(&name) {
                    found.push(name);
                }
                i = start + rel_end + 1;
                continue;
            }
        }
        i += 1;
    }
    found
}

/// Substitute `:name` and `${name}` placeholders with user-supplied values.
pub fn substitute_sql_parameters(sql: &str, values: &HashMap<String, String>) -> String {
    let mut out = sql.to_string();
    for (k, v) in values {
        out = out.replace(&format!("${{{k}}}"), v);
        // Replace :k when not preceded by ':' and not followed by identifier char
        let needle = format!(":{k}");
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(pos) = rest.find(&needle) {
            let prev_is_colon = pos > 0 && rest.as_bytes()[pos - 1] == b':';
            let after_idx = pos + needle.len();
            let next_is_ident = rest
                .as_bytes()
                .get(after_idx)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
            if prev_is_colon || next_is_ident {
                rebuilt.push_str(&rest[..after_idx]);
            } else {
                rebuilt.push_str(&rest[..pos]);
                rebuilt.push_str(v);
            }
            rest = &rest[after_idx..];
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    out
}

/// Temporarily unlock writes on a read-only connection for 60s (1 min) or 300s (5 min).
pub async fn unlock_connection_writes(
    state: &Arc<AppState>,
    connection_id: &str,
    duration_secs: u64,
) -> Result<u64, String> {
    dbx_core::query::unlock_connection_writes_core(state, connection_id, duration_secs).await
}

pub async fn lock_connection_writes(state: &Arc<AppState>, connection_id: &str) {
    state.write_unlock_windows.lock(connection_id).await;
}

pub async fn write_unlock_remaining_ms(state: &Arc<AppState>, connection_id: &str) -> u64 {
    state.write_unlock_windows.remaining_ms(connection_id).await
}

// ───────────────────── Manual Transactions ─────────────────────

pub async fn begin_manual_transaction(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: Option<&str>,
) -> Result<String, String> {
    dbx_core::query::begin_manual_transaction(state, connection_id, database, schema, None).await
}

pub async fn execute_in_manual_transaction(
    state: &Arc<AppState>,
    txn_session_id: &str,
    sql: &str,
    database: &str,
    schema: Option<&str>,
    max_rows: usize,
) -> Result<Arc<QueryResult>, String> {
    let mut results = dbx_core::query::execute_in_manual_transaction(
        state,
        txn_session_id,
        sql,
        database,
        schema,
        Some(max_rows),
    )
    .await?;
    Ok(Arc::new(results.pop().unwrap_or_else(|| QueryResult {
        deferred_large_value_cells: Vec::new(),
        columns: Vec::new(),
        column_types: Vec::new(),
        column_sortables: Vec::new(),
        spatial_columns: Vec::new(),
        spatial_values: Vec::new(),
        rows: Vec::new(),
        raw_key_cells: Vec::new(),
        affected_rows: 0,
        execution_time_ms: 0,
        server_execute_time_us: None,
        query_timings_ms: None,
        truncated: false,
        session_id: None,
        has_more: false,
        elasticsearch_raw_body: None,
        messages: Vec::new(),
    })))
}

pub async fn commit_manual_transaction(
    state: &Arc<AppState>,
    txn_session_id: &str,
) -> Result<QueryResult, String> {
    dbx_core::query::commit_manual_transaction(state, txn_session_id).await
}

pub async fn rollback_manual_transaction(
    state: &Arc<AppState>,
    txn_session_id: &str,
) -> Result<QueryResult, String> {
    dbx_core::query::rollback_manual_transaction(state, txn_session_id).await
}

// ───────────────────── Settings Persistence ─────────────────────

/// Load DBX DesktopSettings & AppAppearanceSettings directly from `dbx.db`.
pub async fn load_settings_bundle(
    state: &Arc<AppState>,
) -> Result<(DesktopSettings, AppAppearanceSettings), String> {
    let desktop = state.storage.load_desktop_settings().await.unwrap_or_default();
    let appearance = state
        .storage
        .load_app_appearance_settings()
        .await
        .unwrap_or_default();
    Ok((desktop, appearance))
}

/// Persist DesktopSettings & theme mode directly into `dbx.db`.
pub async fn save_settings_bundle(
    state: &Arc<AppState>,
    desktop: &DesktopSettings,
    theme_mode: &str,
) -> Result<(), String> {
    state.storage.save_desktop_settings(desktop).await?;
    let patch = AppAppearanceSettingsPatch {
        theme_mode: Some(theme_mode.to_string()),
        ..Default::default()
    };
    state.storage.update_app_appearance_settings(&patch).await?;
    Ok(())
}

/// Create (or open) a local SQLite playground database with realistic tables & 2,500 rows.
pub async fn ensure_demo_sqlite_connection(
    state: &Arc<AppState>,
    data_dir: &Path,
) -> Result<ConnectionConfig, String> {
    let demo_path = data_dir.join("gpui_demo_playground.sqlite");
    if !demo_path.exists() {
        std::fs::File::create(&demo_path).map_err(|err| {
            format!(
                "Failed to create demo SQLite file {}: {err}",
                demo_path.display()
            )
        })?;
    }
    let demo_path_str = demo_path.to_string_lossy().to_string();

    let existing = state.storage.load_connections().await.unwrap_or_default();
    if let Some(found) = existing
        .iter()
        .find(|c| c.db_type == DatabaseType::Sqlite && c.host == demo_path_str)
    {
        state
            .configs
            .write()
            .await
            .insert(found.id.clone(), found.clone());
        return Ok(found.clone());
    }

    let config = build_connection_config(
        Some(format!("gpui-demo-{}", uuid::Uuid::new_v4())),
        "DBX SQLite Playground",
        DatabaseType::Sqlite,
        &demo_path_str,
        0,
        "",
        "",
        Some("main"),
    )?;

    save_connection_config(state, config.clone()).await?;
    state.get_or_create_pool(&config.id, Some("main")).await?;

    let seed_statements = [
        "CREATE TABLE IF NOT EXISTS users (id INTEGER PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL, plan TEXT NOT NULL, created_at TEXT NOT NULL);",
        "CREATE TABLE IF NOT EXISTS products (id INTEGER PRIMARY KEY, sku TEXT NOT NULL, title TEXT NOT NULL, category TEXT NOT NULL, price_cents INTEGER NOT NULL);",
        "CREATE TABLE IF NOT EXISTS orders (id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL, product_id INTEGER NOT NULL, quantity INTEGER NOT NULL, total_cents INTEGER NOT NULL, status TEXT NOT NULL, note TEXT);",
        "CREATE VIEW IF NOT EXISTS active_enterprise_users AS SELECT id, name, email FROM users WHERE plan = 'enterprise';",
        "WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM seq WHERE x < 500) \
         INSERT OR IGNORE INTO users (id, name, email, plan, created_at) \
         SELECT x, 'User ' || x, 'user' || x || '@dbx.local', \
                CASE x % 3 WHEN 0 THEN 'enterprise' WHEN 1 THEN 'pro' ELSE 'free' END, \
                datetime('2026-01-01', '+' || x || ' hours') \
         FROM seq;",
        "WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM seq WHERE x < 200) \
         INSERT OR IGNORE INTO products (id, sku, title, category, price_cents) \
         SELECT x, 'SKU-' || printf('%04d', x), 'Database Tool #' || x, \
                CASE x % 4 WHEN 0 THEN 'Storage' WHEN 1 THEN 'Analytics' WHEN 2 THEN 'Streaming' ELSE 'Security' END, \
                (x * 137) % 50000 + 999 \
         FROM seq;",
        "WITH RECURSIVE seq(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM seq WHERE x < 2500) \
         INSERT OR IGNORE INTO orders (id, user_id, product_id, quantity, total_cents, status, note) \
         SELECT x, (x % 500) + 1, (x % 200) + 1, (x % 5) + 1, ((x % 5) + 1) * 1999, \
                CASE x % 4 WHEN 0 THEN 'paid' WHEN 1 THEN 'shipped' WHEN 2 THEN 'pending' ELSE 'refunded' END, \
                CASE WHEN x % 7 = 0 THEN NULL ELSE 'Order batch #' || (x / 10) END \
         FROM seq;",
    ];

    for stmt in seed_statements {
        let _ = execute_sql(state, &config.id, "main", None, stmt, None, 10_000).await?;
    }

    Ok(config)
}

#[derive(Clone, Debug, Default)]
pub struct SchemaObjectsSnapshot {
    pub functions: Vec<FunctionInfo>,
    pub sequences: Vec<SequenceInfo>,
    pub extensions: Vec<ExtensionInfo>,
}

#[derive(Clone, Debug)]
pub struct ConnectionSchemaSnapshot {
    pub databases: Vec<DatabaseInfo>,
    pub active_database: String,
    pub schemas: Vec<String>,
    pub schema_comments: HashMap<String, String>,
    pub active_schema: Option<String>,
    pub tables: Vec<TableInfo>,
    pub objects: SchemaObjectsSnapshot,
    pub server_version: Option<String>,
}

/// Connect directly via `dbx-core` and fetch databases, schemas, tables/collections/indices/topics for all 11 engines.
pub async fn connect_and_load_schema(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<ConnectionSchemaSnapshot, String> {
    state
        .configs
        .write()
        .await
        .insert(config.id.clone(), config.clone());

    match config.db_type {
        DatabaseType::MessageQueue => {
            Box::pin(connect_mq_schema(state, config)).await
        }
        DatabaseType::Elasticsearch => {
            Box::pin(connect_es_schema(state, config)).await
        }
        DatabaseType::Redis => {
            Box::pin(connect_redis_schema(state, config)).await
        }
        DatabaseType::MongoDb => {
            Box::pin(connect_mongo_schema(state, config)).await
        }
        _ => Box::pin(connect_sql_schema(state, config)).await,
    }
}

async fn connect_mq_schema(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<ConnectionSchemaSnapshot, String> {
    #[cfg(feature = "mq-admin")]
    {
        let _ = dbx_core::mq::service::mq_test_connection_core(state, &config.id).await?;
        let namespaces = dbx_core::mq::service::mq_list_namespaces_core(state, &config.id, "default")
            .await
            .unwrap_or_default();
        let databases: Vec<DatabaseInfo> = if namespaces.is_empty() {
            vec![DatabaseInfo {
                name: if is_mq_rabbitmq_config(config) {
                    "/".to_string()
                } else {
                    "cluster".to_string()
                },
                size_bytes: None,
                created_at: None,
                updated_at: None,
                comment: None,
                default_charset: None,
                default_collation: None,
                compatibility_mode: None,
            }]
        } else {
            namespaces
                .into_iter()
                .map(|ns| DatabaseInfo {
                    name: ns.namespace,
                    size_bytes: None,
                    created_at: None,
                    updated_at: None,
                    comment: None,
                    default_charset: None,
                    default_collation: None,
                    compatibility_mode: None,
                })
                .collect()
        };
        let active_database = databases
            .first()
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "/".to_string());
        let topics = dbx_core::mq::service::mq_list_topics_core(
            state,
            &config.id,
            dbx_core::mq::NamespaceRef {
                tenant: "default".to_string(),
                namespace: active_database.clone(),
            },
            dbx_core::mq::ListTopicsOpts {
                include_non_persistent: false,
            },
        )
        .await
        .unwrap_or_default();
        let tables = topics
            .into_iter()
            .map(|t| TableInfo {
                name: t.short_name,
                table_type: if is_mq_rabbitmq_config(config) {
                    "QUEUE".to_string()
                } else {
                    "TOPIC".to_string()
                },
                comment: t.partitions.map(|p| format!("{p} partitions")),
                valid: None,
                parent_schema: None,
                parent_name: None,
            })
            .collect();
        return Ok(ConnectionSchemaSnapshot {
            databases,
            active_database,
            schemas: Vec::new(),
            schema_comments: HashMap::new(),
            active_schema: None,
            tables,
            objects: SchemaObjectsSnapshot::default(),
            server_version: None,
        });
    }
    #[cfg(not(feature = "mq-admin"))]
    Err("MQ admin feature is disabled".to_string())
}

async fn connect_es_schema(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<ConnectionSchemaSnapshot, String> {
    Box::pin(state.get_or_create_pool(&config.id, None)).await?;
    let indices = dbx_core::document_ops::list_collections_core(state, &config.id, "")
        .await
        .unwrap_or_default();
    let tables: Vec<TableInfo> = indices
        .into_iter()
        .map(|c| TableInfo {
            name: c.name,
            table_type: "INDEX".to_string(),
            comment: None,
            valid: None,
            parent_schema: None,
            parent_name: None,
        })
        .collect();
    Ok(ConnectionSchemaSnapshot {
        databases: vec![DatabaseInfo {
            name: "indices".to_string(),
            size_bytes: None,
            created_at: None,
            updated_at: None,
            comment: Some(format!("{} indices", tables.len())),
            default_charset: None,
            default_collation: None,
            compatibility_mode: None,
        }],
        active_database: "indices".to_string(),
        schemas: Vec::new(),
        schema_comments: HashMap::new(),
        active_schema: None,
        tables,
        objects: SchemaObjectsSnapshot::default(),
        server_version: None,
    })
}

async fn connect_redis_schema(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<ConnectionSchemaSnapshot, String> {
    Box::pin(state.get_or_create_pool(&config.id, None)).await?;
    let redis_dbs = dbx_core::redis_ops::redis_list_databases_core(state, &config.id)
        .await
        .unwrap_or_default();
    let databases: Vec<DatabaseInfo> = if redis_dbs.is_empty() {
        vec![DatabaseInfo {
            name: "db0".to_string(),
            size_bytes: None,
            created_at: None,
            updated_at: None,
            comment: None,
            default_charset: None,
            default_collation: None,
            compatibility_mode: None,
        }]
    } else {
        redis_dbs
            .into_iter()
            .map(|d| DatabaseInfo {
                name: format!("db{}", d.db),
                size_bytes: None,
                created_at: None,
                updated_at: None,
                comment: d.keys.map(|k| format!("{k} keys")),
                default_charset: None,
                default_collation: None,
                compatibility_mode: None,
            })
            .collect()
    };
    let active_database = databases
        .first()
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "db0".to_string());
    Ok(ConnectionSchemaSnapshot {
        databases,
        active_database,
        schemas: Vec::new(),
        schema_comments: HashMap::new(),
        active_schema: None,
        tables: Vec::new(),
        objects: SchemaObjectsSnapshot::default(),
        server_version: None,
    })
}

async fn connect_mongo_schema(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<ConnectionSchemaSnapshot, String> {
    Box::pin(state.get_or_create_pool(&config.id, None)).await?;
    let mongo_dbs = dbx_core::mongo_ops::mongo_list_databases_core(state, &config.id)
        .await
        .unwrap_or_default();
    let databases: Vec<DatabaseInfo> = mongo_dbs
        .into_iter()
        .map(|name| DatabaseInfo {
            name,
            size_bytes: None,
            created_at: None,
            updated_at: None,
            comment: None,
            default_charset: None,
            default_collation: None,
            compatibility_mode: None,
        })
        .collect();
    let active_database = config
        .database
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| databases.first().map(|d| d.name.clone()))
        .unwrap_or_else(|| "admin".to_string());
    let cols = dbx_core::mongo_ops::mongo_list_collections_core(
        state,
        &config.id,
        &active_database,
    )
    .await
    .unwrap_or_default();
    let tables = cols
        .into_iter()
        .map(|c| TableInfo {
            name: c.name,
            table_type: "COLLECTION".to_string(),
            comment: None,
            valid: None,
            parent_schema: None,
            parent_name: None,
        })
        .collect();
    Ok(ConnectionSchemaSnapshot {
        databases,
        active_database,
        schemas: Vec::new(),
        schema_comments: HashMap::new(),
        active_schema: None,
        tables,
        objects: SchemaObjectsSnapshot::default(),
        server_version: None,
    })
}

async fn connect_sql_schema(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<ConnectionSchemaSnapshot, String> {
    let configured_db = config
        .database
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let initial_db = match configured_db {
        Some(db) => Some(db),
        None if config.db_type == DatabaseType::Sqlite => Some("main"),
        None => None,
    };

    Box::pin(state.get_or_create_pool(&config.id, initial_db)).await?;

    let mut databases = dbx_core::schema::list_databases_core(state, &config.id)
        .await
        .unwrap_or_else(|_| {
            vec![DatabaseInfo {
                name: initial_db.unwrap_or("main").to_string(),
                size_bytes: None,
                created_at: None,
                updated_at: None,
                comment: None,
                default_charset: None,
                default_collation: None,
                compatibility_mode: None,
            }]
        });

    // Match V1 sidebar: hide PostgreSQL template databases (`template0`/`template1`) unless system schemas enabled.
    if config.db_type == DatabaseType::Postgres && !config.show_system_schemas {
        databases.retain(|d| {
            !d.name.eq_ignore_ascii_case("template0") && !d.name.eq_ignore_ascii_case("template1")
        });
    }
    // Sort configured default database first (matches V1 `shopflow Default` at top).
    if let Some(def_db) = configured_db {
        if let Some(pos) = databases.iter().position(|d| d.name == def_db) {
            let item = databases.remove(pos);
            databases.insert(0, item);
        }
    }

    let active_database = if let Some(db) = configured_db {
        db.to_string()
    } else if let Some(first) = databases.first() {
        first.name.clone()
    } else {
        "main".to_string()
    };

    let schema_infos = dbx_core::schema::list_schema_infos_core(state, &config.id, &active_database)
        .await
        .unwrap_or_default();
    let mut schemas = Vec::with_capacity(schema_infos.len());
    let mut schema_comments = HashMap::new();
    for info in schema_infos {
        if let Some(comment) = info.comment.filter(|c| !c.trim().is_empty()) {
            schema_comments.insert(info.name.clone(), comment);
        }
        schemas.push(info.name);
    }

    let active_schema = if schemas.iter().any(|s| s == "public") {
        Some("public".to_string())
    } else {
        schemas.first().cloned()
    };

    let schema_arg = active_schema.as_deref().unwrap_or("");
    let tables = dbx_core::schema::list_tables_core(
        state,
        &config.id,
        &active_database,
        schema_arg,
        None,
        Some(1000),
        None,
        None,
        None,
    )
    .await
    .unwrap_or_default();

    let objects = load_schema_objects(state, &config.id, &active_database, schema_arg).await;

    // Fetch server version string for V1 connection hover tooltip.
    let version_sql = match config.db_type {
        DatabaseType::Postgres | DatabaseType::Mysql | DatabaseType::ClickHouse => {
            Some("SELECT version()")
        }
        DatabaseType::Sqlite => Some("SELECT sqlite_version()"),
        DatabaseType::SqlServer => Some("SELECT @@VERSION"),
        _ => None,
    };
    let server_version = if let Some(vsql) = version_sql {
        execute_sql(state, &config.id, &active_database, None, vsql, None, 1)
            .await
            .ok()
            .and_then(|res| {
                res.rows
                    .first()
                    .and_then(|r| r.first())
                    .and_then(|v| v.as_str())
                    .map(|s| s.lines().next().unwrap_or(s).trim().to_string())
            })
            .filter(|s| !s.is_empty())
    } else {
        None
    };

    Ok(ConnectionSchemaSnapshot {
        databases,
        active_database,
        schemas,
        schema_comments,
        active_schema,
        tables,
        objects,
        server_version,
    })
}

/// Load functions/procedures, sequences, and extensions for a database/schema.
pub async fn load_schema_objects(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: &str,
) -> SchemaObjectsSnapshot {
    let functions = dbx_core::schema::list_functions_core(state, connection_id, database, schema)
        .await
        .unwrap_or_default();
    let sequences =
        dbx_core::schema::list_sequences_core(state, connection_id, database, schema, false)
            .await
            .unwrap_or_default();
    let extensions = dbx_core::schema::list_extensions_core(
        state,
        connection_id,
        database,
        (!schema.is_empty()).then_some(schema),
    )
    .await
    .unwrap_or_default();

    SchemaObjectsSnapshot {
        functions,
        sequences,
        extensions,
    }
}

/// Lazily load schemas, schema comments, tables, and objects for a specific database node.
pub async fn load_database_tables(
    state: &Arc<AppState>,
    connection_id: &str,
    db_type: DatabaseType,
    database: &str,
) -> Result<
    (
        Vec<String>,
        HashMap<String, String>,
        Option<String>,
        Vec<TableInfo>,
        SchemaObjectsSnapshot,
    ),
    String,
> {
    if db_type == DatabaseType::MongoDb {
        let cols =
            dbx_core::mongo_ops::mongo_list_collections_core(state, connection_id, database)
                .await?;
        let tables = cols
            .into_iter()
            .map(|c| TableInfo {
                name: c.name,
                table_type: "COLLECTION".to_string(),
                comment: None,
                valid: None,
                parent_schema: None,
                parent_name: None,
            })
            .collect();
        return Ok((
            Vec::new(),
            HashMap::new(),
            None,
            tables,
            SchemaObjectsSnapshot::default(),
        ));
    }

    if db_type == DatabaseType::Elasticsearch {
        let cols =
            dbx_core::document_ops::list_collections_core(state, connection_id, database).await?;
        let tables = cols
            .into_iter()
            .map(|c| TableInfo {
                name: c.name,
                table_type: "INDEX".to_string(),
                comment: None,
                valid: None,
                parent_schema: None,
                parent_name: None,
            })
            .collect();
        return Ok((
            Vec::new(),
            HashMap::new(),
            None,
            tables,
            SchemaObjectsSnapshot::default(),
        ));
    }

    #[cfg(feature = "mq-admin")]
    if db_type == DatabaseType::MessageQueue {
        let topics = dbx_core::mq::service::mq_list_topics_core(
            state,
            connection_id,
            dbx_core::mq::NamespaceRef {
                tenant: "default".to_string(),
                namespace: database.to_string(),
            },
            dbx_core::mq::ListTopicsOpts {
                include_non_persistent: false,
            },
        )
        .await?;
        let tables = topics
            .into_iter()
            .map(|t| TableInfo {
                name: t.short_name,
                table_type: "TOPIC".to_string(),
                comment: t.partitions.map(|p| format!("{p} partitions")),
                valid: None,
                parent_schema: None,
                parent_name: None,
            })
            .collect();
        return Ok((
            Vec::new(),
            HashMap::new(),
            None,
            tables,
            SchemaObjectsSnapshot::default(),
        ));
    }

    let schema_infos = dbx_core::schema::list_schema_infos_core(state, connection_id, database)
        .await
        .unwrap_or_default();
    let mut schemas = Vec::with_capacity(schema_infos.len());
    let mut schema_comments = HashMap::new();
    for info in schema_infos {
        if let Some(comment) = info.comment.filter(|c| !c.trim().is_empty()) {
            schema_comments.insert(info.name.clone(), comment);
        }
        schemas.push(info.name);
    }
    let active_schema = if schemas.iter().any(|s| s == "public") {
        Some("public".to_string())
    } else {
        schemas.first().cloned()
    };
    let schema_arg = active_schema.as_deref().unwrap_or("");
    let tables = dbx_core::schema::list_tables_core(
        state,
        connection_id,
        database,
        schema_arg,
        None,
        Some(1000),
        None,
        None,
        None,
    )
    .await?;
    let objects = load_schema_objects(state, connection_id, database, schema_arg).await;
    Ok((schemas, schema_comments, active_schema, tables, objects))
}

/// Lazily load tables and schema objects (functions, sequences, extensions) for a specific schema.
pub async fn load_tables_for_schema(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: &str,
) -> Result<(Vec<TableInfo>, SchemaObjectsSnapshot), String> {
    let tables = dbx_core::schema::list_tables_core(
        state,
        connection_id,
        database,
        schema,
        None,
        Some(1000),
        None,
        None,
        None,
    )
    .await?;
    let objects = load_schema_objects(state, connection_id, database, schema).await;
    Ok((tables, objects))
}

/// Lazily load columns for a specific table node.
pub async fn load_table_columns(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: &str,
    table: &str,
) -> Result<Vec<ColumnInfo>, String> {
    dbx_core::schema::get_columns_core(state, connection_id, database, schema, table).await
}

/// Fetch object DDL/source (view, procedure, function, trigger).
pub async fn load_object_source(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: &str,
    name: &str,
    kind: ObjectSourceKind,
) -> Result<String, String> {
    dbx_core::schema::get_object_source_core(
        state,
        connection_id,
        database,
        schema,
        name,
        kind,
        None,
        None,
    )
    .await
    .map(|o| o.source)
}

/// Load full table structure (columns, indexes, foreign keys, constraints, triggers, and DDL) in-process.
pub async fn load_table_structure(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: &str,
    table: &str,
) -> Result<TableStructureSnapshot, String> {
    let columns = dbx_core::schema::get_columns_core(state, connection_id, database, schema, table)
        .await?;
    let indexes: Vec<IndexInfo> =
        dbx_core::schema::list_indexes_core(state, connection_id, database, schema, table)
            .await
            .unwrap_or_default();
    let foreign_keys: Vec<ForeignKeyInfo> =
        dbx_core::schema::list_foreign_keys_core(state, connection_id, database, schema, table)
            .await
            .unwrap_or_default();
    let _constraints: Vec<ConstraintInfo> =
        dbx_core::schema::list_constraints_core(state, connection_id, database, schema, table)
            .await
            .unwrap_or_default();
    let _triggers: Vec<TriggerInfo> =
        dbx_core::schema::list_triggers_core(state, connection_id, database, schema, table)
            .await
            .unwrap_or_default();
    let ddl = dbx_core::schema::get_table_ddl_core(
        state,
        connection_id,
        database,
        schema,
        table,
        None,
    )
    .await
    .unwrap_or_else(|err| format!("-- DDL unavailable: {err}"));

    Ok(TableStructureSnapshot {
        table_name: table.to_string(),
        schema: schema.to_string(),
        columns,
        indexes,
        foreign_keys,
        ddl,
    })
}

/// Compute exact COUNT(*) for a table with optional server WHERE clause.
pub async fn load_exact_row_count(
    state: &Arc<AppState>,
    connection_id: &str,
    db_type: DatabaseType,
    database: &str,
    schema: Option<&str>,
    table: &str,
    where_clause: &str,
) -> Result<u64, String> {
    let dialect = dialect_key_for_db_type(db_type);
    let target = match schema.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sc) => format!(
            "{}.{}",
            dbx_gpui_grid::quote_ident_for_dialect(sc, dialect),
            dbx_gpui_grid::quote_ident_for_dialect(table, dialect)
        ),
        None => dbx_gpui_grid::quote_ident_for_dialect(table, dialect),
    };
    let mut sql = format!("SELECT COUNT(*) AS total_rows FROM {target}");
    if !where_clause.trim().is_empty() {
        sql.push_str(&format!(" WHERE {}", where_clause.trim()));
    }
    let res = execute_sql(state, connection_id, database, schema, &sql, None, 10).await?;
    let val = res
        .rows
        .first()
        .and_then(|r| r.first())
        .map(|v| match v {
            serde_json::Value::Number(n) => n.as_u64().unwrap_or(0),
            serde_json::Value::String(s) => s.trim().parse::<u64>().unwrap_or(0),
            _ => 0,
        })
        .unwrap_or(0);
    Ok(val)
}

/// Build a dialect-aware table preview SELECT query with WHERE, ORDER BY, LIMIT, and OFFSET.
#[allow(clippy::too_many_arguments)]
pub fn build_table_select_sql(
    db_type: DatabaseType,
    schema: Option<&str>,
    table: &str,
    where_clause: &str,
    order_by: &str,
    limit: usize,
    offset: usize,
) -> String {
    let dialect = dialect_key_for_db_type(db_type);
    let target = match schema.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sc) => format!(
            "{}.{}",
            dbx_gpui_grid::quote_ident_for_dialect(sc, dialect),
            dbx_gpui_grid::quote_ident_for_dialect(table, dialect)
        ),
        None => dbx_gpui_grid::quote_ident_for_dialect(table, dialect),
    };

    let mut sql = if db_type == DatabaseType::SqlServer && offset == 0 {
        format!("SELECT TOP {limit} * FROM {target}")
    } else {
        format!("SELECT * FROM {target}")
    };

    if !where_clause.trim().is_empty() {
        sql.push_str(&format!(" WHERE {}", where_clause.trim()));
    }

    if !order_by.trim().is_empty() {
        sql.push_str(&format!(" ORDER BY {}", order_by.trim()));
    } else if db_type == DatabaseType::SqlServer && offset > 0 {
        sql.push_str(" ORDER BY (SELECT NULL)");
    }

    if db_type == DatabaseType::SqlServer {
        if offset > 0 {
            sql.push_str(&format!(
                " OFFSET {offset} ROWS FETCH NEXT {limit} ROWS ONLY"
            ));
        }
    } else {
        sql.push_str(&format!(" LIMIT {limit}"));
        if offset > 0 {
            sql.push_str(&format!(" OFFSET {offset}"));
        }
    }
    sql.push(';');
    sql
}

/// Extract statement at cursor using DBX's native Rust SQL splitter (`dbx-sql`).
pub fn extract_statement_at_cursor(sql: &str, cursor_byte: usize, db_type: DatabaseType) -> String {
    let found = dbx_sql::sql::find_statement_at_cursor_for_database(sql, cursor_byte, db_type);
    let trimmed = found.trim();
    if trimmed.is_empty() {
        sql.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// Build an engine-appropriate EXPLAIN (or EXPLAIN ANALYZE) statement for the given SQL query.
pub fn build_explain_sql_with_analyze(
    db_type: DatabaseType,
    sql: &str,
    analyze: bool,
) -> String {
    let trimmed = sql.trim().trim_end_matches(';');
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("EXPLAIN ") {
        return trimmed.to_string();
    }
    match db_type {
        DatabaseType::Sqlite => format!("EXPLAIN QUERY PLAN {trimmed}"),
        DatabaseType::Postgres => {
            if analyze {
                format!("EXPLAIN (ANALYZE, BUFFERS, COSTS, VERBOSE, FORMAT JSON) {trimmed}")
            } else {
                format!("EXPLAIN (COSTS, VERBOSE, FORMAT JSON) {trimmed}")
            }
        }
        DatabaseType::Mysql => {
            if analyze {
                format!("EXPLAIN ANALYZE {trimmed}")
            } else {
                format!("EXPLAIN FORMAT=JSON {trimmed}")
            }
        }
        DatabaseType::ClickHouse => format!("EXPLAIN PLAN {trimmed}"),
        _ => format!("EXPLAIN {trimmed}"),
    }
}

pub fn build_explain_sql(db_type: DatabaseType, sql: &str) -> String {
    build_explain_sql_with_analyze(db_type, sql, false)
}

/// Execute SQL directly against `dbx-core` (zero Tauri IPC, zero JSON round-trip).
pub async fn execute_sql(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: Option<&str>,
    sql: &str,
    cancel_token: Option<CancellationToken>,
    max_rows: usize,
) -> Result<Arc<QueryResult>, String> {
    let options = QueryExecutionOptions {
        max_rows: Some(max_rows),
        execution_mode: QueryExecutionMode::default(),
        ..Default::default()
    };

    dbx_core::query::execute_sql_statement_with_options_typed(
        state,
        connection_id,
        database,
        sql,
        schema,
        cancel_token,
        options,
    )
    .await
    .map(Arc::new)
    .map_err(|err| err.into_legacy_string())
}

/// Execute EXPLAIN directly via `dbx-core` and return the plan result rows.
pub async fn execute_explain_sql(
    state: &Arc<AppState>,
    connection_id: &str,
    db_type: DatabaseType,
    database: &str,
    schema: Option<&str>,
    sql: &str,
) -> Result<(String, Arc<QueryResult>), String> {
    execute_explain_sql_with_analyze(state, connection_id, db_type, database, schema, sql, false)
        .await
}

pub async fn execute_explain_sql_with_analyze(
    state: &Arc<AppState>,
    connection_id: &str,
    db_type: DatabaseType,
    database: &str,
    schema: Option<&str>,
    sql: &str,
    analyze: bool,
) -> Result<(String, Arc<QueryResult>), String> {
    let explain_stmt = build_explain_sql_with_analyze(db_type, sql, analyze);
    let result =
        execute_sql(state, connection_id, database, schema, &explain_stmt, None, 2000).await?;
    Ok((explain_stmt, result))
}

/// Execute multiple staged DML statements sequentially directly through `dbx-core`.
pub async fn execute_dml_statements(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: Option<&str>,
    statements: &[String],
) -> Result<u64, String> {
    let mut total_affected = 0u64;
    for stmt in statements {
        let res = execute_sql(state, connection_id, database, schema, stmt, None, 10_000).await?;
        total_affected += res.affected_rows;
    }
    Ok(total_affected)
}

// ───────────────────── Redis In-Process Operations ─────────────────────

pub async fn redis_list_databases(
    state: &Arc<AppState>,
    connection_id: &str,
) -> Result<Vec<RedisDatabaseInfo>, String> {
    dbx_core::redis_ops::redis_list_databases_core(state, connection_id).await
}

pub async fn redis_scan_keys(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    cursor: u64,
    pattern: &str,
    count: usize,
) -> Result<RedisScanResult, String> {
    dbx_core::redis_ops::redis_scan_keys_core(state, connection_id, db, cursor, pattern, count).await
}

pub async fn redis_get_value(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
) -> Result<RedisValue, String> {
    dbx_core::redis_ops::redis_get_value_in_db_core(state, connection_id, db, key_raw).await
}

pub async fn redis_set_string(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    value: &str,
    ttl: Option<i64>,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_set_string_in_db_core(state, connection_id, db, key_raw, value, ttl)
        .await
}

pub async fn redis_set_ttl(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    ttl: i64,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_set_ttl_in_db_core(state, connection_id, db, key_raw, ttl).await
}

pub async fn redis_rename_key(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    old_key_raw: &str,
    new_key_raw: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_rename_key_in_db_core(
        state,
        connection_id,
        db,
        old_key_raw,
        new_key_raw,
    )
    .await
}

pub async fn redis_delete_key(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_delete_key_in_db_core(state, connection_id, db, key_raw).await
}

pub async fn redis_hash_set(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    field: &str,
    value: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_hash_set_in_db_core(
        state,
        connection_id,
        db,
        key_raw,
        field,
        value,
        None,
    )
    .await
}

pub async fn redis_hash_del(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    field: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_hash_del_in_db_core(state, connection_id, db, key_raw, field).await
}

pub async fn redis_list_push(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    value: &str,
    left: bool,
) -> Result<(), String> {
    let side = if left {
        dbx_core::db::redis_driver::ListPushSide::Left
    } else {
        dbx_core::db::redis_driver::ListPushSide::Right
    };
    dbx_core::redis_ops::redis_list_push_in_db_core(
        state,
        connection_id,
        db,
        key_raw,
        value,
        None,
        side,
    )
    .await
}

pub async fn redis_list_remove(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    index: i64,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_list_remove_in_db_core(state, connection_id, db, key_raw, index)
        .await
}

pub async fn redis_set_add(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    member: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_set_add_in_db_core(
        state,
        connection_id,
        db,
        key_raw,
        member,
        None,
    )
    .await
}

pub async fn redis_set_remove(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    member: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_set_remove_in_db_core(state, connection_id, db, key_raw, member)
        .await
}

pub async fn redis_zadd(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    score: f64,
    member: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_zadd_in_db_core(
        state,
        connection_id,
        db,
        key_raw,
        member,
        score,
        None,
    )
    .await
}

pub async fn redis_zrem(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
    member: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_zrem_in_db_core(state, connection_id, db, key_raw, member).await
}

pub async fn redis_execute_command(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    command: &str,
) -> Result<RedisCommandResult, String> {
    redis_execute_command_checked(state, connection_id, db, command, true).await
}

pub async fn redis_execute_command_checked(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    command: &str,
    block_dangerous: bool,
) -> Result<RedisCommandResult, String> {
    dbx_core::redis_ops::redis_execute_command_core(
        state,
        connection_id,
        db,
        command,
        block_dangerous,
    )
    .await
}

// ───────────────────── MongoDB In-Process Operations ─────────────────────

#[allow(dead_code)]
pub async fn mongo_list_collections(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
) -> Result<Vec<CollectionInfo>, String> {
    dbx_core::mongo_ops::mongo_list_collections_core(state, connection_id, database).await
}

#[allow(clippy::too_many_arguments)]
pub async fn mongo_find_documents(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    collection: &str,
    skip: u64,
    limit: i64,
    filter: Option<&str>,
    sort: Option<&str>,
) -> Result<MongoDocumentResult, String> {
    dbx_core::mongo_ops::mongo_find_documents_core(
        state,
        connection_id,
        database,
        collection,
        skip,
        limit,
        filter,
        None,
        sort,
        None,
    )
    .await
}

pub async fn mongo_insert_document(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    collection: &str,
    doc_json: &str,
) -> Result<String, String> {
    dbx_core::mongo_ops::mongo_insert_document_core(
        state,
        connection_id,
        database,
        collection,
        doc_json,
    )
    .await
}

pub async fn mongo_replace_document(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    collection: &str,
    id: &str,
    doc_json: &str,
) -> Result<u64, String> {
    dbx_core::mongo_ops::mongo_replace_document_core(
        state,
        connection_id,
        database,
        collection,
        id,
        doc_json,
        None,
    )
    .await
}

pub async fn mongo_delete_document(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    collection: &str,
    id: &str,
) -> Result<u64, String> {
    dbx_core::mongo_ops::mongo_delete_document_core(
        state,
        connection_id,
        database,
        collection,
        id,
        None,
    )
    .await
}

pub async fn mongo_list_indexes(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    collection: &str,
) -> Result<Vec<MongoIndexSpec>, String> {
    dbx_core::mongo_ops::mongo_list_index_specs_core(state, connection_id, database, collection)
        .await
}

pub async fn mongo_create_index(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    collection: &str,
    keys_json: &str,
    options_json: Option<&str>,
) -> Result<String, String> {
    dbx_core::mongo_ops::mongo_create_index_core(
        state,
        connection_id,
        database,
        collection,
        keys_json,
        options_json,
    )
    .await
}

pub async fn mongo_drop_index(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    collection: &str,
    index_name: &str,
) -> Result<(), String> {
    dbx_core::mongo_ops::mongo_drop_indexes_core(
        state,
        connection_id,
        database,
        collection,
        Some(index_name),
        true,
    )
    .await
    .map(|_| ())
}

// ───────────────────── Elasticsearch In-Process Operations ─────────────────────

pub async fn es_list_indices(
    state: &Arc<AppState>,
    connection_id: &str,
) -> Result<Vec<CollectionInfo>, String> {
    dbx_core::document_ops::list_collections_core(state, connection_id, "").await
}

pub async fn es_find_documents(
    state: &Arc<AppState>,
    connection_id: &str,
    index: &str,
    skip: u64,
    limit: i64,
    filter: Option<&str>,
    sort: Option<&str>,
) -> Result<MongoDocumentResult, String> {
    let res = dbx_core::document_ops::find_documents_core(
        state,
        connection_id,
        "",
        index,
        skip,
        limit,
        filter,
        None,
        sort,
        None,
        None,
        false,
    )
    .await?;
    Ok(res)
}

pub async fn es_get_index_metadata(
    state: &Arc<AppState>,
    connection_id: &str,
    index: &str,
    kind: ElasticsearchIndexMetadataKind,
) -> Result<serde_json::Value, String> {
    dbx_core::document_ops::elasticsearch_get_index_metadata_core(state, connection_id, index, kind)
        .await
}

// ───────────────────── History & Saved SQL ─────────────────────

#[allow(clippy::too_many_arguments)]
pub fn record_query_history(
    data_dir: &Path,
    connection_id: &str,
    connection_name: &str,
    database: &str,
    sql: &str,
    execution_time_ms: u128,
    affected_rows: Option<i64>,
    error: Option<String>,
) {
    let path = data_dir.join("history.jsonl");
    let entry = HistoryEntry {
        id: uuid::Uuid::new_v4().to_string(),
        connection_id: connection_id.to_string(),
        connection_name: connection_name.to_string(),
        database: database.to_string(),
        sql: sql.to_string(),
        executed_at: chrono::Utc::now().to_rfc3339(),
        execution_time_ms,
        success: error.is_none(),
        error,
        activity_kind: "query".to_string(),
        operation: "execute".to_string(),
        target: database.to_string(),
        affected_rows,
        rollback_sql: None,
        details_json: None,
        source: "gpui".to_string(),
        mcp_tool_name: None,
        mcp_request_json: None,
        mcp_response_json: None,
        mcp_session_id: None,
    };
    let _ = save_history_entry(&path, entry);
}

pub fn load_recent_history(data_dir: &Path, limit: usize) -> Vec<HistoryEntry> {
    let path = data_dir.join("history.jsonl");
    load_history_entries(&path, limit, 0).unwrap_or_default()
}

pub fn clear_query_history(data_dir: &Path) -> Result<(), String> {
    let path = data_dir.join("history.jsonl");
    if path.exists() {
        std::fs::write(&path, "").map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn load_saved_sql_files(data_dir: &Path) -> Vec<SavedSqlFile> {
    let path = data_dir.join("saved_sql_gpui.json");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<SavedSqlLibrary>(&raw).ok())
        .map(|lib| lib.files)
        .unwrap_or_default()
}

pub fn save_sql_snippet(
    data_dir: &Path,
    connection_id: &str,
    database: &str,
    schema: Option<String>,
    name: &str,
    sql: &str,
) -> Result<Vec<SavedSqlFile>, String> {
    let path = data_dir.join("saved_sql_gpui.json");
    let mut library: SavedSqlLibrary = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    let now = chrono::Utc::now().to_rfc3339();
    library.files.insert(
        0,
        SavedSqlFile {
            is_default_query: false,
            id: uuid::Uuid::new_v4().to_string(),
            connection_id: connection_id.to_string(),
            folder_id: None,
            name: name.to_string(),
            database: database.to_string(),
            catalog: None,
            schema,
            sql: sql.to_string(),
            sql_loaded: true,
            order_index: 0,
            open_count: 1,
            opened_at: Some(now.clone()),
            created_at: now.clone(),
            updated_at: now,
        },
    );

    let json = serde_json::to_string_pretty(&library)
        .map_err(|e| format!("Failed to serialize saved SQL: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("Failed to write saved SQL: {e}"))?;
    Ok(library.files)
}

pub fn rename_saved_sql_snippet(
    data_dir: &Path,
    id: &str,
    new_name: &str,
) -> Result<Vec<SavedSqlFile>, String> {
    let path = data_dir.join("saved_sql_gpui.json");
    let mut library: SavedSqlLibrary = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if let Some(file) = library.files.iter_mut().find(|f| f.id == id) {
        file.name = new_name.trim().to_string();
        file.updated_at = chrono::Utc::now().to_rfc3339();
    }
    let json = serde_json::to_string_pretty(&library)
        .map_err(|e| format!("Failed to serialize saved SQL: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("Failed to write saved SQL: {e}"))?;
    Ok(library.files)
}

pub fn delete_saved_sql_snippet(data_dir: &Path, id: &str) -> Result<Vec<SavedSqlFile>, String> {
    let path = data_dir.join("saved_sql_gpui.json");
    let mut library: SavedSqlLibrary = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    library.files.retain(|f| f.id != id);
    let json = serde_json::to_string_pretty(&library)
        .map_err(|e| format!("Failed to serialize saved SQL: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("Failed to write saved SQL: {e}"))?;
    Ok(library.files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_v1_connection_urls_and_sql_parameters() {
        let pg = parse_connection_url("postgres://alice:p%40ss@db.local:5433/prod?sslmode=require")
            .expect("parse pg");
        assert_eq!(pg.engine_key, "postgres");
        assert_eq!(pg.host, "db.local");
        assert_eq!(pg.port, 5433);
        assert_eq!(pg.username, "alice");
        assert_eq!(pg.password, "p@ss");
        assert_eq!(pg.database, "prod");
        assert!(pg.ssl);

        let params = extract_sql_parameters(
            "SELECT id::text FROM users WHERE org_id = :org_id AND name = '${user_name}' AND note = ':ignored'",
        );
        assert_eq!(params, vec!["org_id".to_string()]);

        let params2 = extract_sql_parameters("SELECT * FROM orders WHERE id = :id AND status = ${st}");
        assert_eq!(params2, vec!["id".to_string(), "st".to_string()]);
        let mut map = HashMap::new();
        map.insert("id".to_string(), "42".to_string());
        map.insert("st".to_string(), "'paid'".to_string());
        let sub = substitute_sql_parameters(
            "SELECT id::int FROM orders WHERE id = :id AND status = ${st}",
            &map,
        );
        assert_eq!(sub, "SELECT id::int FROM orders WHERE id = 42 AND status = 'paid'");
    }

    #[test]
    fn assesses_sql_risk_accurately() {
        let safe = assess_sql_risk("SELECT * FROM users LIMIT 10;", DatabaseType::Postgres);
        assert!(!safe.is_write);
        assert!(!safe.is_dangerous);

        let danger = assess_sql_risk("DELETE FROM users;", DatabaseType::Postgres);
        assert!(danger.is_write);
        assert!(danger.is_dangerous);
    }

    #[tokio::test]
    async fn phases_2_3_4_and_parity_end_to_end_via_dbx_core_without_ipc() {
        let tmp = std::env::temp_dir().join(format!("dbx-gpui-test-{}", uuid::Uuid::new_v4()));
        let state = init_dbx_core_with_policy(&tmp, SecretKeyPolicy::ManagedDataDir)
            .await
            .expect("init_dbx_core");

        // 1. SSH + SSL + Advanced ConnectionConfig serialization roundtrip
        let full_cfg = build_full_connection_config(
            &ConnectionFormDraft {
                id: Some("pg-ssh-ssl".to_string()),
                name: "Prod Analytics".to_string(),
                db_type: DatabaseType::Postgres,
                driver_profile: None,
                host: "10.0.1.50".to_string(),
                port: 5432,
                username: "analyst".to_string(),
                password: "secret".to_string(),
                save_password: true,
                database: Some("analytics".to_string()),
                color: Some("#ef4444".to_string()),
                read_only: true,
                is_production: true,
                ssh_enabled: true,
                ssh_host: "bastion.internal".to_string(),
                ssh_port: 2222,
                ssh_user: "ubuntu".to_string(),
                ssh_password: String::new(),
                ssh_key_path: "/Users/test/.ssh/id_ed25519".to_string(),
                ssh_key_passphrase: String::new(),
                ssh_auth_method: "key".to_string(),
                ssl: true,
                ca_cert_path: "/etc/ssl/ca.pem".to_string(),
                client_cert_path: String::new(),
                client_key_path: String::new(),
                connect_timeout_secs: 20,
                query_timeout_secs: 45,
                connection_string: None,
                init_script: Some("SET statement_timeout = '30s';".to_string()),
                external_config: None,
            },
            None,
        )
        .expect("build_full_connection_config");
        assert!(full_cfg.ssl);
        assert!(full_cfg.read_only);
        assert!(full_cfg.is_production);
        assert_eq!(full_cfg.color.as_deref(), Some("#ef4444"));
        assert_eq!(full_cfg.transport_layers.len(), 1);

        // 2. DesktopSettings + Appearance persistence roundtrip
        let (mut desktop, _appearance) = load_settings_bundle(&state).await.expect("load settings");
        desktop.metadata_cache_max_memory_mb = 128;
        desktop.debug_logging_enabled = true;
        save_settings_bundle(&state, &desktop, "light")
            .await
            .expect("save settings");
        let (desktop2, appearance2) = load_settings_bundle(&state).await.expect("reload settings");
        assert_eq!(desktop2.metadata_cache_max_memory_mb, 128);
        assert!(desktop2.debug_logging_enabled);
        assert_eq!(appearance2.theme_mode.as_deref(), Some("light"));

        // 3. Create/seed SQLite connection, test connection, load tables & columns
        let config = ensure_demo_sqlite_connection(&state, &tmp)
            .await
            .expect("ensure_demo_sqlite_connection");
        let probe_msg = test_connection_config(&state, &config)
            .await
            .expect("test_connection_config");
        assert!(probe_msg.contains("Connected in"), "got {probe_msg}");

        let snapshot = connect_and_load_schema(&state, &config)
            .await
            .expect("connect_and_load_schema");
        let table_names: Vec<&str> = snapshot.tables.iter().map(|t| t.name.as_str()).collect();
        assert!(table_names.contains(&"users"));
        assert!(table_names.contains(&"products"));
        assert!(table_names.contains(&"orders"));

        let exact_cnt = load_exact_row_count(
            &state,
            &config.id,
            DatabaseType::Sqlite,
            &snapshot.active_database,
            snapshot.active_schema.as_deref(),
            "users",
            "",
        )
        .await
        .expect("load_exact_row_count");
        assert_eq!(exact_cnt, 500);

        // 4. EXPLAIN QUERY PLAN execution
        let (explain_sql, explain_res) = execute_explain_sql(
            &state,
            &config.id,
            DatabaseType::Sqlite,
            &snapshot.active_database,
            snapshot.active_schema.as_deref(),
            "SELECT * FROM orders WHERE user_id = 42;",
        )
        .await
        .expect("execute_explain_sql");
        assert!(explain_sql.starts_with("EXPLAIN QUERY PLAN"));
        assert!(!explain_res.rows.is_empty());

        // 5. Full CRUD (INSERT + UPDATE + DELETE) + Structure/DDL introspection
        let structure = load_table_structure(
            &state,
            &config.id,
            &snapshot.active_database,
            snapshot.active_schema.as_deref().unwrap_or(""),
            "users",
        )
        .await
        .expect("load_table_structure");
        assert!(structure.ddl.to_ascii_uppercase().contains("CREATE TABLE"));

        let affected = execute_dml_statements(
            &state,
            &config.id,
            &snapshot.active_database,
            snapshot.active_schema.as_deref(),
            &[
                "INSERT INTO \"users\" (\"id\", \"name\", \"email\", \"plan\", \"created_at\") VALUES (9999, 'GPUI User', 'gpui@dbx.local', 'pro', '2026-11-28T00:00:00Z');".to_string(),
                "UPDATE \"users\" SET \"plan\" = 'vip' WHERE \"id\" = 9999;".to_string(),
            ],
        )
        .await
        .expect("execute_dml_statements insert+update");
        assert_eq!(affected, 2);

        let del_affected = execute_dml_statements(
            &state,
            &config.id,
            &snapshot.active_database,
            snapshot.active_schema.as_deref(),
            &["DELETE FROM \"users\" WHERE \"id\" = 9999;".to_string()],
        )
        .await
        .expect("execute_dml_statements delete");
        assert_eq!(del_affected, 1);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn v1_sidebar_layout_groups_and_prefs_defaults_roundtrip() {
        let prefs = GpuiWorkspacePrefs::default();
        assert_eq!(prefs.ui_palette, "pearl");
        assert_eq!(prefs.sidebar_activation, "single");
        assert!(!prefs.double_click_opens_table);

        let tmp = std::env::temp_dir().join(format!("dbx-gpui-groups-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).expect("create temp dir");
        let state = init_dbx_core_with_policy(&tmp, SecretKeyPolicy::ManagedDataDir)
            .await
            .expect("init_dbx_core");

        let all_ids = vec!["conn-pg".to_string(), "conn-redis".to_string()];
        let groups = vec![ConnectionGroup {
            id: "grp-databases".to_string(),
            name: "databases".to_string(),
            color: None,
            expanded: true,
            connection_ids: all_ids.clone(),
        }];
        save_connection_groups_to_storage(&state, &tmp, &groups, &all_ids).await;
        let loaded = load_connection_groups_from_storage(&state, &tmp).await;
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "databases");
        assert_eq!(loaded[0].connection_ids, vec!["conn-pg", "conn-redis"]);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
