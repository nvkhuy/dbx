use std::sync::Arc;
use tauri::State;

use dbx_core::connection::AppState;

#[tauri::command]
pub fn prepare_data_compare(
    options: dbx_data::data_compare::DataComparePreparationOptions,
) -> Result<dbx_data::data_compare::DataComparePreparation, String> {
    dbx_data::data_compare::prepare_data_compare(options)
}

#[tauri::command]
pub async fn prepare_data_compare_from_tables(
    state: State<'_, Arc<AppState>>,
    options: dbx_data::data_compare::DataCompareFromTablesOptions,
) -> Result<dbx_data::data_compare::DataCompareFromTablesPreparation, String> {
    dbx_data::data_compare::prepare_data_compare_from_tables(&state, options).await
}

#[tauri::command]
pub async fn prepare_data_compare_missing_target(
    state: State<'_, Arc<AppState>>,
    options: dbx_data::data_compare::DataCompareMissingTargetOptions,
) -> Result<dbx_data::data_compare::DataCompareFromTablesPreparation, String> {
    dbx_data::data_compare::prepare_data_compare_missing_target(&state, options).await
}

#[tauri::command]
pub fn build_data_compare_sync_plan(
    options: dbx_data::data_compare::DataCompareSyncPlanOptions,
) -> dbx_data::data_compare::DataCompareSyncPlan {
    dbx_data::data_compare::build_data_compare_sync_plan(options)
}
