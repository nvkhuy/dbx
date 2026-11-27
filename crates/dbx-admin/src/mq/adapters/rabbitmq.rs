//! Native pure-Rust RabbitMQ admin adapter built directly on the RabbitMQ
//! Management HTTP API via `reqwest`.
//!
//! Replaces the external Go agent sidecar so DBX connects directly to RabbitMQ
//! with zero external runtimes or driver downloads, supporting vhosts, queues,
//! exchanges, bindings, policies, users/permissions, connections/channels,
//! cluster monitoring, non-destructive message peeking, and message publishing.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use base64::Engine as _;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use reqwest::{Client, Method, StatusCode};

use crate::mq::auth::MqAuth;
use crate::mq::config::MqAdminConfig;
use crate::mq::port::MessageQueueAdmin;
use crate::mq::types::*;

const ALL_VHOSTS_NAMESPACE: &str = "*";

const NATIVE_RABBITMQ_CAPABILITIES: MqCapabilities = MqCapabilities {
    supports_list_topics: true,
    supports_create_topic: true,
    supports_delete_topic: true,
    supports_topic_stats: true,
    supports_broker_admin: true,
    supports_producer_listing: true,
    supports_tenants: false,
    supports_namespaces: true,
    supports_partitioned_topics: false,
    supports_subscriptions: true,
    supports_create_subscription: false,
    supports_reset_cursor: false,
    supports_skip_messages: false,
    supports_clear_backlog: true,
    supports_peek_messages: true,
    supports_expire_messages: false,
    supports_rate_limits: false,
    supports_backlog_quota: false,
    supports_retention: false,
    supports_permissions: false,
    supports_geo_replication: false,
    supports_token_management: false,
    supports_raw_admin_api: false,
    supports_send_message: true,
    supports_message_query: false,
    supports_dlq: false,
    supports_message_trace: false,
    supports_exchanges: true,
    supports_client_connections: true,
    supports_user_permissions: true,
    supports_policies: true,
    supports_cluster_monitoring: true,
};

/// Native pure-Rust RabbitMQ admin adapter implementing [`MessageQueueAdmin`].
pub struct RabbitMqAdmin {
    http: Client,
    api_base: String,
    username: String,
    password: String,
    default_vhost: String,
}

impl RabbitMqAdmin {
    pub async fn new(cfg: MqAdminConfig) -> Result<Self, String> {
        let api_base = resolve_management_api_base(&cfg)?;
        let (username, password) = resolve_credentials(&cfg);
        let default_vhost = extra_str(&cfg.extra, "virtualHost")
            .or_else(|| extra_str(&cfg.extra, "virtual_host"))
            .unwrap_or("/")
            .to_string();

        let mut builder = Client::builder()
            .connect_timeout(cfg.connect_timeout())
            .danger_accept_invalid_certs(cfg.tls_skip_verify);
        if let Some(timeout) = cfg.rpc_timeout() {
            builder = builder.timeout(timeout);
        }
        if let Some(socks) = &cfg.socks_proxy {
            let mut proxy_url = format!("socks5h://{}:{}", socks.host, socks.port);
            if !socks.username.is_empty() {
                let u = utf8_percent_encode(&socks.username, NON_ALPHANUMERIC);
                let p = utf8_percent_encode(&socks.password, NON_ALPHANUMERIC);
                proxy_url = format!("socks5h://{u}:{p}@{}:{}", socks.host, socks.port);
            }
            let proxy =
                reqwest::Proxy::all(&proxy_url).map_err(|e| format!("Invalid RabbitMQ SOCKS proxy config: {e}"))?;
            builder = builder.proxy(proxy);
        }
        let http = builder.build().map_err(|e| format!("Failed to build RabbitMQ HTTP client: {e}"))?;

        let admin = Self { http, api_base, username, password, default_vhost };
        // Validate connectivity & auth immediately on build.
        admin.verify_connection().await?;
        log::info!("RabbitMQ native adapter connected (management API: {})", admin.api_base);
        Ok(admin)
    }

    async fn verify_connection(&self) -> Result<serde_json::Value, String> {
        let overview = self.request_json(Method::GET, "/overview", None, None).await?;
        // If a non-default vhost is configured, verify it exists and give a helpful hint if not.
        if self.default_vhost != "/" {
            let vhost_path = format!("/vhosts/{}", encode_segment(&self.default_vhost));
            match self.request_raw(Method::GET, &vhost_path, None, None).await {
                Ok(_) => {}
                Err((Some(StatusCode::NOT_FOUND), _)) => {
                    let available = self
                        .request_json(Method::GET, "/vhosts", None, None)
                        .await
                        .ok()
                        .and_then(|v| v.as_array().cloned())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|item| item.get("name").and_then(|n| n.as_str()))
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default();
                    if !available.is_empty() {
                        return Err(format!(
                            "RabbitMQ virtual host '{}' was not found. Available virtual hosts: {}",
                            self.default_vhost, available
                        ));
                    }
                    return Err(format!("RabbitMQ virtual host '{}' was not found.", self.default_vhost));
                }
                Err((_, msg)) => return Err(msg),
            }
        }
        Ok(overview)
    }

    fn effective_vhost<'a>(&'a self, namespace: &'a str) -> Option<&'a str> {
        match namespace.trim() {
            ALL_VHOSTS_NAMESPACE => None,
            "" | "_flat_mq" | "_rabbitmq" => Some(self.default_vhost.as_str()),
            other => Some(other),
        }
    }

    fn require_vhost<'a>(&'a self, namespace: &'a str) -> Result<&'a str, String> {
        if namespace.trim() == ALL_VHOSTS_NAMESPACE {
            return Err("operation requires a specific virtual host (all-vhosts context)".to_string());
        }
        Ok(self.effective_vhost(namespace).unwrap_or(self.default_vhost.as_str()))
    }

    async fn request_raw(
        &self,
        method: Method,
        path: &str,
        query: Option<&[(String, String)]>,
        body: Option<&serde_json::Value>,
    ) -> Result<String, (Option<StatusCode>, String)> {
        let url = format!("{}{}", self.api_base, path);
        let mut req = self.http.request(method.clone(), &url).basic_auth(&self.username, Some(&self.password));
        if let Some(q) = query {
            req = req.query(q);
        }
        if let Some(json) = body {
            req = req.json(json);
        }
        let resp = req.send().await.map_err(|e| (None, format!("RabbitMQ Management API request failed ({url}): {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let reason = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| {
                    let err = v.get("error").and_then(|e| e.as_str());
                    let msg = v.get("reason").and_then(|r| r.as_str());
                    match (err, msg) {
                        (Some(e), Some(m)) => Some(format!("{e}: {m}")),
                        (Some(e), None) => Some(e.to_string()),
                        (None, Some(m)) => Some(m.to_string()),
                        _ => None,
                    }
                })
                .unwrap_or_else(|| text.chars().take(300).collect());
            return Err((Some(status), format!("RabbitMQ Management API {method} {path} returned {status}: {reason}")));
        }
        Ok(text)
    }

    async fn request_json(
        &self,
        method: Method,
        path: &str,
        query: Option<&[(String, String)]>,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, String> {
        let text = self.request_raw(method, path, query, body).await.map_err(|(_, msg)| msg)?;
        if text.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| format!("Failed to parse RabbitMQ API response for {path}: {e}"))
    }

    async fn request_ok(
        &self,
        method: Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<(), String> {
        self.request_raw(method, path, None, body).await.map(|_| ()).map_err(|(_, msg)| msg)
    }
}

