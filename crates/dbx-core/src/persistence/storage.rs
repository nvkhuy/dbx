pub use dbx_drivers::runtime_config::{
    normalize_duckdb_worker_max_processes, DUCKDB_WORKER_MAX_PROCESSES_DEFAULT, DUCKDB_WORKER_MAX_PROCESSES_MAX,
    DUCKDB_WORKER_MAX_PROCESSES_MIN,
};

mod type_execution_receipts;
pub use type_execution_receipts::{TypeExecutionBinding, TypeRecoveryContext};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use log::warn;
use rusqlite::{
    params, params_from_iter, types::Value, Connection, DatabaseName, OpenFlags, OptionalExtension, ToSql, Transaction,
    TransactionBehavior,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[cfg(feature = "mq-admin")]
use dbx_types::mqtt::{MqttMessage, MqttMessageDirection};

use crate::connection_secrets::{
    is_rocketmq_connection, normalize_rocketmq_credentials, plugin_connection_secret_key,
    CASSANDRA_KEYSTORE_PASSWORD_KEY, CASSANDRA_TLS_SECRET_PREFIX, CASSANDRA_TRUSTSTORE_PASSWORD_KEY,
    MQTT_AUTH_PASSWORD_KEY, MQTT_AUTH_SECRET_PREFIX, MQ_AUTH_API_KEY_VALUE_KEY, MQ_AUTH_CLIENT_SECRET_KEY,
    MQ_AUTH_PASSWORD_KEY, MQ_AUTH_SECRET_PREFIX, MQ_AUTH_TOKEN_KEY, MQ_TOKEN_SIGNING_KEY,
    MQ_TOKEN_SIGNING_SECRET_PREFIX, NACOS_AUTH_PASSWORD_KEY, NACOS_AUTH_SECRET_PREFIX,
    NACOS_RNACOS_CONSOLE_PASSWORD_KEY, PLUGIN_CONNECTION_SECRET_PREFIX, SALESFORCE_AUTH_CLIENT_SECRET_KEY,
    SALESFORCE_AUTH_PASSWORD_KEY, SALESFORCE_AUTH_REFRESH_TOKEN_KEY, SALESFORCE_AUTH_SECRET_PREFIX,
};
use crate::db::sqlite::{connect_path_create_if_missing, SqliteHandle};
use crate::history::{
    HistoryConnectionFilter, HistoryConnectionOption, HistoryCursor, HistoryDatabaseFilter, HistoryEntry,
    HistorySearchRequest, HistorySearchResult, MAX_HISTORY,
};
use crate::models::connection::{ConnectionConfig, DatabaseConnectionInfo, DatabaseType, TransportLayerConfig};
use crate::persistence::secret_codec::{
    key_file_candidates, SecretCodec, SecretKeyPolicy, SecretKeyResolution, SecretKeySource,
};
use crate::persistence::task_history::{
    RowCountState, TaskEndpointSnapshot, TaskHistoryStorageError, TaskItemKind, TaskItemStatus, TaskLifecycleOwner,
    TaskRun, TaskRunCursor, TaskRunDetail, TaskRunItem, TaskRunItemsPage, TaskRunItemsQuery, TaskRunListQuery,
    TaskRunPage, TaskRunStatus, TaskType, TransferObjectSelectionMode, TransferRunContent, TransferRunDetails,
    TransferRunMode, TransferRunOwnershipPolicy, TransferRunTargetTableNameCase,
};
use crate::saved_sql::{SavedSqlFile, SavedSqlFolder, SavedSqlLibrary};

#[path = "credential_reset.rs"]
mod credential_reset;
pub use credential_reset::{CredentialResetFailure, CredentialResetPreparation, CredentialResetReport};

const SSH_TUNNEL_SECRET_PREFIX: &str = "ssh_tunnels.";
const TRANSPORT_LAYER_SECRET_PREFIX: &str = "transport_layers.";
const URL_PARAMS_SECRET_KEY: &str = "url_params";
const AI_SECRET_NAMESPACE_PREFIX: &str = "ai_config.";
const TUNNEL_SECRET_NAMESPACE_PREFIX: &str = "tunnel_profile.";
const CONFIG_SECRET_BLOB_KEY: &str = "config";
pub(crate) const GLOBAL_SECRET_NAMESPACE: &str = "dbx.global";
const STORAGE_DB_FILE_NAME: &str = "dbx.db";
static DATA_MIGRATION_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
const APP_STATE_EDITOR_SETTINGS_KEY: &str = "editor_settings";
const APP_STATE_OPEN_TABS_KEY: &str = "open_tabs";
const APP_STATE_SAVED_SQL_EDITOR_POSITIONS_KEY: &str = "saved_sql_editor_positions";
const APP_STATE_TRANSFER_TASK_LIBRARY_KEY: &str = "transfer_task_library";
/// Beta build version the app was told is the promoted stable release. Kept in
/// app_state (not renderer localStorage) because the native About panel is
/// built before the webview could report it again on a cold start.
const APP_STATE_PROMOTED_BUILD_KEY: &str = "promoted_build";
const APP_APPEARANCE_SETTINGS_KEY: &str = "app_appearance";
const MCP_GLOBAL_POLICY_KEY: &str = "mcp_global_policy";
/// Policy v2 (`dbx_core::mcp_access::McpAccessPolicy`). Written next to the
/// v1 key on every save; v1 keeps a never-wider projection for hosts that
/// only read v1 (an older standalone `dbx-mcp`).
const MCP_ACCESS_POLICY_KEY: &str = "mcp_access_policy";

const WEB_MCP_SETTINGS_KEY: &str = "web_mcp_settings";
const MAX_RETRIES_KEY: &str = "max_retries";
const WEB_LOGIN_CAPTCHA_KEY: &str = "web_login_captcha";
const HISTORY_RETENTION_LIMIT_KEY: &str = "history_retention_limit";
const MCP_HISTORY_RETENTION_LIMIT_KEY: &str = "mcp_history_retention_limit";
const SQL_FILE_UPLOAD_MAX_MB_KEY: &str = "sql_file_upload_max_mb";
/// Plugin ids whose MCP tools the built-in AI agent may call. The opt-in
/// list is the single source: a plugin contributes AI tools only after the
/// user enabled it in the Plugin Center.
const AI_PLUGIN_TOOL_PLUGINS_KEY: &str = "ai_plugin_tool_plugins";
/// Plugin ids the user explicitly turned off in the Plugin Center; they stay
/// excluded even if they reappear on the opt-in list, so a revocation
/// survives restarts and plugin updates.
const AI_PLUGIN_TOOL_DISABLED_PLUGINS_KEY: &str = "ai_plugin_tool_disabled_plugins";
/// `{ pluginId: PluginMcpGrant }` — the user's decisions about a plugin's
/// tools on the external `dbx` MCP server. Absent entries fall back to the
/// manifest declaration (see `dbx_core::ai::plugin_mcp`).
const PLUGIN_MCP_GRANTS_KEY: &str = "plugin_mcp_grants";
/// `{ pluginId: [connectionId, ...] }` — connections a plugin may read through
/// the `host.data:read` Host API. Written only after an explicit user consent.
const PLUGIN_DATA_GRANTS_KEY: &str = "plugin_data_grants";
/// Upper bound for one plugin's persisted data grants; consent is per
/// connection, so a legitimate plugin never approaches it.
const MAX_PLUGIN_DATA_GRANTS_PER_PLUGIN: usize = 512;
const APP_STATE_AI_GLOBAL_INSTRUCTIONS_KEY: &str = "ai_global_custom_instructions";
const APP_STATE_AI_CHAT_SELECTION_KEY: &str = "ai_chat_selection_v1";
// Keep the existing key so previously persisted publish records remain readable.
const MQTT_MESSAGE_HISTORY_STATE_KEY_PREFIX: &str = "mqtt.sent_history.";
#[cfg(feature = "mq-admin")]
const MQTT_MESSAGE_HISTORY_MAX_MESSAGES: usize = 200;
#[cfg(feature = "mq-admin")]
const MQTT_MESSAGE_HISTORY_MAX_BYTES: usize = 8 * 1024 * 1024;

#[cfg(feature = "mq-admin")]
fn mqtt_history_message_identity(message: &MqttMessage) -> (String, String, Option<String>, u8, bool, bool, u64) {
    (
        message.topic.clone(),
        message.payload_base64.clone(),
        message.payload_text.clone(),
        message.qos,
        message.retain,
        message.direction == MqttMessageDirection::Sent,
        message.received_at_ms,
    )
}
const SNIPPET_SYNC_IDS_KEY: &str = "snippet_sync_ids";
const SNIPPET_PENDING_CLEANUPS_KEY: &str = "snippet_pending_legacy_cleanups";
const USER_DATA_TABLES: &[&str] = &[
    "connections",
    "connection_secrets",
    "history",
    "task_runs",
    "transfer_run_details",
    "task_run_items",
    "ai_config",
    "ai_provider_configs",
    "ai_conversations",
    "ai_runs",
    "sidebar_layout",
    "app_settings",
    "app_state",
    "tunnel_profiles",
    "mq_token_records",
    "saved_sql_folders",
    "saved_sql_files",
    "ai_configs",
    "state_store",
    "prompt_templates",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataDbImportResult {
    Imported,
    SkippedNoSource,
    SkippedInvalidSource,
    SkippedInvalidTarget,
    SkippedSourceEmpty,
    SkippedTargetHasData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SqliteDbFileState {
    Missing,
    Empty,
    Valid,
    Invalid,
}

pub fn maybe_import_user_data_db(
    target_data_dir: &Path,
    source_data_dir: Option<&Path>,
) -> Result<DataDbImportResult, String> {
    let Some(source_data_dir) = source_data_dir else {
        return Ok(DataDbImportResult::SkippedNoSource);
    };

    let source_db_path = source_data_dir.join(STORAGE_DB_FILE_NAME);
    if !source_db_path.is_file() {
        return Ok(DataDbImportResult::SkippedNoSource);
    }
    if inspect_sqlite_db_file(&source_db_path)? != SqliteDbFileState::Valid {
        return Ok(DataDbImportResult::SkippedInvalidSource);
    }

    let source_conn = open_read_only_sqlite(&source_db_path)?;
    if !sqlite_db_has_user_data(&source_conn)? {
        return Ok(DataDbImportResult::SkippedSourceEmpty);
    }

    let target_db_path = target_data_dir.join(STORAGE_DB_FILE_NAME);
    match inspect_sqlite_db_file(&target_db_path)? {
        SqliteDbFileState::Missing => {}
        SqliteDbFileState::Empty => {
            remove_sqlite_db_files(&target_db_path)?;
        }
        SqliteDbFileState::Valid => {
            let target_conn = open_read_only_sqlite(&target_db_path)?;
            if sqlite_db_has_user_data(&target_conn)? {
                return Ok(DataDbImportResult::SkippedTargetHasData);
            }
            drop(target_conn);
            remove_sqlite_db_files(&target_db_path)?;
        }
        SqliteDbFileState::Invalid => return Ok(DataDbImportResult::SkippedInvalidTarget),
    }

    std::fs::create_dir_all(target_data_dir).map_err(|e| format!("Failed to create data dir: {e}"))?;
    source_conn
        .backup(DatabaseName::Main, &target_db_path, None)
        .map_err(|e| format!("Failed to import user data db: {e}"))?;

    Ok(DataDbImportResult::Imported)
}

#[derive(Clone)]
pub struct Storage {
    db: SqliteHandle,
    /// Path to the SQLite database file (`dbx.db`). Its parent directory is the
    /// application data dir where dbx-managed state (e.g. `known_hosts`) lives.
    path: PathBuf,
    /// The owning process chooses the key lifecycle. Desktop keeps the
    /// platform credential-store default; Web selects the data-dir policy.
    secret_key_policy: SecretKeyPolicy,
    /// Standalone CLI/MCP processes may use an existing key but must never
    /// provision one as a side effect of a write.
    secret_key_creation_allowed: bool,
    /// Key material resolved for business reads and writes. Every resolution
    /// round-trips to the OS credential store, so hydrating N stored secrets
    /// used to mean N credential-store accesses on the startup path.
    secret_codec_cache: Arc<Mutex<Option<CachedSecretCodec>>>,
    /// A failed platform lookup is cached for the startup boundary as well.
    /// Without this, each consumer can prompt a locked Secret Service again.
    secret_key_error_cache: Arc<Mutex<Option<CachedSecretKeyError>>>,
    migration_failure: Arc<Mutex<Option<MigrationFailure>>>,
    desktop_credential_recovery: bool,
    credential_reset_confirmation: Arc<Mutex<Option<credential_reset::Confirmation>>>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct TunnelProfileSaveSnapshot {
    pub profiles: Vec<TransportLayerConfig>,
    metadata: Vec<(String, String)>,
    secrets: Vec<(String, String, String, Option<String>)>,
}

impl TunnelProfileSaveSnapshot {
    pub fn discarded_profile_ids(&self) -> Vec<String> {
        let mut ids = self
            .metadata
            .iter()
            .filter_map(|(id, json)| match serde_json::from_str::<TransportLayerConfig>(json) {
                Ok(profile) if profile.id() == id => None,
                _ => Some(id.clone()),
            })
            .collect::<Vec<_>>();
        for (namespace, key, _, _) in &self.secrets {
            if let Some(id) = namespace.strip_prefix(TUNNEL_SECRET_NAMESPACE_PREFIX) {
                if key != CONFIG_SECRET_BLOB_KEY || !self.profiles.iter().any(|profile| profile.id() == id) {
                    ids.push(id.to_owned());
                }
            }
        }
        ids.retain(|id| !id.is_empty());
        ids.sort();
        ids.dedup();
        ids
    }

    fn same_inventory(&self, other: &Self) -> bool {
        self.metadata == other.metadata && self.secrets == other.secrets
    }
}

/// Key material plus the digest of every key file it was resolved from.
struct CachedSecretCodec {
    codec: SecretCodec,
    key_files: Vec<(PathBuf, Option<[u8; 32]>)>,
}

struct CachedSecretKeyError {
    error: String,
    key_files: Vec<(PathBuf, Option<[u8; 32]>)>,
}

#[derive(Clone)]
struct MigrationFailure {
    code: String,
    backup_path: Option<String>,
}

const MIGRATION_LOCK_FILE: &str = ".dbx-secret-migration.lock";

pub const SECRET_STORE_MIGRATION_ID: &str = "secret-store-v1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MigrationState {
    Pending,
    Running,
    Succeeded,
    Failed,
    NotRequired,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MigrationKeyStatus {
    Ready,
    WillCreate,
    Unavailable,
    Invalid,
    Mismatch,
    MissingForCiphertext,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LegacyJsonFileStatus {
    pub name: String,
    pub exists: bool,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MigrationPreflight {
    pub migration_id: String,
    pub state: MigrationState,
    pub needs_migration: bool,
    pub key_recovery_required: bool,
    #[serde(default)]
    pub encrypted_record_count: usize,
    #[serde(default)]
    pub credential_reset_allowed: bool,
    #[serde(default)]
    pub credential_reset_blocked_reason: Option<String>,
    pub key_provider_available: bool,
    pub key_status: MigrationKeyStatus,
    /// Desktop may provision a new local key only for plaintext-only data.
    /// Headless callers always set this false.
    pub key_creation_allowed: bool,
    pub database_plaintext_count: usize,
    pub connection_count: usize,
    pub plugin_secret_count: usize,
    pub ai_secret_count: usize,
    pub tunnel_secret_count: usize,
    pub sync_credential_count: usize,
    pub legacy_json_files: Vec<LegacyJsonFileStatus>,
    pub backup_required: bool,
    pub backup_path: Option<String>,
    pub error_message: Option<String>,
    pub error_code: Option<String>,
    pub data_dir: String,
    pub backup_dir: String,
    pub key_file_configured: bool,
    pub key_file_readable: bool,
    pub persistent_key_configured: bool,
    pub key_source: String,
}

impl MigrationPreflight {
    pub fn is_ready(&self) -> bool {
        !self.needs_migration
            && !self.key_recovery_required
            && matches!(self.state, MigrationState::Succeeded | MigrationState::NotRequired)
    }
}

struct MigrationStateRecord {
    state: MigrationState,
    backup_path: Option<String>,
    error_code: Option<String>,
    error_message: Option<String>,
    source_fingerprint: Option<String>,
    counts_json: String,
}

impl Default for MigrationStateRecord {
    fn default() -> Self {
        Self {
            state: MigrationState::Pending,
            backup_path: None,
            error_code: None,
            error_message: None,
            source_fingerprint: None,
            counts_json: "{}".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MigrationReport {
    pub migration_id: String,
    pub state: MigrationState,
    pub backup_path: Option<String>,
    pub database_plaintext_count: usize,
    pub legacy_json_files: Vec<String>,
    pub verified_secret_count: usize,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabRuntimeCacheEntry {
    pub key: String,
    pub payload: Vec<u8>,
    pub row_count: i64,
    pub column_count: i64,
    pub byte_size: i64,
    pub updated_at: String,
    pub created_at: i64,
    pub last_accessed_at: i64,
    pub owner_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabRuntimeCacheMetadata {
    pub key: String,
    pub row_count: i64,
    pub column_count: i64,
    pub byte_size: i64,
    pub updated_at: String,
    pub created_at: i64,
    pub last_accessed_at: i64,
    pub owner_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabRuntimeCachePruneResult {
    pub deleted_entries: usize,
    pub deleted_bytes: i64,
    pub orphan_deletions: usize,
    pub remaining_entries: usize,
    pub remaining_bytes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopSettings {
    pub show_tray_icon: bool,
    /// Exposed to sync snapshots. The value is stored with app appearance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_theme_mode: Option<String>,
    #[serde(default = "default_linux_floating_frame_enabled")]
    pub linux_floating_frame_enabled: bool,
    pub icon_theme: DesktopIconTheme,
    #[serde(default)]
    pub quit_on_close: bool,
    #[serde(default)]
    pub close_action_prompted: bool,
    #[serde(default)]
    pub debug_logging_enabled: bool,
    #[serde(default = "default_metadata_cache_max_memory_mb")]
    pub metadata_cache_max_memory_mb: usize,
    #[serde(default)]
    pub duckdb_worker_process_isolation: bool,
    #[serde(default = "default_duckdb_worker_max_processes")]
    pub duckdb_worker_max_processes: usize,
    #[serde(default)]
    pub saved_sql_sync_dir: Option<String>,
    #[serde(default)]
    pub driver_store_dir: Option<String>,
    #[serde(default)]
    pub plugin_store_dir: Option<String>,
    #[serde(default)]
    pub agent_store_dir: Option<String>,
    #[serde(default)]
    pub custom_ai_skill_root_enabled: bool,
    #[serde(default)]
    pub custom_ai_skill_root: Option<String>,
    /// "Allow the AI to use skills automatically" (prd 09-30 Req 5). When on,
    /// the built-in AI receives the skill listing even with nothing selected, so
    /// the model can pick a skill up on its own. Off by default: a listing costs
    /// prompt tokens on every request, and the user's selection stays the
    /// explicit gate.
    #[serde(default)]
    pub custom_ai_skill_auto_enabled: bool,
    #[serde(default = "default_sidebar_table_page_size")]
    pub sidebar_table_page_size: usize,
}

/// Appearance preferences are kept separately from device-specific desktop
/// settings because they are renderer-owned and must be available before the
/// frontend modules initialize. The optional fields also keep older databases
/// compatible: an absent value means the frontend may use its legacy storage
/// fallback and migrate it on first startup.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAppearanceSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_palette: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_ui_colors: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_ui_colors_dark: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_style: Option<String>,
}

/// A partial appearance update. Patches are applied in one SQLite transaction
/// so rapid controls cannot overwrite a value changed by another control.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAppearanceSettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_palette: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_ui_colors: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_ui_colors_dark: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_style: Option<String>,
}

fn default_sidebar_table_page_size() -> usize {
    1000
}

pub const METADATA_CACHE_MEMORY_MIN_MB: usize = 16;
pub const METADATA_CACHE_MEMORY_RECOMMENDED_MAX_MB: usize = 256;
pub const METADATA_CACHE_MEMORY_HARD_MAX_MB: usize = 512;
pub const METADATA_CACHE_MEMORY_DEFAULT_MB: usize = 64;

pub fn default_metadata_cache_max_memory_mb() -> usize {
    METADATA_CACHE_MEMORY_DEFAULT_MB
}

pub fn normalize_metadata_cache_max_memory_mb(value: usize) -> usize {
    if value > METADATA_CACHE_MEMORY_HARD_MAX_MB {
        log::warn!(
            "Metadata cache memory limit {value} MB exceeds the hard limit; falling back to {METADATA_CACHE_MEMORY_DEFAULT_MB} MB"
        );
        METADATA_CACHE_MEMORY_DEFAULT_MB
    } else {
        if value > METADATA_CACHE_MEMORY_RECOMMENDED_MAX_MB {
            log::warn!(
                "Metadata cache memory limit {value} MB exceeds the recommended {METADATA_CACHE_MEMORY_RECOMMENDED_MAX_MB} MB"
            );
        }
        value.clamp(METADATA_CACHE_MEMORY_MIN_MB, METADATA_CACHE_MEMORY_HARD_MAX_MB)
    }
}

pub fn default_duckdb_worker_max_processes() -> usize {
    DUCKDB_WORKER_MAX_PROCESSES_DEFAULT
}

fn default_linux_floating_frame_enabled() -> bool {
    true
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            show_tray_icon: true,
            app_theme_mode: None,
            linux_floating_frame_enabled: true,
            icon_theme: DesktopIconTheme::Default,
            quit_on_close: false,
            close_action_prompted: false,
            debug_logging_enabled: false,
            metadata_cache_max_memory_mb: default_metadata_cache_max_memory_mb(),
            duckdb_worker_process_isolation: false,
            duckdb_worker_max_processes: default_duckdb_worker_max_processes(),
            saved_sql_sync_dir: None,
            driver_store_dir: None,
            plugin_store_dir: None,
            agent_store_dir: None,
            custom_ai_skill_root_enabled: false,
            custom_ai_skill_root: None,
            custom_ai_skill_auto_enabled: false,
            sidebar_table_page_size: default_sidebar_table_page_size(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopIconTheme {
    Default,
    Black,
}

impl DesktopIconTheme {
    fn from_settings_value(value: Option<&serde_json::Value>) -> Self {
        match value.and_then(|value| value.as_str()) {
            Some("black") => Self::Black,
            _ => Self::Default,
        }
    }
}

const SCHEMA_STATEMENTS: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS data_migrations (
        migration_id TEXT PRIMARY KEY,
        state TEXT NOT NULL,
        source_fingerprint TEXT,
        counts_json TEXT NOT NULL DEFAULT '{}',
        backup_path TEXT,
        error_code TEXT,
        error_message TEXT,
        started_at TEXT,
        completed_at TEXT
    )",
    "CREATE TABLE IF NOT EXISTS connections (
        id TEXT PRIMARY KEY,
        config_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS connection_secrets (
        connection_id TEXT NOT NULL,
        key TEXT NOT NULL,
        secret TEXT NOT NULL,
        secret_enc TEXT,
        PRIMARY KEY (connection_id, key)
    )",
    "CREATE TABLE IF NOT EXISTS history (
        id TEXT PRIMARY KEY,
        connection_id TEXT NOT NULL DEFAULT '',
        connection_name TEXT NOT NULL DEFAULT '',
        database TEXT NOT NULL DEFAULT '',
        sql_text TEXT NOT NULL DEFAULT '',
        executed_at TEXT NOT NULL DEFAULT '',
        execution_time_ms INTEGER NOT NULL DEFAULT 0,
        success INTEGER NOT NULL DEFAULT 1,
        error TEXT,
        activity_kind TEXT NOT NULL DEFAULT 'query',
        operation TEXT NOT NULL DEFAULT '',
        target TEXT NOT NULL DEFAULT '',
        affected_rows INTEGER,
        rollback_sql TEXT,
        details_json TEXT
        ,source TEXT NOT NULL DEFAULT 'sql'
        ,mcp_tool_name TEXT
        ,mcp_request_json TEXT
        ,mcp_response_json TEXT
        ,mcp_session_id TEXT
    )",
    "CREATE TABLE IF NOT EXISTS task_runs (
        run_id TEXT PRIMARY KEY NOT NULL,
        task_type TEXT NOT NULL,
        lifecycle_owner TEXT NOT NULL,
        status TEXT NOT NULL,
        created_at TEXT NOT NULL,
        started_at TEXT NOT NULL,
        finished_at TEXT,
        owner_instance_id TEXT NOT NULL,
        error_code TEXT,
        safe_error_summary TEXT,
        history_complete INTEGER NOT NULL DEFAULT 0,
        source_connection_id TEXT NOT NULL,
        source_database_type TEXT NOT NULL,
        source_database TEXT NOT NULL,
        source_schema TEXT NOT NULL,
        source_catalog TEXT,
        target_connection_id TEXT NOT NULL,
        target_database_type TEXT NOT NULL,
        target_database TEXT NOT NULL,
        target_schema TEXT NOT NULL,
        target_catalog TEXT
    )",
    "CREATE INDEX IF NOT EXISTS idx_task_runs_created ON task_runs(created_at DESC, run_id DESC)",
    "CREATE INDEX IF NOT EXISTS idx_task_runs_type_status_created ON task_runs(task_type, status, created_at DESC, run_id DESC)",
    "CREATE TABLE IF NOT EXISTS transfer_run_details (
        run_id TEXT PRIMARY KEY NOT NULL,
        content TEXT NOT NULL,
        mode TEXT NOT NULL,
        batch_size INTEGER NOT NULL,
        create_table INTEGER NOT NULL,
        drop_target_before_create INTEGER NOT NULL,
        target_table_name_case TEXT NOT NULL,
        quote_target_column_names INTEGER NOT NULL,
        ownership_policy TEXT NOT NULL,
        filtered_table_count INTEGER NOT NULL,
        table_total INTEGER NOT NULL,
        object_selection_mode TEXT NOT NULL,
        selected_object_count INTEGER
    )",
    "CREATE TABLE IF NOT EXISTS task_run_items (
        run_id TEXT NOT NULL,
        item_index INTEGER NOT NULL,
        item_kind TEXT NOT NULL,
        source_object TEXT NOT NULL,
        target_object TEXT NOT NULL,
        status TEXT NOT NULL,
        source_row_count INTEGER,
        moved_row_count INTEGER,
        target_row_count INTEGER,
        row_count_state TEXT NOT NULL,
        has_table_filter INTEGER NOT NULL DEFAULT 0,
        safe_error_summary TEXT,
        PRIMARY KEY (run_id, item_index)
    )",
    "CREATE INDEX IF NOT EXISTS idx_task_run_items_run_status ON task_run_items(run_id, status, item_index)",
    "CREATE TABLE IF NOT EXISTS ai_config (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        config_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS ai_provider_configs (
        provider TEXT PRIMARY KEY,
        config_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS tunnel_profiles (
        id TEXT PRIMARY KEY,
        config_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS ai_conversations (
        id TEXT PRIMARY KEY,
        title TEXT NOT NULL DEFAULT '',
        connection_name TEXT NOT NULL DEFAULT '',
        connection_id TEXT NOT NULL DEFAULT '',
        database TEXT NOT NULL DEFAULT '',
        schema_name TEXT,
        messages_json TEXT NOT NULL DEFAULT '[]',
        queued_input TEXT,
        plugin_context_json TEXT,
        assistant_mode TEXT,
        assistant_action TEXT,
        plugin_connection_ids TEXT,
        pinned INTEGER NOT NULL DEFAULT 0,
        pinned_at TEXT,
        created_at TEXT NOT NULL DEFAULT '',
        updated_at TEXT NOT NULL DEFAULT ''
    )",
    "CREATE TABLE IF NOT EXISTS ai_runs (
        run_id TEXT PRIMARY KEY,
        conversation_id TEXT NOT NULL,
        session_ids_json TEXT NOT NULL DEFAULT '[]',
        status TEXT NOT NULL,
        connection_id TEXT NOT NULL DEFAULT '',
        database TEXT NOT NULL DEFAULT '',
        schema_name TEXT,
        pending_confirmation_json TEXT,
        fifo_category TEXT,
        pending_input TEXT,
        max_seq INTEGER,
        created_at TEXT NOT NULL DEFAULT '',
        updated_at TEXT NOT NULL DEFAULT '',
        FOREIGN KEY (conversation_id) REFERENCES ai_conversations(id) ON DELETE CASCADE
    )",
    "CREATE INDEX IF NOT EXISTS idx_ai_runs_conversation_status ON ai_runs(conversation_id, status)",
    "CREATE TABLE IF NOT EXISTS sidebar_layout (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        layout_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS table_vgroups (
        scope_key TEXT PRIMARY KEY,
        layout_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS app_settings (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        settings_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS app_state (
        key TEXT PRIMARY KEY,
        value_json TEXT NOT NULL
    )",
    "CREATE TABLE IF NOT EXISTS schema_cache (
        cache_key TEXT PRIMARY KEY,
        payload_json TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        updated_at_ms INTEGER NOT NULL DEFAULT 0,
        last_accessed_at_ms INTEGER NOT NULL DEFAULT 0,
        byte_size INTEGER NOT NULL DEFAULT 0,
        owner_id TEXT NOT NULL DEFAULT ''
    )",
    "CREATE TABLE IF NOT EXISTS tab_runtime_cache (
        cache_key TEXT PRIMARY KEY,
        payload BLOB NOT NULL,
        row_count INTEGER NOT NULL DEFAULT 0,
        column_count INTEGER NOT NULL DEFAULT 0,
        byte_size INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        created_at INTEGER NOT NULL DEFAULT 0,
        last_accessed_at INTEGER NOT NULL DEFAULT 0,
        owner_id TEXT
    )",
    "CREATE TABLE IF NOT EXISTS mq_token_records (
        id TEXT PRIMARY KEY,
        connection_id TEXT NOT NULL,
        subject TEXT NOT NULL,
        algorithm TEXT NOT NULL,
        token_fingerprint TEXT NOT NULL,
        scope_json TEXT,
        actions_json TEXT NOT NULL DEFAULT '[]',
        expires_at TEXT,
        created_at TEXT NOT NULL,
        note TEXT NOT NULL DEFAULT ''
    )",
    "CREATE INDEX IF NOT EXISTS idx_mq_token_records_connection_subject
        ON mq_token_records (connection_id, subject, created_at DESC)",
    "CREATE INDEX IF NOT EXISTS idx_mq_token_records_fingerprint
        ON mq_token_records (token_fingerprint)",
    "CREATE TABLE IF NOT EXISTS saved_sql_folders (
        id TEXT PRIMARY KEY,
        connection_id TEXT NOT NULL,
        parent_folder_id TEXT,
        name TEXT NOT NULL DEFAULT '',
        order_index INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL DEFAULT '',
        updated_at TEXT NOT NULL DEFAULT ''
    )",
    "CREATE TABLE IF NOT EXISTS saved_sql_files (
        is_default_query INTEGER NOT NULL DEFAULT 0,
        id TEXT PRIMARY KEY,
        connection_id TEXT NOT NULL,
        folder_id TEXT,
        name TEXT NOT NULL DEFAULT '',
        database_name TEXT NOT NULL DEFAULT '',
        catalog_name TEXT,
        schema_name TEXT,
        sql_text TEXT NOT NULL DEFAULT '',
        order_index INTEGER NOT NULL DEFAULT 0,
        open_count INTEGER NOT NULL DEFAULT 0,
        opened_at TEXT,
        created_at TEXT NOT NULL DEFAULT '',
        updated_at TEXT NOT NULL DEFAULT ''
    )",
    "CREATE TABLE IF NOT EXISTS ai_configs (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL UNIQUE,
        model TEXT NOT NULL DEFAULT '',
        models TEXT NOT NULL DEFAULT '[]',
        config_json TEXT NOT NULL,
        is_default INTEGER NOT NULL DEFAULT 0
    )",
    "CREATE TABLE IF NOT EXISTS state_store (
        key TEXT PRIMARY KEY,
        value BLOB NOT NULL,
        content_type TEXT NOT NULL DEFAULT 'application/octet-stream',
        version INTEGER NOT NULL DEFAULT 1,
        payload BLOB DEFAULT x''
    )",
    "CREATE TABLE IF NOT EXISTS prompt_templates (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL UNIQUE,
        content TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL DEFAULT '',
        updated_at TEXT NOT NULL DEFAULT ''
    )",
];

fn migration_counts_json(preflight: &MigrationPreflight) -> String {
    serde_json::json!({
        "databasePlaintextCount": preflight.database_plaintext_count,
        "connectionCount": preflight.connection_count,
        "pluginSecretCount": preflight.plugin_secret_count,
        "aiSecretCount": preflight.ai_secret_count,
        "tunnelSecretCount": preflight.tunnel_secret_count,
        "syncCredentialCount": preflight.sync_credential_count,
    })
    .to_string()
}

fn migration_backup_paths(counts: &serde_json::Value) -> Result<Vec<String>, String> {
    let Some(value) = counts.get("backupPaths") else {
        return Ok(Vec::new());
    };
    serde_json::from_value::<Vec<String>>(value.clone())
        .map_err(|_| "Invalid migration backup manifest: backupPaths must be an array".to_string())
}

fn migration_error_code(error: &str) -> &'static str {
    if error.contains("MIGRATION_STATE_WRITE_FAILED") {
        "MIGRATION_STATE_WRITE_FAILED"
    } else if error.contains("MIGRATION_RESTORE_FAILED") {
        "MIGRATION_RESTORE_FAILED"
    } else if error.contains("MIGRATION_INTERRUPTED") {
        "MIGRATION_INTERRUPTED"
    } else if error.contains("BACKUP_FAILED") {
        "BACKUP_FAILED"
    } else if error.contains("MISSING_MANAGED_KEY") {
        "MISSING_MANAGED_KEY"
    } else if error.contains("ENCRYPTED_DATA_KEY_MISSING") {
        "ENCRYPTED_DATA_KEY_MISSING"
    } else if error.contains("SECRET_KEY_MISMATCH") {
        "SECRET_KEY_MISMATCH"
    } else if error.contains("SECRET_KEY_INVALID") {
        "SECRET_KEY_INVALID"
    } else if error.contains("KEY_FILE_UNAVAILABLE") {
        "KEY_FILE_UNAVAILABLE"
    } else if error.contains("KEYRING_ACCESS_FAILED") {
        "KEYRING_ACCESS_FAILED"
    } else if error.contains("KEYRING_WRITE_FAILED") {
        "KEYRING_WRITE_FAILED"
    } else if error.contains("MISSING_EXTERNAL_KEY") || error.contains("MISSING_PERSISTENT_KEY") {
        "MISSING_EXTERNAL_KEY"
    } else if error.contains("KEY_PROVIDER_UNAVAILABLE") {
        "KEY_PROVIDER_UNAVAILABLE"
    } else if error.contains("JSON") || error.contains("json") {
        "LEGACY_JSON_INVALID"
    } else if error.contains("verification") || error.contains("plaintext remains") {
        "VERIFICATION_FAILED"
    } else if error.contains("backup") {
        "BACKUP_FAILED"
    } else {
        "MIGRATION_FAILED"
    }
}

fn migration_safe_message(code: &str, _error: &str) -> String {
    match code {
        "MIGRATION_STATE_WRITE_FAILED" => {
            "Could not save the migration failure status; keep the backup and retry".to_string()
        }
        "MIGRATION_RESTORE_FAILED" => "Could not restore the database backup; keep the backup for recovery".to_string(),
        "MIGRATION_INTERRUPTED" => "The previous migration was interrupted; keep the backup and retry".to_string(),
        "MISSING_MANAGED_KEY" => "A managed data-directory secret key is required".to_string(),
        "ENCRYPTED_DATA_KEY_MISSING" => "The key for existing encrypted data is missing".to_string(),
        "SECRET_KEY_MISMATCH" => "The configured secret key cannot decrypt existing data".to_string(),
        "SECRET_KEY_INVALID" => "The configured secret key is invalid".to_string(),
        "KEY_FILE_UNAVAILABLE" => "The configured secret key file is unavailable".to_string(),
        "KEYRING_ACCESS_FAILED" => {
            "The platform credential store refused access to the DBX secret-store key".to_string()
        }
        "KEYRING_WRITE_FAILED" => {
            "DBX could not save the secret-store key in the platform credential store".to_string()
        }
        "MISSING_EXTERNAL_KEY" => "An external secret key is required".to_string(),
        "BACKUP_FAILED" => "Could not create a migration backup".to_string(),
        "LEGACY_JSON_INVALID" => "A legacy configuration file could not be read".to_string(),
        "VERIFICATION_FAILED" => "Encrypted data verification failed".to_string(),
        "KEY_PROVIDER_UNAVAILABLE" => "The local secret provider is unavailable".to_string(),
        _ => "Data migration failed; your original data was preserved".to_string(),
    }
}

