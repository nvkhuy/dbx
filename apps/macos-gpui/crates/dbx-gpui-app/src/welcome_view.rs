use std::collections::HashSet;

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_core::persistence::history::HistoryEntry;
use dbx_core::persistence::saved_sql::SavedSqlFile;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, database_icon, db_logo, h_flex, icon, lucide, primary_button, toolbar_button, v_flex,
    with_alpha,
};
use gpui::{AnyElement, Context, EventEmitter, Rgba, SharedString, Window, div, prelude::*, px, rgb};

use crate::core_bridge::{V1_ENGINES, db_logo_key_for_config};

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub enum WelcomeEvent {
    NewConnection,
    NewConnectionForEngine(&'static str),
    NewQuery,
    OpenDemoSqlite,
    /// Quick Start row (V1 `open-connection-query`).
    OpenConnectionQuery(ConnectionConfig),
    LoadHistorySql { title: String, sql: String },
    /// Open a SQL Library file (V1 `open-saved-sql`).
    OpenSavedSql(String),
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
    /// V1 `dbx-recent-connection-ids-v1`.
    recent_ids: Vec<String>,
    /// V1 SQL Library files ranked for the Query History card.
    library_items: Vec<WelcomeSqlItem>,
}

/// V1 `WelcomeSavedSqlHistoryItem`.
#[derive(Clone, Debug)]
pub struct WelcomeSqlItem {
    pub id: String,
    pub name: String,
    pub connection_name: String,
    pub database: Option<String>,
    pub folder_name: Option<String>,
    pub open_count: i64,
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
            recent_ids: Vec::new(),
            library_items: Vec::new(),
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

    pub fn set_v1_library(&mut self, recent_ids: Vec<String>, items: Vec<WelcomeSqlItem>, cx: &mut Context<Self>) {
        self.recent_ids = recent_ids;
        self.library_items = items;
        cx.notify();
    }

    #[allow(dead_code)]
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

    /// `rankRecentConnections`: V1 recent ids first (max 5), then the saved order.
    fn ranked_recent_connections(&self) -> Vec<&ConnectionConfig> {
        let mut out: Vec<&ConnectionConfig> = Vec::new();
        for id in &self.recent_ids {
            if out.len() == MAX_RECENT_CONNECTIONS {
                return out;
            }
            if let Some(c) = self.connections.iter().find(|c| &c.id == id) {
                if !out.iter().any(|o| o.id == c.id) {
                    out.push(c);
                }
            }
        }
        for c in &self.connections {
            if out.len() == MAX_RECENT_CONNECTIONS {
                break;
            }
            if !out.iter().any(|o| o.id == c.id) {
                out.push(c);
            }
        }
        out
    }

    fn render_dashboard(&self, viewport_w: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let v1 = theme.v1;
        let muted = v1.muted_foreground;
        let fg = v1.foreground;
        let total_conns = self.connections.len();
        let connected_count = self.connected_ids.len();
        // `new Set(connections.map(c => c.driver_profile || c.db_type)).size`
        let db_types_count = self
            .connections
            .iter()
            .map(|c| c.driver_profile.clone().filter(|p| !p.is_empty()).unwrap_or_else(|| c.db_type.as_str().to_string()))
            .collect::<HashSet<_>>()
            .len();
        let card = || {
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .rounded(theme.r_lg())
                .border_1()
                .border_color(v1.border)
        };
        let card_header = |title: AnyElement| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(v1.border)
                .px(px(16.0))
                .py(px(12.0))
                .child(title)
        };
        let title_text = |t: &'static str| {
            div().text_size(px(14.0)).line_height(px(20.0)).font_weight(gpui::FontWeight::MEDIUM).text_color(fg).child(t)
        };

        // Stats (`rounded-lg border bg-muted/20 px-4 py-3`).
        let stat_card = |label: &'static str, value: usize, icon_name: &'static str| {
            card()
                .flex_1()
                .bg(with_alpha(v1.muted, 0.2))
                .px(px(16.0))
                .py(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(muted)
                        .child(div().flex_shrink_0().child(lucide(icon_name, 14.0, muted)))
                        .child(div().min_w(px(0.0)).truncate().child(label)),
                )
                .child(
                    div()
                        .mt(px(8.0))
                        .text_size(px(24.0))
                        .line_height(px(32.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(value.to_string()),
                )
        };
        let stats_row = viewport_w >= 640.0;
        let stats = div()
            .flex()
            .when(stats_row, |el| el.flex_row())
            .when(!stats_row, |el| el.flex_col())
            .min_w(px(0.0))
            .gap(px(12.0))
            .child(stat_card("Connections", total_conns, "database"))
            .child(stat_card("Connected", connected_count, "shield-check"))
            .child(stat_card("Database Types", db_types_count, "sparkles"));

        // Quick Start rows.
        let recent = self.ranked_recent_connections();
        let recent_len = recent.len();
        let mut quick_rows = div().flex().flex_col();
        for (idx, conn) in recent.into_iter().enumerate() {
            let bar = conn
                .color
                .as_deref()
                .and_then(parse_hex)
                .unwrap_or_else(|| rgb(0x9ca3af));
            let conn_clone = conn.clone();
            quick_rows = quick_rows.child(
                div()
                    .id(("welcome-conn-row", idx))
                    .flex()
                    .flex_row()
                    .w_full()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(12.0))
                    .overflow_hidden()
                    .px(px(16.0))
                    .py(px(12.0))
                    .when(idx + 1 < recent_len, |el| el.border_b_1().border_color(v1.border))
                    .hover(move |s| s.bg(with_alpha(v1.muted, 0.4)))
                    .on_click(cx.listener(move |_this, _ev, _window, cx| {
                        cx.emit(WelcomeEvent::OpenConnectionQuery(conn_clone.clone()));
                    }))
                    .child(database_icon(db_logo_key_for_config(conn), 16.0))
                    .child(div().flex_shrink_0().h(px(20.0)).w(px(4.0)).rounded_full().bg(bar))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(redacted_name_label(conn)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(muted)
                                    .child(redacted_option_subtitle(conn)),
                            ),
                    )
                    .child(div().flex_shrink_0().child(lucide("file-plus-corner", 16.0, muted))),
            );
        }
        if recent_len == 0 {
            quick_rows = quick_rows.child(
                div().px(px(16.0)).py(px(32.0)).text_size(px(14.0)).text_color(muted).child("No connections"),
            );
        }

        // Shortcuts (`grid gap-1 p-2`, rows `px-3 py-2 text-sm gap-2 rounded-md`).
        let shortcut = |id: &'static str, icon_name: &'static str, label: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .min_w(px(0.0))
                .items_center()
                .gap(px(8.0))
                .overflow_hidden()
                .rounded(theme.r_md())
                .px(px(12.0))
                .py(px(8.0))
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(fg)
                .hover(move |s| s.bg(with_alpha(v1.muted, 0.5)))
                .child(div().flex_shrink_0().child(lucide(icon_name, 16.0, fg)))
                .child(div().min_w(px(0.0)).truncate().child(label))
        };
        // The tip's Search icon is inline (`mr-1 inline h-3.5`): indent the first line by
        // the icon width so wrapped lines run underneath it, as in V1.
        let tip = div()
            .relative()
            .mt(px(8.0))
            .min_w(px(0.0))
            .overflow_hidden()
            .rounded(theme.r_md())
            .bg(with_alpha(v1.muted, 0.3))
            .px(px(12.0))
            .py(px(8.0))
            .text_size(px(12.0))
            .line_height(px(20.0))
            .text_color(muted)
            .child(div().absolute().left(px(12.0)).top(px(11.0)).child(lucide("search", 14.0, muted)))
            .child("\u{00A0}\u{00A0}\u{00A0}\u{00A0}\u{00A0}\u{00A0}\u{00A0}You can also expand connections on the left and right-click databases or tables for more actions.");
        let shortcuts = card()
            .child(card_header(title_text("Shortcuts").into_any_element()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w(px(0.0))
                    .gap(px(4.0))
                    .p(px(8.0))
                    .child(shortcut("welcome-new-conn", "plus", "New Connection").on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(WelcomeEvent::NewConnection);
                    })))
                    .child(shortcut("welcome-new-query", "file-plus-corner", "New Query").on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(WelcomeEvent::NewQuery);
                    })))
                    .child(shortcut("welcome-history", HISTORY_ICON, "History").on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(WelcomeEvent::OpenHistory);
                    })))
                    .child(shortcut("welcome-import", "download", "Import Connections").on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(WelcomeEvent::OpenTransfer);
                    })))
                    .child(tip),
            );

        let two_col = viewport_w >= 1024.0;
        let quick = card()
            .child(card_header(title_text("Quick Start").into_any_element()))
            .child(quick_rows);
        let main_grid = div()
            .flex()
            .min_w(px(0.0))
            .gap(px(16.0))
            .when(two_col, |el| {
                // CSS grid items stretch: both cards share the row height.
                el.flex_row()
                    .items_stretch()
                    .child(quick.flex_basis(px(0.0)).flex_grow(1.2))
                    .child(shortcuts.flex_basis(px(0.0)).flex_grow(0.8))
            })
            .when(!two_col, |el| el.flex_col());

        // Query History = ranked SQL Library files (`rankSavedSqlHistory(..., { limit: 6 })`).
        let items = &self.library_items;
        let mut history_rows = div().flex().flex_col();
        for (idx, item) in items.iter().enumerate() {
            let id = item.id.clone();
            let mut meta = vec![item.connection_name.clone()];
            if let Some(db) = item.database.as_ref().filter(|d| !d.is_empty()) {
                meta.push(db.clone());
            }
            if let Some(folder) = item.folder_name.as_ref().filter(|f| !f.is_empty()) {
                meta.push(folder.clone());
            }
            if item.open_count > 0 {
                meta.push(format!("Opened {} times", item.open_count));
            }
            history_rows = history_rows.child(
                div()
                    .id(("welcome-saved-row", idx))
                    .flex()
                    .flex_row()
                    .w_full()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(12.0))
                    .overflow_hidden()
                    .px(px(16.0))
                    .py(px(12.0))
                    .when(idx + 1 < items.len(), |el| el.border_b_1().border_color(v1.border))
                    .hover(move |s| s.bg(with_alpha(v1.muted, 0.4)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(WelcomeEvent::OpenSavedSql(id.clone()));
                    }))
                    .child(div().flex_shrink_0().child(lucide(HISTORY_ICON, 16.0, muted)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .child(item.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(muted)
                                    .child(meta.join(" · ")),
                            ),
                    )
                    .child(div().flex_shrink_0().child(lucide("file-plus-corner", 16.0, muted))),
            );
        }
        if items.is_empty() {
            history_rows = history_rows.child(
                div()
                    .px(px(16.0))
                    .py(px(32.0))
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .text_color(muted)
                    .child("No SQL Library records yet"),
            );
        }
        let history = card()
            .child(card_header(
                div()
                    .flex()
                    .flex_row()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_shrink_0().child(lucide(HISTORY_ICON, 16.0, fg)))
                    .child(title_text("Query History"))
                    .into_any_element(),
            ))
            .child(history_rows);

        div()
            .id("welcome-dashboard-scroll")
            .size_full()
            .overflow_y_scroll()
            .overflow_x_hidden()
            .bg(v1.background)
            .child(
                // `welcome-content mx-auto flex min-h-full max-w-[64rem] flex-col justify-center gap-6 px-8 py-10`
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .min_h_full()
                    .w_full()
                    .max_w(px(1024.0))
                    .mx_auto()
                    .gap(px(24.0))
                    .px(px(32.0))
                    .py(px(40.0))
                    .child(stats)
                    .child(main_grid)
                    .child(history)
                    .child(
                        div()
                            .mt(px(8.0))
                            .flex()
                            .justify_center()
                            .text_size(px(11.0))
                            .text_color(with_alpha(muted, 0.6))
                            .child(format!("DBX v{APP_VERSION} (Local-Only)")),
                    ),
            )
    }
}

