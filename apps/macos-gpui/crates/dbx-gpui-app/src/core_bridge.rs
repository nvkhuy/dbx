use std::path::{Path, PathBuf};
use std::sync::Arc;

use dbx_core::connection::AppState;
use dbx_core::db::mongo_driver::MongoDocumentResult;
use dbx_core::db::redis_driver::{
    RedisCommandResult, RedisDatabaseInfo, RedisScanResult, RedisValue,
};
use dbx_core::document_ops::CollectionInfo;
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
use dbx_types::types::{ColumnInfo, DatabaseInfo, ForeignKeyInfo, IndexInfo, QueryResult, TableInfo};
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

/// GPUI-specific workspace preferences persisted alongside `dbx.db` in `data_dir/gpui_prefs.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GpuiWorkspacePrefs {
    pub floating_panels: bool,
    pub default_max_rows: usize,
    pub show_welcome_on_start: bool,
    pub accent_palette: String,
    pub corner_style: String,
    pub language: String,
    pub ui_scale_pct: u16,
    pub editor_font_family: String,
    pub editor_font_size: u16,
    pub show_line_numbers: bool,
    pub execute_at_cursor_default: bool,
    pub auto_commit: bool,
    pub sql_uppercase_keywords: bool,
    pub sql_indent_spaces: u8,
    pub double_click_opens_table: bool,
    pub cell_color_coding: bool,
}

impl Default for GpuiWorkspacePrefs {
    fn default() -> Self {
        Self {
            floating_panels: false,
            default_max_rows: 1000,
            show_welcome_on_start: false,
            accent_palette: "blue".to_string(),
            corner_style: "small".to_string(),
            language: "English".to_string(),
            ui_scale_pct: 100,
            editor_font_family: "Menlo".to_string(),
            editor_font_size: 13,
            show_line_numbers: true,
            execute_at_cursor_default: true,
            auto_commit: true,
            sql_uppercase_keywords: true,
            sql_indent_spaces: 2,
            double_click_opens_table: true,
            cell_color_coding: true,
        }
    }
}

/// Sidebar connection group (folder) persisted in `data_dir/connection_groups.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnectionGroup {
    pub id: String,
    pub name: String,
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

pub fn save_connection_groups(
    data_dir: &Path,
    groups: &[ConnectionGroup],
) -> Result<(), String> {
    let path = data_dir.join("connection_groups.json");
    let raw = serde_json::to_string_pretty(groups).map_err(|e| e.to_string())?;
    std::fs::write(&path, raw).map_err(|e| e.to_string())
}

/// Resolve the exact brand logo key (`postgres`, `kafka`, `rabbitmq`, `mongodb`, `redis`, `clickhouse`, ...)
/// for any DBX `ConnectionConfig` (including MQ subtypes & driver profiles).
pub fn db_logo_key_for_config(conn: &ConnectionConfig) -> &'static str {
    let name_lc = conn.name.to_ascii_lowercase();
    let profile_lc = conn
        .driver_profile
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    match conn.db_type {
        DatabaseType::Postgres => {
            if profile_lc.contains("cockroach") || name_lc.contains("cockroach") {
                "cockroachdb"
            } else {
                "postgres"
            }
        }
        DatabaseType::Mysql => {
            if profile_lc.contains("maria") || name_lc.contains("maria") {
                "mariadb"
            } else if profile_lc.contains("dolt") || name_lc.contains("dolt") {
                "dolt"
            } else {
                "mysql"
            }
        }
        DatabaseType::Sqlite => "sqlite",
        DatabaseType::SqlServer => "sqlserver",
        DatabaseType::DuckDb => "duckdb",
        DatabaseType::Redis => "redis",
        DatabaseType::MongoDb => "mongodb",
        DatabaseType::ClickHouse => "clickhouse",
        DatabaseType::Oracle => "oracle",
        DatabaseType::Elasticsearch => "elasticsearch",
        DatabaseType::Meilisearch => "meilisearch",
        DatabaseType::Solr => "solr",
        DatabaseType::Qdrant => "qdrant",
        DatabaseType::Milvus => "milvus",
        DatabaseType::Weaviate => "weaviate",
        DatabaseType::ChromaDb => "chromadb",
        DatabaseType::Etcd => "etcd",
        DatabaseType::Consul => "consul",
        DatabaseType::ZooKeeper => "zookeeper",
        DatabaseType::Nacos => "nacos",
        DatabaseType::Mqtt => "mqtt",
        DatabaseType::Cassandra => "cassandra",
        DatabaseType::DynamoDb => "dynamodb",
        DatabaseType::Snowflake => "snowflake",
        DatabaseType::Bigquery => "bigquery",
        DatabaseType::Neo4j => "neo4j",
        DatabaseType::InfluxDb => "influxdb",
        DatabaseType::Hbase => "hbase",
        _ => {
            let ext = conn
                .external_config
                .as_ref()
                .map(|v| v.to_string().to_ascii_lowercase())
                .unwrap_or_default();
            if ext.contains("rabbitmq")
                || name_lc.contains("rabbit")
                || conn.port == 15672
                || conn.port == 5672
            {
                "rabbitmq"
            } else if ext.contains("rocketmq") || name_lc.contains("rocket") {
                "rocketmq"
            } else if ext.contains("kafka")
                || name_lc.contains("kafka")
                || conn.port == 9092
                || conn.port == 19092
            {
                "kafka"
            } else if name_lc.contains("cockroach") {
                "cockroachdb"
            } else {
                "postgres"
            }
        }
    }
}