const LEGACY_JSON_NAMES: &[&str] = &[
    "connections.json",
    "secrets.json",
    "ai_config.json",
    "ai_conversations.json",
    "query_history.json",
    "sidebar_layout.json",
];

fn file_digest(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).map_err(|_| "Cannot read migration source file".to_string())?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

impl Storage {
    pub async fn open(db_path: &Path) -> Result<Self, String> {
        Self::open_with_secret_key_policy(db_path, SecretKeyPolicy::PlatformDefault).await
    }

    pub async fn open_with_secret_key_policy(db_path: &Path, policy: SecretKeyPolicy) -> Result<Self, String> {
        let storage = Self::open_unmigrated(db_path).await?.with_secret_key_policy(policy);
        let preflight = storage.inspect_data_migration().await?;
        if preflight.needs_migration && !preflight.key_provider_available && !preflight.key_creation_allowed {
            return Err(preflight.error_code.unwrap_or_else(|| "KEY_PROVIDER_UNAVAILABLE".to_string()));
        }
        if preflight.database_plaintext_count > 0 || preflight.sync_credential_count > 0 {
            let codec = storage.secret_codec(preflight.key_creation_allowed)?;
            storage.run_database_legacy_migrations(&codec).await?;
        }
        Ok(storage)
    }

    /// Open the database schema without touching legacy plaintext data. The
    /// desktop and web applications use this entry point so the migration
    /// wizard can inspect and execute the upgrade visibly.
    pub async fn open_unmigrated(db_path: &Path) -> Result<Self, String> {
        let path = db_path.to_path_buf();
        let db_path = db_path.to_string_lossy().to_string();
        let db = connect_path_create_if_missing(&db_path).await?;
        let storage = Self {
            db,
            path,
            secret_key_policy: SecretKeyPolicy::PlatformDefault,
            secret_key_creation_allowed: true,
            secret_codec_cache: Arc::new(Mutex::new(None)),
            secret_key_error_cache: Arc::new(Mutex::new(None)),
            migration_failure: Arc::new(Mutex::new(None)),
            desktop_credential_recovery: false,
            credential_reset_confirmation: Arc::new(Mutex::new(None)),
        };
        // Best-effort: switching journal mode is itself a lock-sensitive
        // operation, so a transient failure here (e.g. another process
        // racing to open the same brand-new database file) must never stop
        // the app from starting.
        // Restrict as soon as the file exists, so the guarantee does not
        // depend on the journal-mode switch or the schema pass succeeding.
        restrict_db_file_permissions(&storage.path);
        storage.enable_wal_mode().await;
        let schema = storage.init_schema(false).await;
        // Second pass: the journal sidecars only appear once something has
        // written to the database, and this runs on the failure path too.
        restrict_db_file_permissions(&storage.path);
        schema?;
        Ok(storage)
    }

    pub fn with_secret_key_policy(mut self, policy: SecretKeyPolicy) -> Self {
        self.secret_key_policy = policy;
        self
    }

    pub fn with_secret_key_creation(mut self, allowed: bool) -> Self {
        self.secret_key_creation_allowed = allowed;
        self
    }

    pub async fn prepare_portable_secret_key(&self) -> Result<bool, String> {
        self.prepare_portable_secret_key_with(SecretCodec::from_platform_store).await
    }

