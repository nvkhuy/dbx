use dbx_core::models::connection::{ConnectionConfig, DatabaseType, TransportLayerConfig};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, checkbox_control, db_logo, h_flex,
    icon, primary_button, prod_badge, readonly_badge, toggle_switch, toolbar_button, v_flex,
};
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, MouseButton, SharedString, Subscription, Window,
    div, prelude::*, px, rgb,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    ConnectionFormDraft, DbxCoreGlobal, V1_ENGINES, V1EngineCategory, V1EngineSpec,
    build_full_connection_config, parse_connection_url, save_connection_config,
    test_connection_config, v1_engine_by_key, v1_engine_for_config,
};

#[derive(Clone, Debug)]
pub enum ConnectionModalEvent {
    Saved {
        config: ConnectionConfig,
        all_connections: Vec<ConnectionConfig>,
        connect_after: bool,
    },
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModalStep {
    SelectEngine,
    Configure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModalTab {
    Basic,
    SslTls,
    Transport,
    Advanced,
}

const COLOR_SWATCHES: &[(&str, u32)] = &[
    ("", 0x6b7280),
    ("#3b82f6", 0x3b82f6),
    ("#10b981", 0x10b981),
    ("#f59e0b", 0xf59e0b),
    ("#ef4444", 0xef4444),
    ("#8b5cf6", 0x8b5cf6),
    ("#06b6d4", 0x06b6d4),
];

/// Two-step v1-parity Connection Dialog supporting the exact 11 local-only DBX engines,
/// URL parser, engine-specific forms, SSH/SSL/Advanced tabs, and Save / Save & Connect.
pub struct ConnectionModalView {
    theme: DbxTheme,
    step: ModalStep,
    picker_category: V1EngineCategory,
    picker_grid_mode: bool,
    picker_search_input: Entity<TextFieldView>,
    picker_search_query: String,

    active_tab: ModalTab,
    base_config: Option<ConnectionConfig>,
    editing_id: Option<String>,
    engine_key: &'static str,
    color: Option<String>,
    read_only: bool,
    is_production: bool,
    save_password: bool,

    url_input: Entity<TextFieldView>,

    name_input: Entity<TextFieldView>,
    host_input: Entity<TextFieldView>,
    port_input: Entity<TextFieldView>,
    user_input: Entity<TextFieldView>,
    password_input: Entity<TextFieldView>,
    database_input: Entity<TextFieldView>,

    redis_mode: String,
    redis_separator: String,
    es_mode: String,
    es_api_key_input: Entity<TextFieldView>,
    kafka_sasl_mech: String,
    rabbit_amqp_port_input: Entity<TextFieldView>,

    ssh_enabled: bool,
    ssh_auth_method: String,
    ssh_host_input: Entity<TextFieldView>,
    ssh_port_input: Entity<TextFieldView>,
    ssh_user_input: Entity<TextFieldView>,
    ssh_password_input: Entity<TextFieldView>,
    ssh_key_path_input: Entity<TextFieldView>,
    ssh_passphrase_input: Entity<TextFieldView>,

    ssl_enabled: bool,
    ca_cert_input: Entity<TextFieldView>,
    client_cert_input: Entity<TextFieldView>,
    client_key_input: Entity<TextFieldView>,

    connect_timeout_input: Entity<TextFieldView>,
    query_timeout_input: Entity<TextFieldView>,
    conn_string_input: Entity<TextFieldView>,
    init_script_input: Entity<TextFieldView>,

    _subs: Vec<Subscription>,
    testing: bool,
    saving: bool,
    feedback: Option<(bool, SharedString)>,
}

impl EventEmitter<ConnectionModalEvent> for ConnectionModalView {}

impl ConnectionModalView {
    pub fn new_for_engine(engine: DatabaseType, theme: DbxTheme, cx: &mut Context<Self>) -> Self {
        let mut modal = Self::new(None, theme, cx);
        let key = V1_ENGINES
            .iter()
            .find(|e| e.db_type == engine && e.driver_profile.is_none())
            .map(|e| e.key)
            .unwrap_or("postgres");
        modal.select_engine_spec(v1_engine_by_key(key), cx);
        modal.step = ModalStep::Configure;
        modal
    }

    pub fn new_for_engine_key(engine_key: &str, theme: DbxTheme, cx: &mut Context<Self>) -> Self {
        let mut modal = Self::new(None, theme, cx);
        modal.select_engine_spec(v1_engine_by_key(engine_key), cx);
        modal.step = ModalStep::Configure;
        modal
    }

    pub fn new(
        existing: Option<ConnectionConfig>,
        theme: DbxTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let editing_id = existing.as_ref().map(|c| c.id.clone());
        let step = if existing.is_some() {
            ModalStep::Configure
        } else {
            ModalStep::SelectEngine
        };

        let spec = existing
            .as_ref()
            .map(v1_engine_for_config)
            .unwrap_or(&V1_ENGINES[0]);

        let name_val = existing
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("Local {}", spec.label));
        let host_val = existing
            .as_ref()
            .map(|c| c.host.clone())
            .unwrap_or_else(|| {
                if spec.db_type == DatabaseType::Sqlite {
                    String::new()
                } else {
                    "127.0.0.1".to_string()
                }
            });
        let port_val = existing
            .as_ref()
            .map(|c| c.port.to_string())
            .unwrap_or_else(|| spec.default_port.to_string());
        let user_val = existing
            .as_ref()
            .map(|c| c.username.clone())
            .unwrap_or_else(|| spec.default_user.to_string());
        let pass_val = existing
            .as_ref()
            .map(|c| c.password.clone())
            .unwrap_or_default();
        let db_val = existing
            .as_ref()
            .and_then(|c| c.database.clone())
            .unwrap_or_else(|| spec.default_database.to_string());

        let color = existing.as_ref().and_then(|c| c.color.clone());
        let read_only = existing.as_ref().is_some_and(|c| c.read_only);
        let is_production = existing.as_ref().is_some_and(|c| c.is_production);
        let save_password = existing.as_ref().map(|c| c.save_password).unwrap_or(true);

        let existing_ssh = existing.as_ref().and_then(|c| {
            c.transport_layers.iter().find_map(|layer| match layer {
                TransportLayerConfig::Ssh(s) => Some(s.clone()),
                _ => None,
            })
        });
        let ssh_enabled = existing_ssh.as_ref().is_some_and(|s| s.enabled);
        let ssh_auth_method = existing_ssh
            .as_ref()
            .map(|s| {
                if !s.auth_method.is_empty() {
                    s.auth_method.clone()
                } else if !s.key_path.is_empty() {
                    "key".to_string()
                } else {
                    "password".to_string()
                }
            })
            .unwrap_or_else(|| "password".to_string());

        let ssl_enabled = existing.as_ref().is_some_and(|c| c.ssl);

        let ext = existing.as_ref().and_then(|c| c.external_config.as_ref());
        let es_api_key_val = ext
            .and_then(|v| v.get("apiKey"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let es_mode = ext
            .and_then(|v| v.get("connectionMode"))
            .and_then(|v| v.as_str())
            .unwrap_or("direct")
            .to_string();
        let kafka_sasl_mech = ext
            .and_then(|v| v.get("extra"))
            .and_then(|e| e.get("saslMechanism"))
            .and_then(|v| v.as_str())
            .unwrap_or("none")
            .to_string();
        let rabbit_amqp_port = ext
            .and_then(|v| v.get("extra"))
            .and_then(|e| e.get("amqpPort"))
            .and_then(|v| v.as_u64())
            .map(|p| p.to_string())
            .unwrap_or_else(|| "5672".to_string());

        let picker_search_input = cx.new(|cx| {
            TextFieldView::new("engine-picker-search", "Search 11 engines...", theme, cx)
        });
        let url_input = cx.new(|cx| {
            TextFieldView::new(
                "conn-url-parse",
                "Paste URL (postgres://, mysql://, redis://, mongodb://, amqp://...)",
                theme,
                cx,
            )
            .with_monospace(true)
        });

        let name_input = cx.new(|cx| {
            TextFieldView::new("conn-name", "Connection name", theme, cx).with_value(name_val)
        });
        let host_input = cx.new(|cx| {
            TextFieldView::new("conn-host", "127.0.0.1 or /path/to/file.sqlite", theme, cx)
                .with_value(host_val)
                .with_monospace(true)
        });
        let port_input = cx.new(|cx| {
            TextFieldView::new("conn-port", "5432", theme, cx)
                .with_value(port_val)
                .with_monospace(true)
        });
        let user_input = cx.new(|cx| {
            TextFieldView::new("conn-user", "Username", theme, cx)
                .with_value(user_val)
                .with_monospace(true)
        });
        let password_input = cx.new(|cx| {
            TextFieldView::new("conn-pass", "Password", theme, cx)
                .with_value(pass_val)
                .with_masked(true)
        });
        let database_input = cx.new(|cx| {
            TextFieldView::new("conn-db", "Default database / vhost (optional)", theme, cx)
                .with_value(db_val)
                .with_monospace(true)
        });

        let es_api_key_input = cx.new(|cx| {
            TextFieldView::new("es-api-key", "Optional Base64 API key", theme, cx)
                .with_value(es_api_key_val)
                .with_masked(true)
        });
        let rabbit_amqp_port_input = cx.new(|cx| {
            TextFieldView::new("rabbit-amqp-port", "5672", theme, cx)
                .with_value(rabbit_amqp_port)
                .with_monospace(true)
        });

        let ssh_host_input = cx.new(|cx| {
            TextFieldView::new("ssh-host", "bastion.example.com", theme, cx)
                .with_value(existing_ssh.as_ref().map(|s| s.host.clone()).unwrap_or_default())
                .with_monospace(true)
        });
        let ssh_port_input = cx.new(|cx| {
            TextFieldView::new("ssh-port", "22", theme, cx)
                .with_value(
                    existing_ssh
                        .as_ref()
                        .map(|s| s.port.to_string())
                        .unwrap_or_else(|| "22".to_string()),
                )
                .with_monospace(true)
        });
        let ssh_user_input = cx.new(|cx| {
            TextFieldView::new("ssh-user", "root", theme, cx)
                .with_value(
                    existing_ssh
                        .as_ref()
                        .map(|s| s.user.clone())
                        .unwrap_or_else(|| "root".to_string()),
                )
                .with_monospace(true)
        });
        let ssh_password_input = cx.new(|cx| {
            TextFieldView::new("ssh-pass", "SSH password", theme, cx)
                .with_value(
                    existing_ssh
                        .as_ref()
                        .map(|s| s.password.clone())
                        .unwrap_or_default(),
                )
                .with_masked(true)
        });
        let ssh_key_path_input = cx.new(|cx| {
            TextFieldView::new("ssh-key-path", "~/.ssh/id_ed25519", theme, cx)
                .with_value(
                    existing_ssh
                        .as_ref()
                        .map(|s| s.key_path.clone())
                        .unwrap_or_default(),
                )
                .with_monospace(true)
        });
        let ssh_passphrase_input = cx.new(|cx| {
            TextFieldView::new("ssh-passphrase", "Key passphrase (optional)", theme, cx)
                .with_value(
                    existing_ssh
                        .as_ref()
                        .map(|s| s.key_passphrase.clone())
                        .unwrap_or_default(),
                )
                .with_masked(true)
        });

        let ca_cert_input = cx.new(|cx| {
            TextFieldView::new("ssl-ca", "/path/to/ca-cert.pem", theme, cx)
                .with_value(existing.as_ref().map(|c| c.ca_cert_path.clone()).unwrap_or_default())
                .with_monospace(true)
        });
        let client_cert_input = cx.new(|cx| {
            TextFieldView::new("ssl-cert", "/path/to/client-cert.pem", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .map(|c| c.client_cert_path.clone())
                        .unwrap_or_default(),
                )
                .with_monospace(true)
        });
        let client_key_input = cx.new(|cx| {
            TextFieldView::new("ssl-key", "/path/to/client-key.pem", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .map(|c| c.client_key_path.clone())
                        .unwrap_or_default(),
                )
                .with_monospace(true)
        });

        let connect_timeout_input = cx.new(|cx| {
            TextFieldView::new("conn-timeout", "15", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .map(|c| c.connect_timeout_secs.to_string())
                        .unwrap_or_else(|| "15".to_string()),
                )
                .with_monospace(true)
        });
        let query_timeout_input = cx.new(|cx| {
            TextFieldView::new("query-timeout", "30", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .map(|c| c.query_timeout_secs.to_string())
                        .unwrap_or_else(|| "30".to_string()),
                )
                .with_monospace(true)
        });
        let conn_string_input = cx.new(|cx| {
            TextFieldView::new("conn-string", "Optional full URI override", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .and_then(|c| c.connection_string.clone())
                        .unwrap_or_default(),
                )
                .with_monospace(true)
        });
        let init_script_input = cx.new(|cx| {
            TextFieldView::new("init-script", "Optional session init SQL", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .and_then(|c| c.init_script.clone())
                        .unwrap_or_default(),
                )
                .with_monospace(true)
        });

        let mut _subs = Vec::new();
        _subs.push(cx.subscribe(
            &picker_search_input,
            |this, _, ev: &TextFieldEvent, cx| match ev {
                TextFieldEvent::Changed(txt) => {
                    this.picker_search_query = txt.clone();
                    cx.notify();
                }
                TextFieldEvent::Cancel => cx.emit(ConnectionModalEvent::Close),
                _ => {}
            },
        ));
        _subs.push(cx.subscribe(&url_input, |this, _, ev: &TextFieldEvent, cx| match ev {
            TextFieldEvent::Submit(_) => this.apply_parsed_url(cx),
            TextFieldEvent::Cancel => cx.emit(ConnectionModalEvent::Close),
            _ => {}
        }));

        for field in [
            &name_input,
            &host_input,
            &port_input,
            &user_input,
            &password_input,
            &database_input,
            &ssh_host_input,
            &ssh_port_input,
            &ssh_user_input,
            &ssh_password_input,
            &ssh_key_path_input,
            &ca_cert_input,
        ] {
            _subs.push(cx.subscribe(field, |this, _, ev: &TextFieldEvent, cx| match ev {
                TextFieldEvent::Submit(_) => {
                    let connect = this.editing_id.is_none();
                    this.save(connect, cx);
                }
                TextFieldEvent::Cancel => cx.emit(ConnectionModalEvent::Close),
                _ => {}
            }));
        }

        Self {
            theme,
            step,
            picker_category: V1EngineCategory::All,
            picker_grid_mode: true,
            picker_search_input,
            picker_search_query: String::new(),
            active_tab: ModalTab::Basic,
            base_config: existing,
            editing_id,
            engine_key: spec.key,
            color,
            read_only,
            is_production,
            save_password,
            url_input,
            name_input,
            host_input,
            port_input,
            user_input,
            password_input,
            database_input,
            redis_mode: "standalone".to_string(),
            redis_separator: ":".to_string(),
            es_mode,
            es_api_key_input,
            kafka_sasl_mech,
            rabbit_amqp_port_input,
            ssh_enabled,
            ssh_auth_method,
            ssh_host_input,
            ssh_port_input,
            ssh_user_input,
            ssh_password_input,
            ssh_key_path_input,
            ssh_passphrase_input,
            ssl_enabled,
            ca_cert_input,
            client_cert_input,
            client_key_input,
            connect_timeout_input,
            query_timeout_input,
            conn_string_input,
            init_script_input,
            _subs,
            testing: false,
            saving: false,
            feedback: None,
        }
    }

    pub fn focus_initial(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.step == ModalStep::SelectEngine {
            self.picker_search_input.update(cx, |f, cx| f.focus(window, cx));
        } else {
            self.name_input.update(cx, |f, cx| f.focus(window, cx));
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.picker_search_input,
            &self.url_input,
            &self.name_input,
            &self.host_input,
            &self.port_input,
            &self.user_input,
            &self.password_input,
            &self.database_input,
            &self.es_api_key_input,
            &self.rabbit_amqp_port_input,
            &self.ssh_host_input,
            &self.ssh_port_input,
            &self.ssh_user_input,
            &self.ssh_password_input,
            &self.ssh_key_path_input,
            &self.ssh_passphrase_input,
            &self.ca_cert_input,
            &self.client_cert_input,
            &self.client_key_input,
            &self.connect_timeout_input,
            &self.query_timeout_input,
            &self.conn_string_input,
            &self.init_script_input,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn current_spec(&self) -> &'static V1EngineSpec {
        v1_engine_by_key(self.engine_key)
    }

    fn select_engine_spec(&mut self, spec: &'static V1EngineSpec, cx: &mut Context<Self>) {
        self.engine_key = spec.key;
        if self.editing_id.is_none() {
            self.name_input
                .update(cx, |f, cx| f.set_value(format!("Local {}", spec.label), cx));
        }
        self.port_input
            .update(cx, |f, cx| f.set_value(spec.default_port.to_string(), cx));
        self.user_input
            .update(cx, |f, cx| f.set_value(spec.default_user, cx));
        self.database_input
            .update(cx, |f, cx| f.set_value(spec.default_database, cx));
        if spec.db_type == DatabaseType::Sqlite {
            let cur_host = self.host_input.read(cx).value().to_string();
            if cur_host == "127.0.0.1" || cur_host == "localhost" {
                self.host_input.update(cx, |f, cx| f.set_value("", cx));
            }
        } else if self.host_input.read(cx).value().trim().is_empty() {
            self.host_input
                .update(cx, |f, cx| f.set_value("127.0.0.1", cx));
        }
        self.feedback = None;
        cx.notify();
    }

    fn apply_parsed_url(&mut self, cx: &mut Context<Self>) {
        let raw = self.url_input.read(cx).value().to_string();
        match parse_connection_url(&raw) {
            Ok(parsed) => {
                let spec = v1_engine_by_key(parsed.engine_key);
                self.engine_key = spec.key;
                self.host_input
                    .update(cx, |f, cx| f.set_value(parsed.host.clone(), cx));
                self.port_input
                    .update(cx, |f, cx| f.set_value(parsed.port.to_string(), cx));
                self.user_input
                    .update(cx, |f, cx| f.set_value(parsed.username.clone(), cx));
                self.password_input
                    .update(cx, |f, cx| f.set_value(parsed.password.clone(), cx));
                self.database_input
                    .update(cx, |f, cx| f.set_value(parsed.database.clone(), cx));
                self.ssl_enabled = parsed.ssl;
                if let Some(conn_str) = parsed.raw_connection_string {
                    self.conn_string_input
                        .update(cx, |f, cx| f.set_value(conn_str, cx));
                }
                if self.editing_id.is_none() {
                    let label = if !parsed.database.is_empty() {
                        format!("{} ({})", spec.label, parsed.database)
                    } else {
                        format!("{} ({})", spec.label, parsed.host)
                    };
                    self.name_input.update(cx, |f, cx| f.set_value(label, cx));
                }
                self.step = ModalStep::Configure;
                self.feedback = Some((
                    true,
                    SharedString::from(format!("Parsed {} connection URL", spec.label)),
                ));
                cx.notify();
            }
            Err(err) => {
                self.feedback = Some((false, SharedString::from(err)));
                cx.notify();
            }
        }
    }

    fn build_external_config(&self, cx: &Context<Self>) -> Option<serde_json::Value> {
        let spec = self.current_spec();
        let host = self.host_input.read(cx).value().trim().to_string();
        let port = self
            .port_input
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(spec.default_port);
        let user = self.user_input.read(cx).value().trim().to_string();
        let pass = self.password_input.read(cx).value().to_string();
        let db = self.database_input.read(cx).value().trim().to_string();

        match spec.key {
            "kafka" => {
                let bootstrap = if host.contains(':') {
                    host.clone()
                } else {
                    format!("{host}:{port}")
                };
                let auth = if self.kafka_sasl_mech == "none" {
                    serde_json::json!({ "kind": "none" })
                } else {
                    serde_json::json!({
                        "kind": "basic",
                        "username": user,
                        "password": pass,
                    })
                };
                Some(serde_json::json!({
                    "systemKind": "kafka",
                    "adminUrl": "",
                    "auth": auth,
                    "tls": self.ssl_enabled,
                    "extra": {
                        "bootstrapServers": bootstrap,
                        "saslMechanism": self.kafka_sasl_mech,
                    }
                }))
            }
            "rabbitmq" => {
                let scheme = if self.ssl_enabled { "https" } else { "http" };
                let amqp_port = self
                    .rabbit_amqp_port_input
                    .read(cx)
                    .value()
                    .trim()
                    .parse::<u16>()
                    .unwrap_or(5672);
                let vhost = if db.is_empty() { "/".to_string() } else { db };
                Some(serde_json::json!({
                    "systemKind": "rabbitmq",
                    "adminUrl": format!("{scheme}://{host}:{port}"),
                    "auth": {
                        "kind": "basic",
                        "username": user,
                        "password": pass,
                    },
                    "tls": self.ssl_enabled,
                    "extra": {
                        "amqpHost": host,
                        "amqpPort": amqp_port,
                        "vhost": vhost,
                    }
                }))
            }
            "elasticsearch" => {
                let api_key = self.es_api_key_input.read(cx).value().trim().to_string();
                let mut map = serde_json::Map::new();
                map.insert(
                    "connectionMode".to_string(),
                    serde_json::Value::String(self.es_mode.clone()),
                );
                if !api_key.is_empty() {
                    map.insert("apiKey".to_string(), serde_json::Value::String(api_key));
                }
                Some(serde_json::Value::Object(map))
            }
            "redis" => Some(serde_json::json!({
                "redisMode": self.redis_mode,
                "keySeparator": self.redis_separator,
            })),
            _ => self.base_config.as_ref().and_then(|c| c.external_config.clone()),
        }
    }

    fn build_config(&self, cx: &Context<Self>) -> Result<ConnectionConfig, String> {
        let spec = self.current_spec();
        let name = self.name_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return Err("Connection name is required".to_string());
        }
        let host = self.host_input.read(cx).value().trim().to_string();
        if host.is_empty() {
            return Err(if spec.db_type == DatabaseType::Sqlite {
                "SQLite file path is required".to_string()
            } else {
                "Host is required".to_string()
            });
        }
        let port = if spec.db_type == DatabaseType::Sqlite {
            0
        } else {
            self.port_input
                .read(cx)
                .value()
                .trim()
                .parse::<u16>()
                .map_err(|_| "Port must be a number between 1 and 65535".to_string())?
        };
        let ssh_port = self
            .ssh_port_input
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(22);
        let connect_timeout_secs = self
            .connect_timeout_input
            .read(cx)
            .value()
            .trim()
            .parse::<u64>()
            .unwrap_or(15);
        let query_timeout_secs = self
            .query_timeout_input
            .read(cx)
            .value()
            .trim()
            .parse::<u64>()
            .unwrap_or(30);

        let draft = ConnectionFormDraft {
            id: self.editing_id.clone(),
            name,
            db_type: spec.db_type,
            driver_profile: spec.driver_profile.map(str::to_string),
            host,
            port,
            username: self.user_input.read(cx).value().trim().to_string(),
            password: self.password_input.read(cx).value().to_string(),
            save_password: self.save_password,
            database: Some(self.database_input.read(cx).value().trim().to_string()),
            color: self.color.clone(),
            read_only: self.read_only,
            is_production: self.is_production,
            ssh_enabled: self.ssh_enabled,
            ssh_host: self.ssh_host_input.read(cx).value().trim().to_string(),
            ssh_port,
            ssh_user: self.ssh_user_input.read(cx).value().trim().to_string(),
            ssh_password: self.ssh_password_input.read(cx).value().to_string(),
            ssh_key_path: self.ssh_key_path_input.read(cx).value().trim().to_string(),
            ssh_key_passphrase: self.ssh_passphrase_input.read(cx).value().to_string(),
            ssh_auth_method: self.ssh_auth_method.clone(),
            ssl: self.ssl_enabled,
            ca_cert_path: self.ca_cert_input.read(cx).value().trim().to_string(),
            client_cert_path: self.client_cert_input.read(cx).value().trim().to_string(),
            client_key_path: self.client_key_input.read(cx).value().trim().to_string(),
            connect_timeout_secs,
            query_timeout_secs,
            connection_string: Some(self.conn_string_input.read(cx).value().trim().to_string()),
            init_script: Some(self.init_script_input.read(cx).value().trim().to_string()),
            external_config: self.build_external_config(cx),
        };

        build_full_connection_config(&draft, self.base_config.as_ref())
    }

    fn test_connection(&mut self, cx: &mut Context<Self>) {
        let config = match self.build_config(cx) {
            Ok(c) => c,
            Err(err) => {
                self.feedback = Some((false, SharedString::from(err)));
                cx.notify();
                return;
            }
        };

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        self.testing = true;
        self.feedback = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move { test_connection_config(&state, &config).await });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(msg)) => {
                let _ = this.update(cx, |m, cx| {
                    m.testing = false;
                    m.feedback = Some((true, SharedString::from(msg)));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |m, cx| {
                    m.testing = false;
                    m.feedback = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn save(&mut self, connect_after: bool, cx: &mut Context<Self>) {
        let config = match self.build_config(cx) {
            Ok(c) => c,
            Err(err) => {
                self.feedback = Some((false, SharedString::from(err)));
                cx.notify();
                return;
            }
        };

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let saved_cfg = config.clone();
        self.saving = true;
        self.feedback = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move { save_connection_config(&state, config).await });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(all_connections)) => {
                let _ = this.update(cx, |m, cx| {
                    m.saving = false;
                    cx.emit(ConnectionModalEvent::Saved {
                        config: saved_cfg,
                        all_connections,
                        connect_after,
                    });
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |m, cx| {
                    m.saving = false;
                    m.feedback = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn field_row(
        &self,
        label: &'static str,
        input: &Entity<TextFieldView>,
        flex_grow: bool,
    ) -> gpui::Div {
        let theme = self.theme;
        let mut col = v_flex()
            .gap(px(4.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_secondary)
                    .child(label),
            )
            .child(input.clone());
        if flex_grow {
            col = col.flex_1();
        }
        col
    }

    fn pill_button(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        active: bool,
        theme: &DbxTheme,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id.into())
            .px(px(9.0))
            .py(px(4.0))
            .rounded(theme.r_sm())
            .text_xs()
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .bg(if active {
                theme.accent_soft
            } else {
                theme.bg_elevated.into()
            })
            .text_color(if active {
                theme.accent
            } else {
                theme.text_secondary
            })
            .border_1()
            .border_color(if active {
                theme.accent
            } else {
                theme.border_subtle
            })
            .cursor_pointer()
            .child(label.into())
    }

    fn render_engine_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let q = self.picker_search_query.trim().to_ascii_lowercase();

        let filtered: Vec<&'static V1EngineSpec> = V1_ENGINES
            .iter()
            .filter(|e| {
                (self.picker_category == V1EngineCategory::All
                    || e.category == self.picker_category)
                    && (q.is_empty()
                        || e.label.to_ascii_lowercase().contains(&q)
                        || e.key.contains(&q)
                        || e.short_desc.to_ascii_lowercase().contains(&q))
            })
            .collect();

        let mut category_bar = h_flex().gap(px(4.0)).flex_wrap();
        for &cat in V1EngineCategory::ALL {
            let active = self.picker_category == cat;
            category_bar = category_bar.child(
                Self::pill_button(format!("cat-{}", cat.label()), cat.label(), active, &theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.picker_category = cat;
                        cx.notify();
                    })),
            );
        }

        let cards_area = if self.picker_grid_mode {
            let mut grid = h_flex().flex_wrap().gap(px(10.0));
            for spec in filtered {
                let selected = self.engine_key == spec.key;
                grid = grid.child(
                    v_flex()
                        .id(SharedString::from(format!("pick-card-{}", spec.key)))
                        .w(px(210.0))
                        .p(px(12.0))
                        .gap(px(6.0))
                        .rounded(theme.r_md())
                        .bg(if selected {
                            theme.accent_soft
                        } else {
                            theme.bg_elevated.into()
                        })
                        .border_1()
                        .border_color(if selected {
                            theme.accent
                        } else {
                            theme.border_subtle
                        })
                        .cursor_pointer()
                        .hover(move |s| s.border_color(theme.accent))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_engine_spec(spec, cx);
                            this.step = ModalStep::Configure;
                            this.name_input.update(cx, |f, cx| f.focus(window, cx));
                        }))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(db_logo(spec.key, 20.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(spec.label),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(spec.short_desc),
                        )
                        .child(badge(spec.category.label(), &theme)),
                );
            }
            grid.into_any_element()
        } else {
            let mut list = v_flex().gap(px(4.0));
            for spec in filtered {
                list = list.child(
                    h_flex()
                        .id(SharedString::from(format!("pick-row-{}", spec.key)))
                        .px(px(10.0))
                        .py(px(8.0))
                        .gap(px(10.0))
                        .items_center()
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .cursor_pointer()
                        .hover(move |s| s.border_color(theme.accent).bg(theme.bg_hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.select_engine_spec(spec, cx);
                            this.step = ModalStep::Configure;
                            this.name_input.update(cx, |f, cx| f.focus(window, cx));
                        }))
                        .child(db_logo(spec.key, 18.0))
                        .child(
                            div()
                                .w(px(130.0))
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(spec.label),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(spec.short_desc),
                        )
                        .child(badge(spec.category.label(), &theme)),
                );
            }
            list.into_any_element()
        };

        v_flex()
            .flex_1()
            .overflow_hidden()
            .p(px(16.0))
            .gap(px(12.0))
            .child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(div().flex_1().child(self.url_input.clone()))
                    .child(
                        toolbar_button("parse-url-btn", "Parse URL", &theme)
                            .on_click(cx.listener(|this, _, _, cx| this.apply_parsed_url(cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(div().flex_1().child(self.picker_search_input.clone()))
                    .child(
                        toolbar_button(
                            "picker-view-toggle",
                            if self.picker_grid_mode { "List" } else { "Grid" },
                            &theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.picker_grid_mode = !this.picker_grid_mode;
                            cx.notify();
                        })),
                    ),
            )
            .child(category_bar)
            .child(
                v_flex()
                    .id("engine-picker-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(cards_area),
            )
    }

    fn render_basic_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let spec = self.current_spec();
        let is_sqlite = spec.db_type == DatabaseType::Sqlite;
        let is_kafka = spec.key == "kafka";
        let is_rabbit = spec.key == "rabbitmq";
        let is_es = spec.key == "elasticsearch";
        let is_redis = spec.key == "redis";

        let mut swatches = h_flex().gap(px(6.0)).items_center();
        for &(hex, color_u32) in COLOR_SWATCHES {
            let active = self.color.as_deref().unwrap_or("") == hex;
            let hex_owned = if hex.is_empty() {
                None
            } else {
                Some(hex.to_string())
            };
            swatches = swatches.child(
                div()
                    .id(SharedString::from(format!("swatch-{color_u32:x}")))
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded(px(9.0))
                    .bg(rgb(color_u32))
                    .border_2()
                    .border_color(if active {
                        theme.text_primary
                    } else {
                        theme.border_subtle
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.color = hex_owned.clone();
                        cx.notify();
                    })),
            );
        }

        let mut body = v_flex()
            .gap(px(10.0))
            .child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(div().flex_1().child(self.url_input.clone()))
                    .child(
                        toolbar_button("parse-url-form-btn", "Parse URL", &theme)
                            .on_click(cx.listener(|this, _, _, cx| this.apply_parsed_url(cx))),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(10.0))
                    .items_end()
                    .child(self.field_row("Connection Name", &self.name_input, true))
                    .child(
                        v_flex()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child("Tag Color"),
                            )
                            .child(swatches),
                    ),
            );

        if is_sqlite {
            body = body
                .child(self.field_row(
                    "Database File Path (created if missing)",
                    &self.host_input,
                    false,
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Enter an existing .sqlite/.db path or a new path to create an empty SQLite file."),
                );
        } else if is_kafka {
            body = body
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Bootstrap Host / Servers", &self.host_input, true))
                        .child(
                            div()
                                .w(px(100.0))
                                .child(self.field_row("Port", &self.port_input, false)),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("SASL Mechanism:"),
                        )
                        .children(
                            ["none", "PLAIN", "SCRAM-SHA-256", "SCRAM-SHA-512"]
                                .into_iter()
                                .map(|mech| {
                                    let active = self.kafka_sasl_mech == mech;
                                    Self::pill_button(
                                        format!("kafka-sasl-{mech}"),
                                        mech,
                                        active,
                                        &theme,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.kafka_sasl_mech = mech.to_string();
                                            cx.notify();
                                        },
                                    ))
                                }),
                        ),
                )
                .when(self.kafka_sasl_mech != "none", |d| {
                    d.child(
                        h_flex()
                            .gap(px(10.0))
                            .child(self.field_row("SASL Username", &self.user_input, true))
                            .child(self.field_row("SASL Password", &self.password_input, true)),
                    )
                });
        } else if is_rabbit {
            body = body
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Host", &self.host_input, true))
                        .child(
                            div()
                                .w(px(110.0))
                                .child(self.field_row("Mgmt Port", &self.port_input, false)),
                        )
                        .child(
                            div()
                                .w(px(100.0))
                                .child(self.field_row(
                                    "AMQP Port",
                                    &self.rabbit_amqp_port_input,
                                    false,
                                )),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Username", &self.user_input, true))
                        .child(self.field_row("Password", &self.password_input, true))
                        .child(
                            div()
                                .w(px(130.0))
                                .child(self.field_row("Virtual Host", &self.database_input, false)),
                        ),
                );
        } else if is_es {
            body = body
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(div().text_xs().text_color(theme.text_secondary).child("Mode:"))
                        .children(["direct", "kibana"].into_iter().map(|m| {
                            let active = self.es_mode == m;
                            Self::pill_button(
                                format!("es-mode-{m}"),
                                if m == "direct" {
                                    "Direct Node"
                                } else {
                                    "Kibana Proxy"
                                },
                                active,
                                &theme,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.es_mode = m.to_string();
                                cx.notify();
                            }))
                        })),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Host / Endpoint", &self.host_input, true))
                        .child(
                            div()
                                .w(px(100.0))
                                .child(self.field_row("Port", &self.port_input, false)),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Username", &self.user_input, true))
                        .child(self.field_row("Password", &self.password_input, true)),
                )
                .child(self.field_row("API Key (optional)", &self.es_api_key_input, false));
        } else {
            body = body
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Host", &self.host_input, true))
                        .child(
                            div()
                                .w(px(100.0))
                                .child(self.field_row("Port", &self.port_input, false)),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Username", &self.user_input, true))
                        .child(self.field_row("Password", &self.password_input, true)),
                )
                .child(self.field_row(
                    if is_redis {
                        "Default DB Index (0-15)"
                    } else {
                        "Default Database"
                    },
                    &self.database_input,
                    false,
                ));

            if is_redis {
                body = body.child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Redis Mode:"),
                        )
                        .children(["standalone", "cluster", "sentinel"].into_iter().map(|m| {
                            let active = self.redis_mode == m;
                            Self::pill_button(format!("redis-mode-{m}"), m, active, &theme)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.redis_mode = m.to_string();
                                    cx.notify();
                                }))
                        })),
                );
            }
        }

        body = body.child(
            h_flex()
                .pt(px(6.0))
                .gap(px(16.0))
                .items_center()
                .flex_wrap()
                .child(
                    h_flex()
                        .id("conn-save-pw-row")
                        .gap(px(6.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_password = !this.save_password;
                            cx.notify();
                        }))
                        .child(checkbox_control("conn-save-pw", self.save_password, &theme))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Save password"),
                        ),
                )
                .child(
                    h_flex()
                        .id("conn-ro-row")
                        .gap(px(6.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.read_only = !this.read_only;
                            cx.notify();
                        }))
                        .child(toggle_switch("conn-readonly", self.read_only, &theme))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Read-Only"),
                        )
                        .when(self.read_only, |d| d.child(readonly_badge(None, &theme))),
                )
                .child(
                    h_flex()
                        .id("conn-prod-row")
                        .gap(px(6.0))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.is_production = !this.is_production;
                            cx.notify();
                        }))
                        .child(toggle_switch("conn-prod", self.is_production, &theme))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Production"),
                        )
                        .when(self.is_production, |d| d.child(prod_badge(&theme))),
                ),
        );

        body
    }

    fn render_ssl_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        v_flex()
            .gap(px(12.0))
            .child(
                h_flex()
                    .id("ssl-enable-row")
                    .gap(px(8.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ssl_enabled = !this.ssl_enabled;
                        cx.notify();
                    }))
                    .child(toggle_switch("ssl-enable-toggle", self.ssl_enabled, &theme))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child("Enable SSL / TLS Encryption"),
                    ),
            )
            .child(self.field_row("CA Certificate Path (.pem / .crt)", &self.ca_cert_input, false))
            .child(self.field_row(
                "Client Certificate Path (optional)",
                &self.client_cert_input,
                false,
            ))
            .child(self.field_row(
                "Client Private Key Path (optional)",
                &self.client_key_input,
                false,
            ))
    }

    fn render_transport_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        v_flex()
            .gap(px(10.0))
            .child(
                h_flex()
                    .id("ssh-enable-row")
                    .gap(px(8.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ssh_enabled = !this.ssh_enabled;
                        cx.notify();
                    }))
                    .child(toggle_switch("ssh-enable-toggle", self.ssh_enabled, &theme))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child("Route Connection Through SSH Tunnel"),
                    ),
            )
            .when(self.ssh_enabled, |d| {
                d.child(
                    h_flex()
                        .gap(px(10.0))
                        .child(self.field_row("Bastion / SSH Host", &self.ssh_host_input, true))
                        .child(
                            div()
                                .w(px(90.0))
                                .child(self.field_row("Port", &self.ssh_port_input, false)),
                        ),
                )
                .child(self.field_row("SSH Username", &self.ssh_user_input, false))
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(div().text_xs().text_color(theme.text_secondary).child("Auth:"))
                        .children(
                            [
                                ("password", "Password"),
                                ("key", "Private Key"),
                                ("agent", "SSH Agent"),
                            ]
                            .into_iter()
                            .map(|(id, label)| {
                                let active = self.ssh_auth_method == id;
                                Self::pill_button(
                                    format!("ssh-auth-{id}"),
                                    label,
                                    active,
                                    &theme,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.ssh_auth_method = id.to_string();
                                        cx.notify();
                                    },
                                ))
                            }),
                        ),
                )
                .when(self.ssh_auth_method == "password", |inner| {
                    inner.child(self.field_row("SSH Password", &self.ssh_password_input, false))
                })
                .when(self.ssh_auth_method == "key", |inner| {
                    inner
                        .child(self.field_row(
                            "Private Key Path",
                            &self.ssh_key_path_input,
                            false,
                        ))
                        .child(self.field_row(
                            "Key Passphrase (optional)",
                            &self.ssh_passphrase_input,
                            false,
                        ))
                })
            })
    }

    fn render_advanced_tab(&self) -> impl IntoElement {
        v_flex()
            .gap(px(10.0))
            .child(
                h_flex()
                    .gap(px(10.0))
                    .child(self.field_row(
                        "Connect Timeout (sec)",
                        &self.connect_timeout_input,
                        true,
                    ))
                    .child(self.field_row(
                        "Query Timeout (sec)",
                        &self.query_timeout_input,
                        true,
                    )),
            )
            .child(self.field_row(
                "Connection String / URI Override (optional)",
                &self.conn_string_input,
                false,
            ))
            .child(self.field_row(
                "Session Init SQL Script (optional)",
                &self.init_script_input,
                false,
            ))
    }
}

