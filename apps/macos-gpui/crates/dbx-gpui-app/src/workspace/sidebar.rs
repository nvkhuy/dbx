//! Sidebar port: `AppSidebar.vue` (header + endpoint footer), `ConnectionTree.vue` (search row,
//! virtual tree) and `TreeItem.vue` (row), with the node model and loaders of V1
//! `connectionStore` (`loadDatabases`, `loadSchemas`, `loadTables`, `loadObjectGroupChildren`,
//! `loadTableGroups`, `loadColumns`, ...).
//!
//! Unlike the old single-active-connection tree, every connection keeps its own lazily loaded
//! subtree, so several connections can be expanded at once exactly like V1. Interactions that
//! need the workspace's "active context" (open table, new query, context-menu actions) first
//! adopt the clicked node's connection/database/schema.

use std::collections::{HashMap, HashSet};

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_gpui_ui::fonts::{WEIGHT_TREE_CONNECTION, WEIGHT_TREE_OBJECT};
use dbx_gpui_ui::v1ui::{TEXT_XS, connection_badge};
use dbx_gpui_ui::{
    ContextMenuItem, ContextMenuState, DbxIcon, DbxTheme, db_logo, lucide, with_alpha,
};
use dbx_types::types::{ColumnInfo, TableInfo};
use gpui::{
    AnyElement, Context, MouseButton, MouseDownEvent, Rgba, ScrollStrategy, SharedString,
    UniformListScrollHandle, Window, div, prelude::*, px, rgb, uniform_list,
};
use gpui_tokio::Tokio;

use super::{ContextMenuTarget, DbxWorkspace};
use crate::core_bridge::{
    ConnectionSchemaSnapshot, DbxCoreGlobal, connect_and_load_schema, db_logo_key_for_config,
    load_database_tables, load_table_columns,
};
use crate::transfer_view::TransferSubTab;

/// V1 `SIDEBAR_TREE_ROW_HEIGHT_DEFAULT` (`min-h-7`).
const ROW_HEIGHT_MIN: f32 = 28.0;
/// V1 renders trees below this size without the virtual scroller, so rows take their
/// natural height (`py-1` + label line-height 1.5).
const VIRTUALIZE_THRESHOLD: usize = 500;

fn tree_row_height(font_size: f32, row_count: usize) -> f32 {
    if row_count >= VIRTUALIZE_THRESHOLD {
        ROW_HEIGHT_MIN
    } else {
        ROW_HEIGHT_MIN.max((font_size * 1.5).round() + 8.0)
    }
}

/// Node kinds, named after V1 `TreeNode["type"]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum TreeKind {
    Database,
    Schema,
    GroupTables,
    GroupViews,
    GroupMaterializedViews,
    GroupProcedures,
    GroupFunctions,
    PostgresAggregateFunctions,
    GroupSequences,
    GroupTypes,
    GroupTriggers,
    GroupEvents,
    GroupDatabaseIndexes,
    GroupSynonyms,
    GroupPackages,
    GroupExtensions,
    GroupEventTriggers,
    UserAdmin,
    Table,
    View,
    MaterializedView,
    Procedure,
    Function,
    Sequence,
    Type,
    Trigger,
    Event,
    Index,
    Synonym,
    Package,
    Extension,
    EventTrigger,
    GroupColumns,
    GroupIndexes,
    GroupFkeys,
    GroupTableTriggers,
    Column,
    TableIndex,
    Fkey,
    TableTrigger,
    RedisDb,
    MongoDb,
    MongoCollection,
    ElasticsearchIndex,
    MqNamespace,
    Message,
}

impl TreeKind {
    fn is_group(self) -> bool {
        matches!(
            self,
            TreeKind::GroupTables
                | TreeKind::GroupViews
                | TreeKind::GroupMaterializedViews
                | TreeKind::GroupProcedures
                | TreeKind::GroupFunctions
                | TreeKind::GroupSequences
                | TreeKind::GroupTypes
                | TreeKind::GroupTriggers
                | TreeKind::GroupEvents
                | TreeKind::GroupDatabaseIndexes
                | TreeKind::GroupSynonyms
                | TreeKind::GroupPackages
                | TreeKind::GroupColumns
                | TreeKind::GroupIndexes
                | TreeKind::GroupFkeys
                | TreeKind::GroupTableTriggers
        )
    }

    fn expandable(self) -> bool {
        matches!(
            self,
            TreeKind::Database
                | TreeKind::Schema
                | TreeKind::GroupExtensions
                | TreeKind::GroupEventTriggers
                | TreeKind::Table
                | TreeKind::MongoDb
        ) || self.is_group()
    }

    /// Object type keys passed to `list_objects_core` for an object group.
    fn object_types(self) -> Option<(&'static str, TreeKind)> {
        Some(match self {
            TreeKind::GroupViews => ("VIEW", TreeKind::View),
            TreeKind::GroupMaterializedViews => ("MATERIALIZED_VIEW", TreeKind::MaterializedView),
            TreeKind::GroupProcedures => ("PROCEDURE", TreeKind::Procedure),
            TreeKind::GroupFunctions => ("FUNCTION", TreeKind::Function),
            TreeKind::GroupSequences => ("SEQUENCE", TreeKind::Sequence),
            TreeKind::GroupTypes => ("TYPE", TreeKind::Type),
            TreeKind::GroupTriggers => ("TRIGGER", TreeKind::Trigger),
            TreeKind::GroupEvents => ("EVENT", TreeKind::Event),
            TreeKind::GroupDatabaseIndexes => ("INDEX", TreeKind::Index),
            TreeKind::GroupSynonyms => ("SYNONYM", TreeKind::Synonym),
            TreeKind::GroupPackages => ("PACKAGE", TreeKind::Package),
            _ => return None,
        })
    }
}

/// `getIconInfo` in TreeItem.vue: Lucide icon + Tailwind color.
fn tree_icon(kind: TreeKind, expanded: bool, theme: &DbxTheme) -> (&'static str, Rgba) {
    const AMBER_400: u32 = 0xfbbf24;
    const AMBER_500: u32 = 0xf59e0b;
    const YELLOW_500: u32 = 0xeab308;
    const GREEN_400: u32 = 0x4ade80;
    const GREEN_500: u32 = 0x22c55e;
    const EMERALD_400: u32 = 0x34d399;
    const EMERALD_500: u32 = 0x10b981;
    const PURPLE_500: u32 = 0xa855f7;
    const INDIGO_500: u32 = 0x6366f1;
    const BLUE_300: u32 = 0x93c5fd;
    const BLUE_400: u32 = 0x60a5fa;
    const BLUE_500: u32 = 0x3b82f6;
    const VIOLET_400: u32 = 0xa78bfa;
    const VIOLET_500: u32 = 0x8b5cf6;
    const ORANGE_300: u32 = 0xfdba74;
    const ORANGE_400: u32 = 0xfb923c;
    const SKY_400: u32 = 0x38bdf8;
    const SKY_500: u32 = 0x0ea5e9;
    const CYAN_500: u32 = 0x06b6d4;
    const RED_400: u32 = 0xf87171;
    let c = |hex: u32| rgb(hex);
    match kind {
        TreeKind::Database | TreeKind::MongoDb => ("database", c(YELLOW_500)),
        TreeKind::Schema => ("folder-open", c(AMBER_500)),
        TreeKind::GroupTables | TreeKind::Table => ("table", c(GREEN_500)),
        TreeKind::GroupViews | TreeKind::View => ("eye", c(PURPLE_500)),
        TreeKind::GroupMaterializedViews | TreeKind::MaterializedView => ("eye", c(INDIGO_500)),
        TreeKind::GroupProcedures | TreeKind::Procedure => ("scroll-text", c(BLUE_500)),
        TreeKind::GroupFunctions | TreeKind::Function | TreeKind::PostgresAggregateFunctions => {
            ("braces", c(AMBER_500))
        }
        TreeKind::GroupSequences | TreeKind::Sequence => ("list-tree", c(EMERALD_500)),
        TreeKind::GroupTypes | TreeKind::Type => ("braces", c(VIOLET_500)),
        TreeKind::GroupTriggers | TreeKind::GroupTableTriggers => ("zap", c(ORANGE_400)),
        TreeKind::Trigger | TreeKind::TableTrigger => ("zap", c(ORANGE_300)),
        TreeKind::GroupEvents | TreeKind::Event => ("clock", c(ORANGE_400)),
        TreeKind::GroupDatabaseIndexes | TreeKind::Index | TreeKind::TableIndex => {
            ("key", c(AMBER_400))
        }
        TreeKind::GroupIndexes => ("key", c(AMBER_500)),
        TreeKind::GroupSynonyms | TreeKind::Synonym => ("link-2", c(SKY_500)),
        TreeKind::GroupPackages | TreeKind::Package => ("package", c(CYAN_500)),
        TreeKind::GroupExtensions | TreeKind::GroupEventTriggers => ("package", c(VIOLET_500)),
        TreeKind::Extension | TreeKind::EventTrigger => ("package", c(VIOLET_400)),
        TreeKind::GroupColumns => ("list-tree", c(GREEN_400)),
        TreeKind::GroupFkeys => ("link", c(BLUE_400)),
        TreeKind::Fkey => ("link", c(BLUE_300)),
        TreeKind::Column => ("columns-3", theme.v1.muted_foreground),
        TreeKind::UserAdmin => ("users-round", theme.v1.primary),
        TreeKind::RedisDb => ("database", c(RED_400)),
        TreeKind::MongoCollection => ("table", c(GREEN_400)),
        TreeKind::ElasticsearchIndex => ("table", c(EMERALD_400)),
        TreeKind::MqNamespace => ("folder-open", c(SKY_400)),
        TreeKind::Message => {
            let _ = expanded;
            ("database", theme.v1.muted_foreground)
        }
    }
}