    async fn prepare_portable_secret_key_with<F>(&self, platform_key: F) -> Result<bool, String>
    where
        F: FnOnce() -> Result<Option<SecretCodec>, String>,
    {
        if !matches!(self.secret_key_policy, SecretKeyPolicy::ManagedDataDir) {
            return Err("Portable key preparation requires a managed data-directory key".to_string());
        }
        match SecretCodec::resolve(SecretKeyPolicy::ManagedDataDir, self.data_dir(), false) {
            Ok(_) => return Ok(false),
            Err(error) if error == "MISSING_MANAGED_KEY" => {}
            Err(error) => return Err(error),
        }
        let has_ciphertext = self
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM connection_secrets WHERE secret_enc IS NOT NULL AND secret_enc <> '')",
                    [],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|error| error.to_string())
            })
            .await?;
        if !has_ciphertext {
            return Ok(false);
        }
        let Some(codec) = platform_key()? else {
            return Ok(false);
        };
        self.validate_existing_encrypted_data(codec).await.map_err(|_| "SECRET_KEY_MISMATCH".to_string())?;
        codec.persist_managed_data_dir_key(self.data_dir())?;
        self.invalidate_secret_codec();
        Ok(true)
    }

    /// Compatibility builder for callers that require an externally managed key.
    pub fn require_persistent_key(self) -> Self {
        self.with_secret_key_policy(SecretKeyPolicy::ExternalOnly)
    }

    pub fn require_persistent_secret_key(self) -> Self {
        self.require_persistent_key()
    }

    fn resolve_secret_key(&self, allow_create: bool) -> Result<SecretKeyResolution, String> {
        self.resolve_secret_key_with_error_cache(allow_create, true)
    }

    fn resolve_secret_key_with_error_cache(
        &self,
        allow_create: bool,
        use_cached_error: bool,
    ) -> Result<SecretKeyResolution, String> {
        if !allow_create && use_cached_error {
            let key_files = self.key_file_digests();
            let mut cache = self.secret_key_error_cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(cached) = cache.as_ref() {
                if cached.key_files == key_files {
                    return Err(cached.error.clone());
                }
                *cache = None;
            }
        }
        let resolved = SecretCodec::resolve(self.secret_key_policy, self.data_dir(), allow_create)?;
        // A fresh successful resolve supersedes any cached failure recorded
        // while the platform store was locked or unavailable, so read-only
        // callers stop serving the stale error once the provider recovers.
        *self.secret_key_error_cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        Ok(resolved)
    }

    fn cache_secret_key_error(&self, error: &str, key_files: Vec<(PathBuf, Option<[u8; 32]>)>) {
        *self.secret_key_error_cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(CachedSecretKeyError { error: error.to_string(), key_files });
    }

    /// Resolution cost is dominated by the platform credential store, so the
    /// codec is cached for the process. Key files are re-digested on every use,
    /// and migration invalidates the cache, so no caller serves material that
    /// the provider no longer agrees with. Callers that must observe a key
    /// change immediately (status probes, migration) use `resolve_secret_key`.
    fn secret_codec(&self, allow_create: bool) -> Result<SecretCodec, String> {
        if let Some(cached) = self.cached_secret_codec() {
            return Ok(cached);
        }
        let key_files = self.key_file_digests();
        let codec = self.resolve_secret_key(allow_create).map(|resolved| resolved.codec)?;
        // Pair the codec with the pre-resolve digests, and only when the key
        // files are unchanged across the resolve. A pair taken after resolving
        // could combine a stale codec with fresh digests, which the use-time
        // digest check would then never reject.
        self.cache_secret_codec_if_unchanged(codec, key_files);
        Ok(codec)
    }

    fn cached_secret_codec(&self) -> Option<SecretCodec> {
        let mut cache = self.secret_codec_cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let cached = cache.as_ref()?;
        let codec = cached.codec;
        let resolved_key_files = cached.key_files.clone();
        if resolved_key_files != self.key_file_digests() {
            // A key file was added, replaced, or removed after resolution.
            *cache = None;
            return None;
        }
        Some(codec)
    }

    fn cache_secret_codec(&self, codec: SecretCodec, key_files: Vec<(PathBuf, Option<[u8; 32]>)>) {
        let entry = CachedSecretCodec { codec, key_files };
        *self.secret_codec_cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(entry);
    }

    fn cache_secret_codec_if_unchanged(&self, codec: SecretCodec, before: Vec<(PathBuf, Option<[u8; 32]>)>) {
        if self.key_file_digests() == before {
            self.cache_secret_codec(codec, before);
        } else {
            self.invalidate_secret_codec();
        }
    }

    fn invalidate_secret_codec(&self) {
        *self.secret_codec_cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        *self.secret_key_error_cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// Digest of every file that can supply key material on its own. Comparing
    /// these on use costs a few small reads instead of a credential-store
    /// round trip, and still catches a key file replaced outside DBX.
    fn key_file_digests(&self) -> Vec<(PathBuf, Option<[u8; 32]>)> {
        use sha2::Digest;
        key_file_candidates(self.data_dir())
            .into_iter()
            .map(|path| {
                let digest = std::fs::read(&path).ok().map(|contents| sha2::Sha256::digest(contents).into());
                (path, digest)
            })
            .collect()
    }

    async fn secret_codec_for_write(&self, needs_key: bool) -> Result<SecretCodec, String> {
        match self.secret_codec(false) {
            Ok(codec) => Ok(codec),
            Err(error)
                if matches!(
                    error.as_str(),
                    "MISSING_MANAGED_KEY" | "MISSING_EXTERNAL_KEY" | "KEY_PROVIDER_UNAVAILABLE"
                ) =>
            {
                if !needs_key {
                    return Ok(SecretCodec::new([0u8; 32]));
                }
                if !self.secret_key_creation_allowed {
                    return Err(error);
                }
                let has_ciphertext = self
                    .with_conn(|conn| {
                        conn.query_row(
                            "SELECT EXISTS(SELECT 1 FROM connection_secrets WHERE secret_enc IS NOT NULL AND secret_enc <> '')",
                            [],
                            |row| row.get::<_, bool>(0),
                        )
                        .map_err(|error| error.to_string())
                    })
                    .await?;
                if has_ciphertext {
                    return Err("ENCRYPTED_DATA_KEY_MISSING".to_string());
                }
                self.secret_codec(true)
            }
            Err(error) => Err(error),
        }
    }

    fn secret_codec_for_write_in_conn(&self, conn: &Connection, needs_key: bool) -> Result<SecretCodec, String> {
        match self.secret_codec(false) {
            Ok(codec) => Ok(codec),
            Err(error)
                if matches!(
                    error.as_str(),
                    "MISSING_MANAGED_KEY" | "MISSING_EXTERNAL_KEY" | "KEY_PROVIDER_UNAVAILABLE"
                ) =>
            {
                if !needs_key {
                    return Ok(SecretCodec::new([0u8; 32]));
                }
                if !self.secret_key_creation_allowed {
                    return Err(error);
                }
                let has_ciphertext = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM connection_secrets WHERE secret_enc IS NOT NULL AND secret_enc <> '')",
                    [],
                    |row| row.get::<_, bool>(0),
                ).map_err(|error| error.to_string())?;
                if has_ciphertext {
                    return Err("ENCRYPTED_DATA_KEY_MISSING".to_string());
                }
                self.secret_codec(true)
            }
            Err(error) => Err(error),
        }
    }

    /// Multiple `dbx` processes can end up pointed at the same data directory
    /// (e.g. a portable install shared by several users on one machine).
    /// WAL mode lets readers and writers proceed without blocking each other,
    /// which combined with `TransactionBehavior::Immediate` on every write
    /// transaction (see `conn.transaction_with_behavior` call sites below)
    /// avoids the instant `SQLITE_BUSY` that a deferred transaction's
    /// SHARED-to-RESERVED lock upgrade can trigger under concurrent access.
    /// Never fails: this is a best-effort upgrade, retried a handful of
    /// times, that logs and gives up rather than blocking startup.
    async fn enable_wal_mode(&self) {
        const ATTEMPTS: u32 = 5;
        for attempt in 1..=ATTEMPTS {
            let result = self
                .with_conn(|conn| {
                    conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get::<_, String>(0))
                        .map_err(|e| e.to_string())
                })
                .await;
            match result {
                Ok(mode) if mode.eq_ignore_ascii_case("wal") => return,
                Ok(mode) => {
                    // Non-lock reasons WAL can't apply (e.g. an in-memory
                    // database in tests) won't be fixed by retrying.
                    warn!("dbx.db journal_mode did not switch to WAL (got '{mode}'); concurrent multi-process access may hit 'database is locked' more often");
                    return;
                }
                Err(_) if attempt < ATTEMPTS => {
                    std::thread::sleep(std::time::Duration::from_millis(100 * attempt as u64));
                }
                Err(error) => {
                    warn!("dbx.db could not switch journal_mode to WAL after {ATTEMPTS} attempts: {error}; concurrent multi-process access may hit 'database is locked' more often");
                    return;
                }
            }
        }
    }

    /// Directory containing the SQLite database (`dbx.db`). SSH host keys are
    /// stored in `<data_dir>/known_hosts` so dbx never touches `~/.ssh`.
    pub fn data_dir(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new("."))
    }

    /// Hash logical rows so changes still in SQLite's WAL and same-size
    /// replacement JSON files invalidate the cached migration scan.
    async fn migration_source_fingerprint(&self) -> Result<String, String> {
        let mut digest = self
            .with_conn(|conn| {
                use sha2::{Digest, Sha256};
                let mut digest = Sha256::new();
                for table in [
                    "connections",
                    "connection_secrets",
                    "ai_configs",
                    "ai_config",
                    "ai_provider_configs",
                    "tunnel_profiles",
                    "app_settings",
                ] {
                    digest.update(table.as_bytes());
                    let mut stmt = conn
                        .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
                        .map_err(|_| "Cannot inspect migration source")?;
                    let columns = stmt.column_count();
                    let mut rows = stmt.query([]).map_err(|_| "Cannot inspect migration source")?;
                    while let Some(row) = rows.next().map_err(|_| "Cannot inspect migration source")? {
                        for i in 0..columns {
                            let value = format!("{:?}", row.get_ref(i).map_err(|_| "Cannot inspect migration source")?);
                            digest.update((value.len() as u64).to_le_bytes());
                            digest.update(value.as_bytes());
                        }
                    }
                }
                Ok(digest)
            })
            .await?;
        use sha2::Digest;
        for name in LEGACY_JSON_NAMES {
            digest.update(name.as_bytes());
            let path = self.data_dir().join(name);
            if path.exists() {
                digest.update(file_digest(&path)?.as_bytes());
            }
        }
        Ok(format!("{:x}", digest.finalize()))
    }

    pub async fn inspect_data_migration(&self) -> Result<MigrationPreflight, String> {
        self.inspect_data_migration_with_error_cache(true).await
    }

    /// Repeat the read-only migration probe after an explicit user action.
    /// Only this call bypasses a cached provider failure; its success or error
    /// replaces that cache before ordinary startup/background reads resume.
    pub async fn retry_data_migration_inspection(&self) -> Result<MigrationPreflight, String> {
        self.inspect_data_migration_with_error_cache(false).await
    }

    async fn inspect_data_migration_with_error_cache(
        &self,
        use_cached_key_error: bool,
    ) -> Result<MigrationPreflight, String> {
        let files = self.legacy_json_files().await?;
        let mut stored = self.load_migration_state().await?;
        let failure = self.migration_failure.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(failure) = failure {
            stored.state = MigrationState::Failed;
            stored.error_message = Some(migration_safe_message(&failure.code, ""));
            stored.error_code = Some(failure.code);
            stored.backup_path = failure.backup_path.or(stored.backup_path);
        } else if stored.state == MigrationState::Running && !self.migration_is_active()? {
            // A process exit releases the lock. Report interruption without
            // modifying the database during a status request.
            stored.state = MigrationState::Failed;
            stored.error_code = Some("MIGRATION_INTERRUPTED".to_string());
            stored.error_message = Some(migration_safe_message("MIGRATION_INTERRUPTED", ""));
        }
        let current_fingerprint = self.migration_source_fingerprint().await?;
        let cached_scan: Option<(i64, i64, i64, i64, i64, i64, i64)> =
            if stored.source_fingerprint.as_deref() == Some(current_fingerprint.as_str()) {
                serde_json::from_str::<serde_json::Value>(&stored.counts_json).ok().and_then(|value| {
                    // A state transition may update source_fingerprint without a scan.
                    // Legacy caches lacking their own fingerprint must be rescanned.
                    (value["cachedScanFingerprint"].as_str() == Some(current_fingerprint.as_str()))
                        .then(|| serde_json::from_value(value["cachedScan"].clone()).ok())
                        .flatten()
                })
            } else {
                None
            };
        let (plaintext, encrypted, connections, plugins, ai, tunnels, sync_credentials) = match cached_scan {
            Some(scan) => scan,
            None => {
                self.with_conn(|conn| {
                    let plaintext: i64 = conn
                        .query_row("SELECT COUNT(*) FROM connection_secrets WHERE secret <> ''", [], |row| row.get(0))
                        .map_err(|e| e.to_string())?;
                    let encrypted: i64 = conn
                        .query_row(
                            "SELECT COUNT(*) FROM connection_secrets WHERE secret_enc IS NOT NULL AND secret_enc <> ''",
                            [],
                            |row| row.get(0),
                        )
                        .map_err(|e| e.to_string())?;
                    let connections: i64 = conn
                        .query_row("SELECT COUNT(*) FROM connections", [], |row| row.get(0))
                        .map_err(|e| e.to_string())?;
                    let plugins: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM connection_secrets WHERE key LIKE 'plugin_connection.%' AND secret <> ''",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                    let ai: i64 = 0;
                    let tunnels = count_tunnel_secret_rows(conn)?;
                    let inline_connections: i64 = {
                        let mut statement =
                            conn.prepare("SELECT config_json FROM connections").map_err(|e| e.to_string())?;
                        let rows = statement.query_map([], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())?;
                        let mut count = 0;
                        for row in rows {
                            let json = row.map_err(|e| e.to_string())?;
                            // Legacy rows saved by older app versions may carry a db_type the
                            // current enum no longer knows (e.g. pre-plugin `s3`). load_connections
                            // skips those at runtime, so they must not brick the migration either.
                            let config: ConnectionConfig = match serde_json::from_str(&json) {
                                Ok(config) => config,
                                Err(error) => {
                                    warn!("Skipping unreadable saved connection during migration preflight: {error}");
                                    continue;
                                }
                            };
                            if connection_config_has_inline_secrets(&config) {
                                count += 1;
                            }
                        }
                        count
                    };
                    let sync_credentials: i64 = conn
                        .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| {
                            row.get::<_, String>(0)
                        })
                        .optional()
                        .map_err(|e| e.to_string())?
                        .map(|json| {
                            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
                                .ok()
                                .map(|settings| {
                                    ["local_device_secret", "webdav_sync_secrets_passphrase"]
                                        .iter()
                                        .filter(|key| settings.get(**key).is_some_and(nonempty_json_value))
                                        .count()
                                        + settings
                                            .get("webdav_passwords")
                                            .and_then(serde_json::Value::as_object)
                                            .map_or(0, serde_json::Map::len)
                                })
                                .unwrap_or(0) as i64
                        })
                        .unwrap_or(0);
                    Ok((plaintext + inline_connections, encrypted, connections, plugins, ai, tunnels, sync_credentials))
                })
                .await?
            }
        };
        // This probe is deliberately read-only. It must not create a keyring
        // entry, key file, or change permissions while displaying status.
        let key_files_before = self.key_file_digests();
        let key_probe = self.resolve_secret_key_with_error_cache(false, use_cached_key_error);
        if let Err(error) = key_probe.as_ref() {
            // Keep one startup probe from being repeated by each subsequent
            // storage read while the desktop keyring is locked or unavailable.
            self.cache_secret_key_error(error, key_files_before.clone());
        }
        let mut key_provider_available = key_probe.is_ok();
        let database_plaintext_count = (plaintext + ai + tunnels).max(0) as usize;
        let has_legacy_data =
            database_plaintext_count > 0 || sync_credentials > 0 || files.iter().any(|file| file.exists);
        let key_creation_allowed = key_probe
            .as_ref()
            .err()
            .is_some_and(|error| matches!(error.as_str(), "MISSING_MANAGED_KEY" | "KEY_PROVIDER_UNAVAILABLE"))
            && !matches!(self.secret_key_policy, SecretKeyPolicy::ExternalOnly)
            && encrypted == 0
            && (database_plaintext_count > 0 || sync_credentials > 0 || files.iter().any(|file| file.exists));
        let mut key_error_code = key_probe.as_ref().err().map(|error| migration_error_code(error).to_string());
        if let Ok(resolved) = key_probe.as_ref() {
            if encrypted > 0 && self.validate_existing_encrypted_data(resolved.codec).await.is_err() {
                key_provider_available = false;
                key_error_code = Some("SECRET_KEY_MISMATCH".to_string());
            }
        } else if encrypted > 0
            && matches!(
                key_error_code.as_deref(),
                Some("MISSING_MANAGED_KEY") | Some("MISSING_EXTERNAL_KEY") | Some("KEY_PROVIDER_UNAVAILABLE")
            )
        {
            key_error_code = Some("ENCRYPTED_DATA_KEY_MISSING".to_string());
        }
        // External-only profiles require explicit configuration. Managed
        // profiles may create their key later, but never when ciphertext
        // already exists without its original key.
        let missing_required_key =
            !key_provider_available && matches!(self.secret_key_policy, SecretKeyPolicy::ExternalOnly);
        let missing_existing_key = encrypted > 0 && !key_provider_available;
        let fatal_key_error = key_error_code.as_deref().is_some_and(|code| {
            matches!(
                code,
                "SECRET_KEY_INVALID"
                    | "SECRET_KEY_MISMATCH"
                    | "KEY_FILE_UNAVAILABLE"
                    | "KEYRING_ACCESS_FAILED"
                    | "KEYRING_WRITE_FAILED"
                    | "MISSING_EXTERNAL_KEY"
                    | "ENCRYPTED_DATA_KEY_MISSING"
            )
        });
        let key_status = match key_error_code.as_deref() {
            Some("SECRET_KEY_INVALID") => MigrationKeyStatus::Invalid,
            Some("SECRET_KEY_MISMATCH") => MigrationKeyStatus::Mismatch,
            Some("ENCRYPTED_DATA_KEY_MISSING") => MigrationKeyStatus::MissingForCiphertext,
            Some("KEY_PROVIDER_UNAVAILABLE") | Some("MISSING_MANAGED_KEY") if key_creation_allowed => {
                MigrationKeyStatus::WillCreate
            }
            Some(_) => MigrationKeyStatus::Unavailable,
            None if key_provider_available => MigrationKeyStatus::Ready,
            None => MigrationKeyStatus::Unavailable,
        };
        let source_changed = stored.source_fingerprint.as_deref().is_some_and(|value| value != current_fingerprint);
        let state = if matches!(stored.state, MigrationState::Failed | MigrationState::Running) {
            stored.state.clone()
        } else if has_legacy_data
            && (fatal_key_error
                || missing_required_key
                || missing_existing_key
                || source_changed
                || matches!(stored.state, MigrationState::Succeeded | MigrationState::NotRequired))
        {
            MigrationState::Pending
        } else if !has_legacy_data && matches!(stored.state, MigrationState::Pending) {
            MigrationState::NotRequired
        } else {
            stored.state.clone()
        };
        let needs_migration = matches!(state, MigrationState::Failed | MigrationState::Running)
            || (has_legacy_data && !matches!(state, MigrationState::Succeeded | MigrationState::NotRequired));
        let key_recovery_required =
            !needs_migration && (fatal_key_error || missing_required_key || missing_existing_key);
        let (error_code, error_message) = if let Some(code) = key_error_code.clone() {
            let message = match code.as_str() {
                "MISSING_MANAGED_KEY" => {
                    "A managed data-directory secret key will be created when migration or first secret write starts"
                }
                "ENCRYPTED_DATA_KEY_MISSING" => "The key for existing encrypted data is missing",
                "SECRET_KEY_INVALID" => "The configured secret key is invalid",
                "SECRET_KEY_MISMATCH" => "The configured secret key cannot decrypt existing data",
                "KEY_FILE_UNAVAILABLE" => "The configured secret key file is unavailable",
                "KEYRING_ACCESS_FAILED" => "The platform credential store refused access to the DBX secret-store key",
                "KEYRING_WRITE_FAILED" => "DBX could not save the secret-store key in the platform credential store",
                "MISSING_EXTERNAL_KEY" => "An external secret key is required",
                _ => "The local secret provider is unavailable",
            };
            (Some(code), Some(message.to_string()))
        } else if stored.state == MigrationState::Failed && stored.error_code.is_some() {
            let code = migration_error_code(stored.error_code.as_deref().unwrap()).to_string();
            let message = migration_safe_message(&code, "");
            (Some(code), Some(message))
        } else if missing_required_key {
            (Some("MISSING_EXTERNAL_KEY".to_string()), Some("An external secret key is required".to_string()))
        } else if missing_existing_key {
            (
                Some("ENCRYPTED_DATA_KEY_MISSING".to_string()),
                Some("The key for existing encrypted data is missing".to_string()),
            )
        } else {
            (stored.error_code, stored.error_message)
        };
        let key_source = key_probe
            .as_ref()
            .map(|resolved| resolved.source.as_str())
            .unwrap_or(SecretKeySource::Unavailable.as_str())
            .to_string();
        // Reuse a successful read during the subsequent migration start. This
        // keeps the read-only preflight and the first migration write from
        // prompting the platform credential store twice in one action.
        if key_provider_available {
            if let Ok(resolved) = key_probe.as_ref() {
                self.cache_secret_codec_if_unchanged(resolved.codec, key_files_before);
            }
        }
        let mut preflight = MigrationPreflight {
            migration_id: SECRET_STORE_MIGRATION_ID.to_string(),
            state,
            needs_migration,
            key_recovery_required,
            encrypted_record_count: encrypted.max(0) as usize,
            credential_reset_allowed: false,
            credential_reset_blocked_reason: None,
            key_provider_available,
            key_status,
            key_creation_allowed,
            database_plaintext_count,
            connection_count: connections.max(0) as usize,
            plugin_secret_count: plugins.max(0) as usize,
            ai_secret_count: ai.max(0) as usize,
            tunnel_secret_count: tunnels.max(0) as usize,
            sync_credential_count: sync_credentials.max(0) as usize,
            legacy_json_files: files,
            backup_required: needs_migration,
            backup_path: stored.backup_path,
            error_message,
            error_code,
            data_dir: self.data_dir().to_string_lossy().to_string(),
            backup_dir: self.data_dir().to_string_lossy().to_string(),
            key_file_configured: std::env::var_os("DBX_SECRET_KEY_FILE").is_some(),
            key_file_readable: std::env::var("DBX_SECRET_KEY_FILE")
                .ok()
                .is_some_and(|path| std::fs::read_to_string(path).is_ok()),
            persistent_key_configured: key_provider_available,
            key_source,
        };
        preflight.credential_reset_blocked_reason = self.credential_reset_blocked_reason(&preflight);
        preflight.credential_reset_allowed = preflight.credential_reset_blocked_reason.is_none();
        Ok(preflight)
    }

    async fn validate_existing_encrypted_data(&self, codec: SecretCodec) -> Result<(), String> {
        self.with_conn(move |conn| {
            let mut statement = conn
                .prepare(
                    "SELECT connection_id, key, secret_enc FROM connection_secrets
                     WHERE secret_enc IS NOT NULL AND secret_enc <> ''",
                )
                .map_err(|error| error.to_string())?;
            let rows = statement
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))
                .map_err(|error| error.to_string())?;
            for row in rows {
                let (connection_id, key, envelope) = row.map_err(|error| error.to_string())?;
                codec.decrypt(&connection_id, &key, &envelope).map_err(|_| "SECRET_KEY_MISMATCH".to_string())?;
            }
            Ok(())
        })
        .await
    }

    fn migration_is_active(&self) -> Result<bool, String> {
        let file =
            match std::fs::OpenOptions::new().read(true).write(true).open(self.data_dir().join(MIGRATION_LOCK_FILE)) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(_) => return Err("MIGRATION_LOCK_UNAVAILABLE".to_string()),
            };
        match fs2::FileExt::try_lock_exclusive(&file) {
            Ok(()) => Ok(false), // Closing the handle releases the probe lock.
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(true),
            Err(_) => Err("MIGRATION_LOCK_UNAVAILABLE".to_string()),
        }
    }

    fn lock_data_migration(&self) -> Result<std::fs::File, String> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(self.data_dir().join(MIGRATION_LOCK_FILE))
            .map_err(|_| "MIGRATION_LOCK_UNAVAILABLE".to_string())?;
        fs2::FileExt::try_lock_exclusive(&file).map_err(|error| {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                "MIGRATION_IN_PROGRESS".to_string()
            } else {
                "MIGRATION_LOCK_UNAVAILABLE".to_string()
            }
        })?;
        Ok(file)
    }

    pub async fn start_data_migration(&self) -> Result<MigrationReport, String> {
        let _lock = DATA_MIGRATION_LOCK.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
        let _file_lock = self.lock_data_migration()?;
        *self.migration_failure.lock().unwrap_or_else(|p| p.into_inner()) = None;
        self.invalidate_secret_codec();
        let mut backup_path: Option<String> = None;
        let mut data_started = false;
        let result = async {
            let preflight = self.inspect_data_migration().await?;
            if preflight.is_ready() {
                return Ok(MigrationReport {
                    migration_id: SECRET_STORE_MIGRATION_ID.to_string(),
                    state: preflight.state,
                    backup_path: preflight.backup_path,
                    database_plaintext_count: 0,
                    legacy_json_files: Vec::new(),
                    verified_secret_count: 0,
                    error_code: None,
                    error_message: None,
                });
            }
            if !preflight.key_provider_available && !preflight.key_creation_allowed {
                return Err(preflight.error_code.unwrap_or_else(|| "KEY_PROVIDER_UNAVAILABLE".to_string()));
            }
            self.set_migration_state(
                MigrationState::Running,
                None,
                None,
                None,
                Some(&migration_counts_json(&preflight)),
            )
            .await?;
            backup_path = Some(self.create_migration_backup().await.map_err(|_| "BACKUP_FAILED".to_string())?);
            let backup_path = backup_path.as_deref().unwrap();
            self.set_migration_state(MigrationState::Running, Some(backup_path), None, None, None).await?;
            data_started = true;
            let codec = self.secret_codec(preflight.key_creation_allowed)?;
            self.run_database_legacy_migrations(&codec).await?;
            self.migrate_from_json_staged(self.data_dir()).await?;
            let verified = self.verify_migration().await?;
            let renamed = self.finalize_legacy_json_files().await?;
            self.set_migration_state(
                MigrationState::Succeeded,
                Some(backup_path),
                None,
                None,
                Some(&{
                    let mut counts: serde_json::Value =
                        serde_json::from_str(&migration_counts_json(&preflight)).unwrap();
                    let mut files = serde_json::Map::new();
                    for name in &renamed {
                        let name = format!("{name}.bak");
                        files.insert(
                            name.clone(),
                            serde_json::Value::String(file_digest(&self.data_dir().join(&name))?),
                        );
                    }
                    counts["legacyBakFiles"] = serde_json::Value::Object(files);
                    counts.to_string()
                }),
            )
            .await?;
            Ok::<MigrationReport, String>(MigrationReport {
                migration_id: SECRET_STORE_MIGRATION_ID.to_string(),
                state: MigrationState::Succeeded,
                backup_path: Some(backup_path.to_string()),
                database_plaintext_count: preflight.database_plaintext_count,
                legacy_json_files: renamed,
                verified_secret_count: verified,
                error_code: None,
                error_message: None,
            })
        }
        .await;
        match result {
            Ok(report) => Ok(report),
            Err(error) => {
                self.invalidate_secret_codec();
                let mut code = migration_error_code(&error).to_string();
                if data_started {
                    if let Some(path) = backup_path.as_deref() {
                        if self.restore_database_backup(path).await.is_err() {
                            code = "MIGRATION_RESTORE_FAILED".to_string();
                        }
                    }
                }
                if self
                    .set_migration_state(MigrationState::Failed, backup_path.as_deref(), Some(&code), Some(&code), None)
                    .await
                    .is_err()
                {
                    code = "MIGRATION_STATE_WRITE_FAILED".to_string();
                    // A read-only status request must still report the failed
                    // action if SQLite cannot persist it. After process exit,
                    // a retained running record is detected via the file lock.
                    *self.migration_failure.lock().unwrap_or_else(|p| p.into_inner()) =
                        Some(MigrationFailure { code: code.clone(), backup_path });
                }
                if code == "MIGRATION_STATE_WRITE_FAILED" || code == "MIGRATION_RESTORE_FAILED" {
                    Err(code)
                } else {
                    Err(error)
                }
            }
        }
    }

    pub async fn retry_data_migration(&self) -> Result<MigrationReport, String> {
        self.start_data_migration().await
    }

    pub async fn cleanup_migration_backups(&self) -> Result<(), String> {
        let _lock = DATA_MIGRATION_LOCK.get_or_init(|| tokio::sync::Mutex::new(())).lock().await;
        let record = self.load_migration_state().await?;
        if record.state != MigrationState::Succeeded {
            return Err("Migration backups may only be cleaned after success".to_string());
        }
        let mut counts: serde_json::Value =
            serde_json::from_str(&record.counts_json).map_err(|_| "Invalid migration backup manifest")?;
        let mut paths = migration_backup_paths(&counts)?;
        if let Some(path) = record.backup_path {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        let root = self.data_dir().canonicalize().map_err(|_| "Cannot access migration backup directory")?;
        let mut backups = Vec::new();
        for path in paths {
            let path = PathBuf::from(path);
            if !path.exists() {
                continue;
            }
            let candidate = path.canonicalize().map_err(|_| "Invalid migration backup path")?;
            if candidate.parent() != Some(root.as_path())
                || !candidate
                    .file_name()
                    .and_then(|v| v.to_str())
                    .is_some_and(|v| v.starts_with("dbx-secret-migration-"))
                || path.symlink_metadata().map_err(|_| "Invalid migration backup path")?.file_type().is_symlink()
            {
                return Err("Invalid migration backup path".to_string());
            }
            backups.push(path);
        }
        let mut legacy = Vec::new();
        if let Some(files) = counts["legacyBakFiles"].as_object() {
            for (name, expected_hash) in files {
                if !LEGACY_JSON_NAMES.iter().any(|allowed| name == &format!("{allowed}.bak")) {
                    return Err("Invalid legacy backup manifest".to_string());
                }
                let path = self.data_dir().join(name);
                if !path.exists() {
                    continue;
                }
                if path.symlink_metadata().map_err(|_| "Cannot inspect legacy backup")?.file_type().is_symlink()
                    || expected_hash.as_str() != Some(file_digest(&path)?.as_str())
                {
                    return Err("Legacy backup changed; manual inspection is required".to_string());
                }
                legacy.push(path);
            }
        }
        // Validate every manifest entry before removing any file.
        for path in legacy {
            std::fs::remove_file(path).map_err(|_| "Cannot clean legacy backup")?;
        }
        for path in backups {
            std::fs::remove_dir_all(path).map_err(|_| "Cannot clean migration backup")?;
        }
        counts["legacyBakFiles"] = serde_json::json!({});
        counts["backupPaths"] = serde_json::json!([]);
        self.with_conn(move |conn| {
            conn.execute(
                "UPDATE data_migrations SET backup_path=NULL, counts_json=?1 WHERE migration_id=?2",
                params![counts.to_string(), SECRET_STORE_MIGRATION_ID],
            )
            .map_err(|_| "Cannot update backup manifest")?;
            Ok(())
        })
        .await
    }

    async fn restore_database_backup(&self, backup_path: &str) -> Result<(), String> {
        let backup = PathBuf::from(backup_path).join(STORAGE_DB_FILE_NAME);
        if !backup.is_file() {
            return Err("migration database backup is missing".to_string());
        }
        let live = self.path.clone();
        self.with_conn(move |_conn| {
            let source =
                Connection::open_with_flags(&backup, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
            source.backup(DatabaseName::Main, &live, None).map_err(|e| e.to_string())
        })
        .await
    }

    async fn legacy_json_files(&self) -> Result<Vec<LegacyJsonFileStatus>, String> {
        let names = [
            "connections.json",
            "secrets.json",
            "ai_config.json",
            "ai_conversations.json",
            "query_history.json",
            "sidebar_layout.json",
        ];
        names
            .into_iter()
            .map(|name| {
                let path = self.data_dir().join(name);
                let metadata = std::fs::metadata(&path).ok();
                Ok(LegacyJsonFileStatus {
                    name: name.to_string(),
                    exists: metadata.is_some(),
                    bytes: metadata.map(|m| m.len()).unwrap_or(0),
                })
            })
            .collect()
    }

    async fn load_migration_state(&self) -> Result<MigrationStateRecord, String> {
        self.with_conn(|conn| {
            type MigrationStateRow = (String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>);
            let row: Option<MigrationStateRow> = conn
                .query_row(
                    "SELECT state, backup_path, error_code, error_message, source_fingerprint, counts_json FROM data_migrations WHERE migration_id = ?1",
                    [SECRET_STORE_MIGRATION_ID],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((state, backup, error_code, error_message, source_fingerprint, counts_json)) = row else {
                return Ok(MigrationStateRecord::default());
            };
            let state = serde_json::from_value(serde_json::Value::String(state)).unwrap_or(MigrationState::Pending);
            Ok(MigrationStateRecord { state, backup_path: backup, error_code, error_message, source_fingerprint, counts_json: counts_json.unwrap_or_else(|| "{}".to_string()) })
        })
        .await
    }

    async fn set_migration_state(
        &self,
        state: MigrationState,
        backup_path: Option<&str>,
        error_code: Option<&str>,
        error_message: Option<&str>,
        counts_json: Option<&str>,
    ) -> Result<(), String> {
        let state = serde_json::to_value(state).map_err(|e| e.to_string())?.as_str().unwrap_or("pending").to_string();
        let backup_path = backup_path.map(ToOwned::to_owned);
        let error_code = error_code.map(ToOwned::to_owned);
        let error_message = error_message
            .map(|value| migration_safe_message(error_code.as_deref().unwrap_or("MIGRATION_FAILED"), value));
        let previous = self.load_migration_state().await?;
        let mut counts: serde_json::Value =
            serde_json::from_str(&previous.counts_json).map_err(|_| "Invalid migration backup manifest".to_string())?;
        if let Some(update) = counts_json {
            let update: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(update).map_err(|_| "Invalid migration state update".to_string())?;
            for (key, value) in update {
                counts[&key] = value;
            }
        }
        let mut paths = migration_backup_paths(&counts)?;
        for path in previous.backup_path.iter().chain(backup_path.iter()) {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        counts["backupPaths"] = serde_json::json!(paths);
        // Never associate pre-migration scan counts with the post-migration source.
        if let Some(object) = counts.as_object_mut() {
            object.remove("cachedScan");
            object.remove("cachedScanFingerprint");
        }
        let counts_json = counts.to_string();
        let backup_path = backup_path.or(previous.backup_path);
        let source_fingerprint =
            if state == "failed" { None } else { Some(self.migration_source_fingerprint().await?) };
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO data_migrations (migration_id,state,source_fingerprint,counts_json,backup_path,error_code,error_message,started_at,completed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,datetime('now'),CASE WHEN ?2 IN ('succeeded','not_required') THEN datetime('now') ELSE NULL END)
                 ON CONFLICT(migration_id) DO UPDATE SET state=excluded.state, backup_path=excluded.backup_path,
                 source_fingerprint=excluded.source_fingerprint, counts_json=excluded.counts_json,
                 error_code=excluded.error_code, error_message=excluded.error_message,
                 completed_at=excluded.completed_at",
                params![SECRET_STORE_MIGRATION_ID, state, source_fingerprint, counts_json, backup_path, error_code, error_message],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    async fn create_migration_backup(&self) -> Result<String, String> {
        let root = self.data_dir().join(format!("dbx-secret-migration-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        restrict_backup_permissions(&root);
        let result = async {
            let backup_db = root.join(STORAGE_DB_FILE_NAME);
            let backup_db_for_sqlite = backup_db.clone();
            self.with_conn(move |conn| {
                conn.backup(DatabaseName::Main, &backup_db_for_sqlite, None).map_err(|e| e.to_string())
            })
            .await?;
            for name in [
                "connections.json",
                "secrets.json",
                "ai_config.json",
                "ai_conversations.json",
                "query_history.json",
                "sidebar_layout.json",
            ] {
                let source = self.data_dir().join(name);
                if source.is_file() {
                    std::fs::copy(&source, root.join(name)).map_err(|e| e.to_string())?;
                }
            }
            for entry in std::fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
                restrict_backup_file_permissions(&entry.path());
            }
            Ok::<(), String>(())
        }
        .await;
        match result {
            Ok(()) => Ok(root.to_string_lossy().to_string()),
            Err(error) => {
                // A failed backup may already contain a plaintext JSON copy.
                // Remove the temporary directory before reporting failure so a
                // retry cannot accumulate an untracked sensitive backup.
                let _ = std::fs::remove_dir_all(&root);
                Err(error)
            }
        }
    }

    async fn verify_migration(&self) -> Result<usize, String> {
        let codec = self.secret_codec(false)?;
        self.with_conn(move |conn| {
            let mut statement = conn
                .prepare("SELECT connection_id,key,secret,secret_enc FROM connection_secrets")
                .map_err(|e| e.to_string())?;
            let rows = statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            let mut count = 0;
            for row in rows {
                let (namespace, key, legacy, encrypted) = row.map_err(|e| e.to_string())?;
                if !legacy.is_empty() {
                    return Err("plaintext secret remains after migration".to_string());
                }
                if let Some(encrypted) = encrypted.filter(|value| !value.is_empty()) {
                    codec.decrypt(&namespace, &key, &encrypted)?;
                    count += 1;
                }
            }
            let mut configs = conn.prepare("SELECT config_json FROM connections").map_err(|e| e.to_string())?;
            for row in configs.query_map([], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())? {
                let json = row.map_err(|e| e.to_string())?;
                // Rows skipped by the migrator (unreadable legacy db_type) keep their stored
                // config_json; only readable rows are verified here.
                let config: ConnectionConfig = match serde_json::from_str(&json) {
                    Ok(config) => config,
                    Err(error) => {
                        warn!("Skipping unreadable saved connection after migration: {error}");
                        continue;
                    }
                };
                if connection_config_has_inline_secrets(&config) {
                    return Err("plaintext connection configuration remains after migration".to_string());
                }
            }
            let mut statement = conn.prepare("SELECT config_json FROM tunnel_profiles").map_err(|e| e.to_string())?;
            for row in statement.query_map([], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())? {
                let json = row.map_err(|e| e.to_string())?;
                let profile: TransportLayerConfig = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                let mut scrubbed = profile.clone();
                scrubbed.scrub_secrets();
                if scrubbed != profile {
                    return Err("plaintext tunnel configuration remains after migration".to_string());
                }
            }
            Ok(count)
        })
        .await
    }

    async fn finalize_legacy_json_files(&self) -> Result<Vec<String>, String> {
        for name in LEGACY_JSON_NAMES {
            if self.data_dir().join(name).is_file() && self.data_dir().join(format!("{name}.bak")).exists() {
                return Err("legacy backup file already exists".to_string());
            }
        }
        let mut renamed = Vec::new();
        for name in [
            "connections.json",
            "secrets.json",
            "ai_config.json",
            "ai_conversations.json",
            "query_history.json",
            "sidebar_layout.json",
        ] {
            let source = self.data_dir().join(name);
            if source.is_file() {
                let target = self.data_dir().join(format!("{name}.bak"));
                if target.exists() {
                    return Err("legacy backup file already exists".to_string());
                }
                if let Err(error) = std::fs::rename(&source, &target) {
                    // Restore files already renamed in this pass. The DB
                    // snapshot is restored by the caller as well.
                    for previous in &renamed {
                        let old = self.data_dir().join(previous);
                        let bak = self.data_dir().join(format!("{previous}.bak"));
                        let _ = std::fs::rename(bak, old);
                    }
                    return Err(error.to_string());
                }
                renamed.push(name.to_string());
            }
        }
        Ok(renamed)
    }

    async fn init_schema(&self, migrate_legacy: bool) -> Result<(), String> {
        let migration_codec = migrate_legacy.then(|| self.secret_codec(true)).transpose()?;
        self.db.with_connection(move |conn| {
            for statement in SCHEMA_STATEMENTS {
                conn.execute(statement, []).map_err(|e| e.to_string())?;
            }
            ensure_history_columns_sync(conn)?;
            ensure_connection_secret_columns_sync(conn)?;
            if migrate_legacy {
                let codec = migration_codec.as_ref().ok_or_else(|| "KEY_PROVIDER_UNAVAILABLE".to_string())?;
                migrate_legacy_connection_secrets_sync(conn, codec)?;
                migrate_legacy_connection_config_json_sync(conn, codec)?;
            }
            ensure_saved_sql_columns_sync(conn)?;
            ensure_tab_runtime_cache_columns_sync(conn)?;
            ensure_schema_cache_columns_sync(conn)?;
            ensure_ai_configs_columns_sync(conn)?;
            if migrate_legacy {
                let codec = migration_codec.as_ref().ok_or_else(|| "KEY_PROVIDER_UNAVAILABLE".to_string())?;
                migrate_legacy_config_secrets_sync(conn, codec)?;
                migrate_legacy_app_settings_secrets_sync(conn, codec)?;
            }
            ensure_state_store_columns_sync(conn)?;
            ensure_ai_conversations_columns_sync(conn)?;
            ensure_ai_runs_columns_sync(conn)?;
            // After the column exists: bind legacy conversations to their
            // connection when the stored name identifies exactly one (#9902).
            backfill_ai_conversation_connections(conn)?;
            Ok(())
        })
    }

    async fn run_database_legacy_migrations(&self, codec: &SecretCodec) -> Result<(), String> {
        let codec = *codec;
        self.with_conn(move |conn| {
            migrate_legacy_connection_secrets_sync(conn, &codec)?;
            migrate_legacy_connection_config_json_sync(conn, &codec)?;
            migrate_legacy_config_secrets_sync(conn, &codec)?;
            migrate_legacy_app_settings_secrets_sync(conn, &codec)
        })
        .await
    }

    async fn with_conn<T, F>(&self, f: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, String> + Send + 'static,
    {
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || db.with_connection(f)).await.map_err(|e| e.to_string())?
    }
}

fn inspect_sqlite_db_file(path: &Path) -> Result<SqliteDbFileState, String> {
    if !path.exists() {
        return Ok(SqliteDbFileState::Missing);
    }

    let metadata = path.metadata().map_err(|e| format!("Failed to inspect db file: {e}"))?;
    if metadata.len() == 0 {
        return Ok(SqliteDbFileState::Empty);
    }

    if crate::db::sqlite::path_has_sqlite_header(path)? {
        Ok(SqliteDbFileState::Valid)
    } else {
        Ok(SqliteDbFileState::Invalid)
    }
}

fn ensure_schema_cache_columns_sync(conn: &Connection) -> Result<(), String> {
    let mut columns = HashSet::new();
    let mut statement = conn.prepare("PRAGMA table_info(schema_cache)").map_err(|error| error.to_string())?;
    let rows = statement.query_map([], |row| row.get::<_, String>(1)).map_err(|error| error.to_string())?;
    for row in rows {
        columns.insert(row.map_err(|error| error.to_string())?);
    }

    for (name, definition) in [
        ("updated_at_ms", "INTEGER NOT NULL DEFAULT 0"),
        ("last_accessed_at_ms", "INTEGER NOT NULL DEFAULT 0"),
        ("byte_size", "INTEGER NOT NULL DEFAULT 0"),
        ("owner_id", "TEXT NOT NULL DEFAULT ''"),
    ] {
        if !columns.contains(name) {
            conn.execute(&format!("ALTER TABLE schema_cache ADD COLUMN {name} {definition}"), [])
                .map_err(|error| error.to_string())?;
        }
    }

    conn.execute(
        "UPDATE schema_cache
         SET byte_size = length(payload_json)
         WHERE byte_size = 0 AND payload_json IS NOT NULL",
        [],
    )
    .map_err(|error| error.to_string())?;
    conn.execute(
        "UPDATE schema_cache
         SET updated_at_ms = COALESCE(CAST(strftime('%s', updated_at) AS INTEGER) * 1000, 0),
             last_accessed_at_ms = COALESCE(CAST(strftime('%s', updated_at) AS INTEGER) * 1000, 0)
         WHERE updated_at_ms = 0",
        [],
    )
    .map_err(|error| error.to_string())?;
    conn.execute("CREATE INDEX IF NOT EXISTS idx_schema_cache_updated_at_ms ON schema_cache (updated_at_ms)", [])
        .map_err(|error| error.to_string())?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_schema_cache_owner_lru
         ON schema_cache (owner_id, last_accessed_at_ms, updated_at_ms, cache_key)",
        [],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn ensure_connection_secret_columns_sync(conn: &Connection) -> Result<(), String> {
    let mut columns = HashSet::new();
    let mut statement = conn.prepare("PRAGMA table_info(connection_secrets)").map_err(|error| error.to_string())?;
    let rows = statement.query_map([], |row| row.get::<_, String>(1)).map_err(|error| error.to_string())?;
    for row in rows {
        columns.insert(row.map_err(|error| error.to_string())?);
    }
    if !columns.contains("secret_enc") {
        conn.execute("ALTER TABLE connection_secrets ADD COLUMN secret_enc TEXT", [])
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Upgrade every legacy plaintext secret during database initialization.  The
/// old lazy-on-read migration left untouched rows readable in `dbx.db`; doing
/// this as part of schema startup gives upgrades a deterministic at-rest
/// guarantee while keeping the migration in one SQLite transaction.
fn migrate_legacy_connection_secrets_sync(conn: &mut Connection, codec: &SecretCodec) -> Result<(), String> {
    let rows = {
        let mut statement = conn
            .prepare("SELECT connection_id, key, secret FROM connection_secrets WHERE secret <> '' AND (secret_enc IS NULL OR secret_enc = '')")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?
    };
    if rows.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
    for (connection_id, key, secret) in rows {
        let encrypted = codec.encrypt(&connection_id, &key, &secret)?;
        tx.execute(
            "UPDATE connection_secrets SET secret = '', secret_enc = ?1 WHERE connection_id = ?2 AND key = ?3",
            params![encrypted, connection_id, key],
        )
        .map_err(|error| error.to_string())?;
    }
    tx.commit().map_err(|error| error.to_string())
}

/// Older databases stored the hydrated `ConnectionConfig` directly in
/// `connections.config_json`. Re-save only rows that still contain inline
/// credentials so the existing connection persistence path moves every
/// supported field into encrypted `connection_secrets` in one transaction.
///
/// The parsed JSON only carries the fields that were still inline, so every
/// field an earlier release already externalized reads back as empty here.
/// Re-saving writes those empty values through `persist_secret_in_tx`, which
/// turns them into DELETEs: a legacy row with an empty inline `password` next to
/// an inline `url_params` would silently lose its stored password. Snapshot the
/// stored secrets first so the re-save can never drop one. Rows are copied
/// verbatim, and `migrate_legacy_connection_secrets_sync` has already encrypted
/// every legacy plaintext value before this runs, so the restored rows keep the
/// at-rest guarantee. `save_password == false` is the one case where losing the
/// password is intended, so that row is not restored.
fn migrate_legacy_connection_config_json_sync(conn: &mut Connection, codec: &SecretCodec) -> Result<(), String> {
    let rows = {
        let mut statement =
            conn.prepare("SELECT id, config_json FROM connections").map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        rows
    };
    let mut legacy = Vec::new();
    for (id, json) in rows {
        let config: ConnectionConfig = match serde_json::from_str(&json) {
            Ok(config) => config,
            // load_connections skips unreadable rows at runtime; migration must not
            // fail on them either. Their inline secrets stay as stored until the
            // connection is repaired or removed (#10227).
            Err(error) => {
                warn!("Skipping unreadable saved connection '{id}' during secret migration: {error}");
                continue;
            }
        };
        if connection_config_has_inline_secrets(&config) {
            legacy.push(config);
        }
    }
    if legacy.is_empty() {
        return Ok(());
    }
    let keep_password =
        legacy.iter().filter(|config| config.save_password).map(|config| config.id.clone()).collect::<HashSet<_>>();
    let connection_ids = legacy.iter().map(|config| config.id.clone()).collect::<HashSet<_>>();
    let stored_secrets = load_stored_connection_secrets_sync(conn, &connection_ids)?;

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
    for config in legacy {
        tx.execute("DELETE FROM connections WHERE id = ?1", [&config.id]).map_err(|error| error.to_string())?;
        persist_connection_in_tx(&tx, codec, &config)?;
    }
    for (connection_id, key, secret, secret_enc) in stored_secrets {
        if key == "password" && !keep_password.contains(&connection_id) {
            continue;
        }
        if connection_secret_in_tx_exists(&tx, &connection_id, &key)? {
            continue;
        }
        tx.execute(
            "INSERT OR REPLACE INTO connection_secrets (connection_id, key, secret, secret_enc) VALUES (?1, ?2, ?3, ?4)",
            params![connection_id, key, secret, secret_enc],
        )
        .map_err(|error| error.to_string())?;
    }
    tx.commit().map_err(|error| error.to_string())
}

type StoredConnectionSecretRow = (String, String, String, Option<String>);

/// Read every non-empty secret row that belongs to `connection_ids` so a
/// migration re-save can put back anything it would otherwise delete.
fn load_stored_connection_secrets_sync(
    conn: &Connection,
    connection_ids: &HashSet<String>,
) -> Result<Vec<StoredConnectionSecretRow>, String> {
    let mut statement = conn
        .prepare(
            "SELECT connection_id, key, secret, secret_enc FROM connection_secrets
             WHERE secret <> '' OR (secret_enc IS NOT NULL AND secret_enc <> '')",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows.into_iter().filter(|(connection_id, ..)| connection_ids.contains(connection_id)).collect())
}

fn connection_secret_in_tx_exists(
    tx: &rusqlite::Transaction<'_>,
    connection_id: &str,
    key: &str,
) -> Result<bool, String> {
    tx.query_row(
        "SELECT 1 FROM connection_secrets
         WHERE connection_id = ?1 AND key = ?2 AND (secret <> '' OR (secret_enc IS NOT NULL AND secret_enc <> ''))",
        params![connection_id, key],
        |_| Ok(()),
    )
    .optional()
    .map(|row| row.is_some())
    .map_err(|error| error.to_string())
}

fn connection_config_has_inline_secrets(config: &ConnectionConfig) -> bool {
    let mut normalized = config.clone();
    normalize_rocketmq_credentials(&mut normalized);
    let config = &normalized;
    if !config.password.is_empty()
        || config.url_params.as_deref().is_some_and(|value| !value.is_empty())
        || config.init_script.as_deref().is_some_and(|value| !value.is_empty())
        || config.connection_string.as_deref().is_some_and(|value| !value.is_empty())
        || !config.redis_sentinel_password.is_empty()
        || config.connection_secrets.values().any(|value| !value.is_empty())
    {
        return true;
    }
    for layer in &config.transport_layers {
        match layer {
            TransportLayerConfig::Ssh(layer) if !layer.password.is_empty() || !layer.key_passphrase.is_empty() => {
                return true;
            }
            TransportLayerConfig::Proxy(layer) if !layer.password.is_empty() => return true,
            TransportLayerConfig::HttpTunnel(layer) if !layer.token.is_empty() => return true,
            _ => {}
        }
    }
    let Some(external) = config.external_config.as_ref().and_then(serde_json::Value::as_object) else {
        return false;
    };
    let auth_secret = external
        .get("auth")
        .and_then(serde_json::Value::as_object)
        .and_then(|auth| ["token", "password", "value", "clientSecret"].iter().find_map(|key| auth.get(*key)))
        .is_some_and(nonempty_json_value);
    let signing_secret = external
        .get("tokenSigning")
        .and_then(serde_json::Value::as_object)
        .and_then(|signing| signing.get("key"))
        .is_some_and(nonempty_json_value);
    let nacos_console_secret = external
        .get("rnacosConsoleAuth")
        .and_then(serde_json::Value::as_object)
        .and_then(|auth| auth.get("password"))
        .is_some_and(nonempty_json_value);
    let cassandra_secret = external.get("tls").and_then(serde_json::Value::as_object).is_some_and(|tls| {
        ["truststore_password", "keystore_password"].iter().filter_map(|key| tls.get(*key)).any(nonempty_json_value)
    });
    auth_secret || signing_secret || nacos_console_secret || cassandra_secret
}

fn nonempty_json_value(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(value) => !value.is_empty(),
        serde_json::Value::Null => false,
        _ => true,
    }
}

/// Move credentials that older releases kept inline in AI and Tunnel JSON into
/// the same encrypted secret store used by connections. This runs during
/// startup so a successful upgrade never leaves a known credential in
/// `config_json`. Existing encrypted blobs win over stale inline values.
fn migrate_legacy_config_secrets_sync(conn: &mut Connection, codec: &SecretCodec) -> Result<(), String> {
    let legacy_tunnels = {
        let mut statement =
            conn.prepare("SELECT id, config_json FROM tunnel_profiles").map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        rows
    };
    if legacy_tunnels.is_empty() {
        return Ok(());
    }

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
    for (id, json) in legacy_tunnels {
        let profile: TransportLayerConfig = serde_json::from_str(&json).map_err(|error| error.to_string())?;
        let mut sanitized = profile.clone();
        sanitized.scrub_secrets();
        let sanitized_json = serde_json::to_string(&sanitized).map_err(|error| error.to_string())?;
        tx.execute("UPDATE tunnel_profiles SET config_json = ?1 WHERE id = ?2", params![sanitized_json, id])
            .map_err(|error| error.to_string())?;
        if sanitized != profile {
            migrate_config_blob_in_tx(
                &tx,
                codec,
                &format!("{TUNNEL_SECRET_NAMESPACE_PREFIX}{id}"),
                &serde_json::to_value(profile).map_err(|error| error.to_string())?,
            )?;
        }
    }
    tx.commit().map_err(|error| error.to_string())
}

fn migrate_config_blob_in_tx(
    tx: &Transaction<'_>,
    codec: &SecretCodec,
    namespace: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    let has_value = value.as_object().is_some_and(|object| !object.is_empty());
    if !has_value {
        return Ok(());
    }
    let existing: Option<String> = tx
        .query_row(
            "SELECT secret_enc FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
            params![namespace, CONFIG_SECRET_BLOB_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    if existing.as_deref().is_some_and(|value| !value.is_empty()) {
        tx.execute(
            "UPDATE connection_secrets SET secret = '' WHERE connection_id = ?1 AND key = ?2",
            params![namespace, CONFIG_SECRET_BLOB_KEY],
        )
        .map_err(|error| error.to_string())?;
        return Ok(());
    }
    let encrypted = codec.encrypt(namespace, CONFIG_SECRET_BLOB_KEY, &value.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO connection_secrets (connection_id, key, secret, secret_enc) VALUES (?1, ?2, '', ?3)",
        params![namespace, CONFIG_SECRET_BLOB_KEY, encrypted],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Move credentials that older releases kept in `app_settings.settings_json`
/// into the encrypted global namespace during database initialization. This
/// is deliberately eager rather than lazy: after a successful upgrade, a
/// plain-text settings row must not remain merely because the user has not
/// opened the sync settings screen yet.
fn migrate_legacy_app_settings_secrets_sync(conn: &mut Connection, codec: &SecretCodec) -> Result<(), String> {
    let Some(json) = conn
        .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get::<_, String>(0))
        .optional()
        .map_err(|error| error.to_string())?
    else {
        return Ok(());
    };
    let mut settings =
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json).map_err(|error| error.to_string())?;
    let legacy_device_secret = settings.remove("local_device_secret");
    let legacy_sync_passphrase = settings.remove("webdav_sync_secrets_passphrase");
    let legacy_accounts =
        settings.remove("webdav_passwords").and_then(|value| value.as_object().cloned()).unwrap_or_default();
    let has_migration =
        legacy_device_secret.is_some() || legacy_sync_passphrase.is_some() || !legacy_accounts.is_empty();
    if !has_migration {
        return Ok(());
    }

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
    let store_value = |namespace: &str, key: &str, value: &serde_json::Value| -> Result<(), String> {
        let plaintext = match value {
            serde_json::Value::String(value) if !value.is_empty() => value.clone(),
            value if !value.is_null() => value.to_string(),
            _ => return Ok(()),
        };
        let existing: Option<String> = tx
            .query_row(
                "SELECT secret_enc FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
                params![namespace, key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        if existing.as_deref().is_some_and(|value| !value.is_empty()) {
            return Ok(());
        }
        let encrypted = codec.encrypt(namespace, key, &plaintext)?;
        tx.execute(
            "INSERT OR REPLACE INTO connection_secrets (connection_id, key, secret, secret_enc) VALUES (?1, ?2, '', ?3)",
            params![namespace, key, encrypted],
        )
        .map_err(|error| error.to_string())?;
        Ok(())
    };

    if let Some(value) = legacy_device_secret {
        store_value(GLOBAL_SECRET_NAMESPACE, "local_device_secret", &value)?;
    }
    if let Some(value) = legacy_sync_passphrase {
        store_value(GLOBAL_SECRET_NAMESPACE, "webdav_sync_secrets_passphrase", &value)?;
    }
    for (account, value) in legacy_accounts {
        store_value(GLOBAL_SECRET_NAMESPACE, &format!("webdav_password.{account}"), &value)?;
    }

    let updated = serde_json::Value::Object(settings).to_string();
    tx.execute("UPDATE app_settings SET settings_json = ?1 WHERE id = 1", [updated])
        .map_err(|error| error.to_string())?;
    tx.commit().map_err(|error| error.to_string())
}

fn open_read_only_sqlite(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Failed to open db read-only: {e}"))
}

fn sqlite_db_has_user_data(conn: &Connection) -> Result<bool, String> {
    for table_name in USER_DATA_TABLES {
        if sqlite_table_has_rows(conn, table_name)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn sqlite_table_has_rows(conn: &Connection, table_name: &str) -> Result<bool, String> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table_name],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !exists {
        return Ok(false);
    }

    let sql = format!("SELECT EXISTS(SELECT 1 FROM {table_name} LIMIT 1)");
    conn.query_row(&sql, [], |row| row.get(0)).map_err(|e| e.to_string())
}

fn remove_sqlite_db_files(db_path: &Path) -> Result<(), String> {
    for path in [db_path.to_path_buf(), db_path.with_extension("db-wal"), db_path.with_extension("db-shm")] {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("Failed to remove empty target db file {}: {err}", path.display())),
        }
    }
    Ok(())
}

/// Every file that can hold database contents: the database itself plus the
/// rollback journal, WAL, and shared-memory sidecars. SQLite derives these by
/// appending to the database filename, so they are built the same way rather
/// than through `Path::with_extension`, which would depend on the database
/// being named `*.db`.
///
/// Master journals (`<database>-mjXXXXXXXX`) are only written for a
/// transaction spanning several attached databases, which the storage handle
/// never performs.
#[cfg(unix)]
fn sqlite_file_set(db_path: &Path) -> [PathBuf; 4] {
    let sidecar = |suffix: &str| {
        let mut name = db_path.as_os_str().to_os_string();
        name.push(suffix);
        PathBuf::from(name)
    };
    [db_path.to_path_buf(), sidecar("-journal"), sidecar("-wal"), sidecar("-shm")]
}

/// Restrict the SQLite files to the sharing model declared by the data
/// directory itself.
///
/// `connection_secrets` stores authenticated ciphertext, while the file mode
/// still keeps the local credential store out of reach of other local accounts on
/// platforms whose per-user data directory is world-traversable: most Linux
/// desktops create `~/.local/share` as 0755, unlike `~/Library` on macOS.
///
/// A data directory that several local accounts share — the portable layout
/// documented on `Storage::open` and `enable_wal_mode` — has to be
/// group-writable for those accounts to use it at all, so that is taken as
/// the operator opting into group access: world bits are dropped and group
/// bits are preserved. Any other directory is treated as single-user and its
/// files become owner-only. World-readable is never a supported sharing
/// model, because it cannot be narrowed to a set of accounts.
///
/// Deliberately best-effort: a portable data directory can live on a
/// filesystem without POSIX modes, and a file owned by another user fails
/// `chmod` with `EPERM` instead of being re-permissioned behind that user's
/// back. Neither case should stop the app from starting.
#[cfg(unix)]
fn restrict_db_file_permissions(db_path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    // S_IWGRP on the directory: the operator made it writable by a group, so
    // group members are expected to reach the database through it.
    let group_shared = db_path
        .parent()
        .and_then(|dir| std::fs::metadata(dir).ok())
        .is_some_and(|dir| dir.permissions().mode() & 0o020 != 0);
    let keep = if group_shared { 0o770 } else { 0o700 };

    for path in sqlite_file_set(db_path) {
        let Ok(metadata) = std::fs::metadata(&path) else { continue };
        let mode = metadata.permissions().mode() & 0o777;
        // Owner bits, and group bits in a shared directory, are preserved.
        let restricted = mode & keep;
        if mode == restricted {
            continue;
        }
        if let Err(err) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(restricted)) {
            log::debug!("Could not restrict permissions on {}: {err}", path.display());
        }
    }
}

#[cfg(not(unix))]
fn restrict_db_file_permissions(_db_path: &Path) {}

#[cfg(unix)]
fn restrict_backup_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
}

#[cfg(unix)]
fn restrict_backup_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(metadata.permissions().mode() & 0o600));
    }
}

#[cfg(not(unix))]
fn restrict_backup_permissions(_path: &Path) {}

#[cfg(not(unix))]
fn restrict_backup_file_permissions(_path: &Path) {}

fn ensure_history_columns_sync(conn: &Connection) -> Result<(), String> {
    const COLUMNS: &[(&str, &str)] = &[
        ("activity_kind", "TEXT NOT NULL DEFAULT 'query'"),
        ("connection_id", "TEXT NOT NULL DEFAULT ''"),
        ("operation", "TEXT NOT NULL DEFAULT ''"),
        ("target", "TEXT NOT NULL DEFAULT ''"),
        ("affected_rows", "INTEGER"),
        ("rollback_sql", "TEXT"),
        ("details_json", "TEXT"),
        ("source", "TEXT NOT NULL DEFAULT 'sql'"),
        ("mcp_tool_name", "TEXT"),
        ("mcp_request_json", "TEXT"),
        ("mcp_response_json", "TEXT"),
        ("mcp_session_id", "TEXT"),
    ];

    let mut stmt = conn.prepare("SELECT name FROM pragma_table_info('history')").map_err(|e| e.to_string())?;
    let existing = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(|e| e.to_string())?;

    for (name, definition) in COLUMNS {
        if existing.contains(*name) {
            continue;
        }
        conn.execute(&format!("ALTER TABLE history ADD COLUMN {name} {definition}"), []).map_err(|e| e.to_string())?;
    }
    // Older MCP SQL entries carried their source only in details_json. Guard
    // malformed legacy JSON so opening the database cannot fail during upgrade.
    conn.execute(
        "UPDATE history SET source = 'mcp' WHERE source = 'sql' AND \
         CASE WHEN json_valid(details_json) THEN json_extract(details_json, '$.source') = 'mcp' ELSE 0 END",
        [],
    )
    .map_err(|e| e.to_string())?;
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_history_source_time ON history(source, executed_at DESC, id DESC);
         CREATE INDEX IF NOT EXISTS idx_history_mcp_tool_time ON history(mcp_tool_name, executed_at DESC);",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn ensure_saved_sql_columns_sync(conn: &Connection) -> Result<(), String> {
    const FOLDER_COLUMNS: &[(&str, &str)] =
        &[("parent_folder_id", "TEXT"), ("order_index", "INTEGER NOT NULL DEFAULT 0")];
    const FILE_COLUMNS: &[(&str, &str)] = &[
        ("is_default_query", "INTEGER NOT NULL DEFAULT 0"),
        ("catalog_name", "TEXT"),
        ("order_index", "INTEGER NOT NULL DEFAULT 0"),
        ("open_count", "INTEGER NOT NULL DEFAULT 0"),
        ("opened_at", "TEXT"),
    ];

    ensure_table_columns(conn, "saved_sql_folders", FOLDER_COLUMNS)?;
    ensure_table_columns(conn, "saved_sql_files", FILE_COLUMNS)?;
    conn.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_saved_sql_default_scope
         ON saved_sql_files(connection_id, COALESCE(catalog_name, ''), database_name)
         WHERE is_default_query = 1;",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn ensure_tab_runtime_cache_columns_sync(conn: &Connection) -> Result<(), String> {
    const COLUMNS: &[(&str, &str)] = &[
        ("created_at", "INTEGER NOT NULL DEFAULT 0"),
        ("last_accessed_at", "INTEGER NOT NULL DEFAULT 0"),
        ("owner_id", "TEXT"),
    ];
    ensure_table_columns(conn, "tab_runtime_cache", COLUMNS)?;
    let now = unix_timestamp_millis();
    // Legacy rows must receive a grace period instead of being treated as ancient crash leftovers.
    conn.execute("UPDATE tab_runtime_cache SET created_at = ?1 WHERE created_at = 0", [now])
        .map_err(|e| e.to_string())?;
    conn.execute("UPDATE tab_runtime_cache SET last_accessed_at = created_at WHERE last_accessed_at = 0", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn unix_timestamp_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis().min(i64::MAX as u128) as i64
}

fn ensure_ai_configs_columns_sync(conn: &Connection) -> Result<(), String> {
    const COLUMNS: &[(&str, &str)] = &[
        ("model", "TEXT NOT NULL DEFAULT ''"),
        ("models", "TEXT NOT NULL DEFAULT '[]'"),
        ("is_default", "INTEGER NOT NULL DEFAULT 0"),
    ];

    ensure_table_columns(conn, "ai_configs", COLUMNS)?;

    // Create partial unique index (if not exists)
    conn.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_ai_configs_default ON ai_configs(is_default) WHERE is_default = 1",
        [],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

/// Adds conversation metadata columns to databases created before these fields.
fn ensure_ai_conversations_columns_sync(conn: &Connection) -> Result<(), String> {
    const COLUMNS: &[(&str, &str)] = &[
        ("queued_input", "TEXT"),
        ("plugin_context_json", "TEXT"),
        // Session-scoped connection binding (#9902). Existing rows keep the
        // empty default and are backfilled from `connection_name` by
        // [`backfill_ai_conversation_connections`].
        ("connection_id", "TEXT NOT NULL DEFAULT ''"),
        ("schema_name", "TEXT"),
        // Per-conversation picker selection (#12075). Plain TEXT and nullable:
        // a legacy row keeps NULL, which the frontend reads as "no recorded
        // choice" and resolves through the plugin context and then the settings
        // default.
        ("assistant_mode", "TEXT"),
        ("assistant_action", "TEXT"),
        // Plugin connections attached to the conversation's AI runs. Legacy
        // rows keep NULL, read as "nothing attached" — the safe default that
        // never exposes tools the user did not opt into.
        ("plugin_connection_ids", "TEXT"),
        // History pinning (#14226). A dedicated `pinned_at` rather than reusing
        // `updated_at` keeps "most recently used" intact: pinning an old
        // conversation must not make it the restore-last target.
        ("pinned", "INTEGER NOT NULL DEFAULT 0"),
        ("pinned_at", "TEXT"),
    ];

    ensure_table_columns(conn, "ai_conversations", COLUMNS)
}

/// Backfills `connection_id` for conversations persisted before session-scoped
/// binding existed (#9902).
///
/// `connection_name` is **not unique** (the import dedup key is
/// name + host + port), so only an unambiguous match may be written back: a name
/// that resolves to exactly one saved connection is bound, while zero matches
/// (connection deleted or never saved) and several matches (duplicates) stay
/// empty and surface as "unbound" in the UI. Guessing here would silently pin a
/// conversation to the wrong database, which is the defect this column exists to
/// fix.
///
/// Runs on every open but only touches rows that are still empty, so it is
/// idempotent and picks up connections imported after the last run.
fn backfill_ai_conversation_connections(conn: &Connection) -> Result<usize, String> {
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT id, config_json FROM connections").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (id, json) = row.map_err(|e| e.to_string())?;
            // Only the display name is needed, and it is exactly what the
            // frontend persisted into `connection_name`. Reading it straight
            // from the JSON avoids depending on the full `ConnectionConfig`
            // deserializer (which also handles legacy shapes) for a migration.
            let name = serde_json::from_str::<serde_json::Value>(&json)
                .ok()
                .and_then(|value| value.get("name").and_then(|name| name.as_str()).map(|name| name.trim().to_string()))
                .unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            by_name.entry(name).or_default().push(id);
        }
    }

    let mut stmt = conn
        .prepare("SELECT id, connection_name FROM ai_conversations WHERE connection_id = ''")
        .map_err(|e| e.to_string())?;
    let pending = stmt
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    drop(stmt);

    let mut updated = 0usize;
    for (conversation_id, connection_name) in pending {
        let candidates = match by_name.get(connection_name.trim()) {
            Some(candidates) => candidates,
            None => continue,
        };
        if candidates.len() != 1 {
            continue;
        }
        let changed = conn
            .execute(
                "UPDATE ai_conversations SET connection_id = ?1 WHERE id = ?2 AND connection_id = ''",
                params![candidates[0], conversation_id],
            )
            .map_err(|e| e.to_string())?;
        updated += changed;
    }
    Ok(updated)
}

/// Adds the background-run recovery columns (`fifo_category`, `pending_input`,
/// `max_seq`) to databases created by earlier iterations of the uncommitted
/// WIP, where the `ai_runs` table predates these fields.
fn ensure_ai_runs_columns_sync(conn: &Connection) -> Result<(), String> {
    const COLUMNS: &[(&str, &str)] = &[("fifo_category", "TEXT"), ("pending_input", "TEXT"), ("max_seq", "INTEGER")];

    ensure_table_columns(conn, "ai_runs", COLUMNS)
}

fn ensure_table_columns(conn: &Connection, table_name: &str, columns: &[(&str, &str)]) -> Result<(), String> {
    let mut stmt =
        conn.prepare(&format!("SELECT name FROM pragma_table_info('{table_name}')")).map_err(|e| e.to_string())?;
    let existing = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(|e| e.to_string())?;

    for (name, definition) in columns {
        if existing.contains(*name) {
            continue;
        }
        conn.execute(&format!("ALTER TABLE {table_name} ADD COLUMN {name} {definition}"), [])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn ensure_state_store_columns_sync(conn: &Connection) -> Result<(), String> {
    conn.execute("CREATE TABLE IF NOT EXISTS state_store (key TEXT PRIMARY KEY, value BLOB NOT NULL, content_type TEXT NOT NULL DEFAULT 'application/octet-stream', version INTEGER NOT NULL DEFAULT 1)", []).map_err(|e| e.to_string())?;

    // SQLite ALTER TABLE ADD COLUMN rejects parenthesized default expressions.
    const COLUMNS: &[(&str, &str)] = &[
        ("value", "BLOB NOT NULL DEFAULT x''"),
        ("content_type", "TEXT NOT NULL DEFAULT 'application/octet-stream'"),
        ("version", "INTEGER NOT NULL DEFAULT 1"),
        ("payload", "BLOB DEFAULT x''"),
    ];
    ensure_table_columns(conn, "state_store", COLUMNS)
}

fn ssh_tunnel_secret_segment(index: usize, hop: &crate::models::connection::SshTunnelConfig) -> String {
    if hop.id.trim().is_empty() {
        index.to_string()
    } else {
        hop.id.clone()
    }
}

fn ssh_tunnel_password_key(index: usize, hop: &crate::models::connection::SshTunnelConfig) -> String {
    format!("{}{}.password", SSH_TUNNEL_SECRET_PREFIX, ssh_tunnel_secret_segment(index, hop))
}

fn ssh_tunnel_key_passphrase_key(index: usize, hop: &crate::models::connection::SshTunnelConfig) -> String {
    format!("{}{}.key_passphrase", SSH_TUNNEL_SECRET_PREFIX, ssh_tunnel_secret_segment(index, hop))
}

fn transport_layer_secret_segment(index: usize, layer: &TransportLayerConfig) -> String {
    let id = layer.id().trim();
    if id.is_empty() {
        index.to_string()
    } else {
        id.to_string()
    }
}

fn transport_layer_ssh_password_key(index: usize, layer: &TransportLayerConfig) -> String {
    format!("{}{}.ssh_password", TRANSPORT_LAYER_SECRET_PREFIX, transport_layer_secret_segment(index, layer))
}

fn transport_layer_ssh_key_passphrase_key(index: usize, layer: &TransportLayerConfig) -> String {
    format!("{}{}.ssh_key_passphrase", TRANSPORT_LAYER_SECRET_PREFIX, transport_layer_secret_segment(index, layer))
}

fn transport_layer_proxy_password_key(index: usize, layer: &TransportLayerConfig) -> String {
    format!("{}{}.proxy_password", TRANSPORT_LAYER_SECRET_PREFIX, transport_layer_secret_segment(index, layer))
}

fn transport_layer_http_tunnel_token_key(index: usize, layer: &TransportLayerConfig) -> String {
    format!("{}{}.http_tunnel_token", TRANSPORT_LAYER_SECRET_PREFIX, transport_layer_secret_segment(index, layer))
}

fn scrub_transport_layer_secrets(config: &mut ConnectionConfig) {
    for layer in &mut config.transport_layers {
        match layer {
            TransportLayerConfig::Ssh(ssh) => {
                ssh.password.clear();
                ssh.key_passphrase.clear();
            }
            TransportLayerConfig::Proxy(proxy) => {
                proxy.password.clear();
            }
            TransportLayerConfig::HttpTunnel(http) => {
                http.token.clear();
            }
        }
    }
}

fn scrub_mq_auth_secrets(config: &mut ConnectionConfig) {
    if config.db_type != DatabaseType::MessageQueue {
        return;
    }
    let Some(auth) = mq_auth_object_mut(config.external_config.as_mut()) else {
        return;
    };
    match mq_auth_kind(auth) {
        Some("token") => scrub_json_secret(auth, "token"),
        Some("basic") => scrub_json_secret(auth, "password"),
        Some(kind) if is_api_key_auth_kind(kind) => scrub_json_secret(auth, "value"),
        Some("oauth2") => scrub_json_secret(auth, "clientSecret"),
        _ => {}
    }
}

/// Password and certificate (optional username/password) auth both store `auth.password`.
fn mqtt_auth_kind_carries_password(auth: &serde_json::Map<String, serde_json::Value>) -> bool {
    matches!(auth.get("kind").and_then(serde_json::Value::as_str), Some("password" | "certificate"))
}

fn scrub_mqtt_auth_secrets(config: &mut ConnectionConfig) {
    if config.db_type != DatabaseType::Mqtt {
        return;
    }
    let Some(auth) = config.external_config.as_mut().and_then(|external| external.get_mut("auth")) else {
        return;
    };
    let Some(auth) = auth.as_object_mut() else {
        return;
    };
    if mqtt_auth_kind_carries_password(auth) {
        scrub_json_secret(auth, "password");
    }
}

fn scrub_mq_token_signing_secret(config: &mut ConnectionConfig) {
    if config.db_type != DatabaseType::MessageQueue {
        return;
    }
    let Some(signing) = mq_token_signing_object_mut(config.external_config.as_mut()) else {
        return;
    };
    scrub_json_secret(signing, "key");
}

fn scrub_nacos_auth_secrets(config: &mut ConnectionConfig) {
    if config.db_type != DatabaseType::Nacos {
        return;
    }
    if let Some(auth) = nacos_auth_object_mut(config.external_config.as_mut()) {
        if auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword") {
            scrub_json_secret(auth, "password");
        }
    }
    if let Some(auth) = nacos_console_auth_object_mut(config.external_config.as_mut()) {
        if auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword") {
            scrub_json_secret(auth, "password");
        }
    }
}

fn scrub_cassandra_tls_secrets(config: &mut ConnectionConfig) {
    if config.db_type != DatabaseType::Cassandra {
        return;
    }
    let Some(tls) = cassandra_tls_object_mut(config.external_config.as_mut()) else {
        return;
    };
    scrub_json_secret(tls, "truststore_password");
    scrub_json_secret(tls, "keystore_password");
}

fn scrub_salesforce_auth_secrets(config: &mut ConnectionConfig) {
    if config.db_type != DatabaseType::Salesforce {
        return;
    }
    let Some(auth) = salesforce_auth_object_mut(config.external_config.as_mut()) else {
        return;
    };
    scrub_json_secret(auth, "clientSecret");
    scrub_json_secret(auth, "refreshToken");
    scrub_json_secret(auth, "password");
}

fn delete_secret_prefix_in_tx(
    tx: &rusqlite::Transaction<'_>,
    connection_id: &str,
    key_prefix: &str,
) -> Result<(), String> {
    let like = format!("{key_prefix}%");
    tx.execute("DELETE FROM connection_secrets WHERE connection_id = ?1 AND key LIKE ?2", params![connection_id, like])
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// History

fn history_filter_targets_connection(connection: &HistoryConnectionFilter, database: &HistoryDatabaseFilter) -> bool {
    if !connection.connection_id.is_empty() || !database.connection_id.is_empty() {
        !connection.connection_id.is_empty() && connection.connection_id == database.connection_id
    } else {
        !connection.connection_name.is_empty() && connection.connection_name == database.connection_name
    }
}

fn append_history_scope_clause(
    clauses: &mut Vec<String>,
    values: &mut Vec<Value>,
    connections: &[HistoryConnectionFilter],
    databases: &[HistoryDatabaseFilter],
) {
    let mut alternatives = Vec::new();
    for connection in connections {
        // Database selections narrow only their owning connection; other selected connections remain whole scopes.
        if databases
            .iter()
            .any(|database| !database.database.is_empty() && history_filter_targets_connection(connection, database))
        {
            continue;
        }
        if !connection.connection_id.is_empty() {
            alternatives.push("connection_id = ?".to_string());
            values.push(Value::Text(connection.connection_id.clone()));
        } else if !connection.connection_name.is_empty() {
            // Legacy JSON entries have no connection ID, so name fallback is limited to empty-ID rows.
            alternatives.push("(connection_id = '' AND connection_name = ?)".to_string());
            values.push(Value::Text(connection.connection_name.clone()));
        }
    }
    for database in databases.iter().filter(|database| !database.database.is_empty()) {
        if !database.connection_id.is_empty() {
            alternatives.push("(connection_id = ? AND database = ?)".to_string());
            values.push(Value::Text(database.connection_id.clone()));
            values.push(Value::Text(database.database.clone()));
        } else if !database.connection_name.is_empty() {
            alternatives.push("(connection_id = '' AND connection_name = ? AND database = ?)".to_string());
            values.push(Value::Text(database.connection_name.clone()));
            values.push(Value::Text(database.database.clone()));
        }
    }
    if !alternatives.is_empty() {
        clauses.push(format!("({})", alternatives.join(" OR ")));
    }
}

fn escape_history_like_pattern(value: &str) -> String {
    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

// Only fixed SQL fragments are assembled dynamically; every filter value remains parameter-bound.
fn history_search_predicate(request: &HistorySearchRequest) -> (String, Vec<Value>) {
    let mut clauses = Vec::new();
    let mut values = Vec::new();
    append_history_scope_clause(&mut clauses, &mut values, &request.connections, &request.databases);

    if let Some(source) = request.source.as_ref().filter(|value| !value.is_empty()) {
        clauses.push("source = ?".to_string());
        values.push(Value::Text(source.clone()));
    }
    if let Some(tool) = request.mcp_tool_name.as_ref().filter(|value| !value.is_empty()) {
        clauses.push("mcp_tool_name = ?".to_string());
        values.push(Value::Text(tool.clone()));
    }

    if let Some(kind) = request.activity_kind.as_ref().filter(|kind| !kind.is_empty()) {
        clauses.push("activity_kind = ?".to_string());
        values.push(Value::Text(kind.clone()));
    }
    if let Some(success) = request.success {
        clauses.push("success = ?".to_string());
        values.push(Value::Integer(i64::from(success)));
    }
    if let Some(started_at) = request.started_at.as_ref().filter(|value| !value.is_empty()) {
        clauses.push("julianday(executed_at) >= julianday(?)".to_string());
        values.push(Value::Text(started_at.clone()));
    }
    if let Some(ended_at) = request.ended_at.as_ref().filter(|value| !value.is_empty()) {
        clauses.push("julianday(executed_at) <= julianday(?)".to_string());
        values.push(Value::Text(ended_at.clone()));
    }

    let search_text = request.search_text.trim();
    if !search_text.is_empty() {
        let pattern = format!("%{}%", escape_history_like_pattern(search_text));
        let fields = ["sql_text", "connection_name", "database", "operation", "target", "mcp_tool_name"];
        clauses.push(format!(
            "({})",
            fields
                .iter()
                .map(|field| format!("{field} LIKE ? ESCAPE '\\' COLLATE NOCASE"))
                .collect::<Vec<_>>()
                .join(" OR ")
        ));
        values.extend(fields.iter().map(|_| Value::Text(pattern.clone())));
    }

    let predicate = if clauses.is_empty() { String::new() } else { format!(" WHERE {}", clauses.join(" AND ")) };
    (predicate, values)
}

fn map_history_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: row.get(0)?,
        connection_name: row.get(1)?,
        database: row.get(2)?,
        sql: row.get(3)?,
        executed_at: row.get(4)?,
        execution_time_ms: row.get::<_, i64>(5)? as u128,
        success: row.get(6)?,
        error: row.get(7)?,
        activity_kind: {
            let value: String = row.get(8)?;
            if value.is_empty() {
                "query".to_string()
            } else {
                value
            }
        },
        connection_id: row.get(9)?,
        operation: row.get(10)?,
        target: row.get(11)?,
        affected_rows: row.get(12)?,
        rollback_sql: row.get(13)?,
        details_json: row.get(14)?,
        source: row.get::<_, String>(15).unwrap_or_else(|_| "sql".to_string()),
        mcp_tool_name: row.get(16).ok(),
        mcp_request_json: row.get(17).ok(),
        mcp_response_json: row.get(18).ok(),
        mcp_session_id: row.get(19).ok(),
    })
}

fn history_retention_limit_from_settings(settings: &serde_json::Map<String, serde_json::Value>) -> u32 {
    settings
        .get(HISTORY_RETENTION_LIMIT_KEY)
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| crate::history::validate_history_retention_limit(*value).is_ok())
        .unwrap_or(MAX_HISTORY as u32)
}

fn load_history_retention_limit_from_conn(conn: &Connection) -> Result<u32, String> {
    let current: Option<String> = conn
        .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let settings = match current {
        Some(json) => serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
            .map_err(|e| format!("invalid app settings JSON: {e}"))?,
        None => serde_json::Map::new(),
    };
    Ok(history_retention_limit_from_settings(&settings))
}

fn app_settings_map_from_conn(conn: &Connection) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let current: Option<String> = conn
        .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    match current {
        Some(json) => serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
            .map_err(|e| format!("invalid app settings JSON: {e}")),
        None => Ok(serde_json::Map::new()),
    }
}

fn load_mcp_history_retention_limit_from_conn(conn: &Connection) -> Result<u32, String> {
    let settings = app_settings_map_from_conn(conn)?;
    Ok(settings
        .get(MCP_HISTORY_RETENTION_LIMIT_KEY)
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| crate::history::validate_history_retention_limit(*value).is_ok())
        .unwrap_or(1000))
}

fn write_app_settings_map(
    conn: &Connection,
    settings: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    let json = serde_json::to_string(settings).map_err(|e| e.to_string())?;
    conn.execute("INSERT OR REPLACE INTO app_settings (id, settings_json) VALUES (1, ?1)", [json])
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Reads a JSON string array setting, dropping blanks and duplicates so a
/// hand-edited or partially written value can never widen a permission list.
fn normalized_string_list(value: Option<&serde_json::Value>) -> Vec<String> {
    let mut values: Vec<String> = value
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    values.sort();
    values.dedup();
    values
}

fn normalized_setting_id(value: &str, label: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 256 {
        return Err(format!("A valid {label} is required"));
    }
    Ok(trimmed.to_string())
}

impl Storage {
    pub async fn save_history_entry(&self, entry: &HistoryEntry) -> Result<(), String> {
        let entry = entry.clone();
        self.with_conn(move |conn| {
            let tx =
                conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            let source = if entry.source.is_empty() { "sql" } else { entry.source.as_str() };
            let limit = if source == "mcp" {
                load_mcp_history_retention_limit_from_conn(&tx)?
            } else {
                load_history_retention_limit_from_conn(&tx)?
            };
            tx.execute(
                "INSERT OR REPLACE INTO history \
                 (id, connection_name, database, sql_text, executed_at, execution_time_ms, success, error, \
                  activity_kind, connection_id, operation, target, affected_rows, rollback_sql, details_json, source, mcp_tool_name, mcp_request_json, mcp_response_json, mcp_session_id) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    entry.id,
                    entry.connection_name,
                    entry.database,
                    entry.sql,
                    entry.executed_at,
                    entry.execution_time_ms as i64,
                    entry.success,
                    entry.error,
                    entry.activity_kind,
                    entry.connection_id,
                    entry.operation,
                    entry.target,
                    entry.affected_rows,
                    entry.rollback_sql,
                    entry.details_json,
                    source, entry.mcp_tool_name, entry.mcp_request_json, entry.mcp_response_json, entry.mcp_session_id
                ],
            )
            .map_err(|e| e.to_string())?;

            if limit != 0 {
                tx.execute(
                    "DELETE FROM history WHERE source = ?2 AND id NOT IN \
                     (SELECT id FROM history WHERE source = ?2 ORDER BY executed_at DESC, id DESC LIMIT ?1)",
                    rusqlite::params![i64::from(limit), source],
                )
                .map_err(|e| e.to_string())?;
            }
            tx.commit().map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_history_entries(
        &self,
        limit: usize,
        offset: usize,
        activity_kind: Option<String>,
    ) -> Result<Vec<HistoryEntry>, String> {
        self.with_conn(move |conn| {
            let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<HistoryEntry> {
                Ok(HistoryEntry {
                    id: row.get(0)?,
                    connection_name: row.get(1)?,
                    database: row.get(2)?,
                    sql: row.get(3)?,
                    executed_at: row.get(4)?,
                    execution_time_ms: row.get::<_, i64>(5)? as u128,
                    success: row.get(6)?,
                    error: row.get(7)?,
                    activity_kind: {
                        let value: String = row.get(8)?;
                        if value.is_empty() { "query".to_string() } else { value }
                    },
                    connection_id: row.get(9)?,
                    operation: row.get(10)?,
                    target: row.get(11)?,
                    affected_rows: row.get(12)?,
                    rollback_sql: row.get(13)?,
                    details_json: row.get(14)?,
                    source: row.get::<_, String>(15).unwrap_or_else(|_| "sql".to_string()),
                    mcp_tool_name: row.get(16).ok(),
                    mcp_request_json: row.get(17).ok(),
                    mcp_response_json: row.get(18).ok(),
                    mcp_session_id: row.get(19).ok(),
                })
            };

            if let Some(kind) = activity_kind {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, connection_name, database, sql_text, executed_at, execution_time_ms, success, \
                         error, activity_kind, connection_id, operation, target, affected_rows, rollback_sql, details_json, source, mcp_tool_name, mcp_request_json, mcp_response_json, mcp_session_id \
                         FROM history WHERE activity_kind = ?1 ORDER BY executed_at DESC LIMIT ?2 OFFSET ?3",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![kind, limit as i64, offset as i64], map_row)
                    .map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
            } else {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, connection_name, database, sql_text, executed_at, execution_time_ms, success, \
                         error, activity_kind, connection_id, operation, target, affected_rows, rollback_sql, details_json, source, mcp_tool_name, mcp_request_json, mcp_response_json, mcp_session_id \
                         FROM history ORDER BY executed_at DESC LIMIT ?1 OFFSET ?2",
                    )
                    .map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map(params![limit as i64, offset as i64], map_row)
                    .map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
            }
        })
        .await
    }

    pub async fn search_history_entries(&self, request: HistorySearchRequest) -> Result<HistorySearchResult, String> {
        self.with_conn(move |conn| {
            let (predicate, values) = history_search_predicate(&request);
            // Count before applying the cursor so the UI keeps the full filtered total.
            let count_sql = format!("SELECT COUNT(*) FROM history{predicate}");
            let total = conn
                .query_row(&count_sql, params_from_iter(values.iter()), |row| row.get::<_, i64>(0))
                .map_err(|error| error.to_string())? as usize;

            let mut page_predicate = predicate;
            let mut page_values = values;
            // Keep this predicate aligned with ORDER BY to avoid skipping equal-timestamp rows.
            if let Some(cursor) = &request.cursor {
                let cursor_clause = "(executed_at < ? OR (executed_at = ? AND id < ?))";
                if page_predicate.is_empty() {
                    page_predicate = format!(" WHERE {cursor_clause}");
                } else {
                    page_predicate.push_str(" AND ");
                    page_predicate.push_str(cursor_clause);
                }
                page_values.push(Value::Text(cursor.executed_at.clone()));
                page_values.push(Value::Text(cursor.executed_at.clone()));
                page_values.push(Value::Text(cursor.id.clone()));
            }

            let limit = if request.limit == 0 { 100 } else { request.limit.clamp(1, 200) };
            let sql = format!(
                "SELECT id, connection_name, database, sql_text, executed_at, execution_time_ms, success, \
                 error, activity_kind, connection_id, operation, target, affected_rows, rollback_sql, details_json, source, mcp_tool_name, mcp_request_json, mcp_response_json, mcp_session_id \
                 FROM history{page_predicate} ORDER BY executed_at DESC, id DESC LIMIT ?"
            );
            page_values.push(Value::Integer((limit + 1) as i64));
            let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
            let rows = stmt
                .query_map(params_from_iter(page_values.iter()), map_history_row)
                .map_err(|error| error.to_string())?;
            let mut entries = rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
            let has_more = entries.len() > limit;
            entries.truncate(limit);
            let next_cursor = if has_more {
                entries
                    .last()
                    .map(|entry| HistoryCursor { executed_at: entry.executed_at.clone(), id: entry.id.clone() })
            } else {
                None
            };

            Ok(HistorySearchResult { entries, next_cursor, total })
        })
        .await
    }

    pub async fn load_history_connection_options(&self) -> Result<Vec<HistoryConnectionOption>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT connection_id, connection_name, database \
                     FROM history ORDER BY executed_at DESC, id DESC",
                )
                .map_err(|error| error.to_string())?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))
                .map_err(|error| error.to_string())?;

            let mut options = Vec::<HistoryConnectionOption>::new();
            let mut indexes = HashMap::<String, usize>::new();
            for row in rows {
                let (connection_id, connection_name, database) = row.map_err(|error| error.to_string())?;
                let key = if connection_id.is_empty() {
                    format!("legacy:{connection_name}")
                } else {
                    format!("id:{connection_id}")
                };
                let index = if let Some(index) = indexes.get(&key) {
                    *index
                } else {
                    let index = options.len();
                    indexes.insert(key, index);
                    options.push(HistoryConnectionOption { connection_id, connection_name, databases: Vec::new() });
                    index
                };
                if !database.is_empty() && !options[index].databases.contains(&database) {
                    options[index].databases.push(database);
                }
            }
            Ok(options)
        })
        .await
    }

    pub async fn clear_history(&self) -> Result<(), String> {
        self.with_conn(|conn| conn.execute("DELETE FROM history", []).map(|_| ()).map_err(|e| e.to_string())).await
    }

    pub async fn clear_history_by_source(&self, source: &str) -> Result<(), String> {
        let source = source.trim().to_string();
        if source.is_empty() {
            return Err("History source is required".to_string());
        }
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM history WHERE source = ?1", [source]).map(|_| ()).map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn delete_history_entry(&self, id: &str) -> Result<(), String> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM history WHERE id = ?1", [id]).map(|_| ()).map_err(|e| e.to_string())
        })
        .await
    }
}

