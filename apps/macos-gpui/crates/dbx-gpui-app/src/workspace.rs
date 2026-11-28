use std::collections::{HashMap, HashSet};

use dbx_core::models::connection::{ConnectionConfig, DatabaseType};
use dbx_gpui_grid::{DataGridEvent, DataGridView, EditableTableContext};
use dbx_gpui_ui::{
    AccentPalette, DbxIcon, DbxTheme, SqlEditorEvent, SqlEditorView, TextFieldEvent, TextFieldView,
    ThemeMode, danger_button, db_logo, h_flex, icon, toolbar_button, v_flex,
};
use dbx_types::types::{ColumnInfo, DatabaseInfo, TableInfo};
use gpui::{
    Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseMoveEvent,
    MouseUpEvent, SharedString, Subscription, Task, Window, WindowControlArea, div, prelude::*, px,
    rgb,
};
use gpui_tokio::Tokio;
use tokio_util::sync::CancellationToken;

use crate::admin_view::{AdminHubView, AdminSubTab, AdminViewEvent};
use crate::chart_view::QueryChartView;
use crate::connection_modal::{ConnectionModalEvent, ConnectionModalView};
use crate::core_bridge::{
    ConnectionGroup, DbxCoreGlobal, GpuiWorkspacePrefs, connect_and_load_schema,
    db_logo_key_for_config, delete_connection_config, delete_saved_sql_snippet,
    ensure_demo_sqlite_connection, execute_dml_statements, execute_explain_sql, execute_sql,
    extract_statement_at_cursor, load_connection_groups, load_database_tables, load_gpui_prefs,
    load_recent_history, load_saved_connections, load_saved_sql_files, load_settings_bundle,
    load_table_columns, load_table_structure, load_tables_for_schema, record_query_history,
    save_connection_groups, save_sql_snippet,
};
use crate::diagram_view::ErDiagramView;
use crate::diff_view::{DiffCompareView, DiffMode, DiffViewEvent};
use crate::explain_view::{ExplainPlanView, ExplainViewEvent};
use crate::mongo_view::MongoBrowserView;
use crate::quick_open::{QuickOpenAction, QuickOpenEntry, QuickOpenEvent, QuickOpenView};
use crate::redis_view::RedisBrowserView;
use crate::right_dock::{RightDockEvent, RightDockTab, RightDockView};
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

enum TabContent {
    /// Dedicated Full-Height Table Data Tab matching DBX main (breadcrumb bar + full-height DataGrid, zero SQL editor clutter).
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
    /// Full SQL Query Tab (Editor + draggable splitter + DataGrid / Charts / Structure / Explain).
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
    content: TabContent,
}

