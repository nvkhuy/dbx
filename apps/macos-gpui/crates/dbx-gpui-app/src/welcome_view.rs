use std::collections::HashSet;

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_core::persistence::history::HistoryEntry;
use dbx_core::persistence::saved_sql::SavedSqlFile;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, badge, db_logo, h_flex, icon, kbd_chip, primary_button, prod_badge,
    readonly_badge, toolbar_button, v_flex,
};
use gpui::{Context, EventEmitter, Rgba, SharedString, Window, div, prelude::*, px, rgb};

use crate::core_bridge::{V1_ENGINES, db_logo_key_for_config, v1_engine_for_config};

#[derive(Clone, Debug)]
pub enum WelcomeEvent {
    NewConnection,
    NewConnectionForEngine(&'static str),
    NewQuery,
    OpenDemoSqlite,
    SelectConnection(ConnectionConfig),
    LoadHistorySql { title: String, sql: String },
    OpenQuickOpen,
    OpenSettings,
    OpenTransfer,
    OpenSchemaDiff,
    OpenDataCompare,
}

/// Native GPUI 1:1 port of `WelcomeScreen.vue` (v1 local-only scope).
/// Supports Intro mode (0 connections or `welcome_page_mode == "intro"`) and Workspace Dashboard mode.
pub struct WelcomeView {
    theme: DbxTheme,
    connections: Vec<ConnectionConfig>,
    connected_ids: HashSet<String>,
    active_connection_id: Option<String>,
    history: Vec<HistoryEntry>,
    saved_sql: Vec<SavedSqlFile>,
    welcome_page_mode: String,
}

impl EventEmitter<WelcomeEvent> for WelcomeView {}

impl WelcomeView {
    pub fn new(
        theme: DbxTheme,
        connections: Vec<ConnectionConfig>,
        active_connection_id: Option<String>,
        history: Vec<HistoryEntry>,
    ) -> Self {
        let mut connected_ids = HashSet::new();
        if let Some(id) = &active_connection_id {
            connected_ids.insert(id.clone());
        }
        Self {
            theme,
            connections,
            connected_ids,
            active_connection_id,
            history,
            saved_sql: Vec::new(),
            welcome_page_mode: "workspace".to_string(),
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn sync_state(
        &mut self,
        connections: Vec<ConnectionConfig>,
        active_connection_id: Option<String>,
        history: Vec<HistoryEntry>,
        cx: &mut Context<Self>,
    ) {
        self.connections = connections;
        self.active_connection_id = active_connection_id.clone();
        if let Some(id) = active_connection_id {
            self.connected_ids.insert(id);
        }
        self.history = history;
        cx.notify();
    }

    pub fn sync_extended_state(
        &mut self,
        connected_ids: HashSet<String>,
        saved_sql: Vec<SavedSqlFile>,
        welcome_page_mode: String,
        cx: &mut Context<Self>,
    ) {
        self.connected_ids = connected_ids;
        self.saved_sql = saved_sql;
        self.welcome_page_mode = welcome_page_mode;
        cx.notify();
    }

    fn connection_color(conn: &ConnectionConfig, fallback: Rgba) -> Rgba {
        if let Some(hex) = conn.color.as_deref() {
            let trimmed = hex.trim().trim_start_matches('#');
            if trimmed.len() == 6 {
                if let Ok(val) = u32::from_str_radix(trimmed, 16) {
                    return rgb(val);
                }
            }
        }
        match conn.db_type {
            DatabaseType::Postgres => rgb(0x3b82f6),
            DatabaseType::Mysql => rgb(0xf59e0b),
            DatabaseType::Sqlite => rgb(0x10b981),
            DatabaseType::Redis => rgb(0xef4444),
            DatabaseType::MongoDb => rgb(0x22c55e),
            DatabaseType::SqlServer => rgb(0x8b5cf6),
            DatabaseType::ClickHouse => rgb(0xeab308),
            DatabaseType::Elasticsearch => rgb(0x06b6d4),
            DatabaseType::MessageQueue => rgb(0xec4899),
            _ => fallback,
        }
    }

    fn render_intro_hero(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p(px(32.0))
            .bg(theme.bg_app)
            .child(
                v_flex()
                    .w(px(640.0))
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        div()
                            .size(px(56.0))
                            .rounded(theme.r_lg())
                            .bg(theme.bg_elevated)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(DbxIcon::Database, 28.0, theme.accent)),
                    )
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child("Welcome to DBX"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.text_secondary)
                            .child("Local-first native database studio for SQL, NoSQL, Search, and Message Queues."),
                    )
                    .child(
                        h_flex()
                            .gap(px(10.0))
                            .pt(px(6.0))
                            .child(
                                primary_button("welcome-hero-new-conn", "New Connection", &theme)
                                    .on_click(cx.listener(|_this, _ev, _window, cx| {
                                        cx.emit(WelcomeEvent::NewConnection);
                                    })),
                            )
                            .child(
                                toolbar_button("welcome-hero-demo", "Open Demo SQLite", &theme)
                                    .on_click(cx.listener(|_this, _ev, _window, cx| {
                                        cx.emit(WelcomeEvent::OpenDemoSqlite);
                                    })),
                            )
                            .child(
                                toolbar_button("welcome-hero-quick-open", "Quick Open (⌘P)", &theme)
                                    .on_click(cx.listener(|_this, _ev, _window, cx| {
                                        cx.emit(WelcomeEvent::OpenQuickOpen);
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .pt(px(12.0))
                            .flex_wrap()
                            .justify_center()
                            .children(V1_ENGINES.iter().map(|spec| {
                                let key = spec.key;
                                h_flex()
                                    .id(SharedString::from(format!("hero-eng-{key}")))
                                    .px(px(8.0))
                                    .py(px(4.0))
                                    .gap(px(5.0))
                                    .rounded(theme.r_sm())
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .cursor_pointer()
                                    .hover(move |s| s.border_color(theme.accent).bg(theme.bg_hover))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(WelcomeEvent::NewConnectionForEngine(key));
                                    }))
                                    .child(db_logo(key, 14.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_primary)
                                            .child(spec.label),
                                    )
                            })),
                    )
                    .child(
                        div()
                            .pt(px(14.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("DBX v{} (Local-Only)", env!("CARGO_PKG_VERSION"))),
                    ),
            )
    }

    fn render_dashboard(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let total_conns = self.connections.len();
        let connected_count = self.connected_ids.len();
        let db_types_count = self
            .connections
            .iter()
            .map(|c| v1_engine_for_config(c).key)
            .collect::<HashSet<_>>()
            .len();

        let stat_card = |label: &'static str, value: String, accent_icon: DbxIcon, tint: Rgba| {
            h_flex()
                .flex_1()
                .p(px(14.0))
                .gap(px(12.0))
                .rounded(theme.r_md())
                .bg(theme.bg_surface)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .size(px(36.0))
                        .rounded(theme.r_md())
                        .bg(theme.bg_elevated)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(accent_icon, 16.0, tint)),
                )
                .child(
                    v_flex()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(value),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(label),
                        ),
                )
        };

        let mut quick_conn_rows = v_flex().gap(px(4.0));
        for (idx, conn) in self.connections.iter().take(10).enumerate() {
            let is_connected = self.connected_ids.contains(&conn.id);
            let is_active = self.active_connection_id.as_deref() == Some(conn.id.as_str());
            let bar_color = Self::connection_color(conn, theme.accent);
            let conn_clone = conn.clone();
            let subtitle = if conn.port > 0 {
                format!("{}:{}", conn.host, conn.port)
            } else {
                conn.host.clone()
            };
            let engine_label = v1_engine_for_config(conn).label;

            quick_conn_rows = quick_conn_rows.child(
                h_flex()
                    .id(("welcome-conn-row", idx))
                    .px(px(10.0))
                    .py(px(8.0))
                    .gap(px(10.0))
                    .rounded(theme.r_sm())
                    .cursor_pointer()
                    .bg(if is_active {
                        theme.bg_selected
                    } else {
                        theme.bg_app
                    })
                    .border_1()
                    .border_color(if is_active {
                        theme.border_focus
                    } else {
                        theme.border_subtle
                    })
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(move |_this, _ev, _window, cx| {
                        cx.emit(WelcomeEvent::SelectConnection(conn_clone.clone()));
                    }))
                    .child(div().w(px(3.0)).h(px(24.0)).rounded(px(2.0)).bg(bar_color))
                    .child(db_logo(db_logo_key_for_config(conn), 18.0))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(conn.name.clone()),
                                    )
                                    .when(is_connected, |el| {
                                        el.child(
                                            div()
                                                .w(px(6.0))
                                                .h(px(6.0))
                                                .rounded(px(3.0))
                                                .bg(theme.success),
                                        )
                                    })
                                    .when(conn.is_production, |el| el.child(prod_badge(&theme)))
                                    .when(conn.read_only, |el| {
                                        el.child(readonly_badge(None, &theme))
                                    })
                                    .when(!conn.transport_layers.is_empty(), |el| {
                                        el.child(badge("SSH", &theme))
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(subtitle),
                            ),
                    )
                    .child(badge(engine_label, &theme)),
            );
        }

        let shortcuts = [
            ("Quick Open Objects", "⌘P"),
            ("Command Palette", "⌘K"),
            ("New Connection", "⌘N"),
            ("New Query Tab", "⌘T"),
            ("Run Statement", "⌘↵"),
            ("Run Full Script", "⌥X"),
            ("Explain Plan", "⌘E"),
            ("Format SQL", "⇧⌘F"),
            ("Zen Mode", "⇧⌘F12"),
            ("Settings", "⌘,"),
        ];

        let mut shortcut_rows = v_flex().gap(px(5.0));
        for (label, keys) in shortcuts {
            shortcut_rows = shortcut_rows.child(
                h_flex()
                    .justify_between()
                    .child(div().text_xs().text_color(theme.text_secondary).child(label))
                    .child(kbd_chip(keys, &theme)),
            );
        }

        let mut recent_rows = v_flex().gap(px(5.0));
        if self.history.is_empty() {
            recent_rows = recent_rows.child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Run a SQL query to populate recent history."),
            );
        } else {
            for (idx, entry) in self.history.iter().take(6).enumerate() {
                let sql_clone = entry.sql.clone();
                let preview: String = entry.sql.replace('\n', " ").chars().take(72).collect();
                recent_rows = recent_rows.child(
                    h_flex()
                        .id(("welcome-hist-row", idx))
                        .px(px(8.0))
                        .py(px(6.0))
                        .gap(px(8.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_app)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(WelcomeEvent::LoadHistorySql {
                                title: "History Query".to_string(),
                                sql: sql_clone.clone(),
                            });
                        }))
                        .child(
                            div()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded(px(3.0))
                                .bg(if entry.success {
                                    theme.success
                                } else {
                                    theme.danger
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(preview),
                        )
                        .child(badge(format!("{}ms", entry.execution_time_ms), &theme)),
                );
            }
        }

        let mut saved_rows = v_flex().gap(px(5.0));
        if self.saved_sql.is_empty() {
            saved_rows = saved_rows.child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Press ⌘S in any SQL editor to save reusable queries."),
            );
        } else {
            for (idx, file) in self.saved_sql.iter().take(5).enumerate() {
                let title = file.name.clone();
                let sql = file.sql.clone();
                saved_rows = saved_rows.child(
                    h_flex()
                        .id(("welcome-saved-row", idx))
                        .px(px(8.0))
                        .py(px(6.0))
                        .gap(px(8.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_app)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(WelcomeEvent::LoadHistorySql {
                                title: title.clone(),
                                sql: sql.clone(),
                            });
                        }))
                        .child(icon(DbxIcon::Code, 13.0, theme.accent))
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(file.name.clone()),
                        )
                        .child(badge(file.database.clone(), &theme)),
                );
            }
        }

        v_flex()
            .id("welcome-dashboard-scroll")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.bg_app)
            .p(px(24.0))
            .gap(px(18.0))
            // Header + Primary actions
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        v_flex()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.text_primary)
                                    .child("DBX Workspace"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("11 local engines • Zero cloud sync • Direct native Rust drivers"),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(
                                primary_button("welcome-new-conn", "+ New Connection", &theme)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(WelcomeEvent::NewConnection);
                                    })),
                            )
                            .child(
                                toolbar_button("welcome-new-query", "New Query", &theme)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(WelcomeEvent::NewQuery);
                                    })),
                            )
                            .child(
                                toolbar_button("welcome-quick-open", "Quick Open (⌘P)", &theme)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(WelcomeEvent::OpenQuickOpen);
                                    })),
                            )
                            .child(
                                toolbar_button("welcome-transfer", "Transfer / Import", &theme)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(WelcomeEvent::OpenTransfer);
                                    })),
                            )
                            .child(
                                toolbar_button("welcome-diff", "Schema Diff", &theme)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(WelcomeEvent::OpenSchemaDiff);
                                    })),
                            )
                            .child(
                                toolbar_button("welcome-settings", "Settings", &theme)
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        cx.emit(WelcomeEvent::OpenSettings);
                                    })),
                            ),
                    ),
            )
            // 3 Stats cards
            .child(
                h_flex()
                    .gap(px(12.0))
                    .child(stat_card(
                        "Saved Connections",
                        total_conns.to_string(),
                        DbxIcon::Database,
                        theme.accent,
                    ))
                    .child(stat_card(
                        "Connected Now",
                        connected_count.to_string(),
                        DbxIcon::Activity,
                        theme.success,
                    ))
                    .child(stat_card(
                        "Database Engines Used",
                        format!("{db_types_count} / 11"),
                        DbxIcon::Layers,
                        theme.warning,
                    )),
            )
            // 2-column content grid
            .child(
                h_flex()
                    .items_start()
                    .gap(px(14.0))
                    .child(
                        v_flex()
                            .flex_1()
                            .gap(px(14.0))
                            .child(
                                v_flex()
                                    .p(px(14.0))
                                    .gap(px(10.0))
                                    .rounded(theme.r_md())
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        h_flex()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .child("Quick Connections"),
                                            )
                                            .child(
                                                toolbar_button("welcome-demo-btn", "Demo SQLite", &theme)
                                                    .on_click(cx.listener(|_, _, _, cx| {
                                                        cx.emit(WelcomeEvent::OpenDemoSqlite);
                                                    })),
                                            ),
                                    )
                                    .child(quick_conn_rows),
                            )
                            .child(
                                v_flex()
                                    .p(px(14.0))
                                    .gap(px(10.0))
                                    .rounded(theme.r_md())
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Recent Queries"),
                                    )
                                    .child(recent_rows),
                            ),
                    )
                    .child(
                        v_flex()
                            .w(px(300.0))
                            .gap(px(14.0))
                            .child(
                                v_flex()
                                    .p(px(14.0))
                                    .gap(px(10.0))
                                    .rounded(theme.r_md())
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Saved SQL Library"),
                                    )
                                    .child(saved_rows),
                            )
                            .child(
                                v_flex()
                                    .p(px(14.0))
                                    .gap(px(10.0))
                                    .rounded(theme.r_md())
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Keyboard Shortcuts"),
                                    )
                                    .child(shortcut_rows),
                            ),
                    ),
            )
            // Footer
            .child(
                h_flex()
                    .justify_between()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("DBX v{} (Local-Only)", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("Supported: PostgreSQL • MySQL • MariaDB • SQLite • SQL Server • ClickHouse • Redis • MongoDB • Elasticsearch • Kafka • RabbitMQ"),
                    ),
            )
    }
}

impl Render for WelcomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.connections.is_empty() || self.welcome_page_mode.eq_ignore_ascii_case("intro") {
            self.render_intro_hero(cx).into_any_element()
        } else {
            self.render_dashboard(cx).into_any_element()
        }
    }
}
