use dbx_core::models::connection::{ConnectionConfig, DatabaseType, TransportLayerConfig};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, db_logo, h_flex, icon,
    primary_button, toolbar_button, v_flex,
};
use gpui::{
    Context, Entity, EventEmitter, MouseButton, SharedString, Subscription, Window, div, prelude::*,
    px, rgb,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    ConnectionFormDraft, DbxCoreGlobal, build_full_connection_config, db_logo_key_for_type,
    save_connection_config, test_connection_config,
};

#[derive(Clone, Debug)]
pub enum ConnectionModalEvent {
    Saved {
        config: ConnectionConfig,
        all_connections: Vec<ConnectionConfig>,
    },
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModalTab {
    General,
    SshTunnel,
    SslTls,
    Advanced,
}

const SUPPORTED_ENGINES: &[(DatabaseType, &str, u16)] = &[
    (DatabaseType::Postgres, "PostgreSQL", 5432),
    (DatabaseType::Mysql, "MySQL", 3306),
    (DatabaseType::Sqlite, "SQLite", 0),
    (DatabaseType::SqlServer, "SQL Server", 1433),
    (DatabaseType::DuckDb, "DuckDB", 0),
    (DatabaseType::Redis, "Redis", 6379),
    (DatabaseType::MongoDb, "MongoDB", 27017),
    (DatabaseType::ClickHouse, "ClickHouse", 8123),
    (DatabaseType::Oracle, "Oracle", 1521),
    (DatabaseType::Elasticsearch, "Elasticsearch", 9200),
    (DatabaseType::Qdrant, "Qdrant", 6333),
    (DatabaseType::Etcd, "etcd", 2379),
    (DatabaseType::Consul, "Consul", 8500),
    (DatabaseType::ZooKeeper, "ZooKeeper", 2181),
    (DatabaseType::Nacos, "Nacos", 8848),
];

const COLOR_SWATCHES: &[(&str, u32)] = &[
    ("", 0x6b7280),
    ("#3b82f6", 0x3b82f6),
    ("#10b981", 0x10b981),
    ("#f59e0b", 0xf59e0b),
    ("#ef4444", 0xef4444),
    ("#8b5cf6", 0x8b5cf6),
    ("#06b6d4", 0x06b6d4),
];

/// Full 4-tab Native Connection Editor Modal matching `ConnectionDialog.vue`:
/// General (engine, host/port/auth, color, read-only, production) | SSH Tunnel | SSL / TLS | Advanced
pub struct ConnectionModalView {
    theme: DbxTheme,
    active_tab: ModalTab,
    base_config: Option<ConnectionConfig>,
    editing_id: Option<String>,
    db_type: DatabaseType,
    color: Option<String>,
    read_only: bool,
    is_production: bool,

    // General fields
    name_input: Entity<TextFieldView>,
    host_input: Entity<TextFieldView>,
    port_input: Entity<TextFieldView>,
    user_input: Entity<TextFieldView>,
    password_input: Entity<TextFieldView>,
    database_input: Entity<TextFieldView>,

    // SSH Tunnel fields
    ssh_enabled: bool,
    ssh_auth_method: String,
    ssh_host_input: Entity<TextFieldView>,
    ssh_port_input: Entity<TextFieldView>,
    ssh_user_input: Entity<TextFieldView>,
    ssh_password_input: Entity<TextFieldView>,
    ssh_key_path_input: Entity<TextFieldView>,
    ssh_passphrase_input: Entity<TextFieldView>,

    // SSL / TLS fields
    ssl_enabled: bool,
    ca_cert_input: Entity<TextFieldView>,
    client_cert_input: Entity<TextFieldView>,
    client_key_input: Entity<TextFieldView>,

    // Advanced fields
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
        let default_port = SUPPORTED_ENGINES
            .iter()
            .find(|(t, _, _)| *t == engine)
            .map(|(_, _, p)| *p)
            .unwrap_or(5432);
        modal.select_engine(engine, default_port, cx);
        modal
    }