impl Storage {
    pub async fn create_task_run(
        &self,
        run: &TaskRun,
        details: &TransferRunDetails,
        items: &[TaskRunItem],
    ) -> Result<(), TaskHistoryStorageError> {
        let run = run.clone();
        let details = details.clone();
        let items = items.to_vec();
        let inserted = self
            .with_conn(move |conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|error| error.to_string())?;
                let exists = tx
                    .query_row("SELECT 1 FROM task_runs WHERE run_id = ?1", [&run.run_id], |row| row.get::<_, i64>(0))
                    .optional()
                    .map_err(|error| error.to_string())?
                    .is_some();
                if exists {
                    return Ok(false);
                }
                tx.execute(
                    "INSERT INTO task_runs (
                        run_id, task_type, lifecycle_owner, status, created_at, started_at, finished_at,
                        owner_instance_id, error_code, safe_error_summary, history_complete,
                        source_connection_id, source_database_type, source_database, source_schema, source_catalog,
                        target_connection_id, target_database_type, target_database, target_schema, target_catalog
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                        ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21
                    )",
                    params![
                        run.run_id,
                        run.task_type.as_storage_str(),
                        run.lifecycle_owner.as_storage_str(),
                        run.status.as_storage_str(),
                        run.created_at,
                        run.started_at,
                        run.finished_at,
                        run.owner_instance_id,
                        run.error_code,
                        run.safe_error_summary,
                        run.history_complete,
                        run.source.connection_id,
                        run.source.database_type,
                        run.source.database,
                        run.source.schema,
                        run.source.catalog,
                        run.target.connection_id,
                        run.target.database_type,
                        run.target.database,
                        run.target.schema,
                        run.target.catalog,
                    ],
                )
                .map_err(|error| error.to_string())?;
                tx.execute(
                    "INSERT INTO transfer_run_details (
                        run_id, content, mode, batch_size, create_table, drop_target_before_create,
                        target_table_name_case, quote_target_column_names, ownership_policy,
                        filtered_table_count, table_total, object_selection_mode, selected_object_count
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        details.run_id,
                        details.content.as_storage_str(),
                        details.mode.as_storage_str(),
                        details.batch_size,
                        details.create_table,
                        details.drop_target_before_create,
                        details.target_table_name_case.as_storage_str(),
                        details.quote_target_column_names,
                        details.ownership_policy.as_storage_str(),
                        details.filtered_table_count,
                        details.table_total,
                        details.object_selection_mode.as_storage_str(),
                        details.selected_object_count,
                    ],
                )
                .map_err(|error| error.to_string())?;
                for item in items {
                    insert_task_run_item(&tx, &item)?;
                }
                tx.commit().map_err(|error| error.to_string())?;
                Ok(true)
            })
            .await
            .map_err(|_| TaskHistoryStorageError::StorageUnavailable)?;
        if inserted {
            Ok(())
        } else {
            Err(TaskHistoryStorageError::RunIdConflict)
        }
    }

    pub async fn save_task_run_item(&self, item: &TaskRunItem) -> Result<bool, TaskHistoryStorageError> {
        let item = item.clone();
        self.with_conn(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| error.to_string())?;
            let run_status = tx
                .query_row("SELECT status FROM task_runs WHERE run_id = ?1", [&item.run_id], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(|error| error.to_string())?;
            if run_status.as_deref() != Some("running") {
                return Ok(false);
            }
            let changed = tx
                .execute(
                    "INSERT INTO task_run_items (
                        run_id, item_index, item_kind, source_object, target_object, status,
                        source_row_count, moved_row_count, target_row_count, row_count_state,
                        has_table_filter, safe_error_summary
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                    ON CONFLICT(run_id, item_index) DO UPDATE SET
                        item_kind = excluded.item_kind,
                        source_object = excluded.source_object,
                        target_object = excluded.target_object,
                        status = excluded.status,
                        source_row_count = excluded.source_row_count,
                        moved_row_count = excluded.moved_row_count,
                        target_row_count = excluded.target_row_count,
                        row_count_state = excluded.row_count_state,
                        has_table_filter = excluded.has_table_filter,
                        safe_error_summary = excluded.safe_error_summary
                    WHERE task_run_items.status NOT IN ('succeeded', 'skipped', 'failed', 'cancelled', 'not_started', 'incomplete')",
                    params![
                        item.run_id,
                        item.item_index,
                        item.item_kind.as_storage_str(),
                        item.source_object,
                        item.target_object,
                        item.status.as_storage_str(),
                        item.source_row_count,
                        item.moved_row_count,
                        item.target_row_count,
                        item.row_count_state.as_storage_str(),
                        item.has_table_filter,
                        item.safe_error_summary,
                    ],
                )
                .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())?;
            Ok(changed > 0)
        })
        .await
        .map_err(|_| TaskHistoryStorageError::StorageUnavailable)
    }

    pub async fn finish_task_run(
        &self,
        run_id: &str,
        status: TaskRunStatus,
        error_code: Option<&str>,
        safe_error_summary: Option<&str>,
        history_complete: bool,
    ) -> Result<bool, TaskHistoryStorageError> {
        let run_id = run_id.to_string();
        let error_code = error_code.map(str::to_string);
        let safe_error_summary = safe_error_summary.map(str::to_string);
        self.with_conn(move |conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| error.to_string())?;
            let current = tx
                .query_row("SELECT status FROM task_runs WHERE run_id = ?1", [&run_id], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(|error| error.to_string())?;
            let Some(current) = current else {
                return Err("Task run does not exist".to_string());
            };
            if current != "running" {
                return Ok(false);
            }
            if !status.is_terminal() {
                return Err("A task run cannot be finished with a running status".to_string());
            }
            let finished_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
            let changed = tx
                .execute(
                    "UPDATE task_runs SET status = ?2, finished_at = ?3, error_code = ?4,
                     safe_error_summary = ?5, history_complete = ?6 WHERE run_id = ?1 AND status = 'running'",
                    params![run_id, status.as_storage_str(), finished_at, error_code, safe_error_summary, history_complete],
                )
                .map_err(|error| error.to_string())?;
            if changed == 0 {
                return Ok(false);
            }
            tx.execute(
                "UPDATE task_run_items SET status = 'not_started'
                 WHERE run_id = ?1 AND status = 'pending'",
                [&run_id],
            )
            .map_err(|error| error.to_string())?;
            tx.execute(
                "UPDATE task_run_items SET status = 'incomplete',
                    row_count_state = CASE WHEN row_count_state = 'not_applicable' THEN row_count_state ELSE 'incomplete' END,
                    safe_error_summary = COALESCE(safe_error_summary, ?2)
                 WHERE run_id = ?1 AND status = 'running'",
                params![run_id, "Transfer item did not complete."],
            )
            .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())?;
            Ok(true)
        })
        .await
        .map_err(|_| TaskHistoryStorageError::StorageUnavailable)
    }

    pub async fn get_task_run_detail(&self, run_id: &str) -> Result<Option<TaskRunDetail>, TaskHistoryStorageError> {
        let run_id = run_id.to_string();
        self.with_conn(move |conn| {
            let run = conn
                .query_row(
                    "SELECT run_id, task_type, lifecycle_owner, status, created_at, started_at, finished_at,
                        owner_instance_id, error_code, safe_error_summary, history_complete,
                        source_connection_id, source_database_type, source_database, source_schema, source_catalog,
                        target_connection_id, target_database_type, target_database, target_schema, target_catalog
                     FROM task_runs WHERE run_id = ?1",
                    [&run_id],
                    map_task_run_row,
                )
                .optional()
                .map_err(|error| error.to_string())?;
            let Some(run) = run else {
                return Ok(None);
            };
            let transfer = conn
                .query_row(
                    "SELECT run_id, content, mode, batch_size, create_table, drop_target_before_create,
                        target_table_name_case, quote_target_column_names, ownership_policy,
                        filtered_table_count, table_total, object_selection_mode, selected_object_count
                     FROM transfer_run_details WHERE run_id = ?1",
                    [&run_id],
                    map_transfer_run_details_row,
                )
                .optional()
                .map_err(|error| error.to_string())?;
            Ok(Some(TaskRunDetail { run, transfer }))
        })
        .await
        .map_err(|_| TaskHistoryStorageError::StorageUnavailable)
    }

    pub async fn list_task_runs(&self, query: TaskRunListQuery) -> Result<TaskRunPage, TaskHistoryStorageError> {
        self.with_conn(move |conn| {
            let limit = query.limit.filter(|limit| *limit > 0).unwrap_or(50).clamp(1, 100);
            let mut predicates = Vec::new();
            let mut values = Vec::<Value>::new();
            if let Some(task_type) = query.task_type {
                predicates.push("task_type = ?".to_string());
                values.push(Value::Text(task_type.as_storage_str().to_string()));
            }
            if let Some(status) = query.status {
                predicates.push("status = ?".to_string());
                values.push(Value::Text(status.as_storage_str().to_string()));
            }
            if let Some(cursor) = query.cursor {
                predicates.push("(created_at < ? OR (created_at = ? AND run_id < ?))".to_string());
                values.push(Value::Text(cursor.created_at.clone()));
                values.push(Value::Text(cursor.created_at));
                values.push(Value::Text(cursor.run_id));
            }
            let where_clause =
                if predicates.is_empty() { String::new() } else { format!(" WHERE {}", predicates.join(" AND ")) };
            let sql = format!(
                "SELECT run_id, task_type, lifecycle_owner, status, created_at, started_at, finished_at,
                    owner_instance_id, error_code, safe_error_summary, history_complete,
                    source_connection_id, source_database_type, source_database, source_schema, source_catalog,
                    target_connection_id, target_database_type, target_database, target_schema, target_catalog
                 FROM task_runs{where_clause} ORDER BY created_at DESC, run_id DESC LIMIT ?"
            );
            values.push(Value::Integer((limit + 1) as i64));
            let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
            let rows =
                stmt.query_map(params_from_iter(values.iter()), map_task_run_row).map_err(|error| error.to_string())?;
            let mut items = rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
            let has_more = items.len() > limit;
            items.truncate(limit);
            let next_cursor = if has_more {
                items.last().map(|run| TaskRunCursor { created_at: run.created_at.clone(), run_id: run.run_id.clone() })
            } else {
                None
            };
            Ok(TaskRunPage { items, next_cursor })
        })
        .await
        .map_err(|_| TaskHistoryStorageError::StorageUnavailable)
    }

    pub async fn list_task_run_items(
        &self,
        run_id: &str,
        query: TaskRunItemsQuery,
    ) -> Result<TaskRunItemsPage, TaskHistoryStorageError> {
        let run_id = run_id.to_string();
        self.with_conn(move |conn| {
            let limit = query.limit.filter(|limit| *limit > 0).unwrap_or(100).clamp(1, 200);
            let after = query.after_item_index.unwrap_or(-1);
            let mut stmt = conn
                .prepare(
                    "SELECT run_id, item_index, item_kind, source_object, target_object, status,
                        source_row_count, moved_row_count, target_row_count, row_count_state,
                        has_table_filter, safe_error_summary
                     FROM task_run_items WHERE run_id = ?1 AND item_index > ?2
                     ORDER BY item_index ASC LIMIT ?3",
                )
                .map_err(|error| error.to_string())?;
            let rows = stmt
                .query_map(params![run_id, after, (limit + 1) as i64], map_task_run_item_row)
                .map_err(|error| error.to_string())?;
            let mut items = rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
            let has_more = items.len() > limit;
            items.truncate(limit);
            let next_after_item_index = if has_more { items.last().map(|item| item.item_index) } else { None };
            Ok(TaskRunItemsPage { items, next_after_item_index })
        })
        .await
        .map_err(|_| TaskHistoryStorageError::StorageUnavailable)
    }

    pub async fn delete_task_run(&self, run_id: &str) -> Result<bool, TaskHistoryStorageError> {
        const RUNNING_SENTINEL: &str = "TASK_RUN_STILL_RUNNING";
        let run_id = run_id.to_string();
        let result = self
            .with_conn(move |conn| {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|error| error.to_string())?;
                let current = tx
                    .query_row("SELECT status FROM task_runs WHERE run_id = ?1", [&run_id], |row| {
                        row.get::<_, String>(0)
                    })
                    .optional()
                    .map_err(|error| error.to_string())?;
                let Some(current) = current else {
                    return Ok(false);
                };
                if TaskRunStatus::from_storage(&current).is_none_or(|status| !status.is_terminal()) {
                    return Err(RUNNING_SENTINEL.to_string());
                }
                tx.execute("DELETE FROM task_run_items WHERE run_id = ?1", [&run_id])
                    .map_err(|error| error.to_string())?;
                tx.execute("DELETE FROM transfer_run_details WHERE run_id = ?1", [&run_id])
                    .map_err(|error| error.to_string())?;
                tx.execute("DELETE FROM task_runs WHERE run_id = ?1", [&run_id]).map_err(|error| error.to_string())?;
                tx.commit().map_err(|error| error.to_string())?;
                Ok(true)
            })
            .await;
        match result {
            Ok(deleted) => Ok(deleted),
            Err(error) if error == RUNNING_SENTINEL => Err(TaskHistoryStorageError::RunStillRunning),
            Err(_) => Err(TaskHistoryStorageError::StorageUnavailable),
        }
    }
}