pub fn db_logo_key_for_type(db_type: DatabaseType) -> &'static str {
    match db_type {
        DatabaseType::Postgres => "postgres",
        DatabaseType::Mysql => "mysql",
        DatabaseType::Sqlite => "sqlite",
        DatabaseType::SqlServer => "sqlserver",
        DatabaseType::DuckDb => "duckdb",
        DatabaseType::Redis => "redis",
        DatabaseType::MongoDb => "mongodb",
        DatabaseType::ClickHouse => "clickhouse",
        DatabaseType::Oracle => "oracle",
        DatabaseType::Elasticsearch => "elasticsearch",
        DatabaseType::Meilisearch => "meilisearch",
        DatabaseType::Solr => "solr",
        DatabaseType::Qdrant => "qdrant",
        DatabaseType::Milvus => "milvus",
        DatabaseType::Weaviate => "weaviate",
        DatabaseType::ChromaDb => "chromadb",
        DatabaseType::Etcd => "etcd",
        DatabaseType::Consul => "consul",
        DatabaseType::ZooKeeper => "zookeeper",
        DatabaseType::Nacos => "nacos",
        DatabaseType::Mqtt => "mqtt",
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
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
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
    // Advanced
    pub connect_timeout_secs: u64,
    pub query_timeout_secs: u64,
    pub connection_string: Option<String>,
    pub init_script: Option<String>,
}

/// Build a canonicalized `ConnectionConfig` preserving all SSH, SSL/TLS, and Advanced settings.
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
    cfg.host = draft.host.trim().to_string();
    cfg.port = draft.port;
    cfg.username = draft.username.trim().to_string();
    cfg.password = draft.password.clone();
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
            host: host.to_string(),
            port,
            username: username.to_string(),
            password: password.to_string(),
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

/// Delete a saved connection from DBX `Storage`.
pub async fn delete_connection_config(
    state: &Arc<AppState>,
    connection_id: &str,
) -> Result<Vec<ConnectionConfig>, String> {
    let mut all = state.storage.load_connections().await.unwrap_or_default();
    all.retain(|c| c.id != connection_id);
    state.storage.save_connections(&all).await?;
    state.configs.write().await.remove(connection_id);
    Ok(all)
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

    let db = probe
        .database
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| (probe.db_type == DatabaseType::Sqlite).then_some("main"));

    let outcome = state.get_or_create_pool(&probe_id, db).await;
    state.configs.write().await.remove(&probe_id);

    outcome.map(|_| format!("Connected in {} ms", started.elapsed().as_millis()))
}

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
        "GPUI SQLite Playground",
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

#[derive(Clone, Debug)]
pub struct ConnectionSchemaSnapshot {
    pub databases: Vec<DatabaseInfo>,
    pub active_database: String,
    pub schemas: Vec<String>,
    pub active_schema: Option<String>,
    pub tables: Vec<TableInfo>,
}

