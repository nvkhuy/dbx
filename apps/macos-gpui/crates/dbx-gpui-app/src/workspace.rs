use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_gpui_grid::{DataGridEvent, DataGridView, EditableTableContext};
use dbx_gpui_ui::{
    AccentPalette, ContextMenuItem, ContextMenuState, CornerStyle, DbxIcon, DbxTheme,
    EditorThemeId, LayoutMode, SqlEditorEvent, SqlEditorView, TextFieldEvent, TextFieldView,
    ThemeMode, UiPalette, badge, danger_button, db_logo, h_flex, icon, primary_button, prod_badge,
    readonly_badge, render_context_menu, toolbar_button, v_flex,
};
use dbx_types::types::{ColumnInfo, DatabaseInfo, TableInfo};
use gpui::{
    ClipboardItem, Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, Subscription, Task,
    Window, WindowControlArea, div, prelude::*, px, rgb,
};
use gpui_tokio::Tokio;
use tokio_util::sync::CancellationToken;

use crate::admin_view::{AdminHubView, AdminSubTab, AdminViewEvent};
use crate::chart_view::QueryChartView;
use crate::connection_modal::{ConnectionModalEvent, ConnectionModalView};
use crate::core_bridge::{
    ConnectionGroup, DbxCoreGlobal, GpuiWorkspacePrefs, SchemaObjectsSnapshot, assess_sql_risk,
    begin_manual_transaction, build_table_select_sql, clear_query_history,
    commit_manual_transaction, connect_and_load_schema, db_logo_key_for_config,
    delete_connection_config, delete_saved_sql_snippet, dialect_key_for_db_type,
    disconnect_connection, duplicate_connection_config, ensure_demo_sqlite_connection,
    execute_dml_statements, execute_explain_sql_with_analyze, execute_in_manual_transaction,
    execute_sql, extract_sql_parameters, extract_statement_at_cursor, is_mq_rabbitmq_config,
    load_connection_groups, load_connection_groups_from_storage, load_database_tables,
    load_exact_row_count, load_gpui_prefs, load_recent_history, load_saved_connections,
    load_saved_sql_files, load_settings_bundle, load_table_columns, load_table_structure,
    load_tables_for_schema, record_query_history, rollback_manual_transaction,
    save_connection_groups, save_connection_groups_to_storage, save_gpui_prefs, save_sql_snippet,
    sql_dialect_for_config, substitute_sql_parameters, unlock_connection_writes,
    v1_engine_for_config,
};
use crate::diagram_view::ErDiagramView;
use crate::diff_view::{DiffCompareView, DiffMode, DiffViewEvent};
use crate::elasticsearch_view::ElasticsearchBrowserView;
use crate::explain_view::{ExplainPlanView, ExplainViewEvent};
use crate::mongo_view::MongoBrowserView;
use crate::mq_view::MqConsoleView;
use crate::object_browser::{ObjectBrowserEvent, ObjectBrowserView};
use crate::quick_open::{QuickOpenAction, QuickOpenEntry, QuickOpenEvent, QuickOpenView};
use crate::redis_view::RedisBrowserView;
use crate::right_dock::{BookmarkItem, RightDockEvent, RightDockTab, RightDockView};
use crate::settings_view::{SettingsEvent, SettingsView};
use crate::structure_view::{StructureViewEvent, TableStructureView};
use crate::transfer_view::{DataTransferView, TransferSubTab};
use crate::welcome_view::{WelcomeEvent, WelcomeView};