fn insert_task_run_item(tx: &rusqlite::Transaction<'_>, item: &TaskRunItem) -> Result<(), String> {
    tx.execute(
        "INSERT INTO task_run_items (
            run_id, item_index, item_kind, source_object, target_object, status,
            source_row_count, moved_row_count, target_row_count, row_count_state,
            has_table_filter, safe_error_summary
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            item.run_id,
            item.item_index,
            item.item_kind.as_storage_str(),
            item.source_object,
            item.target_object,
            item.status.as_storage_str(),
            item.source_row_count,
            item.moved_row_count,
            item.target_row_count,
            item.row_count_state.as_storage_str(),
            item.has_table_filter,
            item.safe_error_summary,
        ],
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

fn map_task_run_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRun> {
    let task_type: String = row.get(1)?;
    let lifecycle_owner: String = row.get(2)?;
    let status: String = row.get(3)?;
    Ok(TaskRun {
        run_id: row.get(0)?,
        task_type: TaskType::from_storage(&task_type).ok_or(rusqlite::Error::InvalidQuery)?,
        lifecycle_owner: TaskLifecycleOwner::from_storage(&lifecycle_owner).ok_or(rusqlite::Error::InvalidQuery)?,
        status: TaskRunStatus::from_storage(&status).ok_or(rusqlite::Error::InvalidQuery)?,
        created_at: row.get(4)?,
        started_at: row.get(5)?,
        finished_at: row.get(6)?,
        owner_instance_id: row.get(7)?,
        error_code: row.get(8)?,
        safe_error_summary: row.get(9)?,
        history_complete: row.get(10)?,
        source: TaskEndpointSnapshot {
            connection_id: row.get(11)?,
            database_type: row.get(12)?,
            database: row.get(13)?,
            schema: row.get(14)?,
            catalog: row.get(15)?,
        },
        target: TaskEndpointSnapshot {
            connection_id: row.get(16)?,
            database_type: row.get(17)?,
            database: row.get(18)?,
            schema: row.get(19)?,
            catalog: row.get(20)?,
        },
    })
}

fn map_transfer_run_details_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TransferRunDetails> {
    let content: String = row.get(1)?;
    let mode: String = row.get(2)?;
    let table_name_case: String = row.get(6)?;
    let ownership_policy: String = row.get(8)?;
    let selection_mode: String = row.get(11)?;
    Ok(TransferRunDetails {
        run_id: row.get(0)?,
        content: TransferRunContent::from_storage(&content).ok_or(rusqlite::Error::InvalidQuery)?,
        mode: TransferRunMode::from_storage(&mode).ok_or(rusqlite::Error::InvalidQuery)?,
        batch_size: row.get(3)?,
        create_table: row.get(4)?,
        drop_target_before_create: row.get(5)?,
        target_table_name_case: TransferRunTargetTableNameCase::from_storage(&table_name_case)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        quote_target_column_names: row.get(7)?,
        ownership_policy: TransferRunOwnershipPolicy::from_storage(&ownership_policy)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        filtered_table_count: row.get(9)?,
        table_total: row.get(10)?,
        object_selection_mode: TransferObjectSelectionMode::from_storage(&selection_mode)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        selected_object_count: row.get(12)?,
    })
}

fn map_task_run_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRunItem> {
    let item_kind: String = row.get(2)?;
    let status: String = row.get(5)?;
    let row_count_state: String = row.get(9)?;
    Ok(TaskRunItem {
        run_id: row.get(0)?,
        item_index: row.get(1)?,
        item_kind: TaskItemKind::from_storage(&item_kind).ok_or(rusqlite::Error::InvalidQuery)?,
        source_object: row.get(3)?,
        target_object: row.get(4)?,
        status: TaskItemStatus::from_storage(&status).ok_or(rusqlite::Error::InvalidQuery)?,
        source_row_count: row.get(6)?,
        moved_row_count: row.get(7)?,
        target_row_count: row.get(8)?,
        row_count_state: RowCountState::from_storage(&row_count_state).ok_or(rusqlite::Error::InvalidQuery)?,
        has_table_filter: row.get(10)?,
        safe_error_summary: row.get(11)?,
    })
}

// AI Config

// Tunnel profiles — shared transport-layer configurations managed in
// Settings and referenced from connections via `profile_id`. Public profile
// metadata is stored in `config_json`; credentials are kept in the encrypted
// Secret Store and hydrated only when a profile is loaded.

impl Storage {
    pub async fn load_tunnel_profiles_readonly(&self) -> Result<Vec<TransportLayerConfig>, String> {
        self.load_tunnel_profile_save_snapshot().await.map(|snapshot| snapshot.profiles)
    }

    pub async fn load_tunnel_profile_save_snapshot(&self) -> Result<TunnelProfileSaveSnapshot, String> {
        let storage = self.clone();
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Deferred).map_err(|e| e.to_string())?;
            let mut snapshot = Self::tunnel_profile_raw_snapshot(&tx)?;
            storage.hydrate_tunnel_profile_snapshot(&mut snapshot)?;
            tx.commit().map_err(|e| e.to_string())?;
            Ok(snapshot)
        })
        .await
    }

    fn tunnel_profile_raw_snapshot(conn: &Connection) -> Result<TunnelProfileSaveSnapshot, String> {
        let mut stmt =
            conn.prepare("SELECT id, config_json FROM tunnel_profiles ORDER BY rowid").map_err(|e| e.to_string())?;
        let metadata = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let mut stmt = conn.prepare(
            "SELECT connection_id, key, secret, secret_enc FROM connection_secrets WHERE substr(connection_id, 1, length(?1)) = ?1 COLLATE BINARY ORDER BY connection_id COLLATE BINARY, key COLLATE BINARY"
        ).map_err(|e| e.to_string())?;
        let secrets = stmt
            .query_map([TUNNEL_SECRET_NAMESPACE_PREFIX], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(TunnelProfileSaveSnapshot { profiles: Vec::new(), metadata, secrets })
    }

    fn hydrate_tunnel_profile_snapshot(&self, snapshot: &mut TunnelProfileSaveSnapshot) -> Result<(), String> {
        let mut profiles = Vec::new();
        for (_, json) in &snapshot.metadata {
            let mut profile = match serde_json::from_str::<TransportLayerConfig>(json) {
                Ok(profile) => profile,
                Err(error) => {
                    warn!("Failed to deserialize tunnel profile: {}", error);
                    continue;
                }
            };
            let namespace = format!("{TUNNEL_SECRET_NAMESPACE_PREFIX}{}", profile.id());
            let secret =
                snapshot.secrets.iter().find(|(id, key, _, _)| id == &namespace && key == CONFIG_SECRET_BLOB_KEY);
            if let Some((_, _, legacy, encrypted)) = secret {
                let blob = if let Some(encrypted) = encrypted.as_ref().filter(|value| !value.is_empty()) {
                    self.secret_codec(false)?.decrypt(&namespace, CONFIG_SECRET_BLOB_KEY, encrypted)?
                } else {
                    legacy.clone()
                };
                if !blob.is_empty() {
                    let stored = serde_json::from_str(&blob).map_err(|e| e.to_string())?;
                    merge_missing_tunnel_profile_secrets(&mut profile, &stored);
                }
            }
            profiles.push(profile);
        }
        snapshot.profiles = profiles;
        Ok(())
    }

    pub async fn load_tunnel_profiles(&self) -> Result<Vec<TransportLayerConfig>, String> {
        let rows: Vec<String> = self
            .with_conn(|conn| {
                let mut stmt = conn
                    .prepare("SELECT config_json FROM tunnel_profiles ORDER BY rowid")
                    .map_err(|e| e.to_string())?;
                let rows = stmt.query_map([], |row| row.get::<_, String>(0)).map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
            })
            .await?;

        let mut profiles = Vec::new();
        for json in rows {
            match serde_json::from_str::<TransportLayerConfig>(&json) {
                Ok(profile) => profiles.push(profile),
                Err(e) => warn!("Failed to deserialize tunnel profile: {}", e),
            }
        }
        for profile in &mut profiles {
            let namespace = format!("{TUNNEL_SECRET_NAMESPACE_PREFIX}{}", profile.id());
            if let Some(blob) = self.get_secret(&namespace, CONFIG_SECRET_BLOB_KEY).await? {
                let stored: TransportLayerConfig = serde_json::from_str(&blob).map_err(|e| e.to_string())?;
                merge_missing_tunnel_profile_secrets(profile, &stored);
            } else {
                // Migrate legacy inline tunnel credentials on first read.
                let mut scrubbed = profile.clone();
                scrubbed.scrub_secrets();
                if serde_json::to_value(&scrubbed).map_err(|e| e.to_string())?
                    != serde_json::to_value(&*profile).map_err(|e| e.to_string())?
                {
                    self.set_secret(
                        &namespace,
                        CONFIG_SECRET_BLOB_KEY,
                        &serde_json::to_string(&*profile).map_err(|e| e.to_string())?,
                    )
                    .await?;
                }
            }
        }
        Ok(profiles)
    }

    pub async fn save_tunnel_profiles(&self, profiles: &[TransportLayerConfig]) -> Result<(), String> {
        self.save_tunnel_profiles_inner(profiles, None).await.map(|_| ())
    }

    pub async fn save_tunnel_profiles_if_unchanged(
        &self,
        expected: &TunnelProfileSaveSnapshot,
        profiles: &[TransportLayerConfig],
    ) -> Result<bool, String> {
        self.save_tunnel_profiles_inner(profiles, Some(expected)).await
    }

    async fn save_tunnel_profiles_inner(
        &self,
        profiles: &[TransportLayerConfig],
        expected: Option<&TunnelProfileSaveSnapshot>,
    ) -> Result<bool, String> {
        for profile in profiles {
            if profile.id().trim().is_empty() {
                return Err("Tunnel profile id must not be empty".to_string());
            }
        }
        let mut sanitized_profiles = Vec::with_capacity(profiles.len());
        let mut secret_blobs = Vec::with_capacity(profiles.len());
        for profile in profiles {
            let mut sanitized = profile.clone();
            sanitized.scrub_secrets();
            sanitized_profiles.push(sanitized);
            secret_blobs.push((profile.id().to_string(), profile.clone()));
        }
        let needs_key =
            sanitized_profiles.iter().zip(&secret_blobs).any(|(sanitized, (_, profile))| sanitized != profile);
        let codec = if expected.is_none() { Some(self.secret_codec_for_write(needs_key).await?) } else { None };
        let expected = expected.cloned();
        let storage = self.clone();
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            if let Some(expected) = expected {
                if !Self::tunnel_profile_raw_snapshot(&tx)?.same_inventory(&expected) {
                    return Ok(false);
                }
            }
            let codec = match codec {
                Some(codec) => codec,
                None => storage.secret_codec_for_write_in_conn(&tx, needs_key)?,
            };
            tx.execute("DELETE FROM tunnel_profiles", []).map_err(|e| e.to_string())?;
            tx.execute(
                "DELETE FROM connection_secrets WHERE substr(connection_id, 1, length(?1)) = ?1 COLLATE BINARY",
                [TUNNEL_SECRET_NAMESPACE_PREFIX],
            )
            .map_err(|e| e.to_string())?;
            for profile in &sanitized_profiles {
                let json = serde_json::to_string(profile).map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO tunnel_profiles (id, config_json) VALUES (?1, ?2)",
                    params![profile.id(), json],
                )
                .map_err(|e| e.to_string())?;
            }
            for (id, profile) in &secret_blobs {
                let mut scrubbed = profile.clone();
                scrubbed.scrub_secrets();
                if scrubbed != *profile {
                    let blob = serde_json::to_string(profile).map_err(|e| e.to_string())?;
                    persist_secret_in_tx(
                        &tx,
                        &codec,
                        &format!("{TUNNEL_SECRET_NAMESPACE_PREFIX}{id}"),
                        CONFIG_SECRET_BLOB_KEY,
                        &blob,
                    )?;
                }
            }
            tx.commit().map_err(|e| e.to_string())?;
            Ok(true)
        })
        .await
    }

    /// Replaces the profile catalog while keeping the secrets already stored
    /// for a profile when the incoming copy has them scrubbed. Used when
    /// applying sync snapshots, whose plain (non-encrypted) part strips
    /// tunnel secrets.
    pub async fn save_tunnel_profiles_preserving_secrets(
        &self,
        profiles: &[TransportLayerConfig],
    ) -> Result<(), String> {
        let existing: HashMap<String, TransportLayerConfig> =
            self.load_tunnel_profiles().await?.into_iter().map(|p| (p.id().to_string(), p)).collect();
        let merged: Vec<TransportLayerConfig> = profiles
            .iter()
            .map(|profile| {
                let mut profile = profile.clone();
                if let Some(previous) = existing.get(profile.id()) {
                    merge_missing_tunnel_profile_secrets(&mut profile, previous);
                }
                profile
            })
            .collect();
        self.save_tunnel_profiles(&merged).await
    }
}

fn merge_missing_tunnel_profile_secrets(profile: &mut TransportLayerConfig, previous: &TransportLayerConfig) {
    match (profile, previous) {
        (TransportLayerConfig::Ssh(current), TransportLayerConfig::Ssh(previous)) => {
            if current.password.is_empty() {
                current.password = previous.password.clone();
            }
            if current.key_passphrase.is_empty() {
                current.key_passphrase = previous.key_passphrase.clone();
            }
        }
        (TransportLayerConfig::Proxy(current), TransportLayerConfig::Proxy(previous)) => {
            if current.password.is_empty() {
                current.password = previous.password.clone();
            }
        }
        (TransportLayerConfig::HttpTunnel(current), TransportLayerConfig::HttpTunnel(previous))
            if current.token.is_empty() =>
        {
            current.token = previous.token.clone();
        }
        _ => {}
    }
}

fn count_tunnel_secret_rows(conn: &Connection) -> Result<i64, String> {
    let mut statement = conn.prepare("SELECT id, config_json FROM tunnel_profiles").map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut count = 0;
    for row in rows {
        let (id, json) = row.map_err(|e| e.to_string())?;
        let profile: TransportLayerConfig =
            serde_json::from_str(&json).map_err(|e| format!("invalid tunnel profile {id}: {e}"))?;
        let mut scrubbed = profile.clone();
        scrubbed.scrub_secrets();
        if scrubbed != profile {
            count += 1;
        }
    }
    Ok(count)
}

// App Settings

