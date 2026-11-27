//! Native pure-Rust Apache Kafka admin adapter built on `kafka-protocol`.
//!
//! Replaces the external Java `KafkaAgent` sidecar so DBX connects directly to
//! Kafka brokers with zero external runtimes or driver downloads.
//! Supports PLAINTEXT, SASL_PLAINTEXT (PLAIN, SCRAM-SHA-256, SCRAM-SHA-512),
//! SSL, and SASL_SSL (custom CA, mTLS, or `tls_skip_verify`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use base64::Engine as _;
use bytes::{Buf, BufMut, Bytes, BytesMut};
use hmac::{Hmac, Mac};
use kafka_protocol::error::ParseResponseErrorCode;
use kafka_protocol::messages::create_acls_request::AclCreation;
use kafka_protocol::messages::create_partitions_request::CreatePartitionsTopic;
use kafka_protocol::messages::create_topics_request::CreatableTopic;
use kafka_protocol::messages::delete_acls_request::DeleteAclsFilter;
use kafka_protocol::messages::describe_configs_request::DescribeConfigsResource;
use kafka_protocol::messages::describe_producers_request::TopicRequest as DescribeProducersTopicRequest;
use kafka_protocol::messages::fetch_request::{FetchPartition, FetchTopic};
use kafka_protocol::messages::incremental_alter_configs_request::{AlterConfigsResource, AlterableConfig};
use kafka_protocol::messages::list_offsets_request::{ListOffsetsPartition, ListOffsetsTopic};
use kafka_protocol::messages::metadata_request::MetadataRequestTopic;
use kafka_protocol::messages::offset_commit_request::{OffsetCommitRequestPartition, OffsetCommitRequestTopic};
use kafka_protocol::messages::produce_request::{PartitionProduceData, TopicProduceData};
use kafka_protocol::messages::{
    ApiKey, ApiVersionsRequest, ApiVersionsResponse, BrokerId, CreateAclsRequest, CreatePartitionsRequest,
    CreateTopicsRequest, DeleteAclsRequest, DeleteGroupsRequest, DeleteTopicsRequest, DescribeAclsRequest,
    DescribeConfigsRequest, DescribeGroupsRequest, DescribeProducersRequest, FetchRequest, FindCoordinatorRequest,
    GroupId, IncrementalAlterConfigsRequest, ListGroupsRequest, ListOffsetsRequest, MetadataRequest, MetadataResponse,
    OffsetCommitRequest, OffsetFetchRequest, ProduceRequest, RequestHeader, ResponseHeader, SaslAuthenticateRequest,
    SaslHandshakeRequest, TopicName,
};
use kafka_protocol::protocol::{Decodable, Encodable, HeaderVersion, Request, StrBytes};
use kafka_protocol::records::{
    Compression, Record, RecordBatchDecoder, RecordBatchEncoder, RecordEncodeOptions, TimestampType,
    NO_PARTITION_LEADER_EPOCH, NO_PRODUCER_EPOCH, NO_PRODUCER_ID, NO_SEQUENCE,
};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as RustlsError, RootCertStore, SignatureScheme};
use sha2::{Digest, Sha256, Sha512};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::mq::auth::MqAuth;
use crate::mq::config::MqAdminConfig;
use crate::mq::port::MessageQueueAdmin;
use crate::mq::types::*;

const CLIENT_ID: &str = "dbx-kafka-native";
const RESOURCE_TYPE_TOPIC: i8 = 2;
const RESOURCE_TYPE_BROKER: i8 = 4;
const ACL_RESOURCE_TYPE_TOPIC: i8 = 2;
const ACL_PATTERN_LITERAL: i8 = 3;
const ACL_PATTERN_ANY: i8 = 1;
const ACL_OP_ANY: i8 = 1;
const ACL_OP_ALL: i8 = 2;
const ACL_OP_READ: i8 = 3;
const ACL_OP_WRITE: i8 = 4;
const ACL_PERM_ANY: i8 = 1;
const ACL_PERM_ALLOW: i8 = 3;
const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const LIST_OFFSETS_EARLIEST: i64 = -2;
const LIST_OFFSETS_LATEST: i64 = -1;

const NATIVE_KAFKA_CAPABILITIES: MqCapabilities = MqCapabilities {
    supports_list_topics: true,
    supports_create_topic: true,
    supports_delete_topic: true,
    supports_topic_stats: true,
    supports_broker_admin: true,
    supports_producer_listing: true,
    supports_tenants: false,
    supports_namespaces: false,
    supports_partitioned_topics: true,
    supports_subscriptions: true,
    supports_create_subscription: false,
    supports_reset_cursor: true,
    supports_skip_messages: false,
    supports_clear_backlog: true,
    supports_peek_messages: true,
    supports_expire_messages: false,
    supports_rate_limits: false,
    supports_backlog_quota: false,
    supports_retention: true,
    supports_permissions: true,
    supports_geo_replication: false,
    supports_token_management: false,
    supports_raw_admin_api: false,
    supports_send_message: true,
    supports_message_query: false,
    supports_dlq: false,
    supports_message_trace: false,
    supports_exchanges: false,
    supports_client_connections: false,
    supports_user_permissions: false,
    supports_policies: false,
    supports_cluster_monitoring: false,
};

trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncStream for T {}

#[derive(Debug, Clone)]
struct KafkaConnectionSettings {
    bootstrap_servers: Vec<(String, u16)>,
    security_protocol: String,
    sasl_mechanism: String,
    sasl_username: String,
    sasl_password: String,
    use_tls: bool,
    use_sasl: bool,
    tls_skip_verify: bool,
    ca_cert_path: Option<String>,
    client_cert_path: Option<String>,
    client_key_path: Option<String>,
    connect_override: Option<(String, u16)>,
    connect_timeout: Duration,
    request_timeout: Duration,
}

impl KafkaConnectionSettings {
    fn from_config(cfg: &MqAdminConfig) -> Result<Self, String> {
        let extra = &cfg.extra;
        let raw_bootstrap = extra
            .get("bootstrapServers")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if raw_bootstrap.is_empty() {
            return Err("Kafka bootstrap servers must not be empty".to_string());
        }
        let bootstrap_servers = parse_bootstrap_servers(raw_bootstrap)?;

        let basic_auth = match &cfg.auth {
            MqAuth::Basic { username, password } => Some((username.as_str(), password.as_str())),
            _ => None,
        };
        let sasl_username = extra_non_empty(extra, "saslUsername")
            .or_else(|| basic_auth.map(|(u, _)| u))
            .unwrap_or("")
            .to_string();
        let sasl_password = extra_non_empty(extra, "saslPassword")
            .or_else(|| basic_auth.map(|(_, p)| p))
            .unwrap_or("")
            .to_string();
        let sasl_mechanism = extra_non_empty(extra, "saslMechanism")
            .unwrap_or(if basic_auth.is_some() || !sasl_username.is_empty() { "PLAIN" } else { "" })
            .to_ascii_uppercase();
        let security_protocol = extra_non_empty(extra, "securityProtocol")
            .unwrap_or(if !sasl_mechanism.is_empty() { "SASL_PLAINTEXT" } else { "PLAINTEXT" })
            .to_ascii_uppercase();

        let use_tls = matches!(security_protocol.as_str(), "SSL" | "SASL_SSL");
        let use_sasl = matches!(security_protocol.as_str(), "SASL_PLAINTEXT" | "SASL_SSL");
        if use_sasl && sasl_mechanism.is_empty() {
            return Err(format!("Security protocol {security_protocol} requires a SASL mechanism"));
        }

        let (ca_cert_path, client_cert_path, client_key_path) = match &cfg.tls {
            Some(tls) => (
                non_empty_owned(&tls.ca_cert_path),
                non_empty_owned(&tls.client_cert_path),
                non_empty_owned(&tls.client_key_path),
            ),
            None => (None, None, None),
        };

        let connect_override = cfg.connect_override.as_ref().map(|o| (o.host.clone(), o.port));
        let connect_timeout = cfg.connect_timeout();
        let request_timeout = cfg.rpc_timeout().unwrap_or(Duration::from_secs(30));

        Ok(Self {
            bootstrap_servers,
            security_protocol,
            sasl_mechanism,
            sasl_username,
            sasl_password,
            use_tls,
            use_sasl,
            tls_skip_verify: cfg.tls_skip_verify,
            ca_cert_path,
            client_cert_path,
            client_key_path,
            connect_override,
            connect_timeout,
            request_timeout,
        })
    }
}

struct BrokerConn {
    stream: Box<dyn AsyncStream>,
    correlation_id: i32,
    api_versions: HashMap<i16, (i16, i16)>,
    request_timeout: Duration,
}

impl BrokerConn {
    async fn connect(settings: &KafkaConnectionSettings, host: &str, port: u16) -> Result<Self, String> {
        let (dial_host, dial_port) = match &settings.connect_override {
            Some((override_host, override_port)) => (override_host.as_str(), *override_port),
            None => (host, port),
        };

        let tcp = tokio::time::timeout(settings.connect_timeout, TcpStream::connect((dial_host, dial_port)))
            .await
            .map_err(|_| format!("Timed out connecting to Kafka broker {dial_host}:{dial_port}"))?
            .map_err(|e| format!("Failed to connect to Kafka broker {dial_host}:{dial_port}: {e}"))?;
        let _ = tcp.set_nodelay(true);

        let stream: Box<dyn AsyncStream> = if settings.use_tls {
            let tls_config = build_tls_config(settings)?;
            let connector = TlsConnector::from(Arc::new(tls_config));
            let server_name = ServerName::try_from(host.to_string())
                .map_err(|_| format!("Invalid Kafka TLS server name: {host}"))?;
            let tls_stream = tokio::time::timeout(settings.connect_timeout, connector.connect(server_name, tcp))
                .await
                .map_err(|_| format!("TLS handshake timed out with Kafka broker {host}:{port}"))?
                .map_err(|e| format!("TLS handshake failed with Kafka broker {host}:{port}: {e}"))?;
            Box::new(tls_stream)
        } else {
            Box::new(tcp)
        };

        let mut conn = Self {
            stream,
            correlation_id: 1,
            api_versions: HashMap::new(),
            request_timeout: settings.request_timeout,
        };

        conn.negotiate_api_versions().await?;
        if settings.use_sasl {
            conn.authenticate_sasl(settings).await?;
        }

        Ok(conn)
    }

    async fn connect_any(settings: &KafkaConnectionSettings) -> Result<Self, String> {
        let mut last_err = String::from("No Kafka bootstrap servers configured");
        for (host, port) in &settings.bootstrap_servers {
            match Self::connect(settings, host, *port).await {
                Ok(conn) => return Ok(conn),
                Err(err) => last_err = err,
            }
        }
        Err(last_err)
    }

    fn pick_version(&self, api_key: ApiKey, min_supported: i16, max_supported: i16) -> Result<i16, String> {
        let key = api_key as i16;
        let Some(&(broker_min, broker_max)) = self.api_versions.get(&key) else {
            return Err(format!("Kafka broker does not support API {api_key:?} (key {key})"));
        };
        let low = min_supported.max(broker_min);
        let high = max_supported.min(broker_max);
        if low > high {
            return Err(format!(
                "Incompatible Kafka protocol version for {api_key:?}: client supports {min_supported}..={max_supported}, broker supports {broker_min}..={broker_max}"
            ));
        }
        Ok(high)
    }