    pub fn new(
        existing: Option<ConnectionConfig>,
        theme: DbxTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let editing_id = existing.as_ref().map(|c| c.id.clone());
        let db_type = existing
            .as_ref()
            .map(|c| c.db_type)
            .unwrap_or(DatabaseType::Postgres);

        let default_port = SUPPORTED_ENGINES
            .iter()
            .find(|(t, _, _)| *t == db_type)
            .map(|(_, _, p)| *p)
            .unwrap_or(5432);

        let name_val = existing
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "Local Postgres".to_string());
        let host_val = existing
            .as_ref()
            .map(|c| c.host.clone())
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let port_val = existing
            .as_ref()
            .map(|c| c.port.to_string())
            .unwrap_or_else(|| default_port.to_string());
        let user_val = existing
            .as_ref()
            .map(|c| c.username.clone())
            .unwrap_or_else(|| "postgres".to_string());
        let pass_val = existing
            .as_ref()
            .map(|c| c.password.clone())
            .unwrap_or_default();
        let db_val = existing
            .as_ref()
            .and_then(|c| c.database.clone())
            .unwrap_or_else(|| "postgres".to_string());

        let color = existing.as_ref().and_then(|c| c.color.clone());
        let read_only = existing.as_ref().is_some_and(|c| c.read_only);
        let is_production = existing.as_ref().is_some_and(|c| c.is_production);