/// Connect directly via `dbx-core` and fetch databases, schemas, and tables (or collections/redis dbs) in-process.
pub async fn connect_and_load_schema(
    state: &Arc<AppState>,
    config: &ConnectionConfig,
) -> Result<ConnectionSchemaSnapshot, String> {
    state
        .configs
        .write()
        .await
        .insert(config.id.clone(), config.clone());

    if config.db_type == DatabaseType::Redis {
        state.get_or_create_pool(&config.id, None).await?;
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
        return Ok(ConnectionSchemaSnapshot {
            databases,
            active_database,
            schemas: Vec::new(),
            active_schema: None,
            tables: Vec::new(),
        });
    }

    if config.db_type == DatabaseType::MongoDb {
        state.get_or_create_pool(&config.id, None).await?;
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
        return Ok(ConnectionSchemaSnapshot {
            databases,
            active_database,
            schemas: Vec::new(),
            active_schema: None,
            tables,
        });
    }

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

    state.get_or_create_pool(&config.id, initial_db).await?;

    let databases = dbx_core::schema::list_databases_core(state, &config.id)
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

    let active_database = if let Some(db) = configured_db {
        db.to_string()
    } else if let Some(first) = databases.first() {
        first.name.clone()
    } else {
        "main".to_string()
    };

    let schemas = dbx_core::schema::list_schemas_core(state, &config.id, &active_database)
        .await
        .unwrap_or_default();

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
        Some(500),
        None,
        None,
        None,
    )
    .await
    .unwrap_or_default();

    Ok(ConnectionSchemaSnapshot {
        databases,
        active_database,
        schemas,
        active_schema,
        tables,
    })
}

/// Lazily load schemas & tables (or MongoDB collections) for a specific database node.
pub async fn load_database_tables(
    state: &Arc<AppState>,
    connection_id: &str,
    db_type: DatabaseType,
    database: &str,
) -> Result<(Vec<String>, Option<String>, Vec<TableInfo>), String> {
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
        return Ok((Vec::new(), None, tables));
    }

    let schemas = dbx_core::schema::list_schemas_core(state, connection_id, database)
        .await
        .unwrap_or_default();
    let active_schema = if schemas.iter().any(|s| s == "public") {
        Some("public".to_string())
    } else {
        schemas.first().cloned()
    };
    let tables = dbx_core::schema::list_tables_core(
        state,
        connection_id,
        database,
        active_schema.as_deref().unwrap_or(""),
        None,
        Some(500),
        None,
        None,
        None,
    )
    .await?;
    Ok((schemas, active_schema, tables))
}

/// Lazily load tables for a specific schema within a database.
pub async fn load_tables_for_schema(
    state: &Arc<AppState>,
    connection_id: &str,
    database: &str,
    schema: &str,
) -> Result<Vec<TableInfo>, String> {
    dbx_core::schema::list_tables_core(
        state,
        connection_id,
        database,
        schema,
        None,
        Some(500),
        None,
        None,
        None,
    )
    .await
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

/// Load full table structure (columns, indexes, foreign keys, and CREATE TABLE DDL) in-process.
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

/// Build an engine-appropriate EXPLAIN statement for the given SQL query.
pub fn build_explain_sql(db_type: DatabaseType, sql: &str) -> String {
    let trimmed = sql.trim().trim_end_matches(';');
    let upper = trimmed.to_ascii_uppercase();
    if upper.starts_with("EXPLAIN ") {
        return trimmed.to_string();
    }
    match db_type {
        DatabaseType::Sqlite => format!("EXPLAIN QUERY PLAN {trimmed}"),
        DatabaseType::Postgres => format!("EXPLAIN (COSTS, VERBOSE) {trimmed}"),
        DatabaseType::Mysql => format!("EXPLAIN {trimmed}"),
        DatabaseType::DuckDb => format!("EXPLAIN {trimmed}"),
        _ => format!("EXPLAIN {trimmed}"),
    }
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
    let explain_stmt = build_explain_sql(db_type, sql);
    let result = execute_sql(state, connection_id, database, schema, &explain_stmt, None, 2000).await?;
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

pub async fn redis_delete_key(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    key_raw: &str,
) -> Result<(), String> {
    dbx_core::redis_ops::redis_delete_key_in_db_core(state, connection_id, db, key_raw).await
}

pub async fn redis_execute_command(
    state: &Arc<AppState>,
    connection_id: &str,
    db: u32,
    command: &str,
) -> Result<RedisCommandResult, String> {
    dbx_core::redis_ops::redis_execute_command_core(state, connection_id, db, command, false).await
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
                host: "10.0.1.50".to_string(),
                port: 5432,
                username: "analyst".to_string(),
                password: "secret".to_string(),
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
}