const MAX_RECENT_CONNECTIONS: usize = 5;
const APP_VERSION: &str = "0.6.75";
/// lucide `History` (V1 alias set resolves it to `rotate-ccw-clock`).
const HISTORY_ICON: &str = "rotate-ccw-clock";
const REDACTED_HOST_SEGMENT: &str = "***";
const REDACTED_PORT: &str = "****";

fn parse_hex(s: &str) -> Option<Rgba> {
    let t = s.trim().trim_start_matches('#');
    if t.len() != 6 {
        return None;
    }
    u32::from_str_radix(t, 16).ok().map(rgb)
}

fn is_local_file(conn: &ConnectionConfig) -> bool {
    dbx_types::database_manifest::entry(&conn.db_type).is_some_and(|e| e.local_file)
}

/// `connectionDriverLabel`.
fn driver_label(conn: &ConnectionConfig) -> String {
    conn.driver_label
        .clone()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| conn.db_type.as_str().to_uppercase())
}

fn redact_single_host(host: &str) -> String {
    let unwrapped = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    let sep = if unwrapped.contains(':') { ':' } else { '.' };
    let segs: Vec<&str> = unwrapped.split(sep).filter(|s| !s.is_empty()).collect();
    let sep_s = sep.to_string();
    match segs.len() {
        n if n >= 3 => {
            let mut parts = vec![segs[0].to_string()];
            parts.extend(std::iter::repeat_n(REDACTED_HOST_SEGMENT.to_string(), n - 2));
            parts.push(segs[n - 1].to_string());
            parts.join(&sep_s)
        }
        2 => format!("{}{sep}{REDACTED_HOST_SEGMENT}", segs[0]),
        _ => REDACTED_HOST_SEGMENT.to_string(),
    }
}