    async fn negotiate_api_versions(&mut self) -> Result<(), String> {
        let mut req = ApiVersionsRequest::default();
        req.client_software_name = StrBytes::from_static_str(CLIENT_ID);
        req.client_software_version = StrBytes::from_static_str("1.0.0");

        let resp: ApiVersionsResponse = match self.send_raw(ApiKey::ApiVersions as i16, 3, &req).await {
            Ok(resp) if resp.error_code == 0 => resp,
            Ok(resp) if resp.error_code == 35 => {
                // UNSUPPORTED_VERSION -> fall back to v0
                self.send_raw(ApiKey::ApiVersions as i16, 0, &ApiVersionsRequest::default()).await?
            }
            Ok(resp) => return Err(format!("Kafka ApiVersions failed: {}", kafka_error_string(resp.error_code, None))),
            Err(_) => {
                // Older brokers may reject v3 flexible header cleanly or close; retry v0 on same stream if possible
                self.send_raw(ApiKey::ApiVersions as i16, 0, &ApiVersionsRequest::default()).await?
            }
        };

        if resp.error_code != 0 {
            return Err(format!("Kafka ApiVersions failed: {}", kafka_error_string(resp.error_code, None)));
        }

        self.api_versions.clear();
        for entry in resp.api_keys {
            self.api_versions.insert(entry.api_key, (entry.min_version, entry.max_version));
        }
        Ok(())
    }

    async fn authenticate_sasl(&mut self, settings: &KafkaConnectionSettings) -> Result<(), String> {
        let mechanism = settings.sasl_mechanism.as_str();
        if !matches!(mechanism, "PLAIN" | "SCRAM-SHA-256" | "SCRAM-SHA-512") {
            return Err(format!(
                "Unsupported Kafka SASL mechanism '{mechanism}'. Supported mechanisms: PLAIN, SCRAM-SHA-256, SCRAM-SHA-512."
            ));
        }

        let hs_version = self.pick_version(ApiKey::SaslHandshake, 0, 1)?;
        let mut hs_req = SaslHandshakeRequest::default();
        hs_req.mechanism = StrBytes::from_string(mechanism.to_string());
        let hs_resp = self.send_request(hs_version, &hs_req).await?;
        if hs_resp.error_code != 0 {
            let supported: Vec<String> = hs_resp.mechanisms.iter().map(|m| m.to_string()).collect();
            return Err(format!(
                "Kafka SASL handshake failed for mechanism '{}': {} (broker supports: {})",
                mechanism,
                kafka_error_string(hs_resp.error_code, None),
                supported.join(", ")
            ));
        }

        let auth_version = self.pick_version(ApiKey::SaslAuthenticate, 0, 2)?;
        match mechanism {
            "PLAIN" => {
                let mut token = BytesMut::new();
                token.put_u8(0);
                token.put_slice(settings.sasl_username.as_bytes());
                token.put_u8(0);
                token.put_slice(settings.sasl_password.as_bytes());

                let mut req = SaslAuthenticateRequest::default();
                req.auth_bytes = token.freeze();
                let resp = self.send_request(auth_version, &req).await?;
                if resp.error_code != 0 {
                    return Err(format!(
                        "Kafka SASL PLAIN authentication failed: {}",
                        kafka_error_string(resp.error_code, resp.error_message.as_ref())
                    ));
                }
            }
            "SCRAM-SHA-256" => {
                self.authenticate_scram(auth_version, &settings.sasl_username, &settings.sasl_password, false).await?;
            }
            "SCRAM-SHA-512" => {
                self.authenticate_scram(auth_version, &settings.sasl_username, &settings.sasl_password, true).await?;
            }
            _ => unreachable!(),
        }

        Ok(())
    }

    async fn authenticate_scram(
        &mut self,
        auth_version: i16,
        username: &str,
        password: &str,
        sha512: bool,
    ) -> Result<(), String> {
        let mut nonce_bytes = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let client_nonce = base64::engine::general_purpose::STANDARD.encode(nonce_bytes);
        let escaped_user = username.replace('=', "=3D").replace(',', "=2C");
        let client_first_bare = format!("n={escaped_user},r={client_nonce}");
        let client_first = format!("n,,{client_first_bare}");

        let mut req1 = SaslAuthenticateRequest::default();
        req1.auth_bytes = Bytes::from(client_first.into_bytes());
        let resp1 = self.send_request(auth_version, &req1).await?;
        if resp1.error_code != 0 {
            return Err(format!(
                "Kafka SASL SCRAM authentication failed: {}",
                kafka_error_string(resp1.error_code, resp1.error_message.as_ref())
            ));
        }

        let server_first = String::from_utf8(resp1.auth_bytes.to_vec())
            .map_err(|_| "Invalid UTF-8 in Kafka SCRAM server-first message".to_string())?;
        let mut server_nonce = None;
        let mut salt_b64 = None;
        let mut iterations = None;
        for part in server_first.split(',') {
            if let Some(v) = part.strip_prefix("r=") {
                server_nonce = Some(v);
            } else if let Some(v) = part.strip_prefix("s=") {
                salt_b64 = Some(v);
            } else if let Some(v) = part.strip_prefix("i=") {
                iterations = v.parse::<u32>().ok();
            }
        }
        let server_nonce = server_nonce.ok_or("Missing nonce in Kafka SCRAM server-first message")?;
        if !server_nonce.starts_with(&client_nonce) {
            return Err("Kafka SCRAM server nonce does not match client nonce".to_string());
        }
        let salt = base64::engine::general_purpose::STANDARD
            .decode(salt_b64.ok_or("Missing salt in Kafka SCRAM server-first message")?)
            .map_err(|e| format!("Invalid base64 salt in Kafka SCRAM response: {e}"))?;
        let iterations = iterations.ok_or("Missing iteration count in Kafka SCRAM server-first message")?;

        let client_final_without_proof = format!("c=biws,r={server_nonce}");
        let auth_message = format!("{client_first_bare},{server_first},{client_final_without_proof}");

        let (proof_b64, expected_server_sig) = if sha512 {
            let mut salted = [0u8; 64];
            pbkdf2_hmac::<Sha512>(password.as_bytes(), &salt, iterations, &mut salted);
            let client_key = hmac_sha512(&salted, b"Client Key");
            let stored_key = Sha512::digest(&client_key);
            let client_sig = hmac_sha512(&stored_key, auth_message.as_bytes());
            let proof: Vec<u8> = client_key.iter().zip(client_sig.iter()).map(|(a, b)| a ^ b).collect();
            let server_key = hmac_sha512(&salted, b"Server Key");
            let server_sig = hmac_sha512(&server_key, auth_message.as_bytes());
            (
                base64::engine::general_purpose::STANDARD.encode(proof),
                base64::engine::general_purpose::STANDARD.encode(server_sig),
            )
        } else {
            let mut salted = [0u8; 32];
            pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, iterations, &mut salted);
            let client_key = hmac_sha256(&salted, b"Client Key");
            let stored_key = Sha256::digest(&client_key);
            let client_sig = hmac_sha256(&stored_key, auth_message.as_bytes());
            let proof: Vec<u8> = client_key.iter().zip(client_sig.iter()).map(|(a, b)| a ^ b).collect();
            let server_key = hmac_sha256(&salted, b"Server Key");
            let server_sig = hmac_sha256(&server_key, auth_message.as_bytes());
            (
                base64::engine::general_purpose::STANDARD.encode(proof),
                base64::engine::general_purpose::STANDARD.encode(server_sig),
            )
        };

        let client_final = format!("{client_final_without_proof},p={proof_b64}");
        let mut req2 = SaslAuthenticateRequest::default();
        req2.auth_bytes = Bytes::from(client_final.into_bytes());
        let resp2 = self.send_request(auth_version, &req2).await?;
        if resp2.error_code != 0 {
            return Err(format!(
                "Kafka SASL SCRAM authentication failed: {}",
                kafka_error_string(resp2.error_code, resp2.error_message.as_ref())
            ));
        }

        let server_final = String::from_utf8(resp2.auth_bytes.to_vec())
            .map_err(|_| "Invalid UTF-8 in Kafka SCRAM server-final message".to_string())?;
        if let Some(err) = server_final.strip_prefix("e=") {
            return Err(format!("Kafka SASL SCRAM server rejected credentials: {err}"));
        }
        let server_sig = server_final
            .split(',')
            .find_map(|p| p.strip_prefix("v="))
            .ok_or("Missing server signature in Kafka SCRAM server-final message")?;
        if server_sig != expected_server_sig {
            return Err("Kafka SASL SCRAM server signature verification failed".to_string());
        }
        Ok(())
    }

    async fn send_request<R: Request>(&mut self, version: i16, req: &R) -> Result<R::Response, String> {
        self.send_raw(R::KEY, version, req).await
    }

    async fn send_raw<R: Request>(&mut self, api_key: i16, version: i16, req: &R) -> Result<R::Response, String> {
        let corr_id = self.correlation_id;
        self.correlation_id = self.correlation_id.wrapping_add(1).max(1);

        let mut header = RequestHeader::default();
        header.request_api_key = api_key;
        header.request_api_version = version;
        header.correlation_id = corr_id;
        header.client_id = Some(StrBytes::from_static_str(CLIENT_ID));

        let req_header_version = R::header_version(version);
        let mut payload = BytesMut::with_capacity(256);
        header
            .encode(&mut payload, req_header_version)
            .map_err(|e| format!("Failed to encode Kafka request header: {e}"))?;
        req.encode(&mut payload, version).map_err(|e| format!("Failed to encode Kafka request body: {e}"))?;

        let frame_len = i32::try_from(payload.len())
            .map_err(|_| "Kafka request payload exceeds maximum frame length".to_string())?;
        let mut frame = BytesMut::with_capacity(4 + payload.len());
        frame.put_i32(frame_len);
        frame.put_slice(&payload);

        tokio::time::timeout(self.request_timeout, async {
            self.stream.write_all(&frame).await.map_err(|e| format!("Kafka write failed: {e}"))?;
            self.stream.flush().await.map_err(|e| format!("Kafka flush failed: {e}"))?;

            let mut len_buf = [0u8; 4];
            self.stream.read_exact(&mut len_buf).await.map_err(|e| format!("Kafka read failed: {e}"))?;
            let resp_len = i32::from_be_bytes(len_buf);
            if resp_len <= 0 || (resp_len as usize) > MAX_FRAME_BYTES {
                return Err(format!("Invalid Kafka response frame length: {resp_len}"));
            }
            let mut body = vec![0u8; resp_len as usize];
            self.stream.read_exact(&mut body).await.map_err(|e| format!("Kafka read body failed: {e}"))?;
            Ok::<Bytes, String>(Bytes::from(body))
        })
        .await
        .map_err(|_| format!("Kafka request timed out after {}s", self.request_timeout.as_secs()))?
        .and_then(|mut buf| {
            let resp_header_version = R::Response::header_version(version);
            let resp_header = ResponseHeader::decode(&mut buf, resp_header_version)
                .map_err(|e| format!("Failed to decode Kafka response header: {e}"))?;
            if resp_header.correlation_id != corr_id {
                return Err(format!(
                    "Kafka correlation id mismatch: expected {corr_id}, got {}",
                    resp_header.correlation_id
                ));
            }
            R::Response::decode(&mut buf, version).map_err(|e| format!("Failed to decode Kafka response body: {e}"))
        })
    }

    async fn fetch_metadata(&mut self, topics: Option<Vec<String>>) -> Result<MetadataResponse, String> {
        let version = self.pick_version(ApiKey::Metadata, 1, 9)?;
        let mut req = MetadataRequest::default();
        req.allow_auto_topic_creation = false;
        req.topics = topics.map(|names| {
            names
                .into_iter()
                .map(|name| {
                    let mut t = MetadataRequestTopic::default();
                    t.name = Some(TopicName(StrBytes::from_string(name)));
                    t
                })
                .collect()
        });
        self.send_request(version, &req).await
    }

    async fn list_offsets(
        &mut self,
        topic: &str,
        partitions: &[i32],
        timestamp: i64,
    ) -> Result<HashMap<i32, (i64, i64)>, String> {
        let version = self.pick_version(ApiKey::ListOffsets, 1, 5)?;
        let mut req = ListOffsetsRequest::default();
        req.replica_id = BrokerId(-1);
        req.isolation_level = 0;
        let mut t = ListOffsetsTopic::default();
        t.name = TopicName(StrBytes::from_string(topic.to_string()));
        t.partitions = partitions
            .iter()
            .map(|&p| {
                let mut lp = ListOffsetsPartition::default();
                lp.partition_index = p;
                lp.current_leader_epoch = -1;
                lp.timestamp = timestamp;
                lp
            })
            .collect();
        req.topics.push(t);

        let resp = self.send_request(version, &req).await?;
        let mut out = HashMap::new();
        for tr in resp.topics {
            for pr in tr.partitions {
                if pr.error_code != 0 {
                    return Err(format!(
                        "Kafka ListOffsets failed for {}[{}]: {}",
                        topic,
                        pr.partition_index,
                        kafka_error_string(pr.error_code, None)
                    ));
                }
                out.insert(pr.partition_index, (pr.offset, pr.timestamp));
            }
        }
        Ok(out)
    }

    async fn describe_configs(&mut self, resource_type: i8, resource_name: &str) -> Result<serde_json::Value, String> {
        let version = self.pick_version(ApiKey::DescribeConfigs, 0, 4)?;
        let mut req = DescribeConfigsRequest::default();
        let mut res = DescribeConfigsResource::default();
        res.resource_type = resource_type;
        res.resource_name = StrBytes::from_string(resource_name.to_string());
        res.configuration_keys = None;
        req.resources.push(res);

        let resp = self.send_request(version, &req).await?;
        let mut configs = serde_json::Map::new();
        for item in resp.results {
            if item.error_code != 0 {
                return Err(format!(
                    "Kafka DescribeConfigs failed for {resource_name}: {}",
                    kafka_error_string(item.error_code, item.error_message.as_ref())
                ));
            }
            for entry in item.configs {
                let val = entry.value.as_ref().map(|v| serde_json::Value::String(v.to_string())).unwrap_or(serde_json::Value::Null);
                let source = config_source_label(entry.config_source);
                configs.insert(
                    entry.name.to_string(),
                    serde_json::json!({
                        "value": val,
                        "source": source,
                        "isSensitive": entry.is_sensitive,
                        "isReadOnly": entry.read_only,
                        "isDefault": entry.config_source == 5,
                    }),
                );
            }
        }
        Ok(serde_json::Value::Object(configs))
    }

    async fn find_group_coordinator(&mut self, group_id: &str) -> Result<(i32, String, u16), String> {
        let version = self.pick_version(ApiKey::FindCoordinator, 0, 3)?;
        let mut req = FindCoordinatorRequest::default();
        req.key = StrBytes::from_string(group_id.to_string());
        req.key_type = 0; // GROUP
        let resp = self.send_request(version, &req).await?;
        if resp.error_code != 0 {
            return Err(format!(
                "Kafka FindCoordinator failed for group '{group_id}': {}",
                kafka_error_string(resp.error_code, resp.error_message.as_ref())
            ));
        }
        let port = u16::try_from(resp.port).map_err(|_| format!("Invalid coordinator port {}", resp.port))?;
        Ok((resp.node_id.0, resp.host.to_string(), port))
    }
}

