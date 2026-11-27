#[cfg(feature = "mq-admin")]
pub mod mq_cmd;
#[cfg(feature = "mq-admin")]
pub mod mqtt_cmd;
pub mod nacos_cmd;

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
    nacos_cmd::nacos_test_connection,
    nacos_cmd::nacos_list_namespaces,
    nacos_cmd::nacos_sidebar_snapshot,
    nacos_cmd::nacos_create_namespace,
    nacos_cmd::nacos_update_namespace,
    nacos_cmd::nacos_delete_namespace,
    nacos_cmd::nacos_list_configs,
    nacos_cmd::nacos_get_config,
    nacos_cmd::nacos_publish_config,
    nacos_cmd::nacos_delete_config,
    nacos_cmd::nacos_list_config_history,
    nacos_cmd::nacos_get_config_history,
    nacos_cmd::nacos_rollback_config,
    nacos_cmd::nacos_get_rnacos_console_captcha,
    nacos_cmd::nacos_login_rnacos_console,
    nacos_cmd::nacos_list_users,
    nacos_cmd::nacos_create_user,
    nacos_cmd::nacos_update_user,
    nacos_cmd::nacos_delete_user,
    nacos_cmd::nacos_list_role_bindings,
    nacos_cmd::nacos_assign_role,
    nacos_cmd::nacos_remove_role,
    nacos_cmd::nacos_access_snapshot,
    nacos_cmd::nacos_start_access_operation,
    nacos_cmd::nacos_get_access_operation,
    nacos_cmd::nacos_retry_access_operation,
    nacos_cmd::nacos_undo_access_operation,
    nacos_cmd::nacos_list_services,
    nacos_cmd::nacos_get_service,
    nacos_cmd::nacos_create_service,
    nacos_cmd::nacos_update_service,
    nacos_cmd::nacos_delete_service,
    nacos_cmd::nacos_list_instances,
    nacos_cmd::nacos_update_instance,
    nacos_cmd::nacos_register_instance,
    nacos_cmd::nacos_deregister_instance,
    nacos_cmd::nacos_get_dashboard,
    nacos_cmd::nacos_raw_request,
    nacos_cmd::nacos_search_config_content,
    nacos_cmd::nacos_cancel_operation,
    nacos_cmd::nacos_export_configs,
    nacos_cmd::nacos_preview_config_import,
    nacos_cmd::nacos_apply_config_import,
    nacos_cmd::nacos_preview_config_transfer,
    nacos_cmd::nacos_apply_config_transfer,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_test_connection,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_tenants,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_tenant,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_create_tenant,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_update_tenant,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_delete_tenant,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_namespaces,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_create_namespace,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_delete_namespace,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_namespace_policies,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_topics,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_topics_page,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_create_topic,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_delete_topic,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_update_partitions,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_topic_stats,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_topic_internal_stats,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_exchanges,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_exchanges_page,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_create_exchange,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_delete_exchange,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_bindings,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_bind,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_unbind,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_subscriptions,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_enrich_subscriptions,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_kafka_consumer_group_snapshot,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_create_subscription,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_delete_subscription,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_skip_messages,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_reset_cursor,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_clear_backlog,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_consumer_group_config,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_alter_consumer_group_config,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_peek_messages,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_expire_messages,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_producers,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_consumers,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_unload_topic,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_client_connections,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_client_channels,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_close_client_connection,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_set_publish_rate,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_set_dispatch_rate,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_set_subscribe_rate,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_set_backlog_quota,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_set_retention,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_effective_policies,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_grant_permission,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_revoke_permission,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_permissions,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_users,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_create_user,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_delete_user,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_user_permissions,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_grant_user_permission,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_revoke_user_permission,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_policies,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_set_policy,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_delete_policy,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_overview,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_nodes,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_issue_token,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_list_token_records,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_backlog,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_cluster_info,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_broker_config,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_get_topic_route,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_alter_topic_config,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_skip_topic_accumulation,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_view_message,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_query_messages_by_key,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_query_messages_by_topic,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_query_message_trace,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_raw_request,
    #[cfg(feature = "mq-admin")]
    mq_cmd::mq_send_message,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_get_broker_info,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_subscribe,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_save_topic_config,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_unsubscribe,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_delete_topic_config,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_publish,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_list_topics,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_list_saved_topic_configs,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_get_topic_tree,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_get_messages,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_clear_messages,
    #[cfg(feature = "mq-admin")]
    mqtt_cmd::mqtt_delete_message,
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