impl WorkspaceTab {
    fn tab_icon(&self) -> (DbxIcon, bool) {
        match self.content {
            TabContent::TableData { .. } => (DbxIcon::Table, true),
            TabContent::Sql { .. } => (DbxIcon::Code, false),
            TabContent::Redis { .. } => (DbxIcon::Key, false),
            TabContent::Mongo { .. } => (DbxIcon::Braces, true),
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

/// Native macOS Rust + GPUI DBX Desktop Workspace calibrated 1:1 against DBX main (`apps/desktop/src/`).
pub struct DbxWorkspace {
    theme_mode: ThemeMode,
    accent: AccentPalette,
    theme: DbxTheme,
    prefs: GpuiWorkspacePrefs,
    focus_handle: FocusHandle,

    // Toolbar dropdown & Toast state
    more_menu_open: bool,
    toast_message: Option<SharedString>,

    // Resizable panel dimensions & collapse state
    sidebar_collapsed: bool,
    sidebar_width: f32,
    editor_height: f32,
    dragging: Option<DragState>,

    // Connection Groups (Folders) with inline rename + Delete confirmation modal
    groups: Vec<ConnectionGroup>,
    renaming_group_id: Option<String>,
    group_rename_input: Entity<TextFieldView>,
    _group_rename_sub: Subscription,
    delete_group_confirm: Option<(String, String, bool)>, // (group_id, group_name, also_delete_conns)

    // Unified Hierarchical Tree state (Connection → Database → Schema → Tables / Views → Columns)
    connections: Vec<ConnectionConfig>,
    active_connection_id: Option<String>,
    expanded_connections: HashSet<String>,
    databases: Vec<DatabaseInfo>,
    active_database: Option<String>,
    schemas: Vec<String>,
    active_schema: Option<String>,
    tables: Vec<TableInfo>,
    tables_group_expanded: bool,
    views_group_expanded: bool,
    expanded_tables: HashSet<String>,
    table_columns: HashMap<String, Vec<ColumnInfo>>,
    sidebar_filter_input: Entity<TextFieldView>,
    _sidebar_filter_sub: Subscription,
    sidebar_filter: String,
    connecting: bool,

    // Welcome Dashboard & Multi-mode Workspace Tabs
    welcome_view: Entity<WelcomeView>,
    _welcome_sub: Subscription,
    show_welcome: bool,
    tabs: Vec<WorkspaceTab>,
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

    // Right Dock (History & Saved SQL)
    right_dock_open: bool,
    right_dock: Entity<RightDockView>,
    _right_dock_sub: Subscription,

    // Modals (Connection Editor & Quick Open Cmd+K)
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
        let theme = DbxTheme::for_mode_and_accent(theme_mode, accent);
        let groups = load_connection_groups(&data_dir);

        let history = load_recent_history(&data_dir, 50);
        let saved_sql = load_saved_sql_files(&data_dir);

        let welcome_view = cx.new(|_| WelcomeView::new(theme, Vec::new(), None, history.clone()));
        let _welcome_sub = cx.subscribe(&welcome_view, |this, _w, ev: &WelcomeEvent, cx| match ev {
            WelcomeEvent::NewConnection => this.open_connection_modal(None, cx),
            WelcomeEvent::NewQuery => {
                let idx = this.next_tab_id;
                this.add_sql_tab(format!("Query {idx}"), None, "SELECT 1 AS ok;", cx);
            }
            WelcomeEvent::OpenDemoSqlite => this.create_and_open_demo_sqlite(cx),
            WelcomeEvent::SelectConnection(cfg) => this.select_connection(cfg.clone(), cx),
            WelcomeEvent::LoadHistorySql { title, sql } => {
                this.add_sql_tab(title.clone(), None, sql, cx);
            }
            WelcomeEvent::OpenQuickOpen => {
                this.status_message = SharedString::from("Press ⌘K to open Quick Open");
                cx.notify();
            }
            WelcomeEvent::OpenSettings => this.open_settings_tab(cx),
        });

        let right_dock = cx.new(|_| RightDockView::new(theme, history, saved_sql));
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
                        this.status_message = SharedString::from("Deleted saved SQL snippet");
                        cx.notify();
                    }
                }
                RightDockEvent::Close => {
                    this.right_dock_open = false;
                    cx.notify();
                }
            });

        let structure_view = cx.new(|_| TableStructureView::new(theme));
        let _structure_sub = cx.subscribe(
            &structure_view,
            |this, _sv, ev: &StructureViewEvent, cx| match ev {
                StructureViewEvent::OpenSqlInEditor(sql) => {
                    this.add_sql_tab("DDL", None, sql, cx);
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
            if matches!(ev, ExplainViewEvent::Close) {
                this.bottom_mode = BottomPaneMode::DataGrid;
                cx.notify();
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

        let mut workspace = Self {
            theme_mode,
            accent,
            theme,
            prefs,
            focus_handle: cx.focus_handle(),
            more_menu_open: false,
            toast_message: None,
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
            active_connection_id: None,
            expanded_connections: HashSet::new(),
            databases: Vec::new(),
            active_database: None,
            schemas: Vec::new(),
            active_schema: None,
            tables: Vec::new(),
            tables_group_expanded: true,
            views_group_expanded: false,
            expanded_tables: HashSet::new(),
            table_columns: HashMap::new(),
            sidebar_filter_input,
            _sidebar_filter_sub,
            sidebar_filter: String::new(),
            connecting: false,
            welcome_view,
            _welcome_sub,
            show_welcome: true,
            tabs: Vec::new(),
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

    fn load_saved_appearance(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move { load_settings_bundle(&state).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok((_desktop, appearance))) = task.await {
                if let Some(mode_str) = appearance.theme_mode {
                    let target_mode = if mode_str.eq_ignore_ascii_case("dark") {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    };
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
        let conns = self.connections.clone();
        let active_id = self.active_connection_id.clone();
        self.welcome_view
            .update(cx, |w, cx| w.sync_state(conns, active_id, history, cx));
    }

    fn show_toast(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast_message = Some(msg.into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(3))
                .await;
            let _ = this.update(cx, |ws, cx| {
                ws.toast_message = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn create_new_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = format!("grp-{}", uuid::Uuid::new_v4());
        let group = ConnectionGroup {
            id: id.clone(),
            name: "New Group".to_string(),
            connection_ids: Vec::new(),
            expanded: true,
        };
        self.groups.push(group);
        let dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
        let _ = save_connection_groups(&dir, &self.groups);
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
            let dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
            let _ = save_connection_groups(&dir, &self.groups);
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
        let dir = cx.global::<DbxCoreGlobal>().data_dir.clone();
        let _ = save_connection_groups(&dir, &self.groups);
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
        self.theme = DbxTheme::for_mode_and_accent(mode, accent);
        let theme = self.theme;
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
                    grid.update(cx, |g, cx| g.set_theme(theme, cx));
                }
                TabContent::Sql { editor, grid, .. } => {
                    editor.update(cx, |e, cx| e.set_theme(theme, cx));
                    grid.update(cx, |g, cx| g.set_theme(theme, cx));
                }
                TabContent::Redis { view } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
                TabContent::Mongo { view } => view.update(cx, |v, cx| v.set_theme(theme, cx)),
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
        let next = self.theme_mode.toggle();
        self.apply_theme_mode(next, cx);
    }

    fn active_connection(&self) -> Option<&ConnectionConfig> {
        self.active_connection_id
            .as_ref()
            .and_then(|id| self.connections.iter().find(|c| &c.id == id))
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

    /// Open a dedicated Full-Height Table Data Tab matching Pic 1 (`event_log` tab in DBX main)!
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

        let database = self
            .active_database
            .clone()
            .unwrap_or_else(|| "main".to_string());
        let schema = self.active_schema.clone();

        // Reuse existing tab if already open for the same table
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

        let sql = match schema.as_deref() {
            Some(sc) if !sc.is_empty() && sc != "main" => format!(
                "SELECT * FROM \"{}\".\"{}\" LIMIT 100;",
                sc.replace('"', "\"\""),
                table_name.replace('"', "\"\"")
            ),
            _ => format!(
                "SELECT * FROM \"{}\" LIMIT 100;",
                table_name.replace('"', "\"\"")
            ),
        };

        let theme = self.theme;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let grid = cx.new(|cx| DataGridView::new(theme, cx));
        let _grid_sub = cx.subscribe(&grid, |this, _grid, event: &DataGridEvent, cx| match event {
            DataGridEvent::CommitDml(stmts) => this.commit_grid_dml(stmts.clone(), cx),
            DataGridEvent::Refresh => this.refresh_active_table_tab(cx),
            DataGridEvent::Notification(msg) => {
                this.status_message = SharedString::from(msg.clone());
                cx.notify();
            }
        });

        let db_logo_key = db_logo_key_for_config(&conn);
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(table_name.clone()),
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
            self.run_active_query(false, cx);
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
        let id = self.next_tab_id;
        self.next_tab_id += 1;

        let table_names: Vec<String> = self.tables.iter().map(|t| t.name.clone()).collect();
        let editor = cx.new(|cx| {
            let mut ed = SqlEditorView::new(sql, theme, cx);
            ed.set_schema_tables(table_names, cx);
            ed
        });
        let grid = cx.new(|cx| DataGridView::new(theme, cx));

        let _editor_sub = cx.subscribe(&editor, |this, _editor, event: &SqlEditorEvent, cx| {
            match event {
                SqlEditorEvent::RunAtCursor => this.run_active_query(true, cx),
                SqlEditorEvent::RunAll => this.run_active_query(false, cx),
                SqlEditorEvent::SaveSql => this.save_active_tab_sql(cx),
                SqlEditorEvent::Changed => {}
            }
        });
        let _grid_sub = cx.subscribe(&grid, |this, _grid, event: &DataGridEvent, cx| match event {
            DataGridEvent::CommitDml(stmts) => this.commit_grid_dml(stmts.clone(), cx),
            DataGridEvent::Refresh => this.run_active_query(false, cx),
            DataGridEvent::Notification(msg) => {
                this.status_message = SharedString::from(msg.clone());
                cx.notify();
            }
        });

        self.tabs.push(WorkspaceTab {
            id,
            title: title.into(),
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
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let view = cx.new(|cx| {
            RedisBrowserView::new(conn.id.clone(), conn.name.clone(), db_index, theme, cx)
        });
        self.tabs.push(WorkspaceTab {
            id,
            title: SharedString::from(format!("{} (db{})", conn.name, db_index)),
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
            content: TabContent::Mongo { view },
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
            title: SharedString::from("Admin & Hub"),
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
            } => {
                this.connections = all_connections.clone();
                this.connection_modal = None;
                this.sync_welcome(cx);
                this.select_connection(config.clone(), cx);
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
        self.tabs.remove(idx);
        if self.tabs.is_empty() {
            self.active_tab_index = 0;
            self.show_welcome = true;
            self.sync_welcome(cx);
        } else if self.active_tab_index >= self.tabs.len() {
            self.active_tab_index = self.tabs.len().saturating_sub(1);
        }
        cx.notify();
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
            } => {
                this.connections = all_connections.clone();
                this.connection_modal = None;
                this.sync_welcome(cx);
                this.select_connection(config.clone(), cx);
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
            entries.push(QuickOpenEntry {
                title: conn.name.clone(),
                subtitle: format!("{} • {}", Self::db_type_short(conn.db_type), conn.host),
                category: "CONN",
                action: QuickOpenAction::SelectConnection(conn.id.clone()),
            });
        }
        for table in &self.tables {
            entries.push(QuickOpenEntry {
                title: table.name.clone(),
                subtitle: format!(
                    "{} ({})",
                    self.active_database.as_deref().unwrap_or("main"),
                    table.table_type
                ),
                category: "TABLE",
                action: QuickOpenAction::OpenTable(table.name.clone()),
            });
        }
        for saved in self.right_dock.read(cx).saved_sql() {
            entries.push(QuickOpenEntry {
                title: saved.name.clone(),
                subtitle: saved.database.clone(),
                category: "SQL",
                action: QuickOpenAction::LoadSavedSql {
                    name: saved.name.clone(),
                    sql: saved.sql.clone(),
                },
            });
        }
        entries.extend([
            QuickOpenEntry {
                title: "New Database Connection".to_string(),
                subtitle: "⌘N".to_string(),
                category: "CMD",
                action: QuickOpenAction::NewConnection,
            },
            QuickOpenEntry {
                title: "New SQL Query Tab".to_string(),
                subtitle: "⌘T".to_string(),
                category: "CMD",
                action: QuickOpenAction::NewTab,
            },
            QuickOpenEntry {
                title: "Data Transfer / Export Excel / Import SQL".to_string(),
                subtitle: "CSV, JSON, SQL, XLSX, Cross-DB".to_string(),
                category: "TOOL",
                action: QuickOpenAction::OpenTransfer,
            },
            QuickOpenEntry {
                title: "Schema Diff & Migration DDL".to_string(),
                subtitle: "Compare two databases".to_string(),
                category: "TOOL",
                action: QuickOpenAction::OpenSchemaDiff,
            },
            QuickOpenEntry {
                title: "Data Compare & Sync DML".to_string(),
                subtitle: "Compare two tables row-by-row".to_string(),
                category: "TOOL",
                action: QuickOpenAction::OpenDataCompare,
            },
            QuickOpenEntry {
                title: "Visual ER Diagram Canvas".to_string(),
                subtitle: "Auto-layout entities & relationships".to_string(),
                category: "TOOL",
                action: QuickOpenAction::OpenErDiagram,
            },
            QuickOpenEntry {
                title: "DB Admin, Global Search & Middleware Hub".to_string(),
                subtitle: "Sessions, Roles, Search, Nacos/Consul/etcd".to_string(),
                category: "TOOL",
                action: QuickOpenAction::OpenAdminHub,
            },
            QuickOpenEntry {
                title: "Open Settings".to_string(),
                subtitle: "⌘,".to_string(),
                category: "CMD",
                action: QuickOpenAction::OpenSettings,
            },
            QuickOpenEntry {
                title: "Show Welcome Dashboard".to_string(),
                subtitle: "Home".to_string(),
                category: "CMD",
                action: QuickOpenAction::ShowWelcome,
            },
            QuickOpenEntry {
                title: "Toggle Left Sidebar".to_string(),
                subtitle: "⌘B".to_string(),
                category: "CMD",
                action: QuickOpenAction::ToggleSidebar,
            },
            QuickOpenEntry {
                title: "Toggle History & Saved SQL Dock".to_string(),
                subtitle: "⇧⌘H".to_string(),
                category: "CMD",
                action: QuickOpenAction::ToggleRightDock,
            },
            QuickOpenEntry {
                title: "Toggle Light / Dark Theme".to_string(),
                subtitle: format!("Current: {}", self.theme_mode.label()),
                category: "CMD",
                action: QuickOpenAction::ToggleTheme,
            },
            QuickOpenEntry {
                title: "Open Demo SQLite Playground".to_string(),
                subtitle: "Seeds users, products & 2,500 orders".to_string(),
                category: "CMD",
                action: QuickOpenAction::OpenDemoSqlite,
            },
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
                        this.open_admin_tab(AdminSubTab::Sessions, cx);
                    }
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
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let task = Tokio::spawn(cx, async move { load_saved_connections(&state).await });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(connections)) => {
                let count = connections.len();
                let _ = this.update(cx, |ws, cx| {
                    ws.connections = connections;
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
                    ws.schemas = snapshot.schemas;
                    ws.active_schema = snapshot.active_schema.clone();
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
                    ws.active_connection_id = Some(config.id.clone());
                    ws.expanded_connections.insert(config.id.clone());
                    ws.databases = snapshot.databases;
                    ws.active_database = Some(snapshot.active_database.clone());
                    ws.schemas = snapshot.schemas;
                    ws.active_schema = snapshot.active_schema.clone();
                    ws.tables = snapshot.tables;
                    ws.tables_group_expanded = true;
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
                    } else {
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

    fn switch_database(&mut self, db_name: String, cx: &mut Context<Self>) {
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
            Ok(Ok((schemas, active_schema, tables))) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.active_database = Some(db_name.clone());
                    ws.schemas = schemas;
                    ws.active_schema = active_schema;
                    ws.tables = tables;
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

    fn switch_schema(&mut self, schema_name: String, cx: &mut Context<Self>) {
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
            Ok(Ok(tables)) => {
                let _ = this.update(cx, |ws, cx| {
                    ws.active_schema = Some(schema_name.clone());
                    ws.tables = tables;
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

        EditableTableContext {
            schema: parsed_schema.or_else(|| self.active_schema.clone()),
            table_name: inferred_table,
            primary_keys,
        }
    }

    fn run_active_explain(&mut self, cx: &mut Context<Self>) {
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
            execute_explain_sql(
                &state,
                &conn.id,
                conn.db_type,
                &database,
                schema.as_deref(),
                &sql,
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

    fn run_active_query(&mut self, at_cursor: bool, cx: &mut Context<Self>) {
        let Some(connection_id) = self.active_connection_id.clone() else {
            self.status_message = SharedString::from("Select a connection first");
            cx.notify();
            return;
        };
        let conn_name = self
            .active_connection()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| connection_id.clone());
        let db_type = self
            .active_connection()
            .map(|c| c.db_type)
            .unwrap_or(DatabaseType::Sqlite);

        let Some((full_sql, cursor_offset, grid, source_table)) =
            self.tabs.get(self.active_tab_index).and_then(|tab| {
                if let TabContent::Sql {
                    editor,
                    grid,
                    source_table,
                    ..
                } = &tab.content
                {
                    let ed = editor.read(cx);
                    Some((
                        ed.text().to_string(),
                        ed.cursor_byte_offset(),
                        grid.clone(),
                        source_table.clone(),
                    ))
                } else {
                    None
                }
            })
        else {
            return;
        };

        let sql = if at_cursor {
            extract_statement_at_cursor(&full_sql, cursor_offset, db_type)
        } else {
            full_sql.trim().to_string()
        };
        if sql.is_empty() {
            return;
        }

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
            execute_sql(
                &state,
                &conn_for_task,
                &db_for_task,
                schema.as_deref(),
                &sql_for_task,
                Some(cancel_token),
                max_rows,
            )
            .await
        });

        self.active_query_task = Some(cx.spawn(async move |this, cx| match tokio_task.await {
            Ok(Ok(result)) => {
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
                let updated_history = load_recent_history(&data_dir, 50);
                let result_for_chart = result.clone();
                let _ = grid.update(cx, |g, cx| g.set_result(result, edit_ctx, cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.active_cancel_token = None;
                    ws.active_query_task = None;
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
                let updated_history = load_recent_history(&data_dir, 50);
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
        // Always resolve (connection_id, database, schema) from the active TableData tab itself
        // so browsing another schema or collapsing the sidebar NEVER corrupts or loses the target!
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
                grid.clone(),
            )),
            TabContent::Sql { grid, .. } => Some((
                self.active_connection_id.clone(),
                self.active_database
                    .clone()
                    .unwrap_or_else(|| "main".to_string()),
                self.active_schema.clone(),
                grid.clone(),
            )),
            _ => None,
        });

        let Some((conn_opt, database, schema, grid)) = tab_target else {
            return;
        };
        let Some(connection_id) = conn_opt else {
            grid.update(cx, |g, cx| {
                g.set_dml_error("Cannot commit: no active connection", cx);
            });
            return;
        };
        if self
            .connections
            .iter()
            .find(|c| c.id == connection_id)
            .is_some_and(|c| c.read_only)
        {
            grid.update(cx, |g, cx| {
                g.set_dml_error("Connection is Read-Only.", cx);
            });
            return;
        }

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let stmt_count = statements.len();

        grid.update(cx, |g, cx| g.set_committing(true, cx));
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
                let _ = grid.update(cx, |g, cx| g.set_dml_success(msg.clone(), cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.status_message = SharedString::from(msg);
                    ws.refresh_active_table_tab(cx);
                });
            }
            Ok(Err(err)) => {
                let msg = format!("Commit failed: {err}");
                let _ = grid.update(cx, |g, cx| g.set_dml_error(msg.clone(), cx));
                let _ = this.update(cx, |ws, cx| {
                    ws.status_message = SharedString::from(msg);
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    fn on_global_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        if !ks.modifiers.platform {
            if ks.key == "escape" && self.more_menu_open {
                self.more_menu_open = false;
                cx.notify();
            }
            return;
        }
        match ks.key.to_ascii_lowercase().as_str() {
            "k" => self.open_quick_open(window, cx),
            "n" => self.open_connection_modal(None, cx),
            "t" => {
                let idx = self.next_tab_id;
                self.add_sql_tab(format!("Query {idx}"), None, "SELECT 1 AS ok;", cx);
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
            _ => {}
        }
    }

    fn db_type_short(db_type: DatabaseType) -> &'static str {
        match db_type {
            DatabaseType::Postgres => "PG",
            DatabaseType::Mysql => "MySQL",
            DatabaseType::Sqlite => "SQLite",
            DatabaseType::SqlServer => "MSSQL",
            DatabaseType::MongoDb => "Mongo",
            DatabaseType::Redis => "Redis",
            DatabaseType::DuckDb => "DuckDB",
            DatabaseType::Oracle => "Oracle",
            DatabaseType::ClickHouse => "CH",
            _ => "DB",
        }
    }
}

impl Render for DbxWorkspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
                        let idx = this.next_tab_id;
                        this.add_sql_tab(format!("Query {idx}"), None, "SELECT 1 AS ok;", cx);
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
                toolbar_icon_btn("btn-saved-sql", DbxIcon::Bookmark, self.right_dock_open)
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.right_dock
                            .update(cx, |d, cx| d.set_active_tab(RightDockTab::SavedSql, cx));
                        this.right_dock_open = !this.right_dock_open;
                        cx.notify();
                    })),
            )
            .child(
                toolbar_icon_btn("btn-history", DbxIcon::History, false).on_click(cx.listener(
                    |this, _ev, _window, cx| {
                        this.right_dock
                            .update(cx, |d, cx| d.set_active_tab(RightDockTab::History, cx));
                        this.right_dock_open = true;
                        cx.notify();
                    },
                )),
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

            Some(
                v_flex()
                    .id("more-dropdown-popover")
                    .absolute()
                    .top(px(40.0))
                    .left(px(330.0))
                    .w(px(230.0))
                    .p(px(5.0))
                    .gap(px(1.0))
                    .rounded(px(8.0))
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border)
                    .on_mouse_down(MouseButton::Left, |_ev, _w, cx| cx.stop_propagation())
                    .child(
                        menu_item("more-quick-open", DbxIcon::Search, "Quick Open", "⌘K").on_click(
                            cx.listener(|this, _ev, window, cx| {
                                this.open_quick_open(window, cx);
                            }),
                        ),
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
                        menu_item("more-admin", DbxIcon::Server, "Admin & Middleware Hub", "")
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_admin_tab(AdminSubTab::Sessions, cx);
                            })),
                    )
                    .child(div().h(px(1.0)).my(px(3.0)).bg(theme.border_subtle))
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
        for (c_idx, conn) in self.connections.iter().enumerate() {
            let is_active = self.active_connection_id.as_deref() == Some(conn.id.as_str());
            let is_expanded = is_active && self.expanded_connections.contains(&conn.id);
            if !filter_needle.is_empty()
                && !is_active
                && !conn.name.to_ascii_lowercase().contains(&filter_needle)
            {
                continue;
            }
            let conn_select = conn.clone();
            let conn_edit = conn.clone();
            let conn_del = conn.id.clone();
            let logo_key = db_logo_key_for_config(conn);

            tree_col = tree_col.child(
                h_flex()
                    .id(("tree-conn", c_idx))
                    .h(px(28.0))
                    .px(px(4.0))
                    .gap(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.select_connection(conn_select.clone(), cx);
                    }))
                    .child(icon(
                        if is_expanded {
                            DbxIcon::ChevronDown
                        } else {
                            DbxIcon::ChevronRight
                        },
                        11.0,
                        theme.text_muted,
                    ))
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
                    .when(is_active, |el| {
                        el.child(div().size(px(6.0)).rounded(px(3.0)).bg(theme.success))
                    })
                    .child(
                        div()
                            .id(("tree-conn-edit", c_idx))
                            .p(px(2.0))
                            .rounded(px(3.0))
                            .hover(move |s| s.bg(theme.bg_elevated))
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                cx.stop_propagation();
                                this.open_connection_modal(Some(conn_edit.clone()), cx);
                            }))
                            .child(icon(DbxIcon::Edit, 10.0, theme.text_muted)),
                    )
                    .child(
                        div()
                            .id(("tree-conn-del", c_idx))
                            .p(px(2.0))
                            .rounded(px(3.0))
                            .hover(move |s| s.bg(theme.danger_bg))
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                cx.stop_propagation();
                                this.delete_connection(conn_del.clone(), cx);
                            }))
                            .child(icon(DbxIcon::Trash, 10.0, theme.text_muted)),
                    ),
            );

            // Expanded children of active connection: Databases → Schemas → Tables / Views → Columns
            if is_expanded {
                for (db_idx, db) in self.databases.iter().enumerate() {
                    let is_cur_db = self.active_database.as_deref() == Some(db.name.as_str());
                    let db_name = db.name.clone();

                    tree_col = tree_col.child(
                        h_flex()
                            .id(("tree-db", db_idx))
                            .h(px(26.0))
                            .pl(px(18.0))
                            .pr(px(6.0))
                            .gap(px(5.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.switch_database(db_name.clone(), cx);
                            }))
                            .child(icon(
                                if is_cur_db {
                                    DbxIcon::ChevronDown
                                } else {
                                    DbxIcon::ChevronRight
                                },
                                10.0,
                                theme.text_muted,
                            ))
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
                            .when(is_cur_db, |el| {
                                el.child(div().size(px(5.0)).rounded(px(3.0)).bg(theme.success))
                            }),
                    );

                    if is_cur_db {
                        // Schema folders (Postgres / SQL Server) OR direct Tables group (SQLite / MySQL / Mongo)
                        if !self.schemas.is_empty() {
                            for (sc_idx, sc) in self.schemas.iter().enumerate() {
                                let is_cur_sc =
                                    self.active_schema.as_deref() == Some(sc.as_str());
                                let sc_name = sc.clone();

                                tree_col = tree_col.child(
                                    h_flex()
                                        .id(("tree-schema", sc_idx))
                                        .h(px(25.0))
                                        .pl(px(32.0))
                                        .pr(px(6.0))
                                        .gap(px(5.0))
                                        .rounded(px(5.0))
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(theme.bg_hover))
                                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                                            this.switch_schema(sc_name.clone(), cx);
                                        }))
                                        .child(icon(
                                            if is_cur_sc {
                                                DbxIcon::ChevronDown
                                            } else {
                                                DbxIcon::ChevronRight
                                            },
                                            10.0,
                                            theme.text_muted,
                                        ))
                                        .child(icon(DbxIcon::Layers, 12.0, rgb(0xe5a00d)))
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_weight(if is_cur_sc {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(theme.text_primary)
                                                .whitespace_nowrap()
                                                .overflow_hidden()
                                                .child(sc.clone()),
                                        ),
                                );

                                if is_cur_sc {
                                    tree_col = self.append_tables_and_views_tree(
                                        tree_col,
                                        46.0,
                                        &regular_tables,
                                        &views_list,
                                        active_is_mongo,
                                        cx,
                                    );
                                }
                            }
                        } else if conn.db_type != DatabaseType::Redis {
                            tree_col = self.append_tables_and_views_tree(
                                tree_col,
                                34.0,
                                &regular_tables,
                                &views_list,
                                active_is_mongo,
                                cx,
                            );
                        }
                    }
                }

                    // Users & Privileges leaf (exact Pic 1 bottom node!)
                if conn.db_type != DatabaseType::Redis {
                    tree_col = tree_col.child(
                        h_flex()
                            .id("tree-users-privs")
                            .h(px(25.0))
                            .pl(px(22.0))
                            .pr(px(6.0))
                            .gap(px(6.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.open_admin_tab(AdminSubTab::UsersRoles, cx);
                            }))
                            .child(icon(DbxIcon::Shield, 12.0, theme.info))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child("Users & Privileges"),
                            ),
                    );
                }
            }
        }

        // User-created Connection Groups (Folders) — exact Video 1 flow (inline rename + edit/delete!)
        for (g_idx, grp) in self.groups.iter().enumerate() {
            let is_renaming = self.renaming_group_id.as_deref() == Some(grp.id.as_str());
            let grp_id_toggle = grp.id.clone();
            let grp_id_rename = grp.id.clone();
            let grp_name_rename = grp.name.clone();
            let grp_id_del = grp.id.clone();
            let grp_name_del = grp.name.clone();

            tree_col = tree_col.child(
                h_flex()
                    .id(("tree-group", g_idx))
                    .h(px(28.0))
                    .px(px(4.0))
                    .gap(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        if let Some(g) = this.groups.iter_mut().find(|g| g.id == grp_id_toggle) {
                            g.expanded = !g.expanded;
                            cx.notify();
                        }
                    }))
                    .child(icon(
                        if grp.expanded {
                            DbxIcon::ChevronDown
                        } else {
                            DbxIcon::ChevronRight
                        },
                        11.0,
                        theme.text_muted,
                    ))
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
                    })
                    .when(!is_renaming, |el| {
                        el.child(
                            div()
                                .id(("tree-grp-edit", g_idx))
                                .p(px(2.0))
                                .rounded(px(3.0))
                                .hover(move |s| s.bg(theme.bg_elevated))
                                .on_click(cx.listener(move |this, _ev, window, cx| {
                                    cx.stop_propagation();
                                    this.start_group_rename(
                                        grp_id_rename.clone(),
                                        grp_name_rename.clone(),
                                        window,
                                        cx,
                                    );
                                }))
                                .child(icon(DbxIcon::Edit, 10.0, theme.text_muted)),
                        )
                        .child(
                            div()
                                .id(("tree-grp-del", g_idx))
                                .p(px(2.0))
                                .rounded(px(3.0))
                                .hover(move |s| s.bg(theme.danger_bg))
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    cx.stop_propagation();
                                    this.delete_group_confirm =
                                        Some((grp_id_del.clone(), grp_name_del.clone(), false));
                                    cx.notify();
                                }))
                                .child(icon(DbxIcon::Trash, 10.0, theme.text_muted)),
                        )
                    }),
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
            .px(px(6.0))
            .gap(px(4.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border);

        for (idx, tab) in self.tabs.iter().enumerate() {
            let is_active = !self.show_welcome && idx == self.active_tab_index;
            let (ic, is_table_green) = tab.tab_icon();
            tab_bar = tab_bar.child(
                h_flex()
                    .id(("workspace-tab", tab.id))
                    .h(px(26.0))
                    .px(px(9.0))
                    .gap(px(6.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(if is_active {
                        theme.bg_selected
                    } else {
                        theme.bg_header
                    })
                    .hover(move |s| {
                        s.bg(if is_active {
                            theme.bg_selected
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
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.active_tab_index = idx;
                        this.show_welcome = false;
                        cx.notify();
                    }))
                    .child(icon(
                        ic,
                        12.0,
                        if is_table_green {
                            theme.success
                        } else {
                            theme.text_secondary
                        },
                    ))
                    .child(tab.title.clone())
                    .child(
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
                    ),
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
                        let idx = this.next_tab_id;
                        this.add_sql_tab(format!("Query {idx}"), None, "SELECT 1 AS ok;", cx);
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

        let editor_toolbar = h_flex()
            .h(px(34.0))
            .w_full()
            .px(px(8.0))
            .gap(px(4.0))
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border_subtle)
            .child(
                h_flex()
                    .id("btn-run-cursor")
                    .h(px(24.0))
                    .px(px(9.0))
                    .gap(px(5.0))
                    .rounded(px(5.0))
                    .bg(theme.accent)
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xffffff))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.accent_hover))
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.run_active_query(true, cx);
                    }))
                    .child(icon(DbxIcon::Play, 10.0, rgb(0xffffff)))
                    .child("Run (⌘↵)"),
            )
            .child(
                toolbar_button("btn-run-all", "Run All", &theme).on_click(cx.listener(
                    |this, _ev, _window, cx| {
                        this.run_active_query(false, cx);
                    },
                )),
            )
            .child(
                h_flex()
                    .id("btn-explain")
                    .px(px(7.0))
                    .py(px(3.0))
                    .gap(px(4.0))
                    .rounded(px(5.0))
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

                    let breadcrumb_bar = h_flex()
                        .h(px(36.0))
                        .w_full()
                        .px(px(12.0))
                        .gap(px(6.0))
                        .bg(theme.bg_surface)
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .child(db_logo(db_logo_key, 15.0))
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
                        .child(div().text_xs().text_color(theme.text_muted).child("›"))
                        .child(
                            div()
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(5.0))
                                .bg(theme.bg_elevated)
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(table_name.clone()),
                        )
                        .when(col_count > 0, |el| {
                            el.child(
                                div()
                                    .pl(px(4.0))
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!("{col_count} Columns")),
                            )
                        })
                        .child(div().flex_1())
                        .child(
                            h_flex()
                                .id("tbl-btn-structure")
                                .px(px(8.0))
                                .py(px(4.0))
                                .gap(px(5.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .when(cur_mode == TableTabMode::Structure, |el| {
                                    el.bg(theme.bg_selected)
                                })
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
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
                                .child(icon(DbxIcon::Edit, 12.0, theme.text_secondary))
                                .child(if cur_mode == TableTabMode::Structure {
                                    "Table Data"
                                } else {
                                    "Edit Structure"
                                }),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-charts")
                                .px(px(8.0))
                                .py(px(4.0))
                                .gap(px(5.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .when(cur_mode == TableTabMode::Chart, |el| {
                                    el.bg(theme.bg_selected)
                                })
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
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
                                .child(icon(DbxIcon::BarChart, 12.0, theme.text_secondary))
                                .child("Charts"),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-open-sql")
                                .px(px(8.0))
                                .py(px(4.0))
                                .gap(px(5.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                    this.add_sql_tab(
                                        format!("SQL: {tbl_for_open}"),
                                        Some(tbl_for_open.clone()),
                                        &sql_for_open,
                                        cx,
                                    );
                                }))
                                .child(icon(DbxIcon::Code, 12.0, theme.text_secondary))
                                .child("SQL Editor"),
                        )
                        .child(
                            h_flex()
                                .id("tbl-btn-tools")
                                .px(px(8.0))
                                .py(px(4.0))
                                .gap(px(5.0))
                                .rounded(px(5.0))
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.open_transfer_tab(TransferSubTab::Export, cx);
                                }))
                                .child(icon(DbxIcon::ArrowLeftRight, 12.0, theme.text_secondary))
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

        // Bottom-center dark Toast notification (exact Video 1 `Group deleted` toast!)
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
            .child(toolbar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .when(floating, |el| el.p(px(6.0)))
                    .items_stretch()
                    .when(!self.sidebar_collapsed, |el| {
                        el.child(sidebar).child(sidebar_splitter)
                    })
                    .child(center_pane)
                    .when(self.right_dock_open, |el| {
                        el.when(floating, |e| e.child(div().w(px(6.0))))
                            .child(self.right_dock.clone())
                    }),
            )
            .children(more_popover)
            .children(delete_group_modal)
            .children(toast_overlay)
            .when_some(self.connection_modal.as_ref(), |el, (modal, _)| {
                el.child(modal.clone())
            })
            .when_some(self.quick_open.as_ref(), |el, (qo, _)| el.child(qo.clone()))
    }
}