/// Native pure-Rust Kafka admin adapter implementing [`MessageQueueAdmin`].
pub struct KafkaAdmin {
    settings: KafkaConnectionSettings,
}

impl KafkaAdmin {
    pub async fn new(cfg: MqAdminConfig) -> Result<Self, String> {
        let settings = KafkaConnectionSettings::from_config(&cfg)?;
        // Validate initial TCP/TLS/SASL handshake right away so connect errors surface immediately.
        let mut conn = BrokerConn::connect_any(&settings).await?;
        let _ = conn.fetch_metadata(Some(Vec::new())).await?;
        log::info!(
            "Kafka native adapter connected ({}, protocol={})",
            settings
                .bootstrap_servers
                .iter()
                .map(|(h, p)| format!("{h}:{p}"))
                .collect::<Vec<_>>()
                .join(","),
            settings.security_protocol
        );
        Ok(Self { settings })
    }

    async fn connect_any(&self) -> Result<BrokerConn, String> {
        BrokerConn::connect_any(&self.settings).await
    }

    async fn connect_broker(&self, host: &str, port: u16) -> Result<BrokerConn, String> {
        if self.settings.connect_override.is_some() {
            return self.connect_any().await;
        }
        match BrokerConn::connect(&self.settings, host, port).await {
            Ok(conn) => Ok(conn),
            Err(primary_err) => {
                // Single-broker Docker setups sometimes advertise an internal hostname; fall back to bootstrap.
                if self.settings.bootstrap_servers.len() == 1 {
                    self.connect_any().await.map_err(|_| primary_err)
                } else {
                    Err(primary_err)
                }
            }
        }
    }

    async fn broker_endpoints(&self) -> Result<(MetadataResponse, HashMap<i32, (String, u16)>), String> {
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(None).await?;
        let map = broker_map_from_metadata(&meta);
        Ok((meta, map))
    }

    async fn topic_partition_offsets(
        &self,
        topic: &str,
        partitions: &[(i32, i32)],
        broker_map: &HashMap<i32, (String, u16)>,
        timestamp: i64,
    ) -> Result<HashMap<i32, (i64, i64)>, String> {
        let mut by_leader: HashMap<i32, Vec<i32>> = HashMap::new();
        for &(partition, leader_id) in partitions {
            by_leader.entry(leader_id).or_default().push(partition);
        }
        let mut results = HashMap::new();
        for (leader_id, parts) in by_leader {
            let mut conn = match broker_map.get(&leader_id) {
                Some((host, port)) => self.connect_broker(host, *port).await?,
                None => self.connect_any().await?,
            };
            let partial = conn.list_offsets(topic, &parts, timestamp).await?;
            results.extend(partial);
        }
        Ok(results)
    }

    async fn list_all_groups(&self, broker_map: &HashMap<i32, (String, u16)>) -> Result<Vec<(String, String)>, String> {
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        let targets: Vec<(String, u16)> = if broker_map.is_empty() || self.settings.connect_override.is_some() {
            vec![self.settings.bootstrap_servers[0].clone()]
        } else {
            broker_map.values().cloned().collect()
        };

        for (host, port) in targets {
            let mut conn = self.connect_broker(&host, port).await?;
            let version = conn.pick_version(ApiKey::ListGroups, 0, 4)?;
            let resp = conn.send_request(version, &ListGroupsRequest::default()).await?;
            if resp.error_code != 0 {
                return Err(format!(
                    "Kafka ListGroups failed: {}",
                    kafka_error_string(resp.error_code, None)
                ));
            }
            for g in resp.groups {
                seen.entry(g.group_id.0.to_string()).or_insert_with(|| g.group_state.to_string());
            }
        }
        Ok(seen.into_iter().collect())
    }

    async fn describe_group_detail(
        &self,
        group_id: &str,
    ) -> Result<(String, Vec<NativeGroupMember>, Vec<(String, i32, i64)>), String> {
        let mut bootstrap = self.connect_any().await?;
        let (_, coord_host, coord_port) = bootstrap.find_group_coordinator(group_id).await?;
        let mut coord = self.connect_broker(&coord_host, coord_port).await?;

        // DescribeGroups
        let dg_version = coord.pick_version(ApiKey::DescribeGroups, 0, 5)?;
        let mut dg_req = DescribeGroupsRequest::default();
        dg_req.groups.push(GroupId(StrBytes::from_string(group_id.to_string())));
        let dg_resp = coord.send_request(dg_version, &dg_req).await?;

        let mut state = "UNKNOWN".to_string();
        let mut members = Vec::new();
        if let Some(group) = dg_resp.groups.into_iter().next() {
            if group.error_code != 0 {
                return Err(format!(
                    "Kafka DescribeGroups failed for '{group_id}': {}",
                    kafka_error_string(group.error_code, group.error_message.as_ref())
                ));
            }
            if !group.group_state.is_empty() {
                state = group.group_state.to_string().to_ascii_uppercase();
            }
            for m in group.members {
                let assignments = decode_consumer_assignment(&m.member_assignment);
                members.push(NativeGroupMember {
                    member_id: m.member_id.to_string(),
                    client_id: m.client_id.to_string(),
                    host: m.client_host.to_string(),
                    assignments,
                });
            }
        }

        // OffsetFetch (topics = None => fetch all committed offsets for this group)
        let of_version = coord.pick_version(ApiKey::OffsetFetch, 2, 7)?;
        let mut of_req = OffsetFetchRequest::default();
        of_req.group_id = GroupId(StrBytes::from_string(group_id.to_string()));
        of_req.topics = None;
        let of_resp = coord.send_request(of_version, &of_req).await?;
        if of_resp.error_code != 0 {
            return Err(format!(
                "Kafka OffsetFetch failed for '{group_id}': {}",
                kafka_error_string(of_resp.error_code, None)
            ));
        }

        let mut committed = Vec::new();
        for t in of_resp.topics {
            let topic_name = t.name.0.to_string();
            for p in t.partitions {
                if p.error_code == 0 && p.committed_offset >= 0 {
                    committed.push((topic_name.clone(), p.partition_index, p.committed_offset));
                }
            }
        }

        Ok((state, members, committed))
    }

    async fn check_acl_supported(&self) -> bool {
        let Ok(mut conn) = self.connect_any().await else {
            return false;
        };
        let Ok(version) = conn.pick_version(ApiKey::DescribeAcls, 0, 3) else {
            return false;
        };
        let mut req = DescribeAclsRequest::default();
        req.resource_type_filter = 1; // ANY
        req.pattern_type_filter = ACL_PATTERN_ANY;
        req.operation = ACL_OP_ANY;
        req.permission_type = ACL_PERM_ANY;
        matches!(conn.send_request(version, &req).await, Ok(resp) if resp.error_code == 0)
    }
}

struct NativeGroupMember {
    member_id: String,
    client_id: String,
    host: String,
    assignments: Vec<(String, i32)>,
}

#[async_trait]
impl MessageQueueAdmin for KafkaAdmin {
    fn capabilities(&self) -> MqCapabilities {
        NATIVE_KAFKA_CAPABILITIES
    }

    fn system_kind(&self) -> MqSystemKind {
        MqSystemKind::Kafka
    }

    async fn test_connection(&self) -> Result<MqClusterInfo, String> {
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(Some(Vec::new())).await?;
        let cluster_id = meta.cluster_id.as_ref().map(|s| s.to_string());
        let brokers: Vec<serde_json::Value> = meta
            .brokers
            .iter()
            .map(|b| {
                serde_json::json!({
                    "id": b.node_id.0,
                    "host": b.host.to_string(),
                    "port": b.port,
                    "rack": b.rack.as_ref().map(|r| r.to_string()),
                })
            })
            .collect();

        let acl_enabled = self.check_acl_supported().await;
        let mut caps = NATIVE_KAFKA_CAPABILITIES;
        if !acl_enabled {
            caps.supports_permissions = false;
        }

        Ok(MqClusterInfo {
            system_kind: MqSystemKind::Kafka,
            server_version: None,
            resolved_profile: "kafka-native".to_string(),
            version_detection: "native".to_string(),
            capabilities: caps,
            extra: serde_json::json!({
                "clusterId": cluster_id,
                "brokers": brokers,
            }),
        })
    }