/// One loaded tree node (V1 `TreeNode`).
#[derive(Clone, Debug)]
pub(super) struct TreeNode {
    pub id: String,
    pub kind: TreeKind,
    pub label: SharedString,
    pub conn_id: String,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub comment: Option<SharedString>,
    /// `objectCount` shown after a group's children load.
    pub count: Option<usize>,
    /// `None` until loaded.
    pub children: Option<Vec<String>>,
    pub loading: bool,
    pub column: Option<ColumnInfo>,
    pub is_default: bool,
}

/// Child description produced by an async loader; ids/context are derived from the parent.
#[derive(Clone, Debug)]
struct NodeSpec {
    key: String,
    kind: TreeKind,
    label: String,
    comment: Option<String>,
    database: Option<String>,
    schema: Option<String>,
    table: Option<String>,
    column: Option<ColumnInfo>,
    is_default: bool,
    /// Children known at load time (e.g. a database's tables for schema-less engines).
    preloaded: Option<Vec<NodeSpec>>,
}

impl NodeSpec {
    fn new(key: impl Into<String>, kind: TreeKind, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            kind,
            label: label.into(),
            comment: None,
            database: None,
            schema: None,
            table: None,
            column: None,
            is_default: false,
            preloaded: None,
        }
    }
    fn comment(mut self, c: Option<String>) -> Self {
        self.comment = c.filter(|c| !c.trim().is_empty());
        self
    }
}

/// Pending "reveal in sidebar" walk (tab restore / Locate): each finished load advances it.
#[derive(Clone, Debug)]
pub(super) struct RevealTarget {
    pub conn_id: String,
    pub database: String,
    pub schema: Option<String>,
    pub table: Option<String>,
}

#[derive(Default)]
pub(super) struct SidebarTree {
    pub reveal: Option<RevealTarget>,
    pub nodes: HashMap<String, TreeNode>,
    /// Top-level children per connection id.
    pub conn_children: HashMap<String, Vec<String>>,
    pub expanded: HashSet<String>,
    pub loading_conns: HashSet<String>,
    /// Connections opened in the background (V1 `ensureConnected`): connect without expanding.
    pub quiet_connects: HashSet<String>,
    pub selected: Option<String>,
    pub regex_mode: bool,
    pub connected_only: bool,
    pub import_export_open: bool,
    pub scroll: UniformListScrollHandle,
}

impl SidebarTree {
    fn forget_connection(&mut self, conn_id: &str) {
        self.conn_children.remove(conn_id);
        let prefix = format!("{conn_id}:");
        self.nodes.retain(|id, _| !id.starts_with(&prefix));
        self.expanded.retain(|id| !id.starts_with(&prefix));
    }

    fn insert_children(&mut self, parent: Option<&TreeNode>, conn_id: &str, specs: Vec<NodeSpec>) -> Vec<String> {
        let mut ids = Vec::with_capacity(specs.len());
        for spec in specs {
            let id = match parent {
                Some(p) => format!("{}:{}", p.id, spec.key),
                None => format!("{conn_id}:{}", spec.key),
            };
            let database = spec.database.clone().or_else(|| parent.and_then(|p| p.database.clone()));
            let schema = spec.schema.clone().or_else(|| parent.and_then(|p| p.schema.clone()));
            let table = spec.table.clone().or_else(|| parent.and_then(|p| p.table.clone()));
            let mut node = TreeNode {
                id: id.clone(),
                kind: spec.kind,
                label: spec.label.clone().into(),
                conn_id: conn_id.to_string(),
                database,
                schema,
                table,
                comment: spec.comment.clone().map(Into::into),
                count: None,
                children: None,
                loading: false,
                column: spec.column.clone(),
                is_default: spec.is_default,
            };
            if let Some(pre) = spec.preloaded {
                let count = pre.len();
                let snapshot = node.clone();
                let child_ids = self.insert_children(Some(&snapshot), conn_id, pre);
                node.children = Some(child_ids);
                if node.kind.is_group() {
                    node.count = Some(count);
                }
            }
            self.nodes.insert(id.clone(), node);
            ids.push(id);
        }
        ids
    }
}

/// A flattened, visible row.
#[derive(Clone, Debug)]
enum RowRef {
    Group(String),
    Connection(String),
    Node(String),
}

#[derive(Clone, Debug)]
struct FlatRow {
    row: RowRef,
    depth: usize,
}

// --- V1 engine rules -------------------------------------------------------------------------

/// `sidebarObjectKindsForDatabase` (databaseObjectCapabilities.ts).
fn object_group_kinds(db_type: DatabaseType) -> Vec<TreeKind> {
    use TreeKind::*;
    let key = db_type.as_str();
    let kinds: &[&str] = match key {
        "postgres" | "gaussdb" | "opengauss" | "vastbase" => {
            &["TABLE", "VIEW", "MATERIALIZED_VIEW", "PROCEDURE", "FUNCTION", "SEQUENCE", "TYPE"]
        }
        "kwdb" => &["TABLE", "VIEW", "MATERIALIZED_VIEW", "PROCEDURE", "FUNCTION", "SEQUENCE"],
        "kingbase" => &[
            "TABLE", "VIEW", "MATERIALIZED_VIEW", "PROCEDURE", "FUNCTION", "TRIGGER", "SEQUENCE", "TYPE",
        ],
        "highgo" | "uxdb" | "redshift" => {
            &["TABLE", "VIEW", "MATERIALIZED_VIEW", "PROCEDURE", "FUNCTION"]
        }
        "oracle" | "oceanbase-oracle" => &[
            "TABLE", "VIEW", "MATERIALIZED_VIEW", "PROCEDURE", "FUNCTION", "TRIGGER", "SEQUENCE",
            "INDEX", "SYNONYM", "PACKAGE", "TYPE",
        ],
        "dameng" => &[
            "TABLE", "VIEW", "MATERIALIZED_VIEW", "PROCEDURE", "FUNCTION", "TRIGGER", "SEQUENCE",
            "INDEX", "PACKAGE", "TYPE",
        ],
        "mysql" | "tidb" | "oceanbase" | "goldendb" | "gbase" => {
            &["TABLE", "VIEW", "PROCEDURE", "FUNCTION", "TRIGGER", "EVENT"]
        }
        "sqlite" | "rqlite" | "turso" | "cloudflare-d1" | "duckdb" | "clickhouse" | "doris"
        | "gbase8s" | "kyuubi" | "impala" | "spark" | "trino" | "prestosql" => &["TABLE", "VIEW"],
        "starrocks" => &["TABLE", "VIEW", "MATERIALIZED_VIEW"],
        _ => &["TABLE", "VIEW", "PROCEDURE", "FUNCTION"],
    };
    // `groupDefs` order in lib/table/tableTree.ts.
    let order: &[(&str, TreeKind)] = &[
        ("TABLE", GroupTables),
        ("VIEW", GroupViews),
        ("MATERIALIZED_VIEW", GroupMaterializedViews),
        ("PROCEDURE", GroupProcedures),
        ("FUNCTION", GroupFunctions),
        ("TRIGGER", GroupTriggers),
        ("EVENT", GroupEvents),
        ("SEQUENCE", GroupSequences),
        ("INDEX", GroupDatabaseIndexes),
        ("SYNONYM", GroupSynonyms),
        ("PACKAGE", GroupPackages),
        ("TYPE", GroupTypes),
    ];
    order
        .iter()
        .filter(|(k, _)| kinds.contains(k))
        .map(|(_, kind)| *kind)
        .collect()
}

fn is_postgres_like(db_type: DatabaseType) -> bool {
    matches!(
        db_type.as_str(),
        "postgres" | "gaussdb" | "opengauss" | "kingbase" | "highgo" | "uxdb" | "vastbase" | "kwdb"
    )
}

/// `SYSTEM_DATABASE_RULES` (visibleDatabases.ts).
fn is_system_database(db_type: DatabaseType, name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    match db_type.as_str() {
        "mysql" | "doris" | "starrocks" | "goldendb" | "gbase" | "manticoresearch" => {
            matches!(n.as_str(), "information_schema" | "mysql" | "performance_schema" | "sys")
        }
        "postgres" | "gaussdb" | "kwdb" | "opengauss" | "questdb" | "kingbase" | "highgo"
        | "uxdb" | "vastbase" | "redshift" => matches!(n.as_str(), "template0" | "template1"),
        "clickhouse" => matches!(n.as_str(), "information_schema" | "system"),
        "sqlserver" => matches!(n.as_str(), "master" | "model" | "msdb" | "tempdb"),
        "mongodb" => matches!(n.as_str(), "admin" | "config" | "local"),
        _ => false,
    }
}

/// `connectionObjectTreeQuerySchema`: schema-less engines query with the database name
/// (MySQL family) or an empty schema (file databases).
fn query_schema(db_type: DatabaseType, database: &str, schema: Option<&str>) -> String {
    if let Some(s) = schema {
        return s.to_string();
    }
    match db_type.as_str() {
        "sqlite" | "rqlite" | "turso" | "cloudflare-d1" | "duckdb" => String::new(),
        _ => database.to_string(),
    }
}