#[async_trait]
impl MessageQueueAdmin for RabbitMqAdmin {
    fn capabilities(&self) -> MqCapabilities {
        NATIVE_RABBITMQ_CAPABILITIES
    }

    fn system_kind(&self) -> MqSystemKind {
        MqSystemKind::RabbitMq
    }

    fn build_includes_connect_test(&self) -> bool {
        true
    }

    async fn test_connection(&self) -> Result<MqClusterInfo, String> {
        let overview = self.verify_connection().await?;
        let server_version = overview.get("rabbitmq_version").and_then(|v| v.as_str()).map(String::from);
        let cluster_name = overview.get("cluster_name").and_then(|v| v.as_str()).map(String::from);

        Ok(MqClusterInfo {
            system_kind: MqSystemKind::RabbitMq,
            server_version,
            resolved_profile: "rabbitmq-native".to_string(),
            version_detection: "native".to_string(),
            capabilities: NATIVE_RABBITMQ_CAPABILITIES,
            extra: serde_json::json!({
                "clusterName": cluster_name,
            }),
        })
    }

    // ---- Tenants (not supported by RabbitMQ) ----
    async fn list_tenants(&self) -> Result<Vec<TenantInfo>, String> {
        Ok(Vec::new())
    }
    async fn get_tenant(&self, _name: &str) -> Result<TenantInfo, String> {
        Err("RabbitMQ does not support tenants".to_string())
    }
    async fn create_tenant(&self, _name: &str, _cfg: TenantConfig) -> Result<(), String> {
        Err("RabbitMQ does not support tenants".to_string())
    }
    async fn update_tenant(&self, _name: &str, _cfg: TenantConfig) -> Result<(), String> {
        Err("RabbitMQ does not support tenants".to_string())
    }
    async fn delete_tenant(&self, _name: &str, _force: bool) -> Result<(), String> {
        Err("RabbitMQ does not support tenants".to_string())
    }

