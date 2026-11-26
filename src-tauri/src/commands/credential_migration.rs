use std::sync::Arc;

use dbx_core::connection::AppState;
use dbx_core::storage::{
    CredentialResetFailure, CredentialResetPreparation, CredentialResetReport, MigrationPreflight, MigrationReport,
};
use tauri::State;

#[tauri::command]
pub async fn migration_status(
    state: State<'_, Arc<AppState>>,
    gate: State<'_, Arc<crate::migration_gate::MigrationGate>>,
    retry: Option<bool>,
) -> Result<MigrationPreflight, String> {
    let result = if retry.unwrap_or(false) {
        state.storage.retry_data_migration_inspection().await
    } else {
        state.storage.inspect_data_migration().await
    };
    gate.set_ready(result.as_ref().is_ok_and(|status| status.is_ready()));
    result
}

#[tauri::command]
pub async fn migration_start(
    state: State<'_, Arc<AppState>>,
    gate: State<'_, Arc<crate::migration_gate::MigrationGate>>,
) -> Result<MigrationReport, String> {
    gate.set_ready(false);
    let result = state.storage.start_data_migration().await;
    let ready = state.storage.inspect_data_migration().await.map(|status| status.is_ready()).unwrap_or(false);
    gate.set_ready(ready);
    result
}

#[tauri::command]
pub async fn migration_retry(
    state: State<'_, Arc<AppState>>,
    gate: State<'_, Arc<crate::migration_gate::MigrationGate>>,
) -> Result<MigrationReport, String> {
    migration_start(state, gate).await
}

#[tauri::command]
pub async fn migration_cleanup_backups(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.storage.cleanup_migration_backups().await
}

#[tauri::command]
pub async fn migration_prepare_credential_reset(
    state: State<'_, Arc<AppState>>,
) -> Result<CredentialResetPreparation, CredentialResetFailure> {
    state.storage.prepare_credential_reset().await
}

#[tauri::command]
pub async fn migration_reset_credentials(
    state: State<'_, Arc<AppState>>,
    gate: State<'_, Arc<crate::migration_gate::MigrationGate>>,
    confirmation_token: String,
    confirmed: bool,
) -> Result<CredentialResetReport, CredentialResetFailure> {
    gate.set_ready(false);
    state.storage.reset_credentials(confirmation_token, confirmed).await
}
