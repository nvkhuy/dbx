pub mod transfer;
pub mod database_export;
pub mod table_export;
pub mod table_import;
pub mod query_result_export;
pub mod data_compare;
pub mod docs;
pub mod sql_file;
pub mod csv_export;
pub mod xlsx_export;
pub mod text_export;
pub mod dameng_dump;
pub mod sqlite_backup;

macro_rules! define_registry {
    ($($(#[$meta:meta])* $module:ident :: $command:ident),+ $(,)?) => {
        pub const COMMANDS: &[&str] = &[
            $(
                $(#[$meta])*
                stringify!($command),
            )+
        ];

        pub fn invoke_handler() -> Box<dyn Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync> {
            Box::new(tauri::generate_handler![
                $(
                    $(#[$meta])*
                    $module::$command,
                )+
            ])
        }
    };
}

define_registry![
    data_compare::prepare_data_compare,
    data_compare::prepare_data_compare_from_tables,
    data_compare::prepare_data_compare_missing_target,
    data_compare::build_data_compare_sync_plan,
    sql_file::preview_sql_file,
    sql_file::inspect_sql_file_tables,
    sql_file::execute_sql_file,
    sql_file::execute_sql_files,
    sql_file::cancel_sql_file_execution,
    sql_file::sql_file_failure_log_info,
    sql_file::export_sql_file_failure_log,
    sql_file::read_sql_file_failure_log_text,
    table_import::preview_table_import_file,
    table_import::import_table_file,
    table_import::cancel_table_import,
    sqlite_backup::backup_sqlite_database,
    sqlite_backup::restore_sqlite_database,
    docs::docs_collect_snapshot,
    docs::docs_collect_snapshot_for_export,
    docs::docs_load_annotations,
    docs::docs_apply_annotations,
    docs::docs_save_annotations,
    docs::docs_export_html,
    transfer::start_transfer,
    transfer::preview_transfer_ownership,
    transfer::cancel_transfer,
    database_export::begin_database_backup_snapshot,
    database_export::export_database_sql,
    database_export::cancel_database_export,
    database_export::clear_database_export_cancellation,
    database_export::database_export_destination_needs_confirmation,
    database_export::record_database_export_destination,
    table_export::start_table_export,
    table_export::cancel_table_export,
    dameng_dump::start_dameng_dump,
    dameng_dump::cancel_dameng_dump,
    dameng_dump::resolve_dameng_dump_tool,
    query_result_export::start_query_result_export,
    query_result_export::create_query_result_temp_file,
    query_result_export::open_query_result_temp_file,
    query_result_export::cancel_query_result_export,
    csv_export::export_query_result_csv,
    csv_export::export_table_data_csv,
    xlsx_export::export_query_result_xlsx,
    xlsx_export::export_query_results_xlsx,
    text_export::export_query_result_json,
    text_export::export_query_result_markdown,
    text_export::export_query_result_html,
];

pub fn handles(command: &str) -> bool {
    COMMANDS.contains(&command)
}

pub fn route(
    main_handler: impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    let handler = invoke_handler();
    move |invoke| {
        if handles(invoke.message.command()) {
            handler(invoke)
        } else {
            main_handler(invoke)
        }
    }
}

#[cfg(test)]
mod registry_tests {
    use super::COMMANDS;
    use std::collections::HashSet;

    #[test]
    fn command_registry_has_no_duplicates() {
        let mut seen = HashSet::new();
        for &cmd in COMMANDS {
            assert!(seen.insert(cmd), "duplicate command registered: {cmd}");
        }
        assert!(!COMMANDS.is_empty());
    }
}