fn group_label(kind: TreeKind) -> &'static str {
    match kind {
        TreeKind::GroupTables => "Tables",
        TreeKind::GroupViews => "Views",
        TreeKind::GroupMaterializedViews => "Materialized Views",
        TreeKind::GroupProcedures => "Procedures",
        TreeKind::GroupFunctions => "Functions",
        TreeKind::PostgresAggregateFunctions => "Aggregate Functions",
        TreeKind::GroupSequences => "Sequences",
        TreeKind::GroupTypes => "Types",
        TreeKind::GroupTriggers | TreeKind::GroupTableTriggers => "Triggers",
        TreeKind::GroupEvents => "Events",
        TreeKind::GroupDatabaseIndexes | TreeKind::GroupIndexes => "Indexes",
        TreeKind::GroupSynonyms => "Synonyms",
        TreeKind::GroupPackages => "Packages",
        TreeKind::GroupExtensions => "Extensions",
        TreeKind::GroupEventTriggers => "Event Triggers",
        TreeKind::GroupColumns => "Columns",
        TreeKind::GroupFkeys => "Foreign Keys",
        TreeKind::UserAdmin => "Users & Privileges",
        _ => "",
    }
}

fn group_key(kind: TreeKind) -> &'static str {
    match kind {
        TreeKind::GroupTables => "__tables",
        TreeKind::GroupViews => "__views",
        TreeKind::GroupMaterializedViews => "__materialized_views",
        TreeKind::GroupProcedures => "__procedures",
        TreeKind::GroupFunctions => "__functions",
        TreeKind::PostgresAggregateFunctions => "__aggregate_functions",
        TreeKind::GroupSequences => "__sequences",
        TreeKind::GroupTypes => "__types",
        TreeKind::GroupTriggers => "__triggers",
        TreeKind::GroupEvents => "__events",
        TreeKind::GroupDatabaseIndexes => "__indexes",
        TreeKind::GroupSynonyms => "__synonyms",
        TreeKind::GroupPackages => "__packages",
        TreeKind::GroupExtensions => "__extensions",
        TreeKind::GroupEventTriggers => "__event_triggers",
        TreeKind::GroupColumns => "__columns",
        TreeKind::GroupIndexes => "__indexes",
        TreeKind::GroupFkeys => "__fkeys",
        TreeKind::GroupTableTriggers => "__triggers",
        TreeKind::UserAdmin => "__user_admin",
        _ => "__group",
    }
}

/// `buildObjectGroupPlaceholderNodes` (+ Postgres aggregate functions after Functions).
fn group_placeholders(db_type: DatabaseType) -> Vec<NodeSpec> {
    let mut out = Vec::new();
    for kind in object_group_kinds(db_type) {
        out.push(NodeSpec::new(group_key(kind), kind, group_label(kind)));
        if kind == TreeKind::GroupFunctions && db_type.as_str() == "postgres" {
            let k = TreeKind::PostgresAggregateFunctions;
            out.push(NodeSpec::new(group_key(k), k, group_label(k)));
        }
    }
    out
}

fn table_specs(tables: &[TableInfo]) -> Vec<NodeSpec> {
    tables
        .iter()
        .filter(|t| t.parent_name.is_none())
        .map(|t| {
            let upper = t.table_type.to_ascii_uppercase();
            let kind = if upper.contains("MATERIALIZED") {
                TreeKind::MaterializedView
            } else if upper.contains("VIEW") {
                TreeKind::View
            } else {
                TreeKind::Table
            };
            let mut spec = NodeSpec::new(&t.name, kind, &t.name).comment(t.comment.clone());
            spec.table = Some(t.name.clone());
            spec
        })
        .collect()
}

// --- Async loading ---------------------------------------------------------------------------

enum LoadResult {
    Children(Vec<NodeSpec>),
    Failed(String),
}

async fn load_node_children(
    state: std::sync::Arc<dbx_core::connection::AppState>,
    db_type: DatabaseType,
    node: TreeNode,
) -> LoadResult {
    let conn = node.conn_id.as_str();
    let database = node.database.clone().unwrap_or_default();
    let qschema = query_schema(db_type, &database, node.schema.as_deref());
    let result: Result<Vec<NodeSpec>, String> = async {
        match node.kind {
            TreeKind::Database | TreeKind::MongoDb => {
                let (schemas, comments, _active_schema, tables, _objects) =
                    load_database_tables(&state, conn, db_type, &database).await?;
                if db_type == DatabaseType::MongoDb {
                    return Ok(tables
                        .iter()
                        .map(|t| {
                            let mut s = NodeSpec::new(&t.name, TreeKind::MongoCollection, &t.name);
                            s.table = Some(t.name.clone());
                            s
                        })
                        .collect());
                }
                if !schemas.is_empty() {
                    let mut out: Vec<NodeSpec> = schemas
                        .iter()
                        .map(|s| {
                            let mut spec = NodeSpec::new(s, TreeKind::Schema, s)
                                .comment(comments.get(s).cloned());
                            spec.schema = Some(s.clone());
                            spec
                        })
                        .collect();
                    if is_postgres_like(db_type) {
                        for k in [TreeKind::GroupExtensions, TreeKind::GroupEventTriggers] {
                            out.push(NodeSpec::new(group_key(k), k, group_label(k)));
                        }
                    }
                    return Ok(out);
                }
                // Schema-less engines: object groups directly under the database, with the
                // already loaded tables/views prefilled.
                let mut groups = group_placeholders(db_type);
                for g in groups.iter_mut() {
                    let want_view = g.kind == TreeKind::GroupViews;
                    if g.kind == TreeKind::GroupTables || want_view {
                        let specs: Vec<NodeSpec> = table_specs(&tables)
                            .into_iter()
                            .filter(|s| (s.kind == TreeKind::View) == want_view)
                            .collect();
                        g.preloaded = Some(specs);
                    }
                }
                Ok(groups)
            }
            TreeKind::Schema => Ok(group_placeholders(db_type)),
            TreeKind::GroupTables => {
                let tables = dbx_core::schema::list_tables_core(
                    &state,
                    conn,
                    &database,
                    &qschema,
                    None,
                    None,
                    None,
                    Some(&["TABLE".to_string()]),
                    None,
                )
                .await?;
                Ok(table_specs(&tables)
                    .into_iter()
                    .filter(|s| s.kind == TreeKind::Table)
                    .collect())
            }
            kind if kind.object_types().is_some() => {
                let (object_type, child_kind) = kind.object_types().unwrap();
                let objects = dbx_core::schema::list_objects_core(
                    &state,
                    conn,
                    &database,
                    &qschema,
                    None,
                    None,
                    None,
                    Some(&[object_type.to_string()]),
                    None,
                )
                .await?;
                Ok(objects
                    .iter()
                    .map(|o| {
                        let label = o.name.clone();
                        let key = match &o.signature {
                            Some(sig) if !sig.is_empty() => format!("{}({sig})", o.name),
                            _ => o.name.clone(),
                        };
                        let mut s = NodeSpec::new(key, child_kind, label).comment(o.comment.clone());
                        if matches!(child_kind, TreeKind::View | TreeKind::MaterializedView) {
                            s.table = Some(o.name.clone());
                        }
                        s
                    })
                    .collect())
            }
            TreeKind::GroupExtensions => {
                let exts = dbx_core::schema::list_extensions_core(&state, conn, &database, None)
                    .await?;
                Ok(exts
                    .iter()
                    .map(|e| {
                        NodeSpec::new(&e.name, TreeKind::Extension, &e.name)
                            .comment(Some(e.version.clone()))
                    })
                    .collect())
            }
            TreeKind::GroupEventTriggers => {
                let triggers =
                    dbx_core::schema::list_event_triggers_core(&state, conn, &database).await?;
                Ok(triggers
                    .iter()
                    .map(|t| NodeSpec::new(&t.name, TreeKind::EventTrigger, &t.name))
                    .collect())
            }
            TreeKind::Table => {
                // `loadTableGroups`: Columns, Indexes, Foreign Keys, Triggers.
                let mut out = vec![NodeSpec::new(
                    "__columns",
                    TreeKind::GroupColumns,
                    group_label(TreeKind::GroupColumns),
                )];
                if db_type != DatabaseType::MongoDb {
                    for k in [TreeKind::GroupIndexes, TreeKind::GroupFkeys, TreeKind::GroupTableTriggers] {
                        out.push(NodeSpec::new(group_key(k), k, group_label(k)));
                    }
                }
                Ok(out)
            }
            TreeKind::GroupColumns => {
                let table = node.table.clone().unwrap_or_default();
                let cols = load_table_columns(&state, conn, &database, &qschema, &table).await?;
                Ok(cols
                    .into_iter()
                    .map(|c| {
                        let mut s = NodeSpec::new(&c.name, TreeKind::Column, &c.name)
                            .comment(c.comment.clone());
                        s.column = Some(c);
                        s
                    })
                    .collect())
            }
            TreeKind::GroupIndexes => {
                let table = node.table.clone().unwrap_or_default();
                let idx = dbx_core::schema::list_indexes_core(&state, conn, &database, &qschema, &table)
                    .await?;
                Ok(idx
                    .iter()
                    .map(|i| {
                        NodeSpec::new(&i.name, TreeKind::TableIndex, &i.name)
                            .comment(Some(i.columns.join(", ")))
                    })
                    .collect())
            }
            TreeKind::GroupFkeys => {
                let table = node.table.clone().unwrap_or_default();
                let fks =
                    dbx_core::schema::list_foreign_keys_core(&state, conn, &database, &qschema, &table)
                        .await?;
                Ok(fks
                    .iter()
                    .map(|f| {
                        NodeSpec::new(format!("{}:{}", f.name, f.column), TreeKind::Fkey, &f.name)
                            .comment(Some(format!("{} → {}.{}", f.column, f.ref_table, f.ref_column)))
                    })
                    .collect())
            }
            TreeKind::GroupTableTriggers => {
                let table = node.table.clone().unwrap_or_default();
                let trg = dbx_core::schema::list_triggers_core(&state, conn, &database, &qschema, &table)
                    .await?;
                Ok(trg
                    .iter()
                    .map(|t| {
                        NodeSpec::new(&t.name, TreeKind::TableTrigger, &t.name)
                            .comment(Some(format!("{} {}", t.timing, t.event)))
                    })
                    .collect())
            }
            _ => Ok(Vec::new()),
        }
    }
    .await;
    match result {
        Ok(children) => LoadResult::Children(children),
        Err(e) => LoadResult::Failed(e),
    }
}