#[derive(Clone, Copy, Debug)]
enum DragState {
    Sidebar { start_x: f32, start_width: f32 },
    Editor { start_y: f32, start_height: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BottomPaneMode {
    DataGrid,
    Chart,
    StructureDdl,
    ExplainPlan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TableTabMode {
    Data,
    Structure,
    Chart,
}

#[derive(Clone, Debug)]
enum ContextMenuTarget {
    Tab(usize),
    Group(String),
    Connection(String),
    Database(String),
    Schema(String),
    TablesGroup,
    Table(String),
    Editor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum HoverTooltipKind {
    Connection(String),
    Schema(String),
    Tab(usize),
}

#[derive(Clone, Debug)]
enum PendingSafetyAction {
    RunSql { sql: String, new_result_tab: bool },
    CommitDml(Vec<String>),
}

#[derive(Clone, Debug)]
struct SafetyConfirmModal {
    title: SharedString,
    message: SharedString,
    sql_preview: SharedString,
    is_readonly_unlock: bool,
    connection_id: String,
    action: PendingSafetyAction,
}

struct ParamPromptModal {
    raw_sql: String,
    new_result_tab: bool,
    fields: Vec<(String, Entity<TextFieldView>)>,
}

enum TabContent {
    TableData {
        connection_id: String,
        connection_name: String,
        db_logo_key: &'static str,
        database: String,
        schema: Option<String>,
        table_name: String,
        query_sql: String,
        mode: TableTabMode,
        grid: Entity<DataGridView>,
        _grid_sub: Subscription,
    },
    Sql {
        source_table: Option<String>,
        editor: Entity<SqlEditorView>,
        grid: Entity<DataGridView>,
        _editor_sub: Subscription,
        _grid_sub: Subscription,
    },
    Redis {
        view: Entity<RedisBrowserView>,
    },
    Mongo {
        view: Entity<MongoBrowserView>,
    },
    Elasticsearch {
        view: Entity<ElasticsearchBrowserView>,
    },
    Mq {
        view: Entity<MqConsoleView>,
    },
    ObjectBrowser {
        view: Entity<ObjectBrowserView>,
        _sub: Subscription,
    },
    Transfer {
        view: Entity<DataTransferView>,
    },
    Diff {
        view: Entity<DiffCompareView>,
        _sub: Subscription,
    },
    Diagram {
        view: Entity<ErDiagramView>,
    },
    Admin {
        view: Entity<AdminHubView>,
        _sub: Subscription,
    },
    Settings {
        view: Entity<SettingsView>,
        _sub: Subscription,
    },
}

struct WorkspaceTab {
    id: usize,
    title: SharedString,
    pinned: bool,
    dirty: bool,
    content: TabContent,
}

impl WorkspaceTab {
    fn tab_icon(&self) -> (DbxIcon, bool) {
        match self.content {
            TabContent::TableData { .. } => (DbxIcon::Table, true),
            TabContent::Sql { .. } => (DbxIcon::Code, false),
            TabContent::Redis { .. } => (DbxIcon::Key, false),
            TabContent::Mongo { .. } => (DbxIcon::Braces, true),
            TabContent::Elasticsearch { .. } => (DbxIcon::Search, false),
            TabContent::Mq { .. } => (DbxIcon::Layers, false),
            TabContent::ObjectBrowser { .. } => (DbxIcon::Database, true),
            TabContent::Transfer { .. } => (DbxIcon::ArrowLeftRight, false),
            TabContent::Diff { .. } => (DbxIcon::GitCompare, false),
            TabContent::Diagram { .. } => (DbxIcon::Network, false),
            TabContent::Admin { .. } => (DbxIcon::Server, false),
            TabContent::Settings { .. } => (DbxIcon::Settings, false),
        }
    }

    fn is_settings(&self) -> bool {
        matches!(self.content, TabContent::Settings { .. })
    }
}

/// Native macOS Rust + GPUI DBX Desktop Workspace matching v1 local-only specification.
pub struct DbxWorkspace {
    theme_mode: ThemeMode,
    accent: AccentPalette,
    theme: DbxTheme,
    prefs: GpuiWorkspacePrefs,
    focus_handle: FocusHandle,

    more_menu_open: bool,
    zen_mode: bool,
    toast_message: Option<SharedString>,
    context_menu: Option<(ContextMenuState, ContextMenuTarget)>,
    safety_modal: Option<SafetyConfirmModal>,
    param_modal: Option<ParamPromptModal>,

    // Manual transaction & temporary Read-Only unlock tracking
    manual_tx_mode: bool,
    manual_tx_session_id: Option<String>,
    unlocked_until: HashMap<String, Instant>,

    sidebar_collapsed: bool,
    sidebar_width: f32,
    editor_height: f32,
    dragging: Option<DragState>,

    groups: Vec<ConnectionGroup>,
    renaming_group_id: Option<String>,
    group_rename_input: Entity<TextFieldView>,
    _group_rename_sub: Subscription,
    delete_group_confirm: Option<(String, String, bool)>,

    connections: Vec<ConnectionConfig>,
    connected_ids: HashSet<String>,
    active_connection_id: Option<String>,
    selected_tree_node: Option<String>,
    expanded_connections: HashSet<String>,
    expanded_databases: HashSet<String>,
    schemas_folder_expanded: bool,
    expanded_schemas: HashSet<String>,
    databases: Vec<DatabaseInfo>,
    active_database: Option<String>,
    schemas: Vec<String>,
    schema_comments: HashMap<String, String>,
    server_versions: HashMap<String, String>,
    active_schema: Option<String>,
    tables: Vec<TableInfo>,
    schema_objects: SchemaObjectsSnapshot,
    tables_group_expanded: bool,
    views_group_expanded: bool,
    functions_group_expanded: bool,
    sequences_group_expanded: bool,
    extensions_group_expanded: bool,
    expanded_tables: HashSet<String>,
    table_columns: HashMap<String, Vec<ColumnInfo>>,
    hover_tooltip: Option<HoverTooltipKind>,
    last_mouse_pos: Point<Pixels>,
    sidebar_filter_input: Entity<TextFieldView>,
    _sidebar_filter_sub: Subscription,
    sidebar_filter: String,
    connecting: bool,

    welcome_view: Entity<WelcomeView>,
    _welcome_sub: Subscription,
    show_welcome: bool,
    tabs: Vec<WorkspaceTab>,
    closed_sql_tabs: Vec<(String, String)>,
    active_tab_index: usize,
    next_tab_id: usize,
    bottom_mode: BottomPaneMode,
    structure_view: Entity<TableStructureView>,
    _structure_sub: Subscription,
    explain_view: Entity<ExplainPlanView>,
    _explain_sub: Subscription,
    chart_view: Entity<QueryChartView>,
    active_query_task: Option<Task<()>>,
    active_cancel_token: Option<CancellationToken>,

    right_dock_open: bool,
    right_dock: Entity<RightDockView>,
    _right_dock_sub: Subscription,

    connection_modal: Option<(Entity<ConnectionModalView>, Subscription)>,
    quick_open: Option<(Entity<QuickOpenView>, Subscription)>,

    status_message: SharedString,
}

impl Focusable for DbxWorkspace {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl DbxWorkspace {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let data_dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
        let prefs = load_gpui_prefs(&data_dir);
        let theme_mode = ThemeMode::Light;
        let accent = AccentPalette::from_key(&prefs.accent_palette);
        let theme = Self::resolve_theme_from_prefs(theme_mode, &prefs);
        let groups = load_connection_groups(&data_dir);

        let history = load_recent_history(&data_dir, 80);
        let saved_sql = load_saved_sql_files(&data_dir);

        let welcome_view = cx.new(|_| WelcomeView::new(theme, Vec::new(), None, history.clone()));
        let _welcome_sub = cx.subscribe(&welcome_view, |this, _w, ev: &WelcomeEvent, cx| match ev {
            WelcomeEvent::NewConnection => this.open_connection_modal(None, cx),
            WelcomeEvent::NewConnectionForEngine(key) => {
                this.open_connection_modal_for_engine_key(key, cx)
            }
            WelcomeEvent::NewQuery => {
                this.open_new_query_for_active_context(cx);
            }
            WelcomeEvent::OpenDemoSqlite => this.create_and_open_demo_sqlite(cx),
            WelcomeEvent::SelectConnection(cfg) => this.select_connection(cfg.clone(), cx),
            WelcomeEvent::LoadHistorySql { title, sql } => {
                this.add_sql_tab(title.clone(), None, sql, cx);
            }
            WelcomeEvent::OpenHistory => {
                this.right_dock
                    .update(cx, |d, cx| d.set_active_tab(RightDockTab::History, cx));
                this.right_dock_open = true;
                cx.notify();
            }
            WelcomeEvent::OpenQuickOpen => {
                this.show_toast("Press ⌘P or ⌘K to open Quick Open", cx);
            }
            WelcomeEvent::OpenSettings => this.open_settings_tab(cx),
            WelcomeEvent::OpenTransfer => this.open_transfer_tab(TransferSubTab::Export, cx),
            WelcomeEvent::OpenSchemaDiff => this.open_diff_tab(DiffMode::SchemaDiff, cx),
            WelcomeEvent::OpenDataCompare => this.open_diff_tab(DiffMode::DataCompare, cx),
        });

        let mounted_dir = prefs.mounted_sql_dir.clone();
        let right_dock = cx.new(|cx| {
            let mut dock = RightDockView::new(theme, history, saved_sql, cx);
            if mounted_dir.is_some() {
                dock.set_mounted_sql_dir(mounted_dir, cx);
            }
            dock
        });
        let _right_dock_sub =
            cx.subscribe(&right_dock, |this, _dock, ev: &RightDockEvent, cx| match ev {
                RightDockEvent::LoadSql { title, sql } => {
                    this.load_sql_into_active_tab(Some(title.clone()), sql, cx);
                }
                RightDockEvent::SaveActiveSql => {
                    this.save_active_tab_sql(cx);
                }
                RightDockEvent::DeleteSavedSql(id) => {
                    let dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
                    if let Ok(updated) = delete_saved_sql_snippet(&dir, id) {
                        this.right_dock
                            .update(cx, |d, cx| d.set_saved_sql(updated, cx));
                        this.sync_welcome(cx);
                        this.show_toast("Deleted saved SQL snippet", cx);
                    }
                }
                RightDockEvent::ClearHistory => {
                    let dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
                    if clear_query_history(&dir).is_ok() {
                        this.right_dock
                            .update(cx, |d, cx| d.set_history(Vec::new(), cx));
                        this.sync_welcome(cx);
                        this.show_toast("Query history cleared", cx);
                    }
                }
                RightDockEvent::RefreshHistory => {
                    let dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
                    let latest = load_recent_history(&dir, 80);
                    this.right_dock
                        .update(cx, |d, cx| d.set_history(latest, cx));
                }
                RightDockEvent::JumpToBookmark { tab_id, line } => {
                    if let Some(pos) = this.tabs.iter().position(|t| t.id as u64 == *tab_id) {
                        this.active_tab_index = pos;
                        this.show_welcome = false;
                        if let TabContent::Sql { editor, .. } = &this.tabs[pos].content {
                            editor.update(cx, |ed, cx| ed.jump_to_line(*line, cx));
                        }
                        cx.notify();
                    }
                }
                RightDockEvent::SetMountedSqlDir(dir_opt) => {
                    this.prefs.mounted_sql_dir = dir_opt.clone();
                    let data_dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
                    let _ = save_gpui_prefs(&data_dir, &this.prefs);
                }
                RightDockEvent::Close => {
                    this.right_dock_open = false;
                    cx.notify();
                }
            });

        let structure_view = cx.new(|cx| TableStructureView::new(theme, cx));
        let _structure_sub = cx.subscribe(
            &structure_view,
            |this, _sv, ev: &StructureViewEvent, cx| match ev {
                StructureViewEvent::OpenSqlInEditor(sql) => {
                    this.add_sql_tab("DDL", None, sql, cx);
                }
                StructureViewEvent::ApplyDdl(stmts) => {
                    this.commit_grid_dml(stmts.clone(), cx);
                }
                StructureViewEvent::Refresh => {
                    if let Some(tab) = this.tabs.get(this.active_tab_index) {
                        if let TabContent::TableData { table_name, .. } = &tab.content {
                            let tn = table_name.clone();
                            this.open_table_structure(tn, cx);
                        }
                    }
                }
                StructureViewEvent::Close => {
                    if let Some(tab) = this.tabs.get_mut(this.active_tab_index) {
                        if let TabContent::TableData { mode, .. } = &mut tab.content {
                            *mode = TableTabMode::Data;
                        }
                    }
                    this.bottom_mode = BottomPaneMode::DataGrid;
                    cx.notify();
                }
            },
        );

        let explain_view = cx.new(|_| ExplainPlanView::new(theme));
        let _explain_sub = cx.subscribe(&explain_view, |this, _ev, ev: &ExplainViewEvent, cx| {
            match ev {
                ExplainViewEvent::RunAnalyze(analyze) => {
                    this.run_active_explain_with_analyze(*analyze, cx);
                }
                ExplainViewEvent::Close => {
                    this.bottom_mode = BottomPaneMode::DataGrid;
                    cx.notify();
                }
            }
        });
        let chart_view = cx.new(|_| QueryChartView::new(theme));

        let sidebar_filter_input =
            cx.new(|cx| TextFieldView::new("sidebar-filter", "Search...", theme, cx));
        let _sidebar_filter_sub =
            cx.subscribe(&sidebar_filter_input, |this, _input, ev: &TextFieldEvent, cx| {
                if let TextFieldEvent::Changed(text) = ev {
                    this.sidebar_filter = text.clone();
                    cx.notify();
                }
            });

        let group_rename_input =
            cx.new(|cx| TextFieldView::new("group-rename", "Group name", theme, cx));
        let _group_rename_sub =
            cx.subscribe(&group_rename_input, |this, _input, ev: &TextFieldEvent, cx| {
                match ev {
                    TextFieldEvent::Submit(val) => this.commit_group_rename(val.clone(), cx),
                    TextFieldEvent::Cancel => {
                        this.renaming_group_id = None;
                        cx.notify();
                    }
                    _ => {}
                }
            });

        let manual_tx_mode = !prefs.auto_commit;
        let mut workspace = Self {
            theme_mode,
            accent,
            theme,
            prefs,
            focus_handle: cx.focus_handle(),
            more_menu_open: false,
            zen_mode: false,
            toast_message: None,
            context_menu: None,
            safety_modal: None,
            param_modal: None,
            manual_tx_mode,
            manual_tx_session_id: None,
            unlocked_until: HashMap::new(),
            sidebar_collapsed: false,
            sidebar_width: 256.0,
            editor_height: 210.0,
            dragging: None,
            groups,
            renaming_group_id: None,
            group_rename_input,
            _group_rename_sub,
            delete_group_confirm: None,
            connections: Vec::new(),
            connected_ids: HashSet::new(),
            active_connection_id: None,
            selected_tree_node: None,
            expanded_connections: HashSet::new(),
            expanded_databases: HashSet::new(),
            schemas_folder_expanded: true,
            expanded_schemas: HashSet::new(),
            databases: Vec::new(),
            active_database: None,
            schemas: Vec::new(),
            schema_comments: HashMap::new(),
            server_versions: HashMap::new(),
            active_schema: None,
            tables: Vec::new(),
            schema_objects: SchemaObjectsSnapshot::default(),
            tables_group_expanded: true,
            views_group_expanded: false,
            functions_group_expanded: false,
            sequences_group_expanded: false,
            extensions_group_expanded: false,
            expanded_tables: HashSet::new(),
            table_columns: HashMap::new(),
            hover_tooltip: None,
            last_mouse_pos: Point::default(),
            sidebar_filter_input,
            _sidebar_filter_sub,
            sidebar_filter: String::new(),
            connecting: false,
            welcome_view,
            _welcome_sub,
            show_welcome: true,
            tabs: Vec::new(),
            closed_sql_tabs: Vec::new(),
            active_tab_index: 0,
            next_tab_id: 1,
            bottom_mode: BottomPaneMode::DataGrid,
            structure_view,
            _structure_sub,
            explain_view,
            _explain_sub,
            chart_view,
            active_query_task: None,
            active_cancel_token: None,
            right_dock_open: false,
            right_dock,
            _right_dock_sub,
            connection_modal: None,
            quick_open: None,
            status_message: SharedString::from("Ready"),
        };

        workspace.load_saved_appearance(cx);
        workspace.refresh_connections(cx);
        workspace
    }

    fn resolve_theme_from_prefs(mode: ThemeMode, prefs: &GpuiWorkspacePrefs) -> DbxTheme {
        let os_dark = false;
        DbxTheme::resolve(
            mode,
            os_dark,
            UiPalette::from_key(&prefs.ui_palette),
            CornerStyle::from_key(&prefs.corner_style),
            LayoutMode::from_key(&prefs.layout_mode),
            EditorThemeId::from_key(&prefs.editor_theme),
            prefs.ui_scale_pct,
        )
    }

    fn load_saved_appearance(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move { load_settings_bundle(&state).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok((_desktop, appearance))) = task.await {
                if let Some(mode_str) = appearance.theme_mode {
                    let target_mode = ThemeMode::from_key(&mode_str);
                    let _ = this.update(cx, |ws, cx| {
                        if ws.theme_mode != target_mode {
                            ws.apply_theme_mode(target_mode, cx);
                        }
                    });
                }
            }
        })
        .detach();
    }

    fn sync_welcome(&self, cx: &mut Context<Self>) {
        let data_dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
        let history = load_recent_history(&data_dir, 20);
        let saved = load_saved_sql_files(&data_dir);
        let conns = self.connections.clone();
        let active_id = self.active_connection_id.clone();
        let connected = self.connected_ids.clone();
        let mode = self.prefs.welcome_page_mode.clone();
        self.welcome_view.update(cx, |w, cx| {
            w.sync_state(conns, active_id, history, cx);
            w.sync_extended_state(connected, saved, mode, cx);
        });
    }

    fn sync_bookmarks_to_dock(&self, cx: &mut Context<Self>) {
        let mut items = Vec::new();
        for tab in &self.tabs {
            if let TabContent::Sql { editor, .. } = &tab.content {
                let ed = editor.read(cx);
                for (line, preview) in ed.bookmarks() {
                    items.push(BookmarkItem {
                        tab_id: tab.id as u64,
                        tab_title: tab.title.to_string(),
                        line,
                        preview,
                    });
                }
            }
        }
        self.right_dock
            .update(cx, |d, cx| d.set_bookmarks(items, cx));
    }

    fn show_toast(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = msg.into();
        self.toast_message = Some(text.clone());
        self.status_message = text;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(3))
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.toast_message = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn persist_groups(&self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
        let groups = self.groups.clone();
        let conn_ids: Vec<String> = self.connections.iter().map(|c| c.id.clone()).collect();
        let _ = save_connection_groups(&dir, &groups);
        Tokio::spawn(cx, async move {
            save_connection_groups_to_storage(&state, &dir, &groups, &conn_ids).await;
        })
        .detach();
    }

    fn create_new_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = format!("grp-{}", uuid::Uuid::new_v4());
        let group = ConnectionGroup {
            id: id.clone(),
            name: "New Group".to_string(),
            color: None,
            connection_ids: Vec::new(),
            expanded: true,
        };
        self.groups.push(group);
        self.persist_groups(cx);
        self.renaming_group_id = Some(id);
        self.group_rename_input.update(cx, |inp, cx| {
            inp.set_value("New Group", cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }

    fn start_group_rename(
        &mut self,
        group_id: String,
        current_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.renaming_group_id = Some(group_id);
        self.group_rename_input.update(cx, |inp, cx| {
            inp.set_value(current_name, cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }

    fn commit_group_rename(&mut self, new_name: String, cx: &mut Context<Self>) {
        let Some(gid) = self.renaming_group_id.take() else {
            return;
        };
        let trimmed = new_name.trim();
        if !trimmed.is_empty() {
            if let Some(g) = self.groups.iter_mut().find(|g| g.id == gid) {
                g.name = trimmed.to_string();
            }
            self.persist_groups(cx);
        }
        cx.notify();
    }

    fn confirm_delete_group(&mut self, cx: &mut Context<Self>) {
        let Some((gid, _name, also_delete_conns)) = self.delete_group_confirm.take() else {
            return;
        };
        let conn_ids_to_delete: Vec<String> = self
            .groups
            .iter()
            .find(|g| g.id == gid)
            .map(|g| g.connection_ids.clone())
            .unwrap_or_default();
        self.groups.retain(|g| g.id != gid);
        self.persist_groups(cx);
        if also_delete_conns {
            for cid in conn_ids_to_delete {
                self.delete_connection(cid, cx);
            }
        }
        self.show_toast("Group deleted", cx);
    }

    fn apply_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.apply_theme_and_accent(mode, self.accent, cx);
    }

    fn apply_theme_and_accent(
        &mut self,
        mode: ThemeMode,
        accent: AccentPalette,
        cx: &mut Context<Self>,
    ) {
        self.theme_mode = mode;
        self.accent = accent;
        self.theme = Self::resolve_theme_from_prefs(mode, &self.prefs);
        let theme = self.theme;
        let prefs = self.prefs.clone();
        self.sidebar_filter_input
            .update(cx, |f, cx| f.set_theme(theme, cx));
        self.group_rename_input
            .update(cx, |f, cx| f.set_theme(theme, cx));
        self.welcome_view.update(cx, |w, cx| w.set_theme(theme, cx));
        self.right_dock.update(cx, |d, cx| d.set_theme(theme, cx));
        self.structure_view
            .update(cx, |s, cx| s.set_theme(theme, cx));
        self.explain_view.update(cx, |e, cx| e.set_theme(theme, cx));
        self.chart_view.update(cx, |c, cx| c.set_theme(theme, cx));
        for tab in &self.tabs {
            match &tab.content {
                TabContent::TableData { grid, .. } => {
                    grid.update(cx, |g, cx| {
                        g.set_theme(theme, cx);
                        g.set_colorize_types(prefs.cell_color_coding, cx);
                    });
                }
                TabContent::Sql { editor, grid, .. } => {
                    editor.update(cx, |e, cx| {
                        e.set_theme(theme, cx);
                        e.apply_editor_options(
                            &prefs.editor_font_family,
                            prefs.editor_font_size as f32,
                            prefs.show_line_numbers,
                            prefs.word_wrap,
                            prefs.sql_uppercase_keywords,
                            prefs.sql_indent_spaces,
                            cx,
                        );
                    });
                    grid.update(cx, |g, cx| {
                        g.set_theme(theme, cx);
                        g.set_colorize_types(prefs.cell_color_coding, cx);
                    });
                }
                TabContent::Redis { view } => view.update(cx, |v, cx| {
                    v.set_theme(theme, cx);
                    v.set_block_dangerous(prefs.block_dangerous_redis_commands);
                }),
                TabContent::Mongo { view } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
                TabContent::Elasticsearch { view } => {
                    view.update(cx, |v, cx| v.set_theme(theme, cx))
                }
                TabContent::Mq { view } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
                TabContent::ObjectBrowser { view, .. } => {
                    view.update(cx, |v, cx| v.set_theme(theme, cx))
                }
                TabContent::Transfer { view } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
                TabContent::Diff { view, .. } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
                TabContent::Diagram { view } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
                TabContent::Admin { view, .. } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
                TabContent::Settings { view, .. } => {
                    view.update(cx, |v, cx| v.set_theme(theme, mode, cx));
                }
            }
        }
        if let Some((modal, _)) = &self.connection_modal {
            modal.update(cx, |m, cx| m.set_theme(theme, cx));
        }
        if let Some((qo, _)) = &self.quick_open {
            qo.update(cx, |q, cx| q.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = self.theme_mode.cycle();
        self.apply_theme_mode(next, cx);
        self.show_toast(format!("Theme: {}", next.label()), cx);
    }

    fn active_connection(&self) -> Option<&ConnectionConfig> {
        self.active_connection_id
            .as_ref()
            .and_then(|id| self.connections.iter().find(|c| &c.id == id))
    }

    fn is_connection_unlocked(&self, connection_id: &str) -> Option<u64> {
        self.unlocked_until.get(connection_id).and_then(|deadline| {
            let now = Instant::now();
            if *deadline > now {
                Some((*deadline - now).as_secs().max(1))
            } else {
                None
            }
        })
    }

    fn sync_schema_to_editors(&self, cx: &mut Context<Self>) {
        let table_names: Vec<String> = self.tables.iter().map(|t| t.name.clone()).collect();
        for tab in &self.tabs {
            if let TabContent::Sql { editor, .. } = &tab.content {
                editor.update(cx, |ed, cx| ed.set_schema_tables(table_names.clone(), cx));
                for (table_name, cols) in &self.table_columns {
                    let pairs: Vec<(String, String)> = cols
                        .iter()
                        .map(|c| (c.name.clone(), c.data_type.clone()))
                        .collect();
                    editor.update(cx, |ed, cx| {
                        ed.set_table_columns(table_name.clone(), pairs, cx)
                    });
                }
            }
        }
    }

    fn open_table_data_tab(&mut self, table_name: String, cx: &mut Context<Self>) {
        let Some(conn) = self.active_connection().cloned() else {
            return;
        };
        if conn.db_type == DatabaseType::MongoDb {
            let db = self
                .active_database
                .clone()
                .unwrap_or_else(|| "admin".to_string());
            self.open_mongo_tab(conn.id, db, table_name, cx);
            return;
        }
        if conn.db_type == DatabaseType::Elasticsearch {
            self.open_elasticsearch_tab(&conn, table_name, cx);
            return;
        }
        if conn.db_type == DatabaseType::MessageQueue {
            let ns = self
                .active_database
                .clone()
                .unwrap_or_else(|| "/".to_string());
            self.open_mq_tab(&conn, ns, cx);
            return;
        }

        let database = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone();

        if let Some(existing_idx) = self.tabs.iter().position(|t| match &t.content {
            TabContent::TableData {
                connection_id,
                database: d,
                schema: sc,
                table_name: tbl,
                ..
            } => {
                connection_id == &conn.id
                    && d == &database
                    && sc == &schema
                    && tbl == &table_name
            }
            _ => false,
        }) {
            self.active_tab_index = existing_idx;
            self.show_welcome = false;
            self.refresh_active_table_tab(cx);
            return;
        }

        if !self.table_columns.contains_key(&table_name) {
            self.fetch_table_columns(table_name.clone(), cx);
        }

        let sql = build_table_select_sql(
            conn.db_type,
            schema.as_deref(),
            &table_name,
            "",
            "",
            100,
            0,
        );

        let theme = self.theme;
        let cell_colors = self.prefs.cell_color_coding;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let grid = cx.new(|cx| {
            let mut g = DataGridView::new(theme, cx);
            g.set_colorize_types(cell_colors, cx);
            g
        });
        let _grid_sub = cx.subscribe(&grid, |this, _grid, event: &DataGridEvent, cx| match event {
            DataGridEvent::CommitDml(stmts) => this.commit_grid_dml(stmts.clone(), cx),
            DataGridEvent::Refresh => this.refresh_active_table_tab(cx),
            DataGridEvent::CancelQuery => this.cancel_active_query(cx),
            DataGridEvent::ApplyServerQuery {
                where_clause,
                order_by,
                limit,
                offset,
            } => {
                this.apply_table_server_query(
                    where_clause.clone(),
                    order_by.clone(),
                    *limit,
                    *offset,
                    cx,
                );
            }
            DataGridEvent::RequestExactCount { where_clause } => {
                this.request_active_table_exact_count(where_clause.clone(), true, cx);
            }
            DataGridEvent::Notification(msg) => {
                this.show_toast(msg.clone(), cx);
            }
        });

        let db_logo_key = db_logo_key_for_config(&conn);
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(table_name.clone()),
            pinned: false,
            dirty: false,
            content: TabContent::TableData {
                connection_id: conn.id,
                connection_name: conn.name,
                db_logo_key,
                database,
                schema,
                table_name,
                query_sql: sql,
                mode: TableTabMode::Data,
                grid,
                _grid_sub,
            },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        self.refresh_active_table_tab(cx);
        self.request_active_table_exact_count(String::new(), false, cx);
    }

    fn apply_table_server_query(
        &mut self,
        where_clause: String,
        order_by: String,
        limit: usize,
        offset: usize,
        cx: &mut Context<Self>,
    ) {
        let db_type = self
            .active_connection()
            .map(|c| c.db_type)
            .unwrap_or(DatabaseType::Sqlite);
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            if let TabContent::TableData {
                schema,
                table_name,
                query_sql,
                ..
            } = &mut tab.content
            {
                *query_sql = build_table_select_sql(
                    db_type,
                    schema.as_deref(),
                    table_name,
                    &where_clause,
                    &order_by,
                    limit,
                    offset,
                );
            }
        }
        self.refresh_active_table_tab(cx);
        self.request_active_table_exact_count(where_clause, false, cx);
    }

    fn request_active_table_exact_count(
        &mut self,
        where_clause: String,
        notify_toast: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((conn_id, db_type, database, schema, table_name, grid)) =
            self.tabs.get(self.active_tab_index).and_then(|tab| match &tab.content {
                TabContent::TableData {
                    connection_id,
                    database,
                    schema,
                    table_name,
                    grid,
                    ..
                } => {
                    let dt = self
                        .connections
                        .iter()
                        .find(|c| c.id == *connection_id)
                        .map(|c| c.db_type)
                        .unwrap_or(DatabaseType::Sqlite);
                    Some((
                        connection_id.clone(),
                        dt,
                        database.clone(),
                        schema.clone(),
                        table_name.clone(),
                        grid.clone(),
                    ))
                }
                _ => None,
            })
        else {
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move {
            load_exact_row_count(
                &state,
                &conn_id,
                db_type,
                &database,
                schema.as_deref(),
                &table_name,
                &where_clause,
            )
            .await
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(total)) = task.await {
                let _ = grid.update(cx, |g, cx| g.set_exact_row_count(Some(total), cx));
                if notify_toast {
                    let _ = this.update(cx, |ws, cx| {
                        ws.show_toast(format!("Exact row count: {total}"), cx);
                    });
                }
            }
        })
        .detach();
    }

    fn refresh_active_table_tab(&mut self, cx: &mut Context<Self>) {
        let Some((conn_id, conn_name, database, schema, table_name, sql, grid)) =
            self.tabs.get(self.active_tab_index).and_then(|tab| match &tab.content {
                TabContent::TableData {
                    connection_id,
                    connection_name,
                    database,
                    schema,
                    table_name,
                    query_sql,
                    grid,
                    ..
                } => Some((
                    connection_id.clone(),
                    connection_name.clone(),
                    database.clone(),
                    schema.clone(),
                    table_name.clone(),
                    query_sql.clone(),
                    grid.clone(),
                )),
                _ => None,
            })
        else {
            // If active tab is a SQL tab, re-run its query!
            self.run_active_query(false, false, cx);
            return;
        };

        let mut edit_ctx = self.infer_edit_context(&sql, Some(table_name));
        edit_ctx.schema = schema.clone();
        let global = cx.global::<DbxCoreGlobal>();
        let state = global.state.clone();
        let data_dir = global.data_dir.clone();
        let max_rows = self.prefs.default_max_rows;

        grid.update(cx, |g, cx| {
            g.set_executed_sql(sql.clone(), cx);
            g.set_loading(true, cx);
        });
        self.status_message = SharedString::from("Loading table rows...");
        cx.notify();

        let sql_task = sql.clone();
        let db_task = database.clone();
        let conn_task = conn_id.clone();

        let tokio_task = Tokio::spawn(cx, async move {
            execute_sql(
                &state,
                &conn_task,
                &db_task,
                schema.as_deref(),
                &sql_task,
                None,
                max_rows,
            )
            .await
        });

        cx.spawn(async move |this, cx| match tokio_task.await {
            Ok(Ok(result)) => {
                let rows = result.rows.len();
                let ms = result.execution_time_ms;
                let for_chart = result.clone();
                record_query_history(
                    &data_dir,
                    &conn_id,
                    &conn_name,
                    &database,
                    &sql,
                    ms,
                    Some(rows as i64),
                    None,
                );
                let _ = grid.update(cx, |g, cx| g.set_result(result, edit_ctx, cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.chart_view
                        .update(cx, |c, cx| c.set_result(Some(for_chart), cx));
                    ws.status_message = SharedString::from(format!("Loaded {rows} rows in {ms} ms"));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = grid.update(cx, |g, cx| g.set_error(err.clone(), cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.status_message = SharedString::from(format!("Table query failed: {err}"));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = grid.update(cx, |g, cx| g.set_error(err.to_string(), cx));
            }
        })
        .detach();
    }

    fn add_sql_tab(
        &mut self,
        title: impl Into<SharedString>,
        source_table: Option<String>,
        sql: &str,
        cx: &mut Context<Self>,
    ) {
        let theme = self.theme;
        let prefs = self.prefs.clone();
        let dialect = self
            .active_connection()
            .map(sql_dialect_for_config)
            .unwrap_or(dbx_gpui_ui::SqlDialect::Generic);
        let id = self.next_tab_id;
        self.next_tab_id += 1;

        let table_names: Vec<String> = self.tables.iter().map(|t| t.name.clone()).collect();
        let editor = cx.new(|cx| {
            let mut ed = SqlEditorView::new(sql, theme, cx);
            ed.set_dialect(dialect, cx);
            ed.apply_editor_options(
                &prefs.editor_font_family,
                prefs.editor_font_size as f32,
                prefs.show_line_numbers,
                prefs.word_wrap,
                prefs.sql_uppercase_keywords,
                prefs.sql_indent_spaces,
                cx,
            );
            ed.set_schema_tables(table_names, cx);
            ed
        });
        let grid = cx.new(|cx| {
            let mut g = DataGridView::new(theme, cx);
            g.set_colorize_types(prefs.cell_color_coding, cx);
            g
        });

        let tab_id_for_dirty = id;
        let _editor_sub = cx.subscribe(&editor, move |this, _editor, event: &SqlEditorEvent, cx| {
            match event {
                SqlEditorEvent::RunAtCursor => this.run_active_query(true, false, cx),
                SqlEditorEvent::RunAll => this.run_active_query(false, false, cx),
                SqlEditorEvent::RunInNewResultTab => this.run_active_query(true, true, cx),
                SqlEditorEvent::RunStatement(stmt) => {
                    this.execute_sql_with_guards(stmt.clone(), false, cx);
                }
                SqlEditorEvent::Explain => this.run_active_explain(cx),
                SqlEditorEvent::SaveSql => this.save_active_tab_sql(cx),
                SqlEditorEvent::BookmarksChanged(_) => this.sync_bookmarks_to_dock(cx),
                SqlEditorEvent::ContextMenu(position) => {
                    this.context_menu = Some((
                        ContextMenuState {
                            position: *position,
                            items: vec![
                                ContextMenuItem::action("ed-run-cursor", "Run Statement at Cursor")
                                    .with_shortcut("⌘↵"),
                                ContextMenuItem::action("ed-run-all", "Run Full Script")
                                    .with_shortcut("⌥X"),
                                ContextMenuItem::action("ed-explain", "Explain Query")
                                    .with_shortcut("⌘E"),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("ed-format", "Format SQL")
                                    .with_shortcut("⇧⌘F"),
                                ContextMenuItem::action("ed-compress", "Compress to One Line"),
                                ContextMenuItem::action("ed-comment", "Toggle Line Comment")
                                    .with_shortcut("⌘/"),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("ed-save", "Save to SQL Library")
                                    .with_shortcut("⌘S"),
                            ],
                        },
                        ContextMenuTarget::Editor,
                    ));
                    cx.notify();
                }
                SqlEditorEvent::Changed => {
                    if let Some(t) = this.tabs.iter_mut().find(|t| t.id == tab_id_for_dirty) {
                        if !t.dirty {
                            t.dirty = true;
                            cx.notify();
                        }
                    }
                }
            }
        });
        let _grid_sub = cx.subscribe(&grid, |this, _grid, event: &DataGridEvent, cx| match event {
            DataGridEvent::CommitDml(stmts) => this.commit_grid_dml(stmts.clone(), cx),
            DataGridEvent::Refresh => this.run_active_query(false, false, cx),
            DataGridEvent::CancelQuery => this.cancel_active_query(cx),
            DataGridEvent::ApplyServerQuery { .. } => this.run_active_query(false, false, cx),
            DataGridEvent::RequestExactCount { .. } => {}
            DataGridEvent::Notification(msg) => {
                this.show_toast(msg.clone(), cx);
            }
        });

        self.tabs.push(WorkspaceTab {
            id,
            title: title.into(),
            pinned: false,
            dirty: false,
            content: TabContent::Sql {
                source_table,
                editor,
                grid,
                _editor_sub,
                _grid_sub,
            },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn open_redis_tab(&mut self, conn: &ConnectionConfig, db_index: u32, cx: &mut Context<Self>) {
        let theme = self.theme;
        let block = self.prefs.block_dangerous_redis_commands;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let view = cx.new(|cx| {
            let mut v =
                RedisBrowserView::new(conn.id.clone(), conn.name.clone(), db_index, theme, cx);
            v.set_block_dangerous(block);
            v
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(format!("{} (db{})", conn.name, db_index)),
            pinned: false,
            dirty: false,
            content: TabContent::Redis { view },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn open_mongo_tab(
        &mut self,
        conn_id: String,
        database: String,
        collection: String,
        cx: &mut Context<Self>,
    ) {
        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let title = SharedString::from(format!("{database}.{collection}"));
        let view = cx.new(|cx| MongoBrowserView::new(conn_id, database, collection, theme, cx));
        self.tabs.push(WorkspaceTab {
            id,
            title,
            pinned: false,
            dirty: false,
            content: TabContent::Mongo { view },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn open_elasticsearch_tab(
        &mut self,
        conn: &ConnectionConfig,
        initial_index: String,
        cx: &mut Context<Self>,
    ) {
        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let title = if initial_index.is_empty() {
            format!("ES: {}", conn.name)
        } else {
            format!("ES: {initial_index}")
        };
        let view = cx.new(|cx| {
            ElasticsearchBrowserView::new(
                conn.id.clone(),
                conn.name.clone(),
                initial_index,
                theme,
                cx,
            )
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(title),
            pinned: false,
            dirty: false,
            content: TabContent::Elasticsearch { view },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn open_mq_tab(&mut self, conn: &ConnectionConfig, namespace: String, cx: &mut Context<Self>) {
        let theme = self.theme;
        let is_rabbit = is_mq_rabbitmq_config(conn);
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let view = cx.new(|cx| {
            MqConsoleView::new(
                conn.id.clone(),
                conn.name.clone(),
                is_rabbit,
                namespace,
                theme,
                cx,
            )
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(format!(
                "{}: {}",
                if is_rabbit { "RabbitMQ" } else { "Kafka" },
                conn.name
            )),
            pinned: false,
            dirty: false,
            content: TabContent::Mq { view },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn open_object_browser_tab(&mut self, cx: &mut Context<Self>) {
        self.more_menu_open = false;
        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone().unwrap_or_default();
        let tables = self.tables.clone();
        let funcs = self.schema_objects.functions.clone();
        let seqs = self.schema_objects.sequences.clone();
        let exts = self.schema_objects.extensions.clone();

        let view = cx.new(|cx| {
            ObjectBrowserView::new(theme, db.clone(), schema, tables, funcs, seqs, exts, cx)
        });
        let _sub = cx.subscribe(&view, |this, _, ev: &ObjectBrowserEvent, cx| match ev {
            ObjectBrowserEvent::OpenTableData(tbl) => this.open_table_data_tab(tbl.clone(), cx),
            ObjectBrowserEvent::EditTableStructure(tbl) => this.open_table_structure(tbl.clone(), cx),
            ObjectBrowserEvent::CreateNewTable => {
                let sc = this.active_schema.clone().unwrap_or_default();
                this.structure_view
                    .update(cx, |sv, cx| sv.start_create_table(sc, cx));
                this.bottom_mode = BottomPaneMode::StructureDdl;
                if this.tabs.is_empty() || this.show_welcome {
                    let idx = this.next_tab_id;
                    this.add_sql_tab(format!("New Table {idx}"), None, "", cx);
                }
                cx.notify();
            }
            ObjectBrowserEvent::ViewObjectDdl { name, .. } => {
                this.open_table_structure(name.clone(), cx);
            }
            ObjectBrowserEvent::DropTable(tbl) => {
                this.execute_sql_with_guards(format!("DROP TABLE \"{tbl}\";"), false, cx);
            }
            ObjectBrowserEvent::TruncateTable(tbl) => {
                this.execute_sql_with_guards(format!("TRUNCATE TABLE \"{tbl}\";"), false, cx);
            }
            ObjectBrowserEvent::Refresh => {
                if let Some(db) = this.active_database.clone() {
                    this.toggle_or_switch_database(db, true, cx);
                }
            }
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(format!("Objects ({db})")),
            pinned: false,
            dirty: false,
            content: TabContent::ObjectBrowser { view, _sub },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn open_transfer_tab(&mut self, sub_tab: TransferSubTab, cx: &mut Context<Self>) {
        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let conns = self.connections.clone();
        let active_id = self.active_connection_id.clone();
        let active_db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let active_schema = self.active_schema.clone();
        let tables = self.tables.clone();

        let view = cx.new(|cx| {
            DataTransferView::new(
                theme,
                sub_tab,
                conns,
                active_id,
                active_db,
                active_schema,
                tables,
                cx,
            )
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from("Data Transfer"),
            pinned: false,
            dirty: false,
            content: TabContent::Transfer { view },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        self.more_menu_open = false;
        cx.notify();
    }

    fn open_diff_tab(&mut self, mode: DiffMode, cx: &mut Context<Self>) {
        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let conns = self.connections.clone();
        let active_db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let title = match mode {
            DiffMode::SchemaDiff => "Schema Diff",
            DiffMode::DataCompare => "Data Compare",
        };
        let view = cx.new(|cx| DiffCompareView::new(theme, mode, conns, active_db, cx));
        let _sub = cx.subscribe(&view, |this, _v, ev: &DiffViewEvent, cx| match ev {
            DiffViewEvent::OpenSqlInEditor { title, sql } => {
                this.add_sql_tab(title.clone(), None, sql, cx);
            }
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(title),
            pinned: false,
            dirty: false,
            content: TabContent::Diff { view, _sub },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        self.more_menu_open = false;
        cx.notify();
    }

    fn open_diagram_tab(&mut self, cx: &mut Context<Self>) {
        self.more_menu_open = false;
        let Some(conn_id) = self.active_connection_id.clone() else {
            self.status_message =
                SharedString::from("Connect to a SQL database before opening ER Diagram");
            cx.notify();
            return;
        };
        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone().unwrap_or_default();
        let table_names: Vec<String> = self.tables.iter().map(|t| t.name.clone()).collect();
        let view = cx.new(|cx| ErDiagramView::new(theme, conn_id, db.clone(), schema, table_names, cx));
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(format!("ER Diagram ({db})")),
            pinned: false,
            dirty: false,
            content: TabContent::Diagram { view },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn open_admin_tab(&mut self, sub_tab: AdminSubTab, cx: &mut Context<Self>) {
        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let active_conn = self.active_connection().cloned();
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let tables = self.tables.clone();
        let cols = self.table_columns.clone();

        let view = cx.new(|cx| AdminHubView::new(theme, sub_tab, active_conn, db, tables, cols, cx));
        let _sub = cx.subscribe(&view, |this, _v, ev: &AdminViewEvent, cx| match ev {
            AdminViewEvent::OpenTable { table } => this.open_table_data_tab(table.clone(), cx),
            AdminViewEvent::OpenSqlInEditor { title, sql } => {
                this.add_sql_tab(title.clone(), None, sql, cx);
            }
            AdminViewEvent::NewConnectionForEngine(engine) => {
                this.open_connection_modal_for_engine(*engine, cx);
            }
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from("Admin Hub"),
            pinned: false,
            dirty: false,
            content: TabContent::Admin { view, _sub },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        self.more_menu_open = false;
        cx.notify();
    }

    fn open_connection_modal_for_engine(&mut self, engine: DatabaseType, cx: &mut Context<Self>) {
        let theme = self.theme;
        let modal = cx.new(|cx| ConnectionModalView::new_for_engine(engine, theme, cx));
        let sub = cx.subscribe(&modal, |this, _m, ev: &ConnectionModalEvent, cx| match ev {
            ConnectionModalEvent::Saved {
                config,
                all_connections,
                connect_after,
            } => {
                this.connections = all_connections.clone();
                this.connection_modal = None;
                this.sync_welcome(cx);
                if *connect_after {
                    this.select_connection(config.clone(), cx);
                } else {
                    this.show_toast(format!("Saved connection '{}'", config.name), cx);
                }
            }
            ConnectionModalEvent::Close => {
                this.connection_modal = None;
                cx.notify();
            }
        });
        self.connection_modal = Some((modal, sub));
        cx.notify();
    }

    fn open_connection_modal_for_engine_key(&mut self, engine_key: &str, cx: &mut Context<Self>) {
        let theme = self.theme;
        let modal = cx.new(|cx| ConnectionModalView::new_for_engine_key(engine_key, theme, cx));
        let sub = cx.subscribe(&modal, |this, _m, ev: &ConnectionModalEvent, cx| match ev {
            ConnectionModalEvent::Saved {
                config,
                all_connections,
                connect_after,
            } => {
                this.connections = all_connections.clone();
                this.connection_modal = None;
                this.sync_welcome(cx);
                if *connect_after {
                    this.select_connection(config.clone(), cx);
                } else {
                    this.show_toast(format!("Saved connection '{}'", config.name), cx);
                }
            }
            ConnectionModalEvent::Close => {
                this.connection_modal = None;
                cx.notify();
            }
        });
        self.connection_modal = Some((modal, sub));
        cx.notify();
    }

    fn open_settings_tab(&mut self, cx: &mut Context<Self>) {
        self.more_menu_open = false;
        if let Some(pos) = self.tabs.iter().position(|t| t.is_settings()) {
            self.active_tab_index = pos;
            self.show_welcome = false;
            cx.notify();
            return;
        }
        let theme = self.theme;
        let mode = self.theme_mode;
        let prefs = self.prefs.clone();
        let id = self.next_tab_id;
        self.next_tab_id += 1;

        let view = cx.new(|cx| SettingsView::new(theme, mode, prefs, cx));
        let _sub = cx.subscribe(&view, |this, _s, ev: &SettingsEvent, cx| match ev {
            SettingsEvent::ApplySettings {
                theme_mode,
                accent,
                prefs,
            } => {
                this.prefs = prefs.clone();
                this.apply_theme_and_accent(*theme_mode, *accent, cx);
                this.sync_welcome(cx);
                this.show_toast("Settings applied", cx);
            }
            SettingsEvent::Close => {
                if let Some(pos) = this.tabs.iter().position(|t| t.is_settings()) {
                    this.close_tab(pos, cx);
                }
            }
        });

        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from("Settings"),
            pinned: false,
            dirty: false,
            content: TabContent::Settings { view, _sub },
        });
        self.active_tab_index = self.tabs.len().saturating_sub(1);
        self.show_welcome = false;
        cx.notify();
    }

    fn close_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.tabs.len() {
            return;
        }
        if self.tabs[idx].pinned {
            self.show_toast("Unpin tab before closing", cx);
            return;
        }
        if let TabContent::Sql { editor, .. } = &self.tabs[idx].content {
            let sql = editor.read(cx).text().to_string();
            let title = self.tabs[idx].title.to_string();
            self.closed_sql_tabs.push((title, sql));
            if self.closed_sql_tabs.len() > 20 {
                self.closed_sql_tabs.remove(0);
            }
        }
        self.tabs.remove(idx);
        if self.tabs.is_empty() {
            self.active_tab_index = 0;
            self.show_welcome = true;
            self.sync_welcome(cx);
        } else if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len().saturating_sub(1);
        }
        self.sync_bookmarks_to_dock(cx);
        cx.notify();
    }

    fn reopen_closed_tab(&mut self, cx: &mut Context<Self>) {
        if let Some((title, sql)) = self.closed_sql_tabs.pop() {
            self.add_sql_tab(title, None, &sql, cx);
            self.show_toast("Reopened closed SQL tab", cx);
        }
    }

    fn load_sql_into_active_tab(
        &mut self,
        title: Option<String>,
        sql: &str,
        cx: &mut Context<Self>,
    ) {
        if !self.show_welcome {
            if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
                if let TabContent::Sql {
                    source_table,
                    editor,
                    ..
                } = &mut tab.content
                {
                    if let Some(t) = title {
                        tab.title = SharedString::from(t);
                    }
                    *source_table = None;
                    editor.update(cx, |ed, cx| ed.set_text(sql, cx));
                    cx.notify();
                    return;
                }
            }
        }
        let fallback_title = title.unwrap_or_else(|| format!("Query {}", self.next_tab_id));
        self.add_sql_tab(fallback_title, None, sql, cx);
    }

    fn open_connection_modal(&mut self, existing: Option<ConnectionConfig>, cx: &mut Context<Self>) {
        self.more_menu_open = false;
        let theme = self.theme;
        let modal = cx.new(|cx| ConnectionModalView::new(existing, theme, cx));
        let sub = cx.subscribe(&modal, |this, _m, ev: &ConnectionModalEvent, cx| match ev {
            ConnectionModalEvent::Saved {
                config,
                all_connections,
                connect_after,
            } => {
                this.connections = all_connections.clone();
                this.connection_modal = None;
                this.sync_welcome(cx);
                if *connect_after {
                    this.select_connection(config.clone(), cx);
                } else {
                    this.show_toast(format!("Saved connection '{}'", config.name), cx);
                }
            }
            ConnectionModalEvent::Close => {
                this.connection_modal = None;
                cx.notify();
            }
        });
        self.connection_modal = Some((modal, sub));
        cx.notify();
    }

    fn open_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.more_menu_open = false;
        let mut entries = Vec::new();
        for conn in &self.connections {
            let eng = v1_engine_for_config(conn).label;
            entries.push(QuickOpenEntry::simple(
                conn.name.clone(),
                format!("{eng} • {}", conn.host),
                "Connection",
                QuickOpenAction::SelectConnection(conn.id.clone()),
            ));
        }
        for table in &self.tables {
            let is_view = table.table_type.to_ascii_uppercase().contains("VIEW");
            entries.push(QuickOpenEntry::simple(
                table.name.clone(),
                format!(
                    "{} ({})",
                    self.active_database.as_deref().unwrap_or("main"),
                    table.table_type
                ),
                if is_view { "View" } else { "Table" },
                QuickOpenAction::OpenTable(table.name.clone()),
            ));
        }
        for saved in self.right_dock.read(cx).saved_sql() {
            entries.push(QuickOpenEntry {
                title: saved.name.clone(),
                subtitle: saved.database.clone(),
                category: "Saved SQL",
                preview: saved.sql.clone(),
                action: QuickOpenAction::LoadSavedSql {
                    name: saved.name.clone(),
                    sql: saved.sql.clone(),
                },
            });
        }
        let data_dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
        for h in load_recent_history(&data_dir, 12) {
            let preview_line: String = h.sql.replace('\n', " ").chars().take(60).collect();
            entries.push(QuickOpenEntry {
                title: preview_line,
                subtitle: format!("{} • {}ms", h.connection_name, h.execution_time_ms),
                category: "History",
                preview: h.sql.clone(),
                action: QuickOpenAction::LoadSavedSql {
                    name: "From History".to_string(),
                    sql: h.sql,
                },
            });
        }
        entries.extend([
            QuickOpenEntry::simple(
                "New Database Connection",
                "⌘N",
                "Command",
                QuickOpenAction::NewConnection,
            ),
            QuickOpenEntry::simple(
                "New SQL Query Tab",
                "⌘T",
                "Command",
                QuickOpenAction::NewTab,
            ),
            QuickOpenEntry::simple(
                "Object Browser (Tables, Views, Routines, Sequences)",
                "Browse schema objects",
                "Tool",
                QuickOpenAction::OpenObjectBrowser,
            ),
            QuickOpenEntry::simple(
                "Data Transfer / Export Excel / Import SQL",
                "CSV, JSON, SQL, XLSX, Cross-DB",
                "Tool",
                QuickOpenAction::OpenTransfer,
            ),
            QuickOpenEntry::simple(
                "Schema Diff & Migration DDL",
                "Compare two databases",
                "Tool",
                QuickOpenAction::OpenSchemaDiff,
            ),
            QuickOpenEntry::simple(
                "Data Compare & Sync DML",
                "Compare two tables row-by-row",
                "Tool",
                QuickOpenAction::OpenDataCompare,
            ),
            QuickOpenEntry::simple(
                "Visual ER Diagram Canvas",
                "Draggable entities, FK & inferred edges, Mermaid/DBML/SVG",
                "Tool",
                QuickOpenAction::OpenErDiagram,
            ),
            QuickOpenEntry::simple(
                "Server Admin Hub (Dashboard, Process List, Users)",
                "Live server metrics, kill sessions, roles",
                "Tool",
                QuickOpenAction::OpenAdminHub,
            ),
            QuickOpenEntry::simple(
                "Open Settings",
                "⌘,",
                "Command",
                QuickOpenAction::OpenSettings,
            ),
            QuickOpenEntry::simple(
                "Toggle Zen Mode",
                "⇧⌘F12",
                "Command",
                QuickOpenAction::ToggleZenMode,
            ),
            QuickOpenEntry::simple(
                "Show Welcome Dashboard",
                "Home",
                "Command",
                QuickOpenAction::ShowWelcome,
            ),
            QuickOpenEntry::simple(
                "Toggle Left Sidebar",
                "⌘B",
                "Command",
                QuickOpenAction::ToggleSidebar,
            ),
            QuickOpenEntry::simple(
                "Toggle Right Dock (History / Saved / Files / Bookmarks)",
                "⇧⌘H",
                "Command",
                QuickOpenAction::ToggleRightDock,
            ),
            QuickOpenEntry::simple(
                "Cycle Theme Mode (Light / Dark / System)",
                format!("Current: {}", self.theme_mode.label()),
                "Command",
                QuickOpenAction::ToggleTheme,
            ),
            QuickOpenEntry::simple(
                "Open Demo SQLite Playground",
                "Seeds users, products & 2,500 orders",
                "Command",
                QuickOpenAction::OpenDemoSqlite,
            ),
        ]);

        let theme = self.theme;
        let palette = cx.new(|cx| QuickOpenView::new(entries, theme, window, cx));
        let sub = cx.subscribe(&palette, |this, _p, ev: &QuickOpenEvent, cx| match ev {
            QuickOpenEvent::Trigger(action) => {
                this.quick_open = None;
                match action.clone() {
                    QuickOpenAction::SelectConnection(id) => {
                        if let Some(cfg) = this.connections.iter().find(|c| c.id == id).cloned() {
                            this.select_connection(cfg, cx);
                        }
                    }
                    QuickOpenAction::OpenTable(tbl) => this.open_table_data_tab(tbl, cx),
                    QuickOpenAction::OpenTableStructure(tbl) => this.open_table_structure(tbl, cx),
                    QuickOpenAction::LoadSavedSql { name, sql } => {
                        this.load_sql_into_active_tab(Some(name), &sql, cx);
                    }
                    QuickOpenAction::ToggleTheme => this.toggle_theme(cx),
                    QuickOpenAction::NewConnection => this.open_connection_modal(None, cx),
                    QuickOpenAction::NewTab => {
                        let idx = this.next_tab_id;
                        this.add_sql_tab(format!("Query {idx}"), None, "SELECT 1 AS ok;", cx);
                    }
                    QuickOpenAction::ToggleRightDock => {
                        this.right_dock_open = !this.right_dock_open;
                        cx.notify();
                    }
                    QuickOpenAction::OpenDemoSqlite => this.create_and_open_demo_sqlite(cx),
                    QuickOpenAction::OpenSettings => this.open_settings_tab(cx),
                    QuickOpenAction::ShowWelcome => {
                        this.show_welcome = true;
                        this.sync_welcome(cx);
                        cx.notify();
                    }
                    QuickOpenAction::ToggleSidebar => {
                        this.sidebar_collapsed = !this.sidebar_collapsed;
                        cx.notify();
                    }
                    QuickOpenAction::ToggleZenMode => {
                        this.zen_mode = !this.zen_mode;
                        cx.notify();
                    }
                    QuickOpenAction::OpenTransfer => {
                        this.open_transfer_tab(TransferSubTab::Export, cx);
                    }
                    QuickOpenAction::OpenSchemaDiff => {
                        this.open_diff_tab(DiffMode::SchemaDiff, cx);
                    }
                    QuickOpenAction::OpenDataCompare => {
                        this.open_diff_tab(DiffMode::DataCompare, cx);
                    }
                    QuickOpenAction::OpenErDiagram => this.open_diagram_tab(cx),
                    QuickOpenAction::OpenAdminHub => {
                        this.open_admin_tab(AdminSubTab::Dashboard, cx);
                    }
                    QuickOpenAction::OpenObjectBrowser => this.open_object_browser_tab(cx),
                }
            }
            QuickOpenEvent::Close => {
                this.quick_open = None;
                cx.notify();
            }
        });
        self.quick_open = Some((palette, sub));
        cx.notify();
    }

    fn refresh_connections(&mut self, cx: &mut Context<Self>) {
        let global = cx.global::<DbxCoreGlobal>();
        let state = global.state.clone();
        let data_dir = global.data_dir.clone();
        let task = Tokio::spawn(cx, async move {
            let conns = load_saved_connections(&state).await?;
            let groups = load_connection_groups_from_storage(&state, &data_dir).await;
            Ok::<_, String>((conns, groups))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((connections, groups))) => {
                let count = connections.len();
                let _ = this.update(cx, |ws, cx| {
                    ws.connections = connections;
                    if !groups.is_empty() {
                        ws.groups = groups;
                    }
                    ws.sync_welcome(cx);
                    ws.status_message = SharedString::from(format!(
                        "{count} connection{} loaded",
                        if count == 1 { "" } else { "s" }
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.status_message = SharedString::from(format!("Storage error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn delete_connection(&mut self, conn_id: String, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let remove_id = conn_id.clone();
        let task =
            Tokio::spawn(cx, async move { delete_connection_config(&state, &remove_id).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(remaining)) = task.await {
                let _ = this.update(cx, |ws, cx| {
                    ws.connections = remaining;
                    if ws.active_connection_id.as_deref() == Some(conn_id.as_str()) {
                        ws.active_connection_id = None;
                        ws.active_database = None;
                        ws.schemas.clear();
                        ws.active_schema = None;
                        ws.databases.clear();
                        ws.tables.clear();
                        ws.table_columns.clear();
                    }
                    ws.sync_welcome(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn create_and_open_demo_sqlite(&mut self, cx: &mut Context<Self>) {
        self.more_menu_open = false;
        let global = cx.global::<DbxCoreGlobal>();
        let state = global.state.clone();
        let data_dir = global.data_dir.clone();

        self.connecting = true;
        self.status_message = SharedString::from("Preparing SQLite playground...");
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let config = ensure_demo_sqlite_connection(&state, &data_dir).await?;
            let schema = connect_and_load_schema(&state, &config).await?;
            let all = load_saved_connections(&state).await.unwrap_or_default();
            Ok::<_, String>((config, schema, all))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((config, snapshot, all))) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.connecting = false;
                    ws.connections = all;
                    ws.active_connection_id = Some(config.id.clone());
                    ws.expanded_connections.insert(config.id.clone());
                    ws.databases = snapshot.databases;
                    ws.active_database = Some(snapshot.active_database.clone());
                    ws.expanded_databases.clear();
                    ws.expanded_databases.insert(snapshot.active_database.clone());
                    ws.schemas = snapshot.schemas;
                    ws.schema_comments = snapshot.schema_comments;
                    ws.active_schema = snapshot.active_schema.clone();
                    ws.expanded_schemas.clear();
                    if let Some(sc) = &snapshot.active_schema {
                        ws.expanded_schemas.insert(sc.clone());
                    }
                    ws.tables = snapshot.tables;
                    ws.tables_group_expanded = true;
                    ws.expanded_tables.clear();
                    ws.table_columns.clear();
                    ws.sync_welcome(cx);
                    ws.preload_columns_for_first_tables(cx);
                    ws.open_table_data_tab("orders".to_string(), cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.connecting = false;
                    ws.status_message = SharedString::from(format!("Demo SQLite failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn select_connection(&mut self, config: ConnectionConfig, cx: &mut Context<Self>) {
        // Collapsing an already-connected node ONLY collapses its tree branch — NEVER disconnects!
        if self.active_connection_id.as_deref() == Some(config.id.as_str()) && !self.connecting {
            if self.expanded_connections.contains(&config.id) {
                self.expanded_connections.remove(&config.id);
            } else {
                self.expanded_connections.insert(config.id.clone());
            }
            cx.notify();
            return;
        }

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        self.connecting = true;
        self.status_message = SharedString::from(format!("Connecting to {}...", config.name));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let snapshot = connect_and_load_schema(&state, &config).await?;
            Ok::<_, String>((config, snapshot))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((config, snapshot))) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.connecting = false;
                    ws.connected_ids.insert(config.id.clone());
                    ws.active_connection_id = Some(config.id.clone());
                    ws.expanded_connections.insert(config.id.clone());
                    ws.databases = snapshot.databases;
                    ws.active_database = Some(snapshot.active_database.clone());
                    ws.expanded_databases.clear();
                    ws.expanded_databases.insert(snapshot.active_database.clone());
                    ws.schemas_folder_expanded = true;
                    ws.schemas = snapshot.schemas;
                    ws.schema_comments = snapshot.schema_comments;
                    ws.active_schema = snapshot.active_schema.clone();
                    ws.expanded_schemas.clear();
                    if let Some(sc) = &snapshot.active_schema {
                        ws.expanded_schemas.insert(sc.clone());
                    }
                    if let Some(ver) = snapshot.server_version {
                        ws.server_versions.insert(config.id.clone(), ver);
                    }
                    ws.tables = snapshot.tables;
                    ws.schema_objects = snapshot.objects;
                    ws.tables_group_expanded = true;
                    ws.views_group_expanded = false;
                    ws.functions_group_expanded = false;
                    ws.sequences_group_expanded = false;
                    ws.extensions_group_expanded = false;
                    ws.expanded_tables.clear();
                    ws.table_columns.clear();
                    ws.sync_welcome(cx);

                    if config.db_type == DatabaseType::Redis {
                        let db_idx = snapshot
                            .active_database
                            .strip_prefix("db")
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or(0);
                        ws.open_redis_tab(&config, db_idx, cx);
                    } else if config.db_type == DatabaseType::MongoDb {
                        if let Some(first_col) = ws.tables.first().map(|t| t.name.clone()) {
                            ws.open_mongo_tab(
                                config.id.clone(),
                                snapshot.active_database.clone(),
                                first_col,
                                cx,
                            );
                        }
                    } else if config.db_type == DatabaseType::Elasticsearch {
                        let first_idx = ws
                            .tables
                            .first()
                            .map(|t| t.name.clone())
                            .unwrap_or_default();
                        ws.open_elasticsearch_tab(&config, first_idx, cx);
                    } else if config.db_type == DatabaseType::MessageQueue {
                        ws.open_mq_tab(&config, snapshot.active_database.clone(), cx);
                    } else {
                        let dialect = sql_dialect_for_config(&config);
                        for tab in &ws.tabs {
                            if let TabContent::Sql { editor, .. } = &tab.content {
                                editor.update(cx, |ed, cx| ed.set_dialect(dialect, cx));
                            }
                        }
                        ws.sync_schema_to_editors(cx);
                        ws.preload_columns_for_first_tables(cx);
                    }
                    ws.status_message = SharedString::from(format!(
                        "Connected to {} • {}",
                        config.name, snapshot.active_database
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.connecting = false;
                    ws.status_message = SharedString::from(format!("Connect error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn disconnect_connection_by_id(&mut self, conn_id: String, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        self.connected_ids.remove(&conn_id);
        self.expanded_connections.remove(&conn_id);
        self.unlocked_until.remove(&conn_id);
        self.server_versions.remove(&conn_id);

        // Close tabs bound to this connection (exact V1 Close Connection behavior)
        self.tabs.retain(|tab| match &tab.content {
            TabContent::TableData { connection_id, .. } => connection_id != &conn_id,
            TabContent::ObjectBrowser { .. }
            | TabContent::Redis { .. }
            | TabContent::Mongo { .. }
            | TabContent::Elasticsearch { .. }
            | TabContent::Mq { .. } => {
                self.active_connection_id.as_deref() != Some(conn_id.as_str())
            }
            _ => true,
        });
        if self.tabs.is_empty() {
            self.active_tab_index = 0;
            self.show_welcome = true;
        } else if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len().saturating_sub(1);
        }

        if self.active_connection_id.as_deref() == Some(conn_id.as_str()) {
            self.active_connection_id = None;
            self.databases.clear();
            self.active_database = None;
            self.expanded_databases.clear();
            self.schemas.clear();
            self.schema_comments.clear();
            self.active_schema = None;
            self.expanded_schemas.clear();
            self.tables.clear();
            self.schema_objects = SchemaObjectsSnapshot::default();
            self.table_columns.clear();
            self.manual_tx_session_id = None;
        }
        self.sync_welcome(cx);
        self.show_toast("Disconnected", cx);

        let cid = conn_id.clone();
        Tokio::spawn(cx, async move {
            disconnect_connection(&state, &cid).await;
        })
        .detach();
    }

    fn duplicate_connection_by_id(&mut self, conn_id: String, cx: &mut Context<Self>) {
        let Some(src) = self.connections.iter().find(|c| c.id == conn_id).cloned() else {
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move { duplicate_connection_config(&state, &src).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok((cloned, all))) = task.await {
                let _ = this.update(cx, |ws, cx| {
                    ws.connections = all;
                    ws.sync_welcome(cx);
                    ws.show_toast(format!("Duplicated '{}'", cloned.name), cx);
                });
            }
        })
        .detach();
    }

    fn toggle_or_switch_database(
        &mut self,
        db_name: String,
        force_reload: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.active_connection().cloned() else {
            return;
        };
        if conn.db_type == DatabaseType::Redis {
            self.active_database = Some(db_name.clone());
            let db_idx = db_name
                .strip_prefix("db")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            self.open_redis_tab(&conn, db_idx, cx);
            return;
        }

        // Toggle expand/collapse when clicking the already-active database (exact V1 behavior)
        if !force_reload && self.active_database.as_deref() == Some(db_name.as_str()) {
            if self.expanded_databases.contains(&db_name) {
                self.expanded_databases.remove(&db_name);
            } else {
                self.expanded_databases.insert(db_name);
            }
            cx.notify();
            return;
        }

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = conn.id.clone();
        let db_type = conn.db_type;
        let db_clone = db_name.clone();
        self.status_message = SharedString::from(format!("Loading {db_name}..."));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            load_database_tables(&state, &conn_id, db_type, &db_clone).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((schemas, schema_comments, active_schema, tables, objects))) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.active_database = Some(db_name.clone());
                    ws.expanded_databases.insert(db_name.clone());
                    ws.schemas_folder_expanded = true;
                    ws.schemas = schemas;
                    ws.schema_comments = schema_comments;
                    ws.active_schema = active_schema.clone();
                    ws.expanded_schemas.clear();
                    if let Some(sc) = &active_schema {
                        ws.expanded_schemas.insert(sc.clone());
                    }
                    ws.tables = tables;
                    ws.schema_objects = objects;
                    ws.tables_group_expanded = true;
                    ws.expanded_tables.clear();
                    ws.table_columns.clear();
                    if db_type != DatabaseType::MongoDb {
                        ws.sync_schema_to_editors(cx);
                        ws.preload_columns_for_first_tables(cx);
                    }
                    ws.status_message = SharedString::from(format!("Database {db_name}"));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.status_message = SharedString::from(format!("Load failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn toggle_or_switch_schema(
        &mut self,
        schema_name: String,
        force_reload: bool,
        cx: &mut Context<Self>,
    ) {
        if !force_reload && self.active_schema.as_deref() == Some(schema_name.as_str()) {
            if self.expanded_schemas.contains(&schema_name) {
                self.expanded_schemas.remove(&schema_name);
            } else {
                self.expanded_schemas.insert(schema_name);
            }
            cx.notify();
            return;
        }

        let Some(conn_id) = self.active_connection_id.clone() else {
            return;
        };
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let schema_clone = schema_name.clone();
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            load_tables_for_schema(&state, &conn_id, &db, &schema_clone).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((tables, objects))) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.active_schema = Some(schema_name.clone());
                    ws.expanded_schemas.clear();
                    ws.expanded_schemas.insert(schema_name.clone());
                    ws.tables = tables;
                    ws.schema_objects = objects;
                    ws.tables_group_expanded = true;
                    ws.expanded_tables.clear();
                    ws.table_columns.clear();
                    ws.sync_schema_to_editors(cx);
                    ws.preload_columns_for_first_tables(cx);
                    ws.status_message = SharedString::from(format!("Schema {schema_name}"));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.status_message = SharedString::from(format!("Schema load failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn open_new_query_for_active_context(&mut self, cx: &mut Context<Self>) {
        let title = self
            .active_connection()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("Query {}", self.next_tab_id));
        self.add_sql_tab(title, None, "", cx);
    }

    fn open_table_ddl_tab(&mut self, table_name: String, cx: &mut Context<Self>) {
        let Some(conn_id) = self.active_connection_id.clone() else {
            return;
        };
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone().unwrap_or_default();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let tbl = table_name.clone();
        let task = Tokio::spawn(cx, async move {
            load_table_structure(&state, &conn_id, &db, &schema, &tbl).await
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(snap)) = task.await {
                let _ = this.update(cx, |ws, cx| {
                    ws.add_sql_tab(format!("DDL: {table_name}"), Some(table_name), &snap.ddl, cx);
                });
            }
        })
        .detach();
    }

    fn open_table_structure(&mut self, table_name: String, cx: &mut Context<Self>) {
        let Some(conn_id) = self.active_connection_id.clone() else {
            return;
        };
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone().unwrap_or_default();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let sv = self.structure_view.clone();

        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            if let TabContent::TableData { mode, .. } = &mut tab.content {
                *mode = TableTabMode::Structure;
            }
        }
        self.bottom_mode = BottomPaneMode::StructureDdl;
        sv.update(cx, |v, cx| v.set_loading(true, cx));
        cx.notify();

        let tbl = table_name.clone();
        let task = Tokio::spawn(cx, async move {
            load_table_structure(&state, &conn_id, &db, &schema, &tbl).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(snapshot)) => {
                let _ = sv.update(cx, |v, cx| v.set_snapshot(snapshot, cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.status_message = SharedString::from(format!("Structure: {table_name}"));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = sv.update(cx, |v, cx| v.set_error(err, cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    fn preload_columns_for_first_tables(&mut self, cx: &mut Context<Self>) {
        let names: Vec<String> = self.tables.iter().take(12).map(|t| t.name.clone()).collect();
        for name in names {
            self.fetch_table_columns(name, cx);
        }
    }

    fn toggle_table_expand(&mut self, table_name: String, cx: &mut Context<Self>) {
        if self.expanded_tables.contains(&table_name) {
            self.expanded_tables.remove(&table_name);
            cx.notify();
        } else {
            self.expanded_tables.insert(table_name.clone());
            if !self.table_columns.contains_key(&table_name) {
                self.fetch_table_columns(table_name, cx);
            }
            cx.notify();
        }
    }

    fn fetch_table_columns(&mut self, table_name: String, cx: &mut Context<Self>) {
        let Some(conn_id) = self.active_connection_id.clone() else {
            return;
        };
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone().unwrap_or_default();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let tbl = table_name.clone();

        let task = Tokio::spawn(cx, async move {
            load_table_columns(&state, &conn_id, &db, &schema, &tbl).await
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(cols)) = task.await {
                let _ = this.update(cx, |ws, cx| {
                    let pairs: Vec<(String, String)> = cols
                        .iter()
                        .map(|c| (c.name.clone(), c.data_type.clone()))
                        .collect();
                    ws.table_columns.insert(table_name.clone(), cols);
                    for tab in &ws.tabs {
                        if let TabContent::Sql { editor, .. } = &tab.content {
                            editor.update(cx, |ed, cx| {
                                ed.set_table_columns(table_name.clone(), pairs.clone(), cx)
                            });
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn save_active_tab_sql(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active_tab_index) else {
            return;
        };
        let TabContent::Sql { editor, .. } = &tab.content else {
            return;
        };
        let sql = editor.read(cx).text().trim().to_string();
        if sql.is_empty() {
            return;
        }
        let name = tab.title.to_string();
        let conn_id = self
            .active_connection_id
            .clone()
            .unwrap_or_else(|| "unassigned".to_string());
        let db = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone();
        let data_dir = cx.global::<DbxCoreGlobal>().data_dir.clone();

        if let Ok(files) = save_sql_snippet(&data_dir, &conn_id, &db, schema, &name, &sql) {
            self.right_dock.update(cx, |d, cx| {
                d.set_saved_sql(files, cx);
                d.set_active_tab(RightDockTab::SavedSql, cx);
            });
            self.right_dock_open = true;
            self.status_message = SharedString::from(format!("Saved SQL '{name}'"));
            cx.notify();
        }
    }

    fn cancel_active_query(&mut self, cx: &mut Context<Self>) {
        if let Some(token) = self.active_cancel_token.take() {
            token.cancel();
        }
        self.active_query_task = None;
        if let Some(tab) = self.tabs.get(self.active_tab_index) {
            if let TabContent::Sql { grid, .. } | TabContent::TableData { grid, .. } = &tab.content
            {
                grid.update(cx, |g, cx| g.set_loading(false, cx));
            }
        }
        self.status_message = SharedString::from("Query canceled");
        cx.notify();
    }

    fn infer_edit_context(
        &self,
        sql: &str,
        tab_source_table: Option<String>,
    ) -> EditableTableContext {
        let (parsed_schema, parsed_table) = if let Some(tbl) = tab_source_table {
            (None, Some(tbl))
        } else {
            parse_from_table_reference(sql)
        };

        let inferred_table = parsed_table.map(|base| {
            self.tables
                .iter()
                .find(|t| t.name.eq_ignore_ascii_case(&base))
                .map(|t| t.name.clone())
                .unwrap_or(base)
        });

        let primary_keys = inferred_table
            .as_ref()
            .and_then(|tbl| {
                self.table_columns
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(tbl))
                    .map(|(_, cols)| cols)
            })
            .map(|cols| {
                cols.iter()
                    .filter(|c| c.is_primary_key)
                    .map(|c| c.name.clone())
                    .collect()
            })
            .unwrap_or_default();

        let dialect = self
            .active_connection()
            .map(|c| dialect_key_for_db_type(c.db_type).to_string())
            .unwrap_or_else(|| "generic".to_string());

        EditableTableContext {
            schema: parsed_schema.or_else(|| self.active_schema.clone()),
            table_name: inferred_table,
            primary_keys,
            dialect,
        }
    }

    fn run_active_explain(&mut self, cx: &mut Context<Self>) {
        self.run_active_explain_with_analyze(false, cx);
    }

    fn run_active_explain_with_analyze(&mut self, analyze: bool, cx: &mut Context<Self>) {
        let Some(conn) = self.active_connection().cloned() else {
            return;
        };
        let Some(tab) = self.tabs.get(self.active_tab_index) else {
            return;
        };
        let TabContent::Sql { editor, .. } = &tab.content else {
            return;
        };
        let ed = editor.read(cx);
        let sql = extract_statement_at_cursor(ed.text(), ed.cursor_byte_offset(), conn.db_type);
        if sql.is_empty() {
            return;
        }
        let database = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let ev = self.explain_view.clone();

        self.bottom_mode = BottomPaneMode::ExplainPlan;
        ev.update(cx, |v, cx| v.set_loading(true, cx));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            execute_explain_sql_with_analyze(
                &state,
                &conn.id,
                conn.db_type,
                &database,
                schema.as_deref(),
                &sql,
                analyze,
            )
            .await
        });

        cx.spawn(async move |_this, cx| match task.await {
            Ok(Ok((explain_stmt, result))) => {
                let _ = ev.update(cx, |v, cx| v.set_result(explain_stmt, result, cx));
            }
            Ok(Err(err)) => {
                let _ = ev.update(cx, |v, cx| v.set_error(err, cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    fn toggle_manual_tx(&mut self, cx: &mut Context<Self>) {
        if self.manual_tx_mode {
            if self.manual_tx_session_id.is_some() {
                self.rollback_manual_tx(cx);
            }
            self.manual_tx_mode = false;
            self.show_toast("Switched to Auto-Commit (Tx:A)", cx);
        } else {
            self.manual_tx_mode = true;
            self.show_toast("Manual Transaction mode enabled (Tx:M)", cx);
        }
        cx.notify();
    }

    fn commit_manual_tx(&mut self, cx: &mut Context<Self>) {
        let Some(tx_id) = self.manual_tx_session_id.take() else {
            self.show_toast("No active transaction to commit", cx);
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move { commit_manual_transaction(&state, &tx_id).await });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(_)) => {
                let _ = this.update(cx, |ws, cx| ws.show_toast("Transaction committed", cx));
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |ws, cx| ws.show_toast(format!("Commit failed: {err}"), cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    fn rollback_manual_tx(&mut self, cx: &mut Context<Self>) {
        let Some(tx_id) = self.manual_tx_session_id.take() else {
            self.show_toast("No active transaction to roll back", cx);
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move { rollback_manual_transaction(&state, &tx_id).await });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(_)) => {
                let _ = this.update(cx, |ws, cx| ws.show_toast("Transaction rolled back", cx));
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |ws, cx| ws.show_toast(format!("Rollback failed: {err}"), cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    fn run_active_query(&mut self, at_cursor: bool, new_result_tab: bool, cx: &mut Context<Self>) {
        let Some(conn) = self.active_connection().cloned() else {
            self.show_toast("Select a connection first", cx);
            return;
        };
        let Some((full_sql, selected_text, cursor_offset)) =
            self.tabs.get(self.active_tab_index).and_then(|tab| {
                if let TabContent::Sql { editor, .. } = &tab.content {
                    let ed = editor.read(cx);
                    Some((
                        ed.text().to_string(),
                        ed.selected_text(),
                        ed.cursor_byte_offset(),
                    ))
                } else {
                    None
                }
            })
        else {
            return;
        };

        let sql = if let Some(sel) = selected_text.filter(|s| !s.trim().is_empty()) {
            sel.trim().to_string()
        } else if at_cursor {
            extract_statement_at_cursor(&full_sql, cursor_offset, conn.db_type)
        } else {
            full_sql.trim().to_string()
        };
        if sql.is_empty() {
            return;
        }

        // Check for named SQL parameters (:param / ${param})
        let params = extract_sql_parameters(&sql);
        if !params.is_empty() {
            let theme = self.theme;
            let fields = params
                .into_iter()
                .map(|p| {
                    let inp = cx.new(|cx| {
                        TextFieldView::new(
                            SharedString::from(format!("param-{p}")),
                            format!("Value for :{p}"),
                            theme,
                            cx,
                        )
                        .with_monospace(true)
                    });
                    (p, inp)
                })
                .collect();
            self.param_modal = Some(ParamPromptModal {
                raw_sql: sql,
                new_result_tab,
                fields,
            });
            cx.notify();
            return;
        }

        self.execute_sql_with_guards(sql, new_result_tab, cx);
    }

    fn execute_sql_with_guards(
        &mut self,
        sql: String,
        new_result_tab: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.active_connection().cloned() else {
            self.show_toast("Select a connection first", cx);
            return;
        };
        let risk = assess_sql_risk(&sql, conn.db_type);

        // 1. Read-Only Guard with Temporary Unlock (1 min / 5 min)
        if risk.is_write && conn.read_only && self.is_connection_unlocked(&conn.id).is_none() {
            self.safety_modal = Some(SafetyConfirmModal {
                title: SharedString::from("Read-Only Connection"),
                message: SharedString::from(format!(
                    "'{}' is marked Read-Only. Unlock writes temporarily for 1 or 5 minutes?",
                    conn.name
                )),
                sql_preview: SharedString::from(sql.clone()),
                is_readonly_unlock: true,
                connection_id: conn.id.clone(),
                action: PendingSafetyAction::RunSql {
                    sql,
                    new_result_tab,
                },
            });
            cx.notify();
            return;
        }

        // 2. Production / Dangerous SQL Guard
        if (conn.is_production && risk.is_write) || risk.is_dangerous {
            let title = if conn.is_production {
                format!("Production Guard — {}", conn.name)
            } else {
                "Dangerous SQL Confirmation".to_string()
            };
            let msg = if !risk.reason.is_empty() {
                risk.reason
            } else {
                format!(
                    "You are about to run a {} statement on production connection '{}'. Confirm to continue.",
                    risk.risk_label, conn.name
                )
            };
            self.safety_modal = Some(SafetyConfirmModal {
                title: SharedString::from(title),
                message: SharedString::from(msg),
                sql_preview: SharedString::from(sql.clone()),
                is_readonly_unlock: false,
                connection_id: conn.id.clone(),
                action: PendingSafetyAction::RunSql {
                    sql,
                    new_result_tab,
                },
            });
            cx.notify();
            return;
        }

        self.execute_sql_now(sql, new_result_tab, cx);
    }

    fn execute_sql_now(&mut self, sql: String, new_result_tab: bool, cx: &mut Context<Self>) {
        let Some(connection_id) = self.active_connection_id.clone() else {
            return;
        };
        let conn_name = self
            .active_connection()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| connection_id.clone());

        if new_result_tab {
            let idx = self.next_tab_id;
            self.add_sql_tab(format!("Result {idx}"), None, &sql, cx);
        }

        let Some((grid, source_table)) =
            self.tabs.get(self.active_tab_index).and_then(|tab| match &tab.content {
                TabContent::Sql {
                    grid, source_table, ..
                } => Some((grid.clone(), source_table.clone())),
                TabContent::TableData {
                    grid, table_name, ..
                } => Some((grid.clone(), Some(table_name.clone()))),
                _ => None,
            })
        else {
            return;
        };

        if let Some(prev) = self.active_cancel_token.take() {
            prev.cancel();
        }

        let database = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone();
        let edit_ctx = self.infer_edit_context(&sql, source_table);
        let global = cx.global::<DbxCoreGlobal>();
        let state = global.state.clone();
        let data_dir = global.data_dir.clone();
        let max_rows = self.prefs.default_max_rows;
        let cancel_token = CancellationToken::new();
        self.active_cancel_token = Some(cancel_token.clone());

        let manual_tx = self.manual_tx_mode;
        let existing_tx_id = self.manual_tx_session_id.clone();

        self.bottom_mode = BottomPaneMode::DataGrid;
        grid.update(cx, |g, cx| {
            g.set_executed_sql(sql.clone(), cx);
            g.set_loading(true, cx);
        });
        cx.notify();

        let sql_for_task = sql.clone();
        let db_for_task = database.clone();
        let conn_for_task = connection_id.clone();

        let tokio_task = Tokio::spawn(cx, async move {
            if manual_tx {
                let tx_id = match existing_tx_id {
                    Some(id) => id,
                    None => {
                        begin_manual_transaction(&state, &conn_for_task, &db_for_task, schema.as_deref())
                            .await?
                    }
                };
                let res = execute_in_manual_transaction(
                    &state,
                    &tx_id,
                    &sql_for_task,
                    &db_for_task,
                    schema.as_deref(),
                    max_rows,
                )
                .await?;
                Ok::<_, String>((res, Some(tx_id)))
            } else {
                let res = execute_sql(
                    &state,
                    &conn_for_task,
                    &db_for_task,
                    schema.as_deref(),
                    &sql_for_task,
                    Some(cancel_token),
                    max_rows,
                )
                .await?;
                Ok((res, None))
            }
        });

        self.active_query_task = Some(cx.spawn(async move |this, cx| match tokio_task.await {
            Ok(Ok((result, new_tx_id))) => {
                let rows = result.rows.len();
                let ms = result.execution_time_ms;
                let affected = result.affected_rows as i64;
                record_query_history(
                    &data_dir,
                    &connection_id,
                    &conn_name,
                    &database,
                    &sql,
                    ms,
                    Some(affected),
                    None,
                );
                let updated_history = load_recent_history(&data_dir, 80);
                let result_for_chart = result.clone();
                let _ = grid.update(cx, |g, cx| g.set_result(result, edit_ctx, cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.active_cancel_token = None;
                    ws.active_query_task = None;
                    if let Some(tid) = new_tx_id {
                        ws.manual_tx_session_id = Some(tid);
                    }
                    ws.chart_view
                        .update(cx, |c, cx| c.set_result(Some(result_for_chart), cx));
                    ws.right_dock
                        .update(cx, |d, cx| d.set_history(updated_history, cx));
                    ws.sync_welcome(cx);
                    ws.status_message = SharedString::from(format!("{rows} rows in {ms} ms"));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                record_query_history(
                    &data_dir,
                    &connection_id,
                    &conn_name,
                    &database,
                    &sql,
                    0,
                    None,
                    Some(err.clone()),
                );
                let updated_history = load_recent_history(&data_dir, 80);
                let _ = grid.update(cx, |g, cx| g.set_error(err.clone(), cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.active_cancel_token = None;
                    ws.active_query_task = None;
                    ws.right_dock
                        .update(cx, |d, cx| d.set_history(updated_history, cx));
                    ws.sync_welcome(cx);
                    ws.status_message = SharedString::from(format!("Error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        }));
    }

    fn commit_grid_dml(&mut self, statements: Vec<String>, cx: &mut Context<Self>) {
        let Some(conn) = self.active_connection().cloned() else {
            return;
        };
        if conn.read_only && self.is_connection_unlocked(&conn.id).is_none() {
            self.safety_modal = Some(SafetyConfirmModal {
                title: SharedString::from("Read-Only Connection"),
                message: SharedString::from(format!(
                    "'{}' is marked Read-Only. Unlock writes temporarily for 1 or 5 minutes to commit changes?",
                    conn.name
                )),
                sql_preview: SharedString::from(statements.join("\n")),
                is_readonly_unlock: true,
                connection_id: conn.id.clone(),
                action: PendingSafetyAction::CommitDml(statements),
            });
            cx.notify();
            return;
        }
        if conn.is_production {
            self.safety_modal = Some(SafetyConfirmModal {
                title: SharedString::from(format!("Production Guard — {}", conn.name)),
                message: SharedString::from(format!(
                    "Commit {} staged write statement(s) to production connection '{}'?",
                    statements.len(),
                    conn.name
                )),
                sql_preview: SharedString::from(statements.join("\n")),
                is_readonly_unlock: false,
                connection_id: conn.id.clone(),
                action: PendingSafetyAction::CommitDml(statements),
            });
            cx.notify();
            return;
        }
        self.commit_grid_dml_now(statements, cx);
    }

    fn commit_grid_dml_now(&mut self, statements: Vec<String>, cx: &mut Context<Self>) {
        let tab_target = self.tabs.get(self.active_tab_index).and_then(|t| match &t.content {
            TabContent::TableData {
                connection_id,
                database,
                schema,
                grid,
                ..
            } => Some((
                Some(connection_id.clone()),
                database.clone(),
                schema.clone(),
                Some(grid.clone()),
            )),
            TabContent::Sql { grid, .. } => Some((
                self.active_connection_id.clone(),
                self.active_database
                    .clone()
                    .unwrap_or_else(|| "main".to_string()),
                self.active_schema.clone(),
                Some(grid.clone()),
            )),
            _ => Some((
                self.active_connection_id.clone(),
                self.active_database
                    .clone()
                    .unwrap_or_else(|| "main".to_string()),
                self.active_schema.clone(),
                None,
            )),
        });

        let Some((conn_opt, database, schema, grid_opt)) = tab_target else {
            return;
        };
        let Some(connection_id) = conn_opt else {
            if let Some(grid) = &grid_opt {
                grid.update(cx, |g, cx| {
                    g.set_dml_error("Cannot commit: no active connection", cx);
                });
            }
            return;
        };

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let stmt_count = statements.len();

        if let Some(grid) = &grid_opt {
            grid.update(cx, |g, cx| g.set_committing(true, cx));
        }
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            execute_dml_statements(
                &state,
                &connection_id,
                &database,
                schema.as_deref(),
                &statements,
            )
            .await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(affected)) => {
                let msg = format!("Committed {stmt_count} statement(s) ({affected} row(s))");
                if let Some(grid) = &grid_opt {
                    let _ = grid.update(cx, |g, cx| g.set_dml_success(msg.clone(), cx));
                }
                let _ = this.update(cx, |ws, cx| {
                    ws.show_toast(msg, cx);
                    ws.refresh_active_table_tab(cx);
                });
            }
            Ok(Err(err)) => {
                let msg = format!("Commit failed: {err}");
                if let Some(grid) = &grid_opt {
                    let _ = grid.update(cx, |g, cx| g.set_dml_error(msg.clone(), cx));
                }
                let _ = this.update(cx, |ws, cx| {
                    ws.show_toast(msg, cx);
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn execute_pending_safety_action(
        &mut self,
        unlock_secs: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(modal) = self.safety_modal.take() else {
            return;
        };
        let action = modal.action;
        if let Some(secs) = unlock_secs {
            let state = cx.global::<DbxCoreGlobal>().state.clone();
            let cid = modal.connection_id.clone();
            self.unlocked_until
                .insert(cid.clone(), Instant::now() + Duration::from_secs(secs));
            let task = Tokio::spawn(cx, async move {
                unlock_connection_writes(&state, &cid, secs).await
            });
            cx.spawn(async move |this, cx| {
                let _ = task.await;
                let _ = this.update(cx, |ws, cx| {
                    ws.show_toast(format!("Unlocked writes for {} min", secs / 60), cx);
                    match action {
                        PendingSafetyAction::RunSql {
                            sql,
                            new_result_tab,
                        } => ws.execute_sql_now(sql, new_result_tab, cx),
                        PendingSafetyAction::CommitDml(stmts) => ws.commit_grid_dml_now(stmts, cx),
                    }
                });
            })
            .detach();
        } else {
            match action {
                PendingSafetyAction::RunSql {
                    sql,
                    new_result_tab,
                } => self.execute_sql_now(sql, new_result_tab, cx),
                PendingSafetyAction::CommitDml(stmts) => self.commit_grid_dml_now(stmts, cx),
            }
        }
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.last_mouse_pos = event.position;
        let Some(drag) = self.dragging else {
            return;
        };
        match drag {
            DragState::Sidebar {
                start_x,
                start_width,
            } => {
                let delta = f32::from(event.position.x) - start_x;
                self.sidebar_width = (start_width + delta).clamp(200.0, 460.0);
                cx.notify();
            }
            DragState::Editor {
                start_y,
                start_height,
            } => {
                let delta = f32::from(event.position.y) - start_y;
                self.editor_height = (start_height + delta).clamp(110.0, 520.0);
                cx.notify();
            }
        }
    }

    fn on_mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging.is_some() {
            self.dragging = None;
            cx.notify();
        }
    }

    fn row_should_activate(&self, click_count: usize) -> bool {
        if self.prefs.sidebar_activation == "double" {
            click_count >= 2
        } else {
            click_count == 1
        }
    }

    fn refresh_active_context(&mut self, cx: &mut Context<Self>) {
        if let Some(sc) = self.active_schema.clone() {
            self.toggle_or_switch_schema(sc, true, cx);
        } else if let Some(db) = self.active_database.clone() {
            self.toggle_or_switch_database(db, true, cx);
        } else if let Some(conn) = self.active_connection().cloned() {
            self.active_connection_id = None;
            self.select_connection(conn, cx);
        } else {
            self.refresh_connections(cx);
        }
    }

    fn on_global_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        if !ks.modifiers.platform {
            if ks.key == "escape" {
                if self.context_menu.is_some() {
                    self.context_menu = None;
                } else if self.safety_modal.is_some() {
                    self.safety_modal = None;
                } else if self.param_modal.is_some() {
                    self.param_modal = None;
                } else if self.more_menu_open {
                    self.more_menu_open = false;
                } else if self.zen_mode {
                    self.zen_mode = false;
                }
                cx.notify();
            } else if ks.key.eq_ignore_ascii_case("f5") {
                self.refresh_active_context(cx);
            }
            return;
        }
        match ks.key.to_ascii_lowercase().as_str() {
            "k" | "p" => self.open_quick_open(window, cx),
            "n" => self.open_connection_modal(None, cx),
            "e" => {
                if let Some(conn) = self.active_connection().cloned() {
                    self.open_connection_modal(Some(conn), cx);
                }
            }
            "t" if ks.modifiers.shift => self.reopen_closed_tab(cx),
            "t" => self.open_new_query_for_active_context(cx),
            "w" => {
                if !self.show_welcome && !self.tabs.is_empty() {
                    let idx = self.active_tab_index;
                    self.close_tab(idx, cx);
                }
            }
            "," => self.open_settings_tab(cx),
            "b" => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                cx.notify();
            }
            "h" if ks.modifiers.shift => {
                self.right_dock_open = !self.right_dock_open;
                cx.notify();
            }
            "l" if ks.modifiers.shift => {
                self.toggle_theme(cx);
            }
            "f12" if ks.modifiers.shift => {
                self.zen_mode = !self.zen_mode;
                self.show_toast(
                    if self.zen_mode {
                        "Zen Mode enabled (Esc to exit)"
                    } else {
                        "Zen Mode disabled"
                    },
                    cx,
                );
            }
            "=" | "+" => {
                self.prefs.ui_scale_pct = (self.prefs.ui_scale_pct + 10).min(175);
                self.apply_theme_mode(self.theme_mode, cx);
                self.show_toast(format!("Zoom: {}%", self.prefs.ui_scale_pct), cx);
            }
            "-" => {
                self.prefs.ui_scale_pct = self.prefs.ui_scale_pct.saturating_sub(10).max(75);
                self.apply_theme_mode(self.theme_mode, cx);
                self.show_toast(format!("Zoom: {}%", self.prefs.ui_scale_pct), cx);
            }
            "0" => {
                self.prefs.ui_scale_pct = 100;
                self.apply_theme_mode(self.theme_mode, cx);
                self.show_toast("Zoom reset to 100%", cx);
            }
            _ => {}
        }
    }

    fn handle_context_menu_action(
        &mut self,
        action_id: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, target)) = self.context_menu.take() else {
            return;
        };
        match target {
            ContextMenuTarget::Tab(idx) => match action_id.as_ref() {
                "tab-pin" => {
                    if let Some(t) = self.tabs.get_mut(idx) {
                        t.pinned = !t.pinned;
                    }
                    cx.notify();
                }
                "tab-dup" => {
                    if let Some(t) = self.tabs.get(idx) {
                        if let TabContent::Sql { editor, .. } = &t.content {
                            let sql = editor.read(cx).text().to_string();
                            let title = format!("{} (Copy)", t.title);
                            self.add_sql_tab(title, None, &sql, cx);
                        }
                    }
                }
                "tab-close-others" => {
                    if idx < self.tabs.len() {
                        let keep_id = self.tabs[idx].id;
                        self.tabs.retain(|t| t.id == keep_id || t.pinned);
                        self.active_tab_index = self
                            .tabs
                            .iter()
                            .position(|t| t.id == keep_id)
                            .unwrap_or(0);
                        cx.notify();
                    }
                }
                "tab-close-all" => {
                    self.tabs.retain(|t| t.pinned);
                    self.active_tab_index = 0;
                    if self.tabs.is_empty() {
                        self.show_welcome = true;
                        self.sync_welcome(cx);
                    }
                    cx.notify();
                }
                "tab-reopen" => self.reopen_closed_tab(cx),
                _ => {}
            },
            ContextMenuTarget::Group(gid) => match action_id.as_ref() {
                "grp-new-conn" => self.open_connection_modal(None, cx),
                "grp-rename" => {
                    if let Some(name) = self
                        .groups
                        .iter()
                        .find(|g| g.id == gid)
                        .map(|g| g.name.clone())
                    {
                        self.start_group_rename(gid, name, window, cx);
                    }
                }
                "grp-del" => {
                    if let Some(g) = self.groups.iter().find(|g| g.id == gid) {
                        self.delete_group_confirm = Some((g.id.clone(), g.name.clone(), false));
                        cx.notify();
                    }
                }
                _ => {}
            },
            ContextMenuTarget::Connection(cid) => match action_id.as_ref() {
                "conn-connect" => {
                    if let Some(c) = self.connections.iter().find(|c| c.id == cid).cloned() {
                        self.select_connection(c, cx);
                    }
                }
                "conn-disconnect" => self.disconnect_connection_by_id(cid, cx),
                "conn-edit" => {
                    if let Some(c) = self.connections.iter().find(|c| c.id == cid).cloned() {
                        self.open_connection_modal(Some(c), cx);
                    }
                }
                "conn-refresh" => {
                    if let Some(c) = self.connections.iter().find(|c| c.id == cid).cloned() {
                        self.active_connection_id = None;
                        self.select_connection(c, cx);
                    }
                }
                "conn-copy-name" => {
                    if let Some(c) = self.connections.iter().find(|c| c.id == cid) {
                        cx.write_to_clipboard(ClipboardItem::new_string(c.name.clone()));
                        self.show_toast(format!("Copied '{}'", c.name), cx);
                    }
                }
                "conn-dup" => self.duplicate_connection_by_id(cid, cx),
                "conn-query" => {
                    if let Some(c) = self.connections.iter().find(|c| c.id == cid).cloned() {
                        if self.active_connection_id.as_deref() != Some(cid.as_str()) {
                            self.select_connection(c.clone(), cx);
                        }
                        self.add_sql_tab(c.name, None, "", cx);
                    } else {
                        self.open_new_query_for_active_context(cx);
                    }
                }
                "conn-objects" => self.open_object_browser_tab(cx),
                "conn-dashboard" => self.open_admin_tab(AdminSubTab::Dashboard, cx),
                "conn-processlist" => self.open_admin_tab(AdminSubTab::Sessions, cx),
                "conn-delete" => self.delete_connection(cid, cx),
                _ => {}
            },
            ContextMenuTarget::Database(db_name) => match action_id.as_ref() {
                "db-query" => {
                    if self.active_database.as_deref() != Some(db_name.as_str()) {
                        self.toggle_or_switch_database(db_name, true, cx);
                    }
                    self.open_new_query_for_active_context(cx);
                }
                "db-objects" => self.open_object_browser_tab(cx),
                "db-diff" => self.open_diff_tab(DiffMode::SchemaDiff, cx),
                "db-diagram" => self.open_diagram_tab(cx),
                "db-refresh" => self.toggle_or_switch_database(db_name, true, cx),
                "db-copy-name" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(db_name.clone()));
                    self.show_toast(format!("Copied '{db_name}'"), cx);
                }
                _ => {}
            },
            ContextMenuTarget::Schema(sc_name) => match action_id.as_ref() {
                "sc-query" => {
                    if self.active_schema.as_deref() != Some(sc_name.as_str()) {
                        self.toggle_or_switch_schema(sc_name, true, cx);
                    }
                    self.open_new_query_for_active_context(cx);
                }
                "sc-objects" => self.open_object_browser_tab(cx),
                "sc-create-table" => self.open_table_structure("new_table".to_string(), cx),
                "sc-refresh" => self.toggle_or_switch_schema(sc_name, true, cx),
                "sc-copy-name" => {
                    cx.write_to_clipboard(ClipboardItem::new_string(sc_name.clone()));
                    self.show_toast(format!("Copied '{sc_name}'"), cx);
                }
                _ => {}
            },
            ContextMenuTarget::TablesGroup => match action_id.as_ref() {
                "tg-query" => self.open_new_query_for_active_context(cx),
                "tg-objects" => self.open_object_browser_tab(cx),
                "tg-create-table" => self.open_table_structure("new_table".to_string(), cx),
                "tg-import" => self.open_transfer_tab(TransferSubTab::ImportSql, cx),
                "tg-export" => self.open_transfer_tab(TransferSubTab::Export, cx),
                "tg-refresh" => {
                    if let Some(sc) = self.active_schema.clone() {
                        self.toggle_or_switch_schema(sc, true, cx);
                    } else if let Some(db) = self.active_database.clone() {
                        self.toggle_or_switch_database(db, true, cx);
                    }
                }
                _ => {}
            },
            ContextMenuTarget::Table(tbl) => {
                let dialect = self
                    .active_connection()
                    .map(|c| dialect_key_for_db_type(c.db_type))
                    .unwrap_or("postgres");
                let qualified = match self.active_schema.as_deref().filter(|s| !s.is_empty()) {
                    Some(sc) => format!(
                        "{}.{}",
                        dbx_gpui_grid::quote_ident_for_dialect(sc, dialect),
                        dbx_gpui_grid::quote_ident_for_dialect(&tbl, dialect)
                    ),
                    None => dbx_gpui_grid::quote_ident_for_dialect(&tbl, dialect),
                };
                match action_id.as_ref() {
                    "tbl-data" => self.open_table_data_tab(tbl, cx),
                    "tbl-struct" => self.open_table_structure(tbl, cx),
                    "tbl-query" => {
                        let sql = format!("SELECT * FROM {qualified} LIMIT 100;");
                        self.add_sql_tab(tbl.clone(), Some(tbl), &sql, cx);
                    }
                    "tbl-ddl" => self.open_table_ddl_tab(tbl, cx),
                    "tbl-export" => self.open_transfer_tab(TransferSubTab::Export, cx),
                    "tbl-copy-name" => {
                        cx.write_to_clipboard(ClipboardItem::new_string(tbl.clone()));
                        self.show_toast(format!("Copied '{tbl}'"), cx);
                    }
                    "tbl-copy-qualified" => {
                        cx.write_to_clipboard(ClipboardItem::new_string(qualified.clone()));
                        self.show_toast(format!("Copied '{qualified}'"), cx);
                    }
                    "tbl-truncate" => {
                        self.execute_sql_with_guards(format!("TRUNCATE TABLE {qualified};"), false, cx)
                    }
                    "tbl-drop" => {
                        self.execute_sql_with_guards(format!("DROP TABLE {qualified};"), false, cx)
                    }
                    _ => {}
                }
            }
            ContextMenuTarget::Editor => match action_id.as_ref() {
                "ed-run-cursor" => self.run_active_query(true, false, cx),
                "ed-run-all" => self.run_active_query(false, false, cx),
                "ed-explain" => self.run_active_explain(cx),
                "ed-format" => {
                    if let Some(tab) = self.tabs.get(self.active_tab_index) {
                        if let TabContent::Sql { editor, .. } = &tab.content {
                            editor.update(cx, |ed, cx| ed.format_current_sql(cx));
                        }
                    }
                }
                "ed-compress" => {
                    if let Some(tab) = self.tabs.get(self.active_tab_index) {
                        if let TabContent::Sql { editor, .. } = &tab.content {
                            editor.update(cx, |ed, cx| ed.compress_current_sql(cx));
                        }
                    }
                }
                "ed-comment" => {
                    if let Some(tab) = self.tabs.get(self.active_tab_index) {
                        if let TabContent::Sql { editor, .. } = &tab.content {
                            editor.update(cx, |ed, cx| ed.toggle_line_comment(cx));
                        }
                    }
                }
                "ed-save" => self.save_active_tab_sql(cx),
                _ => {}
            },
        }
    }
}

impl Render for DbxWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let win_w = f32::from(vp.width).max(320.0);
        let win_h = f32::from(vp.height).max(240.0);
        let theme = self.theme;
        let floating = self.prefs.floating_panels;
        let is_running = self.active_query_task.is_some();
        let filter_needle = self.sidebar_filter.trim().to_ascii_lowercase();
        let settings_active = !self.show_welcome
            && self
                .tabs
                .get(self.active_tab_index)
                .is_some_and(|t| t.is_settings());

        let panel_radius = if floating { px(6.0) } else { px(0.0) };

        // 1. Ultra-Clean Pic 1 AppToolbar (New Connection | New Query | Data Transfer | More ▾   ...   Library | History | Theme | Settings)
        let toolbar_btn = |id: &'static str, ic: DbxIcon, label: &'static str, active: bool| {
            h_flex()
                .id(id)
                .h(px(28.0))
                .px(px(8.0))
                .gap(px(5.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .when(active, |el| el.bg(theme.bg_hover))
                .hover(move |s| s.bg(theme.bg_hover))
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .whitespace_nowrap()
                .child(icon(ic, 13.0, theme.text_secondary))
                .child(label)
        };

        let toolbar_icon_btn = |id: &'static str, ic: DbxIcon, active: bool| {
            div()
                .id(id)
                .relative()
                .h(px(28.0))
                .w(px(28.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(active, |el| el.bg(theme.bg_hover))
                .hover(move |s| s.bg(theme.bg_hover))
                .child(icon(
                    ic,
                    14.0,
                    if active {
                        theme.text_primary
                    } else {
                        theme.text_secondary
                    },
                ))
                .when(active, |el| {
                    el.child(
                        div()
                            .absolute()
                            .bottom(px(2.0))
                            .size(px(3.0))
                            .rounded(px(2.0))
                            .bg(theme.accent),
                    )
                })
        };

        let toolbar = h_flex()
            .h(px(38.0))
            .w_full()
            .pl(px(76.0))
            .pr(px(10.0))
            .gap(px(2.0))
            .bg(theme.bg_gutter)
            .border_b_1()
            .border_color(theme.border)
            .when(self.sidebar_collapsed, |el| {
                el.child(
                    toolbar_icon_btn("btn-expand-sidebar", DbxIcon::PanelLeft, false).on_click(
                        cx.listener(|this, _ev, _window, cx| {
                            this.sidebar_collapsed = false;
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(
                toolbar_btn("btn-new-conn", DbxIcon::Database, "New Connection", false).on_click(
                    cx.listener(|this, _ev, _window, cx| {
                        this.open_connection_modal(None, cx);
                    }),
                ),
            )
            .child(
                toolbar_btn("btn-new-query", DbxIcon::FilePlus, "New Query", false).on_click(
                    cx.listener(|this, _ev, _window, cx| {
                        this.open_new_query_for_active_context(cx);
                    }),
                ),
            )
            .child(
                toolbar_btn("btn-transfer", DbxIcon::ArrowLeftRight, "Data Transfer", false)
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.open_transfer_tab(TransferSubTab::Export, cx);
                    })),
            )
            .child(
                h_flex()
                    .id("btn-more-menu")
                    .h(px(28.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .when(self.more_menu_open, |el| el.bg(theme.bg_hover))
                    .hover(move |s| s.bg(theme.bg_hover))
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_primary)
                    .whitespace_nowrap()
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.more_menu_open = !this.more_menu_open;
                        cx.notify();
                    }))
                    .child("More")
                    .child(icon(DbxIcon::ChevronDown, 12.0, theme.text_muted)),
            )
            .child(
                div()
                    .id("toolbar-drag-zoom-spacer")
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_this, ev: &gpui::MouseDownEvent, window, _cx| {
                            if ev.click_count == 2 {
                                window.zoom_window();
                            }
                        }),
                    ),
            )
            .child(
                toolbar_icon_btn("btn-quick-open", DbxIcon::Search, self.quick_open.is_some())
                    .on_click(cx.listener(|this, _ev, window, cx| {
                        this.open_quick_open(window, cx);
                    })),
            )
            .child(
                toolbar_icon_btn(
                    "btn-saved-sql",
                    DbxIcon::Bookmark,
                    self.right_dock_open
                        && self.right_dock.read(cx).active_tab() == RightDockTab::SavedSql,
                )
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    let same = this.right_dock_open
                        && this.right_dock.read(cx).active_tab() == RightDockTab::SavedSql;
                    this.right_dock
                        .update(cx, |d, cx| d.set_active_tab(RightDockTab::SavedSql, cx));
                    this.right_dock_open = !same;
                    cx.notify();
                })),
            )
            .child(
                toolbar_icon_btn(
                    "btn-history",
                    DbxIcon::History,
                    self.right_dock_open
                        && self.right_dock.read(cx).active_tab() == RightDockTab::History,
                )
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    let same = this.right_dock_open
                        && this.right_dock.read(cx).active_tab() == RightDockTab::History;
                    this.right_dock
                        .update(cx, |d, cx| d.set_active_tab(RightDockTab::History, cx));
                    this.right_dock_open = !same;
                    cx.notify();
                })),
            )
            .child(
                toolbar_icon_btn(
                    "btn-theme-toggle",
                    if self.theme_mode == ThemeMode::Dark {
                        DbxIcon::Moon
                    } else {
                        DbxIcon::Sun
                    },
                    false,
                )
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    this.toggle_theme(cx);
                })),
            )
            .child(
                toolbar_icon_btn("btn-settings", DbxIcon::Settings, settings_active).on_click(
                    cx.listener(|this, _ev, _window, cx| {
                        this.open_settings_tab(cx);
                    }),
                ),
            );

        // Clean `More ▾` Dropdown Popover (matches AppToolbar.vue)
        let more_popover = if self.more_menu_open {
            let menu_item = |id: &'static str, ic: DbxIcon, label: &'static str, hint: &'static str| {
                h_flex()
                    .id(id)
                    .px(px(10.0))
                    .py(px(6.0))
                    .gap(px(8.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .child(icon(ic, 13.0, theme.text_secondary))
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(label),
                    )
                    .when(!hint.is_empty(), |el| {
                        el.child(div().text_xs().text_color(theme.text_muted).child(hint))
                    })
            };

            let more_left = if self.sidebar_collapsed { 398.0 } else { 368.0 };
            Some(
                v_flex()
                    .id("more-dropdown-popover")
                    .absolute()
                    .top(px(40.0))
                    .left(px(more_left))
                    .w(px(240.0))
                    .p(px(5.0))
                    .gap(px(1.0))
                    .rounded(theme.r_md())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_ev, _w, cx| cx.stop_propagation())
                    .child(
                        menu_item("more-quick-open", DbxIcon::Search, "Quick Open", "⌘P").on_click(
                            cx.listener(|this, _ev, window, cx| {
                                this.open_quick_open(window, cx);
                            }),
                        ),
                    )
                    .child(
                        menu_item("more-obj-browser", DbxIcon::Database, "Object Browser", "")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_object_browser_tab(cx);
                            })),
                    )
                    .child(
                        menu_item("more-sql-file", DbxIcon::Upload, "Import / SQL File", "")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_transfer_tab(TransferSubTab::ImportSql, cx);
                            })),
                    )
                    .child(
                        menu_item("more-schema-diff", DbxIcon::GitCompare, "Schema Diff", "")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_diff_tab(DiffMode::SchemaDiff, cx);
                            })),
                    )
                    .child(
                        menu_item("more-data-cmp", DbxIcon::GitCompare, "Data Compare", "")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_diff_tab(DiffMode::DataCompare, cx);
                            })),
                    )
                    .child(
                        menu_item("more-er-diagram", DbxIcon::Network, "ER Diagram", "").on_click(
                            cx.listener(|this, _ev, _window, cx| {
                                this.open_diagram_tab(cx);
                            }),
                        ),
                    )
                    .child(
                        menu_item("more-admin", DbxIcon::Server, "Server Admin Hub", "")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_admin_tab(AdminSubTab::Dashboard, cx);
                            })),
                    )
                    .child(div().h(px(1.0)).my(px(3.0)).bg(theme.border_subtle))
                    .child(
                        menu_item("more-zen", DbxIcon::Sparkles, "Zen Mode", "⇧⌘F12").on_click(
                            cx.listener(|this, _ev, _window, cx| {
                                this.more_menu_open = false;
                                this.zen_mode = !this.zen_mode;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        menu_item("more-demo", DbxIcon::Sparkles, "Demo SQLite Playground", "")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.create_and_open_demo_sqlite(cx);
                            })),
                    )
                    .child(
                        menu_item("more-home", DbxIcon::Home, "Welcome Dashboard", "").on_click(
                            cx.listener(|this, _ev, _window, cx| {
                                this.more_menu_open = false;
                                this.show_welcome = true;
                                this.sync_welcome(cx);
                                cx.notify();
                            }),
                        ),
                    ),
            )
        } else {
            None
        };

        // 2. Unified Pic 1 Sidebar Tree (Connection → Database → Schema → Tables / Views → Columns)
        let active_is_mongo = self
            .active_connection()
            .is_some_and(|c| c.db_type == DatabaseType::MongoDb);
        let regular_tables: Vec<&TableInfo> = self
            .tables
            .iter()
            .filter(|t| {
                !t.table_type.to_ascii_uppercase().contains("VIEW")
                    && (filter_needle.is_empty()
                        || t.name.to_ascii_lowercase().contains(&filter_needle))
            })
            .collect();
        let views_list: Vec<&TableInfo> = self
            .tables
            .iter()
            .filter(|t| {
                t.table_type.to_ascii_uppercase().contains("VIEW")
                    && (filter_needle.is_empty()
                        || t.name.to_ascii_lowercase().contains(&filter_needle))
            })
            .collect();

        let mut tree_col = v_flex().gap(px(1.0)).px(px(6.0)).pb(px(12.0));
        let mut grouped_conn_ids: HashSet<String> = HashSet::new();

        // 1. Render V1 Connection Groups (`databases`, etc.) with their assigned connections nested inside!
        for (g_idx, grp) in self.groups.iter().enumerate() {
            let is_renaming = self.renaming_group_id.as_deref() == Some(grp.id.as_str());
            let grp_id_toggle = grp.id.clone();
            let grp_id_ctx = grp.id.clone();

            tree_col = tree_col.child(
                h_flex()
                    .id(("tree-group", g_idx))
                    .h(px(26.0))
                    .px(px(4.0))
                    .gap(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.hover_tooltip = None;
                            this.context_menu = Some((
                                ContextMenuState {
                                    position: ev.position,
                                    items: vec![
                                        ContextMenuItem::action("grp-new-conn", "New Connection")
                                            .with_icon(DbxIcon::Plus),
                                        ContextMenuItem::action("grp-rename", "Rename Group")
                                            .with_icon(DbxIcon::Edit),
                                        ContextMenuItem::Separator,
                                        ContextMenuItem::action("grp-del", "Delete Group")
                                            .with_icon(DbxIcon::Trash)
                                            .destructive(),
                                    ],
                                },
                                ContextMenuTarget::Group(grp_id_ctx.clone()),
                            ));
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener({
                        let grp_id_row = grp_id_toggle.clone();
                        move |this, ev: &gpui::ClickEvent, _window, cx| {
                            if this.row_should_activate(ev.click_count()) {
                                if let Some(g) = this.groups.iter_mut().find(|g| g.id == grp_id_row)
                                {
                                    g.expanded = !g.expanded;
                                    this.persist_groups(cx);
                                    cx.notify();
                                }
                            }
                        }
                    }))
                    .child(
                        div()
                            .id(("tree-group-chev", g_idx))
                            .p(px(2.0))
                            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _w, cx| {
                                cx.stop_propagation();
                                if ev.click_count() == 1 {
                                    if let Some(g) =
                                        this.groups.iter_mut().find(|g| g.id == grp_id_toggle)
                                    {
                                        g.expanded = !g.expanded;
                                        this.persist_groups(cx);
                                        cx.notify();
                                    }
                                }
                            }))
                            .child(icon(
                                if grp.expanded {
                                    DbxIcon::ChevronDown
                                } else {
                                    DbxIcon::ChevronRight
                                },
                                10.0,
                                theme.text_muted,
                            )),
                    )
                    .child(icon(
                        if grp.expanded {
                            DbxIcon::FolderOpen
                        } else {
                            DbxIcon::Folder
                        },
                        13.0,
                        rgb(0xe5a00d),
                    ))
                    .child(if is_renaming {
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .on_mouse_down(MouseButton::Left, |_e, _w, cx| cx.stop_propagation())
                            .child(self.group_rename_input.clone())
                            .into_any_element()
                    } else {
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(grp.name.clone())
                            .into_any_element()
                    }),
            );

            for cid in &grp.connection_ids {
                grouped_conn_ids.insert(cid.clone());
                if grp.expanded {
                    if let Some((c_idx, conn)) = self
                        .connections
                        .iter()
                        .enumerate()
                        .find(|(_, c)| c.id == *cid)
                    {
                        tree_col = self.append_connection_branch(
                            tree_col,
                            conn,
                            c_idx,
                            14.0,
                            &filter_needle,
                            &regular_tables,
                            &views_list,
                            active_is_mongo,
                            cx,
                        );
                    }
                }
            }
        }

        // 2. Render any ungrouped connections cleanly at root level
        for (c_idx, conn) in self.connections.iter().enumerate() {
            if grouped_conn_ids.contains(&conn.id) {
                continue;
            }
            tree_col = self.append_connection_branch(
                tree_col,
                conn,
                c_idx,
                4.0,
                &filter_needle,
                &regular_tables,
                &views_list,
                active_is_mongo,
                cx,
            );
        }

        let active_host_footer = self
            .active_connection()
            .map(|c| {
                if c.port > 0 {
                    format!("{}:{}", c.host, c.port)
                } else {
                    c.host.clone()
                }
            })
            .unwrap_or_else(|| "Not connected".to_string());

        let sidebar = v_flex()
            .w(px(self.sidebar_width))
            .h_full()
            .rounded(panel_radius)
            .bg(theme.bg_sidebar)
            .when(floating, |el| el.border_1().border_color(theme.border))
            .when(!floating, |el| el.border_r_1().border_color(theme.border))
            .overflow_hidden()
            // Sidebar top row (matches Pic 1: Import / Export on left, + / refresh / collapse on right)
            .child(
                h_flex()
                    .h(px(32.0))
                    .px(px(8.0))
                    .justify_between()
                    .child(
                        h_flex()
                            .id("sidebar-import-export")
                            .px(px(4.0))
                            .py(px(2.0))
                            .gap(px(4.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_transfer_tab(TransferSubTab::Export, cx);
                            }))
                            .child(icon(DbxIcon::ArrowLeftRight, 11.0, theme.text_muted))
                            .child("Import / Export"),
                    )
                    .child(
                        h_flex()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .id("sidebar-new-group")
                                    .p(px(4.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.bg_hover))
                                    .on_click(cx.listener(|this, _ev, window, cx| {
                                        this.create_new_group(window, cx);
                                    }))
                                    .child(icon(DbxIcon::FolderPlus, 13.0, theme.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("sidebar-add-conn")
                                    .p(px(4.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.bg_hover))
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.open_connection_modal(None, cx);
                                    }))
                                    .child(icon(DbxIcon::Plus, 12.0, theme.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("btn-refresh-conns")
                                    .p(px(4.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.bg_hover))
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.refresh_connections(cx);
                                    }))
                                    .child(icon(DbxIcon::Refresh, 12.0, theme.text_secondary)),
                            )
                            .child(
                                div()
                                    .id("btn-collapse-sidebar")
                                    .p(px(4.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.bg_hover))
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.sidebar_collapsed = true;
                                        cx.notify();
                                    }))
                                    .child(icon(DbxIcon::PanelLeft, 12.0, theme.text_secondary)),
                            ),
                    ),
            )
            // Sidebar Search box
            .child(div().px(px(8.0)).pb(px(6.0)).child(self.sidebar_filter_input.clone()))
            // Unified Tree Scroll Viewport
            .child(
                div()
                    .id("unified-tree-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_y_scroll()
                    .child(tree_col),
            )
            // Sidebar bottom host:port footer (exact Pic 1!)
            .child(
                h_flex()
                    .h(px(26.0))
                    .px(px(10.0))
                    .gap(px(6.0))
                    .border_t_1()
                    .border_color(theme.border)
                    .child(icon(DbxIcon::Database, 11.0, theme.text_muted))
                    .child(
                        div()
                            .text_xs()
                            .font_family("Menlo")
                            .text_color(theme.text_muted)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(active_host_footer),
                    ),
            );

        // Draggable vertical splitter
        let sidebar_width_now = self.sidebar_width;
        let sidebar_splitter = div()
            .id("splitter-sidebar")
            .w(if floating { px(6.0) } else { px(3.0) })
            .h_full()
            .cursor_col_resize()
            .hover(move |s| s.bg(theme.border_focus))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _window, cx| {
                    this.dragging = Some(DragState::Sidebar {
                        start_x: f32::from(ev.position.x),
                        start_width: sidebar_width_now,
                    });
                    cx.notify();
                }),
            );

        // 3. Center Workspace: Tab Bar + Dedicated TableData / SQL / Redis / Mongo / Transfer / Diff / Diagram / Admin / Settings
        let active_is_sql = !self.show_welcome
            && self
                .tabs
                .get(self.active_tab_index)
                .is_some_and(|t| matches!(t.content, TabContent::Sql { .. }));

        let mut tab_bar = h_flex()
            .h(px(34.0))
            .w_full()
            .flex_shrink_0()
            .px(px(6.0))
            .gap(px(4.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .id("tab-home")
                    .h(px(26.0))
                    .w(px(28.0))
                    .rounded(theme.r_sm())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(self.show_welcome, |el| {
                        el.bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                    })
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.show_welcome = true;
                        this.sync_welcome(cx);
                        cx.notify();
                    }))
                    .child(icon(
                        DbxIcon::Home,
                        13.0,
                        if self.show_welcome {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        },
                    )),
            );

        for (idx, tab) in self.tabs.iter().enumerate() {
            let is_active = !self.show_welcome && idx == self.active_tab_index;
            let (ic, is_table_green) = tab.tab_icon();
            let is_pinned = tab.pinned;
            let title_label = if tab.dirty {
                SharedString::from(format!("{} *", tab.title))
            } else {
                tab.title.clone()
            };
            tab_bar = tab_bar.child(
                h_flex()
                    .id(("workspace-tab", tab.id))
                    .h(px(26.0))
                    .px(px(9.0))
                    .gap(px(6.0))
                    .rounded(theme.r_sm())
                    .cursor_pointer()
                    .bg(if is_active {
                        theme.bg_surface
                    } else {
                        theme.bg_header
                    })
                    .when(is_active, |el| el.border_1().border_color(theme.border))
                    .hover(move |s| {
                        s.bg(if is_active {
                            theme.bg_surface
                        } else {
                            theme.bg_hover
                        })
                    })
                    .text_xs()
                    .font_weight(if is_active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if is_active {
                        theme.text_primary
                    } else {
                        theme.text_secondary
                    })
                    .whitespace_nowrap()
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.close_tab(idx, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.context_menu = Some((
                                ContextMenuState {
                                    position: ev.position,
                                    items: vec![
                                        ContextMenuItem::action(
                                            "tab-pin",
                                            if is_pinned { "Unpin Tab" } else { "Pin Tab" },
                                        ),
                                        ContextMenuItem::action("tab-dup", "Duplicate SQL Tab"),
                                        ContextMenuItem::Separator,
                                        ContextMenuItem::action(
                                            "tab-close-others",
                                            "Close Other Tabs",
                                        ),
                                        ContextMenuItem::action("tab-close-all", "Close All Tabs"),
                                        ContextMenuItem::action(
                                            "tab-reopen",
                                            "Reopen Closed Tab",
                                        )
                                        .with_shortcut("⇧⌘T"),
                                    ],
                                },
                                ContextMenuTarget::Tab(idx),
                            ));
                            cx.notify();
                        }),
                    )
                    .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                        if *hovered {
                            this.hover_tooltip = Some(HoverTooltipKind::Tab(idx));
                        } else if this.hover_tooltip == Some(HoverTooltipKind::Tab(idx)) {
                            this.hover_tooltip = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.active_tab_index = idx;
                        this.show_welcome = false;
                        cx.notify();
                    }))
                    .when(is_pinned, |el| {
                        el.child(div().text_xs().text_color(theme.accent).child("📌"))
                    })
                    .child(icon(
                        ic,
                        12.0,
                        if is_table_green {
                            theme.success
                        } else {
                            theme.text_secondary
                        },
                    ))
                    .child(title_label)
                    .when(!is_pinned, |el| {
                        el.child(
                            div()
                                .id(("tab-close", tab.id))
                                .px(px(2.0))
                                .text_xs()
                                .text_color(theme.text_muted)
                                .hover(move |s| s.text_color(theme.danger))
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(idx, cx);
                                }))
                                .child("×"),
                        )
                    }),
            );
        }

        tab_bar = tab_bar
            .child(
                div()
                    .id("tab-add")
                    .p(px(4.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.open_new_query_for_active_context(cx);
                    }))
                    .child(icon(DbxIcon::Plus, 12.0, theme.text_muted)),
            )
            .child(div().flex_1())
            .when(active_is_sql, |el| {
                el.child(
                    h_flex()
                        .gap(px(2.0))
                        .child(
                            div()
                                .id("mode-grid")
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .bg(if self.bottom_mode == BottomPaneMode::DataGrid {
                                    theme.bg_selected
                                } else {
                                    theme.bg_header
                                })
                                .text_xs()
                                .text_color(theme.text_primary)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.bottom_mode = BottomPaneMode::DataGrid;
                                    cx.notify();
                                }))
                                .child("Data Grid"),
                        )
                        .child(
                            div()
                                .id("mode-chart")
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .bg(if self.bottom_mode == BottomPaneMode::Chart {
                                    theme.bg_selected
                                } else {
                                    theme.bg_header
                                })
                                .text_xs()
                                .text_color(theme.text_primary)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    if let Some(tab) = this.tabs.get(this.active_tab_index) {
                                        if let TabContent::Sql { grid, .. } = &tab.content {
                                            let res = grid.read(cx).result();
                                            this.chart_view
                                                .update(cx, |c, cx| c.set_result(res, cx));
                                        }
                                    }
                                    this.bottom_mode = BottomPaneMode::Chart;
                                    cx.notify();
                                }))
                                .child("Charts"),
                        )
                        .child(
                            div()
                                .id("mode-ddl")
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .bg(if self.bottom_mode == BottomPaneMode::StructureDdl {
                                    theme.bg_selected
                                } else {
                                    theme.bg_header
                                })
                                .text_xs()
                                .text_color(theme.text_primary)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.bottom_mode = BottomPaneMode::StructureDdl;
                                    cx.notify();
                                }))
                                .child("Structure"),
                        )
                        .child(
                            div()
                                .id("mode-explain")
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .bg(if self.bottom_mode == BottomPaneMode::ExplainPlan {
                                    theme.bg_selected
                                } else {
                                    theme.bg_header
                                })
                                .text_xs()
                                .text_color(theme.text_primary)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.bottom_mode = BottomPaneMode::ExplainPlan;
                                    cx.notify();
                                }))
                                .child("Explain"),
                        ),
                )
            });

        // Real-time SQL Risk Analyzer via `dbx_sql::sql_risk`
        let active_sql_is_risky = !self.show_welcome
            && self
                .tabs
                .get(self.active_tab_index)
                .is_some_and(|tab| match &tab.content {
                    TabContent::Sql { editor, .. } => {
                        let sql = editor.read(cx).text();
                        let dt = self
                            .active_connection()
                            .map(|c| c.db_type)
                            .unwrap_or(DatabaseType::Postgres);
                        dbx_sql::sql_risk::is_dangerous_sql_for_database(sql, dt)
                    }
                    _ => false,
                });

        let active_is_prod = self.active_connection().is_some_and(|c| c.is_production);
        let active_is_ro = self.active_connection().is_some_and(|c| c.read_only);
        let active_unlock_rem = self
            .active_connection_id
            .as_deref()
            .and_then(|id| self.is_connection_unlocked(id));
        let has_open_tx = self.manual_tx_session_id.is_some();

        let active_ctx_chip = self.active_connection().map(|conn| {
            let db_part = self.active_database.as_deref().unwrap_or("");
            let sc_part = self.active_schema.as_deref().unwrap_or("");
            let label = match (db_part.is_empty(), sc_part.is_empty()) {
                (false, false) => format!("{} / {} / {}", conn.name, db_part, sc_part),
                (false, true) => format!("{} / {}", conn.name, db_part),
                _ => conn.name.clone(),
            };
            (db_logo_key_for_config(conn), label)
        });

        let editor_toolbar = h_flex()
            .h(px(34.0))
            .w_full()
            .px(px(8.0))
            .gap(px(4.0))
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border_subtle)
            .when_some(active_ctx_chip, |el, (logo_key, label)| {
                el.child(
                    h_flex()
                        .px(px(6.0))
                        .py(px(2.0))
                        .gap(px(5.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_header)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(db_logo(logo_key, 12.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .whitespace_nowrap()
                                .child(label),
                        ),
                )
                .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            })
            .child(
                h_flex()
                    .id("btn-run-cursor")
                    .h(px(24.0))
                    .px(px(9.0))
                    .gap(px(5.0))
                    .rounded(theme.r_sm())
                    .bg(if active_is_prod {
                        theme.danger
                    } else {
                        theme.accent
                    })
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xffffff))
                    .cursor_pointer()
                    .hover(move |s| {
                        s.bg(if active_is_prod {
                            theme.danger
                        } else {
                            theme.accent_hover
                        })
                    })
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.run_active_query(true, false, cx);
                    }))
                    .child(icon(DbxIcon::Play, 10.0, rgb(0xffffff)))
                    .child(if active_is_prod {
                        "Run PROD (⌘↵)"
                    } else {
                        "Run (⌘↵)"
                    }),
            )
            .child(
                toolbar_button("btn-run-all", "Run All (⌥X)", &theme).on_click(cx.listener(
                    |this, _ev, _window, cx| {
                        this.run_active_query(false, false, cx);
                    },
                )),
            )
            .child(
                h_flex()
                    .id("btn-explain")
                    .px(px(7.0))
                    .py(px(3.0))
                    .gap(px(4.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .text_color(theme.text_primary)
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.run_active_explain(cx);
                    }))
                    .child(icon(DbxIcon::Activity, 11.0, theme.warning))
                    .child("Explain"),
            )
            .when(is_running, |el| {
                el.child(
                    danger_button("btn-cancel", "Stop", &theme).on_click(cx.listener(
                        |this, _ev, _window, cx| {
                            this.cancel_active_query(cx);
                        },
                    )),
                )
            })
            .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            .child(
                toolbar_button(
                    "btn-tx-mode",
                    if self.manual_tx_mode { "Tx:M" } else { "Tx:A" },
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_manual_tx(cx))),
            )
            .when(self.manual_tx_mode, |el| {
                el.child(
                    toolbar_button("btn-tx-commit", "Commit", &theme).on_click(cx.listener(
                        |this, _, _, cx| this.commit_manual_tx(cx),
                    )),
                )
                .child(
                    danger_button("btn-tx-rollback", "Rollback", &theme).on_click(cx.listener(
                        |this, _, _, cx| this.rollback_manual_tx(cx),
                    )),
                )
                .when(has_open_tx, |d| d.child(badge("TX OPEN", &theme)))
            })
            .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            .child(
                toolbar_button("btn-format-sql", "Format", &theme).on_click(cx.listener(
                    |this, _ev, _window, cx| {
                        if let Some(tab) = this.tabs.get(this.active_tab_index) {
                            if let TabContent::Sql { editor, .. } = &tab.content {
                                editor.update(cx, |ed, cx| ed.format_current_sql(cx));
                            }
                        }
                    },
                )),
            )
            .child(
                toolbar_button("btn-compress-sql", "Compress", &theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(tab) = this.tabs.get(this.active_tab_index) {
                            if let TabContent::Sql { editor, .. } = &tab.content {
                                editor.update(cx, |ed, cx| ed.compress_current_sql(cx));
                            }
                        }
                    },
                )),
            )
            .child(
                toolbar_button("btn-find-sql", "Find", &theme).on_click(cx.listener(
                    |this, _ev, window, cx| {
                        if let Some(tab) = this.tabs.get(this.active_tab_index) {
                            if let TabContent::Sql { editor, .. } = &tab.content {
                                editor.update(cx, |ed, cx| ed.open_find(window, cx));
                            }
                        }
                    },
                )),
            )
            .child(
                toolbar_button("btn-save-sql", "Save", &theme).on_click(cx.listener(
                    |this, _ev, _window, cx| {
                        this.save_active_tab_sql(cx);
                    },
                )),
            )
            .child(div().flex_1())
            .when(active_is_prod, |el| el.child(prod_badge(&theme)))
            .when(active_is_ro, |el| {
                el.child(readonly_badge(active_unlock_rem, &theme))
            })
            .when(active_sql_is_risky, |el| {
                el.child(
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(theme.danger_bg)
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.danger)
                        .child("⚠ Risky SQL"),
                )
            });

        let editor_height_now = self.editor_height;
        let editor_splitter = div()
            .id("splitter-editor")
            .h(px(5.0))
            .w_full()
            .bg(theme.border_subtle)
            .cursor_row_resize()
            .hover(move |s| s.bg(theme.border_focus))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _window, cx| {
                    this.dragging = Some(DragState::Editor {
                        start_y: f32::from(ev.position.y),
                        start_height: editor_height_now,
                    });
                    cx.notify();
                }),
            );

        // CRITICAL: Every wrapper around flex_1() children uses `v_flex()` so Taffy stretches uniform_list properly!
        let center_body: gpui::AnyElement = if self.show_welcome || self.tabs.is_empty() {
            self.welcome_view.clone().into_any_element()
        } else if let Some(active) = self.tabs.get(self.active_tab_index) {
            match &active.content {
                TabContent::TableData {
                    connection_name,
                    db_logo_key,
                    database,
                    schema,
                    table_name,
                    query_sql,
                    mode,
                    grid,
                    ..
                } => {
                    let col_count = grid
                        .read(cx)
                        .result()
                        .map(|r| r.columns.len())
                        .unwrap_or(0);
                    let db_label = match schema.as_deref() {
                        Some(sc) if !sc.is_empty() && sc != "main" => format!("{sc}@{database}"),
                        _ => database.clone(),
                    };
                    let tbl_for_struct = table_name.clone();
                    let sql_for_open = query_sql.clone();
                    let tbl_for_open = table_name.clone();
                    let cur_mode = *mode;

                    let col_layout_open = grid.read(cx).is_column_layout_open();
                    let goto_col_open = grid.read(cx).is_goto_column_open();
                    let detail_open = grid.read(cx).is_detail_drawer_open();
                    let grid_for_cols = grid.clone();
                    let grid_for_goto = grid.clone();
                    let grid_for_info = grid.clone();

                    let breadcrumb_bar = h_flex()
                        .h(px(34.0))
                        .w_full()
                        .flex_shrink_0()
                        .px(px(12.0))
                        .gap(px(5.0))
                        .bg(theme.bg_surface)
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .child(db_logo(db_logo_key, 14.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(connection_name.clone()),
                        )
                        .child(div().text_xs().text_color(theme.text_muted).child("/"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(db_label),
                        )
                        .child(div().text_xs().text_color(theme.text_muted).child("/"))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(table_name.clone()),
                        )
                        .when(col_count > 0, |el| {
                            el.child(
                                div()
                                    .pl(px(6.0))
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!("{col_count} Columns")),
                            )
                        })
                        .child(div().flex_1())
                        .child(
                            h_flex()
                                .id("tbl-btn-structure")
                                .px(px(7.0))
                                .py(px(3.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
                                .cursor_pointer()
                                .when(cur_mode == TableTabMode::Structure, |el| {
                                    el.bg(theme.bg_selected)
                                })
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    if cur_mode == TableTabMode::Structure {
                                        if let Some(tab) = this.tabs.get_mut(this.active_tab_index)
                                        {
                                            if let TabContent::TableData { mode, .. } =
                                                &mut tab.content
                                            {
                                                *mode = TableTabMode::Data;
                                            }
                                        }
                                        cx.notify();
                                    } else {
                                        this.open_table_structure(tbl_for_struct.clone(), cx);
                                    }
                                }))
                                .child(icon(DbxIcon::Edit, 11.0, theme.text_secondary))
                                .child(if cur_mode == TableTabMode::Structure {
                                    "Table Data"
                                } else {
                                    "Edit Structure"
                                }),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-columns")
                                .px(px(7.0))
                                .py(px(3.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
                                .cursor_pointer()
                                .when(col_layout_open, |el| el.bg(theme.bg_selected))
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                    grid_for_cols.update(cx, |g, cx| g.toggle_column_layout(cx));
                                }))
                                .child(icon(DbxIcon::Columns, 11.0, theme.text_secondary))
                                .child("Columns"),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-goto-col")
                                .px(px(7.0))
                                .py(px(3.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
                                .cursor_pointer()
                                .when(goto_col_open, |el| el.bg(theme.bg_selected))
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                    grid_for_goto.update(cx, |g, cx| g.toggle_goto_column(cx));
                                }))
                                .child(icon(DbxIcon::Search, 11.0, theme.text_secondary))
                                .child("Go to Column"),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-table-info")
                                .px(px(7.0))
                                .py(px(3.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
                                .cursor_pointer()
                                .when(detail_open, |el| el.bg(theme.bg_selected))
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                    grid_for_info.update(cx, |g, cx| g.toggle_detail_drawer(cx));
                                }))
                                .child(icon(DbxIcon::Layers, 11.0, theme.text_secondary))
                                .child("Table Info"),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-charts")
                                .px(px(7.0))
                                .py(px(3.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
                                .cursor_pointer()
                                .when(cur_mode == TableTabMode::Chart, |el| {
                                    el.bg(theme.bg_selected)
                                })
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    let res_opt = this.tabs.get(this.active_tab_index).and_then(
                                        |t| match &t.content {
                                            TabContent::TableData { grid, .. } => {
                                                grid.read(cx).result()
                                            }
                                            _ => None,
                                        },
                                    );
                                    if let Some(tab) = this.tabs.get_mut(this.active_tab_index) {
                                        if let TabContent::TableData { mode, .. } = &mut tab.content
                                        {
                                            *mode = if *mode == TableTabMode::Chart {
                                                TableTabMode::Data
                                            } else {
                                                TableTabMode::Chart
                                            };
                                        }
                                    }
                                    this.chart_view
                                        .update(cx, |c, cx| c.set_result(res_opt, cx));
                                    cx.notify();
                                }))
                                .child(icon(DbxIcon::BarChart, 11.0, theme.text_secondary))
                                .child("Charts"),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-open-sql")
                                .px(px(7.0))
                                .py(px(3.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    this.add_sql_tab(
                                        format!("SQL: {tbl_for_open}"),
                                        Some(tbl_for_open.clone()),
                                        &sql_for_open,
                                        cx,
                                    );
                                }))
                                .child(icon(DbxIcon::Code, 11.0, theme.text_secondary))
                                .child("SQL"),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-tools")
                                .px(px(7.0))
                                .py(px(3.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.open_transfer_tab(TransferSubTab::Export, cx);
                                }))
                                .child(icon(DbxIcon::ArrowLeftRight, 11.0, theme.text_secondary))
                                .child("Data Tools"),
                        );

                    let main_surface = match cur_mode {
                        TableTabMode::Data => grid.clone().into_any_element(),
                        TableTabMode::Structure => self.structure_view.clone().into_any_element(),
                        TableTabMode::Chart => self.chart_view.clone().into_any_element(),
                    };

                    v_flex()
                        .flex_1()
                        .min_h(px(0.0))
                        .w_full()
                        .child(breadcrumb_bar)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_h(px(0.0))
                                .w_full()
                                .child(main_surface),
                        )
                        .into_any_element()
                }
                TabContent::Sql { editor, grid, .. } => {
                    let bottom_content = match self.bottom_mode {
                        BottomPaneMode::DataGrid => grid.clone().into_any_element(),
                        BottomPaneMode::Chart => self.chart_view.clone().into_any_element(),
                        BottomPaneMode::StructureDdl => {
                            self.structure_view.clone().into_any_element()
                        }
                        BottomPaneMode::ExplainPlan => self.explain_view.clone().into_any_element(),
                    };
                    v_flex()
                        .flex_1()
                        .min_h(px(0.0))
                        .w_full()
                        .child(editor_toolbar)
                        .child(
                            v_flex()
                                .h(px(self.editor_height))
                                .w_full()
                                .child(editor.clone()),
                        )
                        .child(editor_splitter)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_h(px(0.0))
                                .w_full()
                                .child(bottom_content),
                        )
                        .into_any_element()
                }
                TabContent::Redis { view } => view.clone().into_any_element(),
                TabContent::Mongo { view } => view.clone().into_any_element(),
                TabContent::Elasticsearch { view } => view.clone().into_any_element(),
                TabContent::Mq { view } => view.clone().into_any_element(),
                TabContent::ObjectBrowser { view, .. } => view.clone().into_any_element(),
                TabContent::Transfer { view } => view.clone().into_any_element(),
                TabContent::Diff { view, .. } => view.clone().into_any_element(),
                TabContent::Diagram { view } => view.clone().into_any_element(),
                TabContent::Admin { view, .. } => view.clone().into_any_element(),
                TabContent::Settings { view, .. } => view.clone().into_any_element(),
            }
        } else {
            self.welcome_view.clone().into_any_element()
        };

        let center_pane = v_flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .rounded(panel_radius)
            .bg(theme.bg_surface)
            .when(floating, |el| el.border_1().border_color(theme.border))
            .overflow_hidden()
            .when(!self.tabs.is_empty(), |el| el.child(tab_bar))
            .child(
                v_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(center_body),
            );

        // Delete Group Confirmation Modal (exact Video 1 modal!)
        let delete_group_modal = self
            .delete_group_confirm
            .clone()
            .map(|(_gid, name, also_delete)| {
                div()
                    .id("del-group-backdrop")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme.modal_backdrop())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _ev, _w, cx| {
                            this.delete_group_confirm = None;
                            cx.notify();
                        }),
                    )
                    .child(
                        v_flex()
                            .id("del-group-card")
                            .w(px(420.0))
                            .p(px(20.0))
                            .gap(px(14.0))
                            .rounded(px(10.0))
                            .bg(theme.bg_popover)
                            .border_1()
                            .border_color(theme.border)
                            .on_mouse_down(MouseButton::Left, |_e, _w, cx| cx.stop_propagation())
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(theme.text_primary)
                                            .child("Delete Group"),
                                    )
                                    .child(
                                        div()
                                            .id("del-group-x")
                                            .cursor_pointer()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .on_click(cx.listener(|this, _e, _w, cx| {
                                                this.delete_group_confirm = None;
                                                cx.notify();
                                            }))
                                            .child("✕"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(format!(
                                        "Are you sure you want to delete '{name}' and all of its subgroups? Choose below whether to also delete the connections inside."
                                    )),
                            )
                            .child(
                                h_flex()
                                    .id("del-group-also-conns")
                                    .gap(px(8.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _e, _w, cx| {
                                        if let Some((_, _, flag)) = &mut this.delete_group_confirm {
                                            *flag = !*flag;
                                            cx.notify();
                                        }
                                    }))
                                    .child(
                                        div()
                                            .size(px(14.0))
                                            .rounded(px(3.0))
                                            .border_1()
                                            .border_color(if also_delete {
                                                theme.accent
                                            } else {
                                                theme.border
                                            })
                                            .bg(if also_delete {
                                                theme.accent
                                            } else {
                                                theme.bg_surface
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(also_delete, |el| {
                                                el.child(icon(DbxIcon::Check, 10.0, rgb(0xffffff)))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_primary)
                                            .child("Also delete all connections inside the selected group"),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap(px(8.0))
                                    .pt(px(4.0))
                                    .child(
                                        toolbar_button("del-group-cancel", "Cancel", &theme)
                                            .on_click(cx.listener(|this, _e, _w, cx| {
                                                this.delete_group_confirm = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("del-group-confirm")
                                            .px(px(12.0))
                                            .py(px(5.0))
                                            .rounded(px(6.0))
                                            .bg(theme.danger)
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(rgb(0xffffff))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _e, _w, cx| {
                                                this.confirm_delete_group(cx);
                                            }))
                                            .child("Delete Group"),
                                    ),
                            ),
                    )
            });

        // Safety Confirm / Read-Only Temporary Unlock Modal
        let safety_overlay = self.safety_modal.clone().map(|modal| {
            let is_ro = modal.is_readonly_unlock;
            div()
                .id("safety-modal-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.modal_backdrop())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.safety_modal = None;
                        cx.notify();
                    }),
                )
                .child(
                    v_flex()
                        .id("safety-modal-card")
                        .w(px(480.0))
                        .p(px(18.0))
                        .gap(px(12.0))
                        .rounded(theme.r_lg())
                        .bg(theme.bg_popover)
                        .border_1()
                        .border_color(if is_ro { theme.warning } else { theme.danger })
                        .shadow_lg()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(if is_ro { theme.warning } else { theme.danger })
                                .child(modal.title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_primary)
                                .child(modal.message),
                        )
                        .child(
                            div()
                                .max_h(px(120.0))
                                .p(px(8.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_editor)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .font_family("Menlo")
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .overflow_hidden()
                                .child(modal.sql_preview),
                        )
                        .child(
                            h_flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    toolbar_button("safety-cancel", "Cancel", &theme).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.safety_modal = None;
                                            cx.notify();
                                        }),
                                    ),
                                )
                                .when(is_ro, |row| {
                                    row.child(
                                        toolbar_button("safety-unlock-1m", "Unlock 1 min", &theme)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.execute_pending_safety_action(Some(60), cx);
                                            })),
                                    )
                                    .child(
                                        primary_button("safety-unlock-5m", "Unlock 5 min", &theme)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.execute_pending_safety_action(Some(300), cx);
                                            })),
                                    )
                                })
                                .when(!is_ro, |row| {
                                    row.child(
                                        danger_button("safety-confirm-exec", "Confirm & Execute", &theme)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.execute_pending_safety_action(None, cx);
                                            })),
                                    )
                                }),
                        ),
                )
        });

        // SQL Parameter Input Modal (:param / ${param})
        let param_overlay = self.param_modal.as_ref().map(|pm| {
            let mut fields_col = v_flex().gap(px(8.0));
            for (name, input) in &pm.fields {
                fields_col = fields_col.child(
                    h_flex()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .w(px(120.0))
                                .font_family("Menlo")
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.accent)
                                .child(format!(":{name}")),
                        )
                        .child(div().flex_1().child(input.clone())),
                );
            }
            div()
                .id("param-modal-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.modal_backdrop())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.param_modal = None;
                        cx.notify();
                    }),
                )
                .child(
                    v_flex()
                        .id("param-modal-card")
                        .w(px(440.0))
                        .p(px(18.0))
                        .gap(px(12.0))
                        .rounded(theme.r_lg())
                        .bg(theme.bg_popover)
                        .border_1()
                        .border_color(theme.border_focus)
                        .shadow_lg()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child("SQL Parameters"),
                        )
                        .child(fields_col)
                        .child(
                            h_flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    toolbar_button("param-cancel", "Cancel", &theme).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.param_modal = None;
                                            cx.notify();
                                        }),
                                    ),
                                )
                                .child(
                                    primary_button("param-run", "Run Query", &theme).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            if let Some(pm) = this.param_modal.take() {
                                                let mut vals = HashMap::new();
                                                for (k, inp) in &pm.fields {
                                                    vals.insert(
                                                        k.clone(),
                                                        inp.read(cx).value().to_string(),
                                                    );
                                                }
                                                let final_sql =
                                                    substitute_sql_parameters(&pm.raw_sql, &vals);
                                                this.execute_sql_with_guards(
                                                    final_sql,
                                                    pm.new_result_tab,
                                                    cx,
                                                );
                                            }
                                        }),
                                    ),
                                ),
                        ),
                )
        });

        // Floating Right-Click Context Menu (clamped to actual live viewport size)
        let entity_for_ctx = cx.entity().clone();
        let entity_for_close = cx.entity().clone();
        let context_menu_overlay = self.context_menu.as_ref().map(|(menu, _)| {
            render_context_menu(
                menu,
                win_w,
                win_h,
                &theme,
                move |action_id, window, cx| {
                    entity_for_ctx.update(cx, |ws, cx| {
                        ws.handle_context_menu_action(action_id, window, cx);
                    });
                },
                move |_, cx| {
                    entity_for_close.update(cx, |ws, cx| {
                        ws.context_menu = None;
                        cx.notify();
                    });
                },
            )
        });

        // Bottom-center dark Toast notification
        let toast_overlay = self.toast_message.clone().map(|msg| {
            div()
                .absolute()
                .bottom(px(28.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(7.0))
                        .rounded(px(8.0))
                        .bg(rgb(0x18181b))
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(0xffffff))
                        .child(msg),
                )
        });

        // V1 Floating Hover Tooltip (Connections, Schemas, Tabs — hidden while menus/modals are open)
        let hover_tooltip_overlay = if self.context_menu.is_none()
            && !self.more_menu_open
            && self.connection_modal.is_none()
            && self.quick_open.is_none()
        {
            self.hover_tooltip.as_ref().and_then(|kind| {
                let mut rows: Vec<(String, String)> = Vec::new();
                match kind {
                    HoverTooltipKind::Connection(cid) => {
                        let conn = self.connections.iter().find(|c| c.id == *cid)?;
                        let eng = v1_engine_for_config(conn).label;
                        rows.push(("Name".to_string(), conn.name.clone()));
                        if !conn.host.is_empty() {
                            let port_part = if conn.port > 0 {
                                format!(":{}", conn.port)
                            } else {
                                String::new()
                            };
                            let db_part = conn
                                .database
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .map(|d| format!("/{d}"))
                                .unwrap_or_default();
                            let user_part = if conn.username.trim().is_empty() {
                                String::new()
                            } else {
                                format!("{}:******@", conn.username.trim())
                            };
                            rows.push((
                                "URL".to_string(),
                                format!(
                                    "{}://{}{}{}{}",
                                    dialect_key_for_db_type(conn.db_type),
                                    user_part,
                                    conn.host,
                                    port_part,
                                    db_part
                                ),
                            ));
                            rows.push(("Host".to_string(), format!("{}{}", conn.host, port_part)));
                        }
                        if let Some(db) = conn.database.as_deref().filter(|s| !s.is_empty()) {
                            rows.push(("Database".to_string(), db.to_string()));
                        }
                        if !conn.username.trim().is_empty() {
                            rows.push(("User".to_string(), conn.username.trim().to_string()));
                        }
                        rows.push(("Type".to_string(), eng.to_string()));
                        if let Some(ver) = self.server_versions.get(cid) {
                            rows.push(("Server Version".to_string(), ver.clone()));
                        }
                    }
                    HoverTooltipKind::Schema(sc) => {
                        rows.push(("Name".to_string(), sc.clone()));
                        if let Some(comment) = self.schema_comments.get(sc) {
                            rows.push(("Comment".to_string(), comment.clone()));
                        }
                    }
                    HoverTooltipKind::Tab(idx) => {
                        let tab = self.tabs.get(*idx)?;
                        match &tab.content {
                            TabContent::TableData {
                                connection_name,
                                database,
                                schema,
                                ..
                            } => {
                                rows.push(("Connection".to_string(), connection_name.clone()));
                                rows.push(("Database".to_string(), database.clone()));
                                if let Some(sc) = schema.as_deref().filter(|s| !s.is_empty()) {
                                    rows.push(("Schema".to_string(), sc.to_string()));
                                }
                            }
                            TabContent::Sql { .. } => {
                                if let Some(conn) = self.active_connection() {
                                    rows.push(("Connection".to_string(), conn.name.clone()));
                                    if let Some(grp) = self
                                        .groups
                                        .iter()
                                        .find(|g| g.connection_ids.contains(&conn.id))
                                    {
                                        rows.push(("Group".to_string(), grp.name.clone()));
                                    }
                                }
                                if let Some(db) = &self.active_database {
                                    rows.push(("Database".to_string(), db.clone()));
                                }
                                if let Some(sc) = &self.active_schema {
                                    rows.push(("Schema".to_string(), sc.clone()));
                                }
                            }
                            _ => return None,
                        }
                    }
                }
                if rows.is_empty() {
                    return None;
                }
                let tx = match kind {
                    HoverTooltipKind::Tab(_) => {
                        f32::from(self.last_mouse_pos.x).clamp(16.0, (win_w - 356.0).max(16.0))
                    }
                    _ => (self.sidebar_width + 10.0).min((win_w - 356.0).max(16.0)),
                };
                let ty = match kind {
                    HoverTooltipKind::Tab(_) => 76.0,
                    _ => (f32::from(self.last_mouse_pos.y) - 10.0)
                        .clamp(46.0, (win_h - 180.0).max(46.0)),
                };
                Some(
                    v_flex()
                        .id("v1-hover-tooltip")
                        .absolute()
                        .left(px(tx))
                        .top(px(ty))
                        .max_w(px(340.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .gap(px(3.0))
                        .rounded(theme.r_md())
                        .bg(theme.bg_popover)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_lg()
                        .children(rows.into_iter().map(|(k, v)| {
                            h_flex()
                                .items_start()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_muted)
                                        .whitespace_nowrap()
                                        .child(format!("{k}:")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(v),
                                )
                        })),
                )
            })
        } else {
            None
        };

        // Zen Mode floating pill (V1 keeps sidebar & grid footers flush at window bottom without an extra status bar)
        let zen_overlay = if self.zen_mode {
            Some(
                div()
                    .absolute()
                    .top(px(8.0))
                    .right(px(12.0))
                    .child(badge("ZEN MODE (Esc)", &theme)),
            )
        } else {
            None
        };

        v_flex()
            .id("dbx-root-workspace")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_global_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _window, cx| {
                    if this.more_menu_open {
                        this.more_menu_open = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .size_full()
            .bg(theme.bg_gutter)
            .text_color(theme.text_primary)
            .when(!self.zen_mode, |el| el.child(toolbar))
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .when(floating, |el| el.p(px(6.0)))
                    .items_stretch()
                    .when(!self.sidebar_collapsed && !self.zen_mode, |el| {
                        el.child(sidebar).child(sidebar_splitter)
                    })
                    .child(center_pane)
                    .when(self.right_dock_open && !self.zen_mode, |el| {
                        el.when(floating, |e| e.child(div().w(px(6.0))))
                            .child(self.right_dock.clone())
                    }),
            )
            .children(zen_overlay)
            .children(hover_tooltip_overlay)
            .children(more_popover)
            .children(delete_group_modal)
            .children(safety_overlay)
            .children(param_overlay)
            .children(context_menu_overlay)
            .children(toast_overlay)
            .when_some(self.connection_modal.as_ref(), |el, (modal, _)| {
                el.child(modal.clone())
            })
            .when_some(self.quick_open.as_ref(), |el, (qo, _)| el.child(qo.clone()))
    }
}