impl DbxWorkspace {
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

        // `Tables <count>` folder header (exact Pic 1 blue-tinted highlight pill!)
        tree_col = tree_col.child(
            h_flex()
                .id("tree-tables-group")
                .h(px(25.0))
                .pl(px(indent))
                .pr(px(8.0))
                .gap(px(5.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .bg(if self.tables_group_expanded {
                    theme.bg_selected
                } else {
                    theme.bg_sidebar
                })
                .hover(move |s| s.bg(theme.bg_hover))
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    this.tables_group_expanded = !this.tables_group_expanded;
                    cx.notify();
                }))
                .child(icon(
                    if self.tables_group_expanded {
                        DbxIcon::ChevronDown
                    } else {
                        DbxIcon::ChevronRight
                    },
                    10.0,
                    theme.text_muted,
                ))
                .child(icon(
                    if is_mongo {
                        DbxIcon::Braces
                    } else {
                        DbxIcon::Table
                    },
                    12.0,
                    theme.success,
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
                        .child(regular_tables.len().to_string()),
                ),
        );

        if self.tables_group_expanded {
            for (idx, table) in regular_tables.iter().enumerate() {
                let expanded = self.expanded_tables.contains(&table.name);
                let toggle_name = table.name.clone();
                let open_name = table.name.clone();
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
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.open_table_data_tab(open_name.clone(), cx);
                        }))
                        .when(!is_mongo, |el| {
                            el.child(
                                div()
                                    .id(("tree-table-exp", idx))
                                    .p(px(2.0))
                                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                                        cx.stop_propagation();
                                        this.toggle_table_expand(toggle_name.clone(), cx);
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
                            theme.success,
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
                        for col in cols {
                            tree_col = tree_col.child(
                                h_flex()
                                    .h(px(21.0))
                                    .pl(px(indent + 34.0))
                                    .pr(px(8.0))
                                    .gap(px(5.0))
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
                }
            }
        }

        // Views folder (if any views exist)
        if !views_list.is_empty() {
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
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.views_group_expanded = !this.views_group_expanded;
                        cx.notify();
                    }))
                    .child(icon(
                        if self.views_group_expanded {
                            DbxIcon::ChevronDown
                        } else {
                            DbxIcon::ChevronRight
                        },
                        10.0,
                        theme.text_muted,
                    ))
                    .child(icon(DbxIcon::Columns, 12.0, rgb(0x8b5cf6)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(format!("Views  {}", views_list.len())),
                    ),
            );
            if self.views_group_expanded {
                for (v_idx, v) in views_list.iter().enumerate() {
                    let v_name = v.name.clone();
                    tree_col = tree_col.child(
                        h_flex()
                            .id(("tree-view", v_idx))
                            .h(px(23.0))
                            .pl(px(indent + 16.0))
                            .gap(px(5.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.open_table_data_tab(v_name.clone(), cx);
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

        // Queries shortcut (matches Pic 1)
        tree_col = tree_col.child(
            h_flex()
                .id("tree-queries-group")
                .h(px(24.0))
                .pl(px(indent))
                .pr(px(8.0))
                .gap(px(5.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(move |s| s.bg(theme.bg_hover))
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    this.right_dock
                        .update(cx, |d, cx| d.set_active_tab(RightDockTab::SavedSql, cx));
                    this.right_dock_open = true;
                    cx.notify();
                }))
                .child(div().w(px(10.0)))
                .child(icon(DbxIcon::Bookmark, 12.0, theme.info))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child("Queries"),
                ),
        );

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
}