    // ---- Namespaces (virtual hosts) ----
    async fn list_namespaces(&self, tenant: &str) -> Result<Vec<NamespaceInfo>, String> {
        let vhosts = self.request_json(Method::GET, "/vhosts", None, None).await?;
        let arr = vhosts.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .filter_map(|v| {
                let name = v.get("name")?.as_str()?.to_string();
                Some(NamespaceInfo { tenant: tenant.to_string(), namespace: name, ..Default::default() })
            })
            .collect())
    }

    async fn create_namespace(&self, ns: &NamespaceRef, _cfg: NamespaceConfig) -> Result<(), String> {
        let vhost = validate_vhost_for_mutation(&ns.namespace)?;
        let path = format!("/vhosts/{}", encode_segment(vhost));
        self.request_ok(Method::PUT, &path, Some(&serde_json::json!({}))).await
    }

    async fn delete_namespace(&self, ns: &NamespaceRef, _force: bool) -> Result<(), String> {
        let vhost = validate_vhost_for_mutation(&ns.namespace)?;
        let path = format!("/vhosts/{}", encode_segment(vhost));
        self.request_ok(Method::DELETE, &path, None).await
    }

    async fn get_namespace_policies(&self, _ns: &NamespaceRef) -> Result<serde_json::Value, String> {
        Err("RabbitMQ does not support namespace policies".to_string())
    }

    // ---- Topics (queues) ----
    async fn list_topics(&self, ns: &NamespaceRef, _opts: ListTopicsOpts) -> Result<Vec<TopicInfo>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/queues/{}", encode_segment(vhost)),
            None => "/queues".to_string(),
        };
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().map(topic_info_from_rmq_queue).collect())
    }

    async fn list_topics_page(
        &self,
        ns: &NamespaceRef,
        _opts: ListTopicsOpts,
        pagination: MqListPageRequest,
    ) -> Result<MqListPage<TopicInfo>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/queues/{}", encode_segment(vhost)),
            None => "/queues".to_string(),
        };
        let sort_col = match pagination.sort {
            MqListSort::Name => "name",
            MqListSort::MessagesReady => "messages_ready",
        };
        let query = build_rmq_page_query(&pagination, sort_col);
        let resp = self.request_json(Method::GET, &path, Some(&query), None).await?;
        Ok(parse_rmq_page(&resp, &pagination, topic_info_from_rmq_queue))
    }

    async fn create_topic(&self, topic: &TopicRef, _partitions: Option<u32>) -> Result<(), String> {
        let vhost = self.require_vhost(&topic.namespace)?;
        let path = format!("/queues/{}/{}", encode_segment(vhost), encode_segment(&topic.topic));
        self.request_ok(Method::PUT, &path, Some(&serde_json::json!({ "durable": true, "auto_delete": false }))).await
    }

    async fn delete_topic(&self, topic: &TopicRef, _force: bool) -> Result<(), String> {
        let vhost = self.require_vhost(&topic.namespace)?;
        let path = format!("/queues/{}/{}", encode_segment(vhost), encode_segment(&topic.topic));
        self.request_ok(Method::DELETE, &path, None).await
    }

    async fn update_partitions(&self, _topic: &TopicRef, _partitions: u32) -> Result<(), String> {
        Err("RabbitMQ queues do not have partitions".to_string())
    }

    async fn get_topic_stats(&self, topic: &TopicRef) -> Result<TopicStats, String> {
        let vhost = self.require_vhost(&topic.namespace)?;
        let path = format!("/queues/{}/{}", encode_segment(vhost), encode_segment(&topic.topic));
        let q = self.request_json(Method::GET, &path, None, None).await?;
        Ok(topic_stats_from_rmq_queue(q))
    }

    async fn get_topic_internal_stats(&self, topic: &TopicRef) -> Result<serde_json::Value, String> {
        let vhost = self.require_vhost(&topic.namespace)?;
        let path = format!("/queues/{}/{}", encode_segment(vhost), encode_segment(&topic.topic));
        self.request_json(Method::GET, &path, None, None).await
    }

    // ---- Exchanges / Bindings ----
    async fn list_exchanges(&self, ns: &NamespaceRef) -> Result<Vec<MqExchangeInfo>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/exchanges/{}", encode_segment(vhost)),
            None => "/exchanges".to_string(),
        };
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().map(exchange_from_rmq_json).collect())
    }

    async fn list_exchanges_page(
        &self,
        ns: &NamespaceRef,
        pagination: MqListPageRequest,
    ) -> Result<MqListPage<MqExchangeInfo>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/exchanges/{}", encode_segment(vhost)),
            None => "/exchanges".to_string(),
        };
        let query = build_rmq_page_query(&pagination, "name");
        let resp = self.request_json(Method::GET, &path, Some(&query), None).await?;
        Ok(parse_rmq_page(&resp, &pagination, exchange_from_rmq_json))
    }

    async fn create_exchange(
        &self,
        ns: &NamespaceRef,
        name: &str,
        exchange_type: &str,
        durable: bool,
        auto_delete: bool,
    ) -> Result<(), String> {
        let vhost = self.require_vhost(&ns.namespace)?;
        let path = format!("/exchanges/{}/{}", encode_segment(vhost), encode_segment(name));
        self.request_ok(
            Method::PUT,
            &path,
            Some(&serde_json::json!({
                "type": exchange_type,
                "durable": durable,
                "auto_delete": auto_delete,
                "internal": false,
                "arguments": {}
            })),
        )
        .await
    }

    async fn delete_exchange(&self, ns: &NamespaceRef, name: &str) -> Result<(), String> {
        if name.is_empty() || name.starts_with("amq.") {
            return Err(format!("The built-in exchange '{name}' cannot be deleted"));
        }
        let vhost = self.require_vhost(&ns.namespace)?;
        let path = format!("/exchanges/{}/{}", encode_segment(vhost), encode_segment(name));
        self.request_ok(Method::DELETE, &path, None).await
    }

    async fn list_bindings(
        &self,
        ns: &NamespaceRef,
        exchange: Option<&str>,
        queue: Option<&str>,
    ) -> Result<Vec<MqBindingInfo>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/bindings/{}", encode_segment(vhost)),
            None => "/bindings".to_string(),
        };
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        let ex_filter = exchange.filter(|s| !s.is_empty());
        let q_filter = queue.filter(|s| !s.is_empty());

        Ok(arr
            .iter()
            .filter_map(|b| {
                let info = binding_from_rmq_json(b);
                if let Some(ex) = ex_filter {
                    if info.source != ex {
                        return None;
                    }
                }
                if let Some(q) = q_filter {
                    if info.destination != q || info.destination_type != "queue" {
                        return None;
                    }
                }
                Some(info)
            })
            .collect())
    }

    async fn bind_queue(&self, ns: &NamespaceRef, binding: &MqBindingInfo) -> Result<(), String> {
        let vhost = binding
            .namespace
            .as_deref()
            .filter(|v| !v.trim().is_empty() && v.trim() != ALL_VHOSTS_NAMESPACE)
            .unwrap_or(&ns.namespace);
        let vhost = self.require_vhost(vhost)?;
        let dest_kind = if binding.destination_type == "exchange" { "e" } else { "q" };
        let path = format!(
            "/bindings/{}/e/{}/{}/{}",
            encode_segment(vhost),
            encode_segment(&binding.source),
            dest_kind,
            encode_segment(&binding.destination)
        );
        let mut body = serde_json::json!({
            "routing_key": binding.routing_key.as_deref().unwrap_or(""),
        });
        if let Some(args) = &binding.arguments {
            body["arguments"] = serde_json::json!(args);
        }
        self.request_ok(Method::POST, &path, Some(&body)).await
    }

    async fn unbind_queue(&self, ns: &NamespaceRef, binding: &MqBindingInfo) -> Result<(), String> {
        let vhost = binding
            .namespace
            .as_deref()
            .filter(|v| !v.trim().is_empty() && v.trim() != ALL_VHOSTS_NAMESPACE)
            .unwrap_or(&ns.namespace);
        let vhost = self.require_vhost(vhost)?;
        let dest_kind = if binding.destination_type == "exchange" { "e" } else { "q" };
        let list_path = format!(
            "/bindings/{}/e/{}/{}/{}",
            encode_segment(vhost),
            encode_segment(&binding.source),
            dest_kind,
            encode_segment(&binding.destination)
        );
        let existing = self.request_json(Method::GET, &list_path, None, None).await?;
        let target_rk = binding.routing_key.as_deref().unwrap_or("");
        let props_key = existing
            .as_array()
            .and_then(|arr| {
                arr.iter().find(|entry| {
                    entry.get("routing_key").and_then(|v| v.as_str()).unwrap_or("") == target_rk
                })
            })
            .and_then(|entry| entry.get("properties_key").and_then(|v| v.as_str()))
            .map(String::from)
            .unwrap_or_else(|| if target_rk.is_empty() { "~".to_string() } else { target_rk.to_string() });

        let delete_path = format!("{}/{}", list_path, encode_segment(&props_key));
        self.request_ok(Method::DELETE, &delete_path, None).await
    }

    // ---- Client Connections / Channels ----
    async fn list_client_connections(&self, ns: &NamespaceRef) -> Result<Vec<MqClientConnectionInfo>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/vhosts/{}/connections", encode_segment(vhost)),
            None => "/connections".to_string(),
        };
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().map(connection_from_rmq_json).collect())
    }

    async fn list_client_channels(
        &self,
        ns: &NamespaceRef,
        connection: Option<String>,
    ) -> Result<Vec<MqChannelInfo>, String> {
        let path = if let Some(conn) = connection.as_deref().filter(|c| !c.is_empty()) {
            format!("/connections/{}/channels", encode_segment(conn))
        } else {
            match self.effective_vhost(&ns.namespace) {
                Some(vhost) => format!("/vhosts/{}/channels", encode_segment(vhost)),
                None => "/channels".to_string(),
            }
        };
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().map(channel_from_rmq_json).collect())
    }

    async fn close_client_connection(&self, ns: &NamespaceRef, name: &str) -> Result<(), String> {
        let _ = self.require_vhost(&ns.namespace)?;
        let path = format!("/connections/{}", encode_segment(name));
        self.request_ok(Method::DELETE, &path, None).await
    }

    // ---- Users & Permissions ----
    async fn list_users(&self) -> Result<Vec<MqUserInfo>, String> {
        let resp = self.request_json(Method::GET, "/users", None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().map(user_from_rmq_json).collect())
    }

    async fn create_user(&self, name: &str, password: &str, tags: Vec<String>) -> Result<(), String> {
        let path = format!("/users/{}", encode_segment(name));
        let body = serde_json::json!({
            "password": password,
            "tags": tags.join(","),
        });
        self.request_ok(Method::PUT, &path, Some(&body)).await
    }

    async fn delete_user(&self, name: &str) -> Result<(), String> {
        let path = format!("/users/{}", encode_segment(name));
        self.request_ok(Method::DELETE, &path, None).await
    }

    async fn list_user_permissions(&self, ns: &NamespaceRef) -> Result<Vec<MqVhostPermission>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/vhosts/{}/permissions", encode_segment(vhost)),
            None => "/permissions".to_string(),
        };
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .filter_map(|p| {
                Some(MqVhostPermission {
                    user: p.get("user")?.as_str()?.to_string(),
                    vhost: p.get("vhost")?.as_str()?.to_string(),
                    configure: p.get("configure").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                    write: p.get("write").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                    read: p.get("read").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                })
            })
            .collect())
    }

    async fn grant_user_permission(
        &self,
        ns: &NamespaceRef,
        user: &str,
        configure: &str,
        write: &str,
        read: &str,
    ) -> Result<(), String> {
        let vhost = self.require_vhost(&ns.namespace)?;
        let path = format!("/permissions/{}/{}", encode_segment(vhost), encode_segment(user));
        let body = serde_json::json!({
            "configure": if configure.trim().is_empty() { ".*" } else { configure },
            "write": if write.trim().is_empty() { ".*" } else { write },
            "read": if read.trim().is_empty() { ".*" } else { read },
        });
        self.request_ok(Method::PUT, &path, Some(&body)).await
    }

    async fn revoke_user_permission(&self, ns: &NamespaceRef, user: &str) -> Result<(), String> {
        let vhost = self.require_vhost(&ns.namespace)?;
        let path = format!("/permissions/{}/{}", encode_segment(vhost), encode_segment(user));
        self.request_ok(Method::DELETE, &path, None).await
    }

    // ---- Policies ----
    async fn list_policies(&self, ns: &NamespaceRef) -> Result<Vec<MqPolicyInfo>, String> {
        let path = match self.effective_vhost(&ns.namespace) {
            Some(vhost) => format!("/policies/{}", encode_segment(vhost)),
            None => "/policies".to_string(),
        };
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr.iter().map(policy_from_rmq_json).collect())
    }

    async fn set_policy(&self, ns: &NamespaceRef, policy: &MqPolicyInfo) -> Result<(), String> {
        let vhost = self.require_vhost(&ns.namespace)?;
        let path = format!("/policies/{}/{}", encode_segment(vhost), encode_segment(&policy.name));
        let apply_to = if policy.apply_to.trim().is_empty() { "queues" } else { policy.apply_to.as_str() };
        let body = serde_json::json!({
            "pattern": policy.pattern,
            "definition": policy.definition,
            "priority": policy.priority,
            "apply-to": apply_to,
        });
        self.request_ok(Method::PUT, &path, Some(&body)).await
    }

    async fn delete_policy(&self, ns: &NamespaceRef, name: &str) -> Result<(), String> {
        let vhost = self.require_vhost(&ns.namespace)?;
        let path = format!("/policies/{}/{}", encode_segment(vhost), encode_segment(name));
        self.request_ok(Method::DELETE, &path, None).await
    }

    // ---- Subscriptions / Consumers / Peek / Purge ----
    async fn list_subscriptions(&self, topic: &TopicRef) -> Result<Vec<SubscriptionInfo>, String> {
        let consumers = self.list_consumers(topic, "").await?;
        Ok(consumers
            .into_iter()
            .map(|c| SubscriptionInfo {
                name: c.consumer_name.clone(),
                sub_type: "consumer".to_string(),
                consumers: vec![c],
                ..Default::default()
            })
            .collect())
    }

    async fn create_subscription(&self, _topic: &TopicRef, _sub: &str, _pos: ResetPosition) -> Result<(), String> {
        Err("RabbitMQ consumers are created when clients subscribe to a queue".to_string())
    }

    async fn delete_subscription(&self, _topic: &TopicRef, _sub: &str, _force: bool) -> Result<(), String> {
        Err("RabbitMQ does not support deleting subscriptions; stop the consumer client instead".to_string())
    }

    async fn skip_messages(&self, _topic: &TopicRef, _sub: &str, _count: SkipCount) -> Result<(), String> {
        Err("RabbitMQ does not support skipping messages on a subscription".to_string())
    }

    async fn reset_cursor(&self, _topic: &TopicRef, _sub: &str, _pos: ResetPosition) -> Result<(), String> {
        Err("RabbitMQ does not support resetting cursors; queues are consumed in order".to_string())
    }

    async fn clear_backlog(&self, topic: &TopicRef, _sub: &str) -> Result<(), String> {
        let vhost = self.require_vhost(&topic.namespace)?;
        let path = format!("/queues/{}/{}/contents", encode_segment(vhost), encode_segment(&topic.topic));
        self.request_ok(Method::DELETE, &path, None).await
    }

    async fn peek_messages(
        &self,
        topic: &TopicRef,
        _sub: &str,
        count: u32,
        _options: PeekMessagesOptions,
    ) -> Result<PeekMessagesResult, String> {
        let vhost = self.require_vhost(&topic.namespace)?;
        let path = format!("/queues/{}/{}/get", encode_segment(vhost), encode_segment(&topic.topic));
        let body = serde_json::json!({
            "count": count.max(1),
            "ackmode": "ack_requeue_true",
            "encoding": "base64",
        });
        let resp = self.request_json(Method::POST, &path, None, Some(&body)).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        let messages = arr.iter().enumerate().map(|(idx, m)| peeked_message_from_rmq_json(idx, m)).collect();
        Ok(PeekMessagesResult::complete(messages))
    }

    async fn expire_messages(&self, _topic: &TopicRef, _sub: &str, _expire_seconds: i64) -> Result<(), String> {
        Err("RabbitMQ does not support expiring messages on a subscription".to_string())
    }

    async fn list_producers(&self, _topic: &TopicRef) -> Result<Vec<ProducerInfo>, String> {
        Ok(Vec::new())
    }

    async fn list_consumers(&self, topic: &TopicRef, _sub: &str) -> Result<Vec<ConsumerInfo>, String> {
        let vhost = self.require_vhost(&topic.namespace)?;
        let path = format!("/consumers/{}", encode_segment(vhost));
        let resp = self.request_json(Method::GET, &path, None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();

        Ok(arr
            .into_iter()
            .filter(|c| c.get("queue").and_then(|q| q.get("name")).and_then(|n| n.as_str()) == Some(topic.topic.as_str()))
            .map(|c| {
                let tag = c.get("consumer_tag").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                let prefetch = c.get("prefetch_count").and_then(|v| v.as_i64()).unwrap_or(0);
                let peer_host = c
                    .get("channel_details")
                    .and_then(|d| d.get("peer_host"))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                let peer_port = c
                    .get("channel_details")
                    .and_then(|d| d.get("peer_port"))
                    .and_then(|v| v.as_i64());
                let address = match (peer_host.is_empty(), peer_port) {
                    (false, Some(port)) => format!("{peer_host}:{port}"),
                    (false, None) => peer_host.to_string(),
                    _ => String::new(),
                };
                ConsumerInfo {
                    consumer_name: tag,
                    msg_rate_out: 0.0,
                    msg_throughput_out: 0.0,
                    available_permits: prefetch,
                    address,
                    client_version: String::new(),
                }
            })
            .collect())
    }

    async fn unload_topic(&self, _topic: &TopicRef) -> Result<(), String> {
        Err("RabbitMQ does not support unloading queues".to_string())
    }

    // ---- Rate limits / Quotas / Retention / Topic Permissions ----
    async fn set_publish_rate(&self, _scope: &PolicyScope, _rate: PublishRate) -> Result<(), String> {
        Err("RabbitMQ does not support publish rate limits".to_string())
    }
    async fn set_dispatch_rate(&self, _scope: &PolicyScope, _rate: DispatchRate) -> Result<(), String> {
        Err("RabbitMQ does not support dispatch rate limits".to_string())
    }
    async fn set_subscribe_rate(&self, _scope: &PolicyScope, _rate: SubscribeRate) -> Result<(), String> {
        Err("RabbitMQ does not support subscribe rate limits".to_string())
    }
    async fn set_backlog_quota(&self, _scope: &PolicyScope, _quota: BacklogQuota) -> Result<(), String> {
        Err("RabbitMQ does not support backlog quotas".to_string())
    }
    async fn set_retention(&self, _scope: &PolicyScope, _retention: RetentionPolicy) -> Result<(), String> {
        Err("RabbitMQ retention is managed through queue TTL policies".to_string())
    }
    async fn get_effective_policies(&self, scope: &PolicyScope) -> Result<serde_json::Value, String> {
        let (topic_name, namespace) = match scope {
            PolicyScope::Topic { topic, namespace, .. } => (topic.clone(), namespace.clone()),
            PolicyScope::Namespace { .. } => return Err("RabbitMQ does not support namespace policies".to_string()),
        };
        let topic_ref = TopicRef { topic: topic_name, namespace, ..Default::default() };
        self.get_topic_internal_stats(&topic_ref).await
    }
    async fn grant_permission(&self, _scope: &PolicyScope, _role: &str, _actions: Vec<AuthAction>) -> Result<(), String> {
        Err("RabbitMQ permissions are managed per virtual host user".to_string())
    }
    async fn revoke_permission(&self, _scope: &PolicyScope, _role: &str) -> Result<(), String> {
        Err("RabbitMQ permissions are managed per virtual host user".to_string())
    }
    async fn list_permissions(&self, _scope: &PolicyScope) -> Result<PermissionMap, String> {
        Err("RabbitMQ permissions are managed per virtual host user".to_string())
    }

    // ---- Monitoring & Cluster ----
    async fn get_backlog(&self, topic: &TopicRef, _sub: Option<&str>) -> Result<BacklogStats, String> {
        let stats = self.get_topic_stats(topic).await?;
        Ok(BacklogStats { msg_backlog: stats.backlog_size, backlog_size: stats.backlog_size, partitions: Vec::new() })
    }

    async fn get_cluster_info(&self) -> Result<ClusterInfo, String> {
        let overview = self.request_json(Method::GET, "/overview", None, None).await?;
        let nodes = self.request_json(Method::GET, "/nodes", None, None).await?;
        let cluster_id = overview.get("cluster_name").and_then(|v| v.as_str()).map(String::from);
        let brokers: Vec<BrokerNode> = nodes
            .as_array()
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(idx, node)| BrokerNode {
                        id: idx as i32,
                        host: node.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                        port: 5672,
                        rack: None,
                        ..Default::default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let broker_count = brokers.len() as u32;
        Ok(ClusterInfo {
            cluster_id,
            broker_count,
            controller_id: None,
            controller_host: None,
            brokers,
            raw: serde_json::json!({ "overview": overview, "nodes": nodes }),
        })
    }

    async fn get_overview(&self) -> Result<MqOverviewInfo, String> {
        let v = self.request_json(Method::GET, "/overview", None, None).await?;
        let qt = v.get("queue_totals");
        let ms = v.get("message_stats");
        let ot = v.get("object_totals");
        Ok(MqOverviewInfo {
            messages_ready: qt.and_then(|o| o.get("messages_ready")).and_then(|n| n.as_i64()),
            messages_unacked: qt.and_then(|o| o.get("messages_unacknowledged")).and_then(|n| n.as_i64()),
            publish_rate: ms.and_then(|o| o.get("publish_details")).and_then(|d| d.get("rate")).and_then(|n| n.as_f64()),
            deliver_rate: ms
                .and_then(|o| o.get("deliver_get_details"))
                .and_then(|d| d.get("rate"))
                .and_then(|n| n.as_f64()),
            ack_rate: ms.and_then(|o| o.get("ack_details")).and_then(|d| d.get("rate")).and_then(|n| n.as_f64()),
            total_queues: ot.and_then(|o| o.get("queues")).and_then(|n| n.as_i64()),
            total_exchanges: ot.and_then(|o| o.get("exchanges")).and_then(|n| n.as_i64()),
            total_connections: ot.and_then(|o| o.get("connections")).and_then(|n| n.as_i64()),
            total_channels: ot.and_then(|o| o.get("channels")).and_then(|n| n.as_i64()),
            total_consumers: ot.and_then(|o| o.get("consumers")).and_then(|n| n.as_i64()),
        })
    }

    async fn list_nodes(&self) -> Result<Vec<MqNodeInfo>, String> {
        let resp = self.request_json(Method::GET, "/nodes", None, None).await?;
        let arr = resp.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .map(|n| MqNodeInfo {
                name: n.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                running: n.get("running").and_then(|v| v.as_bool()).unwrap_or(false),
                mem_used: n.get("mem_used").and_then(|v| v.as_i64()),
                mem_limit: n.get("mem_limit").and_then(|v| v.as_i64()),
                disk_free: n.get("disk_free").and_then(|v| v.as_i64()),
                fd_used: n.get("fd_used").and_then(|v| v.as_i64()),
                fd_total: n.get("fd_total").and_then(|v| v.as_i64()),
                sockets_used: n.get("sockets_used").and_then(|v| v.as_i64()),
                sockets_total: n.get("sockets_total").and_then(|v| v.as_i64()),
                uptime_ms: n.get("uptime").and_then(|v| v.as_i64()),
            })
            .collect())
    }

    async fn raw_request(&self, _req: MqRawRequest) -> Result<MqRawResponse, String> {
        Err("RabbitMQ raw admin requests are not supported".to_string())
    }

    // ---- Message Production ----
    async fn send_message(&self, req: SendMessageRequest) -> Result<SendMessageResponse, String> {
        let vhost = match req.namespace.as_deref() {
            Some(ns) => self.require_vhost(ns)?,
            None => self.default_vhost.as_str(),
        };
        let exchange = req
            .exchange
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .unwrap_or("amq.default");
        let routing_key = req
            .routing_key
            .as_deref()
            .filter(|k| !k.is_empty())
            .or(req.key.as_deref())
            .unwrap_or(req.topic.as_str());

        let mut properties = serde_json::Map::new();
        if let Some(props) = req.properties {
            for (k, v) in props {
                if k == "delivery_mode" || k == "priority" || k == "timestamp" {
                    if let Ok(num) = v.trim().parse::<i64>() {
                        properties.insert(k, serde_json::json!(num));
                        continue;
                    }
                }
                properties.insert(k, serde_json::Value::String(v));
            }
        }
        if !req.headers.is_empty() {
            properties.insert("headers".to_string(), serde_json::json!(req.headers));
        }

        let path = format!("/exchanges/{}/{}/publish", encode_segment(vhost), encode_segment(exchange));
        let body = serde_json::json!({
            "properties": serde_json::Value::Object(properties),
            "routing_key": routing_key,
            "payload": req.payload_base64.trim(),
            "payload_encoding": "base64",
        });
        let resp = self.request_json(Method::POST, &path, None, Some(&body)).await?;
        let routed = resp.get("routed").and_then(|v| v.as_bool()).unwrap_or(true);
        if !routed {
            return Err(format!(
                "Message was published to exchange '{exchange}' with routing key '{routing_key}', but no queue was bound to receive it."
            ));
        }
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        Ok(SendMessageResponse {
            topic: req.topic,
            partition: Some(0),
            offset: 0,
            timestamp: Some(now_ms.to_string()),
        })
    }
}

