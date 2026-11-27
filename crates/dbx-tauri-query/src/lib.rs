pub mod query;
pub mod pl_debug;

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
    query::execute_query,
    pl_debug::pl_debug_bootstrap,
    pl_debug::pl_debug_inspect,
    pl_debug::pl_debug_compile,
    pl_debug::pl_debug_compile_status,
    pl_debug::pl_debug_list,
    pl_debug::pl_debug_start,
    pl_debug::pl_debug_status,
    pl_debug::pl_debug_heartbeat,
    pl_debug::pl_debug_operation,
    pl_debug::pl_debug_operate,
    pl_debug::pl_debug_read,
    query::execute_conditional_update,
    query::execute_multi,
    query::cancel_query,
    query::cancel_conditional_update,
    query::close_query_session,
    query::read_large_value_chunk,
    query::release_large_value,
    query::download_large_value,
    query::export_snapshot_result,
    query::close_client_connection_session,
    query::execute_batch,
    query::execute_script,
    query::execute_in_transaction,
    query::execute_script_with_2pc,
    query::begin_manual_transaction,
    query::execute_in_manual_transaction,
    query::commit_manual_transaction,
    query::rollback_manual_transaction,
    query::analyze_sql_references,
    query::find_statement_at_cursor,
    query::prepare_query_pagination_execution_plan,
    query::build_sorted_query_sql,
    query::build_explain_sql,
    query::get_explain_info,
    query::build_create_user_sql,
    query::build_dropped_file_preview_sql,
    query::build_table_select_sql,
    query::build_database_search_sql,
    query::build_database_search_columns_sql,
    query::build_database_search_probe_sql,
    query::build_database_structure_search_sql,
    query::supports_database_structure_search,
    query::build_search_result_where,
    query::build_rename_object_sql,
    query::build_rename_database_sql,
    query::build_rename_database_preflight_sql,
    query::build_create_database_sql,
    #[cfg(feature = "duckdb-sidecar")]
    query::build_duckdb_attach_database_sql,
    query::build_sqlite_attach_database_sql,
    query::build_drop_object_sql,
    query::build_drop_table_sql,
    query::build_drop_table_child_object_sql,
    query::build_empty_table_sql,
    query::build_truncate_table_sql,
    query::build_vacuum_table_sql,
    query::build_mysql_auto_increment_sql,
    query::build_drop_database_sql,
    query::build_create_schema_sql,
    query::build_update_database_properties_sql,
    query::build_drop_schema_sql,
    query::build_duplicate_table_structure_sql,
    query::build_copy_table_data_sql,
    query::build_executable_object_source_statements,
    query::validate_oracle_executable_object_source,
    query::prepare_oracle_trigger_sql,
    query::fingerprint_oracle_routine_object_source,
    query::build_executable_object_source_sql,
    query::build_editable_object_source,
    query::build_oracle_object_export_sql,
    query::build_routine_rename_object_source_statements,
    query::rewrite_oracle_routine_references,
    query::rewrite_oracle_table_references,
    query::parse_oracle_object_name,
    query::build_oracle_view_rename_source,
    query::review_oracle_view_rename_source,
    query::build_view_ddl_sql,
    query::build_table_structure_change_sql,
    query::build_table_owner_change_sql,
    query::preview_sqlite_table_structure_change,
    query::apply_sqlite_table_structure_change,
    query::build_create_table_sql,
    query::build_create_partitioned_table_sql,
    query::build_table_partition_operation_sql,
    query::build_single_column_alter_sql,
    query::analyze_editable_query_editability,
    query::prepare_data_grid_save,
    query::extract_data_grid_selection,
    query::build_data_grid_copy_update_statements,
    query::build_data_grid_copy_insert_statement,
    query::build_dml_change_preview_sql,
    query::build_data_grid_context_filter_condition,
    query::build_data_grid_column_value_filter_condition,
    query::build_data_grid_column_values_filter_condition,
    query::build_data_grid_column_distinct_values_sql,
    query::build_data_grid_count_sql,
    query::build_data_grid_conditional_update_sql,
    query::build_hive_table_properties_sql,
    query::build_export_insert_statements,
    query::build_export_sql_insert,
    query::build_database_sql_export,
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