/// Top-level connection children from the connect snapshot (`loadDatabases`).
fn connection_children(conn: &ConnectionConfig, snapshot: &ConnectionSchemaSnapshot) -> Vec<NodeSpec> {
    let db_type = conn.db_type;
    match db_type {
        DatabaseType::Elasticsearch => snapshot
            .tables
            .iter()
            .map(|t| {
                let mut s = NodeSpec::new(&t.name, TreeKind::ElasticsearchIndex, &t.name);
                s.table = Some(t.name.clone());
                s
            })
            .collect(),
        DatabaseType::Redis => snapshot
            .databases
            .iter()
            .map(|d| {
                let mut s = NodeSpec::new(&d.name, TreeKind::RedisDb, &d.name).comment(d.comment.clone());
                s.database = Some(d.name.clone());
                s
            })
            .collect(),
        DatabaseType::MessageQueue => snapshot
            .databases
            .iter()
            .map(|d| {
                let mut s = NodeSpec::new(&d.name, TreeKind::MqNamespace, &d.name);
                s.database = Some(d.name.clone());
                s
            })
            .collect(),
        _ => {
            let kind = if db_type == DatabaseType::MongoDb { TreeKind::MongoDb } else { TreeKind::Database };
            let default_db = conn.database.as_deref().filter(|d| !d.is_empty());
            let mut out: Vec<NodeSpec> = snapshot
                .databases
                .iter()
                .filter(|d| !is_system_database(db_type, &d.name))
                .map(|d| {
                    let mut s = NodeSpec::new(&d.name, kind, &d.name);
                    s.database = Some(d.name.clone());
                    s.is_default = default_db == Some(d.name.as_str());
                    s
                })
                .collect();
            if db_type != DatabaseType::Sqlite && db_type != DatabaseType::MongoDb {
                let k = TreeKind::UserAdmin;
                out.push(NodeSpec::new(group_key(k), k, group_label(k)));
            }
            out
        }
    }
}

// --- Workspace integration -------------------------------------------------------------------

impl DbxWorkspace {
    /// Connect (if needed) and expand a connection row (V1 `toggleConnection`).
    pub(super) fn tree_toggle_connection(&mut self, conn_id: &str, cx: &mut Context<Self>) {
        if self.expanded_connections.contains(conn_id) {
            self.expanded_connections.remove(conn_id);
            cx.notify();
            return;
        }
        self.expanded_connections.insert(conn_id.to_string());
        if !self.tree.conn_children.contains_key(conn_id) {
            if let Some(conn) = self.connections.iter().find(|c| c.id == conn_id).cloned() {
                self.tree_connect(conn, cx);
            }
        }
        cx.notify();
    }

    /// `ensureConnected` + `loadDatabases` for one connection.
    /// Connect without expanding the connection in the tree (V1 `connectionStore.ensureConnected`).
    pub(super) fn tree_connect_quiet(&mut self, config: ConnectionConfig, cx: &mut Context<Self>) {
        if self.tree.conn_children.contains_key(&config.id) || self.tree.loading_conns.contains(&config.id) {
            return;
        }
        if !self.expanded_connections.contains(&config.id) {
            self.tree.quiet_connects.insert(config.id.clone());
        }
        self.tree_connect(config, cx);
    }