// ---------------------------------------------------------------------------
// Helpers & Mappers
// ---------------------------------------------------------------------------

fn encode_segment(value: &str) -> String {
    utf8_percent_encode(value, NON_ALPHANUMERIC).to_string()
}

fn extra_str<'a>(extra: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    extra.get(key).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty())
}

fn addresses(cfg: &MqAdminConfig) -> String {
    extra_str(&cfg.extra, "addresses").or_else(|| extra_str(&cfg.extra, "host")).unwrap_or("").to_string()
}

fn extra_port(extra: &serde_json::Value) -> Result<u16, String> {
    const DEFAULT_AMQP_PORT: u16 = 5672;
    match extra.get("port") {
        Some(v) if v.is_u64() => {
            let port = v.as_u64().unwrap_or(0);
            u16::try_from(port).map_err(|_| format!("RabbitMQ port {port} is out of range (0-65535)"))
        }
        Some(v) => match v.as_str() {
            Some(s) => s.trim().parse::<u16>().map_err(|_| format!("invalid RabbitMQ port '{s}'")),
            None => Err("RabbitMQ port must be a number or a numeric string".to_string()),
        },
        None => Ok(DEFAULT_AMQP_PORT),
    }
}

fn configured_management_port(cfg: &MqAdminConfig) -> Result<Option<u16>, String> {
    let Some(value) = cfg.extra.get("properties").and_then(|value| value.get("management_port")) else {
        return Ok(None);
    };
    let port = if let Some(port) = value.as_u64() {
        u16::try_from(port).map_err(|_| format!("RabbitMQ management port {port} is out of range (1-65535)"))?
    } else if let Some(port) = value.as_str() {
        port.trim().parse::<u16>().map_err(|_| format!("invalid RabbitMQ management port '{port}'"))?
    } else {
        return Err("RabbitMQ management port must be a number or a numeric string".to_string());
    };
    if port == 0 {
        return Err("RabbitMQ management port must be between 1 and 65535".to_string());
    }
    Ok(Some(port))
}