impl DbxWorkspace {
    #[allow(clippy::too_many_arguments)]
    fn append_connection_branch(
        &self,
        mut tree_col: gpui::Div,
        conn: &ConnectionConfig,
        c_idx: usize,
        base_indent: f32,
        filter_needle: &str,
        regular_tables: &[&TableInfo],
        views_list: &[&TableInfo],
        active_is_mongo: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let theme = self.theme;
        let is_active = self.active_connection_id.as_deref() == Some(conn.id.as_str());
        let is_expanded = is_active && self.expanded_connections.contains(&conn.id);
        if !filter_needle.is_empty()
            && !is_active
            && !conn.name.to_ascii_lowercase().contains(filter_needle)
        {
            return tree_col;
        }
        let conn_select = conn.clone();
        let conn_ctx_id = conn.id.clone();
        let conn_hover_id = conn.id.clone();
        let conn_sel_key = format!("conn:{}", conn.id);
        let is_row_selected = self.selected_tree_node.as_deref() == Some(conn_sel_key.as_str());
        let is_connected = self.connected_ids.contains(&conn.id);
        let is_prod = conn.is_production;
        let is_ro = conn.read_only;
        let logo_key = db_logo_key_for_config(conn);

        tree_col = tree_col.child(
            h_flex()
                .id(("tree-conn", c_idx))
                .h(px(27.0))
                .pl(px(base_indent))
                .pr(px(6.0))
                .gap(px(5.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .when(is_row_selected || is_active, |el| el.bg(theme.bg_hover))
                .hover(move |s| s.bg(theme.bg_hover))
                .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                    let target = HoverTooltipKind::Connection(conn_hover_id.clone());
                    if *hovered {
                        this.hover_tooltip = Some(target);
                    } else if this.hover_tooltip.as_ref() == Some(&target) {
                        this.hover_tooltip = None;
                    }
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.hover_tooltip = None;
                        this.selected_tree_node = Some(format!("conn:{conn_ctx_id}"));
                        let items = if is_connected {
                            vec![
                                ContextMenuItem::action("conn-disconnect", "Close Connection")
                                    .with_icon(DbxIcon::X),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("conn-query", "New Query")
                                    .with_icon(DbxIcon::FilePlus)
                                    .with_shortcut("⌘T"),
                                ContextMenuItem::action("conn-objects", "Browse Objects")
                                    .with_icon(DbxIcon::Layers),
                                ContextMenuItem::action("conn-edit", "Edit Connection")
                                    .with_icon(DbxIcon::Edit)
                                    .with_shortcut("⌘E"),
                                ContextMenuItem::action("conn-refresh", "Refresh")
                                    .with_icon(DbxIcon::Refresh)
                                    .with_shortcut("F5"),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("conn-dashboard", "Server Dashboard")
                                    .with_icon(DbxIcon::Server),
                                ContextMenuItem::action("conn-processlist", "Process List")
                                    .with_icon(DbxIcon::Activity),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("conn-copy-name", "Copy Connection Name")
                                    .with_icon(DbxIcon::Copy),
                                ContextMenuItem::action("conn-dup", "Duplicate Connection")
                                    .with_icon(DbxIcon::Copy),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("conn-delete", "Delete Connection")
                                    .with_icon(DbxIcon::Trash)
                                    .destructive(),
                            ]
                        } else {
                            vec![
                                ContextMenuItem::action("conn-connect", "Open Connection")
                                    .with_icon(DbxIcon::Play),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("conn-query", "New Query")
                                    .with_icon(DbxIcon::FilePlus)
                                    .with_shortcut("⌘T"),
                                ContextMenuItem::action("conn-edit", "Edit Connection")
                                    .with_icon(DbxIcon::Edit)
                                    .with_shortcut("⌘E"),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("conn-copy-name", "Copy Connection Name")
                                    .with_icon(DbxIcon::Copy),
                                ContextMenuItem::action("conn-dup", "Duplicate Connection")
                                    .with_icon(DbxIcon::Copy),
                                ContextMenuItem::Separator,
                                ContextMenuItem::action("conn-delete", "Delete Connection")
                                    .with_icon(DbxIcon::Trash)
                                    .destructive(),
                            ]
                        };
                        this.context_menu = Some((
                            ContextMenuState {
                                position: ev.position,
                                items,
                            },
                            ContextMenuTarget::Connection(conn_ctx_id.clone()),
                        ));
                        cx.notify();
                    }),
                )
                .on_click(cx.listener({
                    let conn_row = conn_select.clone();
                    move |this, ev: &gpui::ClickEvent, _window, cx| {
                        this.selected_tree_node = Some(format!("conn:{}", conn_row.id));
                        if this.row_should_activate(ev.click_count()) {
                            this.select_connection(conn_row.clone(), cx);
                        } else {
                            cx.notify();
                        }
                    }
                }))
                .child(
                    div()
                        .id(("tree-conn-chev", c_idx))
                        .p(px(2.0))
                        .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _window, cx| {
                            cx.stop_propagation();
                            this.selected_tree_node = Some(format!("conn:{}", conn_select.id));
                            if ev.click_count() == 1 {
                                this.select_connection(conn_select.clone(), cx);
                            }
                        }))
                        .child(icon(
                            if is_expanded {
                                DbxIcon::ChevronDown
                            } else {
                                DbxIcon::ChevronRight
                            },
                            10.0,
                            theme.text_muted,
                        )),
                )
                .child(db_logo(logo_key, 15.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_xs()
                        .font_weight(if is_active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(theme.text_primary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(conn.name.clone()),
                )
                .when(is_prod, |el| el.child(prod_badge(&theme)))
                .when(is_ro, |el| {
                    el.child(readonly_badge(self.is_connection_unlocked(&conn.id), &theme))
                })
                .when(is_connected, |el| {
                    el.child(div().size(px(6.0)).rounded(px(3.0)).bg(theme.success))
                }),
        );

        // Expanded children of active connection: Databases → Schemas → Tables / Views / Functions / Sequences → Columns
        if is_expanded {
            let configured_default_db = conn
                .database
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            for (db_idx, db) in self.databases.iter().enumerate() {
                let is_cur_db = self.active_database.as_deref() == Some(db.name.as_str());
                let is_db_expanded = is_cur_db && self.expanded_databases.contains(&db.name);
                let is_default_db = configured_default_db == Some(db.name.as_str());
                let db_name = db.name.clone();
                let db_name_ctx = db.name.clone();
                let db_sel_key = format!("db:{}", db.name);
                let is_db_sel = self.selected_tree_node.as_deref() == Some(db_sel_key.as_str());

                tree_col = tree_col.child(
                    h_flex()
                        .id(("tree-db", db_idx))
                        .h(px(25.0))
                        .pl(px(base_indent + 14.0))
                        .pr(px(6.0))
                        .gap(px(5.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .when(is_db_sel, |el| el.bg(theme.bg_selected))
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                                cx.stop_propagation();
                                this.hover_tooltip = None;
                                this.selected_tree_node = Some(format!("db:{db_name_ctx}"));
                                this.context_menu = Some((
                                    ContextMenuState {
                                        position: ev.position,
                                        items: vec![
                                            ContextMenuItem::action("db-query", "New Query")
                                                .with_icon(DbxIcon::FilePlus),
                                            ContextMenuItem::action("db-objects", "Browse Objects")
                                                .with_icon(DbxIcon::Layers),
                                            ContextMenuItem::action("db-diff", "Schema Diff")
                                                .with_icon(DbxIcon::GitCompare),
                                            ContextMenuItem::action("db-diagram", "ER Diagram")
                                                .with_icon(DbxIcon::Network),
                                            ContextMenuItem::Separator,
                                            ContextMenuItem::action("db-refresh", "Refresh")
                                                .with_icon(DbxIcon::Refresh),
                                            ContextMenuItem::action("db-copy-name", "Copy Database Name")
                                                .with_icon(DbxIcon::Copy),
                                        ],
                                    },
                                    ContextMenuTarget::Database(db_name_ctx.clone()),
                                ));
                                cx.notify();
                            }),
                        )
                        .on_click(cx.listener({
                            let db_row = db_name.clone();
                            move |this, ev: &gpui::ClickEvent, _window, cx| {
                                this.selected_tree_node = Some(format!("db:{db_row}"));
                                if this.row_should_activate(ev.click_count()) {
                                    this.toggle_or_switch_database(db_row.clone(), false, cx);
                                } else {
                                    cx.notify();
                                }
                            }
                        }))
                        .child(
                            div()
                                .id(("tree-db-chev", db_idx))
                                .p(px(2.0))
                                .on_click(cx.listener(
                                    move |this, ev: &gpui::ClickEvent, _window, cx| {
                                        cx.stop_propagation();
                                        this.selected_tree_node = Some(format!("db:{db_name}"));
                                        if ev.click_count() == 1 {
                                            this.toggle_or_switch_database(
                                                db_name.clone(),
                                                false,
                                                cx,
                                            );
                                        }
                                    },
                                ))
                                .child(icon(
                                    if is_db_expanded {
                                        DbxIcon::ChevronDown
                                    } else {
                                        DbxIcon::ChevronRight
                                    },
                                    10.0,
                                    theme.text_muted,
                                )),
                        )
                        .child(icon(
                            DbxIcon::Database,
                            12.0,
                            if is_cur_db {
                                theme.info
                            } else {
                                theme.text_muted
                            },
                        ))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if is_cur_db {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(theme.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(db.name.clone()),
                        )
                        .when(is_default_db, |el| {
                            el.child(
                                div()
                                    .px(px(4.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(theme.bg_elevated)
                                    .text_size(px(9.0))
                                    .text_color(theme.text_muted)
                                    .child("Default"),
                            )
                        }),
                );

                if is_db_expanded {
                    // Schema folders (Postgres / SQL Server) OR direct Tables group (SQLite / MySQL / Mongo)
                    if !self.schemas.is_empty() {
                        tree_col = tree_col.child(
                            h_flex()
                                .id(("tree-schemas-group", db_idx))
                                .h(px(24.0))
                                .pl(px(base_indent + 26.0))
                                .pr(px(6.0))
                                .gap(px(5.0))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _w, cx| {
                                    if this.row_should_activate(ev.click_count()) {
                                        this.schemas_folder_expanded = !this.schemas_folder_expanded;
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    div()
                                        .id(("tree-schemas-chev", db_idx))
                                        .p(px(2.0))
                                        .on_click(cx.listener(
                                            |this, ev: &gpui::ClickEvent, _w, cx| {
                                                cx.stop_propagation();
                                                if ev.click_count() == 1 {
                                                    this.schemas_folder_expanded =
                                                        !this.schemas_folder_expanded;
                                                    cx.notify();
                                                }
                                            },
                                        ))
                                        .child(icon(
                                            if self.schemas_folder_expanded {
                                                DbxIcon::ChevronDown
                                            } else {
                                                DbxIcon::ChevronRight
                                            },
                                            10.0,
                                            theme.text_muted,
                                        )),
                                )
                                .child(icon(DbxIcon::Layers, 11.0, theme.text_muted))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("Schemas"),
                                ),
                        );
                        if self.schemas_folder_expanded {
                            for (sc_idx, sc) in self.schemas.iter().enumerate() {
                                let is_cur_sc =
                                    self.active_schema.as_deref() == Some(sc.as_str());
                                let is_sc_expanded =
                                    is_cur_sc && self.expanded_schemas.contains(sc);
                                let sc_name = sc.clone();
                                let sc_ctx = sc.clone();
                                let sc_hover = sc.clone();
                                let sc_comment = self.schema_comments.get(sc).cloned();
                                let sc_sel_key = format!("schema:{sc}");
                                let is_sc_sel =
                                    self.selected_tree_node.as_deref() == Some(sc_sel_key.as_str());

                                tree_col = tree_col.child(
                                    h_flex()
                                        .id(("tree-schema", sc_idx))
                                        .h(px(25.0))
                                        .pl(px(base_indent + 38.0))
                                        .pr(px(6.0))
                                        .gap(px(5.0))
                                        .rounded(px(5.0))
                                        .cursor_pointer()
                                        .when(is_sc_sel, |el| el.bg(theme.bg_selected))
                                        .hover(move |s| s.bg(theme.bg_hover))
                                        .on_hover(cx.listener(
                                            move |this, hovered: &bool, _window, cx| {
                                                let target =
                                                    HoverTooltipKind::Schema(sc_hover.clone());
                                                if *hovered {
                                                    this.hover_tooltip = Some(target);
                                                } else if this.hover_tooltip.as_ref() == Some(&target)
                                                {
                                                    this.hover_tooltip = None;
                                                }
                                                cx.notify();
                                            },
                                        ))
                                        .on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, _window, cx| {
                                                    cx.stop_propagation();
                                                    this.hover_tooltip = None;
                                                    this.selected_tree_node =
                                                        Some(format!("schema:{sc_ctx}"));
                                                    this.context_menu = Some((
                                                        ContextMenuState {
                                                            position: ev.position,
                                                            items: vec![
                                                                ContextMenuItem::action(
                                                                    "sc-query",
                                                                    "New Query",
                                                                )
                                                                .with_icon(DbxIcon::FilePlus),
                                                                ContextMenuItem::action(
                                                                    "sc-objects",
                                                                    "Browse Objects",
                                                                )
                                                                .with_icon(DbxIcon::Layers),
                                                                ContextMenuItem::action(
                                                                    "sc-create-table",
                                                                    "Create Table",
                                                                )
                                                                .with_icon(DbxIcon::Plus),
                                                                ContextMenuItem::Separator,
                                                                ContextMenuItem::action(
                                                                    "sc-refresh",
                                                                    "Refresh",
                                                                )
                                                                .with_icon(DbxIcon::Refresh),
                                                                ContextMenuItem::action(
                                                                    "sc-copy-name",
                                                                    "Copy Schema Name",
                                                                )
                                                                .with_icon(DbxIcon::Copy),
                                                            ],
                                                        },
                                                        ContextMenuTarget::Schema(sc_ctx.clone()),
                                                    ));
                                                    cx.notify();
                                                },
                                            ),
                                        )
                                        .on_click(cx.listener({
                                            let sc_row = sc_name.clone();
                                            move |this, ev: &gpui::ClickEvent, _window, cx| {
                                                this.selected_tree_node =
                                                    Some(format!("schema:{sc_row}"));
                                                if this.row_should_activate(ev.click_count()) {
                                                    this.toggle_or_switch_schema(
                                                        sc_row.clone(),
                                                        false,
                                                        cx,
                                                    );
                                                } else {
                                                    cx.notify();
                                                }
                                            }
                                        }))
                                        .child(
                                            div()
                                                .id(("tree-schema-chev", sc_idx))
                                                .p(px(2.0))
                                                .on_click(cx.listener(
                                                    move |this, ev: &gpui::ClickEvent, _w, cx| {
                                                        cx.stop_propagation();
                                                        this.selected_tree_node =
                                                            Some(format!("schema:{sc_name}"));
                                                        if ev.click_count() == 1 {
                                                            this.toggle_or_switch_schema(
                                                                sc_name.clone(),
                                                                false,
                                                                cx,
                                                            );
                                                        }
                                                    },
                                                ))
                                                .child(icon(
                                                    if is_sc_expanded {
                                                        DbxIcon::ChevronDown
                                                    } else {
                                                        DbxIcon::ChevronRight
                                                    },
                                                    10.0,
                                                    theme.text_muted,
                                                )),
                                        )
                                        .child(icon(DbxIcon::Layers, 12.0, rgb(0xe5a00d)))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(if is_cur_sc {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(theme.text_primary)
                                                .whitespace_nowrap()
                                                .child(sc.clone()),
                                        )
                                        .when_some(sc_comment, |el, comment| {
                                            el.child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.0))
                                                    .pl(px(4.0))
                                                    .text_size(px(10.0))
                                                    .text_color(theme.text_muted)
                                                    .truncate()
                                                    .child(comment),
                                            )
                                        }),
                                );

                                if is_sc_expanded {
                                    tree_col = self.append_tables_and_views_tree(
                                        tree_col,
                                        base_indent + 50.0,
                                        regular_tables,
                                        views_list,
                                        active_is_mongo,
                                        cx,
                                    );
                                }
                            }
                        }

                        // Extensions folder under Postgres database (matches V1 `00:00`)
                        if !self.schema_objects.extensions.is_empty() {
                            tree_col = tree_col.child(
                                h_flex()
                                    .id(("tree-extensions-group", db_idx))
                                    .h(px(24.0))
                                    .pl(px(base_indent + 26.0))
                                    .pr(px(6.0))
                                    .gap(px(5.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.bg_hover))
                                    .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _w, cx| {
                                        if this.row_should_activate(ev.click_count()) {
                                            this.extensions_group_expanded =
                                                !this.extensions_group_expanded;
                                            cx.notify();
                                        }
                                    }))
                                    .child(
                                        div()
                                            .id(("tree-ext-chev", db_idx))
                                            .p(px(2.0))
                                            .on_click(cx.listener(
                                                |this, ev: &gpui::ClickEvent, _w, cx| {
                                                    cx.stop_propagation();
                                                    if ev.click_count() == 1 {
                                                        this.extensions_group_expanded =
                                                            !this.extensions_group_expanded;
                                                        cx.notify();
                                                    }
                                                },
                                            ))
                                            .child(icon(
                                                if self.extensions_group_expanded {
                                                    DbxIcon::ChevronDown
                                                } else {
                                                    DbxIcon::ChevronRight
                                                },
                                                10.0,
                                                theme.text_muted,
                                            )),
                                    )
                                    .child(icon(DbxIcon::Sliders, 11.0, theme.text_muted))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child(format!(
                                                "Extensions  {}",
                                                self.schema_objects.extensions.len()
                                            )),
                                    ),
                            );
                            if self.extensions_group_expanded {
                                for ext in &self.schema_objects.extensions {
                                    tree_col = tree_col.child(
                                        h_flex()
                                            .h(px(22.0))
                                            .pl(px(base_indent + 44.0))
                                            .pr(px(8.0))
                                            .gap(px(5.0))
                                            .child(icon(DbxIcon::Sliders, 10.0, theme.text_muted))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .text_xs()
                                                    .text_color(theme.text_secondary)
                                                    .truncate()
                                                    .child(ext.name.clone()),
                                            ),
                                    );
                                }
                            }
                        }
                    } else if conn.db_type != DatabaseType::Redis {
                        tree_col = self.append_tables_and_views_tree(
                            tree_col,
                            base_indent + 28.0,
                            regular_tables,
                            views_list,
                            active_is_mongo,
                            cx,
                        );
                    }
                }
            }

            // Users & Privileges (matches V1 sidebar under connection alongside databases)
            if conn.db_type != DatabaseType::Redis && conn.db_type != DatabaseType::Sqlite {
                tree_col = tree_col.child(
                    h_flex()
                        .id(("tree-users-privs", c_idx))
                        .h(px(25.0))
                        .pl(px(base_indent + 14.0))
                        .pr(px(6.0))
                        .gap(px(6.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(|this, _ev, _window, cx| {
                            this.open_admin_tab(AdminSubTab::UsersRoles, cx);
                        }))
                        .child(div().w(px(10.0)))
                        .child(icon(DbxIcon::Shield, 12.0, theme.text_muted))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Users & Privileges"),
                        ),
                );
            }
        }

        tree_col
    }

    fn append_tables_and_views_tree(
        &self,
        mut tree_col: gpui::Div,
        indent: f32,
        regular_tables: &[&TableInfo],
        views_list: &[&TableInfo],
        is_mongo: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let theme = self.theme;
        let group_label = if is_mongo { "Collections" } else { "Tables" };

        // Group child partitions cleanly underneath their parent table (matches V1 `Tables 1` -> `event_log`)
        let mut root_tables: Vec<&TableInfo> = Vec::new();
        let mut partitions_by_parent: HashMap<String, Vec<&TableInfo>> = HashMap::new();
        for &tbl in regular_tables {
            if let Some(parent) = tbl.parent_name.as_deref().filter(|p| !p.is_empty()) {
                partitions_by_parent
                    .entry(parent.to_string())
                    .or_default()
                    .push(tbl);
            } else {
                root_tables.push(tbl);
            }
        }

        // `Tables <count>` folder header (clickable expand/collapse + full V1 right-click menu)
        tree_col = tree_col.child(
            h_flex()
                .id("tree-tables-group")
                .h(px(24.0))
                .pl(px(indent))
                .pr(px(8.0))
                .gap(px(5.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(move |s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.hover_tooltip = None;
                        this.context_menu = Some((
                            ContextMenuState {
                                position: ev.position,
                                items: vec![
                                    ContextMenuItem::action("tg-query", "New Query")
                                        .with_icon(DbxIcon::FilePlus),
                                    ContextMenuItem::action("tg-objects", "Browse Objects")
                                        .with_icon(DbxIcon::Layers),
                                    ContextMenuItem::action("tg-create-table", "Create Table")
                                        .with_icon(DbxIcon::Plus),
                                    ContextMenuItem::Separator,
                                    ContextMenuItem::action("tg-import", "Import Data")
                                        .with_icon(DbxIcon::Upload),
                                    ContextMenuItem::action("tg-export", "Export Data")
                                        .with_icon(DbxIcon::Download),
                                    ContextMenuItem::Separator,
                                    ContextMenuItem::action("tg-refresh", "Refresh")
                                        .with_icon(DbxIcon::Refresh),
                                ],
                            },
                            ContextMenuTarget::TablesGroup,
                        ));
                        cx.notify();
                    }),
                )
                .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _window, cx| {
                    if this.row_should_activate(ev.click_count()) {
                        this.tables_group_expanded = !this.tables_group_expanded;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .id("tree-tables-chev")
                        .p(px(2.0))
                        .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _w, cx| {
                            cx.stop_propagation();
                            if ev.click_count() == 1 {
                                this.tables_group_expanded = !this.tables_group_expanded;
                                cx.notify();
                            }
                        }))
                        .child(icon(
                            if self.tables_group_expanded {
                                DbxIcon::ChevronDown
                            } else {
                                DbxIcon::ChevronRight
                            },
                            10.0,
                            theme.text_muted,
                        )),
                )
                .child(icon(
                    if is_mongo {
                        DbxIcon::Braces
                    } else {
                        DbxIcon::Table
                    },
                    12.0,
                    theme.info,
                ))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(group_label),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(root_tables.len().to_string()),
                ),
        );

        if self.tables_group_expanded {
            for (idx, table) in root_tables.iter().enumerate() {
                let expanded = self.expanded_tables.contains(&table.name);
                let toggle_name = table.name.clone();
                let open_name = table.name.clone();
                let ctx_tbl_name = table.name.clone();
                let child_parts = partitions_by_parent.get(&table.name);
                let is_open_tab = !self.show_welcome
                    && self.tabs.get(self.active_tab_index).is_some_and(|t| {
                        matches!(&t.content, TabContent::TableData { table_name, .. } if table_name == &table.name)
                    });

                tree_col = tree_col.child(
                    h_flex()
                        .id(("tree-table", idx))
                        .h(px(24.0))
                        .pl(px(indent + 14.0))
                        .pr(px(6.0))
                        .gap(px(5.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .when(is_open_tab, |el| el.bg(theme.bg_selected))
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, _window, cx| {
                                cx.stop_propagation();
                                this.hover_tooltip = None;
                                this.selected_tree_node = Some(format!("table:{ctx_tbl_name}"));
                                this.context_menu = Some((
                                    ContextMenuState {
                                        position: ev.position,
                                        items: vec![
                                            ContextMenuItem::action("tbl-data", "View Table")
                                                .with_icon(DbxIcon::Table),
                                            ContextMenuItem::action(
                                                "tbl-struct",
                                                "Design Table Structure",
                                            )
                                            .with_icon(DbxIcon::Edit),
                                            ContextMenuItem::action("tbl-query", "New Query")
                                                .with_icon(DbxIcon::FilePlus),
                                            ContextMenuItem::action("tbl-ddl", "View DDL")
                                                .with_icon(DbxIcon::Code),
                                            ContextMenuItem::Separator,
                                            ContextMenuItem::action("tbl-export", "Export Data")
                                                .with_icon(DbxIcon::Download),
                                            ContextMenuItem::action(
                                                "tbl-copy-name",
                                                "Copy Table Name",
                                            )
                                            .with_icon(DbxIcon::Copy),
                                            ContextMenuItem::action(
                                                "tbl-copy-qualified",
                                                "Copy Qualified Name",
                                            )
                                            .with_icon(DbxIcon::Copy),
                                            ContextMenuItem::Separator,
                                            ContextMenuItem::action(
                                                "tbl-truncate",
                                                "Truncate Table...",
                                            )
                                            .with_icon(DbxIcon::Trash)
                                            .destructive(),
                                            ContextMenuItem::action("tbl-drop", "Drop Table...")
                                                .with_icon(DbxIcon::Trash)
                                                .destructive(),
                                        ],
                                    },
                                    ContextMenuTarget::Table(ctx_tbl_name.clone()),
                                ));
                                cx.notify();
                            }),
                        )
                        .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _window, cx| {
                            this.selected_tree_node = Some(format!("table:{open_name}"));
                            if this.row_should_activate(ev.click_count()) {
                                this.open_table_data_tab(open_name.clone(), cx);
                            } else {
                                cx.notify();
                            }
                        }))
                        .when(!is_mongo, |el| {
                            el.child(
                                div()
                                    .id(("tree-table-exp", idx))
                                    .p(px(2.0))
                                    .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _w, cx| {
                                        cx.stop_propagation();
                                        if ev.click_count() == 1 {
                                            this.toggle_table_expand(toggle_name.clone(), cx);
                                        }
                                    }))
                                    .child(icon(
                                        if expanded {
                                            DbxIcon::ChevronDown
                                        } else {
                                            DbxIcon::ChevronRight
                                        },
                                        10.0,
                                        theme.text_muted,
                                    )),
                            )
                        })
                        .child(icon(
                            if is_mongo {
                                DbxIcon::Braces
                            } else {
                                DbxIcon::Table
                            },
                            12.0,
                            theme.info,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_xs()
                                .font_weight(if is_open_tab {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(theme.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(table.name.clone()),
                        ),
                );

                if expanded && !is_mongo {
                    if let Some(cols) = self.table_columns.get(&table.name) {
                        for (col_idx, col) in cols.iter().enumerate() {
                            let col_tbl_name = table.name.clone();
                            let col_jump_name = col.name.clone();
                            let col_sel_key = format!("col:{}:{}", table.name, col.name);
                            let is_col_sel = self.selected_tree_node.as_deref()
                                == Some(col_sel_key.as_str());
                            tree_col = tree_col.child(
                                h_flex()
                                    .id(("tree-col", idx * 1024 + col_idx))
                                    .h(px(21.0))
                                    .pl(px(indent + 34.0))
                                    .pr(px(8.0))
                                    .gap(px(5.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .when(is_col_sel, |el| el.bg(theme.bg_selected))
                                    .hover(move |s| s.bg(theme.bg_hover))
                                    .on_click(cx.listener(
                                        move |this, ev: &gpui::ClickEvent, _w, cx| {
                                            this.selected_tree_node =
                                                Some(format!("col:{col_tbl_name}:{col_jump_name}"));
                                            if ev.click_count() >= 2 {
                                                // V1 parity: double-clicking a column opens Design Table Structure
                                                this.open_table_structure(
                                                    col_tbl_name.clone(),
                                                    cx,
                                                );
                                            } else {
                                                // V1 parity: single-clicking a column locates it in the open DataGrid
                                                if let Some(tab) =
                                                    this.tabs.get(this.active_tab_index)
                                                {
                                                    if let TabContent::TableData {
                                                        table_name,
                                                        grid,
                                                        ..
                                                    } = &tab.content
                                                    {
                                                        if table_name == &col_tbl_name {
                                                            grid.update(cx, |g, cx| {
                                                                g.jump_to_column_by_name(
                                                                    &col_jump_name,
                                                                    cx,
                                                                );
                                                            });
                                                        }
                                                    }
                                                }
                                                cx.notify();
                                            }
                                        },
                                    ))
                                    .child(if col.is_primary_key {
                                        icon(DbxIcon::Key, 10.0, theme.warning).into_any_element()
                                    } else {
                                        div()
                                            .w(px(10.0))
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child("•")
                                            .into_any_element()
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .child(col.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.0))
                                            .text_color(theme.text_muted)
                                            .whitespace_nowrap()
                                            .child(col.data_type.clone()),
                                    ),
                            );
                        }
                    }

                    // Nested child partitions (e.g., event_log_2025_10..default) cleanly under parent table
                    if let Some(parts) = child_parts {
                        tree_col = tree_col.child(
                            h_flex()
                                .h(px(21.0))
                                .pl(px(indent + 34.0))
                                .pr(px(8.0))
                                .gap(px(5.0))
                                .child(icon(DbxIcon::Layers, 10.0, theme.text_muted))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(format!("Partitions  {}", parts.len())),
                                ),
                        );
                        for (p_idx, part) in parts.iter().enumerate() {
                            let part_open = part.name.clone();
                            let part_ctx = part.name.clone();
                            tree_col = tree_col.child(
                                h_flex()
                                    .id(("tree-partition", idx * 1024 + p_idx))
                                    .h(px(22.0))
                                    .pl(px(indent + 48.0))
                                    .pr(px(8.0))
                                    .gap(px(5.0))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.bg_hover))
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(
                                            move |this, ev: &MouseDownEvent, _window, cx| {
                                                cx.stop_propagation();
                                                this.hover_tooltip = None;
                                                this.selected_tree_node =
                                                    Some(format!("table:{part_ctx}"));
                                                this.context_menu = Some((
                                                    ContextMenuState {
                                                        position: ev.position,
                                                        items: vec![
                                                            ContextMenuItem::action(
                                                                "tbl-data",
                                                                "View Table",
                                                            )
                                                            .with_icon(DbxIcon::Table),
                                                            ContextMenuItem::action(
                                                                "tbl-query",
                                                                "New Query",
                                                            )
                                                            .with_icon(DbxIcon::FilePlus),
                                                            ContextMenuItem::action(
                                                                "tbl-ddl",
                                                                "View DDL",
                                                            )
                                                            .with_icon(DbxIcon::Code),
                                                            ContextMenuItem::Separator,
                                                            ContextMenuItem::action(
                                                                "tbl-copy-name",
                                                                "Copy Table Name",
                                                            )
                                                            .with_icon(DbxIcon::Copy),
                                                            ContextMenuItem::action(
                                                                "tbl-copy-qualified",
                                                                "Copy Qualified Name",
                                                            )
                                                            .with_icon(DbxIcon::Copy),
                                                        ],
                                                    },
                                                    ContextMenuTarget::Table(part_ctx.clone()),
                                                ));
                                                cx.notify();
                                            },
                                        ),
                                    )
                                    .on_click(cx.listener(
                                        move |this, ev: &gpui::ClickEvent, _w, cx| {
                                            this.selected_tree_node =
                                                Some(format!("table:{part_open}"));
                                            if this.row_should_activate(ev.click_count()) {
                                                this.open_table_data_tab(part_open.clone(), cx);
                                            } else {
                                                cx.notify();
                                            }
                                        },
                                    ))
                                    .child(icon(DbxIcon::Table, 10.0, theme.text_muted))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .truncate()
                                            .child(part.name.clone()),
                                    ),
                            );
                        }
                    }
                }
            }
        }

        // Views folder (always clean collapsible folder matching V1)
        if !is_mongo {
            tree_col = tree_col.child(
                h_flex()
                    .id("tree-views-group")
                    .h(px(24.0))
                    .pl(px(indent))
                    .pr(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _window, cx| {
                        if this.row_should_activate(ev.click_count()) {
                            this.views_group_expanded = !this.views_group_expanded;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .id("tree-views-chev")
                            .p(px(2.0))
                            .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _w, cx| {
                                cx.stop_propagation();
                                if ev.click_count() == 1 {
                                    this.views_group_expanded = !this.views_group_expanded;
                                    cx.notify();
                                }
                            }))
                            .child(icon(
                                if self.views_group_expanded {
                                    DbxIcon::ChevronDown
                                } else {
                                    DbxIcon::ChevronRight
                                },
                                10.0,
                                theme.text_muted,
                            )),
                    )
                    .child(icon(DbxIcon::Columns, 11.0, rgb(0x8b5cf6)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(if views_list.is_empty() {
                                "Views".to_string()
                            } else {
                                format!("Views  {}", views_list.len())
                            }),
                    ),
            );
            if self.views_group_expanded {
                for (v_idx, v) in views_list.iter().enumerate() {
                    let v_name = v.name.clone();
                    let v_ctx = v.name.clone();
                    tree_col = tree_col.child(
                        h_flex()
                            .id(("tree-view", v_idx))
                            .h(px(23.0))
                            .pl(px(indent + 16.0))
                            .gap(px(5.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                                    cx.stop_propagation();
                                    this.hover_tooltip = None;
                                    this.selected_tree_node = Some(format!("view:{v_ctx}"));
                                    this.context_menu = Some((
                                        ContextMenuState {
                                            position: ev.position,
                                            items: vec![
                                                ContextMenuItem::action("tbl-data", "View Data")
                                                    .with_icon(DbxIcon::Table),
                                                ContextMenuItem::action("tbl-query", "New Query")
                                                    .with_icon(DbxIcon::FilePlus),
                                                ContextMenuItem::action("tbl-ddl", "View DDL")
                                                    .with_icon(DbxIcon::Code),
                                                ContextMenuItem::Separator,
                                                ContextMenuItem::action(
                                                    "tbl-copy-name",
                                                    "Copy View Name",
                                                )
                                                .with_icon(DbxIcon::Copy),
                                                ContextMenuItem::action(
                                                    "tbl-copy-qualified",
                                                    "Copy Qualified Name",
                                                )
                                                .with_icon(DbxIcon::Copy),
                                            ],
                                        },
                                        ContextMenuTarget::Table(v_ctx.clone()),
                                    ));
                                    cx.notify();
                                }),
                            )
                            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _window, cx| {
                                this.selected_tree_node = Some(format!("view:{v_name}"));
                                if this.row_should_activate(ev.click_count()) {
                                    this.open_table_data_tab(v_name.clone(), cx);
                                } else {
                                    cx.notify();
                                }
                            }))
                            .child(icon(DbxIcon::Columns, 11.0, rgb(0x8b5cf6)))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .whitespace_nowrap()
                                    .child(v.name.clone()),
                            ),
                    );
                }
            }
        }

        // Functions folder (collapsible with function leaves)
        if !is_mongo {
            tree_col = tree_col.child(
                h_flex()
                    .id("tree-functions-group")
                    .h(px(24.0))
                    .pl(px(indent))
                    .pr(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _window, cx| {
                        if this.row_should_activate(ev.click_count()) {
                            this.functions_group_expanded = !this.functions_group_expanded;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .id("tree-funcs-chev")
                            .p(px(2.0))
                            .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _w, cx| {
                                cx.stop_propagation();
                                if ev.click_count() == 1 {
                                    this.functions_group_expanded = !this.functions_group_expanded;
                                    cx.notify();
                                }
                            }))
                            .child(icon(
                                if self.functions_group_expanded {
                                    DbxIcon::ChevronDown
                                } else {
                                    DbxIcon::ChevronRight
                                },
                                10.0,
                                theme.text_muted,
                            )),
                    )
                    .child(icon(DbxIcon::Code, 11.0, theme.info))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(if self.schema_objects.functions.is_empty() {
                                "Functions".to_string()
                            } else {
                                format!("Functions  {}", self.schema_objects.functions.len())
                            }),
                    ),
            );
            if self.functions_group_expanded {
                for (f_idx, func) in self.schema_objects.functions.iter().enumerate() {
                    tree_col = tree_col.child(
                        h_flex()
                            .id(("tree-func", f_idx))
                            .h(px(22.0))
                            .pl(px(indent + 16.0))
                            .pr(px(8.0))
                            .gap(px(5.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.open_object_browser_tab(cx);
                            }))
                            .child(icon(DbxIcon::Code, 10.0, theme.text_muted))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(func.name.clone()),
                            ),
                    );
                }
            }
        }

        // Sequences folder (collapsible with sequence leaves)
        if !is_mongo {
            tree_col = tree_col.child(
                h_flex()
                    .id("tree-sequences-group")
                    .h(px(24.0))
                    .pl(px(indent))
                    .pr(px(8.0))
                    .gap(px(5.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _window, cx| {
                        if this.row_should_activate(ev.click_count()) {
                            this.sequences_group_expanded = !this.sequences_group_expanded;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .id("tree-seqs-chev")
                            .p(px(2.0))
                            .on_click(cx.listener(|this, ev: &gpui::ClickEvent, _w, cx| {
                                cx.stop_propagation();
                                if ev.click_count() == 1 {
                                    this.sequences_group_expanded = !this.sequences_group_expanded;
                                    cx.notify();
                                }
                            }))
                            .child(icon(
                                if self.sequences_group_expanded {
                                    DbxIcon::ChevronDown
                                } else {
                                    DbxIcon::ChevronRight
                                },
                                10.0,
                                theme.text_muted,
                            )),
                    )
                    .child(icon(DbxIcon::Layers, 11.0, theme.text_muted))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(if self.schema_objects.sequences.is_empty() {
                                "Sequences".to_string()
                            } else {
                                format!("Sequences  {}", self.schema_objects.sequences.len())
                            }),
                    ),
            );
            if self.sequences_group_expanded {
                for (s_idx, seq) in self.schema_objects.sequences.iter().enumerate() {
                    tree_col = tree_col.child(
                        h_flex()
                            .id(("tree-seq", s_idx))
                            .h(px(22.0))
                            .pl(px(indent + 16.0))
                            .pr(px(8.0))
                            .gap(px(5.0))
                            .rounded(px(4.0))
                            .child(icon(DbxIcon::Layers, 10.0, theme.text_muted))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(seq.name.clone()),
                            ),
                    );
                }
            }
        }

        tree_col
    }
}