    pub(super) fn tree_connect(&mut self, config: ConnectionConfig, cx: &mut Context<Self>) {
        if !self.tree.loading_conns.insert(config.id.clone()) {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        self.connecting = true;
        self.status_message = SharedString::from(format!("Connecting to {}...", config.name));
        cx.notify();
        let task = Tokio::spawn(cx, async move {
            let snapshot = connect_and_load_schema(&state, &config).await;
            (config, snapshot)
        });
        cx.spawn(async move |this, cx| {
            let Ok((config, snapshot)) = task.await else {
                return;
            };
            let _ = this.update(cx, |ws, cx| {
                ws.tree.loading_conns.remove(&config.id);
                ws.connecting = false;
                match snapshot {
                    Ok(snapshot) => {
                        ws.tree.forget_connection(&config.id);
                        let specs = connection_children(&config, &snapshot);
                        let ids = ws.tree.insert_children(None, &config.id, specs);
                        ws.tree.conn_children.insert(config.id.clone(), ids);
                        if !ws.tree.quiet_connects.remove(&config.id) {
                            ws.expanded_connections.insert(config.id.clone());
                        }
                        ws.adopt_connection_snapshot(config, snapshot, cx);
                        ws.tree_continue_reveal(cx);
                    }
                    Err(err) => {
                        ws.tree.quiet_connects.remove(&config.id);
                        ws.expanded_connections.remove(&config.id);
                        ws.status_message = SharedString::from(format!("Connect error: {err}"));
                        ws.show_toast(format!("Connect error: {err}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Mirror a fresh connect snapshot into the workspace's active context (editors, footer).
    fn adopt_connection_snapshot(
        &mut self,
        config: ConnectionConfig,
        snapshot: ConnectionSchemaSnapshot,
        cx: &mut Context<Self>,
    ) {
        self.connected_ids.insert(config.id.clone());
        self.active_connection_id = Some(config.id.clone());
        if let Some(ver) = snapshot.server_version.clone() {
            self.server_versions.insert(config.id.clone(), ver);
        }
        self.databases = snapshot.databases;
        self.active_database = Some(snapshot.active_database.clone());
        self.schemas = snapshot.schemas;
        self.schema_comments = snapshot.schema_comments;
        self.active_schema = snapshot.active_schema;
        self.tables = snapshot.tables;
        self.schema_objects = snapshot.objects;
        self.table_columns.clear();
        self.sync_welcome(cx);
        if !matches!(
            config.db_type,
            DatabaseType::Redis | DatabaseType::MongoDb | DatabaseType::Elasticsearch | DatabaseType::MessageQueue
        ) {
            let dialect = crate::core_bridge::sql_dialect_for_config(&config);
            for tab in &self.tabs {
                if let super::TabContent::Sql { editor, .. } = &tab.content {
                    editor.update(cx, |ed, cx| ed.set_dialect(dialect, cx));
                }
            }
            self.sync_schema_to_editors(cx);
        }
        self.status_message = SharedString::from(format!(
            "Connected to {} • {}",
            config.name, snapshot.active_database
        ));
    }

    pub(super) fn tree_forget_connection(&mut self, conn_id: &str) {
        self.tree.forget_connection(conn_id);
    }

    /// Reload a connection's subtree (`refreshTree` / connection Refresh).
    pub(super) fn tree_refresh_connection(&mut self, conn_id: &str, cx: &mut Context<Self>) {
        if let Some(conn) = self.connections.iter().find(|c| c.id == conn_id).cloned() {
            self.tree.forget_connection(conn_id);
            self.tree_connect(conn, cx);
        }
    }

    /// Reload every connected subtree (sidebar header Refresh).
    fn tree_refresh_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.tree.conn_children.keys().cloned().collect();
        for id in ids {
            self.tree_refresh_connection(&id, cx);
        }
        self.refresh_connections(cx);
    }

    /// Drop a node's loaded children and load again (`refreshChildren`).
    pub(super) fn tree_reload_node(&mut self, id: &str, cx: &mut Context<Self>) {
        let prefix = format!("{id}:");
        self.tree.nodes.retain(|k, _| !k.starts_with(&prefix));
        if let Some(n) = self.tree.nodes.get_mut(id) {
            n.children = None;
            n.count = None;
        }
        self.tree.expanded.insert(id.to_string());
        self.tree_load(id, cx);
    }

    fn tree_toggle_node(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(node) = self.tree.nodes.get(id) else {
            return;
        };
        if !node.kind.expandable() {
            return;
        }
        if self.tree.expanded.remove(id) {
            cx.notify();
            return;
        }
        self.tree.expanded.insert(id.to_string());
        if node.children.is_none() {
            self.tree_load(id, cx);
        }
        cx.notify();
    }

    pub(super) fn tree_load(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(node) = self.tree.nodes.get_mut(id) else {
            return;
        };
        if node.loading {
            return;
        }
        node.loading = true;
        let node = node.clone();
        let Some(db_type) = self.connections.iter().find(|c| c.id == node.conn_id).map(|c| c.db_type) else {
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, load_node_children(state, db_type, node.clone()));
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            let Ok(result) = task.await else {
                return;
            };
            let _ = this.update(cx, |ws, cx| {
                let Some(current) = ws.tree.nodes.get(&id).cloned() else {
                    return;
                };
                let specs = match result {
                    LoadResult::Children(specs) => specs,
                    LoadResult::Failed(err) => {
                        ws.show_toast(format!("Load failed: {err}"), cx);
                        Vec::new()
                    }
                };
                let count = specs.len();
                let ids = ws.tree.insert_children(Some(&current), &current.conn_id, specs);
                if let Some(n) = ws.tree.nodes.get_mut(&id) {
                    n.loading = false;
                    n.children = Some(ids);
                    if n.kind.is_group() {
                        n.count = Some(count);
                    }
                }
                ws.tree_continue_reveal(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Point the workspace's single active context at a node, so existing tab/menu actions
    /// (which read `active_connection_id/active_database/active_schema`) target it.
    pub(super) fn tree_adopt_context(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(node) = self.tree.nodes.get(id).cloned() else {
            return;
        };
        let changed_conn = self.active_connection_id.as_deref() != Some(node.conn_id.as_str());
        let changed_scope = changed_conn
            || (node.database.is_some() && self.active_database != node.database)
            || (node.schema.is_some() && self.active_schema != node.schema);
        if !changed_scope {
            return;
        }
        self.active_connection_id = Some(node.conn_id.clone());
        if node.database.is_some() {
            self.active_database = node.database.clone();
        }
        self.active_schema = node.schema.clone();
        self.table_columns.clear();
        // Tables of the node's schema, if that Tables group is loaded.
        let tables_group = self
            .tree
            .nodes
            .values()
            .find(|n| {
                n.kind == TreeKind::GroupTables
                    && n.conn_id == node.conn_id
                    && n.database == node.database
                    && n.schema == node.schema
            })
            .and_then(|g| g.children.clone());
        if let Some(children) = tables_group {
            self.tables = children
                .iter()
                .filter_map(|cid| self.tree.nodes.get(cid))
                .map(|n| TableInfo {
                    name: n.label.to_string(),
                    table_type: "TABLE".into(),
                    valid: None,
                    comment: n.comment.as_ref().map(|c| c.to_string()),
                    parent_schema: None,
                    parent_name: None,
                })
                .collect();
        }
        self.sync_schema_to_editors(cx);
    }

    /// Row click (V1 `handleTreeNodeClick` with `sidebarActivation`).
    fn tree_click_node(&mut self, id: &str, click_count: usize, chevron: bool, cx: &mut Context<Self>) {
        let Some(node) = self.tree.nodes.get(id).cloned() else {
            return;
        };
        self.tree.selected = Some(id.to_string());
        self.tree_adopt_context(id, cx);
        if chevron {
            self.tree_toggle_node(id, cx);
            return;
        }
        let activate = self.row_should_activate(click_count);
        let conn = self.connections.iter().find(|c| c.id == node.conn_id).cloned();
        match node.kind {
            TreeKind::Table | TreeKind::View | TreeKind::MaterializedView | TreeKind::MongoCollection
            | TreeKind::ElasticsearchIndex => {
                if activate {
                    let name = node.table.clone().unwrap_or_else(|| node.label.to_string());
                    self.open_table_data_tab(name, cx);
                }
            }
            TreeKind::RedisDb => {
                if activate {
                    if let Some(conn) = conn {
                        let idx = node
                            .label
                            .strip_prefix("db")
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or(0);
                        self.open_redis_tab(&conn, idx, cx);
                    }
                }
            }
            TreeKind::MqNamespace => {
                if activate {
                    if let Some(conn) = conn {
                        self.open_mq_tab(&conn, node.label.to_string(), cx);
                    }
                }
            }
            TreeKind::UserAdmin => {
                if activate {
                    self.open_admin_tab(crate::admin_view::AdminSubTab::Sessions, cx);
                }
            }
            TreeKind::Column => {
                if activate {
                    if let Some(table) = node.table.clone() {
                        self.open_table_structure(table, cx);
                    }
                }
            }
            k if k.expandable() => {
                if activate {
                    self.tree_toggle_node(id, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn tree_open_node_menu(&mut self, id: &str, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(node) = self.tree.nodes.get(id).cloned() else {
            return;
        };
        self.tree.selected = Some(id.to_string());
        self.tree_adopt_context(id, cx);
        self.hover_tooltip = None;
        let (items, target) = match node.kind {
            TreeKind::Database | TreeKind::MongoDb => (
                vec![
                    ContextMenuItem::action("db-query", "New Query").with_icon(DbxIcon::FilePlus),
                    ContextMenuItem::action("db-objects", "Browse Objects").with_icon(DbxIcon::Table),
                    ContextMenuItem::action("db-diff", "Schema Diff").with_icon(DbxIcon::GitCompare),
                    ContextMenuItem::action("db-diagram", "ER Diagram").with_icon(DbxIcon::Network),
                    ContextMenuItem::Separator,
                    ContextMenuItem::action("db-refresh", "Refresh").with_icon(DbxIcon::Refresh),
                    ContextMenuItem::action("db-copy-name", "Copy Database Name").with_icon(DbxIcon::Copy),
                ],
                ContextMenuTarget::Database(node.label.to_string()),
            ),
            TreeKind::Schema => (
                vec![
                    ContextMenuItem::action("sc-query", "New Query").with_icon(DbxIcon::FilePlus),
                    ContextMenuItem::action("sc-objects", "Browse Objects").with_icon(DbxIcon::Table),
                    ContextMenuItem::action("sc-create-table", "Create Table").with_icon(DbxIcon::Plus),
                    ContextMenuItem::Separator,
                    ContextMenuItem::action("sc-refresh", "Refresh").with_icon(DbxIcon::Refresh),
                    ContextMenuItem::action("sc-copy-name", "Copy Schema Name").with_icon(DbxIcon::Copy),
                ],
                ContextMenuTarget::Schema(node.label.to_string()),
            ),
            TreeKind::GroupTables => (
                vec![
                    ContextMenuItem::action("tg-query", "New Query").with_icon(DbxIcon::FilePlus),
                    ContextMenuItem::action("tg-objects", "Browse Objects").with_icon(DbxIcon::Table),
                    ContextMenuItem::action("tg-create-table", "Create Table").with_icon(DbxIcon::Plus),
                    ContextMenuItem::Separator,
                    ContextMenuItem::action("tg-import", "Import Data").with_icon(DbxIcon::Upload),
                    ContextMenuItem::action("tg-export", "Export Data").with_icon(DbxIcon::Download),
                    ContextMenuItem::Separator,
                    ContextMenuItem::action("tg-refresh", "Refresh").with_icon(DbxIcon::Refresh),
                ],
                ContextMenuTarget::TablesGroup,
            ),
            TreeKind::Table | TreeKind::View | TreeKind::MaterializedView => (
                vec![
                    ContextMenuItem::action("tbl-data", "View Table").with_icon(DbxIcon::Table),
                    ContextMenuItem::action("tbl-struct", "Design Table Structure").with_icon(DbxIcon::Edit),
                    ContextMenuItem::action("tbl-query", "New Query").with_icon(DbxIcon::FilePlus),
                    ContextMenuItem::action("tbl-ddl", "View DDL").with_icon(DbxIcon::Code),
                    ContextMenuItem::Separator,
                    ContextMenuItem::action("tbl-export", "Export Data").with_icon(DbxIcon::Download),
                    ContextMenuItem::action("tbl-copy-name", "Copy Table Name").with_icon(DbxIcon::Copy),
                    ContextMenuItem::action("tbl-copy-qualified", "Copy Qualified Name").with_icon(DbxIcon::Copy),
                    ContextMenuItem::Separator,
                    ContextMenuItem::action("tbl-truncate", "Truncate Table...").with_icon(DbxIcon::Trash).destructive(),
                    ContextMenuItem::action("tbl-drop", "Drop Table...").with_icon(DbxIcon::Trash).destructive(),
                ],
                ContextMenuTarget::Table(node.table.clone().unwrap_or_else(|| node.label.to_string())),
            ),
            _ if node.kind.expandable() => (
                vec![ContextMenuItem::action("tree-refresh", "Refresh").with_icon(DbxIcon::Refresh)],
                ContextMenuTarget::TreeNode(id.to_string()),
            ),
            _ => return,
        };
        self.context_menu = Some((ContextMenuState { position: ev.position, items }, target));
        cx.notify();
    }

    /// Refresh actions on tree nodes reload the tree instead of the old single-context state.
    /// Returns true when the action was handled here.
    pub(super) fn tree_handle_menu_action(
        &mut self,
        target: &ContextMenuTarget,
        action_id: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let selected = self.tree.selected.clone();
        match (target, action_id) {
            (ContextMenuTarget::TreeNode(id), "tree-refresh") => {
                self.tree_reload_node(id, cx);
                true
            }
            (ContextMenuTarget::Database(_), "db-refresh")
            | (ContextMenuTarget::Schema(_), "sc-refresh")
            | (ContextMenuTarget::TablesGroup, "tg-refresh") => {
                if let Some(id) = selected {
                    self.tree_reload_node(&id, cx);
                }
                true
            }
            (ContextMenuTarget::Connection(cid), "conn-refresh" | "conn-connect") => {
                let cid = cid.clone();
                if action_id == "conn-refresh" {
                    self.tree_refresh_connection(&cid, cx);
                } else {
                    self.expanded_connections.remove(&cid);
                    self.tree_toggle_connection(&cid, cx);
                }
                true
            }
            _ => false,
        }
    }

    fn tree_collapse_all(&mut self, cx: &mut Context<Self>) {
        self.tree.expanded.clear();
        self.expanded_connections.clear();
        for g in self.groups.iter_mut() {
            g.expanded = false;
        }
        self.persist_groups(cx);
        cx.notify();
    }

    // --- Flattening ---------------------------------------------------------------------------

    fn sidebar_matcher(&self) -> Option<Box<dyn Fn(&str) -> bool>> {
        let q = self.sidebar_filter.trim().to_string();
        if q.is_empty() {
            return None;
        }
        if self.tree.regex_mode {
            match regex::RegexBuilder::new(&q).case_insensitive(true).build() {
                Ok(re) => Some(Box::new(move |s: &str| re.is_match(s))),
                Err(_) => Some(Box::new(|_: &str| false)),
            }
        } else {
            let needle = q.to_lowercase();
            Some(Box::new(move |s: &str| s.to_lowercase().contains(&needle)))
        }
    }

    fn subtree_matches(&self, id: &str, m: &dyn Fn(&str) -> bool) -> bool {
        let Some(n) = self.tree.nodes.get(id) else {
            return false;
        };
        m(&n.label)
            || n.children
                .as_ref()
                .is_some_and(|c| c.iter().any(|cid| self.subtree_matches(cid, m)))
    }

    fn push_node_rows(&self, out: &mut Vec<FlatRow>, id: &str, depth: usize, m: Option<&dyn Fn(&str) -> bool>) {
        let Some(n) = self.tree.nodes.get(id) else {
            return;
        };
        if let Some(m) = m {
            if !self.subtree_matches(id, m) {
                return;
            }
        }
        out.push(FlatRow { row: RowRef::Node(id.to_string()), depth });
        let open = self.tree.expanded.contains(id)
            || m.is_some_and(|m| !m(&n.label) && self.subtree_matches(id, m));
        if open {
            if let Some(children) = &n.children {
                for cid in children {
                    self.push_node_rows(out, cid, depth + 1, m);
                }
            }
        }
    }

    fn push_connection_rows(&self, out: &mut Vec<FlatRow>, conn: &ConnectionConfig, depth: usize, m: Option<&dyn Fn(&str) -> bool>) {
        if self.tree.connected_only && !self.connected_ids.contains(&conn.id) {
            return;
        }
        let children = self.tree.conn_children.get(&conn.id);
        if let Some(m) = m {
            let any_child = children.is_some_and(|c| c.iter().any(|cid| self.subtree_matches(cid, m)));
            if !m(&conn.name) && !any_child {
                return;
            }
        }
        out.push(FlatRow { row: RowRef::Connection(conn.id.clone()), depth });
        if self.expanded_connections.contains(&conn.id) || m.is_some() {
            if let Some(children) = children {
                for cid in children {
                    self.push_node_rows(out, cid, depth + 1, m);
                }
            }
        }
    }

    fn sidebar_flat_rows(&self) -> Vec<FlatRow> {
        let matcher = self.sidebar_matcher();
        let m = matcher.as_deref();
        let mut out = Vec::new();
        let mut grouped: HashSet<&str> = HashSet::new();
        for grp in &self.groups {
            let start = out.len();
            out.push(FlatRow { row: RowRef::Group(grp.id.clone()), depth: 0 });
            let mut any = false;
            for cid in &grp.connection_ids {
                grouped.insert(cid.as_str());
                if !grp.expanded && m.is_none() {
                    continue;
                }
                if let Some(conn) = self.connections.iter().find(|c| &c.id == cid) {
                    let before = out.len();
                    self.push_connection_rows(&mut out, conn, 1, m);
                    any |= out.len() > before;
                }
            }
            if m.is_some() && !any && !m.is_some_and(|m| m(&grp.name)) {
                out.truncate(start);
            }
        }
        for conn in &self.connections {
            if !grouped.contains(conn.id.as_str()) {
                self.push_connection_rows(&mut out, conn, 0, m);
            }
        }
        out
    }

    /// Start revealing a database object: connect, then expand each level as it loads.
    pub(super) fn tree_reveal(&mut self, target: RevealTarget, cx: &mut Context<Self>) {
        let conn_id = target.conn_id.clone();
        for g in self.groups.iter_mut() {
            if g.connection_ids.contains(&conn_id) {
                g.expanded = true;
            }
        }
        self.expanded_connections.insert(conn_id.clone());
        self.tree.reveal = Some(target);
        if self.tree.conn_children.contains_key(&conn_id) {
            self.tree_continue_reveal(cx);
        } else if let Some(conn) = self.connections.iter().find(|c| c.id == conn_id).cloned() {
            self.tree_connect(conn, cx);
        }
        cx.notify();
    }

    fn tree_continue_reveal(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.tree.reveal.clone() else {
            return;
        };
        if !self.tree.conn_children.contains_key(&t.conn_id) {
            return;
        }
        let db_id = format!("{}:{}", t.conn_id, t.database);
        let mut path = vec![db_id.clone()];
        let scope_id = match &t.schema {
            Some(sc) => {
                let id = format!("{db_id}:{sc}");
                path.push(id.clone());
                id
            }
            None => db_id.clone(),
        };
        let target_id = match &t.table {
            Some(table) => {
                let tables_id = format!("{scope_id}:__tables");
                path.push(tables_id.clone());
                format!("{tables_id}:{table}")
            }
            None => scope_id.clone(),
        };
        for id in &path {
            let Some(node) = self.tree.nodes.get(id) else {
                // Not reachable (filtered/missing): stop quietly.
                self.tree.reveal = None;
                return;
            };
            let is_target = *id == target_id;
            if is_target {
                break;
            }
            self.tree.expanded.insert(id.clone());
            if node.children.is_none() {
                if !node.loading {
                    self.tree_load(id, cx);
                }
                return;
            }
        }
        if t.table.is_none() {
            // Restore reveals the schema expanded (V1 shows its object groups).
            if let Some(node) = self.tree.nodes.get(&target_id) {
                self.tree.expanded.insert(target_id.clone());
                if node.children.is_none() && !node.loading {
                    self.tree_load(&target_id, cx);
                }
            }
        }
        if !self.tree.nodes.contains_key(&target_id) {
            self.tree.reveal = None;
            return;
        }
        self.tree.reveal = None;
        self.tree.selected = Some(target_id.clone());
        if let Some(ix) = self
            .sidebar_flat_rows()
            .iter()
            .position(|r| matches!(&r.row, RowRef::Node(n) if *n == target_id))
        {
            self.tree.scroll.scroll_to_item(ix, ScrollStrategy::Center);
        }
        cx.notify();
    }

    /// `locateActiveTabInSidebar`.
    fn tree_locate_active_tab(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active_tab_index) else {
            return;
        };
        let super::TabContent::TableData { connection_id, database, schema, table_name, .. } = &tab.content else {
            return;
        };
        let target = RevealTarget {
            conn_id: connection_id.clone(),
            database: database.clone(),
            schema: schema.clone(),
            table: Some(table_name.clone()),
        };
        self.tree_reveal(target, cx);
    }

    // --- Rendering ----------------------------------------------------------------------------

    fn render_tree_rows(&mut self, range: std::ops::Range<usize>, rows: &[FlatRow], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme;
        let font_size = self.v1_sidebar_font_size;
        let indent = self.v1_sidebar_indent;
        rows[range.clone()]
            .iter()
            .enumerate()
            .map(|(offset, row)| {
                let ix = range.start + offset;
                let pl = row.depth as f32 * indent + 8.0;
                match &row.row {
                    RowRef::Group(gid) => self.render_group_row(ix, gid, pl, font_size, &theme, cx),
                    RowRef::Connection(cid) => self.render_connection_row(ix, cid, pl, font_size, &theme, cx),
                    RowRef::Node(nid) => self.render_node_row(ix, nid, pl, font_size, &theme, cx),
                }
            })
            .collect()
    }

    fn row_shell(ix: usize, pl: f32, h: f32, selected: bool, connection_row: bool, theme: &DbxTheme) -> gpui::Stateful<gpui::Div> {
        let hover = if connection_row { theme.v1.sidebar_accent } else { theme.v1.accent };
        // `.tree-item-active`: rgb(235 235 235) / dark rgb(36 36 36).
        let active = if theme.is_dark { rgb(0x242424) } else { rgb(0xebebeb) };
        div()
            .id(("sidebar-row", ix))
            .group("sidebar-row")
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(h))
            .pl(px(pl))
            .pr(px(8.0))
            .gap(px(8.0))
            .when(selected, |el| el.bg(active))
            .when(!selected, |el| el.hover(move |s| s.bg(hover)))
    }

    fn chevron(expanded: bool, loading: bool, theme: &DbxTheme) -> gpui::Div {
        // `-m-0.5 flex h-4 w-4` → 12px of layout width, 14px glyph.
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .w(px(12.0))
            .h(px(16.0))
            .child(lucide(
                if loading {
                    "loader-circle"
                } else if expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                14.0,
                theme.v1.muted_foreground,
            ))
    }

    fn label(text: SharedString, font_size: f32, weight: gpui::FontWeight, theme: &DbxTheme) -> gpui::Div {
        div()
            .min_w_0()
            .flex_shrink(1.0)
            .truncate()
            .text_size(px(font_size))
            .line_height(px((font_size * 1.5).round()))
            .font_weight(weight)
            .text_color(theme.v1.sidebar_foreground)
            .child(text)
    }

    fn render_group_row(&mut self, ix: usize, gid: &str, pl: f32, font_size: f32, theme: &DbxTheme, cx: &mut Context<Self>) -> AnyElement {
        let Some(grp) = self.groups.iter().find(|g| g.id == gid) else {
            return div().into_any_element();
        };
        let expanded = grp.expanded;
        let is_renaming = self.renaming_group_id.as_deref() == Some(gid);
        let selected = self.tree.selected.as_deref() == Some(&format!("group:{gid}"));
        let gid_click = gid.to_string();
        let gid_menu = gid.to_string();
        Self::row_shell(ix, pl, self.tree_row_h, selected, false, theme)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                    cx.stop_propagation();
                    this.hover_tooltip = None;
                    this.context_menu = Some((
                        ContextMenuState {
                            position: ev.position,
                            items: vec![
                                ContextMenuItem::action("grp-new-conn", "New Connection").with_icon(DbxIcon::Plus),
                                ContextMenuItem::action("grp-rename", "Rename Group").with_icon(DbxIcon::Edit),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("grp-del", "Delete Group").with_icon(DbxIcon::Trash).destructive(),
                            ],
                        },
                        ContextMenuTarget::Group(gid_menu.clone()),
                    ));
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _w, cx| {
                this.tree.selected = Some(format!("group:{gid_click}"));
                if this.row_should_activate(ev.click_count()) {
                    if let Some(g) = this.groups.iter_mut().find(|g| g.id == gid_click) {
                        g.expanded = !g.expanded;
                    }
                    this.persist_groups(cx);
                }
                cx.notify();
            }))
            .child(Self::chevron(expanded, false, theme))
            .child(lucide(if expanded { "folder-open" } else { "folder-closed" }, 16.0, rgb(0xf59e0b)))
            .child(if is_renaming {
                div()
                    .flex_1()
                    .min_w_0()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.group_rename_input.clone())
                    .into_any_element()
            } else {
                Self::label(grp.name.clone().into(), font_size, WEIGHT_TREE_CONNECTION, theme)
                    .flex_1()
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_connection_row(&mut self, ix: usize, cid: &str, pl: f32, font_size: f32, theme: &DbxTheme, cx: &mut Context<Self>) -> AnyElement {
        let Some(conn) = self.connections.iter().find(|c| c.id == cid).cloned() else {
            return div().into_any_element();
        };
        let expanded = self.expanded_connections.contains(cid);
        let connected = self.connected_ids.contains(cid);
        let loading = self.tree.loading_conns.contains(cid);
        let selected = self.tree.selected.as_deref() == Some(&format!("conn:{cid}"));
        let logo_key = db_logo_key_for_config(&conn);
        let badge_style = self.v1_connection_icon_style == "badge";
        let icon_el: AnyElement = match badge_style.then(|| connection_badge(logo_key, connected)).flatten() {
            Some(badge) => badge.into_any_element(),
            None => div()
                .size(px(14.0))
                .flex_shrink_0()
                .when(!connected, |el| el.opacity(0.7))
                .child(db_logo(logo_key, 14.0))
                .into_any_element(),
        };
        // `.tree-item-connection-tint`: connection color at 8% (14% when active scope).
        let tint = conn
            .color
            .as_deref()
            .and_then(parse_hex_color)
            .map(|c| with_alpha(c, if self.active_connection_id.as_deref() == Some(cid) { 0.14 } else { 0.08 }));
        let cid_click = cid.to_string();
        let cid_menu = cid.to_string();
        Self::row_shell(ix, pl, self.tree_row_h, selected, true, theme)
            .when_some(tint, |el, t| el.bg(t))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                    cx.stop_propagation();
                    this.hover_tooltip = None;
                    this.tree.selected = Some(format!("conn:{cid_menu}"));
                    let connected = this.connected_ids.contains(&cid_menu);
                    let items = if connected {
                        vec![
                            ContextMenuItem::action("conn-disconnect", "Close Connection").with_icon(DbxIcon::X),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("conn-query", "New Query").with_icon(DbxIcon::FilePlus),
                            ContextMenuItem::action("conn-objects", "Browse Objects").with_icon(DbxIcon::Table),
                            ContextMenuItem::action("conn-edit", "Edit Connection").with_icon(DbxIcon::Edit),
                            ContextMenuItem::action("conn-refresh", "Refresh").with_icon(DbxIcon::Refresh),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("conn-dashboard", "Server Dashboard").with_icon(DbxIcon::Activity),
                            ContextMenuItem::action("conn-processlist", "Process List").with_icon(DbxIcon::Layers),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("conn-copy-name", "Copy Connection Name").with_icon(DbxIcon::Copy),
                            ContextMenuItem::action("conn-dup", "Duplicate Connection").with_icon(DbxIcon::Copy),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("conn-delete", "Delete Connection").with_icon(DbxIcon::Trash).destructive(),
                        ]
                    } else {
                        vec![
                            ContextMenuItem::action("conn-connect", "Open Connection").with_icon(DbxIcon::Play),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("conn-query", "New Query").with_icon(DbxIcon::FilePlus),
                            ContextMenuItem::action("conn-edit", "Edit Connection").with_icon(DbxIcon::Edit),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("conn-copy-name", "Copy Connection Name").with_icon(DbxIcon::Copy),
                            ContextMenuItem::action("conn-dup", "Duplicate Connection").with_icon(DbxIcon::Copy),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("conn-delete", "Delete Connection").with_icon(DbxIcon::Trash).destructive(),
                        ]
                    };
                    this.context_menu = Some((
                        ContextMenuState { position: ev.position, items },
                        ContextMenuTarget::Connection(cid_menu.clone()),
                    ));
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _w, cx| {
                this.tree.selected = Some(format!("conn:{cid_click}"));
                if this.connected_ids.contains(&cid_click) {
                    this.active_connection_id = Some(cid_click.clone());
                }
                if this.row_should_activate(ev.click_count()) {
                    this.tree_toggle_connection(&cid_click, cx);
                }
                cx.notify();
            }))
            .child(Self::chevron(expanded, loading, theme))
            .child(icon_el)
            .child(Self::label(conn.name.clone().into(), font_size, WEIGHT_TREE_CONNECTION, theme).flex_1())
            .when(connected, |el| {
                el.child(div().size(px(6.0)).flex_shrink_0().rounded_full().bg(rgb(0x22c55e)))
            })
            // Multi-select checkbox: invisible until row hover (`group-hover/sidebar-row:opacity-100`).
            .child(
                div()
                    .size(px(16.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.0)
                    .group_hover("sidebar-row", |s| s.opacity(1.0))
                    .child(lucide("square", 12.0, with_alpha(theme.v1.muted_foreground, 0.55))),
            )
            .into_any_element()
    }

    fn render_node_row(&mut self, ix: usize, nid: &str, pl: f32, font_size: f32, theme: &DbxTheme, cx: &mut Context<Self>) -> AnyElement {
        let Some(node) = self.tree.nodes.get(nid).cloned() else {
            return div().into_any_element();
        };
        let expanded = self.tree.expanded.contains(nid);
        let selected = self.tree.selected.as_deref() == Some(nid);
        let (icon_name, mut icon_color) = tree_icon(node.kind, expanded, theme);
        // `databaseOpenVisual`: unopened databases render muted at 65%.
        let db_open = node.kind == TreeKind::Database && node.children.is_some();
        if node.kind == TreeKind::Database && !db_open {
            icon_color = with_alpha(theme.v1.muted_foreground, 0.65);
        }
        let is_pk = node.column.as_ref().is_some_and(|c| c.is_primary_key);
        let (icon_name, icon_color) = if is_pk { ("key", rgb(0xf59e0b)) } else { (icon_name, icon_color) };
        let comment = node.comment.clone().filter(|_| self.v1_sidebar_object_info_mode != "none");
        let nid_click = nid.to_string();
        let nid_chev = nid.to_string();
        let nid_menu = nid.to_string();
        let expandable = node.kind.expandable() && node.kind != TreeKind::PostgresAggregateFunctions;
        Self::row_shell(ix, pl, self.tree_row_h, selected, false, theme)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                    cx.stop_propagation();
                    this.tree_open_node_menu(&nid_menu, ev, cx);
                }),
            )
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _w, cx| {
                this.tree_click_node(&nid_click, ev.click_count(), false, cx);
            }))
            .child(if expandable {
                Self::chevron(expanded, node.loading, theme)
                    .id(("sidebar-chevron", ix))
                    .on_click(cx.listener(move |this, _ev: &gpui::ClickEvent, _w, cx| {
                        cx.stop_propagation();
                        this.tree_click_node(&nid_chev, 1, true, cx);
                    }))
                    .into_any_element()
            } else {
                div().w(px(14.0)).flex_shrink_0().into_any_element()
            })
            .child(lucide(icon_name, 14.0, icon_color))
            .child(Self::label(node.label.clone(), font_size, WEIGHT_TREE_OBJECT, theme))
            .when_some(node.column.as_ref().map(|c| c.data_type.clone()), |el, ty| {
                el.child(
                    div()
                        .flex_shrink(1.0)
                        .min_w_0()
                        .truncate()
                        .text_size(px(TEXT_XS))
                        .text_color(theme.v1.muted_foreground)
                        .child(ty),
                )
            })
            .when_some(node.count.filter(|_| node.kind.is_group()), |el, n| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(10.0))
                        .text_color(theme.v1.muted_foreground)
                        .child(n.to_string()),
                )
            })
            .when(node.is_default, |el| {
                // `<Badge variant="secondary" class="h-4 px-1.5 text-[10px]">`
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .h(px(16.0))
                        .px(px(6.0))
                        .rounded(px(theme.radius_md.max(4.0)))
                        .bg(theme.v1.secondary)
                        .text_size(px(10.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.v1.secondary_foreground)
                        .child("Default"),
                )
            })
            .when(db_open, |el| {
                el.child(div().size(px(6.0)).flex_shrink_0().rounded_full().bg(rgb(0x22c55e)))
            })
            .when_some(comment, |el, c| {
                // `.sidebar-object-comment ml-4`: 0.85em, muted, 60% opacity.
                el.child(
                    div()
                        .ml(px(8.0))
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .text_size(px(font_size * 0.85))
                        .text_color(with_alpha(theme.v1.muted_foreground, 0.6))
                        .child(c),
                )
            })
            .into_any_element()
    }

    /// The whole `AppSidebar` panel.
    pub(super) fn render_sidebar_panel(&mut self, floating: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let _ = window;
        let theme = self.theme;
        let rows = std::rc::Rc::new(self.sidebar_flat_rows());
        let row_count = rows.len();
        self.tree_row_h = tree_row_height(self.v1_sidebar_font_size, row_count);
        let rows_for_list = rows.clone();
        let tree_list = uniform_list(
            "sidebar-tree",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                this.render_tree_rows(range, &rows_for_list, cx)
            }),
        )
        .track_scroll(&self.tree.scroll)
        .flex_1()
        .min_h_0()
        .w_full()
        .text_size(px(self.v1_sidebar_font_size));

        let header_icon_btn = |id: &'static str, name: &'static str, size: f32, icon_size: f32| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(px(size))
                .rounded(theme.r_md())
                .text_color(theme.v1.muted_foreground)
                .hover(move |s| s.bg(theme.v1.muted))
                .child(lucide(name, icon_size, theme.v1.muted_foreground))
        };

        let import_open = self.tree.import_export_open;
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .h(px(if floating { 40.0 } else { 36.0 }))
            .px(px(12.0))
            .gap(px(1.0))
            .border_b_1()
            .border_color(theme.v1.sidebar_border)
            .bg(theme.v1.sidebar_header)
            .text_size(px(TEXT_XS))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.v1.muted_foreground)
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("sidebar-import-export")
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(28.0))
                            .px(px(4.0))
                            .gap(px(4.0))
                            .rounded(theme.r_md())
                            .hover(move |s| s.bg(theme.v1.muted).text_color(theme.v1.foreground))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tree.import_export_open = !this.tree.import_export_open;
                                cx.notify();
                            }))
                            .child(lucide("arrow-down-up", 14.0, theme.v1.muted_foreground))
                            .child("Import / Export")
                            .child(div().opacity(0.5).child(lucide("chevron-down", 12.0, theme.v1.muted_foreground))),
                    )
                    .when(import_open, |el| {
                        el.child(
                            div().absolute().top(px(30.0)).left(px(0.0)).child(gpui::deferred(
                                gpui::anchored().snap_to_window_with_margin(px(8.0)).child(
                                    dbx_gpui_ui::v1ui::menu_surface(&theme)
                                        .id("sidebar-import-export-menu")
                                        .w(px(192.0))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .child(
                                            dbx_gpui_ui::v1ui::menu_item("import-sql", Some("download"), "Import SQL File", false, &theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.tree.import_export_open = false;
                                                    this.open_transfer_tab(TransferSubTab::ImportSql, cx);
                                                })),
                                        )
                                        .child(dbx_gpui_ui::v1ui::menu_separator(&theme))
                                        .child(
                                            dbx_gpui_ui::v1ui::menu_item("export", Some("upload"), "Export", false, &theme)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.tree.import_export_open = false;
                                                    this.open_transfer_tab(TransferSubTab::Export, cx);
                                                })),
                                        ),
                                ),
                            )),
                        )
                    }),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        header_icon_btn("sidebar-collapse-all", "chevrons-down-up", 20.0, 12.0)
                            .on_click(cx.listener(|this, _, _, cx| this.tree_collapse_all(cx))),
                    )
                    .child(
                        header_icon_btn("sidebar-new-group", "folder-plus", 20.0, 12.0)
                            .on_click(cx.listener(|this, _, window, cx| this.create_new_group(window, cx))),
                    )
                    .child(
                        header_icon_btn("sidebar-refresh", "refresh-cw", 20.0, 12.0)
                            .on_click(cx.listener(|this, _, _, cx| this.tree_refresh_all(cx))),
                    )
                    .child(
                        header_icon_btn("sidebar-collapse", "chevrons-left", 24.0, 14.0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.sidebar_collapsed = true;
                                cx.notify();
                            })),
                    ),
            );

        // `connection-tree-search px-2 py-1`
        let regex = self.tree.regex_mode;
        let connected_only = self.tree.connected_only;
        let has_query = !self.sidebar_filter.is_empty();
        let regex_invalid = regex && has_query && regex::Regex::new(&self.sidebar_filter).is_err();
        let bordered_btn = |id: &'static str, pressed: bool| {
            div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(px(24.0))
                .rounded(px(theme.radius_sm.max(0.0).min(4.0)))
                .border_1()
                .border_color(if pressed { with_alpha(theme.v1.primary, 0.3) } else { theme.v1.border })
                .when(pressed, |el| el.bg(with_alpha(theme.v1.primary, 0.1)))
                .hover(move |s| s.bg(theme.v1.accent))
        };
        let search_row = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .bg(theme.v1.sidebar_header)
            .px(px(8.0))
            .py(px(4.0))
            .gap(px(4.0))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(px(24.0))
                    .rounded(px(theme.radius_sm.max(0.0).min(4.0)))
                    .border_1()
                    .border_color(if regex_invalid { theme.v1.destructive } else { theme.v1.border })
                    .bg(theme.v1.background)
                    .pl(px(28.0))
                    .pr(px(52.0))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .absolute()
                            .left(px(8.0))
                            .top(px(5.0))
                            .child(lucide("search", 12.0, theme.v1.muted_foreground)),
                    )
                    .child(self.sidebar_filter_input.clone())
                    .child(
                        div()
                            .absolute()
                            .right(px(2.0))
                            .top(px(1.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .when(has_query, |el| {
                                el.child(
                                    div()
                                        .id("sidebar-search-clear")
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(20.0))
                                        .rounded(px(2.0))
                                        .hover(move |s| s.bg(theme.v1.accent))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.sidebar_filter.clear();
                                            this.sidebar_filter_input.update(cx, |f, cx| f.set_value("", cx));
                                            cx.notify();
                                        }))
                                        .child(lucide("x", 12.0, theme.v1.muted_foreground)),
                                )
                            })
                            .child(
                                // SidebarRegexToggleButton
                                div()
                                    .id("sidebar-regex-toggle")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(20.0))
                                    .min_w(px(20.0))
                                    .px(px(2.0))
                                    .rounded(px(2.0))
                                    .font_family("Menlo")
                                    .text_size(px(10.0))
                                    .text_color(if regex_invalid {
                                        theme.v1.destructive
                                    } else if regex {
                                        theme.v1.primary
                                    } else {
                                        theme.v1.muted_foreground
                                    })
                                    .when(regex, |el| el.bg(with_alpha(theme.v1.primary, 0.1)))
                                    .hover(move |s| s.bg(theme.v1.accent))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.tree.regex_mode = !this.tree.regex_mode;
                                        cx.notify();
                                    }))
                                    .child(".*"),
                            )
                            .child(small_switch(self.v1_sidebar_global_search_local, regex, &theme)),
                    ),
            )
            .child(
                bordered_btn("sidebar-locate", false)
                    .on_click(cx.listener(|this, _, _, cx| this.tree_locate_active_tab(cx)))
                    .child(lucide("locate-fixed", 14.0, theme.v1.muted_foreground)),
            )
            .child(bordered_btn("sidebar-list-options", false).child(lucide("sliders-horizontal", 14.0, theme.v1.muted_foreground)))
            .child(
                bordered_btn("sidebar-active-only", connected_only)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.tree.connected_only = !this.tree.connected_only;
                        cx.notify();
                    }))
                    .child(if self.connected_ids.is_empty() {
                        div()
                            .size(px(12.0))
                            .rounded_full()
                            .border(px(1.5))
                            .border_color(if connected_only { theme.v1.primary } else { theme.v1.muted_foreground })
                    } else {
                        div().size(px(6.0)).rounded_full().bg(rgb(0x22c55e))
                    }),
            );

        let endpoint = self.active_connection().map(|c| {
            if c.port > 0 { format!("{}:{}", c.host, c.port) } else { c.host.clone() }
        });

        div()
            .id("app-sidebar")
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.tree.import_export_open {
                    this.tree.import_export_open = false;
                    cx.notify();
                }
            }))
            .child(header)
            .child(search_row)
            .child(tree_list)
            .when_some(endpoint.filter(|e| !e.is_empty()), |el, ep| {
                // `border-t border-border/60 px-2.5 py-1.5 text-[11px] leading-none`
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .border_t_1()
                        .border_color(with_alpha(theme.v1.border, 0.6))
                        .text_size(px(11.0))
                        .line_height(px(11.0))
                        .text_color(theme.v1.muted_foreground)
                        .child(lucide("server", 12.0, theme.v1.muted_foreground))
                        .child(div().min_w_0().truncate().font_family("Menlo").child(ep)),
                )
            })
            .into_any_element()
    }
}

/// shadcn `<Switch size="sm">`: 24×14 track, 10px thumb.
fn small_switch(on: bool, disabled: bool, theme: &DbxTheme) -> gpui::Div {
    let track = if on { theme.v1.primary } else { theme.v1.input };
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .ml(px(2.0))
        .w(px(24.0))
        .h(px(14.0))
        .rounded_full()
        .bg(track)
        .when(disabled, |el| el.opacity(0.5))
        .child(
            div()
                .size(px(10.0))
                .ml(px(if on { 12.0 } else { 2.0 }))
                .rounded_full()
                .bg(if theme.is_dark && !on { theme.v1.foreground } else { theme.v1.background }),
        )
}

pub(super) fn parse_hex_color(s: &str) -> Option<Rgba> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    u32::from_str_radix(h, 16).ok().map(rgb)
}
