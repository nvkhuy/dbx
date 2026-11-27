use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use tauri::{AppHandle, Emitter, State};
use tokio::sync::RwLock;

use dbx_core::connection::AppState;
use dbx_tauri_common::ensure_connection_writable;

pub use dbx_data::mongodb_import_export::{
    MongoExportProgress, MongoExportRequest, MongoImportPreview, MongoImportPreviewRequest, MongoImportProgress,
    MongoImportRequest, MongoImportSummary,
};

static CANCELLED_IMPORTS: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();

fn cancelled_imports() -> &'static RwLock<HashSet<String>> {
    CANCELLED_IMPORTS.get_or_init(|| RwLock::new(HashSet::new()))
}

fn emit_import_progress(app: &AppHandle, state: &AppState, progress: MongoImportProgress) {
    dbx_tauri_common::observability::publish_transfer_progress(state, "mongo-import", &progress.import_id, &progress);
    let _ = app.emit("mongo-import-progress", progress);
}

fn emit_export_progress(app: &AppHandle, state: &AppState, progress: MongoExportProgress) {
    dbx_tauri_common::observability::publish_transfer_progress(state, "mongo-export", &progress.export_id, &progress);
    let _ = app.emit("mongo-export-progress", progress);
}

async fn is_cancelled(import_id: &str) -> bool {
    cancelled_imports().read().await.contains(import_id)
}

async fn clear_cancelled(import_id: &str) {
    cancelled_imports().write().await.remove(import_id);
}

#[tauri::command]
pub async fn preview_mongodb_import_file(request: MongoImportPreviewRequest) -> Result<MongoImportPreview, String> {
    dbx_data::mongodb_import_export::preview_mongodb_import_file_core(request).await
}

#[tauri::command]
pub async fn import_mongodb_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: MongoImportRequest,
) -> Result<MongoImportSummary, String> {
    clear_cancelled(&request.import_id).await;
    ensure_connection_writable(&state, &request.connection_id, "Import").await?;
    let result = dbx_data::mongodb_import_export::import_mongodb_file_core(
        &state,
        &request,
        |import_id| {
            let import_id = import_id.to_string();
            Box::pin(async move { is_cancelled(&import_id).await })
        },
        |progress| emit_import_progress(&app, &state, progress),
    )
    .await
    .map_err(|error| error.display_message());
    clear_cancelled(&request.import_id).await;
    result
}

#[tauri::command]
pub async fn cancel_mongodb_import(import_id: String) -> Result<bool, String> {
    cancelled_imports().write().await.insert(import_id);
    Ok(true)
}

#[tauri::command]
pub async fn export_mongodb_query(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    request: MongoExportRequest,
    report_outcome: Option<bool>,
) -> Result<serde_json::Value, String> {
    if report_outcome == Some(true) {
        let outcome = dbx_data::mongodb_import_export::export_mongodb_query_reported(
            &state,
            &request,
            |export_id| {
                let export_id = export_id.to_string();
                Box::pin(async move { dbx_data::transfer::is_cancelled(&export_id).await })
            },
            |progress| emit_export_progress(&app, &state, progress),
        )
        .await;
        return serde_json::to_value(outcome).map_err(|error| error.to_string());
    }
    dbx_data::mongodb_import_export::export_mongodb_query_core(
        &state,
        &request,
        |export_id| {
            let export_id = export_id.to_string();
            Box::pin(async move { dbx_data::transfer::is_cancelled(&export_id).await })
        },
        |progress| emit_export_progress(&app, &state, progress),
    )
    .await
    .and_then(|summary| serde_json::to_value(summary).map_err(|error| error.to_string()))
}

#[tauri::command]
pub async fn cancel_mongodb_export(export_id: String) -> Result<bool, String> {
    dbx_data::transfer::set_cancelled(&export_id).await;
    Ok(true)
}
