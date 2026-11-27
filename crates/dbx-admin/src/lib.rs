use dbx_types::models::connection::{ConnectionConfig, DatabaseType};

#[cfg(feature = "mq-admin")]
pub mod mq;
#[cfg(feature = "mq-admin")]
pub mod mqtt;
pub mod nacos;

/// Match only explicitly identified RocketMQ connections. An explicit system
/// kind takes precedence over a stale driver profile.
pub fn is_rocketmq_connection(config: &ConnectionConfig) -> bool {
    if config.db_type != DatabaseType::MessageQueue {
        return false;
    }
    let kind = config
        .external_config
        .as_ref()
        .and_then(|external| external.get("systemKind"))
        .and_then(serde_json::Value::as_str);
    kind.or(config.driver_profile.as_deref()).is_some_and(|kind| kind.eq_ignore_ascii_case("rocketmq"))
}

/// Move legacy RocketMQ ACL copies into Basic auth only when auth is absent.
/// Explicit auth (including `none` and empty fields) is authoritative. Returns
/// whether metadata changed, so loaders can rewrite the sanitized legacy row.
pub fn normalize_rocketmq_credentials(config: &mut ConnectionConfig) -> bool {
    if !is_rocketmq_connection(config) {
        return false;
    }
    let Some(external) = config.external_config.as_mut().and_then(serde_json::Value::as_object_mut) else {
        return false;
    };
    let Some(extra) = external.get_mut("extra").and_then(serde_json::Value::as_object_mut) else {
        return false;
    };
    let access = extra.remove("accessKey");
    let access_alias = extra.remove("access_key");
    let secret = extra.remove("secretKey");
    let secret_alias = extra.remove("secret_key");
    let changed = access.is_some() || access_alias.is_some() || secret.is_some() || secret_alias.is_some();
    if changed && !external.contains_key("auth") {
        let string_value = |primary: Option<serde_json::Value>, alias: Option<serde_json::Value>| {
            [primary, alias]
                .into_iter()
                .flatten()
                .filter_map(|value| value.as_str().filter(|value| !value.trim().is_empty()).map(str::to_owned))
                .next()
                .unwrap_or_default()
        };
        external.insert("auth".into(), serde_json::json!({
            "kind": "basic", "username": string_value(access, access_alias), "password": string_value(secret, secret_alias)
        }));
    }
    changed
}