pub fn primary_amqp_endpoint(cfg: &MqAdminConfig) -> Result<(String, u16), String> {
    let address_list = addresses(cfg);
    let first = address_list
        .split(',')
        .map(str::trim)
        .find(|address| !address.is_empty())
        .ok_or("RabbitMQ addresses are empty")?;
    let parsed = reqwest::Url::parse(&format!("amqp://{first}"))
        .map_err(|error| format!("RabbitMQ address '{first}' is invalid: {error}"))?;
    let host = parsed
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or_else(|| format!("RabbitMQ address '{first}' has no host"))?;
    Ok((host.to_string(), parsed.port().unwrap_or(extra_port(&cfg.extra)?)))
}

/// Resolve the independently configured RabbitMQ Management HTTP endpoint.
pub fn management_endpoint(cfg: &MqAdminConfig) -> Result<Option<(String, u16)>, String> {
    if !cfg.admin_url.trim().is_empty() {
        let parsed = reqwest::Url::parse(cfg.admin_url.trim())
            .map_err(|error| format!("RabbitMQ Management API URL is invalid: {error}"))?;
        let host = parsed
            .host_str()
            .filter(|host| !host.is_empty())
            .ok_or("RabbitMQ Management API URL does not include a host")?;
        let port = parsed.port_or_known_default().ok_or("RabbitMQ Management API URL does not include a port")?;
        return Ok(Some((host.to_string(), port)));
    }

    let (host, amqp_port) = primary_amqp_endpoint(cfg)?;
    if let Some(port) = configured_management_port(cfg)? {
        return Ok(Some((host, port)));
    }
    let tls_enabled =
        cfg.extra.get("properties").and_then(|properties| properties.as_object()).is_some_and(|properties| {
            properties.get("ssl").and_then(|value| value.as_bool()).unwrap_or(false)
                || properties.get("tls").and_then(|value| value.as_bool()).unwrap_or(false)
        });
    let is_default_amqp_port = amqp_port == 5672 || (tls_enabled && amqp_port == 5671);
    if !is_default_amqp_port {
        return Ok(None);
    }
    Ok(Some((host, if tls_enabled { 15671 } else { 15672 })))
}