fn redact_host(host: &str) -> String {
    let h = host.trim();
    if h.is_empty() {
        return String::new();
    }
    if h.contains(',') {
        return h
            .split(',')
            .map(|part| {
                let p = part.trim();
                match p.rfind(':') {
                    Some(i) if i > 0 => format!("{}:{REDACTED_PORT}", redact_single_host(&p[..i])),
                    _ => redact_single_host(p),
                }
            })
            .collect::<Vec<_>>()
            .join(",");
    }
    redact_single_host(h)
}

/// `connectionEndpointLabel` (local file databases only need this branch).
fn endpoint_label(conn: &ConnectionConfig) -> String {
    if !conn.host.is_empty() {
        conn.host.clone()
    } else if !conn.database.as_deref().unwrap_or_default().is_empty() {
        conn.database.clone().unwrap_or_default()
    } else {
        "local".into()
    }
}

/// `connectionRedactedEndpointLabel`.
fn redacted_endpoint_label(conn: &ConnectionConfig) -> String {
    if is_local_file(conn) {
        return endpoint_label(conn);
    }
    let host = redact_host(&conn.host);
    if !host.is_empty() && conn.port > 0 {
        if host.contains(',') {
            return host;
        }
        let host = if host.contains(':') { format!("[{host}]") } else { host };
        return format!("{host}:{REDACTED_PORT}");
    }
    if !host.is_empty() {
        host
    } else {
        conn.database.clone().unwrap_or_default()
    }
}

