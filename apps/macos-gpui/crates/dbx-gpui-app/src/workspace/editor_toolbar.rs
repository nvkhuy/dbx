//! V1 `EditorToolbar.vue` port: the query tab's `h-9 border-b bg-background/80 px-3 gap-1
//! text-xs text-muted-foreground` row.
//!
//! Left: `h-6 w-6` ghost icon actions tinted per V1 (execute emerald, explain violet, format
//! amber, save blue, ...), condensed by width tier like `resolveEditorToolbarTier` (tier 1+
//! moves helpers into the `MoreHorizontal` menu, tier 2 drops Format and the database helper
//! buttons, tier 3 the explain-mode toggle), then the `Tx:` transaction group.
//! Right: the connection picker (`ConnectionTreeSelect`), database and schema
//! `SearchableSelect`s (ghost `h-6 px-1 text-xs` triggers), Clear database and Set Default.

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_gpui_ui::v1ui::menu_surface;
use dbx_gpui_ui::{DbxTheme, database_icon, lucide, with_alpha};
use gpui::{
    AnyElement, Context, MouseButton, Rgba, SharedString, Window, anchored, canvas, deferred, div,
    prelude::*, px, rgb,
};
use gpui_tokio::Tokio;

use super::sidebar::TreeKind;
use super::{DbxWorkspace, TabContent};
use crate::core_bridge::{DbxCoreGlobal, db_logo_key_for_config, save_connection_config, sql_dialect_for_config};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditorPopover {
    More,
    Connection,
    Database,
    Schema,
}

/// One ghost icon button's colors (`text-*`, optional resting `bg-*`, `hover:bg-* hover:text-*`).
#[derive(Clone, Copy)]
struct Tone {
    fg: Rgba,
    bg: Option<Rgba>,
    hover_bg: Rgba,
    hover_fg: Rgba,
}

/// Tailwind 500/600/700 steps, plus the dark-mode 300/200 pair.
struct Hue {
    c500: u32,
    c600: u32,
    c700: u32,
    c300: u32,
    c200: u32,
}

const EMERALD: Hue = Hue { c500: 0x10b981, c600: 0x059669, c700: 0x047857, c300: 0x6ee7b7, c200: 0xa7f3d0 };
const RED: Hue = Hue { c500: 0xef4444, c600: 0xdc2626, c700: 0xb91c1c, c300: 0xfca5a5, c200: 0xfecaca };
const VIOLET: Hue = Hue { c500: 0x8b5cf6, c600: 0x7c3aed, c700: 0x6d28d9, c300: 0xc4b5fd, c200: 0xddd6fe };
const AMBER: Hue = Hue { c500: 0xf59e0b, c600: 0xd97706, c700: 0xb45309, c300: 0xfcd34d, c200: 0xfde68a };
const SKY: Hue = Hue { c500: 0x0ea5e9, c600: 0x0284c7, c700: 0x0369a1, c300: 0x7dd3fc, c200: 0xbae6fd };
const BLUE: Hue = Hue { c500: 0x3b82f6, c600: 0x2563eb, c700: 0x1d4ed8, c300: 0x93c5fd, c200: 0xbfdbfe };
const ORANGE: Hue = Hue { c500: 0xf97316, c600: 0xea580c, c700: 0xc2410c, c300: 0xfdba74, c200: 0xfed7aa };
const GREEN: Hue = Hue { c500: 0x22c55e, c600: 0x16a34a, c700: 0x15803d, c300: 0x86efac, c200: 0xbbf7d0 };
const TEAL: Hue = Hue { c500: 0x14b8a6, c600: 0x0d9488, c700: 0x0f766e, c300: 0x5eead4, c200: 0x99f6e4 };
const CYAN: Hue = Hue { c500: 0x06b6d4, c600: 0x0891b2, c700: 0x0e7490, c300: 0x67e8f9, c200: 0xa5f3fc };

/// `text-{hue}-600 hover:bg-{hue}-500/10 hover:text-{hue}-700 dark:text-{hue}-300 dark:hover:text-{hue}-200`.
fn hue_tone(h: &Hue, dark: bool) -> Tone {
    Tone {
        fg: rgb(if dark { h.c300 } else { h.c600 }),
        bg: None,
        hover_bg: with_alpha(rgb(h.c500), 0.1),
        hover_fg: rgb(if dark { h.c200 } else { h.c700 }),
    }
}

/// `text-muted-foreground hover:bg-muted hover:text-foreground`.
fn muted_tone(theme: &DbxTheme) -> Tone {
    Tone {
        fg: theme.v1.muted_foreground,
        bg: None,
        hover_bg: theme.v1.muted,
        hover_fg: theme.v1.foreground,
    }
}

/// A V1 toggle: on = `bg-{hue}-500/10 text-{hue}-700`, off = `text-muted-foreground/50`.
fn toggle_tone(h: &Hue, on: bool, theme: &DbxTheme) -> Tone {
    let dark = theme.is_dark;
    if on {
        Tone {
            fg: rgb(if dark { h.c300 } else { h.c700 }),
            bg: Some(with_alpha(rgb(h.c500), 0.1)),
            hover_bg: with_alpha(rgb(h.c500), 0.2),
            hover_fg: rgb(if dark { h.c200 } else { h.c700 }),
        }
    } else {
        Tone {
            fg: with_alpha(theme.v1.muted_foreground, 0.5),
            bg: None,
            hover_bg: theme.v1.muted,
            hover_fg: theme.v1.muted_foreground,
        }
    }
}