fn resolve_credentials(cfg: &MqAdminConfig) -> (String, String) {
    let basic_auth = match &cfg.auth {
        MqAuth::Basic { username, password } => Some((username.as_str(), password.as_str())),
        _ => None,
    };
    let username = extra_str(&cfg.extra, "username")
        .or_else(|| basic_auth.map(|(u, _)| u))
        .filter(|u| !u.is_empty())
        .unwrap_or("guest")
        .to_string();
    let password = extra_str(&cfg.extra, "password")
        .or_else(|| basic_auth.map(|(_, p)| p))
        .filter(|p| !p.is_empty())
        .unwrap_or("guest")
        .to_string();
    (username, password)
}

fn resolve_management_api_base(cfg: &MqAdminConfig) -> Result<String, String> {
    let mut url = if !cfg.admin_url.trim().is_empty() {
        reqwest::Url::parse(cfg.admin_url.trim())
            .map_err(|e| format!("RabbitMQ Management API URL is invalid: {e}"))?
    } else {
        let Some((host, port)) = management_endpoint(cfg)? else {
            return Err(
                "RabbitMQ Management API URL is required when using a custom AMQP port. Enter the Management URL (e.g. http://127.0.0.1:15672)."
                    .to_string(),
            );
        };
        let scheme = if port == 15671 { "https" } else { "http" };
        reqwest::Url::parse(&format!("{scheme}://{host}:{port}"))
            .map_err(|e| format!("Failed to construct RabbitMQ Management API URL: {e}"))?
    };

    if let Some(override_ep) = &cfg.management_connect_override {
        url.set_host(Some(&override_ep.host))
            .map_err(|_| format!("Invalid RabbitMQ management tunnel host: {}", override_ep.host))?;
        url.set_port(Some(override_ep.port))
            .map_err(|_| format!("Invalid RabbitMQ management tunnel port: {}", override_ep.port))?;
    }

    let base = url.as_str().trim_end_matches('/');
    if base.ends_with("/api") {
        Ok(base.to_string())
    } else {
        Ok(format!("{base}/api"))
    }
}

fn validate_vhost_for_mutation(namespace: &str) -> Result<&str, String> {
    let trimmed = namespace.trim();
    if trimmed == ALL_VHOSTS_NAMESPACE || trimmed.is_empty() || trimmed.starts_with('_') {
        return Err(format!("Virtual host operation requires a concrete virtual host name, got {namespace:?}"));
    }
    Ok(trimmed)
}

fn build_rmq_page_query(pagination: &MqListPageRequest, sort_col: &str) -> Vec<(String, String)> {
    let mut q = vec![
        ("page".to_string(), pagination.page.to_string()),
        ("page_size".to_string(), pagination.page_size.to_string()),
        ("sort".to_string(), sort_col.to_string()),
        ("sort_reverse".to_string(), pagination.sort_descending.to_string()),
        ("pagination".to_string(), "true".to_string()),
    ];
    if let Some(search) = pagination.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        q.push(("name".to_string(), search.to_string()));
        q.push(("use_regex".to_string(), "false".to_string()));
    }
    q
}

fn parse_rmq_page<T, F>(resp: &serde_json::Value, request: &MqListPageRequest, mapper: F) -> MqListPage<T>
where
    F: Fn(&serde_json::Value) -> T,
{
    if let Some(items_arr) = resp.get("items").and_then(|v| v.as_array()) {
        let items: Vec<T> = items_arr.iter().map(mapper).collect();
        let total_count = resp.get("filtered_count").or_else(|| resp.get("total_count")).and_then(|v| v.as_u64()).unwrap_or(items.len() as u64);
        let page = resp.get("page").and_then(|v| v.as_u64()).and_then(|p| u32::try_from(p).ok()).unwrap_or(request.page);
        let page_size = resp.get("page_size").and_then(|v| v.as_u64()).and_then(|s| u32::try_from(s).ok()).unwrap_or(request.page_size);
        let has_more = u64::from(page).saturating_mul(u64::from(page_size)) < total_count;
        return MqListPage { items, page, page_size, total_count, has_more };
    }
    // Fallback if broker returned a plain JSON array
    let all: Vec<T> = resp.as_array().map(|arr| arr.iter().map(mapper).collect()).unwrap_or_default();
    let total_count = all.len() as u64;
    let start = u64::from(request.page.saturating_sub(1)).saturating_mul(u64::from(request.page_size));
    let items: Vec<T> = if start >= total_count {
        Vec::new()
    } else {
        all.into_iter().skip(start as usize).take(request.page_size as usize).collect()
    };
    let has_more = start.saturating_add(items.len() as u64) < total_count;
    MqListPage { items, page: request.page, page_size: request.page_size, total_count, has_more }
}