    // ---- Tenants (not supported) ----
    async fn list_tenants(&self) -> Result<Vec<TenantInfo>, String> {
        Ok(Vec::new())
    }
    async fn get_tenant(&self, _name: &str) -> Result<TenantInfo, String> {
        Err("Kafka does not support tenants".to_string())
    }
    async fn create_tenant(&self, _name: &str, _cfg: TenantConfig) -> Result<(), String> {
        Err("Kafka does not support tenants".to_string())
    }
    async fn update_tenant(&self, _name: &str, _cfg: TenantConfig) -> Result<(), String> {
        Err("Kafka does not support tenants".to_string())
    }
    async fn delete_tenant(&self, _name: &str, _force: bool) -> Result<(), String> {
        Err("Kafka does not support tenants".to_string())
    }

    // ---- Namespaces (not supported) ----
    async fn list_namespaces(&self, _tenant: &str) -> Result<Vec<NamespaceInfo>, String> {
        Ok(Vec::new())
    }
    async fn create_namespace(&self, _ns: &NamespaceRef, _cfg: NamespaceConfig) -> Result<(), String> {
        Err("Kafka does not support namespaces".to_string())
    }
    async fn delete_namespace(&self, _ns: &NamespaceRef, _force: bool) -> Result<(), String> {
        Err("Kafka does not support namespaces".to_string())
    }
    async fn get_namespace_policies(&self, _ns: &NamespaceRef) -> Result<serde_json::Value, String> {
        Err("Kafka does not support namespaces".to_string())
    }

    // ---- Topics ----
    async fn list_topics(&self, _ns: &NamespaceRef, _opts: ListTopicsOpts) -> Result<Vec<TopicInfo>, String> {
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(None).await?;

        let mut topics: Vec<TopicInfo> = meta
            .topics
            .into_iter()
            .filter_map(|t| {
                let name = t.name?.0.to_string();
                let partitions = t.partitions.len() as u32;
                Some(TopicInfo {
                    name: name.clone(),
                    short_name: name,
                    partitioned: partitions > 0,
                    partitions: Some(partitions),
                    persistent: true,
                    internal: t.is_internal,
                    ..Default::default()
                })
            })
            .collect();
        topics.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(topics)
    }

    async fn create_topic(&self, topic: &TopicRef, partitions: Option<u32>) -> Result<(), String> {
        let mut conn = self.connect_any().await?;
        let version = conn.pick_version(ApiKey::CreateTopics, 0, 5)?;
        let mut req = CreateTopicsRequest::default();
        req.timeout_ms = self.settings.request_timeout.as_millis().min(i32::MAX as u128) as i32;
        let mut ct = CreatableTopic::default();
        ct.name = TopicName(StrBytes::from_string(topic.topic.clone()));
        ct.num_partitions = partitions.unwrap_or(1) as i32;
        ct.replication_factor = 1;
        req.topics.push(ct);

        let resp = conn.send_request(version, &req).await?;
        for res in resp.topics {
            if res.error_code != 0 {
                return Err(format!(
                    "Kafka CreateTopics failed for '{}': {}",
                    res.name.0,
                    kafka_error_string(res.error_code, res.error_message.as_ref())
                ));
            }
        }
        Ok(())
    }

    async fn delete_topic(&self, topic: &TopicRef, _force: bool) -> Result<(), String> {
        let mut conn = self.connect_any().await?;
        let version = conn.pick_version(ApiKey::DeleteTopics, 0, 5)?;
        let mut req = DeleteTopicsRequest::default();
        req.timeout_ms = self.settings.request_timeout.as_millis().min(i32::MAX as u128) as i32;
        req.topic_names.push(TopicName(StrBytes::from_string(topic.topic.clone())));

        let resp = conn.send_request(version, &req).await?;
        for res in resp.responses {
            if res.error_code != 0 {
                return Err(format!(
                    "Kafka DeleteTopics failed for '{}': {}",
                    topic.topic,
                    kafka_error_string(res.error_code, res.error_message.as_ref())
                ));
            }
        }
        Ok(())
    }

    async fn update_partitions(&self, topic: &TopicRef, partitions: u32) -> Result<(), String> {
        let mut conn = self.connect_any().await?;
        let version = conn.pick_version(ApiKey::CreatePartitions, 0, 3)?;
        let mut req = CreatePartitionsRequest::default();
        req.timeout_ms = self.settings.request_timeout.as_millis().min(i32::MAX as u128) as i32;
        let mut cp = CreatePartitionsTopic::default();
        cp.name = TopicName(StrBytes::from_string(topic.topic.clone()));
        cp.count = partitions as i32;
        req.topics.push(cp);

        let resp = conn.send_request(version, &req).await?;
        for res in resp.results {
            if res.error_code != 0 {
                return Err(format!(
                    "Kafka CreatePartitions failed for '{}': {}",
                    res.name.0,
                    kafka_error_string(res.error_code, res.error_message.as_ref())
                ));
            }
        }
        Ok(())
    }

    async fn get_topic_stats(&self, topic: &TopicRef) -> Result<TopicStats, String> {
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(Some(vec![topic.topic.clone()])).await?;
        let broker_map = broker_map_from_metadata(&meta);
        let t_meta = meta
            .topics
            .into_iter()
            .find(|t| t.name.as_ref().map(|n| n.0.as_str()) == Some(topic.topic.as_str()))
            .ok_or_else(|| format!("Kafka topic '{}' not found", topic.topic))?;
        if t_meta.error_code != 0 {
            return Err(format!(
                "Kafka metadata error for '{}': {}",
                topic.topic,
                kafka_error_string(t_meta.error_code, None)
            ));
        }

        let part_leaders: Vec<(i32, i32)> =
            t_meta.partitions.iter().map(|p| (p.partition_index, p.leader_id.0)).collect();
        let begin_offsets =
            self.topic_partition_offsets(&topic.topic, &part_leaders, &broker_map, LIST_OFFSETS_EARLIEST).await?;
        let end_offsets =
            self.topic_partition_offsets(&topic.topic, &part_leaders, &broker_map, LIST_OFFSETS_LATEST).await?;

        let mut total_messages: i64 = 0;
        let mut max_rf: usize = 0;
        let mut partition_stats = Vec::with_capacity(t_meta.partitions.len());
        let mut sorted_parts = t_meta.partitions;
        sorted_parts.sort_by_key(|p| p.partition_index);

        for p in &sorted_parts {
            let begin = begin_offsets.get(&p.partition_index).map(|(o, _)| *o).unwrap_or(0);
            let end = end_offsets.get(&p.partition_index).map(|(o, _)| *o).unwrap_or(0);
            let msg_count = (end - begin).max(0);
            total_messages += msg_count;
            max_rf = max_rf.max(p.replica_nodes.len());
            partition_stats.push(serde_json::json!({
                "partition": p.partition_index,
                "beginOffset": begin,
                "endOffset": end,
                "messageCount": msg_count,
                "leader": p.leader_id.0,
                "replicas": p.replica_nodes.iter().map(|b| b.0).collect::<Vec<_>>(),
                "isr": p.isr_nodes.iter().map(|b| b.0).collect::<Vec<_>>(),
            }));
        }

        let raw = serde_json::json!({
            "topic": topic.topic,
            "partitions": sorted_parts.len(),
            "replicationFactor": max_rf,
            "totalMessages": total_messages,
            "partitionStats": partition_stats,
        });

        Ok(TopicStats {
            msg_rate_in: 0.0,
            msg_rate_out: 0.0,
            msg_throughput_in: 0.0,
            msg_throughput_out: 0.0,
            storage_size: 0,
            backlog_size: 0,
            msg_in_counter: total_messages,
            msg_out_counter: 0,
            subscription_count: 0,
            producer_count: 0,
            rates_unavailable: false,
            raw,
        })
    }

    async fn get_topic_internal_stats(&self, topic: &TopicRef) -> Result<serde_json::Value, String> {
        let mut conn = self.connect_any().await?;
        let configs = conn.describe_configs(RESOURCE_TYPE_TOPIC, &topic.topic).await?;
        Ok(serde_json::json!({
            "topic": topic.topic,
            "configs": configs,
        }))
    }

    async fn alter_topic_config(&self, topic: &TopicRef, configs: serde_json::Value) -> Result<(), String> {
        let pairs = extract_config_pairs(&configs)?;
        if pairs.is_empty() {
            return Ok(());
        }
        let mut conn = self.connect_any().await?;
        let version = conn.pick_version(ApiKey::IncrementalAlterConfigs, 0, 1)?;
        let mut req = IncrementalAlterConfigsRequest::default();
        let mut res = AlterConfigsResource::default();
        res.resource_type = RESOURCE_TYPE_TOPIC;
        res.resource_name = StrBytes::from_string(topic.topic.clone());
        res.configs = pairs
            .into_iter()
            .map(|(k, v)| {
                let mut ac = AlterableConfig::default();
                ac.name = StrBytes::from_string(k);
                ac.config_operation = 0; // SET
                ac.value = Some(StrBytes::from_string(v));
                ac
            })
            .collect();
        req.resources.push(res);

        let resp = conn.send_request(version, &req).await?;
        for r in resp.responses {
            if r.error_code != 0 {
                return Err(format!(
                    "Kafka IncrementalAlterConfigs failed for '{}': {}",
                    topic.topic,
                    kafka_error_string(r.error_code, r.error_message.as_ref())
                ));
            }
        }
        Ok(())
    }

    // ---- Subscriptions / Consumer Groups ----
    async fn list_subscriptions(&self, topic: &TopicRef) -> Result<Vec<SubscriptionInfo>, String> {
        let (meta, broker_map) = self.broker_endpoints().await?;
        let groups = self.list_all_groups(&broker_map).await?;

        // Resolve end offsets for the requested topic once.
        let end_offsets = if let Some(t_meta) =
            meta.topics.iter().find(|t| t.name.as_ref().map(|n| n.0.as_str()) == Some(topic.topic.as_str()))
        {
            let leaders: Vec<(i32, i32)> =
                t_meta.partitions.iter().map(|p| (p.partition_index, p.leader_id.0)).collect();
            self.topic_partition_offsets(&topic.topic, &leaders, &broker_map, LIST_OFFSETS_LATEST)
                .await
                .unwrap_or_default()
        } else {
            HashMap::new()
        };

        let mut subs = Vec::new();
        for (group_id, _state) in groups {
            let Ok((_state, members, committed)) = self.describe_group_detail(&group_id).await else {
                continue;
            };
            let consumers: Vec<ConsumerInfo> = members
                .iter()
                .filter(|m| m.assignments.iter().any(|(t, _)| t == &topic.topic))
                .map(|m| ConsumerInfo {
                    consumer_name: m.member_id.clone(),
                    msg_rate_out: 0.0,
                    msg_throughput_out: 0.0,
                    available_permits: 0,
                    address: m.host.clone(),
                    client_version: m.client_id.clone(),
                })
                .collect();

            let topic_committed: Vec<(i32, i64)> =
                committed.into_iter().filter(|(t, _, _)| t == &topic.topic).map(|(_, p, o)| (p, o)).collect();

            if consumers.is_empty() && topic_committed.is_empty() {
                continue;
            }

            let mut total_lag = 0i64;
            let mut resolved_parts = 0usize;
            for (part, comm_offset) in &topic_committed {
                if let Some(&(end_offset, _)) = end_offsets.get(part) {
                    total_lag += (end_offset - *comm_offset).max(0);
                    resolved_parts += 1;
                }
            }
            let backlog_unavailable = topic_committed.is_empty() || resolved_parts != topic_committed.len();

            subs.push(SubscriptionInfo {
                name: group_id,
                sub_type: "consumer-group".to_string(),
                msg_backlog: total_lag,
                backlog_unavailable: Some(backlog_unavailable),
                online_members: Some(consumers.len() as u32),
                consumers,
                ..Default::default()
            });
        }
        subs.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(subs)
    }

