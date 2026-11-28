use std::collections::HashSet;

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_core::persistence::history::HistoryEntry;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, badge, db_logo, h_flex, icon, primary_button, toolbar_button, v_flex,
};
use crate::core_bridge::db_logo_key_for_config;
use gpui::{Context, EventEmitter, Rgba, Window, div, prelude::*, px, rgb};

#[derive(Clone, Debug)]
pub enum WelcomeEvent {
    NewConnection,
    NewQuery,
    OpenDemoSqlite,
    SelectConnection(ConnectionConfig),
    LoadHistorySql { title: String, sql: String },
    OpenQuickOpen,
    OpenSettings,
}

/// Native GPUI 1:1 port of `apps/desktop/src/components/layout/WelcomeScreen.vue`.
/// Supports both:
/// - Intro Hero mode (when 0 connections are configured)
/// - Workspace Dashboard mode (3 stats cards, Quick Connections with colored bars, Shortcuts, Recent SQL History)
pub struct WelcomeView {
    theme: DbxTheme,
    connections: Vec<ConnectionConfig>,
    active_connection_id: Option<String>,
    history: Vec<HistoryEntry>,
}

impl EventEmitter<WelcomeEvent> for WelcomeView {}

impl WelcomeView {
    pub fn new(
        theme: DbxTheme,
        connections: Vec<ConnectionConfig>,
        active_connection_id: Option<String>,
        history: Vec<HistoryEntry>,
    ) -> Self {
        Self {
            theme,
            connections,
            active_connection_id,
            history,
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
        self.active_connection_id = active_connection_id;
        self.history = history;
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
            DatabaseType::DuckDb => rgb(0xeab308),
            _ => fallback,
        }
    }