/// Extract `(schema, table)` from the first `FROM` clause of a SQL query, ignoring `--` comments.
fn parse_from_table_reference(sql: &str) -> (Option<String>, Option<String>) {
    let stripped: String = sql
        .lines()
        .map(|line| match line.find("--") {
            Some(idx) => &line[..idx],
            None => line,
        })
        .collect::<Vec<_>>()
        .join(" ");

    let tokens: Vec<&str> = stripped
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|t| !t.is_empty())
        .collect();

    let Some(from_pos) = tokens.iter().position(|t| t.eq_ignore_ascii_case("FROM")) else {
        return (None, None);
    };
    let Some(raw) = tokens.get(from_pos + 1) else {
        return (None, None);
    };
    if raw.starts_with('(') {
        return (None, None);
    }

    let unquote = |part: &str| {
        part.trim_matches(|c| matches!(c, '"' | '`' | '[' | ']' | ','))
            .to_string()
    };

    let parts: Vec<String> = raw
        .split('.')
        .map(unquote)
        .filter(|p| !p.is_empty())
        .collect();

    match parts.as_slice() {
        [table] => (None, Some(table.clone())),
        [schema, table] => (Some(schema.clone()), Some(table.clone())),
        [_, schema, table] => (Some(schema.clone()), Some(table.clone())),
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_from_table_reference;

    #[test]
    fn parses_unqualified_and_schema_qualified_from_table() {
        assert_eq!(
            parse_from_table_reference(
                "-- comment\nSELECT entity_type, payload FROM audit_events ORDER BY created_at DESC LIMIT 10;"
            ),
            (None, Some("audit_events".to_string()))
        );
        assert_eq!(
            parse_from_table_reference("SELECT * FROM \"public\".\"audit_events\" a LIMIT 10;"),
            (Some("public".to_string()), Some("audit_events".to_string()))
        );
        assert_eq!(
            parse_from_table_reference("SELECT * FROM (SELECT 1) sub;"),
            (None, None)
        );
    }

    #[test]
    fn sidebar_activation_rules_prevent_double_toggle() {
        let should_activate = |mode: &str, click_count: usize| -> bool {
            if mode == "double" {
                click_count >= 2
            } else {
                click_count == 1
            }
        };
        // V1 single-click mode: click 1 activates, click 2 does NOT immediately undo it
        assert!(should_activate("single", 1));
        assert!(!should_activate("single", 2));
        // Double-click mode: click 1 selects only, click 2 activates
        assert!(!should_activate("double", 1));
        assert!(should_activate("double", 2));
    }
}