impl Render for ConnectionModalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let spec = self.current_spec();
        let is_edit = self.editing_id.is_some();

        let header_title = match self.step {
            ModalStep::SelectEngine => {
                "New Connection — Choose Database Engine (11 Local Engines)".to_string()
            }
            ModalStep::Configure => {
                if is_edit {
                    format!("Edit {} Connection", spec.label)
                } else {
                    format!("Configure {} Connection", spec.label)
                }
            }
        };

        let mut modal = v_flex()
            .w(px(740.0))
            .max_h(px(660.0))
            .rounded(theme.r_lg())
            .bg(theme.bg_surface)
            .border_1()
            .border_color(theme.border)
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .h(px(46.0))
                    .px(px(16.0))
                    .items_center()
                    .justify_between()
                    .bg(theme.bg_header)
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .when(self.step == ModalStep::Configure && !is_edit, |d| {
                                d.child(
                                    toolbar_button("conn-back-picker", "← Engines", &theme)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.step = ModalStep::SelectEngine;
                                            cx.notify();
                                        })),
                                )
                            })
                            .when(self.step == ModalStep::Configure, |d| {
                                d.child(db_logo(spec.key, 18.0))
                            })
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(header_title),
                            ),
                    )
                    .child(
                        div()
                            .id("conn-modal-close")
                            .p(px(4.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(ConnectionModalEvent::Close);
                            }))
                            .child(icon(DbxIcon::X, 14.0, theme.text_secondary)),
                    ),
            );

        if self.step == ModalStep::SelectEngine {
            modal = modal.child(self.render_engine_picker(cx));
        } else {
            let tabs = [
                (ModalTab::Basic, "Basic"),
                (ModalTab::SslTls, "SSL / TLS"),
                (ModalTab::Transport, "Transport (SSH)"),
                (ModalTab::Advanced, "Advanced"),
            ];
            let mut tab_bar = h_flex()
                .h(px(36.0))
                .px(px(16.0))
                .gap(px(4.0))
                .items_center()
                .bg(theme.bg_elevated)
                .border_b_1()
                .border_color(theme.border_subtle);
            for (tab, label) in tabs {
                let active = self.active_tab == tab;
                tab_bar = tab_bar.child(
                    div()
                        .id(SharedString::from(format!("conn-tab-{label}")))
                        .px(px(12.0))
                        .py(px(5.0))
                        .rounded(theme.r_sm())
                        .text_xs()
                        .font_weight(if active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::NORMAL
                        })
                        .bg(if active {
                            theme.bg_surface
                        } else {
                            theme.bg_elevated
                        })
                        .text_color(if active {
                            theme.accent
                        } else {
                            theme.text_secondary
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.active_tab = tab;
                            cx.notify();
                        }))
                        .child(label),
                );
            }

            let tab_body = match self.active_tab {
                ModalTab::Basic => self.render_basic_tab(cx).into_any_element(),
                ModalTab::SslTls => self.render_ssl_tab(cx).into_any_element(),
                ModalTab::Transport => self.render_transport_tab(cx).into_any_element(),
                ModalTab::Advanced => self.render_advanced_tab().into_any_element(),
            };

            modal = modal
                .child(tab_bar)
                .child(
                    v_flex()
                        .id("conn-form-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .p(px(16.0))
                        .child(tab_body),
                )
                .when_some(self.feedback.clone(), |d, (ok, msg)| {
                    let msg_copy = msg.to_string();
                    d.child(
                        h_flex()
                            .mx(px(16.0))
                            .mb(px(8.0))
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(theme.r_sm())
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .bg(if ok {
                                theme.success_bg
                            } else {
                                theme.danger_bg
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(if ok { theme.success } else { theme.danger })
                                    .child(msg),
                            )
                            .when(!ok, |row| {
                                row.child(
                                    toolbar_button("conn-copy-err", "Copy Error", &theme)
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                msg_copy.clone(),
                                            ));
                                        })),
                                )
                            }),
                    )
                })
                .child(
                    h_flex()
                        .h(px(50.0))
                        .px(px(16.0))
                        .items_center()
                        .justify_between()
                        .bg(theme.bg_header)
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .child(
                            toolbar_button(
                                "conn-test-btn",
                                if self.testing {
                                    "Testing..."
                                } else {
                                    "Test Connection"
                                },
                                &theme,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.testing {
                                    this.test_connection(cx);
                                }
                            })),
                        )
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .child(
                                    toolbar_button("conn-cancel-btn", "Cancel", &theme)
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(ConnectionModalEvent::Close);
                                        })),
                                )
                                .when(!is_edit, |row| {
                                    row.child(
                                        toolbar_button("conn-save-only-btn", "Save", &theme)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if !this.saving {
                                                    this.save(false, cx);
                                                }
                                            })),
                                    )
                                })
                                .child(
                                    primary_button(
                                        "conn-save-primary-btn",
                                        if self.saving {
                                            "Saving..."
                                        } else if is_edit {
                                            "Save"
                                        } else {
                                            "Save & Connect"
                                        },
                                        &theme,
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !this.saving {
                                            this.save(!is_edit, cx);
                                        }
                                    })),
                                ),
                        ),
                );
        }

        div()
            .id("conn-modal-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.modal_backdrop())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.emit(ConnectionModalEvent::Close)),
            )
            .child(modal)
    }
}
