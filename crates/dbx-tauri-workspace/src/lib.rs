pub mod saved_sql;
pub mod list_sql_files;
pub mod history;
pub mod tab_runtime_cache;
pub mod dialect_cmd;
pub mod fs_open;
pub mod schema_diff;
pub mod schema_cache;
pub mod task_history;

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
    schema_diff::prepare_schema_diff,
    schema_diff::generate_schema_sync_sql,
    schema_diff::generate_schema_sync_plan,
    dialect_cmd::list_dialect_data_types,
    schema_cache::save_schema_cache,
    schema_cache::load_schema_cache,
    schema_cache::delete_schema_cache_prefix,
    tab_runtime_cache::save_tab_runtime_cache,
    tab_runtime_cache::load_tab_runtime_cache,
    tab_runtime_cache::list_tab_runtime_cache_metadata,
    tab_runtime_cache::prune_tab_runtime_cache,
    tab_runtime_cache::delete_tab_runtime_cache_owner,
    tab_runtime_cache::delete_tab_runtime_cache,
    list_sql_files::list_sql_files_in_folder,
    list_sql_files::search_sql_file_contents,
    list_sql_files::create_sql_file_in_folder,
    list_sql_files::rename_sql_file_in_folder,
    list_sql_files::move_sql_file_in_folder,
    list_sql_files::watch_sql_file_folder,
    list_sql_files::delete_sql_file_in_folder,
    list_sql_files::create_sql_folder_in_folder,
    list_sql_files::rename_sql_folder_in_folder,
    list_sql_files::delete_sql_folder_in_folder,
    saved_sql::load_saved_sql_library,
    saved_sql::load_saved_sql_files_for_sync,
    saved_sql::load_saved_sql_file,
    saved_sql::save_saved_sql_folder,
    saved_sql::delete_saved_sql_folder,
    saved_sql::save_saved_sql_file,
    saved_sql::save_default_query_content,
    saved_sql::delete_saved_sql_file,
    saved_sql::saved_sql_storage_dir,
    saved_sql::open_saved_sql_storage_dir,
    saved_sql::sync_saved_sql_directory,
    fs_open::reveal_path_in_file_manager,
    fs_open::open_path_with_default_app,
    fs_open::is_sqlite_database_file,
    fs_open::delete_database_backup_files,
    history::save_history,
    history::load_history,
    history::search_history,
    history::load_history_connection_options,
    history::clear_history,
    history::clear_history_by_source,
    history::delete_history_entry,
    task_history::load_task_runs,
    task_history::load_task_run,
    task_history::load_task_run_items,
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