    fn engine_label(db_type: DatabaseType) -> &'static str {
        match db_type {
            DatabaseType::Postgres => "PostgreSQL",
            DatabaseType::Mysql => "MySQL",
            DatabaseType::Sqlite => "SQLite",
            DatabaseType::SqlServer => "SQL Server",
            DatabaseType::MongoDb => "MongoDB",
            DatabaseType::Redis => "Redis",
            DatabaseType::DuckDb => "DuckDB",
            DatabaseType::Oracle => "Oracle",
            DatabaseType::ClickHouse => "ClickHouse",
            _ => "Database",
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
                    .w(px(560.0))
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        div()
                            .size(px(56.0))
                            .rounded(px(14.0))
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
                            .child("Modern native macOS database studio for SQL, Redis, and MongoDB."),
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
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .pt(px(12.0))
                            .flex_wrap()
                            .justify_center()
                            .child(badge("PostgreSQL", &theme))
                            .child(badge("MySQL", &theme))
                            .child(badge("SQLite", &theme))
                            .child(badge("SQL Server", &theme))
                            .child(badge("DuckDB", &theme))
                            .child(badge("Redis", &theme))
                            .child(badge("MongoDB", &theme)),
                    ),
            )
    }

    fn render_dashboard(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let total_conns = self.connections.len();
        let connected_count = usize::from(self.active_connection_id.is_some());
        let db_types_count = self
            .connections
            .iter()
            .map(|c| format!("{:?}", c.db_type))
            .collect::<HashSet<_>>()
            .len();

        let stat_card = |label: &'static str, value: String, accent_icon: DbxIcon, tint: Rgba| {
            h_flex()
                .flex_1()
                .p(px(14.0))
                .gap(px(12.0))
                .rounded(px(8.0))
                .bg(theme.bg_surface)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .size(px(36.0))
                        .rounded(px(8.0))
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

        // Quick Connections card
        let mut quick_conn_rows = v_flex().gap(px(4.0));
        for (idx, conn) in self.connections.iter().take(8).enumerate() {
            let is_active = self.active_connection_id.as_deref() == Some(conn.id.as_str());
            let bar_color = Self::connection_color(conn, theme.accent);
            let conn_clone = conn.clone();
            let subtitle = if conn.port > 0 {
                format!("{}:{}", conn.host, conn.port)
            } else {
                conn.host.clone()
            };

            quick_conn_rows = quick_conn_rows.child(
                h_flex()
                    .id(("welcome-conn-row", idx))
                    .px(px(10.0))
                    .py(px(8.0))
                    .gap(px(10.0))
                    .rounded(px(6.0))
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
                                    .when(conn.read_only, |el| el.child(badge("RO", &theme)))
                                    .when(!conn.transport_layers.is_empty(), |el| {
                                        el.child(badge("SSH", &theme))
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .overflow_hidden()
                                    .child(subtitle),
                            ),
                    )
                    .child(badge(Self::engine_label(conn.db_type), &theme)),
            );
        }

        // Keyboard shortcuts card (matching WelcomeScreen.vue)
        let shortcuts = [
            ("Quick Open", "⌘K"),
            ("New Connection", "⌘N"),
            ("New Query Tab", "⌘T"),
            ("Run Statement at Cursor", "⌘↵"),
            ("Run Full Script", "⇧⌘↵"),
            ("Format SQL", "⇧⌘F"),
            ("Toggle History & SQL", "⇧⌘H"),
            ("Toggle Theme", "⇧⌘L"),
        ];
        let mut shortcut_rows = v_flex().gap(px(6.0));
        for (label, keys) in shortcuts {
            shortcut_rows = shortcut_rows.child(
                h_flex()
                    .justify_between()
                    .py(px(3.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(label),
                    )
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(theme.bg_elevated)
                            .border_1()
                            .border_color(theme.border)
                            .text_xs()
                            .font_family("Menlo")
                            .text_color(theme.text_primary)
                            .child(keys),
                    ),
            );
        }

        // Recent SQL history card
        let mut recent_rows = v_flex().gap(px(4.0));
        if self.history.is_empty() {
            recent_rows = recent_rows.child(
                div()
                    .py(px(12.0))
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("No recent queries yet. Select a connection and run SQL to populate history."),
            );
        } else {
            for (idx, entry) in self.history.iter().take(6).enumerate() {
                let sql_preview: String = entry
                    .sql
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(110)
                    .collect();
                let sql_full = entry.sql.clone();
                let db_name = entry.database.clone();
                let status_ok = entry.error.is_none();

                recent_rows = recent_rows.child(
                    h_flex()
                        .id(("welcome-hist-row", idx))
                        .px(px(10.0))
                        .py(px(7.0))
                        .gap(px(8.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .bg(theme.bg_app)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |_this, _ev, _window, cx| {
                            cx.emit(WelcomeEvent::LoadHistorySql {
                                title: format!("History ({db_name})"),
                                sql: sql_full.clone(),
                            });
                        }))
                        .child(
                            div()
                                .size(px(7.0))
                                .rounded(px(4.0))
                                .bg(if status_ok {
                                    theme.success
                                } else {
                                    theme.danger
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.text_primary)
                                .overflow_hidden()
                                .child(sql_preview),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(format!("{} ms", entry.execution_time_ms)),
                        ),
                );
            }
        }

        div()
            .id("welcome-dashboard-scroll")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.bg_app)
            .p(px(28.0))
            .child(
                v_flex()
                    .max_w(px(980.0))
                    .mx_auto()
                    .gap(px(18.0))
                    // Header row
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                v_flex()
                                    .gap(px(3.0))
                                    .child(
                                        h_flex()
                                            .gap(px(8.0))
                                            .child(icon(DbxIcon::Database, 20.0, theme.accent))
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(theme.text_primary)
                                                    .child("DBX Workspace"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child("Select a saved connection, open a new SQL tab, or jump into a recent query."),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .child(
                                        primary_button("welcome-new-conn", "+ New Connection", &theme)
                                            .on_click(cx.listener(|_this, _ev, _window, cx| {
                                                cx.emit(WelcomeEvent::NewConnection);
                                            })),
                                    )
                                    .child(
                                        toolbar_button("welcome-new-query", "New Query", &theme)
                                            .on_click(cx.listener(|_this, _ev, _window, cx| {
                                                cx.emit(WelcomeEvent::NewQuery);
                                            })),
                                    )
                                    .child(
                                        toolbar_button("welcome-quick-open", "Quick Open (⌘K)", &theme)
                                            .on_click(cx.listener(|_this, _ev, _window, cx| {
                                                cx.emit(WelcomeEvent::OpenQuickOpen);
                                            })),
                                    )
                                    .child(
                                        toolbar_button("welcome-settings", "Settings", &theme)
                                            .on_click(cx.listener(|_this, _ev, _window, cx| {
                                                cx.emit(WelcomeEvent::OpenSettings);
                                            })),
                                    ),
                            ),
                    )
                    // 3 Stats cards (exact WelcomeScreen.vue pattern)
                    .child(
                        h_flex()
                            .gap(px(12.0))
                            .child(stat_card(
                                "Connections",
                                total_conns.to_string(),
                                DbxIcon::Database,
                                theme.accent,
                            ))
                            .child(stat_card(
                                "Connected",
                                connected_count.to_string(),
                                DbxIcon::Activity,
                                theme.success,
                            ))
                            .child(stat_card(
                                "Database Types",
                                db_types_count.to_string(),
                                DbxIcon::Layers,
                                theme.warning,
                            )),
                    )
                    // 2-column main content: Quick Connections (left) + Shortcuts (right)
                    .child(
                        h_flex()
                            .gap(px(14.0))
                            .items_start()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .p(px(14.0))
                                    .gap(px(10.0))
                                    .rounded(px(8.0))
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
                                                toolbar_button("welcome-demo-sqlite", "+ Demo SQLite", &theme)
                                                    .on_click(cx.listener(|_this, _ev, _window, cx| {
                                                        cx.emit(WelcomeEvent::OpenDemoSqlite);
                                                    })),
                                            ),
                                    )
                                    .child(quick_conn_rows),
                            )
                            .child(
                                v_flex()
                                    .w(px(290.0))
                                    .p(px(14.0))
                                    .gap(px(10.0))
                                    .rounded(px(8.0))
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
                    )
                    // Recent SQL History card
                    .child(
                        v_flex()
                            .p(px(14.0))
                            .gap(px(10.0))
                            .rounded(px(8.0))
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(icon(DbxIcon::History, 14.0, theme.text_secondary))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child("Recent Query History"),
                                    ),
                            )
                            .child(recent_rows),
                    ),
            )
    }
}

impl Render for WelcomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.connections.is_empty() {
            self.render_intro_hero(cx).into_any_element()
        } else {
            self.render_dashboard(cx).into_any_element()
        }
    }
}