/// `connectionRedactedOptionSubtitle`.
fn redacted_option_subtitle(conn: &ConnectionConfig) -> String {
    [driver_label(conn), redacted_endpoint_label(conn)]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// `connectionRedactedNameLabel`: a name that is just the host is shown redacted.
fn redacted_name_label(conn: &ConnectionConfig) -> String {
    let name = conn.name.trim().to_string();
    if name.is_empty() || is_local_file(conn) {
        return name;
    }
    let host = conn.host.trim();
    if host.is_empty() {
        return name;
    }
    let unwrapped = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    let mut names = vec![host.to_string(), unwrapped.to_string()];
    if conn.port > 0 {
        names.push(format!("{host}:{}", conn.port));
        if unwrapped.contains(':') {
            names.push(format!("[{unwrapped}]:{}", conn.port));
        }
    }
    if names.contains(&name) { redacted_endpoint_label(conn) } else { name }
}

impl Render for WelcomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // V1: `welcomePageMode !== "workspace"` shows the intro; workspace mode always shows the
        // dashboard (with "No connections" when empty).
        if self.welcome_page_mode != "workspace" {
            self.render_intro_hero(cx).into_any_element()
        } else {
            let w = f32::from(window.viewport_size().width);
            self.render_dashboard(w, cx).into_any_element()
        }
    }
}
