pub mod document_cmd;
pub mod mongo_cmd;
pub mod hbase_cmd;
pub mod vector_cmd;
pub mod mongodb_dump;
pub mod mongodb_import_export;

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
    mongodb_import_export::preview_mongodb_import_file,
    mongodb_import_export::import_mongodb_file,
    mongodb_import_export::cancel_mongodb_import,
    mongodb_import_export::export_mongodb_query,
    mongodb_import_export::cancel_mongodb_export,
    mongodb_dump::inspect_mongodb_database_dump,
    mongodb_dump::prepare_mongodb_restore_source,
    mongodb_dump::release_mongodb_restore_source,
    mongodb_dump::dump_mongodb_database,
    mongodb_dump::restore_mongodb_database,
    mongodb_dump::cancel_mongodb_database_dump,
    mongo_cmd::mongo_list_databases,
    mongo_cmd::mongo_list_collections,
    vector_cmd::vector_collection_detail,
    mongo_cmd::mongo_create_database,
    mongo_cmd::mongo_drop_database,
    mongo_cmd::mongo_drop_collection,
    vector_cmd::vector_drop_database,
    vector_cmd::vector_drop_collection,
    vector_cmd::vector_rename_collection,
    mongo_cmd::mongo_rename_collection,
    mongo_cmd::mongo_clone_collection,
    document_cmd::document_list_databases,
    document_cmd::document_list_collections,
    document_cmd::document_find_documents,
    document_cmd::document_count_documents,
    document_cmd::dynamodb_describe_table,
    document_cmd::elasticsearch_count_documents,
    document_cmd::elasticsearch_get_index_metadata,
    document_cmd::elasticsearch_delete_all_documents,
    document_cmd::document_list_gridfs_buckets,
    document_cmd::document_create_gridfs_bucket,
    document_cmd::document_delete_gridfs_bucket,
    document_cmd::document_list_gridfs_files,
    document_cmd::document_download_gridfs_file,
    document_cmd::document_upload_gridfs_file,
    document_cmd::document_delete_gridfs_file,
    mongo_cmd::mongo_find_documents,
    mongo_cmd::mongo_parse_shell_command,
    mongo_cmd::mongo_find_one,
    mongo_cmd::mongo_explain_find,
    mongo_cmd::mongo_count_documents,
    mongo_cmd::mongo_server_version,
    mongo_cmd::mongo_collection_stats,
    mongo_cmd::mongo_aggregate_documents,
    mongo_cmd::mongo_distinct,
    mongo_cmd::mongo_list_index_specs,
    mongo_cmd::mongo_create_index,
    mongo_cmd::mongo_create_user,
    mongo_cmd::mongo_run_command,
    mongo_cmd::mongo_drop_indexes,
    document_cmd::document_insert_document,
    mongo_cmd::mongo_insert_document,
    mongo_cmd::mongo_insert_documents,
    document_cmd::document_update_document,
    mongo_cmd::mongo_update_document,
    mongo_cmd::mongo_update_documents,
    mongo_cmd::mongo_replace_document,
    mongo_cmd::mongo_bulk_write,
    document_cmd::document_delete_document,
    document_cmd::document_save_meilisearch_batch,
    document_cmd::meilisearch_search_documents,
    document_cmd::meilisearch_fetch_documents,
    document_cmd::meilisearch_get_document,
    document_cmd::meilisearch_get_index_settings,
    document_cmd::meilisearch_update_index_settings,
    document_cmd::meilisearch_get_index_stats,
    document_cmd::meilisearch_get_index_overview,
    document_cmd::meilisearch_create_index,
    document_cmd::meilisearch_delete_index,
    document_cmd::meilisearch_delete_all_documents,
    document_cmd::meilisearch_get_system_overview,
    document_cmd::meilisearch_list_keys,
    document_cmd::meilisearch_get_key,
    document_cmd::meilisearch_create_key,
    document_cmd::meilisearch_update_key,
    document_cmd::meilisearch_delete_key,
    document_cmd::meilisearch_get_tasks,
    document_cmd::meilisearch_get_task,
    document_cmd::meilisearch_cancel_tasks,
    document_cmd::meilisearch_delete_tasks,
    hbase_cmd::hbase_get_table_schema,
    hbase_cmd::hbase_scan_rows,
    hbase_cmd::hbase_get_row,
    hbase_cmd::hbase_put_row,
    hbase_cmd::hbase_delete_row,
    hbase_cmd::hbase_create_table,
    hbase_cmd::hbase_delete_table,
    mongo_cmd::mongo_delete_document,
    mongo_cmd::mongo_delete_documents,
    mongo_cmd::mongo_find_one_and_update,
    mongo_cmd::mongo_find_one_and_replace,
    mongo_cmd::mongo_find_one_and_delete,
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