    async fn get_kafka_consumer_group_snapshot(&self) -> Result<KafkaConsumerGroupSnapshot, String> {
        let (meta, broker_map) = self.broker_endpoints().await?;
        let groups = self.list_all_groups(&broker_map).await?;

        let topic_leaders: HashMap<String, Vec<(i32, i32)>> = meta
            .topics
            .iter()
            .filter_map(|t| {
                let name = t.name.as_ref()?.0.to_string();
                let parts = t.partitions.iter().map(|p| (p.partition_index, p.leader_id.0)).collect();
                Some((name, parts))
            })
            .collect();

        // Cache end offsets per topic as needed.
        let mut end_offset_cache: HashMap<String, HashMap<i32, i64>> = HashMap::new();
        let mut summaries = Vec::with_capacity(groups.len());

        for (group_id, listed_state) in groups {
            match self.describe_group_detail(&group_id).await {
                Ok((state, members, committed)) => {
                    let mut topic_set: BTreeSet<String> = BTreeSet::new();
                    for m in &members {
                        for (t, _) in &m.assignments {
                            topic_set.insert(t.clone());
                        }
                    }
                    for (t, _, _) in &committed {
                        topic_set.insert(t.clone());
                    }

                    // Populate end offsets for all topics referenced by this group.
                    for t in &topic_set {
                        if !end_offset_cache.contains_key(t) {
                            if let Some(leaders) = topic_leaders.get(t) {
                                if let Ok(offsets) = self
                                    .topic_partition_offsets(t, leaders, &broker_map, LIST_OFFSETS_LATEST)
                                    .await
                                {
                                    end_offset_cache
                                        .insert(t.clone(), offsets.into_iter().map(|(p, (o, _))| (p, o)).collect());
                                }
                            }
                        }
                    }

                    let mut partitions = Vec::with_capacity(committed.len());
                    let mut total_lag = 0i64;
                    let mut all_available = !committed.is_empty();

                    for (t, part, cur) in committed {
                        let end = end_offset_cache.get(&t).and_then(|m| m.get(&part).copied());
                        let lag = end.map(|e| (e - cur).max(0));
                        if let Some(l) = lag {
                            total_lag += l;
                        } else {
                            all_available = false;
                        }
                        partitions.push(KafkaConsumerGroupPartitionLag {
                            topic: t,
                            partition: part,
                            current_offset: Some(cur),
                            end_offset: end,
                            lag,
                        });
                    }
                    partitions.sort_by(|a, b| a.topic.cmp(&b.topic).then(a.partition.cmp(&b.partition)));

                    summaries.push(KafkaConsumerGroupSummary {
                        group_id,
                        state: if state.is_empty() { listed_state.to_ascii_uppercase() } else { state },
                        simple_group: false,
                        member_count: Some(members.len() as u32),
                        topics: topic_set.into_iter().collect(),
                        total_lag: all_available.then_some(total_lag),
                        lag_available: all_available,
                        partitions,
                        error: None,
                    });
                }
                Err(err) => {
                    summaries.push(KafkaConsumerGroupSummary {
                        group_id,
                        state: if listed_state.is_empty() { "UNKNOWN".to_string() } else { listed_state.to_ascii_uppercase() },
                        simple_group: false,
                        member_count: None,
                        topics: Vec::new(),
                        total_lag: None,
                        lag_available: false,
                        partitions: Vec::new(),
                        error: Some(err),
                    });
                }
            }
        }

        Ok(KafkaConsumerGroupSnapshot { groups: summaries })
    }

    async fn create_subscription(&self, _topic: &TopicRef, _sub: &str, _pos: ResetPosition) -> Result<(), String> {
        Err("Kafka consumer groups are created automatically when consumers join".to_string())
    }

    async fn delete_subscription(&self, _topic: &TopicRef, sub: &str, _force: bool) -> Result<(), String> {
        let mut bootstrap = self.connect_any().await?;
        let (_, coord_host, coord_port) = bootstrap.find_group_coordinator(sub).await?;
        let mut coord = self.connect_broker(&coord_host, coord_port).await?;

        let version = coord.pick_version(ApiKey::DeleteGroups, 0, 2)?;
        let mut req = DeleteGroupsRequest::default();
        req.groups_names.push(GroupId(StrBytes::from_string(sub.to_string())));
        let resp = coord.send_request(version, &req).await?;
        for r in resp.results {
            if r.error_code != 0 {
                return Err(format!(
                    "Kafka DeleteGroups failed for '{}': {}",
                    r.group_id.0,
                    kafka_error_string(r.error_code, None)
                ));
            }
        }
        Ok(())
    }

    async fn skip_messages(&self, _topic: &TopicRef, _sub: &str, _count: SkipCount) -> Result<(), String> {
        Err("Kafka does not support skipping messages directly".to_string())
    }

    async fn reset_cursor(&self, topic: &TopicRef, sub: &str, pos: ResetPosition) -> Result<(), String> {
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(Some(vec![topic.topic.clone()])).await?;
        let broker_map = broker_map_from_metadata(&meta);
        let t_meta = meta
            .topics
            .into_iter()
            .find(|t| t.name.as_ref().map(|n| n.0.as_str()) == Some(topic.topic.as_str()))
            .ok_or_else(|| format!("Kafka topic '{}' not found", topic.topic))?;
        let leaders: Vec<(i32, i32)> = t_meta.partitions.iter().map(|p| (p.partition_index, p.leader_id.0)).collect();

        let target_offsets: Vec<(i32, i64)> = match pos {
            ResetPosition::Earliest => self
                .topic_partition_offsets(&topic.topic, &leaders, &broker_map, LIST_OFFSETS_EARLIEST)
                .await?
                .into_iter()
                .map(|(p, (o, _))| (p, o))
                .collect(),
            ResetPosition::Latest => self
                .topic_partition_offsets(&topic.topic, &leaders, &broker_map, LIST_OFFSETS_LATEST)
                .await?
                .into_iter()
                .map(|(p, (o, _))| (p, o))
                .collect(),
            ResetPosition::Timestamp { timestamp_ms } => {
                let ts_offsets = self
                    .topic_partition_offsets(&topic.topic, &leaders, &broker_map, timestamp_ms)
                    .await?;
                let latest = self
                    .topic_partition_offsets(&topic.topic, &leaders, &broker_map, LIST_OFFSETS_LATEST)
                    .await?;
                ts_offsets
                    .into_iter()
                    .map(|(p, (o, _))| {
                        let resolved = if o < 0 { latest.get(&p).map(|(lo, _)| *lo).unwrap_or(0) } else { o };
                        (p, resolved)
                    })
                    .collect()
            }
            ResetPosition::PartitionOffset { partition, offset } => {
                if partition < 0 || offset < 0 {
                    return Err("Kafka partition and offset must be non-negative integers".to_string());
                }
                vec![(partition, offset)]
            }
            ResetPosition::MessageId { .. } => {
                return Err("Kafka does not support cursor reset by Pulsar message id".to_string());
            }
        };

        let (_, coord_host, coord_port) = conn.find_group_coordinator(sub).await?;
        let mut coord = self.connect_broker(&coord_host, coord_port).await?;
        let version = coord.pick_version(ApiKey::OffsetCommit, 2, 7)?;
        let mut req = OffsetCommitRequest::default();
        req.group_id = GroupId(StrBytes::from_string(sub.to_string()));
        req.generation_id_or_member_epoch = -1;
        req.member_id = StrBytes::from_static_str("");
        req.retention_time_ms = -1;

        let mut oc_topic = OffsetCommitRequestTopic::default();
        oc_topic.name = TopicName(StrBytes::from_string(topic.topic.clone()));
        oc_topic.partitions = target_offsets
            .into_iter()
            .map(|(partition, offset)| {
                let mut p = OffsetCommitRequestPartition::default();
                p.partition_index = partition;
                p.committed_offset = offset;
                p.committed_leader_epoch = -1;
                p
            })
            .collect();
        req.topics.push(oc_topic);

        let resp = coord.send_request(version, &req).await?;
        for tr in resp.topics {
            for pr in tr.partitions {
                if pr.error_code != 0 {
                    return Err(format!(
                        "Kafka OffsetCommit failed for {}[{}]: {}",
                        topic.topic,
                        pr.partition_index,
                        kafka_error_string(pr.error_code, None)
                    ));
                }
            }
        }
        Ok(())
    }

    async fn clear_backlog(&self, topic: &TopicRef, sub: &str) -> Result<(), String> {
        self.reset_cursor(topic, sub, ResetPosition::Latest).await
    }

