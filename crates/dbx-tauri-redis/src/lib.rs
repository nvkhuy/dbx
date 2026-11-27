pub mod redis_cmd;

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
    redis_cmd::redis_list_databases,
    redis_cmd::redis_scan_keys,
    redis_cmd::redis_scan_keys_batch,
    redis_cmd::redis_key_metadata_batch,
    redis_cmd::redis_scan_values,
    redis_cmd::redis_get_value,
    redis_cmd::redis_get_raw_value,
    redis_cmd::redis_get_ttl,
    redis_cmd::redis_get_stream_entries,
    redis_cmd::redis_get_stream_groups,
    redis_cmd::redis_get_stream_consumers,
    redis_cmd::redis_get_stream_pending,
    redis_cmd::redis_set_string,
    redis_cmd::redis_delete_key,
    redis_cmd::redis_rename_key,
    redis_cmd::redis_hash_set,
    redis_cmd::redis_hash_del,
    redis_cmd::redis_hash_field_update,
    redis_cmd::redis_hash_field_set_ttl,
    redis_cmd::redis_hash_field_set_expire_at,
    redis_cmd::redis_list_push,
    redis_cmd::redis_list_set,
    redis_cmd::redis_list_remove,
    redis_cmd::redis_set_add,
    redis_cmd::redis_set_remove,
    redis_cmd::redis_zadd,
    redis_cmd::redis_zrem,
    redis_cmd::redis_zset_update,
    redis_cmd::redis_stream_add,
    redis_cmd::redis_json_set,
    redis_cmd::redis_check_json_module,
    redis_cmd::redis_set_ttl,
    redis_cmd::redis_set_expire_at,
    redis_cmd::redis_set_keys_ttl,
    redis_cmd::redis_set_keys_expire_at,
    redis_cmd::redis_delete_keys,
    redis_cmd::redis_delete_keys_by_pattern,
    redis_cmd::redis_flush_db,
    redis_cmd::redis_execute_command,
    redis_cmd::redis_load_more,
    redis_cmd::redis_pubsub_publish,
    redis_cmd::redis_slowlog_get,
    redis_cmd::redis_cluster_master_nodes,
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
