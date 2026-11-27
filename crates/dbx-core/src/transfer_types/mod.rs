pub mod oracle_table_contract;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tokio::sync::RwLock;

use crate::connection::AppState;
use crate::db;
use crate::models::connection::{ConnectionConfig, DatabaseType};
use dbx_sql::value_literals::quote_string_literal;

static CANCELLED: std::sync::LazyLock<RwLock<HashSet<String>>> =
    std::sync::LazyLock::new(|| RwLock::new(HashSet::new()));

pub async fn is_cancelled(transfer_id: &str) -> bool {
    CANCELLED.read().await.contains(transfer_id)
}

pub async fn set_cancelled(transfer_id: &str) {
    CANCELLED.write().await.insert(transfer_id.to_string());
}

pub fn try_set_cancelled(transfer_id: &str) {
    CANCELLED.try_write().unwrap().insert(transfer_id.to_string());
}

pub async fn clear_cancelled(transfer_id: &str) {
    CANCELLED.write().await.remove(transfer_id);
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum TransferMode {
    #[default]
    Append,
    Overwrite,
    Upsert,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum TransferTableNameCase {
    #[default]
    Preserve,
    Lower,
    Upper,
}

/// Case folding applied to every target column name (DDL, keys, comments and write SQL).
/// Source reads keep the original names.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TransferColumnNameCase {
    #[default]
    Preserve,
    Lower,
    Upper,
}

impl TransferColumnNameCase {
    pub fn apply(self, name: &str) -> String {
        match self {
            Self::Preserve => name.to_string(),
            Self::Lower => name.to_lowercase(),
            Self::Upper => name.to_uppercase(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum TransferOwnershipPolicy {
    #[default]
    Preserve,
    Skip,
    ReassignMissing,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TransferContent {
    #[default]
    StructureAndData,
    StructureOnly,
    DataOnly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransferObjectKind {
    #[default]
    Table,
    View,
    MaterializedView,
    Procedure,
    Function,
    Package,
    PackageBody,
    Trigger,
    Sequence,
    Event,
    Synonym,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TransferObjectSelection {
    pub object_type: TransferObjectKind,
    pub names: Vec<String>,
}

pub use dbx_types::database_manifest::DatabaseTransferObjectFamily as TransferObjectFamily;
pub use dbx_types::database_manifest::DatabaseTransferSupportLevel as TransferSupportLevel;

pub fn transfer_object_family(db_type: &DatabaseType) -> Option<TransferObjectFamily> {
    dbx_types::database_manifest::transfer_object_family(db_type)
}

pub fn transfer_support_level(db_type: &DatabaseType) -> Option<TransferSupportLevel> {
    dbx_types::database_manifest::transfer_support_level(db_type)
}

pub fn is_same_transfer_family(a: &DatabaseType, b: &DatabaseType) -> bool {
    match (transfer_object_family(a), transfer_object_family(b)) {
        (Some(fa), Some(fb)) => fa == fb,
        _ => false,
    }
}

pub fn transfer_object_kinds_for_family(family: &TransferObjectFamily) -> Vec<TransferObjectKind> {
    use TransferObjectKind::*;
    match family {
        TransferObjectFamily::Mysql => vec![Table, View, Procedure, Function, Trigger, Event],
        TransferObjectFamily::Postgres => vec![Table, View, MaterializedView, Procedure, Function, Trigger, Sequence],
        TransferObjectFamily::Oracle => vec![Table, View, MaterializedView, Procedure, Function, Trigger, Sequence],
        TransferObjectFamily::SqlServer => vec![Table, View, Procedure, Function, Trigger, Sequence],
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRequest {
    pub transfer_id: String,
    pub source_connection_id: String,
    pub source_database: String,
    pub source_schema: String,
    pub source_catalog: Option<String>,
    pub target_connection_id: String,
    pub target_database: String,
    pub target_schema: String,
    pub target_catalog: Option<String>,
    pub tables: Vec<String>,
    pub create_table: bool,
    #[serde(default)]
    pub content: TransferContent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objects: Option<Vec<TransferObjectSelection>>,
    #[serde(default)]
    pub mode: TransferMode,
    #[serde(default)]
    pub target_table_name_case: TransferTableNameCase,
    /// Explicit target table name per source table (key = source table name).
    ///
    /// Takes precedence over `target_table_name_case`; tables without an entry keep the
    /// name the case option produces.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub target_table_names: HashMap<String, String>,
    #[serde(default)]
    pub target_column_name_case: TransferColumnNameCase,
    #[serde(default = "default_quote_target_column_names")]
    pub quote_target_column_names: bool,
    #[serde(default)]
    pub ownership_policy: TransferOwnershipPolicy,
    pub batch_size: usize,
    /// Optional per-table source filter for this transfer.
    ///
    /// Key = source table name; value is either a bare `WHERE` predicate
    /// (`id <= 90000`) or a complete source `SELECT`
    /// (`select * from t_order where id <= 90000`) used as a derived table.
    /// Missing or empty entries transfer the whole table. Only MySQL- and
    /// PostgreSQL-family sources are supported (see
    /// `transfer_table_filter_supported`).
    #[serde(default)]
    pub table_filters: HashMap<String, String>,
    /// When true, rename the target table to a backup before creating it from the
    /// source structure. Only after the transfer succeeds is the backup dropped.
    /// Requires `create_table = true` and `content != DataOnly`.
    #[serde(default)]
    pub drop_target_before_create: bool,
    /// Production database confirmation for drop_target_before_create.
    #[serde(default)]
    pub drop_target_confirmed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oracle_packages: Option<crate::schema::oracle_routines::OraclePackageTransferRequest>,
}

fn default_quote_target_column_names() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferOwnershipPreview {
    pub missing_owners: Vec<String>,
    pub target_owner: String,
    pub rebuild: Option<TransferRebuildPreview>,
    /// Structure statements a structure-only transfer is about to run. Absent for every
    /// other content mode (`dataOnly` has no DDL, `structureAndData` keeps its current
    /// behavior). Built without executing any DDL, but not a frozen script: `start_transfer`
    /// re-reads source and target metadata before executing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structure: Option<TransferStructurePreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oracle_packages: Option<crate::schema::oracle_routines::OraclePackageTransferPreview>,
}

/// SQL plan preview for a `drop_target_before_create` (rebuild) transfer.
///
/// Built without executing any DDL: it reuses the same resolution and DDL planning the
/// actual pass runs, so the confirmation dialog shows the real rename/create/cleanup
/// statements and the real source→target→backup mapping.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRebuildPreview {
    pub sql: String,
    pub tables: Vec<TransferRebuildPreviewTable>,
    /// The backup (rename) phase on its own, for callers that place the structure preview
    /// between the rename and the cleanup phases instead of showing the combined `sql`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_sql: Option<String>,
    /// The cleanup (drop backups) phase on its own. `sql` stays the combined plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleanup_sql: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRebuildPreviewTable {
    pub source_table: String,
    pub target_table: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_table: Option<String>,
}

/// SQL plan preview for a structure-only transfer.
///
/// Plans rather than executes: every statement comes from the generator the execution pass
/// uses for the same operation, so preview and execution can never disagree on the DDL they
/// render. It is still a preview — the target is re-inspected when the transfer starts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferStructurePreview {
    pub sql: String,
    pub tables: Vec<TransferStructurePreviewTable>,
    pub operations: Vec<TransferStructureOperation>,
    /// Whether selected non-table schema objects are expanded in `sql`.
    #[serde(rename = "schemaObjectsExpanded")]
    pub schema_objects_expanded: bool,
}

/// One user-facing logical operation produced by the structure transfer planner.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TransferStructureOperationKind {
    CreateSchema,
    CreateTable,
    SkipExistingTable,
    RebuildTable,
    CreateIndex,
    AddForeignKey,
    CreateSequence,
    BindSequence,
    AddComment,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransferStructureOperation {
    pub kind: TransferStructureOperationKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_table: Option<String>,
}

impl TransferStructureOperation {
    pub fn table(kind: TransferStructureOperationKind, source_table: &str, target_table: &str) -> Self {
        Self {
            kind,
            object_name: None,
            source_table: Some(source_table.to_string()),
            target_table: Some(target_table.to_string()),
        }
    }

    pub fn object(
        kind: TransferStructureOperationKind,
        object_name: &str,
        source_table: &str,
        target_table: &str,
    ) -> Self {
        Self {
            kind,
            object_name: Some(object_name.to_string()),
            source_table: Some(source_table.to_string()),
            target_table: Some(target_table.to_string()),
        }
    }

    pub fn schema(schema: &str) -> Self {
        Self {
            kind: TransferStructureOperationKind::CreateSchema,
            object_name: Some(schema.to_string()),
            source_table: None,
            target_table: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferStructurePreviewTable {
    #[serde(skip)]
    pub oracle_plan: Option<PreparedTableDdl>,
    pub source_table: String,
    pub target_table: String,
    /// The target table already exists and this transfer plans no structure DDL for it,
    /// mirroring the execution pass' skip when the target table is present.
    pub preexisting: bool,
    /// The structure the transfer plans for this table, or an explanatory comment when the
    /// execution pass will skip the table entirely.
    pub sql: String,
}

#[derive(Debug, Clone, Copy)]
pub enum TransferObjectSelectionMode<'a> {
    LegacyUnspecified,
    Explicit(&'a [TransferObjectSelection]),
}

impl<'a> TransferObjectSelectionMode<'a> {
    pub fn selections(self) -> &'a [TransferObjectSelection] {
        match self {
            Self::LegacyUnspecified => &[],
            Self::Explicit(selections) => selections,
        }
    }

    pub fn is_legacy_unspecified(self) -> bool {
        matches!(self, Self::LegacyUnspecified)
    }

    pub fn filter_supported(self, supported: &[TransferObjectKind]) -> Option<Vec<TransferObjectSelection>> {
        match self {
            Self::LegacyUnspecified => None,
            Self::Explicit(selections) => Some(
                selections.iter().filter(|selection| supported.contains(&selection.object_type)).cloned().collect(),
            ),
        }
    }
}

impl TransferRequest {
    pub fn has_package_selection(&self) -> bool {
        self.objects.as_ref().is_some_and(|objects| {
            objects.iter().any(|selection| {
                matches!(selection.object_type, TransferObjectKind::Package | TransferObjectKind::PackageBody)
                    && !selection.names.is_empty()
            })
        })
    }

    pub fn object_selection_mode(&self) -> TransferObjectSelectionMode<'_> {
        match self.objects.as_deref() {
            Some(selections) => TransferObjectSelectionMode::Explicit(selections),
            None => TransferObjectSelectionMode::LegacyUnspecified,
        }
    }

    pub fn target_table_name(&self, source_table: &str) -> String {
        if let Some(name) =
            self.target_table_names.get(source_table).map(|name| name.trim()).filter(|name| !name.is_empty())
        {
            return name.to_string();
        }
        match self.target_table_name_case {
            TransferTableNameCase::Preserve => source_table.to_string(),
            TransferTableNameCase::Lower => source_table.to_lowercase(),
            TransferTableNameCase::Upper => source_table.to_uppercase(),
        }
    }

    pub fn target_column_name(&self, source_column: &str) -> String {
        self.target_column_name_case.apply(source_column)
    }

    /// True when target column names equal the source ones, so source-derived DDL and
    /// index/foreign-key metadata can be reused verbatim.
    pub fn preserves_column_names(&self) -> bool {
        self.target_column_name_case == TransferColumnNameCase::Preserve
    }

    /// Source column metadata renamed to the names the target table will declare.
    pub fn target_columns(&self, columns: &[db::ColumnInfo]) -> Vec<db::ColumnInfo> {
        columns
            .iter()
            .map(|column| db::ColumnInfo { name: self.target_column_name(&column.name), ..column.clone() })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferTableResult {
    pub moved_rows: u64,
    /// Source COUNT result when the executor obtained it. It is not a target row count.
    pub source_row_count: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oracle_package_approval: Option<crate::schema::oracle_routines::OraclePackageTransferPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oracle_package_preflight: Option<crate::schema::oracle_routines::OraclePackageTransferPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oracle_routine_operation: Option<crate::schema::oracle_routines::RoutineOperationRecord>,
    pub transfer_id: String,
    pub table: String,
    pub table_index: usize,
    pub total_tables: usize,
    pub rows_transferred: u64,
    pub total_rows: Option<u64>,
    pub status: TransferStatus,
    pub error: Option<String>,
    pub terminal: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferStatus {
    Running,
    TableDone,
    Done,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferObjectOutcome {
    pub transferred: Vec<String>,
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
}

pub fn sql_non_code_spans_with_mysql_identifiers(
    sql: &str,
    double_quote_is_string: bool,
    backtick_is_identifier: bool,
) -> Vec<(usize, usize)> {
    let bytes = sql.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let starts_non_code = match b {
            b'\'' => true,
            b'"' if double_quote_is_string => true,
            b'`' if backtick_is_identifier => true,
            b'-' if i + 1 < bytes.len() && bytes[i + 1] == b'-' => true,
            b'#' => true, // MySQL line comment
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => true,
            _ => false,
        };
        if !starts_non_code {
            i += 1;
            continue;
        }
        let start = i;
        i = match b {
            b'\'' | b'"' | b'`' => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2; // backslash escape (MySQL style)
                        continue;
                    }
                    if bytes[i] == b && i + 1 < bytes.len() && bytes[i + 1] == b {
                        i += 2; // '' / "" doubled quote
                        continue;
                    }
                    if bytes[i] == b {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                i
            }
            b'-' | b'#' => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                i
            }
            _ => {
                i += 2; // /* ... */
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                (i + 2).min(bytes.len())
            }
        };
        spans.push((start, i));
    }
    spans
}

pub fn sql_non_code_spans(sql: &str, double_quote_is_string: bool) -> Vec<(usize, usize)> {
    sql_non_code_spans_with_mysql_identifiers(sql, double_quote_is_string, false)
}

/// Applies `f` to every code span of `sql`; string literals and comments
/// (see `sql_non_code_spans`) pass through verbatim so rewrites never touch
/// text inside them.
pub fn map_sql_code_spans<F>(sql: &str, double_quote_is_string: bool, mut f: F) -> String
where
    F: FnMut(&str) -> String,
{
    let spans = sql_non_code_spans(sql, double_quote_is_string);
    let mut out = String::with_capacity(sql.len());
    let mut prev = 0;
    for (start, end) in spans {
        if start > prev {
            out.push_str(&f(&sql[prev..start]));
        }
        out.push_str(&sql[start..end]);
        prev = end;
    }
    if prev < sql.len() {
        out.push_str(&f(&sql[prev..]));
    }
    out
}

pub fn oracle_object_source_query(kind: &TransferObjectKind, schema: &str, name: &str) -> Result<String, String> {
    let object_type = match kind {
        TransferObjectKind::View => "VIEW",
        TransferObjectKind::MaterializedView => "MATERIALIZED_VIEW",
        TransferObjectKind::Procedure => "PROCEDURE",
        TransferObjectKind::Function => "FUNCTION",
        TransferObjectKind::Trigger => "TRIGGER",
        TransferObjectKind::Sequence => "SEQUENCE",
        _ => return Err(format!("Oracle object source not supported for {:?}", kind)),
    };
    let name_lit = quote_string_literal(name);
    if schema.trim().is_empty() {
        Ok(format!("SELECT DBMS_METADATA.GET_DDL({}, {}) FROM DUAL", quote_string_literal(object_type), name_lit))
    } else {
        Ok(format!(
            "SELECT DBMS_METADATA.GET_DDL({}, {}, {}) FROM DUAL",
            quote_string_literal(object_type),
            name_lit,
            quote_string_literal(schema)
        ))
    }
}

pub fn rewrite_double_quoted_schema_qualifier(ddl: &str, source_schema: &str, target_schema: &str) -> String {
    if source_schema == target_schema || source_schema.is_empty() {
        return ddl.to_string();
    }
    let source = format!("\"{}\".", source_schema.replace('"', "\"\""));
    let target = format!("\"{}\".", target_schema.replace('"', "\"\""));
    map_sql_code_spans(ddl, false, |code| code.replace(&source, &target))
}

pub fn rewrite_oracle_schema_qualifier(ddl: &str, source_schema: &str, target_schema: &str) -> String {
    rewrite_double_quoted_schema_qualifier(ddl, source_schema, target_schema)
}

pub async fn get_db_type(state: &AppState, connection_id: &str) -> Result<DatabaseType, String> {
    let configs = state.configs.read().await;
    configs
        .get(connection_id)
        .map(effective_transfer_database_type)
        .ok_or_else(|| format!("Connection config not found: {connection_id}"))
}

pub fn effective_transfer_database_type(config: &ConnectionConfig) -> DatabaseType {
    if config.db_type != DatabaseType::Jdbc {
        return config.db_type;
    }
    // The OceanBase JDBC URL and driver class are shared by MySQL and Oracle
    // compatibility modes, so neither is a safe mode discriminator. The
    // connection form persists this explicit profile only for Oracle mode.
    if config.driver_profile.as_deref().is_some_and(|profile| profile.trim().eq_ignore_ascii_case("oceanbase-oracle")) {
        return DatabaseType::OceanbaseOracle;
    }
    if config.driver_profile.as_deref().is_some_and(|profile| profile.eq_ignore_ascii_case("gbase8s")) {
        return DatabaseType::Jdbc;
    }

    // Oracle behind a generic JDBC connection: Oracle rejects MySQL-style
    // multi-row VALUES lists with ORA-00933, so reuse the native Oracle
    // transfer dialect (INSERT ALL, TO_DATE literals, row-capped batches).
    let is_oracle =
        config.connection_string.as_deref().is_some_and(|url| url.to_ascii_lowercase().contains("jdbc:oracle:"))
            || config.jdbc_driver_class.as_deref().is_some_and(|class| class.to_ascii_lowercase().contains("oracle"));
    if is_oracle {
        return DatabaseType::Oracle;
    }

    let is_h2 = config.connection_string.as_deref().is_some_and(|url| url.to_ascii_lowercase().starts_with("jdbc:h2:"))
        || config.jdbc_driver_class.as_deref().is_some_and(|class| class.eq_ignore_ascii_case("org.h2.Driver"))
        || config.driver_profile.as_deref().is_some_and(|profile| {
            let profile = profile.to_ascii_lowercase();
            profile == "h2" || profile.starts_with("h2-")
        });
    if is_h2 {
        return DatabaseType::H2;
    }

    let jdbc_identity = [
        config.driver_profile.as_deref().unwrap_or(""),
        config.connection_string.as_deref().unwrap_or(""),
        config.jdbc_driver_class.as_deref().unwrap_or(""),
    ]
    .join("\n")
    .to_ascii_lowercase();
    // GBase 8a only: 8s (`gbasedbt`/`jdbc:gbasedbt-sqli`) is Informix-based and
    // must not be mapped into the MySQL transfer family.
    let is_gbase_8a = jdbc_identity.contains("jdbc:gbase:")
        || jdbc_identity.contains("cn.gbase.")
        || (jdbc_identity.contains("gbase")
            && !jdbc_identity.contains("gbasedbt")
            && !jdbc_identity.contains("gbase8s"));
    if is_gbase_8a {
        DatabaseType::Gbase
    } else {
        DatabaseType::Jdbc
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedTableDdl {
    pub ddl: String,
    pub reused_source_ddl: bool,
    pub deferred_fk_alters: Vec<String>,
    pub deferred_fk_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_evidence: Option<serde_json::Value>,
}

pub fn validate_transfer_target_table_names(request: &TransferRequest) -> Result<(), String> {
    let mut targets: HashMap<String, String> = HashMap::new();
    for source_table in &request.tables {
        let target_table = request.target_table_name(source_table);
        if let Some(first_source) = targets.insert(target_table.clone(), source_table.clone()) {
            return Err(format!(
                "Target table name collision after case conversion: '{first_source}' and '{source_table}' both map to '{target_table}'"
            ));
        }
    }
    Ok(())
}

pub fn validate_transfer_request(request: &TransferRequest) -> Result<(), String> {
    validate_transfer_target_table_names(request)?;
    let selection_mode = request.object_selection_mode();
    if matches!(request.content, TransferContent::DataOnly) && !selection_mode.selections().is_empty() {
        return Err("仅数据模式不传输非表对象".to_string());
    }
    if request.drop_target_before_create
        && (matches!(request.content, TransferContent::DataOnly) || !request.create_table)
    {
        return Err("drop_target_before_create requires structure transfer (create_table and content != DataOnly). \
             Data-only mode does not create tables, so a dropped target would not be rebuilt."
            .to_string());
    }
    for selection in selection_mode.selections() {
        if selection.names.is_empty() {
            return Err(format!("Object selection for {:?} is empty", selection.object_type));
        }
        for name in &selection.names {
            if name.trim().is_empty() || name.contains('\0') {
                return Err(format!("Invalid object name: {name:?}"));
            }
        }
    }
    for (table, raw) in &request.table_filters {
        if table.trim().is_empty() {
            return Err("Table filter contains an empty table name".to_string());
        }
        parse_transfer_table_filter(raw)?;
    }
    for (table, name) in &request.target_table_names {
        if table.trim().is_empty() || name.trim().is_empty() || name.contains('\0') {
            return Err(format!("Invalid target table name for {table:?}: {name:?}"));
        }
    }
    Ok(())
}

/// Validate the deliberately narrow first-phase Xugu transfer contract. The
/// generic transfer engine remains available to every other database pair;
/// Xugu is only admitted when both endpoints use its native driver path.
pub fn validate_transfer_database_pair(
    request: &TransferRequest,
    source_db_type: &DatabaseType,
    target_db_type: &DatabaseType,
) -> Result<(), String> {
    if request.has_package_selection()
        && !(matches!((source_db_type, target_db_type), (DatabaseType::Xugu, DatabaseType::Xugu))
            && request.oracle_packages.is_none())
        && ![source_db_type, target_db_type]
            .into_iter()
            .all(|product| matches!(product, DatabaseType::Oracle | DatabaseType::OceanbaseOracle))
    {
        return Err("Package transfer requires actual Oracle or OceanBase Oracle endpoints; the Oracle family alone does not establish package support".into());
    }
    if transfer_support_level(source_db_type).is_none() {
        return Err(format!("{} 暂未声明数据传输兼容级别", source_db_type.as_str()));
    }
    if transfer_support_level(target_db_type).is_none() {
        return Err(format!("{} 暂未声明数据传输兼容级别", target_db_type.as_str()));
    }
    if !matches!(source_db_type, DatabaseType::Xugu)
        && !matches!(target_db_type, DatabaseType::Xugu)
        && matches!(request.content, TransferContent::StructureOnly)
        && request.mode == TransferMode::Overwrite
        && request.objects.as_ref().map_or_else(
            || {
                // The legacy PostgreSQL→PostgreSQL request shape omitted
                // `objects` but still means "all schema objects".
                transfer_object_family(source_db_type) == Some(TransferObjectFamily::Postgres)
                    && transfer_object_family(target_db_type) == Some(TransferObjectFamily::Postgres)
            },
            |objects| {
                objects
                    .iter()
                    .any(|selection| selection.object_type != TransferObjectKind::Table && !selection.names.is_empty())
            },
        )
        && !matches!(
            (transfer_object_family(source_db_type), transfer_object_family(target_db_type)),
            (Some(TransferObjectFamily::Mysql), Some(TransferObjectFamily::Mysql))
        )
    {
        return Err("结构-only 的“存在则替换”当前仅支持 MySQL 同族的非表对象".to_string());
    }
    if !matches!(source_db_type, DatabaseType::Xugu) && !matches!(target_db_type, DatabaseType::Xugu) {
        return Ok(());
    }
    let mysql_to_xugu = *source_db_type == DatabaseType::Mysql && *target_db_type == DatabaseType::Xugu;
    let oracle_to_xugu = *source_db_type == DatabaseType::Oracle && *target_db_type == DatabaseType::Xugu;
    if !matches!((source_db_type, target_db_type), (DatabaseType::Xugu, DatabaseType::Xugu))
        && !mysql_to_xugu
        && !oracle_to_xugu
    {
        return Err("虚谷数据传输当前仅支持虚谷到虚谷，以及 MySQL / Oracle 到虚谷的表传输".to_string());
    }
    if (mysql_to_xugu || oracle_to_xugu)
        && request.objects.as_ref().is_some_and(|objects| {
            objects
                .iter()
                .any(|selection| selection.object_type != TransferObjectKind::Table && !selection.names.is_empty())
        })
    {
        return Err("MySQL / Oracle 到虚谷当前仅支持表结构和表数据".into());
    }
    if request.objects.as_ref().is_some_and(|objects| {
        objects.iter().any(|selection| {
            ![
                TransferObjectKind::Table,
                TransferObjectKind::View,
                TransferObjectKind::Procedure,
                TransferObjectKind::Function,
                TransferObjectKind::Trigger,
                TransferObjectKind::Sequence,
                TransferObjectKind::Package,
                TransferObjectKind::Synonym,
            ]
            .contains(&selection.object_type)
        })
    }) {
        return Err("虚谷数据传输不支持所选对象类型".to_string());
    }
    if request.mode == TransferMode::Upsert || request.drop_target_before_create {
        return Err("虚谷数据传输当前仅支持追加或覆盖，暂不支持更新插入或重建".to_string());
    }
    if !request.preserves_column_names() {
        return Err("虚谷数据传输当前要求保留源字段名大小写".to_string());
    }
    if request.create_table
        && !matches!(request.content, TransferContent::DataOnly)
        && request.target_table_name_case != TransferTableNameCase::Preserve
    {
        return Err("虚谷结构传输当前要求保留源表名大小写，以避免外键引用错位".to_string());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferTableFilter {
    Predicate(String),
    Query(String),
}

/// Source engines that support per-table transfer filters. The paged fallback
/// only relies on MySQL/PostgreSQL `LIMIT`/`OFFSET` semantics.
pub fn transfer_table_filter_supported(db_type: &DatabaseType) -> bool {
    matches!(
        db_type,
        DatabaseType::Mysql
            | DatabaseType::Gbase
            | DatabaseType::Postgres
            | DatabaseType::Kingbase
            | DatabaseType::Gaussdb
            | DatabaseType::OpenGauss
            | DatabaseType::Kwdb
    )
}

fn transfer_filter_keyword_at(input: &str, keyword: &str) -> bool {
    let bytes = input.as_bytes();
    if bytes.len() < keyword.len() || !input.is_char_boundary(keyword.len()) {
        return false;
    }
    if !input[..keyword.len()].eq_ignore_ascii_case(keyword) {
        return false;
    }
    match bytes.get(keyword.len()) {
        None => true,
        Some(byte) => !(byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'$'),
    }
}

fn transfer_filter_starts_with_query(input: &str) -> bool {
    let mut rest = input.trim_start();
    // Skip leading SQL comments so `-- filter\nselect ...` still counts as a query.
    loop {
        if let Some(after) = rest.strip_prefix("--") {
            match after.find('\n') {
                Some(index) => rest = after[index + 1..].trim_start(),
                None => return false,
            }
            continue;
        }
        if let Some(after) = rest.strip_prefix('#') {
            match after.find('\n') {
                Some(index) => rest = after[index + 1..].trim_start(),
                None => return false,
            }
            continue;
        }
        if let Some(after) = rest.strip_prefix("/*") {
            match after.find("*/") {
                Some(index) => rest = after[index + 2..].trim_start(),
                None => return false,
            }
            continue;
        }
        break;
    }
    transfer_filter_keyword_at(rest, "select") || transfer_filter_keyword_at(rest, "with")
}

/// Parses one user-supplied filter. Empty input means "no filter" (full table).
pub fn parse_transfer_table_filter(raw: &str) -> Result<Option<TransferTableFilter>, String> {
    let trimmed = raw.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.contains(';') {
        return Err("Table filter must be a single statement; remove the extra ';' separators".to_string());
    }
    if transfer_filter_starts_with_query(trimmed) {
        return Ok(Some(TransferTableFilter::Query(trimmed.to_string())));
    }
    let predicate = crate::sql_dialect::normalize_where_input(Some(trimmed));
    let predicate = predicate.trim();
    if predicate.is_empty() {
        return Ok(None);
    }
    if predicate.contains(';') {
        return Err("Table filter must be a single statement; remove the extra ';' separators".to_string());
    }
    Ok(Some(TransferTableFilter::Predicate(predicate.to_string())))
}