    async fn peek_messages(
        &self,
        topic: &TopicRef,
        _sub: &str,
        count: u32,
        options: PeekMessagesOptions,
    ) -> Result<PeekMessagesResult, String> {
        let limit = count.max(1) as usize;
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(Some(vec![topic.topic.clone()])).await?;
        let broker_map = broker_map_from_metadata(&meta);
        let t_meta = meta
            .topics
            .into_iter()
            .find(|t| t.name.as_ref().map(|n| n.0.as_str()) == Some(topic.topic.as_str()))
            .ok_or_else(|| format!("Kafka topic '{}' not found", topic.topic))?;
        if t_meta.error_code != 0 {
            return Err(format!(
                "Kafka metadata error for '{}': {}",
                topic.topic,
                kafka_error_string(t_meta.error_code, None)
            ));
        }

        let mut leaders: Vec<(i32, i32)> = t_meta
            .partitions
            .iter()
            .filter(|p| options.partition.map(|want| want == p.partition_index).unwrap_or(true))
            .map(|p| (p.partition_index, p.leader_id.0))
            .collect();
        leaders.sort_by_key(|(p, _)| *p);
        if leaders.is_empty() {
            return Ok(PeekMessagesResult::complete(Vec::new()));
        }

        let earliest =
            self.topic_partition_offsets(&topic.topic, &leaders, &broker_map, LIST_OFFSETS_EARLIEST).await?;
        let latest = self.topic_partition_offsets(&topic.topic, &leaders, &broker_map, LIST_OFFSETS_LATEST).await?;
        let ts_offsets = match (options.start_position, options.timestamp) {
            (Some(PeekStartPosition::Timestamp), Some(ts)) => {
                Some(self.topic_partition_offsets(&topic.topic, &leaders, &broker_map, ts).await?)
            }
            _ => None,
        };

        let mut collected: Vec<(i32, i64, i64, Option<String>, HashMap<String, String>, Bytes)> = Vec::new();
        let per_part_target = limit;

        for (partition, leader_id) in leaders {
            let begin = earliest.get(&partition).map(|(o, _)| *o).unwrap_or(0);
            let end = latest.get(&partition).map(|(o, _)| *o).unwrap_or(0);
            if end <= begin {
                continue;
            }

            let mut fetch_offset = match options.start_position {
                Some(PeekStartPosition::Latest) => (end - per_part_target as i64).max(begin),
                Some(PeekStartPosition::Offset) => options.offset.unwrap_or(begin).max(begin),
                Some(PeekStartPosition::Timestamp) => {
                    let resolved = ts_offsets.as_ref().and_then(|m| m.get(&partition).map(|(o, _)| *o)).unwrap_or(-1);
                    if resolved < 0 {
                        continue;
                    }
                    resolved.max(begin)
                }
                Some(PeekStartPosition::Earliest) => begin,
                None => options.offset.map(|o| o.max(begin)).unwrap_or(begin),
            };
            if fetch_offset >= end {
                continue;
            }

            let mut bconn = match broker_map.get(&leader_id) {
                Some((host, port)) => self.connect_broker(host, *port).await?,
                None => self.connect_any().await?,
            };
            let fetch_version = bconn.pick_version(ApiKey::Fetch, 4, 11)?;

            let mut part_records = 0usize;
            let mut rounds = 0usize;
            while fetch_offset < end && part_records < per_part_target && rounds < 16 {
                rounds += 1;
                let mut req = FetchRequest::default();
                req.replica_id = BrokerId(-1);
                req.max_wait_ms = 500;
                req.min_bytes = 1;
                req.max_bytes = 2 * 1024 * 1024;
                req.isolation_level = 0;

                let mut ft = FetchTopic::default();
                ft.topic = TopicName(StrBytes::from_string(topic.topic.clone()));
                let mut fp = FetchPartition::default();
                fp.partition = partition;
                fp.current_leader_epoch = -1;
                fp.fetch_offset = fetch_offset;
                fp.log_start_offset = -1;
                fp.partition_max_bytes = 1024 * 1024;
                ft.partitions.push(fp);
                req.topics.push(ft);

                let resp = bconn.send_request(fetch_version, &req).await?;
                let mut progressed = false;

                for rt in resp.responses {
                    for rp in rt.partitions {
                        if rp.error_code != 0 {
                            return Err(format!(
                                "Kafka Fetch failed for {}[{}]: {}",
                                topic.topic,
                                rp.partition_index,
                                kafka_error_string(rp.error_code, None)
                            ));
                        }
                        let Some(mut rec_bytes) = rp.records else {
                            continue;
                        };
                        if rec_bytes.is_empty() {
                            continue;
                        }
                        let sets = RecordBatchDecoder::decode_all(&mut rec_bytes)
                            .map_err(|e| format!("Failed to decode Kafka record batch: {e}"))?;
                        for set in sets {
                            for rec in set.records {
                                if rec.offset >= fetch_offset {
                                    fetch_offset = rec.offset + 1;
                                    progressed = true;
                                }
                                if rec.control {
                                    continue;
                                }
                                if let Some(min_ts) = options.timestamp.filter(|_| options.start_position == Some(PeekStartPosition::Timestamp)) {
                                    if rec.timestamp < min_ts {
                                        continue;
                                    }
                                }
                                if let Some(max_ts) = options.end_timestamp {
                                    if rec.timestamp > max_ts {
                                        continue;
                                    }
                                }
                                let key = rec.key.as_ref().map(|k| String::from_utf8_lossy(k).into_owned());
                                let value = rec.value.unwrap_or_default();
                                let headers = rec
                                    .headers
                                    .into_iter()
                                    .map(|(k, v)| {
                                        (
                                            k.to_string(),
                                            v.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default(),
                                        )
                                    })
                                    .collect();
                                collected.push((partition, rec.offset, rec.timestamp, key, headers, value));
                                part_records += 1;
                                if part_records >= per_part_target {
                                    break;
                                }
                            }
                            if part_records >= per_part_target {
                                break;
                            }
                        }
                    }
                }
                if !progressed {
                    break;
                }
            }
        }

        let newest_first = options.sort_order.as_deref() == Some("newest")
            || options.start_position == Some(PeekStartPosition::Latest);
        if newest_first {
            collected.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)));
        } else {
            collected.sort_by(|a, b| a.2.cmp(&b.2).then(a.1.cmp(&b.1)));
        }
        collected.truncate(limit);

        let messages = collected
            .into_iter()
            .enumerate()
            .map(|(idx, (partition, offset, timestamp, key, headers, value))| {
                let mut properties = HashMap::new();
                properties.insert("partition".to_string(), partition.to_string());
                let payload_base64 = base64::engine::general_purpose::STANDARD.encode(&value);
                let payload_text = std::str::from_utf8(&value).ok().map(String::from);
                PeekedMessage {
                    position: (idx + 1) as u32,
                    message_id: Some(offset.to_string()),
                    key,
                    publish_time: Some(timestamp.to_string()),
                    event_time: None,
                    properties,
                    headers,
                    payload_base64,
                    payload_text,
                }
            })
            .collect();

        Ok(PeekMessagesResult::complete(messages))
    }

    async fn expire_messages(&self, _topic: &TopicRef, _sub: &str, _expire_seconds: i64) -> Result<(), String> {
        Err("Kafka does not support expiring messages on a subscription".to_string())
    }

    // ---- Producers / Consumers ----
    async fn list_producers(&self, topic: &TopicRef) -> Result<Vec<ProducerInfo>, String> {
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(Some(vec![topic.topic.clone()])).await?;
        let broker_map = broker_map_from_metadata(&meta);
        let Some(t_meta) =
            meta.topics.into_iter().find(|t| t.name.as_ref().map(|n| n.0.as_str()) == Some(topic.topic.as_str()))
        else {
            return Ok(Vec::new());
        };

        let mut by_leader: HashMap<i32, Vec<i32>> = HashMap::new();
        for p in &t_meta.partitions {
            by_leader.entry(p.leader_id.0).or_default().push(p.partition_index);
        }

        let mut producers = Vec::new();
        for (leader_id, parts) in by_leader {
            let mut bconn = match broker_map.get(&leader_id) {
                Some((host, port)) => self.connect_broker(host, *port).await?,
                None => self.connect_any().await?,
            };
            let Ok(version) = bconn.pick_version(ApiKey::DescribeProducers, 0, 0) else {
                return Ok(Vec::new());
            };
            let mut req = DescribeProducersRequest::default();
            let mut tr = DescribeProducersTopicRequest::default();
            tr.name = TopicName(StrBytes::from_string(topic.topic.clone()));
            tr.partition_indexes = parts;
            req.topics.push(tr);

            let Ok(resp) = bconn.send_request(version, &req).await else {
                continue;
            };
            for t in resp.topics {
                for p in t.partitions {
                    if p.error_code != 0 {
                        continue;
                    }
                    for ap in p.active_producers {
                        producers.push(ProducerInfo {
                            producer_id: ap.producer_id.0,
                            producer_name: format!("producer-{} (p{})", ap.producer_id.0, p.partition_index),
                            msg_rate_in: 0.0,
                            msg_throughput_in: 0.0,
                            address: String::new(),
                            client_version: format!("epoch={}", ap.producer_epoch),
                        });
                    }
                }
            }
        }
        Ok(producers)
    }

    async fn list_consumers(&self, _topic: &TopicRef, sub: &str) -> Result<Vec<ConsumerInfo>, String> {
        let (_state, members, _committed) = self.describe_group_detail(sub).await?;
        Ok(members
            .into_iter()
            .map(|m| ConsumerInfo {
                consumer_name: m.member_id,
                msg_rate_out: 0.0,
                msg_throughput_out: 0.0,
                available_permits: 0,
                address: m.host,
                client_version: m.client_id,
            })
            .collect())
    }

    async fn unload_topic(&self, _topic: &TopicRef) -> Result<(), String> {
        Err("Kafka does not support unloading topics".to_string())
    }

    // ---- Rate limits / Quotas / Retention ----
    async fn set_publish_rate(&self, _scope: &PolicyScope, _rate: PublishRate) -> Result<(), String> {
        Err("Kafka does not support publish rate limits via AdminClient".to_string())
    }
    async fn set_dispatch_rate(&self, _scope: &PolicyScope, _rate: DispatchRate) -> Result<(), String> {
        Err("Kafka does not support dispatch rate limits via AdminClient".to_string())
    }
    async fn set_subscribe_rate(&self, _scope: &PolicyScope, _rate: SubscribeRate) -> Result<(), String> {
        Err("Kafka does not support subscribe rate limits via AdminClient".to_string())
    }
    async fn set_backlog_quota(&self, _scope: &PolicyScope, _quota: BacklogQuota) -> Result<(), String> {
        Err("Kafka does not support backlog quotas via AdminClient".to_string())
    }

    async fn set_retention(&self, scope: &PolicyScope, retention: RetentionPolicy) -> Result<(), String> {
        let topic_name = match scope {
            PolicyScope::Topic { topic, .. } => topic.clone(),
            PolicyScope::Namespace { .. } => return Err("Kafka retention can only be set on topics".to_string()),
        };

        let mut configs = Vec::new();
        if retention.write_retention_time {
            let retention_ms = if retention.retention_time_in_minutes < 0 {
                "-1".to_string()
            } else {
                (retention.retention_time_in_minutes as i64 * 60 * 1000).to_string()
            };
            configs.push(serde_json::json!({ "key": "retention.ms", "value": retention_ms }));
        }
        if retention.write_retention_size {
            if retention.retention_size_in_mb < -1 {
                return Err("retention size must be >= -1 MB".to_string());
            }
            let retention_bytes = if retention.retention_size_in_mb < 0 {
                "-1".to_string()
            } else {
                (retention.retention_size_in_mb as i64 * 1024 * 1024).to_string()
            };
            configs.push(serde_json::json!({ "key": "retention.bytes", "value": retention_bytes }));
        }
        if configs.is_empty() {
            return Ok(());
        }

        let topic_ref = TopicRef { topic: topic_name, ..Default::default() };
        self.alter_topic_config(&topic_ref, serde_json::Value::Array(configs)).await
    }

    async fn get_effective_policies(&self, scope: &PolicyScope) -> Result<serde_json::Value, String> {
        let topic_name = match scope {
            PolicyScope::Topic { topic, .. } => topic.clone(),
            PolicyScope::Namespace { .. } => return Err("Kafka does not support namespace policies".to_string()),
        };
        let topic_ref = TopicRef { topic: topic_name, ..Default::default() };
        self.get_topic_internal_stats(&topic_ref).await
    }

    // ---- Permissions (Kafka ACLs) ----
    async fn grant_permission(&self, scope: &PolicyScope, role: &str, actions: Vec<AuthAction>) -> Result<(), String> {
        let resource_name = match scope {
            PolicyScope::Topic { topic, .. } => topic.clone(),
            PolicyScope::Namespace { .. } => "*".to_string(),
        };
        let mut conn = self.connect_any().await?;
        let version = conn.pick_version(ApiKey::CreateAcls, 0, 3)?;
        let mut req = CreateAclsRequest::default();
        for action in actions {
            let operation = match action {
                AuthAction::Produce => ACL_OP_WRITE,
                AuthAction::Consume => ACL_OP_READ,
                _ => ACL_OP_ALL,
            };
            let mut acl = AclCreation::default();
            acl.resource_type = ACL_RESOURCE_TYPE_TOPIC;
            acl.resource_name = StrBytes::from_string(resource_name.clone());
            acl.resource_pattern_type = ACL_PATTERN_LITERAL;
            acl.principal = StrBytes::from_string(format!("User:{role}"));
            acl.host = StrBytes::from_static_str("*");
            acl.operation = operation;
            acl.permission_type = ACL_PERM_ALLOW;
            req.creations.push(acl);
        }
        let resp = conn.send_request(version, &req).await?;
        for r in resp.results {
            if r.error_code != 0 {
                return Err(format!(
                    "Kafka CreateAcls failed: {}",
                    kafka_error_string(r.error_code, r.error_message.as_ref())
                ));
            }
        }
        Ok(())
    }

    async fn revoke_permission(&self, scope: &PolicyScope, role: &str) -> Result<(), String> {
        let resource_name = match scope {
            PolicyScope::Topic { topic, .. } => topic.clone(),
            PolicyScope::Namespace { .. } => "*".to_string(),
        };
        let mut conn = self.connect_any().await?;
        let version = conn.pick_version(ApiKey::DeleteAcls, 0, 3)?;
        let mut req = DeleteAclsRequest::default();
        let mut filter = DeleteAclsFilter::default();
        filter.resource_type_filter = ACL_RESOURCE_TYPE_TOPIC;
        filter.resource_name_filter = Some(StrBytes::from_string(resource_name));
        filter.pattern_type_filter = ACL_PATTERN_ANY;
        filter.principal_filter = Some(StrBytes::from_string(format!("User:{role}")));
        filter.operation = ACL_OP_ANY;
        filter.permission_type = ACL_PERM_ANY;
        req.filters.push(filter);

        let resp = conn.send_request(version, &req).await?;
        for r in resp.filter_results {
            if r.error_code != 0 {
                return Err(format!(
                    "Kafka DeleteAcls failed: {}",
                    kafka_error_string(r.error_code, r.error_message.as_ref())
                ));
            }
        }
        Ok(())
    }

    async fn list_permissions(&self, scope: &PolicyScope) -> Result<PermissionMap, String> {
        let resource_name = match scope {
            PolicyScope::Topic { topic, .. } => Some(topic.clone()),
            PolicyScope::Namespace { .. } => None,
        };
        let mut conn = self.connect_any().await?;
        let version = conn.pick_version(ApiKey::DescribeAcls, 0, 3)?;
        let mut req = DescribeAclsRequest::default();
        req.resource_type_filter = ACL_RESOURCE_TYPE_TOPIC;
        req.resource_name_filter = resource_name.map(StrBytes::from_string);
        req.pattern_type_filter = ACL_PATTERN_ANY;
        req.operation = ACL_OP_ANY;
        req.permission_type = ACL_PERM_ANY;

        let resp = conn.send_request(version, &req).await?;
        if resp.error_code != 0 {
            return Err(format!(
                "Kafka DescribeAcls failed: {}",
                kafka_error_string(resp.error_code, resp.error_message.as_ref())
            ));
        }
        let mut permissions: PermissionMap = HashMap::new();
        for res in resp.resources {
            for acl in res.acls {
                let principal = acl.principal.to_string();
                let role = principal.strip_prefix("User:").unwrap_or(&principal).to_string();
                let action = match acl.operation {
                    ACL_OP_WRITE => AuthAction::Produce,
                    ACL_OP_READ => AuthAction::Consume,
                    _ => continue,
                };
                permissions.entry(role).or_default().push(action);
            }
        }
        Ok(permissions)
    }

    // ---- Monitoring ----
    async fn get_backlog(&self, topic: &TopicRef, sub: Option<&str>) -> Result<BacklogStats, String> {
        let group_id = sub.ok_or("Consumer group name (subscription) is required for Kafka backlog")?;
        let (meta, broker_map) = self.broker_endpoints().await?;
        let (_state, _members, committed) = self.describe_group_detail(group_id).await?;

        let end_offsets = if let Some(t_meta) =
            meta.topics.iter().find(|t| t.name.as_ref().map(|n| n.0.as_str()) == Some(topic.topic.as_str()))
        {
            let leaders: Vec<(i32, i32)> =
                t_meta.partitions.iter().map(|p| (p.partition_index, p.leader_id.0)).collect();
            self.topic_partition_offsets(&topic.topic, &leaders, &broker_map, LIST_OFFSETS_LATEST).await?
        } else {
            HashMap::new()
        };

        let mut partitions = Vec::new();
        let mut total_lag = 0i64;
        for (t, part, cur) in committed {
            if t != topic.topic {
                continue;
            }
            let end = end_offsets.get(&part).map(|(o, _)| *o).unwrap_or(cur);
            let lag = (end - cur).max(0);
            total_lag += lag;
            partitions.push(PartitionBacklog {
                partition: part,
                current_offset: cur,
                end_offset: end,
                lag,
                ..Default::default()
            });
        }
        partitions.sort_by_key(|p| p.partition);
        Ok(BacklogStats { msg_backlog: total_lag, backlog_size: 0, partitions })
    }

    async fn get_broker_config(&self, broker_id: i32) -> Result<serde_json::Value, String> {
        let (_meta, broker_map) = self.broker_endpoints().await?;
        let mut conn = match broker_map.get(&broker_id) {
            Some((host, port)) => self.connect_broker(host, *port).await?,
            None => self.connect_any().await?,
        };
        let configs = conn.describe_configs(RESOURCE_TYPE_BROKER, &broker_id.to_string()).await?;
        Ok(serde_json::json!({
            "brokerId": broker_id,
            "configSupported": true,
            "configs": configs,
        }))
    }

    async fn get_cluster_info(&self) -> Result<ClusterInfo, String> {
        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(Some(Vec::new())).await?;
        let cluster_id = meta.cluster_id.as_ref().map(|s| s.to_string());
        let controller_id = (meta.controller_id.0 >= 0).then_some(meta.controller_id.0);
        let controller_host = controller_id.and_then(|cid| {
            meta.brokers
                .iter()
                .find(|b| b.node_id.0 == cid)
                .map(|b| format!("{}:{}", b.host, b.port))
        });

        let brokers: Vec<BrokerNode> = meta
            .brokers
            .iter()
            .map(|b| BrokerNode {
                id: b.node_id.0,
                host: b.host.to_string(),
                port: b.port,
                rack: b.rack.as_ref().map(|r| r.to_string()),
                ..Default::default()
            })
            .collect();
        let broker_count = brokers.len() as u32;

        let raw = serde_json::json!({
            "clusterId": cluster_id,
            "nodeCount": broker_count,
            "controller": controller_id.and_then(|cid| {
                brokers.iter().find(|b| b.id == cid).map(|b| serde_json::json!({
                    "id": b.id, "host": b.host, "port": b.port, "rack": b.rack
                }))
            }),
            "brokers": brokers,
        });

        Ok(ClusterInfo { cluster_id, broker_count, controller_id, controller_host, brokers, raw })
    }

    async fn raw_request(&self, _req: MqRawRequest) -> Result<MqRawResponse, String> {
        Err("Kafka does not have a REST admin API; raw requests are not supported".to_string())
    }

    // ---- Message production ----
    async fn send_message(&self, req: SendMessageRequest) -> Result<SendMessageResponse, String> {
        let payload = base64::engine::general_purpose::STANDARD
            .decode(req.payload_base64.trim())
            .map_err(|e| format!("Invalid base64 message payload: {e}"))?;

        let mut conn = self.connect_any().await?;
        let meta = conn.fetch_metadata(Some(vec![req.topic.clone()])).await?;
        let broker_map = broker_map_from_metadata(&meta);
        let t_meta = meta
            .topics
            .into_iter()
            .find(|t| t.name.as_ref().map(|n| n.0.as_str()) == Some(req.topic.as_str()))
            .ok_or_else(|| format!("Kafka topic '{}' not found", req.topic))?;
        if t_meta.error_code != 0 {
            return Err(format!(
                "Kafka metadata error for '{}': {}",
                req.topic,
                kafka_error_string(t_meta.error_code, None)
            ));
        }
        if t_meta.partitions.is_empty() {
            return Err(format!("Kafka topic '{}' has no partitions", req.topic));
        }

        let target_partition = match req.partition {
            Some(p) => p,
            None => {
                if let Some(key) = req.key.as_deref() {
                    let hash = key.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
                    (hash as usize % t_meta.partitions.len()) as i32
                } else {
                    t_meta.partitions[0].partition_index
                }
            }
        };

        let leader_id = t_meta
            .partitions
            .iter()
            .find(|p| p.partition_index == target_partition)
            .map(|p| p.leader_id.0)
            .ok_or_else(|| format!("Partition {target_partition} does not exist on topic '{}'", req.topic))?;

        let mut leader_conn = match broker_map.get(&leader_id) {
            Some((host, port)) => self.connect_broker(host, *port).await?,
            None => conn,
        };

        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        let headers = req
            .headers
            .into_iter()
            .map(|(k, v)| (StrBytes::from_string(k), Some(Bytes::from(v.into_bytes()))))
            .collect();

        let record = Record {
            transactional: false,
            control: false,
            delete_horizon: false,
            partition_leader_epoch: NO_PARTITION_LEADER_EPOCH,
            producer_id: NO_PRODUCER_ID,
            producer_epoch: NO_PRODUCER_EPOCH,
            timestamp_type: TimestampType::Creation,
            offset: 0,
            sequence: NO_SEQUENCE,
            timestamp: now_ms,
            key: req.key.map(|k| Bytes::from(k.into_bytes())),
            value: Some(Bytes::from(payload)),
            headers,
        };

        let mut batch_buf = BytesMut::new();
        RecordBatchEncoder::encode(
            &mut batch_buf,
            [&record],
            &RecordEncodeOptions { version: 2, compression: Compression::None },
        )
        .map_err(|e| format!("Failed to encode Kafka record batch: {e}"))?;

        let prod_version = leader_conn.pick_version(ApiKey::Produce, 3, 9)?;
        let mut prod_req = ProduceRequest::default();
        prod_req.acks = -1;
        prod_req.timeout_ms = self.settings.request_timeout.as_millis().min(30_000) as i32;

        let mut tpd = TopicProduceData::default();
        tpd.name = TopicName(StrBytes::from_string(req.topic.clone()));
        let mut ppd = PartitionProduceData::default();
        ppd.index = target_partition;
        ppd.records = Some(batch_buf.freeze());
        tpd.partition_data.push(ppd);
        prod_req.topic_data.push(tpd);

        let resp = leader_conn.send_request(prod_version, &prod_req).await?;
        if let Some(pr) = resp.responses.into_iter().flat_map(|tr| tr.partition_responses).next() {
            if pr.error_code != 0 {
                return Err(format!(
                    "Kafka Produce failed for {}[{}]: {}",
                    req.topic,
                    pr.index,
                    kafka_error_string(pr.error_code, pr.error_message.as_ref())
                ));
            }
            let ts = if pr.log_append_time_ms >= 0 { pr.log_append_time_ms } else { now_ms };
            return Ok(SendMessageResponse {
                topic: req.topic,
                partition: Some(pr.index),
                offset: pr.base_offset,
                timestamp: Some(ts.to_string()),
            });
        }
        Err("Kafka Produce returned no partition response".to_string())
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn extra_non_empty<'a>(extra: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    extra.get(key).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty())
}