fn topic_info_from_rmq_queue(q: &serde_json::Value) -> TopicInfo {
    let name = q.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let ms = q.get("message_stats");
    let queue_type = q
        .get("type")
        .and_then(|v| v.as_str())
        .or_else(|| q.get("arguments").and_then(|a| a.get("x-queue-type")).and_then(|v| v.as_str()))
        .map(String::from);
    let arguments = q
        .get("arguments")
        .filter(|v| v.as_object().is_some_and(|m| !m.is_empty()))
        .cloned();
    TopicInfo {
        name: name.clone(),
        short_name: name,
        partitioned: false,
        partitions: None,
        persistent: q.get("durable").and_then(|v| v.as_bool()).unwrap_or(true),
        internal: false,
        message_type: None,
        namespace: q.get("vhost").and_then(|v| v.as_str()).map(String::from),
        message_count: q.get("messages").and_then(|v| v.as_i64()),
        messages_ready: q.get("messages_ready").and_then(|v| v.as_i64()),
        messages_unacked: q.get("messages_unacknowledged").and_then(|v| v.as_i64()),
        auto_delete: q.get("auto_delete").and_then(|v| v.as_bool()),
        exclusive: q.get("exclusive").and_then(|v| v.as_bool()),
        state: q.get("state").and_then(|v| v.as_str()).map(String::from),
        queue_type,
        arguments,
        consumer_count: q.get("consumers").and_then(|v| v.as_i64()),
        publish_rate: ms.and_then(|m| m.get("publish_details")).and_then(|d| d.get("rate")).and_then(|v| v.as_f64()),
        deliver_rate: ms.and_then(|m| m.get("deliver_get_details")).and_then(|d| d.get("rate")).and_then(|v| v.as_f64()),
        ack_rate: ms.and_then(|m| m.get("ack_details")).and_then(|d| d.get("rate")).and_then(|v| v.as_f64()),
    }
}