impl Storage {
    async fn load_app_settings_json(&self) -> Result<serde_json::Map<String, serde_json::Value>, String> {
        let json: Option<String> = self
            .with_conn(|conn| {
                conn.query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
                    .optional()
                    .map_err(|e| e.to_string())
            })
            .await?;
        let Some(json) = json else {
            return Ok(serde_json::Map::new());
        };
        match serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())? {
            serde_json::Value::Object(map) => Ok(map),
            _ => Err("app settings JSON must be an object".to_string()),
        }
    }

    async fn save_app_settings_json(
        &self,
        settings: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), String> {
        let mut settings = settings.clone();
        self.with_conn(move |conn| {
            // Dedicated writers are the only owners of these keys. Keep their
            // latest values across overlapping legacy settings saves.
            let current: Option<String> = conn
                .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
                .optional()
                .map_err(|e| e.to_string())?;
            let dedicated_keys = [
                APP_APPEARANCE_SETTINGS_KEY,
                MCP_GLOBAL_POLICY_KEY,
                MCP_ACCESS_POLICY_KEY,
                WEB_MCP_SETTINGS_KEY,
                MAX_RETRIES_KEY,
                SQL_FILE_UPLOAD_MAX_MB_KEY,
                HISTORY_RETENTION_LIMIT_KEY,
                AI_PLUGIN_TOOL_PLUGINS_KEY,
                PLUGIN_DATA_GRANTS_KEY,
                PLUGIN_MCP_GRANTS_KEY,
                MCP_HISTORY_RETENTION_LIMIT_KEY,
            ];
            for key in dedicated_keys {
                settings.remove(key);
            }
            if let Some(current) = current {
                let current = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&current)
                    .map_err(|e| format!("invalid app settings JSON: {e}"))?;
                for key in dedicated_keys {
                    if let Some(value) = current.get(key) {
                        settings.insert(key.to_string(), value.clone());
                    }
                }
            }
            let json = serde_json::Value::Object(settings).to_string();
            conn.execute("INSERT OR REPLACE INTO app_settings (id, settings_json) VALUES (1, ?1)", [json])
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn save_password_hash(&self, hash: &str) -> Result<(), String> {
        let mut settings = self.load_app_settings_json().await?;
        settings.insert("password_hash".to_string(), serde_json::Value::String(hash.to_string()));
        self.save_app_settings_json(&settings).await
    }

    pub async fn load_password_hash(&self) -> Result<Option<String>, String> {
        let settings = self.load_app_settings_json().await?;
        Ok(settings.get("password_hash").and_then(|v| v.as_str()).map(|s| s.to_string()))
    }

    pub async fn load_app_appearance_settings(&self) -> Result<AppAppearanceSettings, String> {
        let settings = self.load_app_settings_json().await?;
        match settings.get(APP_APPEARANCE_SETTINGS_KEY) {
            Some(value) if !value.is_null() => serde_json::from_value(value.clone())
                .map_err(|error| format!("invalid app appearance settings: {error}")),
            _ => Ok(AppAppearanceSettings::default()),
        }
    }

    pub async fn update_app_appearance_settings(&self, patch: &AppAppearanceSettingsPatch) -> Result<(), String> {
        let patch = serde_json::to_value(patch).map_err(|error| error.to_string())?;
        let patch = patch.as_object().cloned().ok_or_else(|| "app appearance patch must be an object".to_string())?;
        self.with_conn(move |conn| {
            let tx =
                conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
            let mut settings = app_settings_map_from_conn(&tx)?;
            let mut appearance = match settings.remove(APP_APPEARANCE_SETTINGS_KEY) {
                Some(value) if !value.is_null() => {
                    serde_json::from_value::<serde_json::Map<String, serde_json::Value>>(value)
                        .map_err(|error| format!("invalid app appearance settings: {error}"))?
                }
                _ => serde_json::Map::new(),
            };
            appearance.extend(patch);
            settings.insert(APP_APPEARANCE_SETTINGS_KEY.to_string(), serde_json::Value::Object(appearance));
            write_app_settings_map(&tx, &settings)?;
            tx.commit().map_err(|error| error.to_string())
        })
        .await
    }

    pub async fn save_desktop_settings(&self, desktop_settings: &DesktopSettings) -> Result<(), String> {
        let mut settings = self.load_app_settings_json().await?;
        settings.insert(
            "linux_floating_frame_enabled".to_string(),
            serde_json::Value::Bool(desktop_settings.linux_floating_frame_enabled),
        );
        settings.remove("run_in_background");
        settings.insert("show_tray_icon".to_string(), serde_json::Value::Bool(desktop_settings.show_tray_icon));
        settings.insert(
            "icon_theme".to_string(),
            serde_json::to_value(desktop_settings.icon_theme).map_err(|e| e.to_string())?,
        );
        settings.insert("quit_on_close".to_string(), serde_json::Value::Bool(desktop_settings.quit_on_close));
        settings.insert(
            "close_action_prompted".to_string(),
            serde_json::Value::Bool(desktop_settings.close_action_prompted),
        );
        settings.insert(
            "debug_logging_enabled".to_string(),
            serde_json::Value::Bool(desktop_settings.debug_logging_enabled),
        );
        settings.insert(
            "metadata_cache_max_memory_mb".to_string(),
            serde_json::Value::Number(serde_json::Number::from(normalize_metadata_cache_max_memory_mb(
                desktop_settings.metadata_cache_max_memory_mb,
            ))),
        );
        settings.insert(
            "duckdb_worker_process_isolation".to_string(),
            serde_json::Value::Bool(desktop_settings.duckdb_worker_process_isolation),
        );
        settings.insert(
            "duckdb_worker_max_processes".to_string(),
            serde_json::Value::Number(serde_json::Number::from(normalize_duckdb_worker_max_processes(
                desktop_settings.duckdb_worker_max_processes,
            ))),
        );
        match desktop_settings.saved_sql_sync_dir.as_ref().filter(|path| !path.trim().is_empty()) {
            Some(path) => {
                settings.insert("saved_sql_sync_dir".to_string(), serde_json::Value::String(path.clone()));
            }
            None => {
                settings.remove("saved_sql_sync_dir");
            }
        }
        match desktop_settings.driver_store_dir.as_ref().filter(|path| !path.trim().is_empty()) {
            Some(path) => {
                settings.insert("driver_store_dir".to_string(), serde_json::Value::String(path.clone()));
            }
            None => {
                settings.remove("driver_store_dir");
            }
        }
        match desktop_settings.plugin_store_dir.as_ref().filter(|path| !path.trim().is_empty()) {
            Some(path) => {
                settings.insert("plugin_store_dir".to_string(), serde_json::Value::String(path.clone()));
            }
            None => {
                settings.remove("plugin_store_dir");
            }
        }
        match desktop_settings.agent_store_dir.as_ref().filter(|path| !path.trim().is_empty()) {
            Some(path) => {
                settings.insert("agent_store_dir".to_string(), serde_json::Value::String(path.clone()));
            }
            None => {
                settings.remove("agent_store_dir");
            }
        }
        settings.insert(
            "custom_ai_skill_root_enabled".to_string(),
            serde_json::Value::Bool(desktop_settings.custom_ai_skill_root_enabled),
        );
        match desktop_settings.custom_ai_skill_root.as_ref().filter(|path| !path.trim().is_empty()) {
            Some(path) => {
                settings.insert("custom_ai_skill_root".to_string(), serde_json::Value::String(path.clone()));
            }
            None => {
                settings.remove("custom_ai_skill_root");
            }
        }
        settings.insert(
            "custom_ai_skill_auto_enabled".to_string(),
            serde_json::Value::Bool(desktop_settings.custom_ai_skill_auto_enabled),
        );
        settings.insert(
            "sidebar_table_page_size".to_string(),
            serde_json::Value::Number(serde_json::Number::from(desktop_settings.sidebar_table_page_size)),
        );
        self.save_app_settings_json(&settings).await
    }

    pub async fn load_desktop_settings(&self) -> Result<DesktopSettings, String> {
        let settings = self.load_app_settings_json().await?;
        Ok(DesktopSettings {
            app_theme_mode: settings
                .get(APP_APPEARANCE_SETTINGS_KEY)
                .and_then(|appearance| appearance.get("themeMode"))
                .and_then(serde_json::Value::as_str)
                .filter(|mode| is_app_theme_mode(mode))
                .map(str::to_owned),
            linux_floating_frame_enabled: settings
                .get("linux_floating_frame_enabled")
                .and_then(|value| value.as_bool())
                .unwrap_or(true),
            show_tray_icon: settings
                .get("show_tray_icon")
                .and_then(|value| value.as_bool())
                .or_else(|| settings.get("run_in_background").and_then(|value| value.as_bool()))
                .unwrap_or_else(|| DesktopSettings::default().show_tray_icon),
            icon_theme: DesktopIconTheme::from_settings_value(settings.get("icon_theme")),
            quit_on_close: settings
                .get("quit_on_close")
                .and_then(|value| value.as_bool())
                .unwrap_or_else(|| DesktopSettings::default().quit_on_close),
            close_action_prompted: settings
                .get("close_action_prompted")
                .and_then(|value| value.as_bool())
                .unwrap_or_else(|| DesktopSettings::default().close_action_prompted),
            debug_logging_enabled: settings
                .get("debug_logging_enabled")
                .and_then(|value| value.as_bool())
                .unwrap_or_else(|| DesktopSettings::default().debug_logging_enabled),
            metadata_cache_max_memory_mb: settings
                .get("metadata_cache_max_memory_mb")
                .and_then(|value| value.as_u64())
                .and_then(|value| usize::try_from(value).ok())
                .map(normalize_metadata_cache_max_memory_mb)
                .unwrap_or_else(|| DesktopSettings::default().metadata_cache_max_memory_mb),
            duckdb_worker_process_isolation: settings
                .get("duckdb_worker_process_isolation")
                .and_then(|value| value.as_bool())
                .unwrap_or_else(|| DesktopSettings::default().duckdb_worker_process_isolation),
            duckdb_worker_max_processes: settings
                .get("duckdb_worker_max_processes")
                .and_then(|value| value.as_u64())
                .and_then(|value| usize::try_from(value).ok())
                .map(normalize_duckdb_worker_max_processes)
                .unwrap_or_else(|| DesktopSettings::default().duckdb_worker_max_processes),
            saved_sql_sync_dir: settings
                .get("saved_sql_sync_dir")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string),
            driver_store_dir: settings
                .get("driver_store_dir")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string),
            plugin_store_dir: settings
                .get("plugin_store_dir")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string),
            agent_store_dir: settings
                .get("agent_store_dir")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string),
            custom_ai_skill_root_enabled: settings
                .get("custom_ai_skill_root_enabled")
                .and_then(|value| value.as_bool())
                .unwrap_or_else(|| DesktopSettings::default().custom_ai_skill_root_enabled),
            custom_ai_skill_root: settings
                .get("custom_ai_skill_root")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string),
            custom_ai_skill_auto_enabled: settings
                .get("custom_ai_skill_auto_enabled")
                .and_then(|value| value.as_bool())
                .unwrap_or_else(|| DesktopSettings::default().custom_ai_skill_auto_enabled),
            sidebar_table_page_size: settings
                .get("sidebar_table_page_size")
                .and_then(|value| value.as_u64())
                .map(|value| value as usize)
                .unwrap_or_else(|| DesktopSettings::default().sidebar_table_page_size),
        })
    }

    pub async fn save_pinned_tree_node_ids(&self, ids: &[String]) -> Result<(), String> {
        let mut settings = self.load_app_settings_json().await?;
        let values = ids.iter().map(|id| serde_json::Value::String(id.clone())).collect::<Vec<_>>();
        settings.insert("pinned_tree_node_ids".to_string(), serde_json::Value::Array(values));
        self.save_app_settings_json(&settings).await
    }

    /// Captcha policy chosen in the Web settings dialog (`设置 → 安全`).
    /// Stored in the shared app settings map so it travels with the data
    /// directory, but read-modify-write keeps every other key intact.
    pub async fn save_web_login_captcha_mode(&self, mode: &str) -> Result<(), String> {
        let mut settings = self.load_app_settings_json().await?;
        settings.insert(WEB_LOGIN_CAPTCHA_KEY.to_string(), serde_json::Value::String(mode.to_string()));
        self.save_app_settings_json(&settings).await
    }

    pub async fn load_web_login_captcha_mode(&self) -> Result<Option<String>, String> {
        let settings = self.load_app_settings_json().await?;
        Ok(settings.get(WEB_LOGIN_CAPTCHA_KEY).and_then(|value| value.as_str()).map(str::to_string))
    }

    pub async fn load_pinned_tree_node_ids(&self) -> Result<Vec<String>, String> {
        let settings = self.load_app_settings_json().await?;
        let Some(value) = settings.get("pinned_tree_node_ids") else {
            return Ok(Vec::new());
        };
        let Some(array) = value.as_array() else {
            return Ok(Vec::new());
        };
        Ok(array.iter().filter_map(|item| item.as_str().map(|value| value.to_string())).collect())
    }

    async fn save_app_state_value(&self, key: &str, value: &serde_json::Value) -> Result<(), String> {
        let key = key.to_string();
        let value_json = serde_json::to_string(value).map_err(|e| e.to_string())?;
        self.with_conn(move |conn| {
            conn.execute("INSERT OR REPLACE INTO app_state (key, value_json) VALUES (?1, ?2)", params![key, value_json])
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .await
    }

    async fn load_app_state_value(&self, key: &str) -> Result<Option<serde_json::Value>, String> {
        let key = key.to_string();
        let json: Option<String> = self
            .with_conn(move |conn| {
                conn.query_row("SELECT value_json FROM app_state WHERE key = ?1", [key], |row| row.get(0))
                    .optional()
                    .map_err(|e| e.to_string())
            })
            .await?;
        json.map(|value| serde_json::from_str(&value).map_err(|e| e.to_string())).transpose()
    }

    pub async fn save_editor_settings(&self, settings: &serde_json::Value) -> Result<(), String> {
        self.save_app_state_value(APP_STATE_EDITOR_SETTINGS_KEY, settings).await
    }

    pub async fn load_editor_settings(&self) -> Result<Option<serde_json::Value>, String> {
        self.load_app_state_value(APP_STATE_EDITOR_SETTINGS_KEY).await
    }

    pub async fn save_open_tabs_state(&self, state: &serde_json::Value) -> Result<(), String> {
        self.save_app_state_value(APP_STATE_OPEN_TABS_KEY, state).await
    }

    pub async fn load_open_tabs_state(&self) -> Result<Option<serde_json::Value>, String> {
        self.load_app_state_value(APP_STATE_OPEN_TABS_KEY).await
    }

    /// Persist open tabs under an isolated state key while sharing the rest of the database.
    ///
    /// Desktop development builds use this to avoid overwriting the installed app's
    /// in-progress SQL when both instances use the same data directory.
    pub async fn save_open_tabs_state_with_key(&self, key: &str, state: &serde_json::Value) -> Result<(), String> {
        self.save_app_state_value(key, state).await
    }

    /// Load open tabs from an isolated state key.
    pub async fn load_open_tabs_state_with_key(&self, key: &str) -> Result<Option<serde_json::Value>, String> {
        self.load_app_state_value(key).await
    }

    /// Store the promoted-build marker. Only the native About panel reads it,
    /// and only for the build recorded here — a stale marker from another build
    /// is ignored by its reader rather than rewritten during startup.
    pub async fn save_promoted_build(&self, build_version: &str) -> Result<(), String> {
        let value = serde_json::Value::String(build_version.trim().to_string());
        self.save_app_state_value(APP_STATE_PROMOTED_BUILD_KEY, &value).await
    }

    pub async fn load_promoted_build(&self) -> Result<Option<String>, String> {
        Ok(self
            .load_app_state_value(APP_STATE_PROMOTED_BUILD_KEY)
            .await?
            .and_then(|value| value.as_str().map(str::trim).map(ToOwned::to_owned))
            .filter(|value| !value.is_empty()))
    }

    pub async fn save_saved_sql_editor_positions(&self, positions: &serde_json::Value) -> Result<(), String> {
        self.save_app_state_value(APP_STATE_SAVED_SQL_EDITOR_POSITIONS_KEY, positions).await
    }

    pub async fn load_saved_sql_editor_positions(&self) -> Result<Option<serde_json::Value>, String> {
        self.load_app_state_value(APP_STATE_SAVED_SQL_EDITOR_POSITIONS_KEY).await
    }

    /// Persist the saved data-transfer task library (folders + task configs) as
    /// one JSON document, mirroring the editor-settings app-state pattern.
    pub async fn save_transfer_task_library(&self, library: &serde_json::Value) -> Result<(), String> {
        self.save_app_state_value(APP_STATE_TRANSFER_TASK_LIBRARY_KEY, library).await
    }

    pub async fn load_transfer_task_library(&self) -> Result<Option<serde_json::Value>, String> {
        self.load_app_state_value(APP_STATE_TRANSFER_TASK_LIBRARY_KEY).await
    }

    pub async fn load_or_create_local_device_secret(&self) -> Result<String, String> {
        let mut settings = self.load_app_settings_json().await?;
        if let Some(secret) = self.get_secret(GLOBAL_SECRET_NAMESPACE, "local_device_secret").await? {
            return Ok(secret);
        }
        if let Some(secret) = settings.get("local_device_secret").and_then(|value| value.as_str()).map(str::to_string) {
            if !secret.is_empty() {
                self.set_secret(GLOBAL_SECRET_NAMESPACE, "local_device_secret", &secret).await?;
                settings.remove("local_device_secret");
                self.save_app_settings_json(&settings).await?;
                return Ok(secret);
            }
        }
        let secret = Uuid::new_v4().to_string();
        self.set_secret(GLOBAL_SECRET_NAMESPACE, "local_device_secret", &secret).await?;
        Ok(secret)
    }

    pub async fn save_max_agent_turns(&self, max_agent_turns: u32) -> Result<(), String> {
        let mut settings = self.load_app_settings_json().await?;
        settings.insert(
            "max_agent_turns".to_string(),
            serde_json::Value::Number(serde_json::Number::from(max_agent_turns.clamp(1, 50))),
        );
        self.save_app_settings_json(&settings).await
    }

    pub async fn load_max_agent_turns(&self) -> Result<u32, String> {
        let settings = self.load_app_settings_json().await?;
        Ok(settings
            .get("max_agent_turns")
            .and_then(serde_json::Value::as_u64)
            .map(|value| (value.min(u32::MAX as u64) as u32).clamp(1, 50))
            .unwrap_or(10))
    }

    pub async fn load_history_retention_limit(&self) -> Result<u32, String> {
        self.with_conn(|conn| load_history_retention_limit_from_conn(conn)).await
    }

    pub async fn save_history_retention_limit(&self, limit: u32) -> Result<(), String> {
        crate::history::validate_history_retention_limit(limit)?;
        self.with_conn(move |conn| {
            let current: Option<String> = conn
                .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
                .optional()
                .map_err(|e| e.to_string())?;
            let mut settings = match current {
                Some(json) => serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
                    .map_err(|e| format!("invalid app settings JSON: {e}"))?,
                None => serde_json::Map::new(),
            };
            settings.insert(HISTORY_RETENTION_LIMIT_KEY.to_string(), serde_json::Value::from(limit));
            conn.execute(
                "INSERT OR REPLACE INTO app_settings (id, settings_json) VALUES (1, ?1)",
                [serde_json::Value::Object(settings).to_string()],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn save_max_retries(&self, max_retries: u32) -> Result<(), String> {
        let max_retries = max_retries.min(5);
        self.with_conn(move |conn| {
            let current: Option<String> = conn
                .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
                .optional()
                .map_err(|e| e.to_string())?;
            let mut settings = match current {
                Some(json) => serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
                    .map_err(|e| format!("invalid app settings JSON: {e}"))?,
                None => serde_json::Map::new(),
            };
            settings
                .insert(MAX_RETRIES_KEY.to_string(), serde_json::Value::Number(serde_json::Number::from(max_retries)));
            let json = serde_json::Value::Object(settings).to_string();
            conn.execute("INSERT OR REPLACE INTO app_settings (id, settings_json) VALUES (1, ?1)", [json])
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_max_retries(&self) -> Result<u32, String> {
        let settings = self.load_app_settings_json().await?;
        Ok(settings
            .get(MAX_RETRIES_KEY)
            .and_then(serde_json::Value::as_u64)
            .map(|value| (value.min(u32::MAX as u64) as u32).min(5))
            .unwrap_or(2))
    }

    pub async fn save_sql_file_upload_max_mb(&self, max_mb: u32) -> Result<(), String> {
        let max_mb = crate::sql_file_import::clamp_sql_file_upload_max_mb(max_mb);
        self.with_conn(move |conn| {
            let current: Option<String> = conn
                .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
                .optional()
                .map_err(|e| e.to_string())?;
            let mut settings = match current {
                Some(json) => serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
                    .map_err(|e| format!("invalid app settings JSON: {e}"))?,
                None => serde_json::Map::new(),
            };
            settings.insert(
                SQL_FILE_UPLOAD_MAX_MB_KEY.to_string(),
                serde_json::Value::Number(serde_json::Number::from(max_mb)),
            );
            let json = serde_json::Value::Object(settings).to_string();
            conn.execute("INSERT OR REPLACE INTO app_settings (id, settings_json) VALUES (1, ?1)", [json])
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_sql_file_upload_max_mb(&self) -> Result<u32, String> {
        let settings = self.load_app_settings_json().await?;
        Ok(settings
            .get(SQL_FILE_UPLOAD_MAX_MB_KEY)
            .and_then(serde_json::Value::as_u64)
            .map(|value| crate::sql_file_import::clamp_sql_file_upload_max_mb(value.min(u32::MAX as u64) as u32))
            .unwrap_or(crate::sql_file_import::DEFAULT_SQL_FILE_UPLOAD_MAX_MB))
    }
}

// AI Conversations

// Terminal runs beyond this many per conversation are pruned on every AI save.
// Only the newest terminal run per conversation is ever read at recovery (it
// drives the history row's status badge after a restart); the older ones are
// pure, unbounded storage + startup-load growth.
const KEEP_TERMINAL_AI_RUNS_PER_CONVERSATION: i64 = 2;

/// Caps each conversation's terminal run history. `save_ai_run` /
/// `save_ai_run_state` persist every run unconditionally and `load_ai_runs`
/// loads the whole table at startup, so without this cap repeated completed/
/// failed/cancelled runs grow SQLite storage and recovery work forever. The
/// frontend recovery loop dedups to the newest run per conversation, so keeping
/// the newest few terminal runs preserves the row status badge exactly while
/// bounding the table. Non-terminal statuses (preparing/queued/running/
/// awaiting_write_confirmation/pending_recoverable) are never touched - they
/// are the recovery payload.

/// Connection metadata with every field managed by the secret store removed.
pub fn sanitized_connection_config(config: &ConnectionConfig) -> ConnectionConfig {
    let mut sanitized = config.clone().canonicalized();
    normalize_rocketmq_credentials(&mut sanitized);
    sanitized.password = String::new();
    sanitized.url_params = None;
    scrub_transport_layer_secrets(&mut sanitized);
    sanitized.redis_sentinel_password = String::new();
    sanitized.connection_string = None;
    sanitized.init_script = None;
    scrub_mq_auth_secrets(&mut sanitized);
    scrub_mqtt_auth_secrets(&mut sanitized);
    scrub_mq_token_signing_secret(&mut sanitized);
    scrub_nacos_auth_secrets(&mut sanitized);
    scrub_cassandra_tls_secrets(&mut sanitized);
    scrub_salesforce_auth_secrets(&mut sanitized);
    sanitized.connection_secrets.clear();
    sanitized
}

fn preserve_saved_mqtt_topics(tx: &Transaction<'_>, config: &mut ConnectionConfig) -> Result<(), String> {
    if config.db_type != DatabaseType::Mqtt {
        return Ok(());
    }
    let Some(external_config) = config.external_config.as_mut().and_then(serde_json::Value::as_object_mut) else {
        return Ok(());
    };
    let persisted: Option<String> = tx
        .query_row("SELECT config_json FROM connections WHERE id = ?1", [&config.id], |row| row.get(0))
        .optional()
        .map_err(|error| error.to_string())?;
    let saved_topics = persisted
        .and_then(|json| serde_json::from_str::<ConnectionConfig>(&json).ok())
        .filter(|previous| previous.db_type == DatabaseType::Mqtt)
        .and_then(|previous| previous.external_config)
        .and_then(|mut previous| previous.as_object_mut()?.remove("savedTopics"))
        .filter(serde_json::Value::is_array);
    if let Some(saved_topics) = saved_topics {
        external_config.insert("savedTopics".to_string(), saved_topics);
    }
    Ok(())
}

fn persist_connection_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    config: &ConnectionConfig,
) -> Result<(), String> {
    let mut config = config.clone().canonicalized();
    normalize_rocketmq_credentials(&mut config);
    let config_id = config.id.clone();
    let sanitized = sanitized_connection_config(&config);
    let json = serde_json::to_string(&sanitized).map_err(|e| e.to_string())?;

    tx.execute("INSERT INTO connections (id, config_json) VALUES (?1, ?2)", params![config_id, json])
        .map_err(|e| e.to_string())?;

    if config.save_password {
        persist_secret_in_tx(tx, codec, &config.id, "password", &config.password)?;
    } else {
        // "Don't save password": write an empty value, which persist_secret_in_tx
        // turns into a DELETE — the password secret is never persisted (and any
        // previously stored secret is removed on this save).
        persist_secret_in_tx(tx, codec, &config.id, "password", "")?;
    }
    delete_secret_prefix_in_tx(tx, &config.id, TRANSPORT_LAYER_SECRET_PREFIX)?;
    for (index, layer) in config.transport_layers.iter().enumerate() {
        match layer {
            TransportLayerConfig::Ssh(ssh) => {
                persist_secret_in_tx(
                    tx,
                    codec,
                    &config.id,
                    &transport_layer_ssh_password_key(index, layer),
                    &ssh.password,
                )?;
                persist_secret_in_tx(
                    tx,
                    codec,
                    &config.id,
                    &transport_layer_ssh_key_passphrase_key(index, layer),
                    &ssh.key_passphrase,
                )?;
            }
            TransportLayerConfig::Proxy(proxy) => {
                persist_secret_in_tx(
                    tx,
                    codec,
                    &config.id,
                    &transport_layer_proxy_password_key(index, layer),
                    &proxy.password,
                )?;
            }
            TransportLayerConfig::HttpTunnel(http) => {
                persist_secret_in_tx(
                    tx,
                    codec,
                    &config.id,
                    &transport_layer_http_tunnel_token_key(index, layer),
                    &http.token,
                )?;
            }
        }
    }
    persist_secret_in_tx(tx, codec, &config.id, "redis_sentinel_password", &config.redis_sentinel_password)?;
    if let Some(url_params) = &config.url_params {
        persist_secret_in_tx(tx, codec, &config.id, URL_PARAMS_SECRET_KEY, url_params)?;
    } else {
        persist_secret_in_tx(tx, codec, &config.id, URL_PARAMS_SECRET_KEY, "")?;
    }
    persist_secret_in_tx(tx, codec, &config.id, "ssh_password", "")?;
    persist_secret_in_tx(tx, codec, &config.id, "ssh_key_passphrase", "")?;
    persist_secret_in_tx(tx, codec, &config.id, "proxy_password", "")?;
    delete_secret_prefix_in_tx(tx, &config.id, SSH_TUNNEL_SECRET_PREFIX)?;
    if let Some(cs) = &config.connection_string {
        persist_secret_in_tx(tx, codec, &config.id, "connection_string", cs)?;
    } else {
        tx.execute(
            "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
            params![config.id, "connection_string"],
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(script) = &config.init_script {
        persist_secret_in_tx(tx, codec, &config.id, "init_script", script)?;
    } else {
        tx.execute(
            "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
            params![config.id, "init_script"],
        )
        .map_err(|e| e.to_string())?;
    }
    persist_mq_auth_secrets_in_tx(tx, codec, &config)?;
    persist_mqtt_auth_secrets_in_tx(tx, codec, &config)?;
    persist_mq_token_signing_secret_in_tx(tx, codec, &config)?;
    persist_nacos_auth_secrets_in_tx(tx, codec, &config)?;
    persist_cassandra_tls_secrets_in_tx(tx, codec, &config)?;
    persist_salesforce_auth_secrets_in_tx(tx, codec, &config)?;
    delete_secret_prefix_in_tx(tx, &config.id, PLUGIN_CONNECTION_SECRET_PREFIX)?;
    for (key, secret) in &config.connection_secrets {
        if !key.is_empty() {
            persist_secret_in_tx(tx, codec, &config.id, &format!("{PLUGIN_CONNECTION_SECRET_PREFIX}{key}"), secret)?;
        }
    }
    Ok(())
}

async fn load_plugin_connection_secrets(
    storage: &Storage,
    connection_id: &str,
) -> Result<HashMap<String, String>, String> {
    let connection_id = connection_id.to_string();
    let secret_storage = storage.clone();
    storage
        .with_conn(move |conn| {
            let like = format!("{PLUGIN_CONNECTION_SECRET_PREFIX}%");
            let mut statement = conn
                .prepare(
                    "SELECT key, secret, secret_enc FROM connection_secrets WHERE connection_id = ?1 AND key LIKE ?2",
                )
                .map_err(|error| error.to_string())?;
            let rows = statement
                .query_map(params![connection_id, like], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
                })
                .map_err(|error| error.to_string())?;
            let mut secrets = HashMap::new();
            for row in rows {
                let (key, secret, encrypted) = row.map_err(|error| error.to_string())?;
                let secret = encrypted
                    .filter(|value| !value.is_empty())
                    .map(|value| secret_storage.secret_codec(false)?.decrypt(&connection_id, &key, &value))
                    .transpose()?
                    .unwrap_or(secret);
                if let Some(key) = key.strip_prefix(PLUGIN_CONNECTION_SECRET_PREFIX) {
                    secrets.insert(key.to_string(), secret);
                }
            }
            Ok(secrets)
        })
        .await
}

fn insert_connection_copy_next_to_source(entries: &mut Vec<serde_json::Value>, source_id: &str, copy_id: &str) -> bool {
    let mut index = 0;
    while index < entries.len() {
        let entry_type = entries[index].get("type").and_then(serde_json::Value::as_str);
        if entry_type == Some("connection")
            && entries[index].get("id").and_then(serde_json::Value::as_str) == Some(source_id)
        {
            entries.insert(index + 1, serde_json::json!({ "type": "connection", "id": copy_id }));
            return true;
        }
        if entry_type == Some("group") {
            if let Some(children) = entries[index].get_mut("children").and_then(serde_json::Value::as_array_mut) {
                if insert_connection_copy_next_to_source(children, source_id, copy_id) {
                    return true;
                }
            } else if let Some(connection_ids) =
                entries[index].get_mut("connectionIds").and_then(serde_json::Value::as_array_mut)
            {
                if let Some(source_index) = connection_ids.iter().position(|id| id.as_str() == Some(source_id)) {
                    connection_ids.insert(source_index + 1, serde_json::Value::String(copy_id.to_string()));
                    return true;
                }
            }
        }
        index += 1;
    }
    false
}

fn copy_sidebar_layout_entry_in_tx(
    tx: &rusqlite::Transaction<'_>,
    source_id: &str,
    copy_id: &str,
) -> Result<(), String> {
    let Some(layout_json) = tx
        .query_row("SELECT layout_json FROM sidebar_layout WHERE id = 1", [], |row| row.get::<_, String>(0))
        .optional()
        .map_err(|error| error.to_string())?
    else {
        return Ok(());
    };
    let mut layout: serde_json::Value = serde_json::from_str(&layout_json).map_err(|error| error.to_string())?;
    let Some(order) = layout.get_mut("order").and_then(serde_json::Value::as_array_mut) else {
        return Err("INVALID_SIDEBAR_LAYOUT: sidebar order is not an array".to_string());
    };
    if !insert_connection_copy_next_to_source(order, source_id, copy_id) {
        order.push(serde_json::json!({ "type": "connection", "id": copy_id }));
    }
    let updated = serde_json::to_string(&layout).map_err(|error| error.to_string())?;
    tx.execute("UPDATE sidebar_layout SET layout_json = ?1 WHERE id = 1", [updated])
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn preserve_unreadable_connections_for_replacement(
    tx: &rusqlite::Transaction<'_>,
    replacement_ids: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let unreadable_rows = {
        let mut stmt = tx.prepare("SELECT id, config_json FROM connections").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|(id, json)| {
                serde_json::from_str::<ConnectionConfig>(&json).err().map(|error| (id, json, error.to_string()))
            })
            .collect::<Vec<_>>()
    };

    tx.execute("DELETE FROM connections", []).map_err(|e| e.to_string())?;

    let mut preserved_ids = Vec::new();
    for (id, json, error) in unreadable_rows {
        if replacement_ids.contains(&id) {
            continue;
        }
        warn!("Preserving unreadable saved connection '{}' during connection list update: {}", id, error);
        tx.execute("INSERT INTO connections (id, config_json) VALUES (?1, ?2)", params![id, json])
            .map_err(|e| e.to_string())?;
        preserved_ids.push(id);
    }
    Ok(preserved_ids)
}

fn delete_unreferenced_connection_secrets_in_tx(
    tx: &rusqlite::Transaction<'_>,
    retained_ids: &[String],
) -> Result<(), String> {
    if retained_ids.is_empty() {
        tx.execute(
            "DELETE FROM connection_secrets
             WHERE connection_id NOT LIKE 'ai_config.%'
               AND connection_id NOT LIKE 'tunnel_profile.%'
               AND connection_id != 'dbx.global'",
            [],
        )
        .map_err(|e| e.to_string())?;
    } else {
        let placeholders = vec!["?"; retained_ids.len()].join(",");
        let sql = format!(
            "DELETE FROM connection_secrets
             WHERE connection_id NOT IN ({placeholders})
               AND connection_id NOT LIKE 'ai_config.%'
               AND connection_id NOT LIKE 'tunnel_profile.%'
               AND connection_id != 'dbx.global'"
        );
        let ids = retained_ids.iter().map(|id| id as &dyn ToSql);
        tx.execute(&sql, params_from_iter(ids)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Storage {
    pub async fn save_connection_metadata_preserving_secrets(
        &self,
        configs: &[ConnectionConfig],
    ) -> Result<(), String> {
        let configs = configs.to_vec();
        let codec = self.secret_codec_for_write(false).await?;
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            let replacement_ids = configs.iter().map(|config| config.id.clone()).collect::<HashSet<_>>();
            let mut retained_ids = preserve_unreadable_connections_for_replacement(&tx, &replacement_ids)?;

            for config in &configs {
                let config = config.canonicalized();
                let config_id = config.id.clone();
                if !config.save_password {
                    // Metadata-only imports/sync preserve existing secrets by default.
                    // This preference is an exception: retaining the old password would
                    // make a no-save connection silently authenticate without prompting.
                    persist_secret_in_tx(&tx, &codec, &config.id, "password", "")?;
                    delete_secret_prefix_in_tx(&tx, &config.id, NACOS_AUTH_SECRET_PREFIX)?;
                }
                if is_rocketmq_connection(&config)
                    && (!config.save_password
                        || mq_auth_object(config.external_config.as_ref()).and_then(mq_auth_kind) == Some("none"))
                {
                    delete_secret_prefix_in_tx(&tx, &config.id, MQ_AUTH_SECRET_PREFIX)?;
                }
                let sanitized = sanitized_connection_config(&config);
                let json = serde_json::to_string(&sanitized).map_err(|e| e.to_string())?;

                tx.execute("INSERT INTO connections (id, config_json) VALUES (?1, ?2)", params![config_id, json])
                    .map_err(|e| e.to_string())?;
            }

            retained_ids.extend(configs.iter().map(|config| config.id.clone()));
            delete_unreferenced_connection_secrets_in_tx(&tx, &retained_ids)?;

            tx.commit().map_err(|e| e.to_string())
        })
        .await
    }

    /// Insert or update exactly the given connections and leave every other saved
    /// connection untouched.
    ///
    /// Multi-client deployments (the Web/Docker build serves several people from
    /// one storage) must not replace the whole table: a client that saves a list
    /// it loaded earlier would otherwise silently delete connections another
    /// client created in the meantime. Removing a connection therefore has to go
    /// through [`Storage::delete_connections`] with explicit ids.
    pub async fn save_connections(&self, configs: &[ConnectionConfig]) -> Result<(), String> {
        let mut configs = configs.to_vec();
        let needs_key = configs.iter().any(connection_config_has_inline_secrets);
        let codec = self.secret_codec_for_write(needs_key).await?;
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            for config in &mut configs {
                // The frontend may submit a list from before its latest subscription edits.
                preserve_saved_mqtt_topics(&tx, config)?;
                // `persist_connection_in_tx` uses a plain INSERT, so an update of
                // an already saved connection has to drop the old row first.
                tx.execute("DELETE FROM connections WHERE id = ?1", [&config.id]).map_err(|e| e.to_string())?;
                persist_connection_in_tx(&tx, &codec, config)?;
            }
            tx.commit().map_err(|e| e.to_string())
        })
        .await
    }

    /// Delete the given saved connections together with their stored secrets.
    ///
    /// This is the only removal path for saved connections; ids that no longer
    /// exist are ignored so a stale client cannot fail the save.
    pub async fn delete_connections(&self, ids: &[String]) -> Result<(), String> {
        if ids.is_empty() {
            return Ok(());
        }
        let ids = ids.to_vec();
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            for id in &ids {
                tx.execute("DELETE FROM connections WHERE id = ?1", [id]).map_err(|e| e.to_string())?;
                tx.execute("DELETE FROM connection_secrets WHERE connection_id = ?1", [id])
                    .map_err(|e| e.to_string())?;
                let mqtt_history_key = format!("{MQTT_MESSAGE_HISTORY_STATE_KEY_PREFIX}{id}");
                tx.execute("DELETE FROM state_store WHERE key = ?1", [mqtt_history_key]).map_err(|e| e.to_string())?;
            }
            tx.commit().map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn save_connection_database_info(
        &self,
        connection_id: &str,
        database_info: Option<DatabaseConnectionInfo>,
    ) -> Result<(), String> {
        let connection_id = connection_id.to_string();
        self.with_conn(move |conn| {
            let json = conn
                .query_row("SELECT config_json FROM connections WHERE id = ?1", [&connection_id], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| format!("Connection config not found: {connection_id}"))?;
            let mut config = sanitized_connection_config(
                &serde_json::from_str::<ConnectionConfig>(&json).map_err(|error| error.to_string())?,
            );
            config.database_info = database_info;
            let json = serde_json::to_string(&config).map_err(|error| error.to_string())?;
            conn.execute("UPDATE connections SET config_json = ?1 WHERE id = ?2", params![json, connection_id])
                .map(|_| ())
                .map_err(|error| error.to_string())
        })
        .await
    }

    /// Update only the persisted `database` of one saved connection.
    ///
    /// Unlike `save_connections`, this is an in-place update for a value DBX discovered
    /// while connecting (a legacy KingbaseES/Vastbase connection without a database) and
    /// must not replace the saved connection list or touch separately stored secrets.
    /// Returns `false` when the connection is not persisted, for example a temporary
    /// connection-test id.
    pub async fn save_connection_database(&self, connection_id: &str, database: &str) -> Result<bool, String> {
        let connection_id = connection_id.to_string();
        let database = database.to_string();
        self.with_conn(move |conn| {
            let json = conn
                .query_row("SELECT config_json FROM connections WHERE id = ?1", [&connection_id], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(|error| error.to_string())?;
            let Some(json) = json else {
                return Ok(false);
            };
            let mut config: ConnectionConfig = serde_json::from_str(&json).map_err(|error| error.to_string())?;
            config.database = Some(database);
            let json = serde_json::to_string(&config).map_err(|error| error.to_string())?;
            conn.execute("UPDATE connections SET config_json = ?1 WHERE id = ?2", params![json, connection_id])
                .map(|_| true)
                .map_err(|error| error.to_string())
        })
        .await
    }

    /// Update only the persisted MQTT saved-topic metadata for one connection.
    ///
    /// Unlike `save_connections`, this is an in-place update and must not replace
    /// the saved connection list or touch separately stored connection secrets.
    pub async fn save_connection_mqtt_saved_topics(
        &self,
        connection_id: &str,
        saved_topics: serde_json::Value,
    ) -> Result<(), String> {
        let connection_id = connection_id.to_string();
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            let json = tx
                .query_row("SELECT config_json FROM connections WHERE id = ?1", [&connection_id], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(|error| error.to_string())?
                .ok_or_else(|| format!("Connection config not found: {connection_id}"))?;
            let mut config = sanitized_connection_config(
                &serde_json::from_str::<ConnectionConfig>(&json).map_err(|error| error.to_string())?,
            );
            let mut external_config = config.external_config.take().unwrap_or_else(|| serde_json::json!({}));
            let Some(external_object) = external_config.as_object_mut() else {
                return Err("MQTT external_config 必须是 JSON 对象".to_string());
            };
            external_object.insert("savedTopics".to_string(), saved_topics);
            config.external_config = Some(external_config);
            let updated_json = serde_json::to_string(&config).map_err(|error| error.to_string())?;
            let updated = tx
                .execute("UPDATE connections SET config_json = ?1 WHERE id = ?2", params![updated_json, connection_id])
                .map_err(|error| error.to_string())?;
            if updated == 0 {
                return Err(format!("Connection config not found: {connection_id}"));
            }
            tx.commit().map_err(|error| error.to_string())
        })
        .await
    }

    /// Append one successfully published message to a connection's bounded
    /// local history. The read-modify-write runs in one SQLite transaction so
    /// concurrent publishes do not overwrite each other's records.
    #[cfg(feature = "mq-admin")]
    pub async fn append_mqtt_sent_message(&self, connection_id: &str, message: &MqttMessage) -> Result<(), String> {
        if message.direction != MqttMessageDirection::Sent {
            return Err("MQTT sent history accepts outgoing messages only".to_string());
        }
        self.append_mqtt_history_messages(connection_id, std::slice::from_ref(message), false).await
    }

    /// Reconcile live MQTT messages with persisted history without re-adding
    /// entries already stored by an earlier publish or console poll.
    #[cfg(feature = "mq-admin")]
    pub async fn reconcile_mqtt_message_history(
        &self,
        connection_id: &str,
        messages: &[MqttMessage],
    ) -> Result<(), String> {
        self.append_mqtt_history_messages(connection_id, messages, true).await
    }

    #[cfg(feature = "mq-admin")]
    async fn append_mqtt_history_messages(
        &self,
        connection_id: &str,
        incoming_messages: &[MqttMessage],
        skip_existing: bool,
    ) -> Result<(), String> {
        if incoming_messages.is_empty() {
            return Ok(());
        }
        let key = format!("{MQTT_MESSAGE_HISTORY_STATE_KEY_PREFIX}{connection_id}");
        let incoming_messages = incoming_messages.to_vec();
        self.with_conn(move |conn| {
            let tx =
                conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
            let current: Option<Vec<u8>> = tx
                .query_row("SELECT value FROM state_store WHERE key = ?1", [&key], |row| row.get(0))
                .optional()
                .map_err(|error| error.to_string())?;
            let mut stored_messages: Vec<MqttMessage> = current
                .map(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()))
                .transpose()?
                .unwrap_or_default();
            let mut message_counts = HashMap::<(String, String, Option<String>, u8, bool, bool, u64), usize>::new();
            for message in &stored_messages {
                *message_counts.entry(mqtt_history_message_identity(message)).or_default() += 1;
            }
            let mut changed = false;
            for message in incoming_messages {
                let identity = mqtt_history_message_identity(&message);
                if skip_existing {
                    if let Some(count) = message_counts.get_mut(&identity) {
                        if *count > 0 {
                            *count -= 1;
                            continue;
                        }
                    }
                    *message_counts.entry(identity).or_default() += 1;
                }
                stored_messages.push(message);
                changed = true;
            }
            if !changed {
                tx.commit().map_err(|error| error.to_string())?;
                return Ok(());
            }
            stored_messages.sort_by_key(|entry| entry.received_at_ms);
            if stored_messages.len() > MQTT_MESSAGE_HISTORY_MAX_MESSAGES {
                stored_messages.drain(..stored_messages.len() - MQTT_MESSAGE_HISTORY_MAX_MESSAGES);
            }

            let bytes = loop {
                let bytes = serde_json::to_vec(&stored_messages).map_err(|error| error.to_string())?;
                if bytes.len() <= MQTT_MESSAGE_HISTORY_MAX_BYTES {
                    break bytes;
                }
                if stored_messages.len() <= 1 {
                    // Keep the previous history if one message alone is too large.
                    tx.commit().map_err(|error| error.to_string())?;
                    return Ok(());
                }
                stored_messages.remove(0);
            };
            tx.execute(
                "INSERT INTO state_store (key, value, content_type, version, payload) \
                 VALUES (?1, ?2, 'application/json', 1, x'') \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, content_type = excluded.content_type, \
                 version = version + 1, payload = excluded.payload",
                params![key, bytes],
            )
            .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())
        })
        .await
    }

    /// Load the bounded MQTT message history for one connection.
    #[cfg(feature = "mq-admin")]
    pub async fn load_mqtt_message_history(&self, connection_id: &str) -> Result<Vec<MqttMessage>, String> {
        let key = format!("{MQTT_MESSAGE_HISTORY_STATE_KEY_PREFIX}{connection_id}");
        let Some((bytes, _)) = self.load_state(&key).await? else {
            return Ok(Vec::new());
        };
        let mut messages: Vec<MqttMessage> = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        if messages.len() > MQTT_MESSAGE_HISTORY_MAX_MESSAGES {
            messages.drain(..messages.len() - MQTT_MESSAGE_HISTORY_MAX_MESSAGES);
        }
        Ok(messages)
    }

    /// Remove MQTT message history when the user clears the console messages.
    #[cfg(feature = "mq-admin")]
    pub async fn clear_mqtt_message_history(&self, connection_id: &str) -> Result<(), String> {
        let key = format!("{MQTT_MESSAGE_HISTORY_STATE_KEY_PREFIX}{connection_id}");
        self.delete_state(&key).await
    }

    /// Remove one exact message from a connection's persisted MQTT history.
    #[cfg(feature = "mq-admin")]
    pub async fn delete_mqtt_message_history_entry(
        &self,
        connection_id: &str,
        message: &MqttMessage,
    ) -> Result<(), String> {
        let key = format!("{MQTT_MESSAGE_HISTORY_STATE_KEY_PREFIX}{connection_id}");
        let message_identity = mqtt_history_message_identity(message);
        self.with_conn(move |conn| {
            let tx =
                conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
            let current: Option<Vec<u8>> = tx
                .query_row("SELECT value FROM state_store WHERE key = ?1", [&key], |row| row.get(0))
                .optional()
                .map_err(|error| error.to_string())?;
            let Some(bytes) = current else {
                tx.commit().map_err(|error| error.to_string())?;
                return Ok(());
            };
            let mut messages: Vec<MqttMessage> = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
            if let Some(index) =
                messages.iter().position(|candidate| mqtt_history_message_identity(candidate) == message_identity)
            {
                messages.remove(index);
                if messages.is_empty() {
                    tx.execute("DELETE FROM state_store WHERE key = ?1", [&key]).map_err(|error| error.to_string())?;
                } else {
                    let value = serde_json::to_vec(&messages).map_err(|error| error.to_string())?;
                    tx.execute(
                        "UPDATE state_store SET value = ?1, version = version + 1 WHERE key = ?2",
                        params![value, key],
                    )
                    .map_err(|error| error.to_string())?;
                }
            }
            tx.commit().map_err(|error| error.to_string())
        })
        .await
    }

    /// Update only the persisted driver identity for an existing connection.
    /// This is used after runtime driver fallback and deliberately leaves all
    /// other connection metadata and separately stored secrets untouched.
    pub async fn save_connection_driver_profile(
        &self,
        expected_config: &ConnectionConfig,
        driver_profile: Option<String>,
        driver_label: Option<String>,
    ) -> Result<bool, String> {
        let expected_config = sanitized_connection_config(expected_config);
        let connection_id = expected_config.id.clone();
        self.with_conn(move |conn| {
            let Some(json) = conn
                .query_row("SELECT config_json FROM connections WHERE id = ?1", [&connection_id], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(|error| error.to_string())?
            else {
                return Ok(false);
            };
            let current: ConnectionConfig = serde_json::from_str(&json).map_err(|error| error.to_string())?;
            let mut current_identity = sanitized_connection_config(&current);
            let mut expected_identity = expected_config.clone();
            current_identity.note.clear();
            current_identity.database_info = None;
            expected_identity.note.clear();
            expected_identity.database_info = None;

            let identity_matches = current_identity == expected_identity
                || (current_identity.driver_profile == driver_profile
                    && current_identity.driver_label == driver_label
                    && {
                        current_identity.driver_profile = expected_identity.driver_profile.clone();
                        current_identity.driver_label = expected_identity.driver_label.clone();
                        current_identity == expected_identity
                    });
            if !identity_matches {
                return Ok(false);
            }

            if current.driver_profile == driver_profile && current.driver_label == driver_label {
                return Ok(true);
            }

            let mut updated = sanitized_connection_config(&current);
            updated.driver_profile = driver_profile;
            updated.driver_label = driver_label;
            let updated_json = serde_json::to_string(&updated).map_err(|error| error.to_string())?;
            conn.execute(
                "UPDATE connections SET config_json = ?1 WHERE id = ?2 AND config_json = ?3",
                params![updated_json, connection_id, json],
            )
            .map(|updated| updated > 0)
            .map_err(|error| error.to_string())
        })
        .await
    }

    /// Counts the stored `connections` rows without decrypting secrets or
    /// running the data-security upgrade. Diagnostics use it to report the
    /// table state truthfully even when the store cannot be fully opened (for
    /// example a headless CLI that cannot read the OS keychain key), so a
    /// failed open is never misreported as a missing table. `None` means the
    /// opened schema has no `connections` table at all.
    pub async fn stored_connection_count(&self) -> Result<Option<u64>, String> {
        self.with_conn(|conn| {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'connections')",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            if !exists {
                return Ok(None);
            }
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM connections", [], |row| row.get(0))
                .map_err(|error| error.to_string())?;
            Ok(Some(count.max(0) as u64))
        })
        .await
    }

    pub async fn migrate_sidebar_user_admin_visibility(&self, legacy_show_user_admin: bool) -> Result<(), String> {
        self.with_conn(move |conn| {
            let tx =
                conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
            let migrated: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM app_state WHERE key = 'sidebar_user_admin_visibility_migration_v1')",
                    [],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            if migrated {
                return Ok(());
            }
            if !legacy_show_user_admin {
                let rows = {
                    let mut stmt =
                        tx.prepare("SELECT id, config_json FROM connections").map_err(|error| error.to_string())?;
                    let rows = stmt
                        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
                        .map_err(|error| error.to_string())?;
                    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?
                };
                for (id, json) in rows {
                    let Ok(serde_json::Value::Object(mut config)) = serde_json::from_str(&json) else {
                        continue;
                    };
                    config.insert("show_user_admin".into(), serde_json::Value::Bool(false));
                    tx.execute(
                        "UPDATE connections SET config_json = ?1 WHERE id = ?2",
                        params![serde_json::to_string(&config).map_err(|error| error.to_string())?, id],
                    )
                    .map_err(|error| error.to_string())?;
                }
            }
            tx.execute(
                "INSERT INTO app_state (key, value_json) VALUES ('sidebar_user_admin_visibility_migration_v1', 'true')",
                [],
            )
            .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())
        })
        .await
    }

    pub async fn load_connections(&self) -> Result<Vec<ConnectionConfig>, String> {
        let rows: Vec<(String, String)> = self
            .with_conn(|conn| {
                let mut stmt = conn.prepare("SELECT id, config_json FROM connections").map_err(|e| e.to_string())?;
                let rows = stmt
                    .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
                    .map_err(|e| e.to_string())?;
                rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
            })
            .await?;

        let mut configs = Vec::new();
        for (id, json) in rows {
            let mut config: ConnectionConfig = match serde_json::from_str(&json) {
                Ok(config) => config,
                Err(error) => {
                    warn!("Skipping unreadable saved connection '{}': {}", id, error);
                    continue;
                }
            };
            config.password = self.get_secret(&id, "password").await?.unwrap_or_default();
            config.url_params = self.get_secret(&id, URL_PARAMS_SECRET_KEY).await?.or(config.url_params);
            for index in 0..config.transport_layers.len() {
                let layer_for_key = config.transport_layers[index].clone();
                match &mut config.transport_layers[index] {
                    TransportLayerConfig::Ssh(ssh) => {
                        ssh.password = self
                            .get_secret(&id, &transport_layer_ssh_password_key(index, &layer_for_key))
                            .await?
                            .or(match &layer_for_key {
                                TransportLayerConfig::Ssh(layer) if layer.id == "legacy" => {
                                    self.get_secret(&id, "ssh_password").await?
                                }
                                TransportLayerConfig::Ssh(layer) => {
                                    self.get_secret(&id, &ssh_tunnel_password_key(index, layer)).await?
                                }
                                TransportLayerConfig::Proxy(_) | TransportLayerConfig::HttpTunnel(_) => None,
                            })
                            .unwrap_or_default();
                        ssh.key_passphrase = self
                            .get_secret(&id, &transport_layer_ssh_key_passphrase_key(index, &layer_for_key))
                            .await?
                            .or(match &layer_for_key {
                                TransportLayerConfig::Ssh(layer) if layer.id == "legacy" => {
                                    self.get_secret(&id, "ssh_key_passphrase").await?
                                }
                                TransportLayerConfig::Ssh(layer) => {
                                    self.get_secret(&id, &ssh_tunnel_key_passphrase_key(index, layer)).await?
                                }
                                TransportLayerConfig::Proxy(_) | TransportLayerConfig::HttpTunnel(_) => None,
                            })
                            .unwrap_or_default();
                    }
                    TransportLayerConfig::Proxy(proxy) => {
                        proxy.password = self
                            .get_secret(&id, &transport_layer_proxy_password_key(index, &layer_for_key))
                            .await?
                            .or(match &layer_for_key {
                                TransportLayerConfig::Proxy(layer) if layer.id == "legacy-proxy" => {
                                    self.get_secret(&id, "proxy_password").await?
                                }
                                _ => None,
                            })
                            .unwrap_or_default();
                    }
                    TransportLayerConfig::HttpTunnel(http) => {
                        http.token = self
                            .get_secret(&id, &transport_layer_http_tunnel_token_key(index, &layer_for_key))
                            .await?
                            .unwrap_or_default();
                    }
                }
            }
            config.redis_sentinel_password = self.get_secret(&id, "redis_sentinel_password").await?.unwrap_or_default();
            config.connection_string = self.get_secret(&id, "connection_string").await?;
            config.init_script = self.get_secret(&id, "init_script").await?;
            let stored_plugin_secrets = load_plugin_connection_secrets(self, &id).await?;
            if !stored_plugin_secrets.is_empty() {
                config.connection_secrets = stored_plugin_secrets;
            }
            let needs_rocketmq_rewrite = normalize_rocketmq_credentials(&mut config);
            let needs_mq_auth_rewrite = self.hydrate_mq_auth_secrets(&id, &mut config).await?;
            let needs_mqtt_auth_rewrite = self.hydrate_mqtt_auth_secret(&id, &mut config).await?;
            let needs_mq_token_signing_rewrite = self.hydrate_mq_token_signing_secret(&id, &mut config).await?;
            let needs_nacos_auth_rewrite = self.hydrate_nacos_auth_secret(&id, &mut config).await?;
            let needs_cassandra_tls_rewrite = self.hydrate_cassandra_tls_secrets(&id, &mut config).await?;
            let needs_salesforce_auth_rewrite = self.hydrate_salesforce_auth_secrets(&id, &mut config).await?;
            let mut needs_plugin_secret_rewrite = false;
            let plugin_secret_keys = config.connection_secrets.keys().cloned().collect::<Vec<_>>();
            for key in plugin_secret_keys {
                let storage_key = plugin_connection_secret_key(&key)?;
                let current = config.connection_secrets.get(&key).cloned().unwrap_or_default();
                if current.is_empty() {
                    if let Some(secret) = self.get_secret(&id, &storage_key).await? {
                        config.connection_secrets.insert(key, secret);
                    }
                } else {
                    self.set_secret(&id, &storage_key, &current).await?;
                    needs_plugin_secret_rewrite = true;
                }
            }
            let needs_external_secret_rewrite = needs_rocketmq_rewrite
                || needs_mq_auth_rewrite
                || needs_mqtt_auth_rewrite
                || needs_mq_token_signing_rewrite
                || needs_nacos_auth_rewrite
                || needs_cassandra_tls_rewrite
                || needs_salesforce_auth_rewrite
                || needs_plugin_secret_rewrite;
            if needs_external_secret_rewrite {
                // `config` is hydrated above, so always use the canonical
                // full scrubber before persisting it again. Otherwise a
                // plugin-secret rewrite could write the decrypted password,
                // SSH credentials, or connection string back to config_json.
                let sanitized = sanitized_connection_config(&config);
                let sanitized_json = serde_json::to_string(&sanitized).map_err(|e| e.to_string())?;
                let update_id = id.clone();
                self.with_conn(move |conn| {
                    conn.execute(
                        "UPDATE connections SET config_json = ?1 WHERE id = ?2",
                        params![sanitized_json, update_id],
                    )
                    .map(|_| ())
                    .map_err(|e| e.to_string())
                })
                .await?;
            }
            configs.push(config.canonicalized());
        }
        Ok(configs)
    }

    async fn hydrate_mq_auth_secrets(
        &self,
        connection_id: &str,
        config: &mut ConnectionConfig,
    ) -> Result<bool, String> {
        if is_rocketmq_connection(config) && !config.save_password {
            let had_inline = mq_auth_object(config.external_config.as_ref())
                .and_then(|auth| auth.get("password"))
                .and_then(serde_json::Value::as_str)
                .is_some_and(|password| !password.is_empty());
            scrub_mq_auth_secrets(config);
            let connection_id = connection_id.to_string();
            self.with_conn(move |conn| {
                conn.execute(
                    "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key LIKE ?2",
                    params![connection_id, format!("{MQ_AUTH_SECRET_PREFIX}%")],
                )
                .map(|_| ())
                .map_err(|error| error.to_string())
            })
            .await?;
            return Ok(had_inline);
        }
        if config.db_type != DatabaseType::MessageQueue {
            return Ok(false);
        }
        let Some(auth) = mq_auth_object_mut(config.external_config.as_mut()) else {
            return Ok(false);
        };

        let needs_rewrite = match mq_auth_kind(auth) {
            Some("token") => hydrate_mq_json_secret(self, connection_id, MQ_AUTH_TOKEN_KEY, auth, "token").await?,
            Some("basic") => {
                hydrate_mq_json_secret(self, connection_id, MQ_AUTH_PASSWORD_KEY, auth, "password").await?
            }
            Some(kind) if is_api_key_auth_kind(kind) => {
                hydrate_mq_json_secret(self, connection_id, MQ_AUTH_API_KEY_VALUE_KEY, auth, "value").await?
            }
            Some("oauth2") => {
                hydrate_mq_json_secret(self, connection_id, MQ_AUTH_CLIENT_SECRET_KEY, auth, "clientSecret").await?
            }
            _ => false,
        };

        Ok(needs_rewrite)
    }

    async fn hydrate_mqtt_auth_secret(
        &self,
        connection_id: &str,
        config: &mut ConnectionConfig,
    ) -> Result<bool, String> {
        if config.db_type != DatabaseType::Mqtt {
            return Ok(false);
        }
        let Some(auth) = config.external_config.as_mut().and_then(|external| external.get_mut("auth")) else {
            return Ok(false);
        };
        let Some(auth) = auth.as_object_mut() else {
            return Ok(false);
        };
        if !mqtt_auth_kind_carries_password(auth) {
            return Ok(false);
        }
        hydrate_mq_json_secret(self, connection_id, MQTT_AUTH_PASSWORD_KEY, auth, "password").await
    }

    async fn hydrate_mq_token_signing_secret(
        &self,
        connection_id: &str,
        config: &mut ConnectionConfig,
    ) -> Result<bool, String> {
        if config.db_type != DatabaseType::MessageQueue {
            return Ok(false);
        }
        let Some(signing) = mq_token_signing_object_mut(config.external_config.as_mut()) else {
            return Ok(false);
        };

        hydrate_mq_json_secret(self, connection_id, MQ_TOKEN_SIGNING_KEY, signing, "key").await
    }

    async fn hydrate_nacos_auth_secret(
        &self,
        connection_id: &str,
        config: &mut ConnectionConfig,
    ) -> Result<bool, String> {
        if config.db_type != DatabaseType::Nacos {
            return Ok(false);
        }
        if !config.save_password {
            let primary_needs_rewrite = nacos_auth_object(config.external_config.as_ref())
                .filter(|auth| auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword"))
                .and_then(|auth| auth.get("password").and_then(serde_json::Value::as_str))
                .is_some_and(|password| !password.is_empty());
            let console_needs_rewrite = nacos_console_auth_object(config.external_config.as_ref())
                .filter(|auth| auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword"))
                .and_then(|auth| auth.get("password").and_then(serde_json::Value::as_str))
                .is_some_and(|password| !password.is_empty());
            scrub_nacos_auth_secrets(config);

            let connection_id = connection_id.to_string();
            let key_prefix = format!("{NACOS_AUTH_SECRET_PREFIX}%");
            self.with_conn(move |conn| {
                conn.execute(
                    "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key LIKE ?2",
                    params![connection_id, key_prefix],
                )
                .map(|_| ())
                .map_err(|error| error.to_string())
            })
            .await?;

            return Ok(primary_needs_rewrite || console_needs_rewrite);
        }
        let mut rewritten = false;
        if let Some(auth) = nacos_auth_object_mut(config.external_config.as_mut()) {
            if auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword") {
                rewritten |=
                    hydrate_mq_json_secret(self, connection_id, NACOS_AUTH_PASSWORD_KEY, auth, "password").await?;
            }
        }
        if let Some(auth) = nacos_console_auth_object_mut(config.external_config.as_mut()) {
            if auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword") {
                rewritten |=
                    hydrate_mq_json_secret(self, connection_id, NACOS_RNACOS_CONSOLE_PASSWORD_KEY, auth, "password")
                        .await?;
            }
        }
        Ok(rewritten)
    }

    async fn hydrate_cassandra_tls_secrets(
        &self,
        connection_id: &str,
        config: &mut ConnectionConfig,
    ) -> Result<bool, String> {
        if config.db_type != DatabaseType::Cassandra {
            return Ok(false);
        }
        let Some(tls) = cassandra_tls_object_mut(config.external_config.as_mut()) else {
            return Ok(false);
        };
        let truststore_rewrite =
            hydrate_mq_json_secret(self, connection_id, CASSANDRA_TRUSTSTORE_PASSWORD_KEY, tls, "truststore_password")
                .await?;
        let keystore_rewrite =
            hydrate_mq_json_secret(self, connection_id, CASSANDRA_KEYSTORE_PASSWORD_KEY, tls, "keystore_password")
                .await?;
        Ok(truststore_rewrite || keystore_rewrite)
    }

    async fn hydrate_salesforce_auth_secrets(
        &self,
        connection_id: &str,
        config: &mut ConnectionConfig,
    ) -> Result<bool, String> {
        if config.db_type != DatabaseType::Salesforce {
            return Ok(false);
        }
        let Some(auth) = salesforce_auth_object_mut(config.external_config.as_mut()) else {
            return Ok(false);
        };
        let client_secret_rewrite =
            hydrate_mq_json_secret(self, connection_id, SALESFORCE_AUTH_CLIENT_SECRET_KEY, auth, "clientSecret")
                .await?;
        let refresh_token_rewrite =
            hydrate_mq_json_secret(self, connection_id, SALESFORCE_AUTH_REFRESH_TOKEN_KEY, auth, "refreshToken")
                .await?;
        let password_rewrite =
            hydrate_mq_json_secret(self, connection_id, SALESFORCE_AUTH_PASSWORD_KEY, auth, "password").await?;
        Ok(client_secret_rewrite || refresh_token_rewrite || password_rewrite)
    }
}

// Saved SQL

impl Storage {
    pub async fn replace_saved_sql_library(&self, library: &SavedSqlLibrary) -> Result<(), String> {
        let library = library.clone();
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM saved_sql_files", []).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM saved_sql_folders", []).map_err(|e| e.to_string())?;

            for folder in &library.folders {
                tx.execute(
                    "INSERT INTO saved_sql_folders (id, connection_id, parent_folder_id, name, order_index, created_at, updated_at) \
                     VALUES (?, ?, ?, ?, ?, ?, ?)",
                    params![
                        folder.id,
                        folder.connection_id,
                        folder.parent_folder_id,
                        folder.name,
                        folder.order_index,
                        folder.created_at,
                        folder.updated_at
                    ],
                )
                .map_err(|e| e.to_string())?;
            }

            for file in &library.files {
                tx.execute(
                    "INSERT INTO saved_sql_files \
                     (id, connection_id, folder_id, name, database_name, catalog_name, schema_name, sql_text, order_index, open_count, opened_at, created_at, updated_at, is_default_query) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    params![
                        file.id,
                        file.connection_id,
                        file.folder_id,
                        file.name,
                        file.database,
                        file.catalog,
                        file.schema,
                        file.sql,
                        file.order_index,
                        file.open_count,
                        file.opened_at,
                        file.created_at,
                        file.updated_at,
                        file.is_default_query
                    ],
                )
                .map_err(|e| e.to_string())?;
            }

            tx.commit().map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_saved_sql_library(&self) -> Result<SavedSqlLibrary, String> {
        self.with_conn(|conn| {
            let mut folder_stmt = conn
                .prepare(
                    "SELECT id, connection_id, parent_folder_id, name, order_index, created_at, updated_at \
                     FROM saved_sql_folders ORDER BY COALESCE(parent_folder_id, ''), order_index, connection_id, name COLLATE NOCASE",
                )
                .map_err(|e| e.to_string())?;
            let folders = folder_stmt
                .query_map([], |row| {
                    Ok(SavedSqlFolder {
                        id: row.get(0)?,
                        connection_id: row.get(1)?,
                        parent_folder_id: row.get(2)?,
                        name: row.get(3)?,
                        order_index: row.get(4)?,
                        created_at: row.get(5)?,
                        updated_at: row.get(6)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;

            let mut file_stmt = conn
                .prepare(
                    "SELECT id, connection_id, folder_id, name, database_name, catalog_name, schema_name, sql_text, order_index, open_count, opened_at, created_at, updated_at, is_default_query \
                     FROM saved_sql_files ORDER BY COALESCE(folder_id, ''), order_index, connection_id, name COLLATE NOCASE",
                )
                .map_err(|e| e.to_string())?;
            let files = file_stmt
                .query_map([], |row| {
                    Ok(SavedSqlFile {
                        id: row.get(0)?,
                        connection_id: row.get(1)?,
                        folder_id: row.get(2)?,
                        name: row.get(3)?,
                        database: row.get(4)?,
                        catalog: row.get(5)?,
                        schema: row.get(6)?,
                        sql: row.get(7)?,
                        sql_loaded: true,
                        order_index: row.get(8)?,
                        open_count: row.get(9)?,
                        opened_at: row.get(10)?,
                        created_at: row.get(11)?,
                        updated_at: row.get(12)?,
                        is_default_query: row.get(13)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;

            Ok(SavedSqlLibrary { folders, files })
        })
        .await
    }

    pub async fn load_saved_sql_files_for_sync(&self) -> Result<Vec<SavedSqlFile>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, connection_id, folder_id, name, database_name, catalog_name, schema_name, sql_text, order_index, open_count, opened_at, created_at, updated_at, is_default_query \
                     FROM saved_sql_files ORDER BY COALESCE(folder_id, ''), order_index, connection_id, name COLLATE NOCASE",
                )
                .map_err(|e| e.to_string())?;
            let files = stmt
                .query_map([], |row| {
                    Ok(SavedSqlFile {
                        id: row.get(0)?,
                        connection_id: row.get(1)?,
                        folder_id: row.get(2)?,
                        name: row.get(3)?,
                        database: row.get(4)?,
                        catalog: row.get(5)?,
                        schema: row.get(6)?,
                        sql: row.get(7)?,
                        sql_loaded: true,
                        order_index: row.get(8)?,
                        open_count: row.get(9)?,
                        opened_at: row.get(10)?,
                        created_at: row.get(11)?,
                        updated_at: row.get(12)?,
                        is_default_query: row.get(13)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            Ok(files)
        })
        .await
    }

    pub async fn load_saved_sql_library_summary(&self) -> Result<SavedSqlLibrary, String> {
        self.with_conn(|conn| {
            let mut folder_stmt = conn
                .prepare(
                    "SELECT id, connection_id, parent_folder_id, name, order_index, created_at, updated_at \
                     FROM saved_sql_folders ORDER BY COALESCE(parent_folder_id, ''), order_index, connection_id, name COLLATE NOCASE",
                )
                .map_err(|e| e.to_string())?;
            let folders = folder_stmt
                .query_map([], |row| {
                    Ok(SavedSqlFolder {
                        id: row.get(0)?,
                        connection_id: row.get(1)?,
                        parent_folder_id: row.get(2)?,
                        name: row.get(3)?,
                        order_index: row.get(4)?,
                        created_at: row.get(5)?,
                        updated_at: row.get(6)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;

            let mut file_stmt = conn
                .prepare(
                    "SELECT id, connection_id, folder_id, name, database_name, catalog_name, schema_name, order_index, open_count, opened_at, created_at, updated_at, is_default_query \
                     FROM saved_sql_files ORDER BY COALESCE(folder_id, ''), order_index, connection_id, name COLLATE NOCASE",
                )
                .map_err(|e| e.to_string())?;
            let files = file_stmt
                .query_map([], |row| {
                    Ok(SavedSqlFile {
                        id: row.get(0)?,
                        connection_id: row.get(1)?,
                        folder_id: row.get(2)?,
                        name: row.get(3)?,
                        database: row.get(4)?,
                        catalog: row.get(5)?,
                        schema: row.get(6)?,
                        sql: String::new(),
                        sql_loaded: false,
                        order_index: row.get(7)?,
                        open_count: row.get(8)?,
                        opened_at: row.get(9)?,
                        created_at: row.get(10)?,
                        updated_at: row.get(11)?,
                        is_default_query: row.get(12)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;

            Ok(SavedSqlLibrary { folders, files })
        })
        .await
    }

    pub async fn load_saved_sql_file(&self, id: &str) -> Result<Option<SavedSqlFile>, String> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, connection_id, folder_id, name, database_name, catalog_name, schema_name, sql_text, order_index, open_count, opened_at, created_at, updated_at, is_default_query \
                     FROM saved_sql_files WHERE id = ?1",
                )
                .map_err(|e| e.to_string())?;
            match stmt.query_row([id], |row| {
                Ok(SavedSqlFile {
                    id: row.get(0)?,
                    connection_id: row.get(1)?,
                    folder_id: row.get(2)?,
                    name: row.get(3)?,
                    database: row.get(4)?,
                    catalog: row.get(5)?,
                    schema: row.get(6)?,
                    sql: row.get(7)?,
                    sql_loaded: true,
                    order_index: row.get(8)?,
                    open_count: row.get(9)?,
                    opened_at: row.get(10)?,
                    created_at: row.get(11)?,
                    updated_at: row.get(12)?,
                    is_default_query: row.get(13)?,
                })
            }) {
                Ok(file) => Ok(Some(file)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(err) => Err(err.to_string()),
            }
        })
        .await
    }

    pub async fn save_saved_sql_folder(&self, folder: &SavedSqlFolder) -> Result<(), String> {
        let folder = folder.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO saved_sql_folders (id, connection_id, parent_folder_id, name, order_index, created_at, updated_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT(id) DO UPDATE SET \
                 connection_id = excluded.connection_id, \
                 parent_folder_id = excluded.parent_folder_id, \
                 name = excluded.name, \
                 order_index = excluded.order_index, \
                 updated_at = excluded.updated_at",
                params![
                    folder.id,
                    folder.connection_id,
                    folder.parent_folder_id,
                    folder.name,
                    folder.order_index,
                    folder.created_at,
                    folder.updated_at
                ],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn delete_saved_sql_folder(&self, id: &str) -> Result<(), String> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            let mut folder_ids = vec![id.clone()];
            let mut index = 0;
            while index < folder_ids.len() {
                let parent_id = folder_ids[index].clone();
                let mut stmt = tx
                    .prepare("SELECT id FROM saved_sql_folders WHERE parent_folder_id = ?1")
                    .map_err(|e| e.to_string())?;
                let child_ids = stmt
                    .query_map([parent_id.as_str()], |row| row.get::<_, String>(0))
                    .map_err(|e| e.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
                folder_ids.extend(child_ids);
                index += 1;
            }
            for folder_id in folder_ids.iter().rev() {
                tx.execute("DELETE FROM saved_sql_files WHERE folder_id = ?1", [folder_id.as_str()])
                    .map_err(|e| e.to_string())?;
                tx.execute("DELETE FROM saved_sql_folders WHERE id = ?1", [folder_id.as_str()])
                    .map_err(|e| e.to_string())?;
            }
            tx.commit().map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn save_saved_sql_file(&self, file: &SavedSqlFile) -> Result<(), String> {
        let file = file.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO saved_sql_files \
                 (id, connection_id, folder_id, name, database_name, catalog_name, schema_name, sql_text, order_index, open_count, opened_at, created_at, updated_at, is_default_query) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT(id) DO UPDATE SET \
                 connection_id = excluded.connection_id, \
                 folder_id = excluded.folder_id, \
                 name = excluded.name, \
                 database_name = excluded.database_name, \
                 catalog_name = excluded.catalog_name, \
                 schema_name = excluded.schema_name, \
                 sql_text = CASE WHEN ?15 THEN excluded.sql_text ELSE saved_sql_files.sql_text END, \
                 order_index = excluded.order_index, \
                 open_count = excluded.open_count, \
                 opened_at = excluded.opened_at, \
                 updated_at = excluded.updated_at, \
                 is_default_query = excluded.is_default_query",
                params![
                    file.id,
                    file.connection_id,
                    file.folder_id,
                    file.name,
                    file.database,
                    file.catalog,
                    file.schema,
                    file.sql,
                    file.order_index,
                    file.open_count,
                    file.opened_at,
                    file.created_at,
                    file.updated_at,
                    file.is_default_query,
                    file.sql_loaded
                ],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    /// Autosave only the document body: concurrent metadata writes must not be
    /// overwritten, and a deleted default query must never be recreated here.
    pub async fn save_default_query_content(&self, id: &str, sql: &str, updated_at: &str) -> Result<(), String> {
        let (id, sql, updated_at) = (id.to_string(), sql.to_string(), updated_at.to_string());
        self.with_conn(move |conn| {
            let changed = conn
                .execute(
                    "UPDATE saved_sql_files SET sql_text = ?2, updated_at = ?3 WHERE id = ?1 AND is_default_query = 1",
                    params![id, sql, updated_at],
                )
                .map_err(|e| e.to_string())?;
            if changed == 0 {
                return Err("Default query no longer exists".to_string());
            }
            Ok(())
        })
        .await
    }

    pub async fn delete_saved_sql_file(&self, id: &str) -> Result<(), String> {
        let id = id.to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM saved_sql_files WHERE id = ?1", [id]).map(|_| ()).map_err(|e| e.to_string())
        })
        .await
    }
}

// Secrets

impl Storage {
    pub async fn get_secret(&self, connection_id: &str, key: &str) -> Result<Option<String>, String> {
        let connection_id = connection_id.to_string();
        let key = key.to_string();
        let result = self
            .with_conn({
                let connection_id = connection_id.clone();
                let key = key.clone();
                move |conn| {
                    conn.query_row(
                        "SELECT secret, secret_enc FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
                        params![connection_id, key],
                        |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
                    )
                    .optional()
                    .map_err(|e| e.to_string())
                }
            })
            .await?;
        let Some((legacy, encrypted)) = result else {
            return Ok(None);
        };
        if let Some(encrypted) = encrypted.filter(|value| !value.is_empty()) {
            return self.secret_codec(false)?.decrypt(&connection_id, &key, &encrypted).map(Some);
        }
        if !legacy.is_empty() {
            // Read old plaintext rows during migration and opportunistically
            // rewrite them in the new envelope format.
            self.set_secret(&connection_id, &key, &legacy).await?;
            return Ok(Some(legacy));
        }
        Ok(None)
    }

    pub async fn set_secret(&self, connection_id: &str, key: &str, secret: &str) -> Result<(), String> {
        let connection_id = connection_id.to_string();
        let key = key.to_string();
        let secret = secret.to_string();
        let codec = if secret.is_empty() { None } else { Some(self.secret_codec_for_write(true).await?) };
        self.with_conn(move |conn| {
            if secret.is_empty() {
                conn.execute(
                    "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
                    params![connection_id, key],
                ).map_err(|e| e.to_string())?;
                return Ok(());
            }
            let encrypted = codec
                .as_ref()
                .ok_or_else(|| "KEY_PROVIDER_UNAVAILABLE".to_string())?
                .encrypt(&connection_id, &key, &secret)?;
            conn.execute(
                "INSERT OR REPLACE INTO connection_secrets (connection_id, key, secret, secret_enc) VALUES (?, ?, '', ?)",
                params![connection_id, key, encrypted],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn delete_secret(&self, connection_id: &str, key: &str) -> Result<(), String> {
        let connection_id = connection_id.to_string();
        let key = key.to_string();
        self.with_conn(move |conn| {
            conn.execute(
                "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
                params![connection_id, key],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn delete_secret_prefix(&self, connection_id: &str, key_prefix: &str) -> Result<(), String> {
        let connection_id = connection_id.to_string();
        let key_prefix = key_prefix.to_string();
        self.with_conn(move |conn| {
            let like = format!("{key_prefix}%");
            conn.execute(
                "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key LIKE ?2",
                params![connection_id, like],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
        })
        .await
    }
}

// MQ token records

#[cfg(feature = "mq-admin")]
impl Storage {
    pub async fn save_mq_token_record(&self, record: &crate::mq::MqTokenRecord) -> Result<(), String> {
        let record = record.clone();
        self.with_conn(move |conn| {
            let scope_json = record
                .scope
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|e| e.to_string())?;
            let actions_json = serde_json::to_string(&record.actions).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT OR REPLACE INTO mq_token_records \
                 (id, connection_id, subject, algorithm, token_fingerprint, scope_json, actions_json, expires_at, created_at, note) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    record.id,
                    record.connection_id,
                    record.subject,
                    record.algorithm.as_str(),
                    record.token_fingerprint,
                    scope_json,
                    actions_json,
                    record.expires_at,
                    record.created_at,
                    record.note
                ],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_mq_token_records(
        &self,
        connection_id: &str,
        subject: Option<&str>,
    ) -> Result<Vec<crate::mq::MqTokenRecord>, String> {
        let connection_id = connection_id.to_string();
        let subject = subject.map(str::to_string);
        self.with_conn(move |conn| {
            let sql = if subject.is_some() {
                "SELECT id, connection_id, subject, algorithm, token_fingerprint, scope_json, actions_json, expires_at, created_at, note \
                 FROM mq_token_records WHERE connection_id = ?1 AND subject = ?2 ORDER BY created_at DESC"
            } else {
                "SELECT id, connection_id, subject, algorithm, token_fingerprint, scope_json, actions_json, expires_at, created_at, note \
                 FROM mq_token_records WHERE connection_id = ?1 ORDER BY created_at DESC"
            };
            let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
            let rows = if let Some(subject) = subject {
                stmt.query_map(params![connection_id, subject], mq_token_record_from_row)
                    .map_err(|e| e.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?
            } else {
                stmt.query_map(params![connection_id], mq_token_record_from_row)
                    .map_err(|e| e.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?
            };
            Ok(rows)
        })
        .await
    }
}

// Layout

impl Storage {
    pub async fn save_sidebar_layout(&self, layout: &serde_json::Value) -> Result<(), String> {
        let json = serde_json::to_string(layout).map_err(|e| e.to_string())?;
        self.with_conn(move |conn| {
            conn.execute("INSERT OR REPLACE INTO sidebar_layout (id, layout_json) VALUES (1, ?1)", [json])
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_sidebar_layout(&self) -> Result<Option<serde_json::Value>, String> {
        let json: Option<String> = self
            .with_conn(|conn| {
                conn.query_row("SELECT layout_json FROM sidebar_layout WHERE id = 1", [], |row| row.get(0))
                    .optional()
                    .map_err(|e| e.to_string())
            })
            .await?;
        json.map(|value| serde_json::from_str(&value).map_err(|e| e.to_string())).transpose()
    }

    pub async fn save_table_vgroups(&self, scope_key: &str, layout: &serde_json::Value) -> Result<(), String> {
        let scope_key = scope_key.to_string();
        let json = serde_json::to_string(layout).map_err(|e| e.to_string())?;
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO table_vgroups (scope_key, layout_json) VALUES (?1, ?2)",
                params![scope_key, json],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_table_vgroups(&self) -> Result<serde_json::Value, String> {
        self.with_conn(|conn| {
            let mut stmt =
                conn.prepare("SELECT scope_key, layout_json FROM table_vgroups").map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
                .map_err(|e| e.to_string())?;
            let mut layouts = serde_json::Map::new();
            for row in rows {
                let (scope_key, json) = row.map_err(|e| e.to_string())?;
                match serde_json::from_str::<serde_json::Value>(&json) {
                    Ok(layout) => {
                        layouts.insert(scope_key, layout);
                    }
                    Err(e) => warn!("Failed to deserialize table vgroups for scope {scope_key}: {e}"),
                }
            }
            Ok(serde_json::Value::Object(layouts))
        })
        .await
    }

    /// 删除连接时清理其名下全部表分组布局（scope_key 前缀 = `{connectionId}\u{0}`）。
    pub async fn delete_table_vgroups_for_connection(&self, connection_id: &str) -> Result<(), String> {
        // 前缀用 instr 做大小写敏感的字节匹配：LIKE 默认大小写不敏感且把 `%`/`_` 当通配符，
        // 会连带删除 id 仅大小写不同或含通配符的连接行。
        let prefix = format!("{connection_id}\u{0}");
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM table_vgroups WHERE instr(scope_key, ?1) = 1", params![prefix])
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .await
    }
}

// Schema cache

const SCHEMA_CACHE_MAX_TOTAL_BYTES: i64 = 256 * 1024 * 1024;
const SCHEMA_CACHE_MAX_CONNECTION_BYTES: i64 = 64 * 1024 * 1024;
const SCHEMA_CACHE_MAX_ENTRIES: usize = 50_000;
const SCHEMA_CACHE_MAX_AGE_MILLIS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy)]
struct SchemaCachePolicy {
    max_total_bytes: i64,
    max_connection_bytes: i64,
    max_entries: usize,
    max_age_millis: i64,
}

impl Default for SchemaCachePolicy {
    fn default() -> Self {
        Self {
            max_total_bytes: SCHEMA_CACHE_MAX_TOTAL_BYTES,
            max_connection_bytes: SCHEMA_CACHE_MAX_CONNECTION_BYTES,
            max_entries: SCHEMA_CACHE_MAX_ENTRIES,
            max_age_millis: SCHEMA_CACHE_MAX_AGE_MILLIS,
        }
    }
}

fn schema_cache_owner(cache_key: &str) -> &str {
    let mut parts = cache_key.split(':');
    match (parts.next(), parts.next(), parts.next()) {
        (Some("object-ddl" | "object-meta"), Some("v1"), Some(owner)) => owner,
        _ => "",
    }
}

fn delete_oldest_schema_cache_entry(conn: &Connection, owner_id: Option<&str>) -> Result<bool, String> {
    let deleted = match owner_id {
        Some(owner_id) => conn.execute(
            "DELETE FROM schema_cache
             WHERE cache_key = (
                 SELECT cache_key FROM schema_cache WHERE owner_id = ?1
                 ORDER BY last_accessed_at_ms ASC, updated_at_ms ASC, cache_key ASC LIMIT 1
             )",
            [owner_id],
        ),
        None => conn.execute(
            "DELETE FROM schema_cache
             WHERE cache_key = (
                 SELECT cache_key FROM schema_cache
                 ORDER BY last_accessed_at_ms ASC, updated_at_ms ASC, cache_key ASC LIMIT 1
             )",
            [],
        ),
    }
    .map_err(|error| error.to_string())?;
    Ok(deleted > 0)
}

fn prune_schema_cache(conn: &Connection, policy: SchemaCachePolicy, now_ms: i64) -> Result<(), String> {
    let expires_before = now_ms.saturating_sub(policy.max_age_millis.max(0));
    conn.execute("DELETE FROM schema_cache WHERE updated_at_ms = 0 OR updated_at_ms <= ?1", [expires_before])
        .map_err(|error| error.to_string())?;

    loop {
        let over_budget_owner: Option<String> = conn
            .query_row(
                "SELECT owner_id FROM schema_cache
                 GROUP BY owner_id
                 HAVING SUM(byte_size) > ?1
                 ORDER BY SUM(byte_size) DESC, owner_id ASC
                 LIMIT 1",
                [policy.max_connection_bytes.max(0)],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        let Some(owner_id) = over_budget_owner else {
            break;
        };
        if !delete_oldest_schema_cache_entry(conn, Some(&owner_id))? {
            break;
        }
    }

    loop {
        let (entry_count, total_bytes): (i64, i64) = conn
            .query_row("SELECT COUNT(*), COALESCE(SUM(byte_size), 0) FROM schema_cache", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(|error| error.to_string())?;
        if entry_count <= policy.max_entries as i64 && total_bytes <= policy.max_total_bytes.max(0) {
            break;
        }
        if !delete_oldest_schema_cache_entry(conn, None)? {
            break;
        }
    }
    Ok(())
}

impl Storage {
    pub async fn save_schema_cache(&self, cache_key: &str, payload: &serde_json::Value) -> Result<(), String> {
        self.save_schema_cache_with_policy(cache_key, payload, SchemaCachePolicy::default()).await
    }

    async fn save_schema_cache_with_policy(
        &self,
        cache_key: &str,
        payload: &serde_json::Value,
        policy: SchemaCachePolicy,
    ) -> Result<(), String> {
        let cache_key = cache_key.to_string();
        let json = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let byte_size = json.len().min(i64::MAX as usize) as i64;
        let owner_id = schema_cache_owner(&cache_key).to_string();
        let now_ms = unix_timestamp_millis();
        self.with_conn(move |conn| {
            let transaction =
                conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
            transaction
                .execute(
                    "INSERT INTO schema_cache (
                         cache_key, payload_json, updated_at, updated_at_ms, last_accessed_at_ms, byte_size, owner_id
                     ) VALUES (?1, ?2, datetime('now'), ?3, ?3, ?4, ?5)
                     ON CONFLICT(cache_key) DO UPDATE SET
                         payload_json = excluded.payload_json,
                         updated_at = excluded.updated_at,
                         updated_at_ms = excluded.updated_at_ms,
                         last_accessed_at_ms = excluded.last_accessed_at_ms,
                         byte_size = excluded.byte_size,
                         owner_id = excluded.owner_id",
                    params![cache_key, json, now_ms, byte_size, owner_id],
                )
                .map_err(|error| error.to_string())?;
            prune_schema_cache(&transaction, policy, now_ms)?;
            transaction.commit().map_err(|error| error.to_string())
        })
        .await
    }

    pub async fn load_schema_cache(&self, cache_key: &str) -> Result<Option<serde_json::Value>, String> {
        let cache_key = cache_key.to_string();
        let now_ms = unix_timestamp_millis();
        let json: Option<String> = self
            .with_conn(move |conn| {
                let transaction = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|error| error.to_string())?;
                let json = transaction
                    .query_row(
                        "SELECT payload_json FROM schema_cache
                         WHERE cache_key = ?1 AND updated_at_ms > ?2",
                        params![cache_key, now_ms.saturating_sub(SCHEMA_CACHE_MAX_AGE_MILLIS.max(0))],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|error| error.to_string())?;
                if json.is_some() {
                    transaction
                        .execute(
                            "UPDATE schema_cache SET last_accessed_at_ms = ?2 WHERE cache_key = ?1",
                            params![cache_key, now_ms],
                        )
                        .map_err(|error| error.to_string())?;
                }
                transaction.commit().map_err(|error| error.to_string())?;
                Ok(json)
            })
            .await?;
        json.map(|value| serde_json::from_str(&value).map_err(|e| e.to_string())).transpose()
    }

    pub async fn delete_schema_cache_prefix(&self, prefix: &str) -> Result<(), String> {
        let prefix = prefix.to_string();
        let prefix_len = prefix.len() as i64;
        self.with_conn(move |conn| {
            conn.execute(
                "DELETE FROM schema_cache WHERE cache_key = ?1 OR substr(cache_key, 1, ?2) = ?3",
                params![prefix.clone(), prefix_len, prefix],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    // State persistence store (CAS-aware key-value store for state machines)

    pub async fn save_state(&self, key: &str, value: &[u8], content_type: &str) -> Result<(), String> {
        let key = key.to_string();
        let value = value.to_vec();
        let content_type = content_type.to_string();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO state_store (key, value, content_type, version, payload) \
                 VALUES (?1, ?2, ?3, 1, x'') \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, content_type = excluded.content_type, \
                 version = version + 1, payload = excluded.payload",
                params![key, value, content_type],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_state(&self, key: &str) -> Result<Option<(Vec<u8>, String)>, String> {
        let key = key.to_string();
        self.with_conn(move |conn| {
            let mut stmt = conn
                .prepare("SELECT value, content_type FROM state_store WHERE key = ?1")
                .map_err(|e| e.to_string())?;
            let result: Option<(Vec<u8>, String)> = stmt
                .query_row(params![key], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()
                .map_err(|e| e.to_string())?;
            Ok(result)
        })
        .await
    }

    pub async fn delete_state(&self, key: &str) -> Result<(), String> {
        let key = key.to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM state_store WHERE key = ?1", params![key]).map(|_| ()).map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn state_exists(&self, key: &str) -> Result<bool, String> {
        let key = key.to_string();
        self.with_conn(move |conn| {
            let exists: bool = conn
                .query_row("SELECT EXISTS(SELECT 1 FROM state_store WHERE key = ?1)", params![key], |row| row.get(0))
                .map_err(|e| e.to_string())?;
            Ok(exists)
        })
        .await
    }

    pub async fn get_state_version(&self, key: &str) -> Result<Option<u64>, String> {
        let key = key.to_string();
        self.with_conn(move |conn| {
            conn.prepare("SELECT version FROM state_store WHERE key = ?1")
                .and_then(|mut stmt| stmt.query_row(params![key], |row| row.get(0)).optional())
                .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn compare_and_swap_state(
        &self,
        key: &str,
        expected_version: Option<u64>,
        new_value: &[u8],
        content_type: &str,
    ) -> Result<bool, String> {
        let key = key.to_string();
        let new_value = new_value.to_vec();
        let content_type = content_type.to_string();
        self.with_conn(move |conn| {
            let current: Option<u64> = conn
                .prepare("SELECT version FROM state_store WHERE key = ?1")
                .and_then(|mut stmt| stmt.query_row(params![&key], |row| row.get(0)).optional())
                .map_err(|e| e.to_string())?;

            match (current, expected_version) {
                (None, None) => {
                    conn.execute(
                        "INSERT INTO state_store (key, value, content_type, version, payload) VALUES (?1, ?2, ?3, 1, x'')",
                        params![key, new_value, content_type],
                    )
                    .map(|_| true)
                    .map_err(|e| e.to_string())
                }
                (Some(v), Some(expected)) if v == expected => {
                    conn.execute(
                        "UPDATE state_store SET value = ?1, content_type = ?2, version = version + 1 WHERE key = ?3 AND version = ?4",
                        params![new_value, content_type, key, expected],
                    )
                    .map(|rows| rows > 0)
                    .map_err(|e| e.to_string())
                }
                _ => Ok(false),
            }
        })
        .await
    }
}

// Tab runtime cache

impl Storage {
    pub async fn save_tab_runtime_cache(
        &self,
        key: &str,
        payload: Vec<u8>,
        row_count: i64,
        column_count: i64,
        owner_id: Option<String>,
    ) -> Result<(), String> {
        let key = key.to_string();
        let byte_size = payload.len() as i64;
        let now = unix_timestamp_millis();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO tab_runtime_cache \
                 (cache_key, payload, row_count, column_count, byte_size, updated_at, created_at, last_accessed_at, owner_id) \
                 VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'), ?6, ?6, ?7) \
                 ON CONFLICT(cache_key) DO UPDATE SET \
                 payload = excluded.payload, row_count = excluded.row_count, column_count = excluded.column_count, \
                 byte_size = excluded.byte_size, updated_at = excluded.updated_at, \
                 last_accessed_at = excluded.last_accessed_at, owner_id = excluded.owner_id",
                params![key, payload, row_count, column_count, byte_size, now, owner_id],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn load_tab_runtime_cache(&self, key: &str) -> Result<Option<TabRuntimeCacheEntry>, String> {
        let key = key.to_string();
        let now = unix_timestamp_millis();
        self.with_conn(move |conn| {
            let entry = conn
                .query_row(
                "SELECT cache_key, payload, row_count, column_count, byte_size, updated_at, created_at, last_accessed_at, owner_id \
                 FROM tab_runtime_cache WHERE cache_key = ?1",
                [&key],
                |row| {
                    Ok(TabRuntimeCacheEntry {
                        key: row.get(0)?,
                        payload: row.get(1)?,
                        row_count: row.get(2)?,
                        column_count: row.get(3)?,
                        byte_size: row.get(4)?,
                        updated_at: row.get(5)?,
                        created_at: row.get(6)?,
                        last_accessed_at: now,
                        owner_id: row.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
            if entry.is_some() {
                conn.execute(
                    "UPDATE tab_runtime_cache SET last_accessed_at = ?2 WHERE cache_key = ?1",
                    params![key, now],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(entry)
        })
        .await
    }

    pub async fn list_tab_runtime_cache_metadata(&self) -> Result<Vec<TabRuntimeCacheMetadata>, String> {
        self.with_conn(move |conn| {
            let mut statement = conn
                .prepare(
                    "SELECT cache_key, row_count, column_count, byte_size, updated_at, created_at, last_accessed_at, owner_id \
                     FROM tab_runtime_cache ORDER BY last_accessed_at ASC, cache_key ASC",
                )
                .map_err(|e| e.to_string())?;
            let metadata = statement
                .query_map([], |row| {
                    Ok(TabRuntimeCacheMetadata {
                        key: row.get(0)?,
                        row_count: row.get(1)?,
                        column_count: row.get(2)?,
                        byte_size: row.get(3)?,
                        updated_at: row.get(4)?,
                        created_at: row.get(5)?,
                        last_accessed_at: row.get(6)?,
                        owner_id: row.get(7)?,
                    })
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            Ok(metadata)
        })
        .await
    }

    pub async fn prune_tab_runtime_cache(
        &self,
        live_keys: Vec<String>,
        max_bytes: i64,
        orphan_grace_ms: i64,
        max_age_ms: Option<i64>,
    ) -> Result<TabRuntimeCachePruneResult, String> {
        let now = unix_timestamp_millis();
        self.with_conn(move |conn| {
            let live_keys: HashSet<String> = live_keys.into_iter().collect();
            let mut statement = conn
                .prepare(
                    "SELECT cache_key, byte_size, created_at, last_accessed_at \
                     FROM tab_runtime_cache ORDER BY last_accessed_at ASC, cache_key ASC",
                )
                .map_err(|e| e.to_string())?;
            let entries = statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?, row.get::<_, i64>(3)?))
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            drop(statement);

            let mut total_bytes = entries.iter().map(|(_, bytes, _, _)| *bytes).sum::<i64>();
            let mut deleted = HashSet::new();
            let mut orphan_deletions = 0usize;
            for (key, bytes, created_at, last_accessed_at) in &entries {
                if live_keys.contains(key) {
                    continue;
                }
                let orphan_expired = now.saturating_sub(*created_at) >= orphan_grace_ms.max(0);
                let age_expired =
                    max_age_ms.is_some_and(|max_age| now.saturating_sub(*last_accessed_at) >= max_age.max(0));
                if orphan_expired || age_expired {
                    deleted.insert(key.clone());
                    total_bytes = total_bytes.saturating_sub(*bytes);
                    if orphan_expired {
                        orphan_deletions += 1;
                    }
                }
            }

            for (key, bytes, _, _) in &entries {
                if total_bytes <= max_bytes.max(0) {
                    break;
                }
                if live_keys.contains(key) || deleted.contains(key) {
                    continue;
                }
                deleted.insert(key.clone());
                total_bytes = total_bytes.saturating_sub(*bytes);
            }

            let deleted_bytes =
                entries.iter().filter(|(key, _, _, _)| deleted.contains(key)).map(|(_, bytes, _, _)| *bytes).sum();
            let transaction =
                conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            for key in &deleted {
                transaction
                    .execute("DELETE FROM tab_runtime_cache WHERE cache_key = ?1", [key])
                    .map_err(|e| e.to_string())?;
            }
            transaction.commit().map_err(|e| e.to_string())?;
            Ok(TabRuntimeCachePruneResult {
                deleted_entries: deleted.len(),
                deleted_bytes,
                orphan_deletions,
                remaining_entries: entries.len().saturating_sub(deleted.len()),
                remaining_bytes: total_bytes,
            })
        })
        .await
    }

    pub async fn delete_tab_runtime_cache_owner(&self, owner_id: &str) -> Result<usize, String> {
        let owner_id = owner_id.to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM tab_runtime_cache WHERE owner_id = ?1", [owner_id]).map_err(|e| e.to_string())
        })
        .await
    }

    pub async fn delete_tab_runtime_cache(&self, key: &str) -> Result<(), String> {
        let key = key.to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM tab_runtime_cache WHERE cache_key = ?1", [key])
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .await
    }
}

// JSON migration

impl Storage {
    pub async fn migrate_from_json(&self, data_dir: &Path) -> Result<(), String> {
        self.migrate_from_json_with_finalize(data_dir, true).await
    }

    async fn migrate_from_json_staged(&self, data_dir: &Path) -> Result<(), String> {
        self.migrate_from_json_with_finalize(data_dir, false).await
    }

    async fn migrate_from_json_with_finalize(&self, data_dir: &Path, finalize: bool) -> Result<(), String> {
        self.migrate_connections_json(data_dir, finalize).await?;
        self.migrate_secrets_json(data_dir, finalize).await?;
        self.migrate_history_json(data_dir, finalize).await?;
        self.migrate_ai_config_json(data_dir, finalize).await?;
        self.migrate_ai_conversations_json(data_dir, finalize).await?;
        self.migrate_sidebar_layout_json(data_dir, finalize).await?;
        Ok(())
    }

    async fn migrate_connections_json(&self, data_dir: &Path, finalize: bool) -> Result<(), String> {
        let path = data_dir.join("connections.json");
        if tokio::fs::metadata(&path).await.is_err() {
            return Ok(());
        }
        let json = tokio::fs::read_to_string(&path).await.map_err(|e| e.to_string())?;
        let configs: Vec<ConnectionConfig> = serde_json::from_str(&json)
            .map_err(|error| format!("Failed to parse legacy connections.json; original file was kept: {error}"))?;
        // Route legacy hydrated configs through the same sanitized/encrypted
        // persistence path as normal saves.  Inserting the old JSON directly
        // would briefly reintroduce plaintext credentials into dbx.db.
        let codec = self.secret_codec_for_write(true).await?;
        self.with_conn(move |conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
            for config in &configs {
                let exists: bool = tx
                    .query_row("SELECT EXISTS(SELECT 1 FROM connections WHERE id = ?1)", [&config.id], |row| row.get(0))
                    .map_err(|e| e.to_string())?;
                if !exists {
                    persist_connection_in_tx(&tx, &codec, config)?;
                }
            }
            tx.commit().map_err(|e| e.to_string())
        })
        .await?;
        if finalize {
            tokio::fs::rename(&path, data_dir.join("connections.json.bak")).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    async fn migrate_secrets_json(&self, data_dir: &Path, finalize: bool) -> Result<(), String> {
        let path = data_dir.join("secrets.json");
        if tokio::fs::metadata(&path).await.is_err() {
            return Ok(());
        }
        let json = tokio::fs::read_to_string(&path).await.map_err(|e| e.to_string())?;
        let secrets: HashMap<String, String> = serde_json::from_str(&json)
            .map_err(|error| format!("Failed to parse legacy secrets.json; original file was kept: {error}"))?;
        for (key, secret) in &secrets {
            let parts: Vec<&str> = key.splitn(3, ':').collect();
            if parts.len() == 3 && parts[0] == "connection" {
                let connection_id = parts[1].to_string();
                let field = parts[2].to_string();
                let secret = secret.clone();
                // Legacy JSON files contain plaintext values.  Route them
                // through the same encrypted writer used by normal saves;
                // never copy the old value directly into SQLite.
                if self.get_secret(&connection_id, &field).await?.is_none() {
                    self.set_secret(&connection_id, &field, &secret).await?;
                }
            }
        }
        if finalize {
            tokio::fs::rename(&path, data_dir.join("secrets.json.bak")).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    async fn migrate_history_json(&self, data_dir: &Path, finalize: bool) -> Result<(), String> {
        let path = data_dir.join("query_history.json");
        if tokio::fs::metadata(&path).await.is_err() {
            return Ok(());
        }
        let json = tokio::fs::read_to_string(&path).await.map_err(|e| e.to_string())?;
        let entries: Vec<HistoryEntry> = serde_json::from_str(&json)
            .map_err(|error| format!("Failed to parse legacy query_history.json; original file was kept: {error}"))?;
        for entry in &entries {
            self.save_history_entry(entry).await?;
        }
        if finalize {
            tokio::fs::rename(&path, data_dir.join("query_history.json.bak")).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    async fn migrate_ai_config_json(&self, _data_dir: &Path, _finalize: bool) -> Result<(), String> {
        Ok(())
    }

    async fn migrate_ai_conversations_json(&self, _data_dir: &Path, _finalize: bool) -> Result<(), String> {
        Ok(())
    }

    async fn migrate_sidebar_layout_json(&self, data_dir: &Path, finalize: bool) -> Result<(), String> {
        let path = data_dir.join("sidebar_layout.json");
        if tokio::fs::metadata(&path).await.is_err() {
            return Ok(());
        }
        let json = tokio::fs::read_to_string(&path).await.map_err(|e| e.to_string())?;
        serde_json::from_str::<serde_json::Value>(&json)
            .map_err(|error| format!("Failed to parse legacy sidebar_layout.json; original file was kept: {error}"))?;
        let count: i64 = self
            .with_conn(|conn| {
                conn.query_row("SELECT COUNT(*) FROM sidebar_layout", [], |row| row.get(0)).map_err(|e| e.to_string())
            })
            .await?;
        if count == 0 {
            self.with_conn(move |conn| {
                conn.execute("INSERT OR IGNORE INTO sidebar_layout (id, layout_json) VALUES (1, ?1)", [json])
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })
            .await?;
        }
        if finalize {
            tokio::fs::rename(&path, data_dir.join("sidebar_layout.json.bak")).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

fn persist_secret_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    connection_id: &str,
    key: &str,
    secret: &str,
) -> Result<(), String> {
    if secret.is_empty() {
        tx.execute("DELETE FROM connection_secrets WHERE connection_id = ?1 AND key = ?2", params![connection_id, key])
            .map_err(|e| e.to_string())?;
    } else {
        let encrypted = codec.encrypt(connection_id, key, secret)?;
        tx.execute(
            "INSERT OR REPLACE INTO connection_secrets (connection_id, key, secret, secret_enc) VALUES (?, ?, '', ?)",
            params![connection_id, key, encrypted],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn apply_sync_connections_in_tx(
    tx: &Transaction<'_>,
    codec: &SecretCodec,
    configs: &[ConnectionConfig],
    merge_existing: bool,
) -> Result<(), String> {
    let mut retained_ids = if merge_existing {
        Vec::new()
    } else {
        let replacement_ids = configs.iter().map(|config| config.id.clone()).collect::<HashSet<_>>();
        preserve_unreadable_connections_for_replacement(tx, &replacement_ids)?
    };
    for config in configs {
        let config = config.canonicalized();
        if is_rocketmq_connection(&config)
            && (!config.save_password
                || mq_auth_object(config.external_config.as_ref()).and_then(mq_auth_kind) == Some("none"))
        {
            delete_secret_prefix_in_tx(tx, &config.id, MQ_AUTH_SECRET_PREFIX)?;
        }
        if !config.save_password && !merge_existing {
            persist_secret_in_tx(tx, codec, &config.id, "password", "")?;
            delete_secret_prefix_in_tx(tx, &config.id, NACOS_AUTH_SECRET_PREFIX)?;
        }
        if let Some(url_params) = &config.url_params {
            if !connection_secret_in_tx_exists(tx, &config.id, URL_PARAMS_SECRET_KEY)? {
                persist_secret_in_tx(tx, codec, &config.id, URL_PARAMS_SECRET_KEY, url_params)?;
            }
        }
        let sanitized = sanitized_connection_config(&config);
        let json = serde_json::to_string(&sanitized).map_err(|e| e.to_string())?;
        tx.execute("INSERT OR REPLACE INTO connections (id, config_json) VALUES (?1, ?2)", params![config.id, json])
            .map_err(|e| e.to_string())?;
    }
    retained_ids.extend(configs.iter().map(|config| config.id.clone()));
    if merge_existing {
        Ok(())
    } else {
        delete_unreferenced_connection_secrets_in_tx(tx, &retained_ids)
    }
}

fn clear_sync_connection_secrets_in_tx(
    tx: &Transaction<'_>,
    connection_ids: &[String],
    preserve_connection_strings: &[String],
    preserve_plugin_secrets: bool,
) -> Result<(), String> {
    let preserve_connection_strings = preserve_connection_strings.iter().map(String::as_str).collect::<HashSet<_>>();
    for connection_id in connection_ids {
        let preserve_connection_string = preserve_connection_strings.contains(connection_id.as_str());
        if preserve_plugin_secrets && preserve_connection_string {
            tx.execute(
                "DELETE FROM connection_secrets
                 WHERE connection_id = ?1
                   AND key NOT LIKE 'plugin_connection.%'
                   AND key <> 'connection_string'",
                [connection_id],
            )
            .map_err(|e| e.to_string())?;
        } else if preserve_plugin_secrets {
            tx.execute(
                "DELETE FROM connection_secrets
                 WHERE connection_id = ?1
                   AND key NOT LIKE 'plugin_connection.%'",
                [connection_id],
            )
            .map_err(|e| e.to_string())?;
        } else if preserve_connection_string {
            tx.execute(
                "DELETE FROM connection_secrets WHERE connection_id = ?1 AND key <> 'connection_string'",
                [connection_id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            tx.execute("DELETE FROM connection_secrets WHERE connection_id = ?1", [connection_id])
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn apply_sync_tunnel_profiles_in_tx(
    tx: &Transaction<'_>,
    codec: &SecretCodec,
    profiles: &[TransportLayerConfig],
    secret_profiles: Option<&[TransportLayerConfig]>,
    merge_existing: bool,
) -> Result<(), String> {
    let mut existing = HashMap::<String, TransportLayerConfig>::new();
    let mut statement = tx.prepare("SELECT id, config_json FROM tunnel_profiles").map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    for row in rows {
        let (id, json) = row.map_err(|e| e.to_string())?;
        let mut profile: TransportLayerConfig = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let namespace = format!("{TUNNEL_SECRET_NAMESPACE_PREFIX}{id}");
        if let Some(blob) = get_secret_in_tx(tx, codec, &namespace, CONFIG_SECRET_BLOB_KEY)? {
            let stored: TransportLayerConfig = serde_json::from_str(&blob).map_err(|e| e.to_string())?;
            merge_missing_tunnel_profile_secrets(&mut profile, &stored);
        }
        existing.insert(id, profile);
    }
    drop(statement);

    let mut full_by_id = HashMap::new();
    if let Some(secret_profiles) = secret_profiles {
        for profile in secret_profiles {
            full_by_id.insert(profile.id().to_string(), profile.clone());
        }
    }
    let mut effective = Vec::with_capacity(profiles.len());
    for profile in profiles {
        let (mut profile, has_synced_secrets) = match full_by_id.remove(profile.id()) {
            Some(profile) => (profile, true),
            None => (profile.clone(), false),
        };
        if let Some(previous) = existing.get(profile.id()) {
            preserve_tunnel_profile_local_paths(&mut profile, previous);
        }
        if !has_synced_secrets {
            if let Some(previous) = existing.get(profile.id()) {
                merge_missing_tunnel_profile_secrets(&mut profile, previous);
            }
        }
        effective.push(profile);
    }

    if !merge_existing {
        tx.execute("DELETE FROM tunnel_profiles", []).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM connection_secrets WHERE connection_id LIKE 'tunnel_profile.%'", [])
            .map_err(|e| e.to_string())?;
    }
    for profile in effective {
        if merge_existing {
            tx.execute(
                "DELETE FROM connection_secrets WHERE connection_id = ?1",
                [format!("{TUNNEL_SECRET_NAMESPACE_PREFIX}{}", profile.id())],
            )
            .map_err(|e| e.to_string())?;
        }
        let mut sanitized = profile.clone();
        sanitized.scrub_secrets();
        let json = serde_json::to_string(&sanitized).map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO tunnel_profiles (id, config_json) VALUES (?1, ?2) \
             ON CONFLICT(id) DO UPDATE SET config_json = excluded.config_json",
            params![profile.id(), json],
        )
        .map_err(|e| e.to_string())?;
        if sanitized != profile {
            persist_secret_in_tx(
                tx,
                codec,
                &format!("{TUNNEL_SECRET_NAMESPACE_PREFIX}{}", profile.id()),
                CONFIG_SECRET_BLOB_KEY,
                &serde_json::to_string(&profile).map_err(|e| e.to_string())?,
            )?;
        }
    }
    Ok(())
}

fn preserve_tunnel_profile_local_paths(remote: &mut TransportLayerConfig, local: &TransportLayerConfig) {
    if let (TransportLayerConfig::Ssh(remote), TransportLayerConfig::Ssh(local)) = (remote, local) {
        if remote.key_path.is_empty() {
            remote.key_path.clone_from(&local.key_path);
        }
        if remote.ssh_agent_sock_path.is_empty() {
            remote.ssh_agent_sock_path.clone_from(&local.ssh_agent_sock_path);
        }
    }
}

fn update_app_settings_key_in_tx(tx: &Transaction<'_>, key: &str, value: serde_json::Value) -> Result<(), String> {
    let current: Option<String> = tx
        .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let mut settings = current
        .map(|json| {
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json).map_err(|e| e.to_string())
        })
        .transpose()?
        .unwrap_or_default();
    settings.insert(key.to_string(), value);
    tx.execute(
        "INSERT OR REPLACE INTO app_settings (id, settings_json) VALUES (1, ?1)",
        [serde_json::Value::Object(settings).to_string()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn merge_json_object_fields(
    local: serde_json::Value,
    remote: serde_json::Value,
    selected_keys: Option<&[String]>,
) -> serde_json::Value {
    let Some(remote) = remote.as_object() else { return remote };
    let mut merged = local.as_object().cloned().unwrap_or_default();
    for (key, value) in remote {
        if selected_keys.is_some_and(|keys| !keys.iter().any(|selected| selected == key)) {
            continue;
        }
        merged.insert(key.clone(), value.clone());
    }
    serde_json::Value::Object(merged)
}

fn is_app_theme_mode(mode: &str) -> bool {
    matches!(mode, "light" | "dark" | "system" | "soft-light" | "soft-dark" | "soft-system")
}

fn apply_desktop_settings_in_tx(
    tx: &Transaction<'_>,
    settings: &DesktopSettings,
    selected_keys: Option<&[String]>,
) -> Result<(), String> {
    let mut values = serde_json::Map::new();
    values.insert(
        "linux_floating_frame_enabled".to_string(),
        serde_json::Value::Bool(settings.linux_floating_frame_enabled),
    );
    values.insert("show_tray_icon".to_string(), serde_json::Value::Bool(settings.show_tray_icon));
    values.insert("icon_theme".to_string(), serde_json::to_value(settings.icon_theme).map_err(|e| e.to_string())?);
    values.insert("quit_on_close".to_string(), serde_json::Value::Bool(settings.quit_on_close));
    values.insert("close_action_prompted".to_string(), serde_json::Value::Bool(settings.close_action_prompted));
    values.insert("debug_logging_enabled".to_string(), serde_json::Value::Bool(settings.debug_logging_enabled));
    values.insert(
        "metadata_cache_max_memory_mb".to_string(),
        serde_json::Value::Number(serde_json::Number::from(normalize_metadata_cache_max_memory_mb(
            settings.metadata_cache_max_memory_mb,
        ))),
    );
    values.insert(
        "duckdb_worker_process_isolation".to_string(),
        serde_json::Value::Bool(settings.duckdb_worker_process_isolation),
    );
    values.insert(
        "duckdb_worker_max_processes".to_string(),
        serde_json::Value::Number(serde_json::Number::from(normalize_duckdb_worker_max_processes(
            settings.duckdb_worker_max_processes,
        ))),
    );
    values.insert(
        "sidebar_table_page_size".to_string(),
        serde_json::Value::Number(serde_json::Number::from(settings.sidebar_table_page_size)),
    );
    let optional_dirs = [
        ("saved_sql_sync_dir", settings.saved_sql_sync_dir.as_ref()),
        ("driver_store_dir", settings.driver_store_dir.as_ref()),
        ("plugin_store_dir", settings.plugin_store_dir.as_ref()),
        ("agent_store_dir", settings.agent_store_dir.as_ref()),
    ];
    for (key, value) in optional_dirs {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            values.insert(key.to_string(), serde_json::Value::String(value.clone()));
        } else {
            values.insert(key.to_string(), serde_json::Value::Null);
        }
    }
    let current: Option<String> = tx
        .query_row("SELECT settings_json FROM app_settings WHERE id = 1", [], |row| row.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    let mut merged = current
        .map(|json| {
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json).map_err(|e| e.to_string())
        })
        .transpose()?
        .unwrap_or_default();
    for (key, value) in values {
        if selected_keys.is_some_and(|keys| !keys.iter().any(|selected| selected == &key)) {
            continue;
        }
        merged.insert(key, value);
    }
    let theme = settings.app_theme_mode.as_deref().filter(|mode| is_app_theme_mode(mode));
    if let Some(theme) =
        theme.filter(|_| selected_keys.is_none_or(|keys| keys.iter().any(|key| key == "app_theme_mode")))
    {
        let previous = merged.remove(APP_APPEARANCE_SETTINGS_KEY).unwrap_or_default();
        let appearance = merge_json_object_fields(previous, serde_json::json!({"themeMode": theme}), None);
        merged.insert(APP_APPEARANCE_SETTINGS_KEY.to_string(), appearance);
    }
    tx.execute(
        "INSERT OR REPLACE INTO app_settings (id, settings_json) VALUES (1, ?1)",
        [serde_json::Value::Object(merged).to_string()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

fn apply_saved_sql_in_tx(tx: &Transaction<'_>, library: &SavedSqlLibrary, merge_existing: bool) -> Result<(), String> {
    let mut folder_ids = HashSet::with_capacity(library.folders.len());
    for folder in &library.folders {
        if !folder_ids.insert(folder.id.as_str()) {
            return Err(format!("duplicate saved SQL folder id: {}", folder.id));
        }
    }
    let mut file_ids = HashSet::with_capacity(library.files.len());
    for file in &library.files {
        if !file_ids.insert(file.id.as_str()) {
            return Err(format!("duplicate saved SQL file id: {}", file.id));
        }
    }

    if !merge_existing {
        tx.execute("DELETE FROM saved_sql_files", []).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM saved_sql_folders", []).map_err(|e| e.to_string())?;
    }
    for folder in &library.folders {
        tx.execute(
            "INSERT OR REPLACE INTO saved_sql_folders (id, connection_id, parent_folder_id, name, order_index, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![folder.id, folder.connection_id, folder.parent_folder_id, folder.name, folder.order_index, folder.created_at, folder.updated_at],
        )
        .map_err(|e| e.to_string())?;
    }
    for file in &library.files {
        tx.execute(
            "INSERT INTO saved_sql_files (id, connection_id, folder_id, name, database_name, catalog_name, schema_name, sql_text, order_index, open_count, opened_at, created_at, updated_at, is_default_query) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO UPDATE SET connection_id=excluded.connection_id, folder_id=excluded.folder_id, name=excluded.name, database_name=excluded.database_name, catalog_name=excluded.catalog_name, schema_name=excluded.schema_name, sql_text=excluded.sql_text, order_index=excluded.order_index, open_count=excluded.open_count, opened_at=excluded.opened_at, created_at=excluded.created_at, updated_at=excluded.updated_at, is_default_query=excluded.is_default_query",
            params![file.id, file.connection_id, file.folder_id, file.name, file.database, file.catalog, file.schema, file.sql, file.order_index, file.open_count, file.opened_at, file.created_at, file.updated_at, file.is_default_query],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn persist_mq_auth_secrets_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    config: &ConnectionConfig,
) -> Result<(), String> {
    if is_rocketmq_connection(config) && !config.save_password {
        return delete_secret_prefix_in_tx(tx, &config.id, MQ_AUTH_SECRET_PREFIX);
    }
    if config.db_type != DatabaseType::MessageQueue {
        delete_secret_prefix_in_tx(tx, &config.id, MQ_AUTH_SECRET_PREFIX)?;
        return Ok(());
    }

    let Some(auth) = mq_auth_object(config.external_config.as_ref()) else {
        delete_secret_prefix_in_tx(tx, &config.id, MQ_AUTH_SECRET_PREFIX)?;
        return Ok(());
    };

    match mq_auth_kind(auth) {
        Some("none") => delete_secret_prefix_in_tx(tx, &config.id, MQ_AUTH_SECRET_PREFIX)?,
        Some("token") => replace_mq_auth_secret_in_tx(tx, codec, &config.id, MQ_AUTH_TOKEN_KEY, auth, "token")?,
        Some("basic") => replace_mq_auth_secret_in_tx(tx, codec, &config.id, MQ_AUTH_PASSWORD_KEY, auth, "password")?,
        Some(kind) if is_api_key_auth_kind(kind) => {
            replace_mq_auth_secret_in_tx(tx, codec, &config.id, MQ_AUTH_API_KEY_VALUE_KEY, auth, "value")?
        }
        Some("oauth2") => {
            replace_mq_auth_secret_in_tx(tx, codec, &config.id, MQ_AUTH_CLIENT_SECRET_KEY, auth, "clientSecret")?
        }
        _ => delete_secret_prefix_in_tx(tx, &config.id, MQ_AUTH_SECRET_PREFIX)?,
    }

    Ok(())
}

fn persist_mqtt_auth_secrets_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    config: &ConnectionConfig,
) -> Result<(), String> {
    if config.db_type != DatabaseType::Mqtt {
        delete_secret_prefix_in_tx(tx, &config.id, MQTT_AUTH_SECRET_PREFIX)?;
        return Ok(());
    }
    let Some(auth) = config.external_config.as_ref().and_then(|external| external.get("auth")) else {
        delete_secret_prefix_in_tx(tx, &config.id, MQTT_AUTH_SECRET_PREFIX)?;
        return Ok(());
    };
    let Some(auth) = auth.as_object() else {
        delete_secret_prefix_in_tx(tx, &config.id, MQTT_AUTH_SECRET_PREFIX)?;
        return Ok(());
    };
    if !mqtt_auth_kind_carries_password(auth) {
        delete_secret_prefix_in_tx(tx, &config.id, MQTT_AUTH_SECRET_PREFIX)?;
        return Ok(());
    }
    let current = auth.get("password").and_then(serde_json::Value::as_str).filter(|secret| !secret.is_empty());
    let existing =
        if current.is_none() { get_secret_in_tx(tx, codec, &config.id, MQTT_AUTH_PASSWORD_KEY)? } else { None };
    delete_secret_prefix_in_tx(tx, &config.id, MQTT_AUTH_SECRET_PREFIX)?;
    if let Some(secret) = current.or(existing.as_deref()) {
        persist_secret_in_tx(tx, codec, &config.id, MQTT_AUTH_PASSWORD_KEY, secret)?;
    }
    Ok(())
}

fn replace_mq_auth_secret_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    connection_id: &str,
    key: &str,
    auth: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<(), String> {
    let current = auth.get(field).and_then(serde_json::Value::as_str).filter(|secret| !secret.is_empty());
    let existing = if current.is_none() { get_secret_in_tx(tx, codec, connection_id, key)? } else { None };
    delete_secret_prefix_in_tx(tx, connection_id, MQ_AUTH_SECRET_PREFIX)?;
    match current {
        Some(secret) => persist_secret_in_tx(tx, codec, connection_id, key, secret),
        None => match existing {
            Some(secret) => persist_secret_in_tx(tx, codec, connection_id, key, &secret),
            None => Ok(()),
        },
    }
}

fn get_secret_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    connection_id: &str,
    key: &str,
) -> Result<Option<String>, String> {
    let row = tx
        .query_row(
            "SELECT secret, secret_enc FROM connection_secrets WHERE connection_id = ?1 AND key = ?2",
            params![connection_id, key],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((legacy, encrypted)) = row else {
        return Ok(None);
    };
    if let Some(encrypted) = encrypted.filter(|value| !value.is_empty()) {
        return codec.decrypt(connection_id, key, &encrypted).map(Some);
    }
    Ok((!legacy.is_empty()).then_some(legacy))
}

fn persist_mq_token_signing_secret_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    config: &ConnectionConfig,
) -> Result<(), String> {
    if config.db_type != DatabaseType::MessageQueue {
        delete_secret_prefix_in_tx(tx, &config.id, MQ_TOKEN_SIGNING_SECRET_PREFIX)?;
        return Ok(());
    }

    let Some(signing) = mq_token_signing_object(config.external_config.as_ref()) else {
        delete_secret_prefix_in_tx(tx, &config.id, MQ_TOKEN_SIGNING_SECRET_PREFIX)?;
        return Ok(());
    };

    persist_json_secret_if_present_in_tx(tx, codec, &config.id, MQ_TOKEN_SIGNING_KEY, signing, "key")
}

fn persist_nacos_auth_secrets_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    config: &ConnectionConfig,
) -> Result<(), String> {
    if config.db_type != DatabaseType::Nacos || !config.save_password {
        delete_secret_prefix_in_tx(tx, &config.id, NACOS_AUTH_SECRET_PREFIX)?;
        return Ok(());
    }

    let primary_auth = nacos_auth_object(config.external_config.as_ref())
        .filter(|auth| auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword"));
    let primary = primary_auth
        .and_then(|auth| auth.get("password").and_then(serde_json::Value::as_str))
        .filter(|secret| !secret.is_empty());
    let console_auth = nacos_console_auth_object(config.external_config.as_ref())
        .filter(|auth| auth.get("kind").and_then(serde_json::Value::as_str) == Some("usernamePassword"));
    let console = console_auth
        .and_then(|auth| auth.get("password").and_then(serde_json::Value::as_str))
        .filter(|secret| !secret.is_empty());
    let existing_primary = if primary.is_none() && primary_auth.is_some() {
        get_secret_in_tx(tx, codec, &config.id, NACOS_AUTH_PASSWORD_KEY)?
    } else {
        None
    };
    let existing_console = if console.is_none() && console_auth.is_some() {
        get_secret_in_tx(tx, codec, &config.id, NACOS_RNACOS_CONSOLE_PASSWORD_KEY)?
    } else {
        None
    };
    delete_secret_prefix_in_tx(tx, &config.id, NACOS_AUTH_SECRET_PREFIX)?;
    if let Some(secret) = primary.or(existing_primary.as_deref()) {
        persist_secret_in_tx(tx, codec, &config.id, NACOS_AUTH_PASSWORD_KEY, secret)?;
    }
    if let Some(secret) = console.or(existing_console.as_deref()) {
        persist_secret_in_tx(tx, codec, &config.id, NACOS_RNACOS_CONSOLE_PASSWORD_KEY, secret)?;
    }

    Ok(())
}

fn persist_cassandra_tls_secrets_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    config: &ConnectionConfig,
) -> Result<(), String> {
    if config.db_type != DatabaseType::Cassandra {
        delete_secret_prefix_in_tx(tx, &config.id, CASSANDRA_TLS_SECRET_PREFIX)?;
        return Ok(());
    }
    let Some(tls) = cassandra_tls_object(config.external_config.as_ref()) else {
        delete_secret_prefix_in_tx(tx, &config.id, CASSANDRA_TLS_SECRET_PREFIX)?;
        return Ok(());
    };
    persist_secret_in_tx(
        tx,
        codec,
        &config.id,
        CASSANDRA_TRUSTSTORE_PASSWORD_KEY,
        tls.get("truststore_password").and_then(serde_json::Value::as_str).unwrap_or(""),
    )?;
    persist_secret_in_tx(
        tx,
        codec,
        &config.id,
        CASSANDRA_KEYSTORE_PASSWORD_KEY,
        tls.get("keystore_password").and_then(serde_json::Value::as_str).unwrap_or(""),
    )
}

fn persist_salesforce_auth_secrets_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    config: &ConnectionConfig,
) -> Result<(), String> {
    if config.db_type != DatabaseType::Salesforce {
        delete_secret_prefix_in_tx(tx, &config.id, SALESFORCE_AUTH_SECRET_PREFIX)?;
        return Ok(());
    }
    let Some(auth) = salesforce_auth_object(config.external_config.as_ref()) else {
        delete_secret_prefix_in_tx(tx, &config.id, SALESFORCE_AUTH_SECRET_PREFIX)?;
        return Ok(());
    };
    replace_salesforce_auth_secret_in_tx(
        tx,
        codec,
        &config.id,
        SALESFORCE_AUTH_CLIENT_SECRET_KEY,
        auth,
        "clientSecret",
    )?;
    replace_salesforce_auth_secret_in_tx(
        tx,
        codec,
        &config.id,
        SALESFORCE_AUTH_REFRESH_TOKEN_KEY,
        auth,
        "refreshToken",
    )?;
    replace_salesforce_auth_secret_in_tx(tx, codec, &config.id, SALESFORCE_AUTH_PASSWORD_KEY, auth, "password")?;
    Ok(())
}

fn replace_salesforce_auth_secret_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    connection_id: &str,
    key: &str,
    auth: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<(), String> {
    let current = auth.get(field).and_then(serde_json::Value::as_str).filter(|secret| !secret.is_empty());
    let existing = if current.is_none() { get_secret_in_tx(tx, codec, connection_id, key)? } else { None };
    tx.execute("DELETE FROM connection_secrets WHERE connection_id = ?1 AND key = ?2", params![connection_id, key])
        .map_err(|e| e.to_string())?;
    match current {
        Some(secret) => persist_secret_in_tx(tx, codec, connection_id, key, secret),
        None => match existing {
            Some(secret) => persist_secret_in_tx(tx, codec, connection_id, key, &secret),
            None => Ok(()),
        },
    }
}

fn persist_json_secret_if_present_in_tx(
    tx: &rusqlite::Transaction<'_>,
    codec: &SecretCodec,
    connection_id: &str,
    key: &str,
    auth: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<(), String> {
    if let Some(secret) = auth.get(field).and_then(serde_json::Value::as_str).filter(|secret| !secret.is_empty()) {
        persist_secret_in_tx(tx, codec, connection_id, key, secret)?;
    }
    Ok(())
}

async fn hydrate_mq_json_secret(
    storage: &Storage,
    connection_id: &str,
    key: &str,
    auth: &mut serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<bool, String> {
    if let Some(secret) = auth.get(field).and_then(serde_json::Value::as_str).filter(|secret| !secret.is_empty()) {
        storage.set_secret(connection_id, key, secret).await?;
        Ok(true)
    } else if let Some(secret) = storage.get_secret(connection_id, key).await? {
        auth.insert(field.to_string(), serde_json::Value::String(secret));
        Ok(false)
    } else {
        Ok(false)
    }
}

fn scrub_json_secret(auth: &mut serde_json::Map<String, serde_json::Value>, field: &str) {
    if auth.contains_key(field) {
        auth.insert(field.to_string(), serde_json::Value::String(String::new()));
    }
}

fn mq_auth_kind(auth: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    auth.get("kind").and_then(serde_json::Value::as_str)
}

fn mq_auth_object(value: Option<&serde_json::Value>) -> Option<&serde_json::Map<String, serde_json::Value>> {
    value?.get("auth")?.as_object()
}

fn mq_auth_object_mut(
    value: Option<&mut serde_json::Value>,
) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    value?.get_mut("auth")?.as_object_mut()
}

fn mq_token_signing_object(value: Option<&serde_json::Value>) -> Option<&serde_json::Map<String, serde_json::Value>> {
    value?.get("tokenSigning")?.as_object()
}

fn mq_token_signing_object_mut(
    value: Option<&mut serde_json::Value>,
) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    value?.get_mut("tokenSigning")?.as_object_mut()
}

fn cassandra_tls_object(value: Option<&serde_json::Value>) -> Option<&serde_json::Map<String, serde_json::Value>> {
    value?.get("tls")?.as_object()
}

fn cassandra_tls_object_mut(
    value: Option<&mut serde_json::Value>,
) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    value?.get_mut("tls")?.as_object_mut()
}

fn salesforce_auth_object(value: Option<&serde_json::Value>) -> Option<&serde_json::Map<String, serde_json::Value>> {
    value?.get("auth")?.as_object()
}

fn salesforce_auth_object_mut(
    value: Option<&mut serde_json::Value>,
) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    value?.get_mut("auth")?.as_object_mut()
}

fn nacos_auth_object(value: Option<&serde_json::Value>) -> Option<&serde_json::Map<String, serde_json::Value>> {
    value?.get("auth")?.as_object()
}

fn nacos_auth_object_mut(
    value: Option<&mut serde_json::Value>,
) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    value?.get_mut("auth")?.as_object_mut()
}

fn nacos_console_auth_object(value: Option<&serde_json::Value>) -> Option<&serde_json::Map<String, serde_json::Value>> {
    value?.get("rnacosConsoleAuth")?.as_object()
}

fn nacos_console_auth_object_mut(
    value: Option<&mut serde_json::Value>,
) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    value?.get_mut("rnacosConsoleAuth")?.as_object_mut()
}

fn is_api_key_auth_kind(kind: &str) -> bool {
    matches!(kind, "apiKey" | "api_key" | "apikey")
}

#[cfg(feature = "mq-admin")]
fn mq_token_record_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<crate::mq::MqTokenRecord> {
    let algorithm: String = row.get(3)?;
    let scope_json: Option<String> = row.get(5)?;
    let actions_json: String = row.get(6)?;
    Ok(crate::mq::MqTokenRecord {
        id: row.get(0)?,
        connection_id: row.get(1)?,
        subject: row.get(2)?,
        algorithm: serde_json::from_value(serde_json::Value::String(algorithm)).map_err(map_from_sql_err)?,
        token_fingerprint: row.get(4)?,
        scope: scope_json.as_deref().map(serde_json::from_str).transpose().map_err(map_from_sql_err)?,
        actions: serde_json::from_str(&actions_json).map_err(map_from_sql_err)?,
        expires_at: row.get(7)?,
        created_at: row.get(8)?,
        note: row.get(9)?,
    })
}

fn map_from_sql_err(err: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(err))
}