fn non_empty_owned(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn parse_bootstrap_servers(raw: &str) -> Result<Vec<(String, u16)>, String> {
    let mut servers = Vec::new();
    for entry in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let stripped = entry
            .strip_prefix("kafka://")
            .or_else(|| entry.strip_prefix("PLAINTEXT://"))
            .or_else(|| entry.strip_prefix("SASL_PLAINTEXT://"))
            .or_else(|| entry.strip_prefix("SSL://"))
            .or_else(|| entry.strip_prefix("SASL_SSL://"))
            .unwrap_or(entry);
        let (host, port) = if let Some(rest) = stripped.strip_prefix('[') {
            let (h, p_str) = rest
                .split_once("]:")
                .ok_or_else(|| format!("Invalid IPv6 Kafka bootstrap server '{entry}'"))?;
            let p = p_str
                .parse::<u16>()
                .map_err(|_| format!("Invalid port in Kafka bootstrap server '{entry}'"))?;
            (h.to_string(), p)
        } else if let Some((h, p_str)) = stripped.rsplit_once(':') {
            let p = p_str
                .parse::<u16>()
                .map_err(|_| format!("Invalid port in Kafka bootstrap server '{entry}'"))?;
            (h.trim().to_string(), p)
        } else {
            (stripped.to_string(), 9092)
        };
        if host.is_empty() {
            return Err(format!("Invalid Kafka bootstrap server '{entry}': empty host"));
        }
        servers.push((host, port));
    }
    if servers.is_empty() {
        return Err("Kafka bootstrap servers must contain at least one host:port".to_string());
    }
    Ok(servers)
}