        // Extract existing SSH transport layer if present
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
                if s.auth_method.is_empty() {
                    if !s.key_path.is_empty() {
                        "key".to_string()
                    } else {
                        "password".to_string()
                    }
                } else {
                    s.auth_method.clone()
                }
            })
            .unwrap_or_else(|| "password".to_string());

        let ssl_enabled = existing.as_ref().is_some_and(|c| c.ssl);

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
            TextFieldView::new("conn-db", "Default database (optional)", theme, cx)
                .with_value(db_val)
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
                .with_value(
                    existing
                        .as_ref()
                        .map(|c| c.ca_cert_path.clone())
                        .unwrap_or_default(),
                )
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
            TextFieldView::new("adv-connect-timeout", "15", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .map(|c| c.connect_timeout_secs.to_string())
                        .unwrap_or_else(|| "15".to_string()),
                )
                .with_monospace(true)
        });
        let query_timeout_input = cx.new(|cx| {
            TextFieldView::new("adv-query-timeout", "30", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .map(|c| c.query_timeout_secs.to_string())
                        .unwrap_or_else(|| "30".to_string()),
                )
                .with_monospace(true)
        });
        let conn_string_input = cx.new(|cx| {
            TextFieldView::new("adv-uri", "Optional connection URI override (e.g. mongodb+srv://...)", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .and_then(|c| c.connection_string.clone())
                        .unwrap_or_default(),
                )
                .with_monospace(true)
        });
        let init_script_input = cx.new(|cx| {
            TextFieldView::new("adv-init-script", "Optional init SQL (e.g. SET search_path = public;)", theme, cx)
                .with_value(
                    existing
                        .as_ref()
                        .and_then(|c| c.init_script.clone())
                        .unwrap_or_default(),
                )
                .with_monospace(true)
        });

        let mut subs = Vec::new();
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
            &ssh_passphrase_input,
            &ca_cert_input,
            &client_cert_input,
            &client_key_input,
            &connect_timeout_input,
            &query_timeout_input,
            &conn_string_input,
            &init_script_input,
        ] {
            subs.push(cx.subscribe(field, |_this, _f, ev: &TextFieldEvent, cx| {
                if matches!(ev, TextFieldEvent::Cancel) {
                    cx.emit(ConnectionModalEvent::Close);
                }
            }));
        }

        Self {
            theme,
            active_tab: ModalTab::General,
            base_config: existing,
            editing_id,
            db_type,
            color,
            read_only,
            is_production,
            name_input,
            host_input,
            port_input,
            user_input,
            password_input,
            database_input,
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
            _subs: subs,
            testing: false,
            saving: false,
            feedback: None,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.name_input,
            &self.host_input,
            &self.port_input,
            &self.user_input,
            &self.password_input,
            &self.database_input,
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
            f.update(cx, |input, cx| input.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn select_engine(&mut self, engine: DatabaseType, default_port: u16, cx: &mut Context<Self>) {
        self.db_type = engine;
        self.port_input
            .update(cx, |p, cx| p.set_value(default_port.to_string(), cx));
        if engine == DatabaseType::Sqlite || engine == DatabaseType::DuckDb {
            self.host_input
                .update(cx, |h, cx| h.set_value("/tmp/dbx_local.sqlite", cx));
            self.database_input
                .update(cx, |d, cx| d.set_value("main", cx));
        } else {
            if self.host_input.read(cx).value().starts_with('/') {
                self.host_input
                    .update(cx, |h, cx| h.set_value("127.0.0.1", cx));
            }
            if engine == DatabaseType::Redis {
                self.database_input.update(cx, |d, cx| d.set_value("0", cx));
                self.user_input.update(cx, |u, cx| u.set_value("", cx));
            } else if engine == DatabaseType::MongoDb {
                self.database_input
                    .update(cx, |d, cx| d.set_value("admin", cx));
            }
        }
        self.feedback = None;
        cx.notify();
    }

    fn collect_config(&self, cx: &Context<Self>) -> Result<ConnectionConfig, String> {
        let name = self.name_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return Err("Connection name is required".to_string());
        }
        let host = self.host_input.read(cx).value().trim().to_string();
        let conn_string = self.conn_string_input.read(cx).value().trim().to_string();
        if host.is_empty() && conn_string.is_empty() {
            return Err("Host, file path, or connection URI is required".to_string());
        }
        let port = self
            .port_input
            .read(cx)
            .value()
            .trim()
            .parse::<u16>()
            .unwrap_or(0);
        let db = self.database_input.read(cx).value().trim().to_string();

        let draft = ConnectionFormDraft {
            id: self.editing_id.clone(),
            name,
            db_type: self.db_type,
            host,
            port,
            username: self.user_input.read(cx).value().to_string(),
            password: self.password_input.read(cx).value().to_string(),
            database: (!db.is_empty()).then_some(db),
            color: self.color.clone(),
            read_only: self.read_only,
            is_production: self.is_production,
            ssh_enabled: self.ssh_enabled,
            ssh_host: self.ssh_host_input.read(cx).value().to_string(),
            ssh_port: self
                .ssh_port_input
                .read(cx)
                .value()
                .trim()
                .parse::<u16>()
                .unwrap_or(22),
            ssh_user: self.ssh_user_input.read(cx).value().to_string(),
            ssh_password: self.ssh_password_input.read(cx).value().to_string(),
            ssh_key_path: self.ssh_key_path_input.read(cx).value().to_string(),
            ssh_key_passphrase: self.ssh_passphrase_input.read(cx).value().to_string(),
            ssh_auth_method: self.ssh_auth_method.clone(),
            ssl: self.ssl_enabled,
            ca_cert_path: self.ca_cert_input.read(cx).value().to_string(),
            client_cert_path: self.client_cert_input.read(cx).value().to_string(),
            client_key_path: self.client_key_input.read(cx).value().to_string(),
            connect_timeout_secs: self
                .connect_timeout_input
                .read(cx)
                .value()
                .trim()
                .parse::<u64>()
                .unwrap_or(15),
            query_timeout_secs: self
                .query_timeout_input
                .read(cx)
                .value()
                .trim()
                .parse::<u64>()
                .unwrap_or(30),
            connection_string: (!conn_string.is_empty()).then_some(conn_string),
            init_script: {
                let s = self.init_script_input.read(cx).value().trim().to_string();
                (!s.is_empty()).then_some(s)
            },
        };

        build_full_connection_config(&draft, self.base_config.as_ref())
    }

    fn run_test_connection(&mut self, cx: &mut Context<Self>) {
        let config = match self.collect_config(cx) {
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
                let _ = this.update(cx, |modal, cx| {
                    modal.testing = false;
                    modal.feedback = Some((true, SharedString::from(msg)));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |modal, cx| {
                    modal.testing = false;
                    modal.feedback = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |modal, cx| {
                    modal.testing = false;
                    modal.feedback = Some((false, SharedString::from(err.to_string())));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn save_and_close(&mut self, cx: &mut Context<Self>) {
        let config = match self.collect_config(cx) {
            Ok(c) => c,
            Err(err) => {
                self.feedback = Some((false, SharedString::from(err)));
                cx.notify();
                return;
            }
        };

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        self.saving = true;
        self.feedback = None;
        cx.notify();

        let saved_cfg = config.clone();
        let task = Tokio::spawn(cx, async move {
            let all = save_connection_config(&state, config).await?;
            Ok::<_, String>((saved_cfg, all))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((config, all_connections))) => {
                let _ = this.update(cx, |modal, cx| {
                    modal.saving = false;
                    cx.emit(ConnectionModalEvent::Saved {
                        config,
                        all_connections,
                    });
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |modal, cx| {
                    modal.saving = false;
                    modal.feedback = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |modal, cx| {
                    modal.saving = false;
                    modal.feedback = Some((false, SharedString::from(err.to_string())));
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for ConnectionModalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let is_file_db = matches!(self.db_type, DatabaseType::Sqlite | DatabaseType::DuckDb);

        let field_row = |label: &'static str, input: Entity<TextFieldView>| {
            v_flex()
                .gap(px(4.0))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child(label),
                )
                .child(input)
        };

        // 4 Tabs matching ConnectionDialog.vue: General | SSH Tunnel | SSL / TLS | Advanced
        let tabs_spec = [
            (ModalTab::General, "General", DbxIcon::Database),
            (ModalTab::SshTunnel, "SSH Tunnel", DbxIcon::Terminal),
            (ModalTab::SslTls, "SSL / TLS", DbxIcon::Shield),
            (ModalTab::Advanced, "Advanced", DbxIcon::Sliders),
        ];
        let mut tab_strip = h_flex()
            .gap(px(4.0))
            .p(px(3.0))
            .rounded(px(6.0))
            .bg(theme.bg_app)
            .border_1()
            .border_color(theme.border);

        for (idx, (tab, label, ic)) in tabs_spec.into_iter().enumerate() {
            let active = self.active_tab == tab;
            let has_dot = (tab == ModalTab::SshTunnel && self.ssh_enabled)
                || (tab == ModalTab::SslTls && self.ssl_enabled);
            tab_strip = tab_strip.child(
                h_flex()
                    .id(("conn-modal-tab", idx))
                    .flex_1()
                    .justify_center()
                    .py(px(5.0))
                    .px(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_elevated
                    } else {
                        theme.bg_app
                    })
                    .text_xs()
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if active {
                        theme.text_primary
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.active_tab = tab;
                        cx.notify();
                    }))
                    .child(icon(ic, 12.0, if active { theme.accent } else { theme.text_muted }))
                    .child(label)
                    .when(has_dot, |el| {
                        el.child(div().size(px(6.0)).rounded(px(3.0)).bg(theme.success))
                    }),
            );
        }

        let body: gpui::AnyElement = match self.active_tab {
            ModalTab::General => {
                let mut engine_pills = h_flex().gap(px(6.0)).flex_wrap();
                for (idx, &(engine, label, default_port)) in SUPPORTED_ENGINES.iter().enumerate() {
                    let selected = engine == self.db_type;
                    engine_pills = engine_pills.child(
                        h_flex()
                            .id(("engine-pill", idx))
                            .px(px(8.0))
                            .py(px(4.0))
                            .gap(px(5.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if selected {
                                theme.bg_selected
                            } else {
                                theme.bg_elevated
                            })
                            .border_1()
                            .border_color(if selected {
                                theme.accent
                            } else {
                                theme.border
                            })
                            .text_xs()
                            .font_weight(if selected {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if selected {
                                theme.accent
                            } else {
                                theme.text_primary
                            })
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.select_engine(engine, default_port, cx);
                            }))
                            .child(db_logo(db_logo_key_for_type(engine), 14.0))
                            .child(label),
                    );
                }

                let mut color_row = h_flex().gap(px(6.0)).items_center();
                for (idx, &(hex, rgb_val)) in COLOR_SWATCHES.iter().enumerate() {
                    let selected = self.color.as_deref().unwrap_or("") == hex;
                    color_row = color_row.child(
                        div()
                            .id(("color-swatch", idx))
                            .size(px(18.0))
                            .rounded(px(9.0))
                            .cursor_pointer()
                            .bg(if hex.is_empty() {
                                theme.bg_elevated
                            } else {
                                rgb(rgb_val)
                            })
                            .border_2()
                            .border_color(if selected {
                                theme.text_primary
                            } else {
                                theme.border
                            })
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.color = if hex.is_empty() {
                                    None
                                } else {
                                    Some(hex.to_string())
                                };
                                cx.notify();
                            })),
                    );
                }

                v_flex()
                    .gap(px(10.0))
                    .child(engine_pills)
                    .child(field_row("Connection Name", self.name_input.clone()))
                    .child(
                        h_flex()
                            .gap(px(10.0))
                            .child(
                                div().flex_1().child(field_row(
                                    if is_file_db { "File Path" } else { "Host" },
                                    self.host_input.clone(),
                                )),
                            )
                            .when(!is_file_db, |el| {
                                el.child(div().w(px(100.0)).child(field_row(
                                    "Port",
                                    self.port_input.clone(),
                                )))
                            }),
                    )
                    .when(!is_file_db, |el| {
                        el.child(
                            h_flex()
                                .gap(px(10.0))
                                .child(
                                    div().flex_1().child(field_row(
                                        "Username",
                                        self.user_input.clone(),
                                    )),
                                )
                                .child(
                                    div().flex_1().child(field_row(
                                        "Password",
                                        self.password_input.clone(),
                                    )),
                                ),
                        )
                    })
                    .child(field_row("Database", self.database_input.clone()))
                    .child(
                        h_flex()
                            .justify_between()
                            .pt(px(2.0))
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child("Color Tag:"),
                                    )
                                    .child(color_row),
                            )
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .child(
                                        h_flex()
                                            .id("toggle-readonly")
                                            .px(px(8.0))
                                            .py(px(4.0))
                                            .gap(px(5.0))
                                            .rounded(px(5.0))
                                            .cursor_pointer()
                                            .bg(if self.read_only {
                                                theme.warning_bg
                                            } else {
                                                theme.bg_elevated
                                            })
                                            .border_1()
                                            .border_color(if self.read_only {
                                                theme.warning
                                            } else {
                                                theme.border
                                            })
                                            .text_xs()
                                            .text_color(if self.read_only {
                                                theme.warning
                                            } else {
                                                theme.text_secondary
                                            })
                                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                                this.read_only = !this.read_only;
                                                cx.notify();
                                            }))
                                            .child(icon(DbxIcon::Lock, 11.0, theme.warning))
                                            .child("Read-Only"),
                                    )
                                    .child(
                                        h_flex()
                                            .id("toggle-prod")
                                            .px(px(8.0))
                                            .py(px(4.0))
                                            .gap(px(5.0))
                                            .rounded(px(5.0))
                                            .cursor_pointer()
                                            .bg(if self.is_production {
                                                theme.danger_bg
                                            } else {
                                                theme.bg_elevated
                                            })
                                            .border_1()
                                            .border_color(if self.is_production {
                                                theme.danger
                                            } else {
                                                theme.border
                                            })
                                            .text_xs()
                                            .text_color(if self.is_production {
                                                theme.danger
                                            } else {
                                                theme.text_secondary
                                            })
                                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                                this.is_production = !this.is_production;
                                                cx.notify();
                                            }))
                                            .child("PROD Badge"),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
            ModalTab::SshTunnel => {
                let auth_methods = [("password", "Password"), ("key", "Private Key"), ("agent", "SSH Agent")];
                let mut auth_pills = h_flex().gap(px(6.0));
                for (idx, (val, label)) in auth_methods.into_iter().enumerate() {
                    let selected = self.ssh_auth_method == val;
                    auth_pills = auth_pills.child(
                        div()
                            .id(("ssh-auth", idx))
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if selected {
                                theme.accent
                            } else {
                                theme.bg_elevated
                            })
                            .text_xs()
                            .text_color(if selected {
                                rgb(0xffffff)
                            } else {
                                theme.text_primary
                            })
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.ssh_auth_method = val.to_string();
                                cx.notify();
                            }))
                            .child(label),
                    );
                }

                v_flex()
                    .gap(px(10.0))
                    .child(
                        h_flex()
                            .justify_between()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(theme.bg_app)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                v_flex()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Connect via SSH Bastion Tunnel"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child("Uses DBX's native Rust SSH tunnel transport layer"),
                                    ),
                            )
                            .child(
                                div()
                                    .id("ssh-enable-toggle")
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(px(5.0))
                                    .cursor_pointer()
                                    .bg(if self.ssh_enabled {
                                        theme.success_bg
                                    } else {
                                        theme.bg_elevated
                                    })
                                    .border_1()
                                    .border_color(if self.ssh_enabled {
                                        theme.success
                                    } else {
                                        theme.border
                                    })
                                    .text_xs()
                                    .text_color(if self.ssh_enabled {
                                        theme.success
                                    } else {
                                        theme.text_secondary
                                    })
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.ssh_enabled = !this.ssh_enabled;
                                        cx.notify();
                                    }))
                                    .child(if self.ssh_enabled { "Enabled" } else { "Disabled" }),
                            ),
                    )
                    .when(self.ssh_enabled, |el| {
                        el.child(
                            h_flex()
                                .gap(px(10.0))
                                .child(
                                    div().flex_1().child(field_row(
                                        "SSH Host",
                                        self.ssh_host_input.clone(),
                                    )),
                                )
                                .child(
                                    div().w(px(90.0)).child(field_row(
                                        "SSH Port",
                                        self.ssh_port_input.clone(),
                                    )),
                                ),
                        )
                        .child(field_row("SSH Username", self.ssh_user_input.clone()))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Auth Method:"),
                                )
                                .child(auth_pills),
                        )
                        .when(self.ssh_auth_method == "password", |el| {
                            el.child(field_row("SSH Password", self.ssh_password_input.clone()))
                        })
                        .when(self.ssh_auth_method == "key", |el| {
                            el.child(field_row("Private Key Path", self.ssh_key_path_input.clone()))
                                .child(field_row("Key Passphrase", self.ssh_passphrase_input.clone()))
                        })
                    })
                    .into_any_element()
            }
            ModalTab::SslTls => v_flex()
                .gap(px(10.0))
                .child(
                    h_flex()
                        .justify_between()
                        .p(px(10.0))
                        .rounded(px(6.0))
                        .bg(theme.bg_app)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            v_flex()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child("Require SSL / TLS Encryption"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child("Encrypt client-server traffic using rustls"),
                                ),
                        )
                        .child(
                            div()
                                .id("ssl-enable-toggle")
                                .px(px(10.0))
                                .py(px(4.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .bg(if self.ssl_enabled {
                                    theme.success_bg
                                } else {
                                    theme.bg_elevated
                                })
                                .border_1()
                                .border_color(if self.ssl_enabled {
                                    theme.success
                                } else {
                                    theme.border
                                })
                                .text_xs()
                                .text_color(if self.ssl_enabled {
                                    theme.success
                                } else {
                                    theme.text_secondary
                                })
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.ssl_enabled = !this.ssl_enabled;
                                    cx.notify();
                                }))
                                .child(if self.ssl_enabled { "Enabled" } else { "Disabled" }),
                        ),
                )
                .when(self.ssl_enabled, |el| {
                    el.child(field_row("CA Certificate Path (optional)", self.ca_cert_input.clone()))
                        .child(field_row("Client Certificate Path (optional)", self.client_cert_input.clone()))
                        .child(field_row("Client Private Key Path (optional)", self.client_key_input.clone()))
                })
                .into_any_element(),
            ModalTab::Advanced => v_flex()
                .gap(px(10.0))
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(div().flex_1().child(field_row(
                            "Connect Timeout (secs)",
                            self.connect_timeout_input.clone(),
                        )))
                        .child(div().flex_1().child(field_row(
                            "Query Timeout (secs, 0 = none)",
                            self.query_timeout_input.clone(),
                        ))),
                )
                .child(field_row(
                    "Connection URI Override (optional)",
                    self.conn_string_input.clone(),
                ))
                .child(field_row(
                    "Session Init Script (optional)",
                    self.init_script_input.clone(),
                ))
                .into_any_element(),
        };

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
                cx.listener(|_this, _ev, _window, cx| {
                    cx.emit(ConnectionModalEvent::Close);
                }),
            )
            .child(
                v_flex()
                    .id("conn-modal-card")
                    .w(px(600.0))
                    .p(px(18.0))
                    .gap(px(12.0))
                    .rounded(px(8.0))
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border)
                    .on_mouse_down(MouseButton::Left, |_ev, _window, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .child(icon(DbxIcon::Database, 15.0, theme.accent))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(theme.text_primary)
                                            .child(if self.editing_id.is_some() {
                                                "Edit Connection"
                                            } else {
                                                "New Database Connection"
                                            }),
                                    )
                                    .child(badge("dbx-core", &theme)),
                            )
                            .child(
                                toolbar_button("conn-modal-close", "Esc", &theme).on_click(
                                    cx.listener(|_this, _ev, _window, cx| {
                                        cx.emit(ConnectionModalEvent::Close);
                                    }),
                                ),
                            ),
                    )
                    .child(tab_strip)
                    .child(body)
                    .when_some(self.feedback.clone(), |el, (ok, msg)| {
                        el.child(
                            div()
                                .px(px(10.0))
                                .py(px(6.0))
                                .rounded(px(5.0))
                                .bg(if ok { theme.success_bg } else { theme.danger_bg })
                                .text_xs()
                                .text_color(if ok { theme.success } else { theme.danger })
                                .child(msg),
                        )
                    })
                    .child(
                        h_flex()
                            .justify_between()
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .child(
                                toolbar_button(
                                    "conn-modal-test",
                                    if self.testing {
                                        "Testing..."
                                    } else {
                                        "Test Connection"
                                    },
                                    &theme,
                                )
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    if !this.testing {
                                        this.run_test_connection(cx);
                                    }
                                })),
                            )
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .child(
                                        toolbar_button("conn-modal-cancel", "Cancel", &theme)
                                            .on_click(cx.listener(|_this, _ev, _window, cx| {
                                                cx.emit(ConnectionModalEvent::Close);
                                            })),
                                    )
                                    .child(
                                        primary_button(
                                            "conn-modal-save",
                                            if self.saving {
                                                "Saving..."
                                            } else {
                                                "Save & Connect"
                                            },
                                            &theme,
                                        )
                                        .on_click(cx.listener(|this, _ev, _window, cx| {
                                            if !this.saving {
                                                this.save_and_close(cx);
                                            }
                                        })),
                                    ),
                            ),
                    ),
            )
    }
}
