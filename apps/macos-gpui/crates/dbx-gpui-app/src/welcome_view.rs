use std::collections::HashSet;

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_core::persistence::history::HistoryEntry;
use dbx_core::persistence::saved_sql::SavedSqlFile;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, badge, db_logo, h_flex, icon, primary_button, prod_badge, readonly_badge,
    toolbar_button, v_flex,
};
use gpui::{Context, EventEmitter, Rgba, SharedString, Window, div, prelude::*, px, rgb};

use crate::core_bridge::{V1_ENGINES, db_logo_key_for_config, v1_engine_for_config};

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum WelcomeEvent {
    NewConnection,
    NewConnectionForEngine(&'static str),
    NewQuery,
    OpenDemoSqlite,
    SelectConnection(ConnectionConfig),
    LoadHistorySql { title: String, sql: String },
    OpenHistory,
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
            .bg(theme.bg_surface)
            .child(
                v_flex()
                    .w(px(640.0))
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        div()
                            .size(px(52.0))
                            .rounded(theme.r_lg())
                            .bg(theme.bg_header)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(DbxIcon::Database, 26.0, theme.accent)),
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
                            .child("Local-first native database client for SQL, NoSQL, Search, and Message Queues."),
                    )
                    .child(
                        h_flex()
                            .gap(px(10.0))
                            .pt(px(6.0))
                            .child(
                                primary_button("welcome-hero-new-conn", "+ New Connection", &theme)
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
                                    .border_color(theme.border)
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
                            .child("DBX v0.6.75 (Local-Only)"),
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

        // V1-exact KPI stat card (`WelcomeScreen.vue` lines 146-163)
        let stat_card = |label: &'static str, value: String, stat_icon: DbxIcon| {
            v_flex()
                .flex_1()
                .min_w(px(0.0))
                .px(px(16.0))
                .py(px(12.0))
                .gap(px(8.0))
                .rounded(theme.r_lg())
                .bg(theme.bg_header)
                .border_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .gap(px(6.0))
                        .child(icon(stat_icon, 13.0, theme.text_muted))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .text_2xl()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(value),
                )
        };

        // V1-exact Quick Start connection rows (`WelcomeScreen.vue` lines 171-184)
        let visible_conns: Vec<&ConnectionConfig> = self.connections.iter().take(6).collect();
        let conn_count = visible_conns.len();
        let mut quick_conn_rows = v_flex();
        for (idx, conn) in visible_conns.into_iter().enumerate() {
            let is_connected = self.connected_ids.contains(&conn.id);
            let bar_color = Self::connection_color(conn, theme.border_focus);
            let conn_clone = conn.clone();
            let engine_label = v1_engine_for_config(conn).label;
            let subtitle = if conn.port > 0 {
                format!("{engine_label} · {}:{}", conn.host, conn.port)
            } else if !conn.host.is_empty() {
                format!("{engine_label} · {}", conn.host)
            } else {
                engine_label.to_string()
            };

            quick_conn_rows = quick_conn_rows.child(
                h_flex()
                    .id(("welcome-conn-row", idx))
                    .w_full()
                    .px(px(16.0))
                    .py(px(11.0))
                    .gap(px(12.0))
                    .when(idx + 1 < conn_count, |el| {
                        el.border_b_1().border_color(theme.border_subtle)
                    })
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(move |_this, _ev, _window, cx| {
                        cx.emit(WelcomeEvent::SelectConnection(conn_clone.clone()));
                    }))
                    .child(db_logo(db_logo_key_for_config(conn), 16.0))
                    .child(div().w(px(3.0)).h(px(20.0)).rounded(px(2.0)).bg(bar_color))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(1.0))
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .truncate()
                                            .child(conn.name.clone()),
                                    )
                                    .when(is_connected, |el| {
                                        el.child(
                                            div()
                                                .size(px(6.0))
                                                .rounded(px(3.0))
                                                .bg(theme.success),
                                        )
                                    })
                                    .when(conn.is_production, |el| el.child(prod_badge(&theme)))
                                    .when(conn.read_only, |el| {
                                        el.child(readonly_badge(None, &theme))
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
                    .child(icon(DbxIcon::FilePlus, 14.0, theme.text_muted)),
            );
        }

        // V1-exact Shortcuts card rows (`WelcomeScreen.vue` lines 191-208)
        let shortcut_row = |id: &'static str, ic: DbxIcon, label: &'static str| {
            h_flex()
                .id(id)
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .gap(px(8.0))
                .rounded(theme.r_md())
                .cursor_pointer()
                .hover(move |s| s.bg(theme.bg_hover))
                .child(icon(ic, 14.0, theme.text_secondary))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(label),
                )
        };

        // V1-exact Query History / Saved SQL card (`WelcomeScreen.vue` lines 212-236)
        let mut history_rows = v_flex();
        if !self.saved_sql.is_empty() {
            let count = self.saved_sql.len().min(6);
            for (idx, file) in self.saved_sql.iter().take(6).enumerate() {
                let title = file.name.clone();
                let sql = file.sql.clone();
                history_rows = history_rows.child(
                    h_flex()
                        .id(("welcome-saved-row", idx))
                        .w_full()
                        .px(px(16.0))
                        .py(px(10.0))
                        .gap(px(10.0))
                        .when(idx + 1 < count, |el| {
                            el.border_b_1().border_color(theme.border_subtle)
                        })
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(WelcomeEvent::LoadHistorySql {
                                title: title.clone(),
                                sql: sql.clone(),
                            });
                        }))
                        .child(icon(DbxIcon::History, 14.0, theme.text_muted))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(file.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .truncate()
                                        .child(file.database.clone()),
                                ),
                        )
                        .child(icon(DbxIcon::FilePlus, 14.0, theme.text_muted)),
                );
            }
        } else if !self.history.is_empty() {
            let count = self.history.len().min(5);
            for (idx, entry) in self.history.iter().take(5).enumerate() {
                let sql_clone = entry.sql.clone();
                let preview: String = entry.sql.replace('\n', " ").chars().take(88).collect();
                history_rows = history_rows.child(
                    h_flex()
                        .id(("welcome-hist-row", idx))
                        .w_full()
                        .px(px(16.0))
                        .py(px(9.0))
                        .gap(px(10.0))
                        .when(idx + 1 < count, |el| {
                            el.border_b_1().border_color(theme.border_subtle)
                        })
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(WelcomeEvent::LoadHistorySql {
                                title: "History Query".to_string(),
                                sql: sql_clone.clone(),
                            });
                        }))
                        .child(icon(DbxIcon::History, 13.0, theme.text_muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(preview),
                        )
                        .child(badge(format!("{} ms", entry.execution_time_ms), &theme)),
                );
            }
        } else {
            history_rows = history_rows.child(
                div()
                    .px(px(16.0))
                    .py(px(28.0))
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child("No SQL history records yet"),
            );
        }

        v_flex()
            .id("welcome-dashboard-scroll")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.bg_surface)
            .items_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(960.0))
                    .px(px(32.0))
                    .py(px(36.0))
                    .gap(px(20.0))
                    // Row 1: 3 KPI Stat Cards (exact V1 layout)
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(12.0))
                            .child(stat_card(
                                "Connections",
                                total_conns.to_string(),
                                DbxIcon::Database,
                            ))
                            .child(stat_card(
                                "Connected",
                                connected_count.to_string(),
                                DbxIcon::Shield,
                            ))
                            .child(stat_card(
                                "Database Types",
                                db_types_count.to_string(),
                                DbxIcon::Sparkles,
                            )),
                    )
                    // Row 2: 2-Column Grid — Quick Start (1.2fr) + Shortcuts (0.8fr)
                    .child(
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap(px(16.0))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .rounded(theme.r_lg())
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border)
                                    .overflow_hidden()
                                    .child(
                                        h_flex()
                                            .px(px(16.0))
                                            .py(px(12.0))
                                            .justify_between()
                                            .border_b_1()
                                            .border_color(theme.border)
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child("Quick Start"),
                                            ),
                                    )
                                    .child(quick_conn_rows),
                            )
                            .child(
                                v_flex()
                                    .w(px(340.0))
                                    .flex_shrink_0()
                                    .rounded(theme.r_lg())
                                    .bg(theme.bg_surface)
                                    .border_1()
                                    .border_color(theme.border)
                                    .overflow_hidden()
                                    .child(
                                        h_flex()
                                            .px(px(16.0))
                                            .py(px(12.0))
                                            .border_b_1()
                                            .border_color(theme.border)
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child("Shortcuts"),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .p(px(8.0))
                                            .gap(px(2.0))
                                            .child(
                                                shortcut_row(
                                                    "welcome-new-conn",
                                                    DbxIcon::Plus,
                                                    "New Connection",
                                                )
                                                .on_click(cx.listener(|_, _, _, cx| {
                                                    cx.emit(WelcomeEvent::NewConnection);
                                                })),
                                            )
                                            .child(
                                                shortcut_row(
                                                    "welcome-new-query",
                                                    DbxIcon::FilePlus,
                                                    "New Query",
                                                )
                                                .on_click(cx.listener(|_, _, _, cx| {
                                                    cx.emit(WelcomeEvent::NewQuery);
                                                })),
                                            )
                                            .child(
                                                shortcut_row(
                                                    "welcome-history",
                                                    DbxIcon::History,
                                                    "History",
                                                )
                                                .on_click(cx.listener(|_, _, _, cx| {
                                                    cx.emit(WelcomeEvent::OpenHistory);
                                                })),
                                            )
                                            .child(
                                                shortcut_row(
                                                    "welcome-import",
                                                    DbxIcon::Download,
                                                    "Import Connections",
                                                )
                                                .on_click(cx.listener(|_, _, _, cx| {
                                                    cx.emit(WelcomeEvent::OpenTransfer);
                                                })),
                                            )
                                            .child(
                                                h_flex()
                                                    .mt(px(8.0))
                                                    .px(px(12.0))
                                                    .py(px(10.0))
                                                    .gap(px(6.0))
                                                    .items_start()
                                                    .rounded(theme.r_md())
                                                    .bg(theme.bg_header)
                                                    .child(icon(DbxIcon::Search, 12.0, theme.text_muted))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .text_xs()
                                                            .text_color(theme.text_muted)
                                                            .child("You can also expand connections on the left and right-click databases or tables for more actions."),
                                                    ),
                                            ),
                                    ),
                            ),
                    )
                    // Row 3: Full-Width Query History Card (exact V1 layout)
                    .child(
                        v_flex()
                            .w_full()
                            .rounded(theme.r_lg())
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                            .overflow_hidden()
                            .child(
                                h_flex()
                                    .px(px(16.0))
                                    .py(px(12.0))
                                    .gap(px(8.0))
                                    .border_b_1()
                                    .border_color(theme.border)
                                    .child(icon(DbxIcon::History, 14.0, theme.text_secondary))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .child("Query History"),
                                    ),
                            )
                            .child(history_rows),
                    )
                    // Subtle Centered Footer (exact V1 layout)
                    .child(
                        h_flex()
                            .w_full()
                            .justify_center()
                            .pt(px(4.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("DBX v0.6.75 (Local-Only)"),
                            ),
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