/// shadcn `Button variant=ghost size=icon class="h-6 w-6"`. The icon's `h-3.5 w-3.5` loses to
/// the Button's `[&_svg:not([class*=size-])]:size-4`, so it renders at 16px.
/// Disabled buttons get `opacity-50` and no hover.
fn icon_button(id: &'static str, icon_name: &'static str, tone: Tone, enabled: bool, theme: &DbxTheme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(24.0))
        .rounded(theme.r_md())
        .when_some(tone.bg, |el, bg| el.bg(bg))
        .when(!enabled, |el| el.opacity(0.5))
        .when(enabled, |el| el.hover(move |s| s.bg(tone.hover_bg)))
        .child(
            lucide(icon_name, 16.0, tone.fg)
                .when(enabled, |s| s.group_hover(id, move |st| st.text_color(tone.hover_fg))),
        )
}

fn is_one_of(db: DatabaseType, keys: &[&str]) -> bool {
    keys.contains(&db.as_str())
}

/// `supportsExplain` (EditorToolbar.vue).
fn supports_explain(db: DatabaseType) -> bool {
    !is_one_of(
        db,
        &[
            "redis", "mongodb", "elasticsearch", "easysearch", "meilisearch", "solr", "couchdb", "qdrant",
            "milvus", "weaviate", "chromadb", "etcd", "zookeeper", "consul", "mq", "nacos", "victoriametrics",
            "salesforce",
        ],
    )
}

/// `supportsTransactionFeature` (`TRANSACTION_SUPPORTED_TYPES`).
fn supports_transaction(db: DatabaseType) -> bool {
    is_one_of(
        db,
        &["postgres", "gaussdb", "opengauss", "mysql", "oracle", "jdbc", "oceanbase-oracle", "dameng", "sqlserver", "kingbase"],
    )
}

/// The database selector is hidden for these engines (`v-if` on the database group).
fn hides_database_selector(db: DatabaseType) -> bool {
    is_one_of(
        db,
        &["elasticsearch", "easysearch", "meilisearch", "solr", "couchdb", "qdrant", "milvus", "weaviate", "chromadb", "zookeeper", "consul"],
    ) || dbx_types::database_manifest::has_trait(&db, "singleDatabase")
}

/// `isDefaultDatabase`.
fn is_default_database(conn: &ConnectionConfig, database: &str) -> bool {
    conn.database.as_deref().is_some_and(|d| !d.is_empty() && d == database)
}

/// `resolveDefaultDatabase` for a freshly picked connection.
fn resolve_default_database(conn: &ConnectionConfig, options: &[String]) -> Option<String> {
    if let Some(db) = conn.database.as_deref().filter(|d| !d.trim().is_empty()) {
        return Some(db.to_string());
    }
    if conn.db_type.as_str() == "postgres" {
        return Some("postgres".into());
    }
    options.first().cloned()
}

/// Rough `text-xs` advance for the tier measurement (Geist at 12px ~ 6.6px/char).
fn text_w(s: &str) -> f32 {
    s.chars().count() as f32 * 6.6
}

impl DbxWorkspace {
    /// The active query tab's own target (V1 `QueryTab.connectionId/database/schema`).
    fn query_tab_context(&self) -> (Option<String>, Option<String>, Option<String>) {
        match self.tabs.get(self.active_tab_index) {
            Some(tab) if tab.connection_id.is_some() => (tab.connection_id.clone(), tab.database.clone(), tab.schema.clone()),
            _ => (self.active_connection_id.clone(), self.active_database.clone(), self.active_schema.clone()),
        }
    }