fn broker_map_from_metadata(meta: &MetadataResponse) -> HashMap<i32, (String, u16)> {
    meta.brokers
        .iter()
        .filter_map(|b| {
            let port = u16::try_from(b.port).ok()?;
            Some((b.node_id.0, (b.host.to_string(), port)))
        })
        .collect()
}

fn kafka_error_string(code: i16, detail: Option<&StrBytes>) -> String {
    let name = code
        .err()
        .map(|e| format!("{e:?}"))
        .unwrap_or_else(|| format!("ErrorCode({code})"));
    match detail.map(|s| s.as_str().trim()).filter(|s| !s.is_empty()) {
        Some(msg) => format!("{name}: {msg}"),
        None => name,
    }
}

fn config_source_label(source: i8) -> &'static str {
    match source {
        1 => "DYNAMIC_TOPIC_CONFIG",
        2 => "DYNAMIC_BROKER_CONFIG",
        3 => "DYNAMIC_DEFAULT_BROKER_CONFIG",
        4 => "STATIC_BROKER_CONFIG",
        5 => "DEFAULT_CONFIG",
        6 => "DYNAMIC_BROKER_LOGGER_CONFIG",
        _ => "UNKNOWN",
    }
}

fn extract_config_pairs(value: &serde_json::Value) -> Result<Vec<(String, String)>, String> {
    let mut pairs = Vec::new();
    if let Some(arr) = value.as_array() {
        for item in arr {
            let key = item.get("key").and_then(|v| v.as_str()).ok_or("Missing config key")?;
            let val = item.get("value").and_then(|v| v.as_str()).unwrap_or_default();
            pairs.push((key.to_string(), val.to_string()));
        }
    } else if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            let val = match v {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Null => String::new(),
                other => other.to_string(),
            };
            pairs.push((k.clone(), val));
        }
    }
    Ok(pairs)
}

/// Decode Kafka `ConsumerProtocolAssignment` binary payload (`member_assignment` bytes).
fn decode_consumer_assignment(raw: &[u8]) -> Vec<(String, i32)> {
    let mut out = Vec::new();
    if raw.len() < 6 {
        return out;
    }
    let mut buf = raw;
    let _version = buf.get_i16();
    let topic_count = buf.get_i32();
    if topic_count <= 0 || topic_count > 10_000 {
        return out;
    }
    for _ in 0..topic_count {
        if buf.remaining() < 2 {
            break;
        }
        let name_len = buf.get_i16();
        if name_len < 0 || buf.remaining() < name_len as usize + 4 {
            break;
        }
        let name_bytes = &buf[..name_len as usize];
        let topic = String::from_utf8_lossy(name_bytes).into_owned();
        buf.advance(name_len as usize);
        let part_count = buf.get_i32();
        if part_count < 0 || buf.remaining() < (part_count as usize).saturating_mul(4) {
            break;
        }
        for _ in 0..part_count {
            let p = buf.get_i32();
            out.push((topic.clone(), p));
        }
    }
    out
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC-SHA256 accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn hmac_sha512(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(key).expect("HMAC-SHA512 accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn build_tls_config(settings: &KafkaConnectionSettings) -> Result<ClientConfig, String> {
    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    if let Some(ca_path) = &settings.ca_cert_path {
        let pem = std::fs::read(ca_path)
            .map_err(|e| format!("Failed to read Kafka CA certificate '{ca_path}': {e}"))?;
        let mut cursor = Cursor::new(pem);
        let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cursor)
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Failed to parse Kafka CA certificate '{ca_path}': {e}"))?;
        for cert in certs {
            root_store
                .add(cert)
                .map_err(|e| format!("Failed to add Kafka CA certificate '{ca_path}': {e}"))?;
        }
    }

    let builder = ClientConfig::builder().with_root_certificates(root_store);
    let mut config = match (&settings.client_cert_path, &settings.client_key_path) {
        (Some(cert_path), Some(key_path)) => {
            let cert_pem = std::fs::read(cert_path)
                .map_err(|e| format!("Failed to read Kafka client cert '{cert_path}': {e}"))?;
            let key_pem = std::fs::read(key_path)
                .map_err(|e| format!("Failed to read Kafka client key '{key_path}': {e}"))?;
            let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut Cursor::new(cert_pem))
                .collect::<Result<_, _>>()
                .map_err(|e| format!("Failed to parse Kafka client cert '{cert_path}': {e}"))?;
            let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut Cursor::new(key_pem))
                .map_err(|e| format!("Failed to parse Kafka client key '{key_path}': {e}"))?
                .ok_or_else(|| format!("No private key found in '{key_path}'"))?;
            builder
                .with_client_auth_cert(certs, key)
                .map_err(|e| format!("Failed to configure Kafka client TLS identity: {e}"))?
        }
        _ => builder.with_no_client_auth(),
    };

    if settings.tls_skip_verify {
        config.dangerous().set_certificate_verifier(Arc::new(NoCertificateVerification));
    }
    Ok(config)
}

#[derive(Debug)]
struct NoCertificateVerification;

impl ServerCertVerifier for NoCertificateVerification {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ECDSA_NISTP521_SHA512,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::ED25519,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bootstrap_servers_with_and_without_schemes() {
        let parsed = parse_bootstrap_servers("127.0.0.1:9092, SASL_PLAINTEXT://broker2:9093, broker3").unwrap();
        assert_eq!(
            parsed,
            vec![
                ("127.0.0.1".to_string(), 9092),
                ("broker2".to_string(), 9093),
                ("broker3".to_string(), 9092),
            ]
        );
    }

    #[test]
    fn decodes_consumer_protocol_assignment() {
        let mut buf = BytesMut::new();
        buf.put_i16(0); // version
        buf.put_i32(1); // 1 topic
        buf.put_i16(6); // "orders"
        buf.put_slice(b"orders");
        buf.put_i32(2); // 2 partitions
        buf.put_i32(0);
        buf.put_i32(2);
        let assignments = decode_consumer_assignment(&buf);
        assert_eq!(assignments, vec![("orders".to_string(), 0), ("orders".to_string(), 2)]);
    }

    /// Live integration smoke test against `examples/` Kafka 3.8 KRaft + SASL_PLAINTEXT broker.
    /// Run with: `cargo test -p dbx-admin --features mq-admin live_kafka_example_broker -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_kafka_example_broker_smoke() {
        let cfg = MqAdminConfig {
            system_kind: MqSystemKind::Kafka,
            admin_url: String::new(),
            auth: MqAuth::Basic {
                username: "dbx_admin".to_string(),
                password: "DbxKafkaAdmin_2026".to_string(),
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
                "bootstrapServers": "127.0.0.1:9092",
                "securityProtocol": "SASL_PLAINTEXT",
                "saslMechanism": "PLAIN"
            }),
        };

        let admin = KafkaAdmin::new(cfg).await.expect("connect to local Kafka");

        // 1. Test connection & cluster info
        let info = admin.test_connection().await.expect("test_connection");
        assert_eq!(info.system_kind, MqSystemKind::Kafka);
        assert_eq!(info.resolved_profile, "kafka-native");
        println!("test_connection: {:?}", info.extra);

        let cluster = admin.get_cluster_info().await.expect("get_cluster_info");
        assert!(cluster.broker_count >= 1);
        println!("cluster_id={:?} brokers={}", cluster.cluster_id, cluster.broker_count);

        // 2. List topics
        let ns = NamespaceRef { tenant: "_kafka".into(), namespace: "_kafka".into() };
        let topics = admin.list_topics(&ns, ListTopicsOpts::default()).await.expect("list_topics");
        let topic_names: Vec<&str> = topics.iter().map(|t| t.name.as_str()).collect();
        println!("topics: {topic_names:?}");
        assert!(topic_names.contains(&"orders.events"));
        assert!(topic_names.contains(&"orders.dlq"));

        // 3. Topic stats & config
        let orders_ref = TopicRef { topic: "orders.events".into(), ..Default::default() };
        let stats = admin.get_topic_stats(&orders_ref).await.expect("get_topic_stats");
        assert!(stats.msg_in_counter >= 5, "expected >= 5 seeded messages, got {}", stats.msg_in_counter);
        println!("orders.events stats: total={}", stats.msg_in_counter);

        let topic_cfg = admin.get_topic_internal_stats(&orders_ref).await.expect("get_topic_internal_stats");
        assert!(topic_cfg.get("configs").and_then(|v| v.as_object()).is_some());

        // 4. Broker config
        let broker_id = cluster.brokers[0].id;
        let broker_cfg = admin.get_broker_config(broker_id).await.expect("get_broker_config");
        assert_eq!(broker_cfg.get("configSupported").and_then(|v| v.as_bool()), Some(true));

        // 5. Consumer group snapshot & topic subscriptions
        let snapshot = admin.get_kafka_consumer_group_snapshot().await.expect("consumer group snapshot");
        println!("consumer groups: {:?}", snapshot.groups.iter().map(|g| (&g.group_id, &g.state, g.total_lag)).collect::<Vec<_>>());
        assert!(snapshot.groups.iter().any(|g| g.group_id == "order-processor-group"));

        let subs = admin.list_subscriptions(&orders_ref).await.expect("list_subscriptions");
        assert!(subs.iter().any(|s| s.name == "order-processor-group"));

        // 6. Peek messages
        let peek = admin
            .peek_messages(
                &orders_ref,
                "",
                10,
                PeekMessagesOptions {
                    start_position: Some(PeekStartPosition::Earliest),
                    ..Default::default()
                },
            )
            .await
            .expect("peek_messages");
        println!("peeked {} messages from orders.events", peek.messages.len());
        assert!(peek.messages.len() >= 5);
        assert!(peek.messages.iter().any(|m| m.payload_text.as_deref().unwrap_or("").contains("ORD-2026-10001")));

        // 7. Create temp topic -> Send message -> Peek -> Delete temp topic
        let temp_name = format!("dbx.smoke.{}", uuid::Uuid::new_v4().simple());
        let temp_ref = TopicRef { topic: temp_name.clone(), ..Default::default() };
        admin.create_topic(&temp_ref, Some(2)).await.expect("create_topic");
        let sent = admin
            .send_message(SendMessageRequest {
                topic: temp_name.clone(),
                key: Some("k1".into()),
                payload_base64: base64::engine::general_purpose::STANDARD.encode(b"hello-native-kafka"),
                payload_text: None,
                headers: HashMap::from([("x-source".into(), "dbx-test".into())]),
                properties: None,
                partition: Some(1),
                exchange: None,
                routing_key: None,
                namespace: None,
            })
            .await
            .expect("send_message");
        assert_eq!(sent.partition, Some(1));
        assert_eq!(sent.offset, 0);

        let peek_temp = admin
            .peek_messages(
                &temp_ref,
                "",
                5,
                PeekMessagesOptions {
                    start_position: Some(PeekStartPosition::Earliest),
                    ..Default::default()
                },
            )
            .await
            .expect("peek temp topic");
        assert_eq!(peek_temp.messages.len(), 1);
        assert_eq!(peek_temp.messages[0].key.as_deref(), Some("k1"));
        assert_eq!(peek_temp.messages[0].payload_text.as_deref(), Some("hello-native-kafka"));
        assert_eq!(peek_temp.messages[0].headers.get("x-source").map(String::as_str), Some("dbx-test"));

        admin.delete_topic(&temp_ref, false).await.expect("delete_topic");
        println!("ALL LIVE KAFKA SMOKE CHECKS PASSED!");
    }
}