fn topic_stats_from_rmq_queue(q: serde_json::Value) -> TopicStats {
    let ms = q.get("message_stats");
    let rates_unavailable = ms.is_none();
    let messages_ready = q.get("messages_ready").and_then(|v| v.as_i64()).unwrap_or(0);
    let messages_total = q.get("messages").and_then(|v| v.as_i64()).unwrap_or(messages_ready);
    let consumers = q.get("consumers").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let message_bytes = q.get("message_bytes").and_then(|v| v.as_i64()).unwrap_or(0);
    let publish_rate = ms
        .and_then(|m| m.get("publish_details"))
        .and_then(|d| d.get("rate"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let deliver_rate = ms
        .and_then(|m| m.get("deliver_get_details"))
        .and_then(|d| d.get("rate"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let publish_count = ms.and_then(|m| m.get("publish")).and_then(|v| v.as_i64()).unwrap_or(messages_total);
    let deliver_count = ms.and_then(|m| m.get("deliver_get")).and_then(|v| v.as_i64()).unwrap_or(0);

    TopicStats {
        msg_rate_in: publish_rate,
        msg_rate_out: deliver_rate,
        msg_throughput_in: 0.0,
        msg_throughput_out: 0.0,
        storage_size: message_bytes,
        backlog_size: messages_ready,
        msg_in_counter: publish_count,
        msg_out_counter: deliver_count,
        subscription_count: consumers,
        producer_count: 0,
        rates_unavailable,
        raw: q,
    }
}

fn exchange_from_rmq_json(e: &serde_json::Value) -> MqExchangeInfo {
    MqExchangeInfo {
        name: e.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        exchange_type: e.get("type").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        durable: e.get("durable").and_then(|v| v.as_bool()).unwrap_or(false),
        auto_delete: e.get("auto_delete").and_then(|v| v.as_bool()).unwrap_or(false),
        internal: e.get("internal").and_then(|v| v.as_bool()).unwrap_or(false),
        namespace: e.get("vhost").and_then(|v| v.as_str()).map(String::from),
    }
}

fn binding_from_rmq_json(b: &serde_json::Value) -> MqBindingInfo {
    let arguments = b
        .get("arguments")
        .and_then(|v| v.as_object())
        .filter(|m| !m.is_empty())
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    let routing_key = b
        .get("routing_key")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from);
    MqBindingInfo {
        source: b.get("source").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        destination: b.get("destination").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        destination_type: b.get("destination_type").and_then(|v| v.as_str()).unwrap_or("queue").to_string(),
        routing_key,
        arguments,
        namespace: b.get("vhost").and_then(|v| v.as_str()).map(String::from),
    }
}

fn connection_from_rmq_json(c: &serde_json::Value) -> MqClientConnectionInfo {
    MqClientConnectionInfo {
        name: c.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        user: c.get("user").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        peer_host: c.get("peer_host").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        peer_port: c.get("peer_port").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
        state: c.get("state").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        channels: c.get("channels").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        recv_rate: c.get("recv_oct_details").and_then(|d| d.get("rate")).and_then(|v| v.as_f64()),
        send_rate: c.get("send_oct_details").and_then(|d| d.get("rate")).and_then(|v| v.as_f64()),
        connected_at: c.get("connected_at").and_then(|v| v.as_i64()),
        namespace: c.get("vhost").and_then(|v| v.as_str()).map(String::from),
    }
}

fn channel_from_rmq_json(c: &serde_json::Value) -> MqChannelInfo {
    MqChannelInfo {
        name: c.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        connection_name: c
            .get("connection_details")
            .and_then(|d| d.get("name"))
            .and_then(|v| v.as_str())
            .map(String::from),
        state: c.get("state").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        prefetch: c.get("prefetch_count").and_then(|v| v.as_u64()).map(|v| v as u32),
        messages_unacked: c.get("messages_unacknowledged").and_then(|v| v.as_u64()),
        consumer_count: c.get("consumer_count").and_then(|v| v.as_u64()).map(|v| v as u32),
        namespace: c.get("vhost").and_then(|v| v.as_str()).map(String::from),
    }
}

fn user_from_rmq_json(u: &serde_json::Value) -> MqUserInfo {
    let tags = if let Some(arr) = u.get("tags").and_then(|v| v.as_array()) {
        arr.iter().filter_map(|v| v.as_str().map(String::from)).collect()
    } else if let Some(s) = u.get("tags").and_then(|v| v.as_str()) {
        s.split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect()
    } else {
        Vec::new()
    };
    MqUserInfo { name: u.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(), tags }
}

fn policy_from_rmq_json(p: &serde_json::Value) -> MqPolicyInfo {
    let definition = p
        .get("definition")
        .and_then(|v| v.as_object())
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    MqPolicyInfo {
        name: p.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        vhost: p.get("vhost").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        pattern: p.get("pattern").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        apply_to: p.get("apply-to").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        priority: p.get("priority").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
        definition,
    }
}

fn peeked_message_from_rmq_json(idx: usize, m: &serde_json::Value) -> PeekedMessage {
    let payload_encoding = m.get("payload_encoding").and_then(|v| v.as_str()).unwrap_or("string");
    let raw_payload = m.get("payload").and_then(|v| v.as_str()).unwrap_or_default();
    let (payload_base64, payload_text) = if payload_encoding == "base64" {
        let text = base64::engine::general_purpose::STANDARD
            .decode(raw_payload)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok());
        (raw_payload.to_string(), text)
    } else {
        let b64 = base64::engine::general_purpose::STANDARD.encode(raw_payload.as_bytes());
        (b64, Some(raw_payload.to_string()))
    };

    let mut properties = HashMap::new();
    let mut headers = HashMap::new();
    let mut message_id = None;
    let mut publish_time = None;

    if let Some(props) = m.get("properties").and_then(|v| v.as_object()) {
        for (k, v) in props {
            if k == "headers" {
                if let Some(hmap) = v.as_object() {
                    for (hk, hv) in hmap {
                        let hs = match hv {
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        headers.insert(hk.clone(), hs);
                    }
                }
                continue;
            }
            let s = match v {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Null => continue,
                other => other.to_string(),
            };
            if k == "message_id" {
                message_id = Some(s.clone());
            } else if k == "timestamp" {
                publish_time = Some(s.clone());
            }
            properties.insert(k.clone(), s);
        }
    }

    if let Some(exchange) = m.get("exchange").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        properties.insert("exchange".to_string(), exchange.to_string());
    }
    if let Some(redelivered) = m.get("redelivered").and_then(|v| v.as_bool()) {
        properties.insert("redelivered".to_string(), redelivered.to_string());
    }

    PeekedMessage {
        position: (idx + 1) as u32,
        message_id,
        key: m.get("routing_key").and_then(|v| v.as_str()).map(String::from),
        publish_time,
        event_time: None,
        properties,
        headers,
        payload_base64,
        payload_text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rmq_config(vhost: &str, admin_url: &str) -> MqAdminConfig {
        MqAdminConfig {
            system_kind: MqSystemKind::RabbitMq,
            admin_url: admin_url.to_string(),
            auth: MqAuth::Basic {
                username: "dbx_admin".to_string(),
                password: "DbxMqAdmin_2026".to_string(),
            },
            tls_skip_verify: false,
            tls: None,
            pinned_version: None,
            token_signing: None,
            connect_override: None,
            management_connect_override: None,
            socks_proxy: None,
            query_timeout_secs: 15,
            connect_timeout_secs: 5,
            extra: serde_json::json!({
                "addresses": "127.0.0.1:5672",
                "virtualHost": vhost
            }),
        }
    }

    #[test]
    fn resolves_management_api_base_from_url_and_amqp_default() {
        let with_url = rmq_config("shopflow", "http://127.0.0.1:15672");
        assert_eq!(resolve_management_api_base(&with_url).unwrap(), "http://127.0.0.1:15672/api");

        let with_proxy = rmq_config("shopflow", "https://proxy.local/rmq/");
        assert_eq!(resolve_management_api_base(&with_proxy).unwrap(), "https://proxy.local/rmq/api");

        let derived = rmq_config("/", "");
        assert_eq!(resolve_management_api_base(&derived).unwrap(), "http://127.0.0.1:15672/api");
    }

    /// Live integration smoke test against `examples/` RabbitMQ 3.13 broker.
    /// Run with: `cargo test -p dbx-admin --features mq-admin live_rabbitmq_example_broker_smoke -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_rabbitmq_example_broker_smoke() {
        let admin = RabbitMqAdmin::new(rmq_config("shopflow", "http://127.0.0.1:15672"))
            .await
            .expect("connect to local RabbitMQ");

        let info = admin.test_connection().await.expect("test_connection");
        assert_eq!(info.system_kind, MqSystemKind::RabbitMq);
        assert_eq!(info.resolved_profile, "rabbitmq-native");
        println!("RabbitMQ version={:?} extra={:?}", info.server_version, info.extra);

        let vhosts = admin.list_namespaces("").await.expect("list_namespaces");
        assert!(vhosts.iter().any(|v| v.namespace == "shopflow"));

        let ns = NamespaceRef { tenant: String::new(), namespace: "shopflow".to_string() };
        let queues = admin.list_topics(&ns, ListTopicsOpts::default()).await.expect("list_topics");
        let qnames: Vec<&str> = queues.iter().map(|q| q.name.as_str()).collect();
        println!("queues: {qnames:?}");
        assert!(qnames.contains(&"orders.created"));
        assert!(qnames.contains(&"payments.process"));

        let page = admin
            .list_topics_page(&ns, ListTopicsOpts::default(), MqListPageRequest { page: 1, page_size: 3, ..Default::default() })
            .await
            .expect("list_topics_page");
        assert_eq!(page.items.len(), 3);
        assert!(page.total_count >= 6);
        assert!(page.has_more);

        let exchanges = admin.list_exchanges(&ns).await.expect("list_exchanges");
        assert!(exchanges.iter().any(|e| e.name == "shopflow.orders"));

        let bindings = admin.list_bindings(&ns, Some("shopflow.orders"), None).await.expect("list_bindings");
        assert!(bindings.iter().any(|b| b.destination == "orders.created"));

        let policies = admin.list_policies(&ns).await.expect("list_policies");
        assert!(policies.iter().any(|p| p.name == "shopflow-dlx-policy"));

        let users = admin.list_users().await.expect("list_users");
        assert!(users.iter().any(|u| u.name == "dbx_admin"));

        let perms = admin.list_user_permissions(&ns).await.expect("list_user_permissions");
        assert!(perms.iter().any(|p| p.user == "dbx_app"));

        let overview = admin.get_overview().await.expect("get_overview");
        assert!(overview.total_queues.unwrap_or(0) >= 6);
        let nodes = admin.list_nodes().await.expect("list_nodes");
        assert!(!nodes.is_empty());

        let orders_q = TopicRef { namespace: "shopflow".into(), topic: "orders.created".into(), ..Default::default() };
        let peek = admin.peek_messages(&orders_q, "", 5, PeekMessagesOptions::default()).await.expect("peek_messages");
        assert!(!peek.messages.is_empty());
        assert!(peek.messages[0].payload_text.as_deref().unwrap_or("").contains("ORD-2026-10005"));

        // Create temp queue -> publish -> peek -> purge -> delete
        let temp_name = format!("dbx.smoke.{}", uuid::Uuid::new_v4().simple());
        let temp_q = TopicRef { namespace: "shopflow".into(), topic: temp_name.clone(), ..Default::default() };
        admin.create_topic(&temp_q, None).await.expect("create_topic");
        admin
            .send_message(SendMessageRequest {
                topic: temp_name.clone(),
                key: None,
                payload_base64: base64::engine::general_purpose::STANDARD.encode(b"hello-native-rabbitmq"),
                payload_text: None,
                headers: HashMap::from([("x-source".into(), "dbx-test".into())]),
                properties: Some(HashMap::from([("content_type".into(), "text/plain".into())])),
                partition: None,
                exchange: None,
                routing_key: Some(temp_name.clone()),
                namespace: Some("shopflow".into()),
            })
            .await
            .expect("send_message");

        let peek_temp = admin.peek_messages(&temp_q, "", 5, PeekMessagesOptions::default()).await.expect("peek temp");
        assert_eq!(peek_temp.messages.len(), 1);
        assert_eq!(peek_temp.messages[0].payload_text.as_deref(), Some("hello-native-rabbitmq"));
        assert_eq!(peek_temp.messages[0].headers.get("x-source").map(String::as_str), Some("dbx-test"));

        admin.clear_backlog(&temp_q, "").await.expect("clear_backlog");
        admin.delete_topic(&temp_q, false).await.expect("delete_topic");

        // Verify friendly error on non-existent vhost (like `/shopflow` instead of `shopflow`)
        let bad = RabbitMqAdmin::new(rmq_config("/shopflow", "http://127.0.0.1:15672")).await;
        let err = bad.err().expect("missing vhost should error");
        assert!(err.contains("Available virtual hosts"), "unexpected error: {err}");
        println!("ALL LIVE RABBITMQ SMOKE CHECKS PASSED!");
    }
}