    /// Point the workspace's active context at the active tab's target, so execution, explain
    /// and completion use the tab's connection like V1 does.
    pub(super) fn apply_active_tab_context(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab_index) else {
            return;
        };
        let Some(conn_id) = tab.connection_id.clone() else {
            return;
        };
        if !self.connections.iter().any(|c| c.id == conn_id) {
            return;
        }
        self.active_connection_id = Some(conn_id);
        self.active_database = tab.database.clone();
        self.active_schema = tab.schema.clone();
    }

    /// Called from render: when the active tab changed, adopt its context.
    pub(super) fn sync_tab_context_on_switch(&mut self) {
        let id = self.tabs.get(self.active_tab_index).map(|t| t.id);
        if id != self.context_tab_id {
            self.context_tab_id = id;
            self.apply_active_tab_context();
        }
    }

    fn set_query_tab_target(&mut self, conn: Option<String>, database: Option<String>, schema: Option<String>, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.connection_id = conn.clone();
            tab.database = database.clone();
            tab.schema = schema.clone();
        }
        self.active_connection_id = conn;
        self.active_database = database;
        self.active_schema = schema;
        let config = self.active_connection().cloned();
        if let (Some(config), Some(tab)) = (config, self.tabs.get(self.active_tab_index)) {
            if let TabContent::Sql { editor, .. } = &tab.content {
                let dialect = sql_dialect_for_config(&config);
                editor.update(cx, |ed, cx| ed.set_dialect(dialect, cx));
            }
        }
        cx.notify();
    }

    fn database_options(&self, conn_id: &str) -> Vec<String> {
        self.tree
            .conn_children
            .get(conn_id)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| self.tree.nodes.get(id))
                    .filter(|n| matches!(n.kind, TreeKind::Database | TreeKind::MongoDb))
                    .filter_map(|n| n.database.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn schema_options(&self, conn_id: &str, database: &str) -> Vec<String> {
        self.tree
            .nodes
            .get(&format!("{conn_id}:{database}"))
            .and_then(|n| n.children.as_ref())
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| self.tree.nodes.get(id))
                    .filter(|n| n.kind == TreeKind::Schema)
                    .filter_map(|n| n.schema.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Make sure the picker's options are (being) loaded, as `loadDatabaseOptions` does.
    fn ensure_picker_options(&mut self, picker: EditorPopover, cx: &mut Context<Self>) {
        let (conn_id, database, _) = self.query_tab_context();
        let Some(conn_id) = conn_id else { return };
        let Some(config) = self.connections.iter().find(|c| c.id == conn_id).cloned() else {
            return;
        };
        let loaded = self.tree.conn_children.contains_key(&conn_id);
        if !loaded {
            self.tree_connect_quiet(config, cx);
            return;
        }
        if picker == EditorPopover::Schema {
            if let Some(db) = database.filter(|d| !d.is_empty()) {
                let id = format!("{conn_id}:{db}");
                if self.tree.nodes.get(&id).is_some_and(|n| n.children.is_none() && !n.loading) {
                    self.tree_load(&id, cx);
                }
            }
        }
    }

    fn toggle_editor_popover(&mut self, popover: EditorPopover, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_popover == Some(popover) {
            self.editor_popover = None;
        } else {
            self.editor_popover = Some(popover);
            if popover != EditorPopover::More {
                let placeholder = match popover {
                    EditorPopover::Connection => "Search connections...",
                    EditorPopover::Database => "Search databases...",
                    _ => "Search schemas...",
                };
                self.picker_search.update(cx, |f, cx| {
                    f.set_value("", cx);
                    f.set_placeholder(placeholder, cx);
                });
                self.picker_search.update(cx, |f, cx| f.focus(window, cx));
                self.ensure_picker_options(popover, cx);
            }
        }
        cx.notify();
    }

    fn pick_connection(&mut self, conn_id: String, cx: &mut Context<Self>) {
        self.editor_popover = None;
        let Some(config) = self.connections.iter().find(|c| c.id == conn_id).cloned() else {
            return;
        };
        let options = self.database_options(&conn_id);
        let database = resolve_default_database(&config, &options);
        self.set_query_tab_target(Some(conn_id.clone()), database, None, cx);
        self.tree_connect_quiet(config, cx);
    }

    fn pick_database(&mut self, database: Option<String>, cx: &mut Context<Self>) {
        self.editor_popover = None;
        let (conn, _, _) = self.query_tab_context();
        self.set_query_tab_target(conn, database, None, cx);
    }

    fn pick_schema(&mut self, schema: Option<String>, cx: &mut Context<Self>) {
        self.editor_popover = None;
        let (conn, database, _) = self.query_tab_context();
        self.set_query_tab_target(conn, database, schema, cx);
    }

    /// `setDefaultDatabase` / `clearDefaultDatabase`: the connection's `database` field.
    fn set_connection_default_database(&mut self, database: Option<String>, cx: &mut Context<Self>) {
        let (conn_id, _, _) = self.query_tab_context();
        let Some(conn_id) = conn_id else { return };
        let Some(mut config) = self.connections.iter().find(|c| c.id == conn_id).cloned() else {
            return;
        };
        config.database = database;
        if let Some(slot) = self.connections.iter_mut().find(|c| c.id == conn_id) {
            *slot = config.clone();
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        Tokio::spawn(cx, async move {
            if let Err(err) = save_connection_config(&state, config).await {
                log::error!("failed to save default database: {err}");
            }
        })
        .detach();
        cx.notify();
    }

    fn with_active_editor(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut dbx_gpui_ui::SqlEditorView, &mut Context<dbx_gpui_ui::SqlEditorView>)) {
        if let Some(TabContent::Sql { editor, .. }) = self.tabs.get(self.active_tab_index).map(|t| &t.content) {
            editor.update(cx, f);
        }
    }

    fn toggle_keyword_case(&mut self, cx: &mut Context<Self>) {
        self.prefs.sql_uppercase_keywords = !self.prefs.sql_uppercase_keywords;
        let upper = self.prefs.sql_uppercase_keywords;
        self.with_active_editor(cx, |ed, cx| ed.recase_keywords(upper, cx));
        cx.notify();
    }

    fn toggle_editor_word_wrap(&mut self, cx: &mut Context<Self>) {
        self.prefs.word_wrap = !self.prefs.word_wrap;
        let wrap = self.prefs.word_wrap;
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|t| match &t.content {
                TabContent::Sql { editor, .. } => Some(editor.clone()),
                _ => None,
            })
            .collect();
        for editor in tabs {
            editor.update(cx, |ed, cx| {
                if ed.word_wrap() != wrap {
                    ed.toggle_word_wrap(cx);
                }
            });
        }
        self.persist_v1_settings(cx);
        cx.notify();
    }

    pub(super) fn render_editor_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let dark = theme.is_dark;
        let (conn_id, database, schema) = self.query_tab_context();
        let conn = conn_id.as_deref().and_then(|id| self.connections.iter().find(|c| c.id == id)).cloned();
        let db_type = conn.as_ref().map(|c| c.db_type);

        let (sql_text_present, is_executing) = match self.tabs.get(self.active_tab_index).map(|t| &t.content) {
            Some(TabContent::Sql { editor, .. }) => (!editor.read(cx).text().trim().is_empty(), self.active_query_task.is_some()),
            _ => (false, false),
        };
        let has_sql = sql_text_present;
        let can_run = has_sql && !is_executing;
        let is_prod = conn.as_ref().is_some_and(|c| c.is_production);

        let explain_ok = db_type.is_none_or(supports_explain);
        let explain_analyze_ok = db_type.is_some_and(|d| is_one_of(d, &["dameng", "postgres", "sqlserver"]));
        let can_format = db_type.is_none_or(|d| !is_one_of(d, &["redis", "victoriametrics"]));
        let semantic_ok = db_type.is_none_or(|d| !is_one_of(d, &["redis", "victoriametrics", "salesforce"]));
        let insert_hints_ok = db_type.is_none_or(|d| {
            !is_one_of(d, &["redis", "mongodb", "elasticsearch", "easysearch", "meilisearch", "solr", "couchdb", "victoriametrics", "salesforce"])
        });
        let txn_ok = db_type.is_some_and(supports_transaction);
        let manual = self.manual_tx_mode || self.manual_tx_session_id.is_some();
        let show_txn_actions = self.manual_tx_session_id.is_some();

        // --- Width tier (`resolveEditorToolbarTier`) -------------------------------------
        let avail = self.editor_toolbar_width.get();
        let db_selector = db_type.is_some_and(|d| !hides_database_selector(d));
        let schema_selector = db_type.is_some_and(|d| dbx_types::database_manifest::has_trait(&d, "schemaAware"))
            && database.as_deref().is_some_and(|d| !d.is_empty());
        let conn_label = conn.as_ref().map(|c| c.name.clone()).unwrap_or_else(|| "Select connection".into());
        let db_label = database.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| "Select database".into());
        let schema_label = schema.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "Select schema".into());
        let is_default_db = conn.as_ref().zip(database.as_deref()).is_some_and(|(c, d)| is_default_database(c, d));
        let has_db = database.as_deref().is_some_and(|d| !d.is_empty());
        let picker_w = |label: &str, icon: bool| (text_w(label) + 8.0 + 4.0 + 16.0 + if icon { 22.0 } else { 0.0 }).min(224.0);
        let right_w = |tier: u8| {
            let mut w = picker_w(&conn_label, true);
            if db_selector {
                w += 8.0 + picker_w(&db_label, true);
                if tier < 2 && has_db {
                    w += 4.0 + 24.0 + 4.0 + text_w(if is_default_db { "Default" } else { "Set Default" }) * 0.92 + 16.0 + if is_default_db { 16.0 } else { 0.0 };
                }
            }
            if schema_selector {
                w += 8.0 + picker_w(&schema_label, true);
            }
            w
        };
        let left_count = |tier: u8| -> usize {
            let mut n = 3; // execute, execute all, execute in new result tab
            if explain_ok {
                n += 1;
            }
            if explain_analyze_ok && tier < 3 {
                n += 1;
            }
            if can_format {
                n += 1; // line comment
            }
            if can_format && tier < 2 {
                n += 1;
            }
            if tier < 1 {
                n += 2 + 2 + 1 + 1; // compress, fold x2, keyword case, word wrap
                n += semantic_ok as usize + insert_hints_ok as usize;
                n += 4; // open sql, import archive, paste in condition, multi execute
            } else {
                n += 1; // more
            }
            n + 1 // save
        };
        let txn_w = if txn_ok { 4.0 + 1.0 + 4.0 + 32.0 + if show_txn_actions { 52.0 } else { 0.0 } } else { 0.0 };
        let required = |tier: u8| 24.0 + left_count(tier) as f32 * 26.0 + txn_w + 4.0 + right_w(tier);
        let tier: u8 = if avail <= 0.0 { 1 } else { (0..3u8).find(|t| required(*t) <= avail).unwrap_or(3) };

        // --- Left actions -------------------------------------------------------------------
        let exec_tone = if is_executing {
            Tone {
                fg: theme.v1.destructive,
                bg: Some(with_alpha(theme.v1.destructive, 0.1)),
                hover_bg: with_alpha(theme.v1.destructive, 0.2),
                hover_fg: theme.v1.destructive,
            }
        } else {
            let h = if is_prod { &RED } else { &EMERALD };
            Tone {
                fg: rgb(if dark { h.c300 } else { h.c700 }),
                bg: Some(with_alpha(rgb(h.c500), 0.1)),
                hover_bg: with_alpha(rgb(h.c500), 0.2),
                hover_fg: rgb(if dark { h.c200 } else { if is_prod { 0x991b1b } else { 0x065f46 } }),
            }
        };
        let exec_all_tone = if is_prod {
            Tone { fg: rgb(if dark { RED.c300 } else { RED.c700 }), bg: None, hover_bg: with_alpha(rgb(RED.c500), 0.1), hover_fg: rgb(if dark { RED.c200 } else { 0x991b1b }) }
        } else {
            hue_tone(&EMERALD, dark)
        };

        let mut left = div().flex().flex_row().items_center().gap(px(2.0)).min_w(px(0.0)).flex_1().overflow_hidden();
        left = left.child(
            icon_button("etb-exec", if is_executing { "square" } else { "play" }, exec_tone, is_executing || can_run, &theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    if is_executing {
                        this.cancel_active_query(cx);
                    } else if can_run {
                        this.apply_active_tab_context();
                        this.run_active_query(true, false, cx);
                    }
                },
            )),
        );
        left = left
            .child(icon_button("etb-exec-all", "fast-forward", exec_all_tone, can_run, &theme).on_click(cx.listener(move |this, _, _, cx| {
                if can_run {
                    this.apply_active_tab_context();
                    this.run_active_query(false, false, cx);
                }
            })))
            .child(icon_button("etb-exec-new", "square-play", hue_tone(&VIOLET, dark), can_run, &theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    if can_run {
                        this.apply_active_tab_context();
                        this.run_active_query(true, true, cx);
                    }
                },
            )));
        if explain_ok {
            left = left.child(icon_button("etb-explain", "git-branch", hue_tone(&VIOLET, dark), can_run, &theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    if can_run {
                        this.apply_active_tab_context();
                        let analyze = this.explain_analyze;
                        this.run_active_explain_with_analyze(analyze, cx);
                    }
                },
            )));
        }
        if explain_analyze_ok && tier < 3 {
            let on = self.explain_analyze;
            let fg = if on { rgb(if dark { GREEN.c300 } else { GREEN.c600 }) } else { with_alpha(theme.v1.muted_foreground, 0.5) };
            left = left.child(
                div()
                    .id("etb-explain-mode")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .size(px(24.0))
                    .rounded(theme.r_md())
                    .when(on, |el| el.bg(if dark { with_alpha(rgb(0x14532d), 0.3) } else { rgb(0xdcfce7) }))
                    .hover(move |s| s.bg(theme.v1.muted))
                    .text_size(px(9.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(fg)
                    .child("A")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.explain_analyze = !this.explain_analyze;
                        cx.notify();
                    })),
            );
        }
        if can_format {
            left = left.child(icon_button("etb-line-comment", "message-square-text", muted_tone(&theme), has_sql, &theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    if has_sql {
                        this.with_active_editor(cx, |ed, cx| ed.toggle_line_comment(cx));
                    }
                },
            )));
        }
        if can_format && tier < 2 {
            left = left.child(icon_button("etb-format", "text-align-start", hue_tone(&AMBER, dark), has_sql, &theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    if has_sql {
                        this.with_active_editor(cx, |ed, cx| ed.format_current_sql(cx));
                    }
                },
            )));
        }
        let keyword_lower = !self.prefs.sql_uppercase_keywords;
        let word_wrap = self.prefs.word_wrap;
        if tier < 1 {
            left = left
                .child(icon_button("etb-compress", "minimize-2", hue_tone(&AMBER, dark), has_sql, &theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if has_sql {
                            this.with_active_editor(cx, |ed, cx| ed.compress_current_sql(cx));
                        }
                    },
                )))
                .child(icon_button("etb-fold", "fold-vertical", muted_tone(&theme), false, &theme))
                .child(icon_button("etb-unfold", "unfold-vertical", muted_tone(&theme), false, &theme))
                .child({
                    let tone = if keyword_lower {
                        toggle_tone(&AMBER, true, &theme)
                    } else {
                        Tone { fg: with_alpha(rgb(if dark { AMBER.c300 } else { AMBER.c600 }), 0.7), ..hue_tone(&AMBER, dark) }
                    };
                    div()
                        .id("etb-keyword-case")
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .size(px(24.0))
                        .rounded(theme.r_md())
                        .when_some(tone.bg, |el, bg| el.bg(bg))
                        .hover(move |s| s.bg(tone.hover_bg).text_color(tone.hover_fg))
                        .font_family("Menlo")
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(tone.fg)
                        .child(if keyword_lower { "a" } else { "A" })
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_keyword_case(cx)))
                })
                .child(icon_button("etb-wrap", "text-wrap", toggle_tone(&SKY, word_wrap, &theme), true, &theme).on_click(cx.listener(
                    |this, _, _, cx| this.toggle_editor_word_wrap(cx),
                )));
            if semantic_ok {
                let on = self.prefs.v1_semantic_diagnostics;
                left = left.child(icon_button("etb-semantic", "spell-check-2", toggle_tone(&EMERALD, on, &theme), true, &theme).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.prefs.v1_semantic_diagnostics = !this.prefs.v1_semantic_diagnostics;
                        this.persist_v1_settings(cx);
                        cx.notify();
                    }),
                ));
            }
            if insert_hints_ok {
                let on = self.prefs.v1_insert_value_hints;
                left = left.child(icon_button("etb-insert-hints", "between-vertical-start", toggle_tone(&SKY, on, &theme), true, &theme).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.prefs.v1_insert_value_hints = !this.prefs.v1_insert_value_hints;
                        this.persist_v1_settings(cx);
                        cx.notify();
                    }),
                ));
            }
        }
        // `canSaveSqlTab`: a file-backed or non-empty tab.
        left = left.child(icon_button("etb-save", "save", hue_tone(&BLUE, dark), has_sql, &theme).on_click(cx.listener(
            move |this, _, _, cx| {
                if has_sql {
                    this.save_active_tab_sql(cx);
                }
            },
        )));
        if tier < 1 {
            left = left
                .child(icon_button("etb-open-sql", "folder-open", hue_tone(&SKY, dark), true, &theme).on_click(cx.listener(|this, _, _, cx| {
                    this.open_sql_file_from_disk(cx);
                })))
                .child(icon_button("etb-import-archive", "download", hue_tone(&CYAN, dark), false, &theme))
                .child(icon_button("etb-paste-in", "clipboard-paste", hue_tone(&TEAL, dark), false, &theme))
                .child(icon_button(
                    "etb-multi-exec",
                    "circle-play",
                    Tone { fg: theme.v1.primary, bg: None, hover_bg: with_alpha(theme.v1.primary, 0.1), hover_fg: theme.v1.primary },
                    false,
                    &theme,
                ));
        } else {
            let more_open = self.editor_popover == Some(EditorPopover::More);
            left = left.child(
                div()
                    .relative()
                    .child(
                        icon_button("etb-more", "ellipsis", muted_tone(&theme), true, &theme)
                            .when(more_open, |el| el.bg(theme.v1.muted))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_editor_popover(EditorPopover::More, window, cx))),
                    )
                    .when(more_open, |el| {
                        el.child(
                            div().absolute().top(px(28.0)).left(px(0.0)).child(
                                deferred(anchored().snap_to_window_with_margin(px(8.0)).child(self.render_editor_more_menu(tier, has_sql, cx)))
                                    .with_priority(10),
                            ),
                        )
                    }),
            );
        }
        if txn_ok {
            let tone = if manual {
                Tone {
                    fg: rgb(if dark { ORANGE.c300 } else { ORANGE.c600 }),
                    bg: Some(if dark { with_alpha(rgb(0x7c2d12), 0.3) } else { rgb(0xffedd5) }),
                    hover_bg: if dark { with_alpha(rgb(0x7c2d12), 0.3) } else { rgb(0xffedd5) },
                    hover_fg: rgb(if dark { ORANGE.c300 } else { ORANGE.c600 }),
                }
            } else {
                Tone {
                    fg: with_alpha(rgb(if dark { ORANGE.c300 } else { ORANGE.c600 }), 0.7),
                    bg: None,
                    hover_bg: with_alpha(rgb(ORANGE.c500), 0.1),
                    hover_fg: rgb(if dark { ORANGE.c200 } else { ORANGE.c700 }),
                }
            };
            let badge = if manual { "M" } else { "A" };
            left = left.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.0))
                    .ml(px(4.0))
                    .pl(px(4.0))
                    .border_l_1()
                    .border_color(with_alpha(theme.v1.border, 0.6))
                    .child(
                        div()
                            .id("etb-tx")
                            .group("etb-tx")
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(1.0))
                            .h(px(24.0))
                            .w(px(32.0))
                            .px(px(4.0))
                            .rounded(theme.r_md())
                            .when_some(tone.bg, |el, bg| el.bg(bg))
                            .hover(move |s| s.bg(tone.hover_bg).text_color(tone.hover_fg))
                            .text_color(tone.fg)
                            .child(div().text_size(px(11.0)).font_weight(gpui::FontWeight::BOLD).child("Tx:"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(12.0))
                                    .min_w(px(12.0))
                                    .px(px(1.0))
                                    .rounded(px(3.0))
                                    .border_1()
                                    .border_color(tone.fg)
                                    .text_size(px(8.0))
                                    .line_height(px(8.0))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .child(badge),
                            )
                            .when(show_txn_actions, |el| el.child(div().ml(px(1.0)).size(px(6.0)).rounded_full().bg(tone.fg)))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_manual_tx(cx))),
                    )
                    .when(show_txn_actions, |el| {
                        el.child(icon_button("etb-commit", "check", hue_tone(&GREEN, dark), !is_executing, &theme).on_click(cx.listener(
                            |this, _, _, cx| this.commit_manual_tx(cx),
                        )))
                        .child(icon_button("etb-rollback", "rotate-ccw", hue_tone(&RED, dark), !is_executing, &theme).on_click(cx.listener(
                            |this, _, _, cx| this.rollback_manual_tx(cx),
                        )))
                    }),
            );
        }

        // --- Right: connection / database / schema pickers -------------------------------------
        let popover = self.editor_popover;
        let trigger = |id: &'static str, open: bool| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(4.0))
                .h(px(24.0))
                .max_w(px(224.0))
                .min_w(px(0.0))
                .px(px(4.0))
                .rounded(theme.r_md())
                .text_size(px(12.0))
                .when(open, |el| el.bg(theme.v1.muted))
                .hover(move |s| s.bg(with_alpha(theme.v1.muted, 0.5)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let chevron = |color: Rgba| div().flex_shrink_0().opacity(0.6).child(lucide("chevron-down", 16.0, color));
        let mut right = div().flex().flex_row().flex_shrink_0().items_center().gap(px(8.0));
        right = right.child(
            div().relative().child(
                trigger("etb-conn-picker", popover == Some(EditorPopover::Connection))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.v1.foreground)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.0))
                            .min_w(px(0.0))
                            .flex_1()
                            .when_some(conn.as_ref().and_then(|c| c.color.clone()).and_then(|c| super::sidebar::parse_hex_color(&c)), |el, color| {
                                el.child(div().h(px(16.0)).w(px(4.0)).mr(px(2.0)).flex_shrink_0().rounded_full().bg(color))
                            })
                            .when_some(conn.as_ref(), |el, c| el.child(database_icon(db_logo_key_for_config(c), 14.0)))
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .when(conn.is_none(), |el| el.text_color(theme.v1.muted_foreground))
                                    .child(SharedString::from(conn_label.clone())),
                            ),
                    )
                    .child(chevron(theme.v1.foreground))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_editor_popover(EditorPopover::Connection, window, cx))),
            )
            .when(popover == Some(EditorPopover::Connection), |el| el.child(self.render_picker_popover(EditorPopover::Connection, cx))),
        );
        if db_selector {
            let muted = theme.v1.muted_foreground;
            right = right.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .relative()
                            .child(
                                trigger("etb-db-picker", popover == Some(EditorPopover::Database))
                                    .text_color(muted)
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.0))
                                            .min_w(px(0.0))
                                            .child(lucide("database", 16.0, muted))
                                            .child(div().min_w(px(0.0)).truncate().child(SharedString::from(db_label.clone()))),
                                    )
                                    .child(chevron(muted))
                                    .on_click(cx.listener(|this, _, window, cx| this.toggle_editor_popover(EditorPopover::Database, window, cx))),
                            )
                            .when(popover == Some(EditorPopover::Database), |el| el.child(self.render_picker_popover(EditorPopover::Database, cx))),
                    )
                    .when(tier < 2 && has_db, |el| {
                        el.child(icon_button("etb-clear-db", "x", muted_tone(&theme), true, &theme).on_click(cx.listener(|this, _, _, cx| {
                            this.pick_database(None, cx);
                        })))
                        .child(
                            div()
                                .id("etb-default-db")
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .h(px(24.0))
                                .px(px(8.0))
                                .rounded(theme.r_md())
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(muted)
                                .whitespace_nowrap()
                                .hover(move |s| s.bg(theme.v1.muted).text_color(theme.v1.foreground))
                                .when(is_default_db, |el| el.child(lucide("check", 14.0, muted)))
                                .child(if is_default_db { "Default" } else { "Set Default" })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let (_, db, _) = this.query_tab_context();
                                    this.set_connection_default_database(if is_default_db { None } else { db }, cx);
                                })),
                        )
                    }),
            );
        }
        if schema_selector {
            let muted = theme.v1.muted_foreground;
            right = right.child(
                div()
                    .relative()
                    .child(
                        trigger("etb-schema-picker", popover == Some(EditorPopover::Schema))
                            .text_color(muted)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .min_w(px(0.0))
                                    .child(lucide("layers", 16.0, muted))
                                    .child(div().min_w(px(0.0)).truncate().child(SharedString::from(schema_label.clone()))),
                            )
                            .child(chevron(muted))
                            .on_click(cx.listener(|this, _, window, cx| this.toggle_editor_popover(EditorPopover::Schema, window, cx))),
                    )
                    .when(popover == Some(EditorPopover::Schema), |el| el.child(self.render_picker_popover(EditorPopover::Schema, cx))),
            );
        }

        // `toolbarStyle`: the connection color washes the row.
        let tint = conn.as_ref().and_then(|c| c.color.clone()).and_then(|c| super::sidebar::parse_hex_color(&c));
        let width_cell = self.editor_toolbar_width.clone();
        let _ = window;
        div()
            .id("editor-toolbar")
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .h(px(36.0))
            .w_full()
            .min_w(px(0.0))
            .flex_shrink_0()
            .px(px(12.0))
            .overflow_hidden()
            .border_b_1()
            .border_color(theme.v1.border)
            .bg(with_alpha(theme.v1.background, 0.8))
            .when_some(tint, |el, c| el.bg(with_alpha(c, 0.1)).border_t_1().border_color(with_alpha(c, 0.18)))
            .text_size(px(12.0))
            .text_color(theme.v1.muted_foreground)
            .child(
                canvas(
                    move |bounds, window, _| {
                        let w = f32::from(bounds.size.width);
                        if (width_cell.get() - w).abs() > 0.5 {
                            width_cell.set(w);
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(left)
            .child(right)
            .into_any_element()
    }

    fn render_editor_more_menu(&self, tier: u8, has_sql: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let (conn_id, database, _) = self.query_tab_context();
        let conn = conn_id.as_deref().and_then(|id| self.connections.iter().find(|c| c.id == id));
        let db_type = conn.map(|c| c.db_type);
        let has_db = database.as_deref().is_some_and(|d| !d.is_empty());
        let is_default_db = conn.zip(database.as_deref()).is_some_and(|(c, d)| is_default_database(c, d));
        let explain_analyze_ok = db_type.is_some_and(|d| is_one_of(d, &["dameng", "postgres", "sqlserver"]));
        let semantic_ok = db_type.is_none_or(|d| !is_one_of(d, &["redis", "victoriametrics", "salesforce"]));
        let insert_hints_ok = db_type.is_none_or(|d| {
            !is_one_of(d, &["redis", "mongodb", "elasticsearch", "easysearch", "meilisearch", "solr", "couchdb", "victoriametrics", "salesforce"])
        });

        // shadcn `DropdownMenuItem`: `gap-1.5 rounded-md px-1.5 py-1 text-sm`, `h-3.5` icons;
        // checkbox items reserve `pr-8` for the check indicator.
        let item = move |id: &'static str, icon_name: Option<&'static str>, label: &'static str, enabled: bool, checked: Option<bool>| {
            div()
                .id(id)
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(6.0))
                .py(px(4.0))
                .when(checked.is_some(), |el| el.pr(px(32.0)))
                .rounded(theme.r_md())
                .text_size(px(14.0))
                .line_height(px(20.0))
                .whitespace_nowrap()
                .when(!enabled, |el| el.opacity(0.5))
                .when(enabled, |el| el.hover(move |s| s.bg(theme.v1.accent).text_color(theme.v1.accent_foreground)))
                .when_some(icon_name, |el, name| el.child(lucide(name, 14.0, theme.v1.muted_foreground)))
                .child(label)
                .when(checked == Some(true), |el| {
                    el.child(div().absolute().right(px(8.0)).child(lucide("check", 16.0, theme.v1.foreground)))
                })
        };
        let keyword_label = if self.prefs.sql_uppercase_keywords { "Use lower-case SQL keywords" } else { "Use upper-case SQL keywords" };
        let keyword_glyph = if self.prefs.sql_uppercase_keywords { "a" } else { "A" };

        menu_surface(&theme)
            .id("editor-more-menu")
            .min_w(px(224.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(item("etm-compress", Some("minimize-2"), "Compress SQL", has_sql, None).on_click(cx.listener(move |this, _, _, cx| {
                this.editor_popover = None;
                if has_sql {
                    this.with_active_editor(cx, |ed, cx| ed.compress_current_sql(cx));
                }
                cx.notify();
            })))
            .child(item("etm-fold", Some("fold-vertical"), "Fold all", false, None))
            .child(item("etm-unfold", Some("unfold-vertical"), "Unfold all", false, None))
            .child(
                div()
                    .id("etm-keyword-case")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(theme.r_md())
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .whitespace_nowrap()
                    .hover(move |s| s.bg(theme.v1.accent).text_color(theme.v1.accent_foreground))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(16.0))
                            .font_family("Menlo")
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(keyword_glyph),
                    )
                    .child(keyword_label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor_popover = None;
                        this.toggle_keyword_case(cx);
                    })),
            )
            .child(item("etm-wrap", Some("text-wrap"), "Word wrap", true, Some(self.prefs.word_wrap)).on_click(cx.listener(|this, _, _, cx| {
                this.toggle_editor_word_wrap(cx);
            })))
            .when(semantic_ok, |el| {
                el.child(
                    item("etm-semantic", Some("spell-check-2"), "SQL semantic diagnostics", true, Some(self.prefs.v1_semantic_diagnostics)).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.prefs.v1_semantic_diagnostics = !this.prefs.v1_semantic_diagnostics;
                            this.persist_v1_settings(cx);
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(item("etm-open-sql", Some("folder-open"), "Open SQL file", true, None).on_click(cx.listener(|this, _, _, cx| {
                this.editor_popover = None;
                this.open_sql_file_from_disk(cx);
                cx.notify();
            })))
            .child(item("etm-import-archive", Some("download"), "Import Result Archive", false, None))
            .child(item("etm-paste-in", Some("clipboard-paste"), "ExPaste: paste as IN condition", false, None))
            .child(item("etm-multi-exec", Some("circle-play"), "Multi-db execute", false, None))
            .when(insert_hints_ok, |el| {
                el.child(
                    item("etm-insert-hints", Some("between-vertical-start"), "Show INSERT value column hints", true, Some(self.prefs.v1_insert_value_hints))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.prefs.v1_insert_value_hints = !this.prefs.v1_insert_value_hints;
                            this.persist_v1_settings(cx);
                            cx.notify();
                        })),
                )
            })
            .when(tier >= 2, |el| {
                el.child(item("etm-format", Some("text-align-start"), "Format SQL", has_sql, None).on_click(cx.listener(move |this, _, _, cx| {
                    this.editor_popover = None;
                    if has_sql {
                        this.with_active_editor(cx, |ed, cx| ed.format_current_sql(cx));
                    }
                    cx.notify();
                })))
                .when(has_db, |el| {
                    el.child(item("etm-clear-db", Some("x"), "Clear database", true, None).on_click(cx.listener(|this, _, _, cx| {
                        this.pick_database(None, cx);
                    })))
                    .child(
                        item("etm-default-db", is_default_db.then_some("check"), if is_default_db { "Default" } else { "Set Default" }, true, None)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.editor_popover = None;
                                let (_, db, _) = this.query_tab_context();
                                this.set_connection_default_database(if is_default_db { None } else { db }, cx);
                            })),
                    )
                })
            })
            .when(tier >= 3 && explain_analyze_ok, |el| {
                el.child(item("etm-explain-mode", None, "EXPLAIN ANALYZE", true, Some(self.explain_analyze)).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.explain_analyze = !this.explain_analyze;
                        cx.notify();
                    },
                )))
            })
            .into_any_element()
    }

    /// `SearchableSelect` / `ConnectionTreeSelect` popover: `rounded-md border bg-popover p-1.5
    /// shadow-md` card, an `h-6` search box, then `h-8 px-2 text-sm` options with a check slot.
    fn render_picker_popover(&self, picker: EditorPopover, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let (conn_id, database, schema) = self.query_tab_context();
        let query = self.picker_search.read(cx).value().trim().to_lowercase();
        let matches = |s: &str| query.is_empty() || s.to_lowercase().contains(&query);

        // (value, label, logo key) rows.
        let (rows, selected, loading, width): (Vec<(String, String, Option<&'static str>)>, Option<String>, bool, f32) = match picker {
            EditorPopover::Connection => (
                self.connections
                    .iter()
                    .filter(|c| matches(&c.name))
                    .map(|c| (c.id.clone(), c.name.clone(), Some(db_logo_key_for_config(c))))
                    .collect(),
                conn_id.clone(),
                false,
                384.0,
            ),
            EditorPopover::Database => {
                let cid = conn_id.clone().unwrap_or_default();
                let mut options = self.database_options(&cid);
                if options.is_empty() {
                    options.extend(database.clone().filter(|d| !d.is_empty()));
                }
                (
                    options.into_iter().filter(|d| matches(d)).map(|d| (d.clone(), d, None)).collect(),
                    database.clone(),
                    self.tree.loading_conns.contains(&cid),
                    240.0,
                )
            }
            EditorPopover::Schema | EditorPopover::More => {
                let cid = conn_id.clone().unwrap_or_default();
                let db = database.clone().unwrap_or_default();
                let mut options = self.schema_options(&cid, &db);
                if options.is_empty() {
                    options.extend(schema.clone().filter(|s| !s.is_empty()));
                }
                let loading = self.tree.nodes.get(&format!("{cid}:{db}")).is_some_and(|n| n.loading) || self.tree.loading_conns.contains(&cid);
                (options.into_iter().filter(|s| matches(s)).map(|s| (s.clone(), s, None)).collect(), schema.clone(), loading, 240.0)
            }
        };
        let placeholder_empty = if loading { "Loading..." } else { "No matches" };

        let list = div()
            .id("etb-picker-list")
            .flex()
            .flex_col()
            .max_h(px(256.0))
            .overflow_y_scroll()
            .py(px(4.0))
            .when(rows.is_empty(), |el| {
                el.child(div().px(px(8.0)).py(px(8.0)).text_size(px(14.0)).text_color(theme.v1.muted_foreground).child(placeholder_empty))
            })
            .children(rows.into_iter().enumerate().map(|(ix, (value, label, logo))| {
                let is_selected = selected.as_deref() == Some(value.as_str());
                div()
                    .id(("etb-picker-row", ix))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(32.0))
                    .w_full()
                    .min_w(px(0.0))
                    .px(px(8.0))
                    .rounded(theme.r_md())
                    .text_size(px(14.0))
                    .text_color(theme.v1.popover_foreground)
                    .hover(move |s| s.bg(theme.v1.accent).text_color(theme.v1.accent_foreground))
                    .child(div().size(px(14.0)).flex_shrink_0().when(is_selected, |el| el.child(lucide("check", 14.0, theme.v1.foreground))))
                    .when_some(logo, |el, key| el.child(database_icon(key, 14.0)))
                    .child(div().min_w(px(0.0)).flex_1().truncate().child(SharedString::from(label)))
                    .on_click(cx.listener(move |this, _, _, cx| match picker {
                        EditorPopover::Connection => this.pick_connection(value.clone(), cx),
                        EditorPopover::Database => this.pick_database(Some(value.clone()), cx),
                        _ => this.pick_schema(Some(value.clone()), cx),
                    }))
            }));

        let card = div()
            .id("etb-picker-card")
            .flex()
            .flex_col()
            .w(px(width))
            .p(px(6.0))
            .rounded(theme.r_md())
            .border_1()
            .border_color(theme.v1.border)
            .bg(theme.v1.popover)
            .shadow_md()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(24.0))
                    .pl(px(24.0))
                    .pr(px(8.0))
                    .rounded(theme.r_md())
                    .border_1()
                    .border_color(theme.v1.border)
                    .bg(theme.v1.background)
                    .text_size(px(14.0))
                    .child(div().absolute().left(px(8.0)).top(px(5.0)).child(lucide("search", 12.0, theme.v1.muted_foreground)))
                    .child(div().flex_1().min_w(px(0.0)).child(self.picker_search.clone())),
            )
            .child(list);

        div()
            .absolute()
            .top(px(28.0))
            .right(px(0.0))
            .child(deferred(anchored().snap_to_window_with_margin(px(8.0)).child(card)).with_priority(10))
            .into_any_element()
    }
}
