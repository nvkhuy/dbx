pub mod export;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use dbx_gpui_ui::{lucide, with_alpha, 
    ContextMenuItem, ContextMenuState, DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge,
    h_flex, highlight_sql_line, icon, primary_button, render_context_menu, toolbar_button, v_flex,
};
use dbx_types::types::QueryResult;
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent,
    SharedString, StyledText, Subscription, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};

pub use export::{
    GridCopyFormat, csv_escape, export_rows_formatted, format_json_sql_literal,
    format_pending_sql_literal, quote_ident_for_dialect, sql_type_cast_suffix,
};

const ROW_NUM_COL_WIDTH: f32 = 48.0;
const ROW_HEIGHT: f32 = 26.0;
const HEADER_HEIGHT: f32 = 40.0;
/// V1 `editorSettings.tableFontFamily` default (`'JetBrains Mono', … Menlo`).
const TABLE_FONT: &str = "JetBrains Mono";
const TABLE_FONT_SIZE: f32 = 13.0;
const DEFAULT_COL_WIDTH: f32 = 160.0;
const MIN_COL_WIDTH: f32 = 64.0;
const MAX_COL_WIDTH: f32 = 640.0;
const MAX_GRID_UNDO: usize = 64;
/// V1 `RowStatusFilter`; `All` doubles as the `clean` row status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowStatusFilter {
    All,
    Changed,
    Edited,
    New,
    Deleted,
}

impl RowStatusFilter {
    const OPTIONS: [(RowStatusFilter, &'static str); 5] = [
        (RowStatusFilter::All, "All rows"),
        (RowStatusFilter::Changed, "Changed"),
        (RowStatusFilter::Edited, "Updated Items"),
        (RowStatusFilter::New, "New Items"),
        (RowStatusFilter::Deleted, "Deleted Items"),
    ];

    fn label(self) -> &'static str {
        Self::OPTIONS.iter().find(|(f, _)| *f == self).map(|(_, l)| *l).unwrap_or("All rows")
    }

    /// `matchesRowStatusFilter(status, filter)` with `self` as the filter.
    fn matches(self, status: RowStatusFilter) -> bool {
        match self {
            RowStatusFilter::All => true,
            RowStatusFilter::Changed => status != RowStatusFilter::All,
            other => other == status,
        }
    }
}

/// V1 `ColumnIndexKind`, ordered by `columnIndexPriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ColumnIndexKind {
    Index,
    Unique,
    Primary,
}

/// V1 `RESULT_PAGE_SIZE_OPTIONS`.
const PAGE_SIZE_OPTIONS: &[usize] = &[50, 100, 500, 1000];
/// V1 `MIN_RESULT_PAGE_SIZE` / `MAX_RESULT_PAGE_SIZE`.
const MAX_RESULT_PAGE_SIZE: usize = 1_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingCellValue {
    Null,
    Text(String),
}

/// Identifies a row in the DataGrid: either an existing row from `QueryResult` or a newly staged INSERT row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GridRowKey {
    Existing(usize),
    Inserted(usize),
}

/// Editing context supplied by the workspace when a query result maps cleanly to a table.
#[derive(Clone, Debug, Default)]
pub struct EditableTableContext {
    pub schema: Option<String>,
    pub table_name: Option<String>,
    pub primary_keys: Vec<String>,
    /// Engine dialect (`postgres`, `mysql`, `mariadb`, `sqlite`, `sqlserver`, `clickhouse`).
    pub dialect: String,
}

#[derive(Clone, Debug)]
pub enum DataGridEvent {
    CommitDml(Vec<String>),
    Refresh,
    CancelQuery,
    ApplyServerQuery {
        where_clause: String,
        order_by: String,
        limit: usize,
        offset: usize,
    },
    RequestExactCount {
        where_clause: String,
    },
    Notification(String),
    /// "Set default" in the rows-per-page menu (V1 `editorSettings.pageSize`).
    SetDefaultPageSize(usize),
}

#[derive(Clone)]
struct GridEditSnapshot {
    staged_edits: HashMap<(usize, usize), PendingCellValue>,
    inserted_rows: Vec<Vec<PendingCellValue>>,
    deleted_rows: HashSet<usize>,
}

#[derive(Clone, Copy, Debug)]
enum GridContextTarget {
    Header(usize),
    Cell(GridRowKey, usize),
}

/// Production 2D Virtualized & Editable DataGrid over zero-copy `Arc<QueryResult>` matching
/// `V1_UI_UX_SPECIFICATION.md` §10.2–§10.6:
/// - Vertical virtualization (`uniform_list`) + Horizontal scrolling & column freeze/hide/resize
/// - Multi-cell range/sparse selection + live Selection Statistics (`Sum`, `Avg`, `Min`, `Max`, `Count`)
/// - Full keyboard navigation & shortcuts (`F2`/`Enter`, `Tab` Transpose, `Mod+Z`/`Shift+Mod+Z`, `Mod+N`/`D`/`S`/`C`/`F`/`R`, `Delete`)
/// - Dialect-safe CRUD DML (`postgres`, `mysql`/`mariadb`, `sqlite`, `sqlserver`, `clickhouse`)
/// - Transpose View, 9-type cell colorization, Cell Detail Side Drawer (JSON + Hex + Metadata)
/// - Server-side WHERE / ORDER BY + Pagination + `COUNT(*)` + Local quick filter
/// - Right-click Context Menus + 8 Copy/Export formats (CSV, TSV, JSON, JSONL, Markdown, HTML, SQL INSERT, SQL IN)
pub struct DataGridView {
    theme: DbxTheme,
    focus_handle: FocusHandle,
    result: Option<Arc<QueryResult>>,
    error: Option<SharedString>,
    loading: bool,
    /// V1 restored data tab before its first reload (`grid.dataUnavailable`).
    needs_reload: bool,

    // Table metadata & server pagination state
    edit_context: EditableTableContext,
    server_page_size: usize,
    server_page_offset: usize,
    exact_row_count: Option<u64>,
    where_input: Entity<TextFieldView>,
    order_by_input: Entity<TextFieldView>,
    _where_sub: Subscription,
    _order_by_sub: Subscription,

    // Layout & presentation state
    col_widths: Vec<f32>,
    hidden_cols: HashSet<usize>,
    frozen_cols: usize,
    horizontal_scroll_px: f32,
    last_scroll_viewport_w: f32,
    resizing_col: Option<(usize, f32, f32)>,
    dragging_h_scrollbar: Option<(f32, f32, f32)>,
    scroll_handle: UniformListScrollHandle,
    colorize_types: bool,
    transpose_mode: bool,
    /// Query results: the workspace renders V1's result toolbar + topbar instead.
    external_toolbar: bool,
    transpose_row_idx: usize,
    show_detail_drawer: bool,
    show_column_layout: bool,
    show_goto_column: bool,
    show_export_menu: bool,
    show_page_size_menu: bool,
    show_quick_filter: bool,
    copy_format: GridCopyFormat,

    // Local filter & sort over row indices
    filter_input: Entity<TextFieldView>,
    _filter_sub: Subscription,
    filter_text: String,
    sort_col: Option<(usize, SortDirection)>,
    visible_row_indices: Vec<usize>,

    // Selection & full CRUD staging + undo/redo
    selected_cell: Option<(GridRowKey, usize)>,
    selected_cells: HashSet<(GridRowKey, usize)>,
    editing_cell: Option<(GridRowKey, usize)>,
    cell_editor: Entity<TextFieldView>,
    _cell_editor_sub: Subscription,
    staged_edits: HashMap<(usize, usize), PendingCellValue>,
    inserted_rows: Vec<Vec<PendingCellValue>>,
    deleted_rows: HashSet<usize>,
    undo_stack: Vec<GridEditSnapshot>,
    redo_stack: Vec<GridEditSnapshot>,
    show_dml_preview: bool,
    committing: bool,
    dml_feedback: Option<(bool, SharedString)>,
    executed_sql: Option<SharedString>,
    /// V1 `result.sqlPage`: the user's statement when the query result is paged with
    /// generated LIMIT/OFFSET SQL (the footer then shows "Current page SQL:").
    query_page_base_sql: Option<String>,
    default_page_size: usize,
    /// V1 `useDataGridAutoRefresh`: interval timer that re-runs the result.
    /// V1 `rowStatusFilter` ("All rows" select).
    row_status_filter: RowStatusFilter,
    show_row_status_menu: bool,
    auto_refresh_enabled: bool,
    auto_refresh_secs: u64,
    show_auto_refresh_menu: bool,
    auto_refresh_task: Option<gpui::Task<()>>,
    /// Table metadata type labels by lower-cased column name (V1 `columnTypeMap`), preferred
    /// over `QueryResult.column_types` in headers (`resolveHeaderColumnType`).
    table_column_types: HashMap<String, String>,
    /// V1 `columnIndexMap`: lower-cased column name → highest-priority index kind.
    column_index_kinds: HashMap<String, ColumnIndexKind>,
    custom_page_size_input: Entity<TextFieldView>,

    // Context menu
    context_menu: Option<(GridContextTarget, ContextMenuState)>,
}

impl EventEmitter<DataGridEvent> for DataGridView {}

impl Focusable for DataGridView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl DataGridView {
    pub fn result(&self) -> Option<Arc<QueryResult>> {
        self.result.clone()
    }

    pub fn error_message(&self) -> Option<SharedString> {
        self.error.clone()
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// The user's statement behind the current output (`result.sourceStatement`).
    pub fn source_sql(&self) -> Option<String> {
        self.query_page_base_sql
            .clone()
            .or_else(|| self.executed_sql.as_ref().map(|s| s.to_string()))
    }

    /// V1 `hasQueryOutput`: a result, an error or a running query.
    pub fn has_output(&self) -> bool {
        self.loading || self.result.is_some() || self.error.is_some()
    }

    pub fn new(theme: DbxTheme, cx: &mut Context<Self>) -> Self {
        let filter_input = cx.new(|cx| {
            TextFieldView::new("grid-filter-input", "Quick filter rows...", theme, cx)
                .with_height(24.0)
        });
        let _filter_sub = cx.subscribe(&filter_input, |this, _input, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(text) = ev {
                this.filter_text = text.clone();
                this.recompute_visible_rows();
                cx.notify();
            }
        });

        let where_input = cx.new(|cx| {
            // `DataGridConditionEditor` (compact): 14px monospace, `blue-500/70` placeholder.
            TextFieldView::new("grid-server-where", "WHERE", theme, cx)
                .with_monospace(true)
                .with_bare(true)
                .with_height(24.0)
                .with_text_size(14.0)
                .with_placeholder_color(if theme.is_dark { gpui::rgba(0x93c5fdb3) } else { gpui::rgba(0x3b82f6b3) })
        });
        let _where_sub = cx.subscribe(&where_input, |this, _in, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Submit(_) = ev {
                this.server_page_offset = 0;
                this.emit_server_query(cx);
            }
        });

        let custom_page_size_input = cx.new(|cx| {
            TextFieldView::new("grid-custom-page-size", "", theme, cx)
                .with_height(28.0)
                .with_text_size(14.0)
                .with_value("100")
        });
        cx.subscribe(&custom_page_size_input, |this, _in, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Submit(_) = ev {
                this.apply_custom_page_size(false, cx);
            }
        })
        .detach();

        let order_by_input = cx.new(|cx| {
            TextFieldView::new("grid-server-order", "ORDER BY", theme, cx)
                .with_monospace(true)
                .with_bare(true)
                .with_height(24.0)
                .with_text_size(14.0)
                .with_placeholder_color(if theme.is_dark { gpui::rgba(0xfdba74b3) } else { gpui::rgba(0xf97316b3) })
        });
        let _order_by_sub = cx.subscribe(&order_by_input, |this, _in, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Submit(_) = ev {
                this.server_page_offset = 0;
                this.emit_server_query(cx);
            }
        });

        let cell_editor = cx.new(|cx| {
            TextFieldView::new(
                "grid-cell-editor",
                "Edit cell value (Enter to stage)...",
                theme,
                cx,
            )
            .with_monospace(true)
        });
        let _cell_editor_sub =
            cx.subscribe(&cell_editor, |this, _input, ev: &TextFieldEvent, cx| match ev {
                TextFieldEvent::Submit(text) => {
                    this.commit_inline_edit(PendingCellValue::Text(text.clone()), cx);
                }
                TextFieldEvent::Cancel => {
                    this.editing_cell = None;
                    cx.notify();
                }
                TextFieldEvent::Changed(_) => {}
            });

        Self {
            theme,
            focus_handle: cx.focus_handle(),
            result: None,
            error: None,
            loading: false,
            needs_reload: false,
            edit_context: EditableTableContext::default(),
            server_page_size: 100,
            server_page_offset: 0,
            exact_row_count: None,
            where_input,
            order_by_input,
            _where_sub,
            _order_by_sub,
            col_widths: Vec::new(),
            hidden_cols: HashSet::new(),
            frozen_cols: 0,
            horizontal_scroll_px: 0.0,
            last_scroll_viewport_w: 800.0,
            resizing_col: None,
            dragging_h_scrollbar: None,
            scroll_handle: UniformListScrollHandle::new(),
            colorize_types: true,
            transpose_mode: false,
            external_toolbar: false,
            transpose_row_idx: 0,
            show_detail_drawer: false,
            show_column_layout: false,
            show_goto_column: false,
            show_export_menu: false,
            show_page_size_menu: false,
            show_quick_filter: false,
            copy_format: GridCopyFormat::Csv,
            filter_input,
            _filter_sub,
            filter_text: String::new(),
            sort_col: None,
            visible_row_indices: Vec::new(),
            selected_cell: None,
            selected_cells: HashSet::new(),
            editing_cell: None,
            cell_editor,
            _cell_editor_sub,
            staged_edits: HashMap::new(),
            inserted_rows: Vec::new(),
            deleted_rows: HashSet::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            show_dml_preview: false,
            committing: false,
            dml_feedback: None,
            executed_sql: None,
            query_page_base_sql: None,
            default_page_size: 100,
            row_status_filter: RowStatusFilter::All,
            show_row_status_menu: false,
            auto_refresh_enabled: false,
            auto_refresh_secs: 10,
            show_auto_refresh_menu: false,
            auto_refresh_task: None,
            table_column_types: HashMap::new(),
            column_index_kinds: HashMap::new(),
            custom_page_size_input,
            context_menu: None,
        }
    }

    pub fn set_colorize_types(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.colorize_types = enabled;
        cx.notify();
    }

    /// Mark the current result as one page of `base_sql` (or clear it with `None`).
    pub fn set_query_page(&mut self, base_sql: Option<String>, offset: usize, cx: &mut Context<Self>) {
        self.query_page_base_sql = base_sql;
        self.server_page_offset = offset;
        cx.notify();
    }

    /// V1 `buildColumnIndexMap(indexes, primaryKeys)`. Call before `set_result` so column
    /// widths reserve the marker.
    pub fn set_column_indexes(
        &mut self,
        indexes: &[(Vec<String>, bool, bool)],
        primary_keys: &[String],
        cx: &mut Context<Self>,
    ) {
        let mut map: HashMap<String, ColumnIndexKind> = HashMap::new();
        for pk in primary_keys {
            let key = pk.trim().to_lowercase();
            if !key.is_empty() {
                map.insert(key, ColumnIndexKind::Primary);
            }
        }
        for (columns, is_primary, is_unique) in indexes {
            let kind = if *is_primary {
                ColumnIndexKind::Primary
            } else if *is_unique {
                ColumnIndexKind::Unique
            } else {
                ColumnIndexKind::Index
            };
            for col in columns {
                let key = col.trim().to_lowercase();
                if key.is_empty() {
                    continue;
                }
                let entry = map.entry(key).or_insert(kind);
                if kind > *entry {
                    *entry = kind;
                }
            }
        }
        self.column_index_kinds = map;
        cx.notify();
    }

    fn column_index_kind(&self, name: &str) -> Option<ColumnIndexKind> {
        self.column_index_kinds.get(&name.trim().to_lowercase()).copied().or_else(|| {
            self.edit_context
                .primary_keys
                .iter()
                .any(|pk| pk.eq_ignore_ascii_case(name))
                .then_some(ColumnIndexKind::Primary)
        })
    }

    /// Table metadata column types (`name`, formatted type label) for header type lines.
    pub fn set_table_column_types(&mut self, types: Vec<(String, String)>, cx: &mut Context<Self>) {
        self.table_column_types =
            types.into_iter().map(|(name, ty)| (name.to_lowercase(), ty)).collect();
        cx.notify();
    }

    /// `headerColumnType`: table metadata by name, else the result type, shortened.
    fn header_type_label(&self, result: &QueryResult, col_idx: usize) -> String {
        let from_meta = result
            .columns
            .get(col_idx)
            .and_then(|name| self.table_column_types.get(&name.to_lowercase()))
            .map(|t| t.trim())
            .filter(|t| !t.is_empty());
        let resolved = from_meta
            .or_else(|| result.column_types.get(col_idx).map(|t| t.trim()))
            .unwrap_or("");
        if resolved.is_empty() {
            return String::new();
        }
        let compact = if resolved.to_ascii_lowercase().starts_with("enum") && resolved[4..].trim_start().starts_with('(') {
            "enum"
        } else {
            resolved
        };
        short_header_type_name(compact)
    }

    pub fn query_page_base_sql(&self) -> Option<&str> {
        self.query_page_base_sql.as_deref()
    }

    pub fn page_offset(&self) -> usize {
        self.server_page_offset
    }

    pub fn page_size(&self) -> usize {
        self.server_page_size
    }

    pub fn set_page_size(&mut self, page_size: usize, cx: &mut Context<Self>) {
        self.server_page_size = page_size.clamp(1, MAX_RESULT_PAGE_SIZE);
        self.default_page_size = self.server_page_size;
        cx.notify();
    }

    /// V1 `changePageSize`: switch rows per page and reload from the first page.
    fn change_page_size(&mut self, size: usize, cx: &mut Context<Self>) {
        self.server_page_size = size.clamp(1, MAX_RESULT_PAGE_SIZE);
        self.server_page_offset = 0;
        self.show_page_size_menu = false;
        self.emit_server_query(cx);
        cx.notify();
    }

    /// V1 `applyCustomPageSize` (+ `setDefaultPageSize` for "Set default").
    fn apply_custom_page_size(&mut self, set_default: bool, cx: &mut Context<Self>) {
        let raw = self.custom_page_size_input.read(cx).value().trim().to_string();
        let size = raw
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 1.0)
            .map(|v| (v.floor() as usize).min(MAX_RESULT_PAGE_SIZE))
            .unwrap_or(self.server_page_size);
        self.change_page_size(size, cx);
        if set_default {
            self.default_page_size = size;
            cx.emit(DataGridEvent::SetDefaultPageSize(size));
        }
    }

    pub fn set_exact_row_count(&mut self, count: Option<u64>, cx: &mut Context<Self>) {
        self.exact_row_count = count;
        cx.notify();
    }

    pub fn set_executed_sql(&mut self, sql: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.executed_sql = Some(sql.into());
        cx.notify();
    }

    pub fn toggle_column_layout(&mut self, cx: &mut Context<Self>) {
        self.show_column_layout = !self.show_column_layout;
        self.show_goto_column = false;
        self.show_export_menu = false;
        self.show_page_size_menu = false;
        cx.notify();
    }

    /// V1 restored data tab that has not been loaded yet.
    pub fn needs_reload(&self) -> bool {
        self.needs_reload && self.result.is_none()
    }

    pub fn is_column_layout_open(&self) -> bool {
        self.show_column_layout
    }

    pub fn toggle_goto_column(&mut self, cx: &mut Context<Self>) {
        self.show_goto_column = !self.show_goto_column;
        self.show_column_layout = false;
        self.show_export_menu = false;
        self.show_page_size_menu = false;
        cx.notify();
    }

    pub fn is_goto_column_open(&self) -> bool {
        self.show_goto_column
    }

    pub fn jump_to_column(&mut self, col_idx: usize, cx: &mut Context<Self>) {
        let Some(res) = &self.result else {
            return;
        };
        if col_idx >= res.columns.len() {
            return;
        }
        self.hidden_cols.remove(&col_idx);
        let total_cols = res.columns.len();
        self.ensure_col_visible(col_idx, total_cols);
        if let Some(&first_row) = self.visible_row_indices.first() {
            self.select_single_cell(GridRowKey::Existing(first_row), col_idx);
        }
        self.show_goto_column = false;
        cx.notify();
    }

    /// V1 `DataGrid` topbar for table data: the row status filter, `DataGridQueryControls`
    /// (WHERE | ORDER BY with their builder buttons and history chevrons), copy query SQL, then
    /// `DataGridToolbar` (refresh, auto refresh, Add Row split button, Delete Row, Commit,
    /// Rollback). `flex h-8 items-center border-b bg-muted/20`.
    fn render_v1_table_topbar(
        &self,
        pending_count: usize,
        has_selected_row: bool,
        selected_is_deleted: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = self.theme;
        let v1 = theme.v1;
        let muted = v1.muted_foreground;
        let fg = v1.foreground;
        let accent = v1.accent;
        let ghost = move |id: &'static str, h: f32| {
            div()
                .id(id)
                .h(px(h))
                .flex()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(theme.r_md())
                .cursor_pointer()
                .hover(move |s| s.bg(accent))
        };
        // `h-5 w-5 rounded border border-border/70` builder trigger, nudged by `-translate-x-1`.
        let builder_btn = move |id: &'static str, icon: &'static str| {
            div()
                .id(id)
                .size(px(20.0))
                .ml(px(-4.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(theme.r_sm())
                .border_1()
                .border_color(with_alpha(v1.border, 0.7))
                .cursor_pointer()
                .hover(move |s| s.bg(accent))
                .child(lucide(icon, 12.0, muted))
        };
        let can_commit = pending_count > 0 && !self.committing;
        let save_label = if self.committing { "Saving..." } else { "Commit" };

        h_flex()
            .h(px(33.0))
            .w_full()
            .flex_shrink_0()
            .items_stretch()
            .border_b_1()
            .border_color(v1.border)
            .bg(with_alpha(v1.muted, 0.2))
            .text_size(px(12.0))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .px(px(8.0))
                    .border_r_1()
                    .border_color(v1.border)
                    .child(self.render_row_status_select(cx)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(4.0))
                    .px(px(8.0))
                    .child(builder_btn("grid-where-builder", "funnel"))
                    .child(div().flex_1().min_w(px(0.0)).child(self.where_input.clone()))
                    .child(lucide("chevron-down", 12.0, muted)),
            )
            .child(
                div()
                    .w(px(8.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_l_1()
                    .border_r_1()
                    .border_color(with_alpha(v1.border, 0.8))
                    .bg(with_alpha(v1.muted, 0.15))
                    .child(div().w(px(1.0)).h(px(20.0)).bg(v1.border)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(4.0))
                    .px(px(8.0))
                    .border_r_1()
                    .border_color(v1.border)
                    .child(builder_btn("grid-order-builder", "arrow-up-down"))
                    .child(div().flex_1().min_w(px(0.0)).child(self.order_by_input.clone()))
                    .child(lucide("chevron-down", 12.0, muted)),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .px(px(4.0))
                    .border_r_1()
                    .border_color(v1.border)
                    .child(
                        ghost("grid-copy-query-sql", 20.0)
                            .w(px(20.0))
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                if let Some(sql) = this.executed_sql.clone() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(sql.to_string()));
                                    cx.emit(DataGridEvent::Notification("Copied SQL to clipboard".to_string()));
                                }
                            }))
                            .child(lucide("copy", 16.0, fg)),
                    ),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(4.0))
                    .child(
                        ghost("grid-refresh", 20.0)
                            .w(px(20.0))
                            .on_click(cx.listener(|this, _ev, _w, cx| this.emit_server_query(cx)))
                            .child(lucide("refresh-ccw", 16.0, fg)),
                    )
                    .child(self.render_auto_refresh_control(cx))
                    // `Add Row` split button: `h-5 rounded-md border`.
                    .child(
                        h_flex()
                            .h(px(20.0))
                            .flex_shrink_0()
                            .rounded(theme.r_md())
                            .border_1()
                            .border_color(v1.border)
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("grid-add-row")
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .px(px(6.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(accent))
                                    .on_click(cx.listener(|this, _ev, window, cx| this.add_new_row(window, cx)))
                                    .child(lucide("plus", 16.0, fg))
                                    .child("Add Row"),
                            )
                            .child(
                                div()
                                    .id("grid-add-row-menu")
                                    .w(px(20.0))
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border_l_1()
                                    .border_color(v1.border)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(accent))
                                    .child(lucide("chevron-down", 12.0, fg)),
                            ),
                    )
                    .child(
                        ghost("grid-delete-row", 20.0)
                            .gap(px(4.0))
                            .px(px(6.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(v1.destructive)
                            .when(!has_selected_row, |el| el.opacity(0.5))
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                if this.selected_cell.is_some() {
                                    this.toggle_delete_selected_row(cx);
                                }
                            }))
                            .child(lucide("trash", 16.0, v1.destructive))
                            .child(if selected_is_deleted { "Restore Row" } else { "Delete Row" }),
                    )
                    .when(pending_count > 0 || self.show_dml_preview, |el| {
                        el.child(
                            ghost("grid-dml-preview", 20.0)
                                .gap(px(4.0))
                                .px(px(6.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(fg)
                                .when(self.show_dml_preview, |el| el.bg(accent))
                                .on_click(cx.listener(|this, _ev, _w, cx| {
                                    this.show_dml_preview = !this.show_dml_preview;
                                    cx.notify();
                                }))
                                .child(lucide("eye", 16.0, fg))
                                .child("Preview"),
                        )
                    })
                    // `variant=default` Commit with the amber pending badge.
                    .child(
                        div()
                            .id("grid-commit-dml")
                            .ml(px(8.0))
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .px(px(6.0))
                            .rounded(theme.r_md())
                            .bg(v1.primary)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(v1.primary_foreground)
                            .when(!can_commit, |el| el.opacity(0.5))
                            .when(can_commit, |el| el.cursor_pointer().hover(move |s| s.bg(with_alpha(v1.primary, 0.9))))
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                if this.committing || this.total_pending_changes() == 0 {
                                    return;
                                }
                                match this.try_generate_dml_statements() {
                                    Ok(stmts) if !stmts.is_empty() => {
                                        this.set_committing(true, cx);
                                        cx.emit(DataGridEvent::CommitDml(stmts));
                                    }
                                    Ok(_) => this.set_dml_error("No DML statements generated", cx),
                                    Err(err) => this.set_dml_error(err, cx),
                                }
                            }))
                            .map(|el| {
                                if pending_count > 0 {
                                    el.child(
                                        div()
                                            .h(px(14.0))
                                            .min_w(px(14.0))
                                            .px(px(4.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .bg(gpui::rgb(0xfcd34d))
                                            .text_size(px(9.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(0x451a03))
                                            .child(pending_count.to_string()),
                                    )
                                } else {
                                    el.child(lucide("save", 16.0, v1.primary_foreground))
                                }
                            })
                            .child(save_label),
                    )
                    // `variant=outline` Rollback.
                    .child(
                        div()
                            .id("grid-revert-edits")
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .px(px(6.0))
                            .rounded(theme.r_md())
                            .border_1()
                            .border_color(v1.border)
                            .bg(v1.background)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(fg)
                            .when(pending_count == 0, |el| el.opacity(0.5))
                            .when(pending_count > 0, |el| el.cursor_pointer().hover(move |s| s.bg(accent)))
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                if this.total_pending_changes() > 0 {
                                    this.clear_staged_edits(cx);
                                }
                            }))
                            .child(lucide("rotate-ccw", 16.0, fg))
                            .child("Rollback"),
                    ),
            )
            .into_any_element()
    }

    /// V1 `closeCurrentQueryResult`.
    pub fn clear_output(&mut self, cx: &mut Context<Self>) {
        self.result = None;
        self.error = None;
        self.loading = false;
        cx.notify();
    }

    pub fn request_refresh(&mut self, cx: &mut Context<Self>) {
        cx.emit(DataGridEvent::Refresh);
    }

    /// Re-run the current output: the table page query, or the SQL result.
    fn refresh_output(&mut self, cx: &mut Context<Self>) {
        let table_data = !self.external_toolbar
            && self.edit_context.table_name.as_deref().is_some_and(|t| !t.trim().is_empty());
        if table_data {
            self.emit_server_query(cx);
        } else {
            cx.emit(DataGridEvent::Refresh);
        }
    }

    /// `start()`: one tick per interval; a tick is skipped while loading or saving.
    fn restart_auto_refresh(&mut self, cx: &mut Context<Self>) {
        self.auto_refresh_task = None;
        if !self.auto_refresh_enabled {
            return;
        }
        let secs = self.auto_refresh_secs.max(1);
        self.auto_refresh_task = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_secs(secs)).await;
            let alive = this.update(cx, |g, cx| {
                if g.auto_refresh_enabled && !g.loading && !g.committing {
                    g.refresh_output(cx);
                }
            });
            if alive.is_err() {
                break;
            }
        }));
    }

    /// `SelectTrigger class="h-5 max-w-28 border-0 bg-transparent px-0 text-xs font-medium
    /// text-foreground/70"` with a `position="popper"` `SelectContent` of row statuses.
    fn render_row_status_select(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = self.theme;
        let v1 = theme.v1;
        let open = self.show_row_status_menu;
        let fg = if open { v1.foreground } else { with_alpha(v1.foreground, 0.7) };
        let current = self.row_status_filter;
        let trigger = h_flex()
            .id("grid-row-status-filter")
            .h(px(20.0))
            .max_w(px(112.0))
            .gap(px(4.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(fg)
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _ev, _w, cx| {
                this.show_row_status_menu = !this.show_row_status_menu;
                cx.notify();
            }))
            .child(div().truncate().child(current.label()))
            .child(lucide("chevron-down", 12.0, with_alpha(fg, 0.5)));
        let menu = open.then(|| {
            gpui::deferred(
                dbx_gpui_ui::v1ui::menu_surface(&theme)
                    .id("grid-row-status-menu")
                    .absolute()
                    .top(px(24.0))
                    .left(px(0.0))
                    .w(px(144.0))
                    .on_mouse_down_out(cx.listener(|this, _ev, _w, cx| {
                        this.show_row_status_menu = false;
                        cx.notify();
                    }))
                    .children(RowStatusFilter::OPTIONS.iter().enumerate().map(|(i, (filter, label))| {
                        let filter = *filter;
                        // shadcn `SelectItem`: `py-1 pr-8 pl-1.5 text-sm`, check on the right.
                        h_flex()
                            .id(("grid-row-status-opt", i))
                            .relative()
                            .py(px(4.0))
                            .pl(px(6.0))
                            .pr(px(32.0))
                            .rounded(theme.r_md())
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font_weight(gpui::FontWeight::NORMAL)
                            .text_color(v1.popover_foreground)
                            .cursor_pointer()
                            .hover(move |s| s.bg(v1.accent).text_color(v1.accent_foreground))
                            .on_click(cx.listener(move |this, _ev, _w, cx| {
                                this.row_status_filter = filter;
                                this.show_row_status_menu = false;
                                this.recompute_visible_rows();
                                cx.notify();
                            }))
                            .child(*label)
                            .when(filter == current, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .right(px(8.0))
                                        .top(px(7.0))
                                        .child(lucide("check", 14.0, v1.popover_foreground)),
                                )
                            })
                    })),
            )
            .with_priority(1)
        });
        div().relative().child(trigger).children(menu).into_any_element()
    }

    /// `DataGridToolbar` auto-refresh trigger (`timer` clock) and its `w-40` dropdown:
    /// Start/Stop, then `Refresh every Ns` for 5/10/30/60/300 seconds.
    pub fn render_auto_refresh_control(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        const INTERVALS: [u64; 5] = [5, 10, 30, 60, 300];
        let theme = self.theme;
        let v1 = theme.v1;
        let enabled = self.auto_refresh_enabled;
        let secs = self.auto_refresh_secs;
        let (fg, bg, hover_bg) = if enabled {
            (v1.primary, Some(with_alpha(v1.primary, 0.1)), with_alpha(v1.primary, 0.15))
        } else {
            (v1.muted_foreground, None, v1.accent)
        };
        let trigger = div()
            .id("grid-auto-refresh")
            .size(px(20.0))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(theme.r_md())
            .cursor_pointer()
            .when_some(bg, |el, bg| el.bg(bg))
            .hover(move |s| s.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _ev, _w, cx| {
                this.show_auto_refresh_menu = !this.show_auto_refresh_menu;
                cx.notify();
            }))
            .child(lucide("timer", 16.0, fg));
        let item = move |id: (&'static str, u64), checked: bool, label: String| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(6.0))
                .py(px(4.0))
                .rounded(theme.r_md())
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(v1.popover_foreground)
                .cursor_pointer()
                .hover(move |s| s.bg(v1.accent).text_color(v1.accent_foreground))
                .child(if checked {
                    lucide("check", 14.0, v1.popover_foreground).into_any_element()
                } else {
                    div().size(px(14.0)).flex_shrink_0().into_any_element()
                })
                .child(label)
        };
        let menu = self.show_auto_refresh_menu.then(|| {
            gpui::deferred(
                dbx_gpui_ui::v1ui::menu_surface(&theme)
                    .id("grid-auto-refresh-menu")
                    .absolute()
                    .top(px(24.0))
                    .right(px(0.0))
                    .w(px(160.0))
                    .on_mouse_down_out(cx.listener(|this, _ev, _w, cx| {
                        this.show_auto_refresh_menu = false;
                        cx.notify();
                    }))
                    .child(
                        item(("grid-auto-refresh-toggle", 0), enabled, if enabled {
                            "Stop auto-refresh".to_string()
                        } else {
                            "Start auto-refresh".to_string()
                        })
                        .on_click(cx.listener(|this, _ev, _w, cx| {
                            this.auto_refresh_enabled = !this.auto_refresh_enabled;
                            this.show_auto_refresh_menu = false;
                            this.restart_auto_refresh(cx);
                            cx.notify();
                        })),
                    )
                    .children(INTERVALS.into_iter().map(|n| {
                        item(("grid-auto-refresh-interval", n), enabled && secs == n, format!("Refresh every {n}s"))
                            .on_click(cx.listener(move |this, _ev, _w, cx| {
                                // Selecting an interval also starts auto-refresh.
                                this.auto_refresh_secs = n;
                                this.auto_refresh_enabled = true;
                                this.show_auto_refresh_menu = false;
                                this.restart_auto_refresh(cx);
                                cx.notify();
                            }))
                    })),
            )
            .with_priority(1)
        });
        div().relative().flex_shrink_0().child(trigger).children(menu).into_any_element()
    }

    pub fn toggle_export_menu(&mut self, cx: &mut Context<Self>) {
        self.show_export_menu = !self.show_export_menu;
        self.show_column_layout = false;
        self.show_goto_column = false;
        self.show_page_size_menu = false;
        cx.notify();
    }

    pub fn set_external_toolbar(&mut self, external: bool, cx: &mut Context<Self>) {
        if self.external_toolbar != external {
            self.external_toolbar = external;
            cx.notify();
        }
    }

    pub fn is_transposed(&self) -> bool {
        self.transpose_mode
    }

    pub fn toggle_transpose(&mut self, cx: &mut Context<Self>) {
        self.transpose_mode = !self.transpose_mode;
        cx.notify();
    }

    /// Whether the result belongs to a table (editable, server-side paging and filters).
    pub fn is_table_scoped(&self) -> bool {
        self.edit_context.table_name.as_deref().is_some_and(|t| !t.trim().is_empty())
    }

    /// `smart` copy of the current selection, or of the visible rows when nothing is selected.
    pub fn copy_smart(&mut self, cx: &mut Context<Self>) {
        self.copy_visible_formatted(self.copy_format, cx);
    }

    pub fn toggle_detail_drawer(&mut self, cx: &mut Context<Self>) {
        self.show_detail_drawer = !self.show_detail_drawer;
        cx.notify();
    }

    pub fn is_detail_drawer_open(&self) -> bool {
        self.show_detail_drawer
    }

    pub fn toggle_quick_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_quick_filter = !self.show_quick_filter;
        if self.show_quick_filter {
            self.filter_input.update(cx, |f, cx| f.focus(window, cx));
        } else {
            self.filter_text.clear();
            self.filter_input.update(cx, |f, cx| f.set_value("", cx));
            self.recompute_visible_rows();
        }
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.filter_input.update(cx, |f, cx| f.set_theme(theme, cx));
        self.where_input.update(cx, |f, cx| f.set_theme(theme, cx));
        self.order_by_input.update(cx, |f, cx| f.set_theme(theme, cx));
        self.cell_editor.update(cx, |e, cx| e.set_theme(theme, cx));
        cx.notify();
    }

    /// Show V1's "Table data needs to be reloaded" state until the next load.
    pub fn set_needs_reload(&mut self, needs_reload: bool, cx: &mut Context<Self>) {
        self.needs_reload = needs_reload;
        cx.notify();
    }

    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        if loading {
            self.needs_reload = false;
        }
        self.loading = loading;
        if loading {
            self.error = None;
        }
        cx.notify();
    }

    pub fn set_result(
        &mut self,
        result: Arc<QueryResult>,
        edit_context: EditableTableContext,
        cx: &mut Context<Self>,
    ) {
        self.loading = false;
        self.error = None;
        self.selected_cell = None;
        self.selected_cells.clear();
        self.editing_cell = None;
        self.staged_edits.clear();
        self.inserted_rows.clear();
        self.deleted_rows.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.hidden_cols.clear();
        self.show_dml_preview = false;
        self.committing = false;
        self.sort_col = None;
        self.horizontal_scroll_px = 0.0;
        self.transpose_row_idx = 0;
        self.context_menu = None;
        self.show_page_size_menu = false;
        self.edit_context = edit_context;
        // V1 `calculateDataGridColumnWidth` ("standard" density, compact header actions).
        let indexed: Vec<bool> =
            result.columns.iter().map(|name| self.column_index_kind(name).is_some()).collect();
        self.col_widths = result
            .columns
            .iter()
            .enumerate()
            .map(|(col_idx, name)| {
                const CHAR_W: f32 = 8.0;
                let text_w = |text: &str, limit: usize| -> f32 {
                    text.chars().take(limit).map(|c| if (c as u32) > 0x7e { CHAR_W * 2.0 } else { CHAR_W }).sum()
                };
                let indicator = if indexed.get(col_idx).copied().unwrap_or(false) { 16.0 } else { 0.0 };
                let header_w = (text_w(name, usize::MAX) + 59.0 + indicator).min(500.0);
                let n = result.rows.len();
                let sample: Vec<&serde_json::Value> = if n <= 50 {
                    result.rows.iter().filter_map(|r| r.get(col_idx)).collect()
                } else {
                    result.rows[..25].iter().chain(result.rows[n - 25..].iter()).filter_map(|r| r.get(col_idx)).collect()
                };
                let mut value_ws: Vec<f32> = sample
                    .into_iter()
                    .filter(|v| !v.is_null())
                    .map(|v| {
                        let text = match v {
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        text_w(&text, 40) + 24.0 + 12.0
                    })
                    .collect();
                value_ws.sort_by(f32::total_cmp);
                let value_w = if value_ws.is_empty() {
                    0.0
                } else if value_ws.len() == 1 {
                    value_ws[0]
                } else {
                    value_ws[((0.9 * value_ws.len() as f32) as usize).min(value_ws.len() - 1)]
                };
                header_w.max(value_w.min(360.0)).max(60.0).round()
            })
            .collect();
        self.frozen_cols = self.frozen_cols.min(result.columns.len());
        self.result = Some(result);
        self.recompute_visible_rows();
        cx.notify();
    }

    pub fn set_committing(&mut self, committing: bool, cx: &mut Context<Self>) {
        self.committing = committing;
        if committing {
            self.dml_feedback = None;
        }
        cx.notify();
    }

    pub fn set_dml_error(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.committing = false;
        self.show_dml_preview = true;
        self.dml_feedback = Some((false, message.into()));
        cx.notify();
    }

    pub fn set_dml_success(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.committing = false;
        self.staged_edits.clear();
        self.inserted_rows.clear();
        self.deleted_rows.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.editing_cell = None;
        self.show_dml_preview = false;
        self.dml_feedback = Some((true, message.into()));
        cx.notify();
    }

    pub fn set_error(&mut self, error: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.loading = false;
        self.error = Some(error.into());
        cx.notify();
    }

    pub fn total_pending_changes(&self) -> usize {
        self.staged_edits.len() + self.inserted_rows.len() + self.deleted_rows.len()
    }

    fn snapshot_for_undo(&mut self) {
        if self.undo_stack.len() >= MAX_GRID_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(GridEditSnapshot {
            staged_edits: self.staged_edits.clone(),
            inserted_rows: self.inserted_rows.clone(),
            deleted_rows: self.deleted_rows.clone(),
        });
        self.redo_stack.clear();
    }

    pub fn undo_staged(&mut self, cx: &mut Context<Self>) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(GridEditSnapshot {
                staged_edits: self.staged_edits.clone(),
                inserted_rows: self.inserted_rows.clone(),
                deleted_rows: self.deleted_rows.clone(),
            });
            self.staged_edits = prev.staged_edits;
            self.inserted_rows = prev.inserted_rows;
            self.deleted_rows = prev.deleted_rows;
            self.recompute_visible_rows();
            cx.notify();
        }
    }

    pub fn redo_staged(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(GridEditSnapshot {
                staged_edits: self.staged_edits.clone(),
                inserted_rows: self.inserted_rows.clone(),
                deleted_rows: self.deleted_rows.clone(),
            });
            self.staged_edits = next.staged_edits;
            self.inserted_rows = next.inserted_rows;
            self.deleted_rows = next.deleted_rows;
            self.recompute_visible_rows();
            cx.notify();
        }
    }

    pub fn clear_staged_edits(&mut self, cx: &mut Context<Self>) {
        if self.total_pending_changes() > 0 {
            self.snapshot_for_undo();
        }
        self.staged_edits.clear();
        self.inserted_rows.clear();
        self.deleted_rows.clear();
        self.editing_cell = None;
        self.show_dml_preview = false;
        self.committing = false;
        self.dml_feedback = None;
        cx.notify();
    }

    fn emit_server_query(&self, cx: &mut Context<Self>) {
        let where_clause = self.where_input.read(cx).value().trim().to_string();
        let order_by = self.order_by_input.read(cx).value().trim().to_string();
        cx.emit(DataGridEvent::ApplyServerQuery {
            where_clause,
            order_by,
            limit: self.server_page_size,
            offset: self.server_page_offset,
        });
    }

    fn add_new_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // `rowStatusFilterAfterAddingRow`.
        if !self.row_status_filter.matches(RowStatusFilter::New) {
            self.row_status_filter = RowStatusFilter::All;
            self.recompute_visible_rows();
        }
        let Some((col_count, first_editable_col)) = self.result.as_ref().and_then(|result| {
            if result.columns.is_empty() {
                return None;
            }
            let col_count = result.columns.len();
            let first_editable_col =
                if col_count > 1 && result.columns[0].eq_ignore_ascii_case("id") {
                    1
                } else {
                    0
                };
            Some((col_count, first_editable_col))
        }) else {
            return;
        };
        self.snapshot_for_undo();
        self.inserted_rows.push(vec![PendingCellValue::Null; col_count]);
        let new_idx = self.inserted_rows.len() - 1;
        self.begin_inline_edit(GridRowKey::Inserted(new_idx), first_editable_col, window, cx);
    }

    fn clone_selected_row(&mut self, cx: &mut Context<Self>) {
        let Some(result) = &self.result else {
            return;
        };
        let Some((rk, _)) = self.selected_cell else {
            return;
        };
        let cloned: Vec<PendingCellValue> = match rk {
            GridRowKey::Existing(orig_idx) => {
                let Some(row) = result.rows.get(orig_idx) else {
                    return;
                };
                row.iter()
                    .enumerate()
                    .map(|(c, v)| {
                        if let Some(staged) = self.staged_edits.get(&(orig_idx, c)) {
                            staged.clone()
                        } else if result
                            .columns
                            .get(c)
                            .is_some_and(|n| n.eq_ignore_ascii_case("id"))
                        {
                            PendingCellValue::Null
                        } else if v.is_null() {
                            PendingCellValue::Null
                        } else if let Some(s) = v.as_str() {
                            PendingCellValue::Text(s.to_string())
                        } else {
                            PendingCellValue::Text(v.to_string())
                        }
                    })
                    .collect()
            }
            GridRowKey::Inserted(ins_idx) => {
                let Some(row) = self.inserted_rows.get(ins_idx) else {
                    return;
                };
                row.clone()
            }
        };
        self.snapshot_for_undo();
        self.inserted_rows.push(cloned);
        let new_idx = self.inserted_rows.len() - 1;
        self.select_single_cell(GridRowKey::Inserted(new_idx), 0);
        cx.notify();
    }

    fn toggle_delete_selected_row(&mut self, cx: &mut Context<Self>) {
        let Some((row_key, _)) = self.selected_cell else {
            return;
        };
        self.snapshot_for_undo();
        match row_key {
            GridRowKey::Existing(orig_idx) => {
                if self.deleted_rows.contains(&orig_idx) {
                    self.deleted_rows.remove(&orig_idx);
                } else {
                    self.deleted_rows.insert(orig_idx);
                }
            }
            GridRowKey::Inserted(ins_idx) => {
                if ins_idx < self.inserted_rows.len() {
                    self.inserted_rows.remove(ins_idx);
                    self.selected_cell = None;
                    self.selected_cells.clear();
                    self.editing_cell = None;
                }
            }
        }
        cx.notify();
    }

    fn set_selected_cells_null(&mut self, cx: &mut Context<Self>) {
        let targets: Vec<(GridRowKey, usize)> = if !self.selected_cells.is_empty() {
            self.selected_cells.iter().copied().collect()
        } else if let Some(c) = self.selected_cell {
            vec![c]
        } else {
            return;
        };
        self.snapshot_for_undo();
        for (rk, col_idx) in targets {
            match rk {
                GridRowKey::Existing(row_idx) => {
                    self.staged_edits.insert((row_idx, col_idx), PendingCellValue::Null);
                }
                GridRowKey::Inserted(ins_idx) => {
                    if let Some(slot) = self.inserted_rows.get_mut(ins_idx).and_then(|r| r.get_mut(col_idx)) {
                        *slot = PendingCellValue::Null;
                    }
                }
            }
        }
        self.recompute_visible_rows();
        cx.notify();
    }

    fn select_single_cell(&mut self, rk: GridRowKey, col_idx: usize) {
        self.selected_cell = Some((rk, col_idx));
        self.selected_cells.clear();
        self.selected_cells.insert((rk, col_idx));
    }

    fn select_cell_with_modifiers(
        &mut self,
        rk: GridRowKey,
        col_idx: usize,
        shift: bool,
        cmd: bool,
    ) {
        if cmd {
            if !self.selected_cells.remove(&(rk, col_idx)) {
                self.selected_cells.insert((rk, col_idx));
            }
            self.selected_cell = Some((rk, col_idx));
            return;
        }
        if shift {
            if let Some((anchor_rk, anchor_col)) = self.selected_cell {
                let vis_of = |key: GridRowKey| -> Option<usize> {
                    match key {
                        GridRowKey::Inserted(i) => Some(i),
                        GridRowKey::Existing(orig) => self
                            .visible_row_indices
                            .iter()
                            .position(|&x| x == orig)
                            .map(|p| p + self.shown_inserted_count()),
                    }
                };
                if let (Some(r0), Some(r1)) = (vis_of(anchor_rk), vis_of(rk)) {
                    let (r_min, r_max) = if r0 <= r1 { (r0, r1) } else { (r1, r0) };
                    let (c_min, c_max) = if anchor_col <= col_idx {
                        (anchor_col, col_idx)
                    } else {
                        (col_idx, anchor_col)
                    };
                    self.selected_cells.clear();
                    for vr in r_min..=r_max {
                        let key = if vr < self.shown_inserted_count() {
                            GridRowKey::Inserted(vr)
                        } else if let Some(&orig) =
                            self.visible_row_indices.get(vr - self.shown_inserted_count())
                        {
                            GridRowKey::Existing(orig)
                        } else {
                            continue;
                        };
                        for c in c_min..=c_max {
                            self.selected_cells.insert((key, c));
                        }
                    }
                    self.selected_cell = Some((rk, col_idx));
                    return;
                }
            }
        }
        self.select_single_cell(rk, col_idx);
    }

    fn selection_stats(&self) -> Option<(usize, usize, Option<(f64, f64, f64, f64)>)> {
        if self.selected_cells.len() <= 1 {
            return None;
        }
        let result = self.result.as_ref()?;
        let mut count = 0usize;
        let mut num_count = 0usize;
        let mut sum = 0.0f64;
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;

        for &(rk, col_idx) in &self.selected_cells {
            count += 1;
            let text = match rk {
                GridRowKey::Existing(r) => result
                    .rows
                    .get(r)
                    .and_then(|row| row.get(col_idx))
                    .map(|v| self.effective_existing_cell_text(r, col_idx, v))
                    .unwrap_or_default(),
                GridRowKey::Inserted(i) => match self.inserted_rows.get(i).and_then(|r| r.get(col_idx)) {
                    Some(PendingCellValue::Text(s)) => s.clone(),
                    _ => String::new(),
                },
            };
            if let Ok(n) = text.trim().parse::<f64>() {
                if n.is_finite() {
                    num_count += 1;
                    sum += n;
                    min_v = min_v.min(n);
                    max_v = max_v.max(n);
                }
            }
        }
        let numeric = if num_count > 0 {
            Some((sum, sum / num_count as f64, min_v, max_v))
        } else {
            None
        };
        Some((count, num_count, numeric))
    }

    /// Inserted (`new`) rows shown under the row status filter (`matchesRowStatusFilter`).
    fn shown_inserted_count(&self) -> usize {
        if self.row_status_filter.matches(RowStatusFilter::New) {
            self.inserted_rows.len()
        } else {
            0
        }
    }

    /// `gridRowStatus` of an existing row.
    fn existing_row_status(&self, row_idx: usize) -> RowStatusFilter {
        if self.deleted_rows.contains(&row_idx) {
            RowStatusFilter::Deleted
        } else if self.staged_edits.keys().any(|(r, _)| *r == row_idx) {
            RowStatusFilter::Edited
        } else {
            RowStatusFilter::All
        }
    }

    fn recompute_visible_rows(&mut self) {
        let Some(result) = self.result.clone() else {
            self.visible_row_indices.clear();
            return;
        };

        let needle = self.filter_text.trim().to_ascii_lowercase();
        let mut indices: Vec<usize> = if needle.is_empty() {
            (0..result.rows.len()).collect()
        } else {
            (0..result.rows.len())
                .filter(|&row_idx| {
                    result.rows[row_idx].iter().enumerate().any(|(col_idx, val)| {
                        let text = self.effective_existing_cell_text(row_idx, col_idx, val);
                        text.to_ascii_lowercase().contains(&needle)
                    })
                })
                .collect()
        };

        if self.row_status_filter != RowStatusFilter::All {
            let filter = self.row_status_filter;
            indices.retain(|&row_idx| {
                let status = self.existing_row_status(row_idx);
                status != RowStatusFilter::All && filter.matches(status)
            });
        }

        if let Some((sort_col, dir)) = &self.sort_col {
            let col = *sort_col;
            let ascending = *dir == SortDirection::Asc;
            indices.sort_by(|&a, &b| {
                let va = result.rows[a].get(col);
                let vb = result.rows[b].get(col);
                let ord = Self::compare_json_values(va, vb);
                if ascending { ord } else { ord.reverse() }
            });
        }

        self.visible_row_indices = indices;
    }

    fn compare_json_values(
        a: Option<&serde_json::Value>,
        b: Option<&serde_json::Value>,
    ) -> std::cmp::Ordering {
        use serde_json::Value;
        match (a, b) {
            (None | Some(Value::Null), None | Some(Value::Null)) => std::cmp::Ordering::Equal,
            (None | Some(Value::Null), _) => std::cmp::Ordering::Greater,
            (_, None | Some(Value::Null)) => std::cmp::Ordering::Less,
            (Some(Value::Number(na)), Some(Value::Number(nb))) => na
                .as_f64()
                .unwrap_or(0.0)
                .total_cmp(&nb.as_f64().unwrap_or(0.0)),
            (Some(va), Some(vb)) => Self::raw_value_to_string(va).cmp(&Self::raw_value_to_string(vb)),
        }
    }

    fn raw_value_to_string(value: &serde_json::Value) -> String {
        match value {
            serde_json::Value::Null => "NULL".to_string(),
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }

    fn effective_existing_cell_text(
        &self,
        row_idx: usize,
        col_idx: usize,
        orig: &serde_json::Value,
    ) -> String {
        match self.staged_edits.get(&(row_idx, col_idx)) {
            Some(PendingCellValue::Null) => "NULL".to_string(),
            Some(PendingCellValue::Text(t)) => t.clone(),
            None => Self::raw_value_to_string(orig),
        }
    }

    fn effective_cell_preview(
        staged: Option<&PendingCellValue>,
        value: &serde_json::Value,
    ) -> (SharedString, bool, bool) {
        if let Some(edit) = staged {
            return match edit {
                PendingCellValue::Null => (SharedString::from("NULL"), true, true),
                PendingCellValue::Text(s) => (Self::truncate_preview(s), false, true),
            };
        }
        match value {
            serde_json::Value::Null => (SharedString::from("NULL"), true, false),
            serde_json::Value::String(s) => (Self::truncate_preview(s), false, false),
            other => (SharedString::from(other.to_string()), false, false),
        }
    }

    fn truncate_preview(s: &str) -> SharedString {
        if s.len() > 140 {
            let mut preview = String::with_capacity(143);
            for ch in s.chars().take(140) {
                preview.push(if ch == '\n' || ch == '\r' { ' ' } else { ch });
            }
            preview.push_str("...");
            SharedString::from(preview)
        } else {
            SharedString::from(s.replace(['\n', '\r'], " "))
        }
    }

    fn toggle_sort(&mut self, col_idx: usize, cx: &mut Context<Self>) {
        self.sort_col = match &self.sort_col {
            Some((c, SortDirection::Asc)) if *c == col_idx => Some((col_idx, SortDirection::Desc)),
            Some((c, SortDirection::Desc)) if *c == col_idx => None,
            _ => Some((col_idx, SortDirection::Asc)),
        };
        self.recompute_visible_rows();
        cx.notify();
    }

    fn adjust_col_width(&mut self, col_idx: usize, delta: f32, cx: &mut Context<Self>) {
        if let Some(w) = self.col_widths.get_mut(col_idx) {
            *w = (*w + delta).clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
            cx.notify();
        }
    }

    fn begin_inline_edit(
        &mut self,
        row_key: GridRowKey,
        col_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(result) = &self.result else {
            return;
        };
        let initial = match row_key {
            GridRowKey::Existing(row_idx) => match self.staged_edits.get(&(row_idx, col_idx)) {
                Some(PendingCellValue::Null) => String::new(),
                Some(PendingCellValue::Text(s)) => s.clone(),
                None => result
                    .rows
                    .get(row_idx)
                    .and_then(|r| r.get(col_idx))
                    .map(|v| match v {
                        serde_json::Value::Null => String::new(),
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default(),
            },
            GridRowKey::Inserted(ins_idx) => self
                .inserted_rows
                .get(ins_idx)
                .and_then(|r| r.get(col_idx))
                .map(|v| match v {
                    PendingCellValue::Null => String::new(),
                    PendingCellValue::Text(s) => s.clone(),
                })
                .unwrap_or_default(),
        };

        self.select_single_cell(row_key, col_idx);
        self.editing_cell = Some((row_key, col_idx));
        self.cell_editor.update(cx, |ed, cx| {
            ed.set_value(initial, cx);
            ed.focus(window, cx);
        });
        cx.notify();
    }

    fn commit_inline_edit(&mut self, new_value: PendingCellValue, cx: &mut Context<Self>) {
        if let Some((row_key, col_idx)) = self.editing_cell.take() {
            self.snapshot_for_undo();
            match row_key {
                GridRowKey::Existing(row_idx) => {
                    self.staged_edits.insert((row_idx, col_idx), new_value);
                    self.recompute_visible_rows();
                }
                GridRowKey::Inserted(ins_idx) => {
                    if let Some(row) = self.inserted_rows.get_mut(ins_idx) {
                        if let Some(slot) = row.get_mut(col_idx) {
                            *slot = new_value;
                        }
                    }
                }
            }
            cx.notify();
        }
    }

    fn open_header_context_menu(
        &mut self,
        col_idx: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let is_frozen = col_idx < self.frozen_cols;
        let items = vec![
            ContextMenuItem::action("col-copy-name", "Copy Column Name").with_icon(DbxIcon::Copy),
            ContextMenuItem::Separator,
            ContextMenuItem::action("col-sort-asc", "Sort Ascending"),
            ContextMenuItem::action("col-sort-desc", "Sort Descending"),
            ContextMenuItem::action("col-sort-clear", "Clear Sort")
                .disabled(self.sort_col.is_none()),
            ContextMenuItem::Separator,
            ContextMenuItem::action("col-widen", "Widen Column (+40px)"),
            ContextMenuItem::action("col-narrow", "Narrow Column (-40px)"),
            ContextMenuItem::action(
                if is_frozen { "col-unfreeze" } else { "col-freeze-to" },
                if is_frozen {
                    "Unfreeze Columns"
                } else {
                    "Freeze Up to This Column"
                },
            ),
            ContextMenuItem::Separator,
            ContextMenuItem::action("col-hide", "Hide Column"),
            ContextMenuItem::action("col-show-all", "Show All Columns")
                .disabled(self.hidden_cols.is_empty()),
        ];
        self.context_menu = Some((
            GridContextTarget::Header(col_idx),
            ContextMenuState { position, items },
        ));
        cx.notify();
    }

    fn open_cell_context_menu(
        &mut self,
        rk: GridRowKey,
        col_idx: usize,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !self.selected_cells.contains(&(rk, col_idx)) {
            self.select_single_cell(rk, col_idx);
        }
        let is_deleted = matches!(rk, GridRowKey::Existing(r) if self.deleted_rows.contains(&r));
        let items = vec![
            ContextMenuItem::action("cell-edit", "Edit Cell")
                .with_shortcut("F2")
                .with_icon(DbxIcon::Edit),
            ContextMenuItem::action("cell-detail", "Inspect Cell Detail Drawer")
                .with_icon(DbxIcon::Code),
            ContextMenuItem::action("cell-null", "Set NULL").with_shortcut("Del"),
            ContextMenuItem::Separator,
            ContextMenuItem::action("cell-copy", "Copy Cell")
                .with_shortcut("⌘C")
                .with_icon(DbxIcon::Copy),
            ContextMenuItem::action("row-copy-json", "Copy Row as JSON"),
            ContextMenuItem::action("row-copy-csv", "Copy Visible as CSV"),
            ContextMenuItem::action("row-copy-sql", "Copy Row as SQL INSERT"),
            ContextMenuItem::Separator,
            ContextMenuItem::action("grid-transpose", "Toggle Transpose View")
                .with_shortcut("Tab"),
            ContextMenuItem::action("row-clone", "Clone Row")
                .with_shortcut("⌘D")
                .with_icon(DbxIcon::Plus),
            ContextMenuItem::action(
                "row-delete",
                if is_deleted { "Restore Row" } else { "Delete Row" },
            )
            .with_icon(DbxIcon::Trash)
            .destructive(),
            ContextMenuItem::Separator,
            ContextMenuItem::action("grid-refresh", "Refresh")
                .with_shortcut("⌘R")
                .with_icon(DbxIcon::Refresh),
        ];
        self.context_menu = Some((
            GridContextTarget::Cell(rk, col_idx),
            ContextMenuState { position, items },
        ));
        cx.notify();
    }

    fn handle_context_action(
        &mut self,
        action_id: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((target, _)) = self.context_menu.take() else {
            return;
        };
        match (target, action_id.as_ref()) {
            (GridContextTarget::Header(col_idx), "col-copy-name") => {
                if let Some(name) = self.result.as_ref().and_then(|r| r.columns.get(col_idx)) {
                    cx.write_to_clipboard(ClipboardItem::new_string(name.clone()));
                    cx.emit(DataGridEvent::Notification(format!("Copied column `{name}`")));
                }
            }
            (GridContextTarget::Header(col_idx), "col-sort-asc") => {
                self.sort_col = Some((col_idx, SortDirection::Asc));
                self.recompute_visible_rows();
            }
            (GridContextTarget::Header(col_idx), "col-sort-desc") => {
                self.sort_col = Some((col_idx, SortDirection::Desc));
                self.recompute_visible_rows();
            }
            (GridContextTarget::Header(_), "col-sort-clear") => {
                self.sort_col = None;
                self.recompute_visible_rows();
            }
            (GridContextTarget::Header(col_idx), "col-widen") => {
                self.adjust_col_width(col_idx, 40.0, cx);
            }
            (GridContextTarget::Header(col_idx), "col-narrow") => {
                self.adjust_col_width(col_idx, -40.0, cx);
            }
            (GridContextTarget::Header(_), "col-unfreeze") => {
                self.frozen_cols = 0;
            }
            (GridContextTarget::Header(col_idx), "col-freeze-to") => {
                self.frozen_cols = (col_idx + 1).min(4);
                self.horizontal_scroll_px = 0.0;
            }
            (GridContextTarget::Header(col_idx), "col-hide") => {
                self.hidden_cols.insert(col_idx);
            }
            (GridContextTarget::Header(_), "col-show-all") => {
                self.hidden_cols.clear();
            }
            (GridContextTarget::Cell(rk, col_idx), "cell-edit") => {
                self.begin_inline_edit(rk, col_idx, window, cx);
            }
            (GridContextTarget::Cell(rk, col_idx), "cell-detail") => {
                self.select_single_cell(rk, col_idx);
                self.show_detail_drawer = true;
            }
            (GridContextTarget::Cell(_, _), "cell-null") => {
                self.set_selected_cells_null(cx);
            }
            (GridContextTarget::Cell(_, _), "cell-copy") => {
                self.copy_selection_to_clipboard(cx);
            }
            (GridContextTarget::Cell(GridRowKey::Existing(r), _), "row-copy-json") => {
                if let Some(res) = &self.result {
                    let cols: Vec<usize> = (0..res.columns.len()).collect();
                    let json = export_rows_formatted(
                        res,
                        &[r],
                        &cols,
                        &self.staged_edits,
                        &self.edit_context,
                        GridCopyFormat::Json,
                    );
                    cx.write_to_clipboard(ClipboardItem::new_string(json));
                    cx.emit(DataGridEvent::Notification("Copied row as JSON".to_string()));
                }
            }
            (GridContextTarget::Cell(_, _), "row-copy-csv") => {
                self.copy_visible_formatted(GridCopyFormat::Csv, cx);
            }
            (GridContextTarget::Cell(GridRowKey::Existing(r), _), "row-copy-sql") => {
                if let Some(res) = &self.result {
                    let cols: Vec<usize> = (0..res.columns.len()).collect();
                    let sql = export_rows_formatted(
                        res,
                        &[r],
                        &cols,
                        &self.staged_edits,
                        &self.edit_context,
                        GridCopyFormat::SqlInsert,
                    );
                    cx.write_to_clipboard(ClipboardItem::new_string(sql));
                    cx.emit(DataGridEvent::Notification("Copied row as SQL INSERT".to_string()));
                }
            }
            (GridContextTarget::Cell(_, _), "grid-transpose") => {
                self.transpose_mode = !self.transpose_mode;
            }
            (GridContextTarget::Cell(_, _), "row-clone") => {
                self.clone_selected_row(cx);
            }
            (GridContextTarget::Cell(_, _), "row-delete") => {
                self.toggle_delete_selected_row(cx);
            }
            (GridContextTarget::Cell(_, _), "grid-refresh") => {
                cx.emit(DataGridEvent::Refresh);
            }
            _ => {}
        }
        cx.notify();
    }

    fn copy_selection_to_clipboard(&self, cx: &mut Context<Self>) {
        let Some(result) = &self.result else {
            return;
        };
        if self.selected_cells.len() <= 1 {
            if let Some((rk, col_idx)) = self.selected_cell {
                let text = match rk {
                    GridRowKey::Existing(r) => result
                        .rows
                        .get(r)
                        .and_then(|row| row.get(col_idx))
                        .map(|v| self.effective_existing_cell_text(r, col_idx, v))
                        .unwrap_or_default(),
                    GridRowKey::Inserted(i) => match self
                        .inserted_rows
                        .get(i)
                        .and_then(|r| r.get(col_idx))
                    {
                        Some(PendingCellValue::Text(s)) => s.clone(),
                        _ => "NULL".to_string(),
                    },
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                cx.emit(DataGridEvent::Notification("Copied cell value".to_string()));
            }
            return;
        }
        let mut rows: Vec<usize> = self
            .selected_cells
            .iter()
            .filter_map(|(rk, _)| match rk {
                GridRowKey::Existing(r) => Some(*r),
                GridRowKey::Inserted(_) => None,
            })
            .collect();
        rows.sort_unstable();
        rows.dedup();
        let mut cols: Vec<usize> = self.selected_cells.iter().map(|(_, c)| *c).collect();
        cols.sort_unstable();
        cols.dedup();
        let out = export_rows_formatted(
            result,
            &rows,
            &cols,
            &self.staged_edits,
            &self.edit_context,
            self.copy_format,
        );
        cx.write_to_clipboard(ClipboardItem::new_string(out));
        cx.emit(DataGridEvent::Notification(format!(
            "Copied {} cells as {}",
            self.selected_cells.len(),
            self.copy_format.label()
        )));
    }

    fn on_grid_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing_cell.is_some() {
            return;
        }
        let ks = &ev.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;
        let shift = ks.modifiers.shift;

        if ks.key == "escape" {
            if self.context_menu.is_some()
                || self.show_column_layout
                || self.show_goto_column
                || self.show_page_size_menu
                || self.show_export_menu
            {
                self.context_menu = None;
                self.show_column_layout = false;
                self.show_goto_column = false;
                self.show_page_size_menu = false;
                self.show_export_menu = false;
                cx.notify();
                return;
            }
        }
        if cmd && ks.key.eq_ignore_ascii_case("z") {
            if shift {
                self.redo_staged(cx);
            } else {
                self.undo_staged(cx);
            }
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("c") {
            self.copy_selection_to_clipboard(cx);
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("n") {
            self.add_new_row(window, cx);
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("d") {
            self.clone_selected_row(cx);
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("r") {
            cx.emit(DataGridEvent::Refresh);
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("f") {
            self.show_quick_filter = true;
            self.filter_input.update(cx, |f, cx| f.focus(window, cx));
            cx.notify();
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("s") {
            if !self.committing && self.total_pending_changes() > 0 {
                if let Ok(stmts) = self.try_generate_dml_statements() {
                    if !stmts.is_empty() {
                        self.set_committing(true, cx);
                        cx.emit(DataGridEvent::CommitDml(stmts));
                    }
                }
            }
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("a") {
            if let Some(res) = &self.result {
                self.selected_cells.clear();
                for &r in self.visible_row_indices.iter().take(500) {
                    for c in 0..res.columns.len() {
                        self.selected_cells.insert((GridRowKey::Existing(r), c));
                    }
                }
                cx.notify();
            }
            return;
        }
        if cmd {
            return;
        }

        let Some(result) = &self.result else {
            return;
        };
        let total_cols = result.columns.len();
        if total_cols == 0 || (self.visible_row_indices.is_empty() && self.inserted_rows.is_empty()) {
            return;
        }

        let current_visual_row = self.selected_cell.and_then(|(rk, _)| match rk {
            GridRowKey::Inserted(i) => Some(i),
            GridRowKey::Existing(orig) => self
                .visible_row_indices
                .iter()
                .position(|&x| x == orig)
                .map(|p| p + self.shown_inserted_count()),
        });
        let total_visual_rows = self.shown_inserted_count() + self.visible_row_indices.len();
        let cur_row = current_visual_row.unwrap_or(0);
        let cur_col = self.selected_cell.map(|(_, c)| c).unwrap_or(0);

        let key_for_visual = |v: usize| -> Option<GridRowKey> {
            if v < self.shown_inserted_count() {
                Some(GridRowKey::Inserted(v))
            } else {
                self.visible_row_indices
                    .get(v - self.shown_inserted_count())
                    .copied()
                    .map(GridRowKey::Existing)
            }
        };

        match ks.key.as_str() {
            "tab" => {
                self.transpose_mode = !self.transpose_mode;
                if let Some((GridRowKey::Existing(r), _)) = self.selected_cell {
                    self.transpose_row_idx = self
                        .visible_row_indices
                        .iter()
                        .position(|&x| x == r)
                        .unwrap_or(0);
                }
                cx.notify();
            }
            "escape" => {
                if self.context_menu.is_some() {
                    self.context_menu = None;
                } else if self.show_detail_drawer {
                    self.show_detail_drawer = false;
                } else {
                    self.selected_cells.clear();
                    if let Some(c) = self.selected_cell {
                        self.selected_cells.insert(c);
                    }
                }
                cx.notify();
            }
            "delete" | "backspace" => {
                if self.selected_cells.len() > 1 {
                    self.set_selected_cells_null(cx);
                } else {
                    self.toggle_delete_selected_row(cx);
                }
            }
            "down" => {
                let next = (cur_row + 1).min(total_visual_rows.saturating_sub(1));
                if let Some(rk) = key_for_visual(next) {
                    self.select_cell_with_modifiers(rk, cur_col, shift, false);
                    self.scroll_handle
                        .scroll_to_item(next, gpui::ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "up" => {
                let prev = cur_row.saturating_sub(1);
                if let Some(rk) = key_for_visual(prev) {
                    self.select_cell_with_modifiers(rk, cur_col, shift, false);
                    self.scroll_handle
                        .scroll_to_item(prev, gpui::ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "right" => {
                let next_c = (cur_col + 1).min(total_cols.saturating_sub(1));
                if let Some(rk) = key_for_visual(cur_row) {
                    self.select_cell_with_modifiers(rk, next_c, shift, false);
                    self.ensure_col_visible(next_c, total_cols);
                    cx.notify();
                }
            }
            "left" => {
                let prev_c = cur_col.saturating_sub(1);
                if let Some(rk) = key_for_visual(cur_row) {
                    self.select_cell_with_modifiers(rk, prev_c, shift, false);
                    self.ensure_col_visible(prev_c, total_cols);
                    cx.notify();
                }
            }
            "pageup" => {
                let prev = cur_row.saturating_sub(20);
                if let Some(rk) = key_for_visual(prev) {
                    self.select_cell_with_modifiers(rk, cur_col, shift, false);
                    self.scroll_handle
                        .scroll_to_item(prev, gpui::ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "pagedown" => {
                let next = (cur_row + 20).min(total_visual_rows.saturating_sub(1));
                if let Some(rk) = key_for_visual(next) {
                    self.select_cell_with_modifiers(rk, cur_col, shift, false);
                    self.scroll_handle
                        .scroll_to_item(next, gpui::ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "home" => {
                if let Some(rk) = key_for_visual(cur_row) {
                    self.select_cell_with_modifiers(rk, 0, shift, false);
                    self.horizontal_scroll_px = 0.0;
                    cx.notify();
                }
            }
            "end" => {
                let last_c = total_cols.saturating_sub(1);
                if let Some(rk) = key_for_visual(cur_row) {
                    self.select_cell_with_modifiers(rk, last_c, shift, false);
                    self.ensure_col_visible(last_c, total_cols);
                    cx.notify();
                }
            }
            "enter" | "f2" => {
                if let Some((rk, c)) = self.selected_cell {
                    self.begin_inline_edit(rk, c, window, cx);
                }
            }
            _ => {}
        }
    }

    fn where_clause_for_existing_row(
        &self,
        result: &QueryResult,
        orig_row: &[serde_json::Value],
    ) -> String {
        let dialect = self.edit_context.dialect.as_str();
        let pk_indices: Vec<usize> = self
            .edit_context
            .primary_keys
            .iter()
            .filter_map(|pk| {
                result
                    .columns
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(pk))
            })
            .collect();

        let key_indices: Vec<usize> = if !pk_indices.is_empty() {
            pk_indices
        } else if let Some(id_pos) = result
            .columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case("id"))
        {
            vec![id_pos]
        } else {
            let non_blob: Vec<usize> = (0..result.columns.len())
                .filter(|&i| {
                    let ty = result
                        .column_types
                        .get(i)
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    !matches!(ty.as_str(), "json" | "bytea" | "blob")
                })
                .take(6)
                .collect();
            if non_blob.is_empty() {
                (0..result.columns.len().min(4)).collect()
            } else {
                non_blob
            }
        };

        key_indices
            .iter()
            .filter_map(|&idx| {
                let col_name = result.columns.get(idx)?;
                let col_type = result.column_types.get(idx).map(String::as_str);
                let val = orig_row.get(idx)?;
                let quoted = quote_ident_for_dialect(col_name, dialect);
                if val.is_null() {
                    Some(format!("{quoted} IS NULL"))
                } else {
                    Some(format!(
                        "{quoted} = {}",
                        format_json_sql_literal(val, col_type, dialect)
                    ))
                }
            })
            .collect::<Vec<_>>()
            .join(" AND ")
    }

    /// Generate dialect-safe `INSERT`, `UPDATE`, and `DELETE` SQL statements for all staged changes.
    pub fn try_generate_dml_statements(&self) -> Result<Vec<String>, String> {
        let Some(result) = &self.result else {
            return Ok(Vec::new());
        };
        if self.total_pending_changes() == 0 {
            return Ok(Vec::new());
        }

        let Some(table) = self
            .edit_context
            .table_name
            .as_deref()
            .filter(|t| !t.trim().is_empty())
        else {
            return Err(
                "Cannot commit: could not infer target table from SQL (query must have a FROM <table> clause)"
                    .to_string(),
            );
        };

        let dialect = self.edit_context.dialect.as_str();
        let table_ident = match self.edit_context.schema.as_deref() {
            Some(schema) if !schema.is_empty() && schema != "main" => {
                format!(
                    "{}.{}",
                    quote_ident_for_dialect(schema, dialect),
                    quote_ident_for_dialect(table, dialect)
                )
            }
            _ => quote_ident_for_dialect(table, dialect),
        };

        let mut statements = Vec::new();

        for ins_row in &self.inserted_rows {
            let mut cols = Vec::new();
            let mut vals = Vec::new();
            for (col_idx, cell) in ins_row.iter().enumerate() {
                let Some(col_name) = result.columns.get(col_idx) else {
                    continue;
                };
                if matches!(cell, PendingCellValue::Null) && col_name.eq_ignore_ascii_case("id") {
                    continue;
                }
                let col_type = result.column_types.get(col_idx).map(String::as_str);
                cols.push(quote_ident_for_dialect(col_name, dialect));
                vals.push(format_pending_sql_literal(cell, None, col_type, dialect));
            }
            if !cols.is_empty() {
                statements.push(format!(
                    "INSERT INTO {} ({}) VALUES ({});",
                    table_ident,
                    cols.join(", "),
                    vals.join(", ")
                ));
            }
        }

        let mut by_row: BTreeMap<usize, Vec<(usize, &PendingCellValue)>> = BTreeMap::new();
        for (&(row_idx, col_idx), val) in &self.staged_edits {
            if !self.deleted_rows.contains(&row_idx) {
                by_row.entry(row_idx).or_default().push((col_idx, val));
            }
        }

        for (row_idx, edits) in by_row {
            let Some(orig_row) = result.rows.get(row_idx) else {
                continue;
            };
            let set_clauses: Vec<String> = edits
                .iter()
                .filter_map(|(col_idx, val)| {
                    let col_name = result.columns.get(*col_idx)?;
                    let col_type = result.column_types.get(*col_idx).map(String::as_str);
                    let orig_val = orig_row.get(*col_idx);
                    let literal = format_pending_sql_literal(val, orig_val, col_type, dialect);
                    Some(format!(
                        "{} = {}",
                        quote_ident_for_dialect(col_name, dialect),
                        literal
                    ))
                })
                .collect();
            if set_clauses.is_empty() {
                continue;
            }
            let where_sql = self.where_clause_for_existing_row(result, orig_row);
            statements.push(format!(
                "UPDATE {} SET {} WHERE {};",
                table_ident,
                set_clauses.join(", "),
                where_sql
            ));
        }

        let mut sorted_deletes: Vec<usize> = self.deleted_rows.iter().copied().collect();
        sorted_deletes.sort_unstable();
        for row_idx in sorted_deletes {
            let Some(orig_row) = result.rows.get(row_idx) else {
                continue;
            };
            let where_sql = self.where_clause_for_existing_row(result, orig_row);
            statements.push(format!("DELETE FROM {} WHERE {};", table_ident, where_sql));
        }

        Ok(statements)
    }

    pub fn generate_dml_statements(&self) -> Vec<String> {
        self.try_generate_dml_statements().unwrap_or_default()
    }

    fn active_col_indices(&self, total_cols: usize) -> Vec<usize> {
        (0..total_cols)
            .filter(|c| !self.hidden_cols.contains(c))
            .collect()
    }

    fn export_to_file(&self, format: GridCopyFormat, cx: &mut Context<Self>) {
        let Some(res) = &self.result else {
            return;
        };
        let cols = self.active_col_indices(res.columns.len());
        let content = export_rows_formatted(
            res,
            &self.visible_row_indices,
            &cols,
            &self.staged_edits,
            &self.edit_context,
            format,
        );
        let default_dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|h| h.join("Downloads"))
            .unwrap_or_else(|| PathBuf::from("."));
        let base = self
            .edit_context
            .table_name
            .as_deref()
            .unwrap_or("query_result");
        let suggested = format!("{base}.{}", format.ext());
        let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                match std::fs::write(&path, content) {
                    Ok(()) => {
                        let _ = this.update(cx, |grid, cx| {
                            grid.dml_feedback = Some((
                                true,
                                SharedString::from(format!("Exported to {}", path.display())),
                            ));
                            cx.emit(DataGridEvent::Notification(format!(
                                "Exported to {}",
                                path.display()
                            )));
                            cx.notify();
                        });
                    }
                    Err(err) => {
                        let _ = this.update(cx, |grid, cx| {
                            grid.dml_feedback = Some((
                                false,
                                SharedString::from(format!("Export failed: {err}")),
                            ));
                            cx.notify();
                        });
                    }
                }
            }
        })
        .detach();
    }

    fn copy_visible_formatted(&self, format: GridCopyFormat, cx: &mut Context<Self>) {
        let Some(res) = &self.result else {
            return;
        };
        let cols = self.active_col_indices(res.columns.len());
        let text = export_rows_formatted(
            res,
            &self.visible_row_indices,
            &cols,
            &self.staged_edits,
            &self.edit_context,
            format,
        );
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(DataGridEvent::Notification(format!(
            "Copied {} rows as {}",
            self.visible_row_indices.len(),
            format.label()
        )));
    }

    fn split_column_indices(&self, total_cols: usize) -> (Vec<usize>, Vec<usize>) {
        let active = self.active_col_indices(total_cols);
        let frozen_count = self.frozen_cols.min(active.len());
        let frozen = active[..frozen_count].to_vec();
        let scrollable = active[frozen_count..].to_vec();
        (frozen, scrollable)
    }

    pub fn jump_to_column_by_name(&mut self, col_name: &str, cx: &mut Context<Self>) {
        if let Some(idx) = self
            .result
            .as_ref()
            .and_then(|r| r.columns.iter().position(|c| c.eq_ignore_ascii_case(col_name)))
        {
            self.jump_to_column(idx, cx);
        }
    }

    fn ensure_col_visible(&mut self, col_idx: usize, total_cols: usize) {
        let (_frozen, scrollable) = self.split_column_indices(total_cols);
        let mut x = 0.0f32;
        for &c in &scrollable {
            let w = self.col_widths.get(c).copied().unwrap_or(DEFAULT_COL_WIDTH);
            if c == col_idx {
                let vw = self.last_scroll_viewport_w.max(240.0);
                if x < self.horizontal_scroll_px {
                    self.horizontal_scroll_px = x;
                } else if x + w > self.horizontal_scroll_px + vw {
                    self.horizontal_scroll_px = (x + w - vw).max(0.0);
                }
                break;
            }
            x += w;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dml_literals_per_dialect_safely() {
        assert_eq!(
            format_pending_sql_literal(
                &PendingCellValue::Text("O'Reilly".to_string()),
                Some(&serde_json::json!("old")),
                Some("text"),
                "postgres"
            ),
            "'O''Reilly'"
        );
        assert_eq!(
            format_pending_sql_literal(
                &PendingCellValue::Text("{\"ok\":true}".to_string()),
                Some(&serde_json::json!({"ok": false})),
                Some("jsonb"),
                "postgres"
            ),
            "'{\"ok\":true}'::jsonb"
        );
        assert_eq!(
            format_pending_sql_literal(
                &PendingCellValue::Text("{\"ok\":true}".to_string()),
                Some(&serde_json::json!({"ok": false})),
                Some("json"),
                "mysql"
            ),
            "'{\"ok\":true}'"
        );
    }
}

impl Render for DataGridView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let viewport = window.viewport_size();
        let win_w = f32::from(viewport.width);
        let win_h = f32::from(viewport.height);

        if self.loading {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .bg(theme.bg_surface)
                .child(
                    h_flex()
                        .gap(px(8.0))
                        .child(icon(DbxIcon::Refresh, 14.0, theme.text_muted))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Loading..."),
                        ),
                )
                .child(
                    h_flex()
                        .id("grid-stop-query")
                        .px(px(12.0))
                        .py(px(5.0))
                        .gap(px(6.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_surface)
                        .border_1()
                        .border_color(theme.danger)
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.danger)
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.danger_bg))
                        .on_click(cx.listener(|_this, _ev, _w, cx| {
                            cx.emit(DataGridEvent::CancelQuery);
                        }))
                        .child(div().size(px(8.0)).rounded(px(2.0)).bg(theme.danger))
                        .child("Stop Query"),
                )
                .into_any_element();
        }

        if self.needs_reload && self.result.is_none() {
            // ContentArea.vue `grid.dataUnavailable` empty state.
            let muted = theme.v1.muted_foreground;
            let kbd = |k: &'static str| {
                div()
                    .min_w(px(20.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(theme.r_sm())
                    .border_1()
                    .border_color(dbx_gpui_ui::with_alpha(theme.v1.border, 0.6))
                    .bg(dbx_gpui_ui::with_alpha(theme.v1.muted, 0.5))
                    .font_family("Menlo")
                    .text_size(px(12.0))
                    .line_height(px(12.0))
                    .text_color(muted)
                    .flex()
                    .justify_center()
                    .child(k)
            };
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .bg(theme.v1.background)
                .text_size(px(14.0))
                .text_color(muted)
                .child(div().opacity(0.6).child(dbx_gpui_ui::lucide("inbox", 32.0, muted)))
                .child("Table data needs to be reloaded.")
                .child(
                    h_flex()
                        .gap(px(4.0))
                        .text_size(px(12.0))
                        .text_color(dbx_gpui_ui::with_alpha(muted, 0.7))
                        .child("Press ")
                        .child(kbd("\u{2318}"))
                        .child(kbd("R"))
                        .child(" or click Refresh below to reload.")
                        .child(dbx_gpui_ui::lucide("circle-question-mark", 14.0, dbx_gpui_ui::with_alpha(muted, 0.7))),
                )
                .child(
                    h_flex()
                        .id("grid-reload-unavailable")
                        .h(px(28.0))
                        .px(px(10.0))
                        .gap(px(6.0))
                        .rounded(theme.r_md())
                        .border_1()
                        .border_color(theme.v1.border)
                        .bg(theme.v1.background)
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.v1.foreground)
                        .hover(move |s| s.bg(theme.v1.accent))
                        .on_click(cx.listener(|this, _ev, _w, cx| {
                            this.needs_reload = false;
                            cx.emit(DataGridEvent::Refresh);
                        }))
                        .child(dbx_gpui_ui::lucide("refresh-ccw", 14.0, theme.v1.foreground))
                        .child("Refresh"),
                )
                .into_any_element();
        }

        if let Some(error) = &self.error {
            return v_flex()
                .size_full()
                .p(px(14.0))
                .bg(theme.bg_surface)
                .child(
                    v_flex()
                        .p(px(12.0))
                        .rounded(theme.r_md())
                        .bg(theme.danger_bg)
                        .border_1()
                        .border_color(theme.danger)
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.danger)
                                .child("SQL Execution Error"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_primary)
                                .child(error.clone()),
                        ),
                )
                .into_any_element();
        }

        let Some(result) = self.result.clone() else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .bg(theme.bg_surface)
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child("No query result yet"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Press Cmd+Enter (selection / statement at cursor) or Alt+X (run all)"),
                )
                .into_any_element();
        };

        let total_cols = result.columns.len();
        let active_col_count = self.active_col_indices(total_cols).len();
        let (frozen_col_indices, scroll_col_indices) = self.split_column_indices(total_cols);
        let visible_existing_count = self.visible_row_indices.len();
        let inserted_count = self.shown_inserted_count();
        let total_visual_rows = inserted_count + visible_existing_count;
        let total_row_count = result.rows.len();
        let pending_count = self.total_pending_changes();
        // V1 `context === 'table-data'`: a table tab, as opposed to a query result
        // (which carries the workspace's external result toolbar) even when that result
        // was inferred to come from one table for editing.
        let is_table_scoped = !self.external_toolbar
            && self.edit_context.table_name.as_deref().is_some_and(|t| !t.trim().is_empty());
        // Paged results number rows from the page offset (V1 `pageOffset + index + 1`).
        let row_number_base = if is_table_scoped || self.query_page_base_sql.is_some() {
            self.server_page_offset
        } else {
            0
        };

        let frozen_total_w: f32 = ROW_NUM_COL_WIDTH
            + frozen_col_indices
                .iter()
                .map(|&c| self.col_widths.get(c).copied().unwrap_or(DEFAULT_COL_WIDTH))
                .sum::<f32>();
        let scrollable_total_w: f32 = scroll_col_indices
            .iter()
            .map(|&c| self.col_widths.get(c).copied().unwrap_or(DEFAULT_COL_WIDTH))
            .sum::<f32>();
        let est_viewport_w = (win_w
            - 270.0
            - frozen_total_w
            - if self.show_detail_drawer { 320.0 } else { 0.0 })
        .max(240.0);
        self.last_scroll_viewport_w = est_viewport_w;
        let max_scroll_x = (scrollable_total_w - est_viewport_w).max(0.0);
        self.horizontal_scroll_px = self.horizontal_scroll_px.clamp(0.0, max_scroll_x);
        let scroll_x = self.horizontal_scroll_px;

        let ghost_action = |id: &'static str, ic: DbxIcon, label: &'static str, tint: gpui::Rgba, muted: bool| {
            h_flex()
                .id(id)
                .h(px(24.0))
                .px(px(6.0))
                .gap(px(4.0))
                .rounded(theme.r_sm())
                .cursor_pointer()
                .hover(move |s| s.bg(theme.bg_hover))
                .text_xs()
                .font_weight(gpui::FontWeight::NORMAL)
                .text_color(if muted {
                    theme.text_muted
                } else {
                    theme.text_secondary
                })
                .whitespace_nowrap()
                .child(icon(ic, 12.0, if muted { theme.text_muted } else { tint }))
                .child(label)
        };

        let has_selected_row = self.selected_cell.is_some();
        let selected_is_deleted = matches!(
            self.selected_cell,
            Some((GridRowKey::Existing(idx), _)) if self.deleted_rows.contains(&idx)
        );

        let v1_table_toolbar = is_table_scoped.then(|| self.render_v1_table_topbar(pending_count, has_selected_row, selected_is_deleted, cx));

        // 1. Unified Compact V1 Filter & Action Bar (single crisp 34px row matching DataGridQueryControls + DataGridToolbar)
        let grid_toolbar = h_flex()
            .h(px(34.0))
            .w_full()
            .px(px(8.0))
            .gap(px(6.0))
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border)
            .when(is_table_scoped, |el| {
                el.child(
                    h_flex()
                        .flex_1()
                        .min_w(px(220.0))
                        .gap(px(6.0))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w(px(120.0))
                                .gap(px(4.0))
                                .child(icon(DbxIcon::Sliders, 11.0, theme.text_muted))
                                .child(div().flex_1().min_w(px(0.0)).child(self.where_input.clone())),
                        )
                        .child(
                            h_flex()
                                .w(px(190.0))
                                .gap(px(4.0))
                                .child(icon(DbxIcon::ArrowLeftRight, 11.0, theme.text_muted))
                                .child(div().flex_1().min_w(px(0.0)).child(self.order_by_input.clone())),
                        ),
                )
            })
            .when(!is_table_scoped, |el| {
                el.child(
                    h_flex()
                        .w(px(220.0))
                        .gap(px(4.0))
                        .child(icon(DbxIcon::Search, 12.0, theme.text_muted))
                        .child(div().flex_1().child(self.filter_input.clone())),
                )
                .child(div().flex_1())
                .child(
                    toolbar_button("grid-columns-btn", format!("Columns ({}/{})", active_col_count, total_cols), &theme)
                        .when(self.show_column_layout, |el| el.bg(theme.bg_selected))
                        .on_click(cx.listener(|this, _ev, _w, cx| {
                            this.toggle_column_layout(cx);
                        })),
                )
                .child(
                    toolbar_button("grid-detail-btn", "Detail", &theme)
                        .when(self.show_detail_drawer, |el| el.bg(theme.bg_selected))
                        .on_click(cx.listener(|this, _ev, _w, cx| {
                            this.toggle_detail_drawer(cx);
                        })),
                )
            })
            .child(
                ghost_action("grid-refresh", DbxIcon::Refresh, "Refresh", theme.text_secondary, false)
                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                        if is_table_scoped {
                            this.emit_server_query(cx);
                        } else {
                            cx.emit(DataGridEvent::Refresh);
                        }
                    })),
            )
            .child(
                ghost_action("grid-add-row", DbxIcon::Plus, "Add Row", theme.text_secondary, false)
                    .on_click(cx.listener(|this, _ev, window, cx| this.add_new_row(window, cx))),
            )
            .child(
                ghost_action(
                    "grid-delete-row",
                    DbxIcon::Trash,
                    if selected_is_deleted { "Restore" } else { "Delete Row" },
                    if has_selected_row { theme.danger } else { theme.text_muted },
                    !has_selected_row,
                )
                .on_click(cx.listener(|this, _ev, _w, cx| {
                    if this.selected_cell.is_some() {
                        this.toggle_delete_selected_row(cx);
                    }
                })),
            )
            .when(pending_count > 0 || self.show_dml_preview, |el| {
                el.child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
                    .child(
                        toolbar_button("grid-dml-preview", "SQL", &theme)
                            .when(self.show_dml_preview, |el| el.bg(theme.bg_selected))
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.show_dml_preview = !this.show_dml_preview;
                                cx.notify();
                            })),
                    )
                    .child(
                        h_flex()
                            .id("grid-commit-dml")
                            .h(px(24.0))
                            .px(px(8.0))
                            .gap(px(4.0))
                            .rounded(theme.r_sm())
                            .cursor_pointer()
                            .bg(theme.accent)
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(0xffffff))
                            .whitespace_nowrap()
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                if this.committing || this.total_pending_changes() == 0 {
                                    return;
                                }
                                match this.try_generate_dml_statements() {
                                    Ok(stmts) if !stmts.is_empty() => {
                                        this.set_committing(true, cx);
                                        cx.emit(DataGridEvent::CommitDml(stmts));
                                    }
                                    Ok(_) => this.set_dml_error("No DML statements generated", cx),
                                    Err(err) => this.set_dml_error(err, cx),
                                }
                            }))
                            .child(icon(DbxIcon::Save, 11.0, gpui::rgb(0xffffff)))
                            .child(if self.committing {
                                "Saving...".to_string()
                            } else {
                                format!("Save ({pending_count})")
                            }),
                    )
                    .child(
                        ghost_action(
                            "grid-revert-edits",
                            DbxIcon::Undo,
                            "Rollback",
                            theme.text_secondary,
                            false,
                        )
                        .on_click(cx.listener(|this, _ev, _w, cx| {
                            if this.total_pending_changes() > 0 {
                                this.clear_staged_edits(cx);
                            }
                        })),
                    )
            })
            .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            .child(
                div()
                    .id("grid-transpose-btn")
                    .px(px(6.0))
                    .py(px(3.0))
                    .rounded(theme.r_sm())
                    .cursor_pointer()
                    .when(self.transpose_mode, |el| el.bg(theme.bg_selected))
                    .hover(move |s| s.bg(theme.bg_hover))
                    .text_xs()
                    .text_color(if self.transpose_mode { theme.accent } else { theme.text_secondary })
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.transpose_mode = !this.transpose_mode;
                        cx.notify();
                    }))
                    .child(if self.transpose_mode { "Grid" } else { "Transpose" }),
            )
            .when(is_table_scoped, |el| {
                el.child(
                    div()
                        .id("grid-toggle-quick-filter")
                        .p(px(4.0))
                        .rounded(theme.r_sm())
                        .cursor_pointer()
                        .when(self.show_quick_filter, |el| el.bg(theme.bg_selected))
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(|this, _ev, window, cx| {
                            this.toggle_quick_filter(window, cx);
                        }))
                        .child(icon(
                            DbxIcon::Search,
                            12.0,
                            if self.show_quick_filter {
                                theme.accent
                            } else {
                                theme.text_muted
                            },
                        )),
                )
            });

        // 1b. Optional collapsible Local Quick Filter bar (⌘F or Search icon on table tabs)
        let server_query_bar = if is_table_scoped && self.show_quick_filter {
            Some(
                h_flex()
                    .h(px(30.0))
                    .px(px(10.0))
                    .gap(px(8.0))
                    .bg(theme.bg_header)
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(icon(DbxIcon::Search, 12.0, theme.text_muted))
                    .child(div().w(px(280.0)).child(self.filter_input.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(format!("{visible_existing_count} / {total_row_count} matching")),
                    )
                    .child(div().flex_1())
                    .child(
                        toolbar_button("grid-close-quick-filter", "✕", &theme).on_click(cx.listener(
                            |this, _ev, window, cx| {
                                this.toggle_quick_filter(window, cx);
                            },
                        )),
                    ),
            )
        } else {
            None
        };

        if result.columns.is_empty() {
            return v_flex()
                .size_full()
                .bg(theme.bg_surface)
                .child(grid_toolbar)
                .children(server_query_bar)
                .child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.success)
                                .child(format!(
                                    "Statement succeeded ({} affected rows in {} ms)",
                                    result.affected_rows, result.execution_time_ms
                                )),
                        ),
                )
                .into_any_element();
        }

        // 2. Inline DML Feedback Banner
        let dml_feedback_banner = self.dml_feedback.clone().map(|(ok, msg)| {
            h_flex()
                .px(px(10.0))
                .py(px(6.0))
                .gap(px(8.0))
                .bg(if ok { theme.success_bg } else { theme.danger_bg })
                .border_b_1()
                .border_color(if ok { theme.success } else { theme.danger })
                .child(icon(
                    if ok { DbxIcon::Check } else { DbxIcon::X },
                    13.0,
                    if ok { theme.success } else { theme.danger },
                ))
                .child(
                    div()
                        .flex_1()
                        .text_xs()
                        .text_color(if ok { theme.success } else { theme.danger })
                        .child(msg),
                )
                .child(
                    div()
                        .id("grid-dml-feedback-dismiss")
                        .px(px(4.0))
                        .text_xs()
                        .text_color(theme.text_muted)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _ev, _w, cx| {
                            this.dml_feedback = None;
                            cx.notify();
                        }))
                        .child("✕"),
                )
        });

        // 3. Column Layout Popover
        let col_layout_popover = if self.show_column_layout {
            Some(
                v_flex()
                    .id("grid-col-layout-popover")
                    .absolute()
                    .top(px(40.0))
                    .right(px(120.0))
                    .w(px(260.0))
                    .max_h(px(360.0))
                    .overflow_y_scroll()
                    .p(px(8.0))
                    .gap(px(4.0))
                    .rounded(theme.r_md())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .justify_between()
                            .pb(px(4.0))
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Column Layout"),
                            )
                            .child(toolbar_button("grid-col-show-all-btn", "Show All", &theme).on_click(
                                cx.listener(|this, _ev, _w, cx| {
                                    this.hidden_cols.clear();
                                    cx.notify();
                                }),
                            )),
                    )
                    .children(result.columns.iter().enumerate().map(|(c_idx, name)| {
                        let visible = !self.hidden_cols.contains(&c_idx);
                        h_flex()
                            .id(("col-vis", c_idx))
                            .px(px(6.0))
                            .py(px(4.0))
                            .gap(px(6.0))
                            .rounded(theme.r_sm())
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(move |this, _ev, _w, cx| {
                                if !this.hidden_cols.remove(&c_idx) {
                                    this.hidden_cols.insert(c_idx);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if visible { theme.accent } else { theme.text_muted })
                                    .child(if visible { "☑" } else { "☐" }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(name.clone()),
                            )
                            .child(
                                toolbar_button(("col-w-minus", c_idx), "-", &theme).on_click(
                                    cx.listener(move |this, _ev, _w, cx| {
                                        this.adjust_col_width(c_idx, -32.0, cx);
                                    }),
                                ),
                            )
                            .child(
                                toolbar_button(("col-w-plus", c_idx), "+", &theme).on_click(
                                    cx.listener(move |this, _ev, _w, cx| {
                                        this.adjust_col_width(c_idx, 32.0, cx);
                                    }),
                                ),
                            )
                    })),
            )
        } else {
            None
        };

        // 3b. Go to Column Popover (matches V1 `Go to Column`)
        let goto_column_popover = if self.show_goto_column {
            Some(
                v_flex()
                    .id("grid-goto-col-popover")
                    .absolute()
                    .top(px(6.0))
                    .right(px(140.0))
                    .w(px(240.0))
                    .max_h(px(340.0))
                    .overflow_y_scroll()
                    .p(px(6.0))
                    .gap(px(2.0))
                    .rounded(theme.r_md())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(4.0))
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("Go to Column"),
                    )
                    .children(result.columns.iter().enumerate().map(|(c_idx, name)| {
                        let c_type = result.column_types.get(c_idx).cloned().unwrap_or_default();
                        h_flex()
                            .id(("goto-col-row", c_idx))
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(6.0))
                            .rounded(theme.r_sm())
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(move |this, _ev, _w, cx| {
                                this.jump_to_column(c_idx, cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(name.clone()),
                            )
                            .when(!c_type.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(theme.text_muted)
                                        .child(c_type),
                                )
                            })
                    })),
            )
        } else {
            None
        };

        // 4. Multi-Format Export & Copy Popover
        let export_popover = if self.show_export_menu {
            Some(
                v_flex()
                    .id("grid-export-popover")
                    .absolute()
                    .bottom(px(34.0))
                    .right(px(10.0))
                    .w(px(270.0))
                    .p(px(8.0))
                    .gap(px(4.0))
                    .rounded(theme.r_md())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .pb(px(4.0))
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Copy / Export Format"),
                    )
                    .children(GridCopyFormat::ALL.iter().copied().enumerate().map(|(i, fmt)| {
                        let is_default = self.copy_format == fmt;
                        h_flex()
                            .id(("grid-fmt-row", i))
                            .px(px(6.0))
                            .py(px(3.0))
                            .gap(px(6.0))
                            .rounded(theme.r_sm())
                            .bg(if is_default { theme.bg_selected } else { theme.bg_popover })
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(fmt.label()),
                            )
                            .child(
                                toolbar_button(("grid-fmt-copy", i), "Copy", &theme).on_click(
                                    cx.listener(move |this, _ev, _w, cx| {
                                        this.copy_format = fmt;
                                        this.copy_visible_formatted(fmt, cx);
                                        this.show_export_menu = false;
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                toolbar_button(("grid-fmt-save", i), "File", &theme).on_click(
                                    cx.listener(move |this, _ev, _w, cx| {
                                        this.copy_format = fmt;
                                        this.export_to_file(fmt, cx);
                                        this.show_export_menu = false;
                                        cx.notify();
                                    }),
                                ),
                            )
                    })),
            )
        } else {
            None
        };

        // 5. Floating Cell Editor Popover
        let floating_cell_editor = self.editing_cell.and_then(|(rk, c)| {
            let col_name = result.columns.get(c)?.clone();
            let col_type = result.column_types.get(c).cloned().unwrap_or_default();
            let row_label = match rk {
                GridRowKey::Existing(r) => format!("Row {}", r + 1),
                GridRowKey::Inserted(i) => format!("New Row {}", i + 1),
            };
            Some(
                v_flex()
                    .id("grid-floating-cell-editor")
                    .absolute()
                    .left(px(80.0))
                    .top(px(84.0))
                    .w(px(460.0))
                    .p(px(10.0))
                    .gap(px(8.0))
                    .rounded(theme.r_lg())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_ev, _w, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_primary)
                                            .child(col_name),
                                    )
                                    .when(!col_type.is_empty(), |el| el.child(badge(col_type, &theme)))
                                    .child(div().text_xs().text_color(theme.text_muted).child(row_label)),
                            )
                            .child(
                                toolbar_button("cell-edit-x", "✕", &theme).on_click(cx.listener(
                                    |this, _ev, _w, cx| {
                                        this.editing_cell = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(self.cell_editor.clone())
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                toolbar_button("cell-edit-null", "Set NULL", &theme).on_click(
                                    cx.listener(|this, _ev, _w, cx| {
                                        this.commit_inline_edit(PendingCellValue::Null, cx);
                                    }),
                                ),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(
                                        toolbar_button("cell-edit-cancel", "Cancel (Esc)", &theme)
                                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                                this.editing_cell = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        primary_button("cell-edit-apply", "Save (↵)", &theme)
                                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                                let text =
                                                    this.cell_editor.read(cx).value().to_string();
                                                this.commit_inline_edit(
                                                    PendingCellValue::Text(text),
                                                    cx,
                                                );
                                            })),
                                    ),
                            ),
                    ),
            )
        });

        // 6. Main Surface: either Transpose View or 2D Virtualized Grid
        let main_surface = if self.transpose_mode {
            let safe_idx = self
                .transpose_row_idx
                .min(self.visible_row_indices.len().saturating_sub(1));
            let orig_row_idx = self.visible_row_indices.get(safe_idx).copied();
            let mut transpose_body = v_flex()
                .id("grid-transpose-body")
                .flex_1()
                .overflow_y_scroll()
                .bg(theme.bg_surface);

            if let Some(orig_r) = orig_row_idx {
                if let Some(row) = result.rows.get(orig_r) {
                    for (c_idx, col_name) in result.columns.iter().enumerate() {
                        if self.hidden_cols.contains(&c_idx) {
                            continue;
                        }
                        let col_type = result
                            .column_types
                            .get(c_idx)
                            .cloned()
                            .unwrap_or_default();
                        let val_text = row
                            .get(c_idx)
                            .map(|v| self.effective_existing_cell_text(orig_r, c_idx, v))
                            .unwrap_or_else(|| "NULL".to_string());
                        let rk = GridRowKey::Existing(orig_r);
                        transpose_body = transpose_body.child(
                            h_flex()
                                .id(("transpose-field", c_idx))
                                .px(px(12.0))
                                .py(px(6.0))
                                .gap(px(12.0))
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .hover(move |s| s.bg(theme.bg_hover))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, window, cx| {
                                    if ev.click_count() >= 2 {
                                        this.begin_inline_edit(rk, c_idx, window, cx);
                                    } else {
                                        this.select_single_cell(rk, c_idx);
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    div()
                                        .w(px(180.0))
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(col_name.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .truncate()
                                        .child(col_type),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(if val_text == "NULL" {
                                            theme.text_null
                                        } else {
                                            theme.text_primary
                                        })
                                        .child(val_text),
                                ),
                        );
                    }
                }
            }

            v_flex()
                .flex_1()
                .h_full()
                .min_h(px(0.0))
                .child(
                    h_flex()
                        .h(px(30.0))
                        .px(px(10.0))
                        .gap(px(8.0))
                        .bg(theme.bg_header)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(badge(
                            format!(
                                "Transpose Record {} / {}",
                                safe_idx + 1,
                                self.visible_row_indices.len().max(1)
                            ),
                            &theme,
                        ))
                        .child(toolbar_button("transpose-prev", "◀ Prev", &theme).on_click(
                            cx.listener(|this, _ev, _w, cx| {
                                this.transpose_row_idx = this.transpose_row_idx.saturating_sub(1);
                                cx.notify();
                            }),
                        ))
                        .child(toolbar_button("transpose-next", "Next ▶", &theme).on_click(
                            cx.listener(move |this, _ev, _w, cx| {
                                let max_r = this.visible_row_indices.len().saturating_sub(1);
                                this.transpose_row_idx = (this.transpose_row_idx + 1).min(max_r);
                                cx.notify();
                            }),
                        )),
                )
                .child(transpose_body)
                .into_any_element()
        } else {
            // Helper to render a single crisp V1 column header cell with right-edge drag resize handle
            let render_header_cell = |col_idx: usize, is_frozen: bool, cx: &mut Context<Self>| {
                let col_w = self.col_widths.get(col_idx).copied().unwrap_or(DEFAULT_COL_WIDTH);
                let col_name = result.columns[col_idx].clone();
                let col_type = self.header_type_label(&result, col_idx);
                let sort_active = matches!(&self.sort_col, Some((c, _)) if *c == col_idx);
                let sort_icon = match &self.sort_col {
                    Some((c, SortDirection::Asc)) if *c == col_idx => "arrow-up",
                    Some((c, SortDirection::Desc)) if *c == col_idx => "arrow-down",
                    _ => "arrow-up-down",
                };
                let index_kind = self.column_index_kind(&col_name);
                let v1 = theme.v1;
                let type_color = theme.grid_types.color_for_sql_type(&col_type).unwrap_or(v1.muted_foreground);
                let (hdr_bg, hdr_hover) = header_cell_colors(&theme);

                // `DataGridColumnHeader`: `px-2 py-1.5 border-r`, name (`leading-4`) over a
                // `text-[10px] leading-3` type line, then the sort / filter actions.
                h_flex()
                    .id(("grid-col-hdr", col_idx))
                    .relative()
                    .w(px(col_w))
                    .h_full()
                    .flex_shrink_0()
                    .px(px(8.0))
                    .gap(px(4.0))
                    .overflow_hidden()
                    .bg(hdr_bg)
                    .hover(move |s| s.bg(hdr_hover))
                    .border_r_1()
                    .border_color(if is_frozen { theme.border_focus } else { v1.border })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                            cx.stop_propagation();
                            this.open_header_context_menu(col_idx, ev.position, cx);
                        }),
                    )
                    // `KeyRound` / `Hash` `h-3 w-3`, `columnIndexColorClass`.
                    .when_some(index_kind, |el, kind| {
                        let (icon_name, color) = match kind {
                            ColumnIndexKind::Primary => ("key-round", gpui::rgb(0xf97316)),
                            ColumnIndexKind::Unique => ("hash", gpui::rgb(0xef4444)),
                            ColumnIndexKind::Index => ("hash", gpui::rgb(0x22c55e)),
                        };
                        el.child(dbx_gpui_ui::lucide(icon_name, 12.0, color))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .justify_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .line_height(px(16.0))
                                    .truncate()
                                    .child(col_name),
                            )
                            .when(!col_type.is_empty(), |el| {
                                el.child(
                                    div()
                                        .h(px(12.0))
                                        .text_size(px(10.0))
                                        .line_height(px(12.0))
                                        .font_weight(gpui::FontWeight::NORMAL)
                                        .text_color(type_color)
                                        .truncate()
                                        .child(col_type),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id(("grid-col-sort", col_idx))
                            .size(px(16.0))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .rounded(theme.r_sm())
                            .cursor_pointer()
                            .when(sort_active, |el| el.bg(v1.primary))
                            .when(!sort_active, |el| el.opacity(0.8).hover(move |s| s.bg(v1.accent)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _ev, _w, cx| {
                                this.toggle_sort(col_idx, cx);
                            }))
                            .child(dbx_gpui_ui::lucide(
                                sort_icon,
                                12.0,
                                if sort_active { v1.primary_foreground } else { v1.muted_foreground },
                            )),
                    )
                    .child(
                        div()
                            .id(("grid-col-menu", col_idx))
                            .size(px(16.0))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .rounded(theme.r_sm())
                            .cursor_pointer()
                            .opacity(0.8)
                            .hover(move |s| s.bg(v1.accent))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                                    cx.stop_propagation();
                                    this.open_header_context_menu(col_idx, ev.position, cx);
                                }),
                            )
                            .child(dbx_gpui_ui::lucide("chevron-down", 12.0, v1.muted_foreground)),
                    )
                    // Column drag-resize handle on right border
                    .child(
                        div()
                            .id(("grid-col-resize", col_idx))
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .w(px(5.0))
                            .cursor_col_resize()
                            .hover(move |s| s.bg(theme.accent))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                                    cx.stop_propagation();
                                    let start_w = this
                                        .col_widths
                                        .get(col_idx)
                                        .copied()
                                        .unwrap_or(DEFAULT_COL_WIDTH);
                                    this.resizing_col =
                                        Some((col_idx, f32::from(ev.position.x), start_w));
                                    cx.notify();
                                }),
                            ),
                    )
            };

            // Header row: Pinned (# + frozen cols) | Scrollable columns viewport
            let (hdr_bg, hdr_hover) = header_cell_colors(&theme);
            let mut header_pinned = h_flex()
                .h_full()
                .flex_shrink_0()
                .child(
                    div()
                        .id("grid-hdr-select-all")
                        .w(px(ROW_NUM_COL_WIDTH))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .bg(hdr_bg)
                        .hover(move |s| s.bg(hdr_hover))
                        .border_r_1()
                        .border_color(theme.v1.border)
                        .text_color(theme.v1.muted_foreground)
                        .child("#"),
                );
            for &col_idx in &frozen_col_indices {
                header_pinned = header_pinned.child(render_header_cell(col_idx, true, cx));
            }

            let mut header_scrollable = h_flex().h_full().ml(px(-scroll_x));
            for &col_idx in &scroll_col_indices {
                header_scrollable = header_scrollable.child(render_header_cell(col_idx, false, cx));
            }

            let header_row = h_flex()
                .h(px(HEADER_HEIGHT + 1.0))
                .w_full()
                .flex_shrink_0()
                .bg(theme.v1.background)
                .border_b_1()
                .border_color(theme.v1.border)
                .font_family(TABLE_FONT)
                .text_size(px(TABLE_FONT_SIZE))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.v1.foreground)
                .child(header_pinned)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .overflow_hidden()
                        .child(header_scrollable),
                );

            let list_result = result.clone();
            let list_indices = self.visible_row_indices.clone();
            let list_inserted = if self.shown_inserted_count() > 0 { self.inserted_rows.clone() } else { Vec::new() };
            let list_deleted = self.deleted_rows.clone();
            let list_frozen = frozen_col_indices.clone();
            let list_scrollable = scroll_col_indices.clone();
            let list_widths = self.col_widths.clone();
            let list_staged = self.staged_edits.clone();
            let selected_cell = self.selected_cell;
            let selected_cells = self.selected_cells.clone();
            let colorize = self.colorize_types;
            let grid_entity = cx.entity().downgrade();

            let rows_list = uniform_list(
                "dbx-data-grid-rows",
                total_visual_rows,
                move |range, _window, _cx| {
                    range
                        .map(|vis_idx| {
                            if vis_idx < list_inserted.len() {
                                let ins_idx = vis_idx;
                                let ins_row = &list_inserted[ins_idx];
                                let build_ins_cell = |col_idx: usize, is_frozen: bool| {
                                    let col_w = list_widths
                                        .get(col_idx)
                                        .copied()
                                        .unwrap_or(DEFAULT_COL_WIDTH);
                                    let (text, is_null) = match ins_row.get(col_idx) {
                                        Some(PendingCellValue::Text(s)) => {
                                            (Self::truncate_preview(s), false)
                                        }
                                        _ => (SharedString::from("NULL"), true),
                                    };
                                    let rk = GridRowKey::Inserted(ins_idx);
                                    let is_selected = selected_cells.contains(&(rk, col_idx));
                                    let weak = grid_entity.clone();
                                    let weak_ctx = grid_entity.clone();

                                    div()
                                        .id(("grid-ins-cell", ins_idx * 4096 + col_idx))
                                        .w(px(col_w))
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .flex_shrink_0()
                                        .px(px(8.0))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .border_r_1()
                                        .border_color(if is_frozen {
                                            theme.border
                                        } else {
                                            theme.border_subtle
                                        })
                                        .when(is_selected, |el| {
                                            el.bg(theme.bg_selected)
                                                .border_1()
                                                .border_color(theme.accent)
                                        })
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(if is_null {
                                            theme.text_null
                                        } else {
                                            theme.success
                                        })
                                        .cursor_pointer()
                                        .on_click(move |ev, window, cx| {
                                            let clicks = ev.click_count();
                                            let shift = ev.modifiers().shift;
                                            let cmd =
                                                ev.modifiers().platform || ev.modifiers().control;
                                            let _ = weak.update(cx, |grid, cx| {
                                                window.focus(&grid.focus_handle, cx);
                                                if clicks >= 2 {
                                                    grid.begin_inline_edit(
                                                        rk, col_idx, window, cx,
                                                    );
                                                } else {
                                                    grid.select_cell_with_modifiers(
                                                        rk, col_idx, shift, cmd,
                                                    );
                                                    cx.notify();
                                                }
                                            });
                                        })
                                        .on_mouse_down(MouseButton::Right, move |ev, _w, cx| {
                                            cx.stop_propagation();
                                            let pos = ev.position;
                                            let _ = weak_ctx.update(cx, |grid, cx| {
                                                grid.open_cell_context_menu(rk, col_idx, pos, cx);
                                            });
                                        })
                                        .child(text)
                                };

                                let mut pinned = h_flex()
                                    .h_full()
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .w(px(ROW_NUM_COL_WIDTH))
                                            .h_full()
                                            .flex()
                                            .items_center()
                                            .justify_end()
                                            .pr(px(8.0))
                                            .flex_shrink_0()
                                            .bg(theme.success_bg)
                                            .border_r_1()
                                            .border_color(theme.border)
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(theme.success)
                                            .child(format!("+{}", ins_idx + 1)),
                                    );
                                for &col_idx in &list_frozen {
                                    pinned = pinned.child(build_ins_cell(col_idx, true));
                                }
                                let mut scroll_cells = h_flex().h_full().ml(px(-scroll_x));
                                for &col_idx in &list_scrollable {
                                    scroll_cells = scroll_cells.child(build_ins_cell(col_idx, false));
                                }

                                return h_flex()
                                    .h(px(ROW_HEIGHT))
                                    .w_full()
                                    .bg(theme.success_bg)
                                    .border_b_1()
                                    .border_color(theme.success)
                                    .child(pinned)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .h_full()
                                            .overflow_hidden()
                                            .child(scroll_cells),
                                    );
                            }

                            let existing_vis = vis_idx - list_inserted.len();
                            let orig_row_idx = list_indices[existing_vis];
                            let is_deleted = list_deleted.contains(&orig_row_idx);
                            let row_selected = matches!(
                                selected_cell,
                                Some((GridRowKey::Existing(r), _)) if r == orig_row_idx
                            );
                            // `resolveCanvasDataGridRowBase`: deleted, active, striped odd rows.
                            let paint = grid_paint(&theme);
                            let row_bg = if is_deleted {
                                paint.row_deleted
                            } else if row_selected {
                                paint.row_active
                            } else if existing_vis % 2 == 1 {
                                paint.row_striped
                            } else {
                                theme.v1.background
                            };

                            let weak_rn = grid_entity.clone();
                            let build_existing_cell = |row: &[serde_json::Value],
                                                       col_idx: usize,
                                                       is_frozen: bool| {
                                let rk = GridRowKey::Existing(orig_row_idx);
                                let col_w = list_widths
                                    .get(col_idx)
                                    .copied()
                                    .unwrap_or(DEFAULT_COL_WIDTH);
                                let staged = list_staged.get(&(orig_row_idx, col_idx));
                                let raw_val = row.get(col_idx);
                                let is_number = matches!(raw_val, Some(serde_json::Value::Number(_)))
                                    || list_result
                                        .column_types
                                        .get(col_idx)
                                        .is_some_and(|ty| is_numeric_sql_type(ty));
                                let (text, is_null, is_modified) = raw_val
                                    .map(|v| Self::effective_cell_preview(staged, v))
                                    .unwrap_or_else(|| (SharedString::from(""), false, false));
                                let is_selected = selected_cells.contains(&(rk, col_idx));
                                let is_focus = selected_cell == Some((rk, col_idx));
                                let type_color = if colorize
                                    && !is_deleted
                                    && !is_modified
                                    && !is_null
                                    && !is_selected
                                {
                                    list_result
                                        .column_types
                                        .get(col_idx)
                                        .and_then(|ty| theme.grid_types.color_for_sql_type(ty))
                                } else {
                                    None
                                };
                                let weak = grid_entity.clone();
                                let weak_ctx = grid_entity.clone();

                                div()
                                    .id(("grid-cell", orig_row_idx * 4096 + col_idx))
                                    .w(px(col_w))
                                    .h_full()
                                    .flex()
                                    .items_center()
                                    .when(is_number, |el| el.justify_end())
                                    .flex_shrink_0()
                                    // Canvas `textAnchorX`: 12px from either cell edge.
                                    .px(px(12.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .border_r_1()
                                    .border_color(if is_frozen {
                                        theme.border_focus
                                    } else {
                                        theme.v1.border
                                    })
                                    .when(is_modified && !is_deleted, |el| {
                                        el.bg(theme.warning_bg)
                                    })
                                    .when(is_selected, |el| el.bg(paint.cell_selected))
                                    .when(is_focus, |el| {
                                        el.border_1().border_color(theme.v1.primary)
                                    })
                                    .when(is_null, |el| el.italic())
                                    .text_color(if is_deleted {
                                        theme.v1.destructive
                                    } else if is_modified {
                                        theme.warning
                                    } else if is_null {
                                        theme.v1.muted_foreground
                                    } else if let Some(tc) = type_color {
                                        tc
                                    } else {
                                        theme.v1.foreground
                                    })
                                    .cursor_pointer()
                                    .on_click(move |ev, window, cx| {
                                        let click_count = ev.click_count();
                                        let shift = ev.modifiers().shift;
                                        let cmd =
                                            ev.modifiers().platform || ev.modifiers().control;
                                        let _ = weak.update(cx, |grid, cx| {
                                            window.focus(&grid.focus_handle, cx);
                                            if click_count >= 2 {
                                                grid.begin_inline_edit(rk, col_idx, window, cx);
                                            } else {
                                                grid.select_cell_with_modifiers(
                                                    rk, col_idx, shift, cmd,
                                                );
                                                cx.notify();
                                            }
                                        });
                                    })
                                    .on_mouse_down(MouseButton::Right, move |ev, _w, cx| {
                                        cx.stop_propagation();
                                        let pos = ev.position;
                                        let _ = weak_ctx.update(cx, |grid, cx| {
                                            grid.open_cell_context_menu(rk, col_idx, pos, cx);
                                        });
                                    })
                                    .child(text)
                            };

                            let mut pinned = h_flex()
                                .h_full()
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .id(("grid-rn", orig_row_idx))
                                        .w(px(ROW_NUM_COL_WIDTH))
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .bg(if row_selected {
                                            paint.row_active
                                        } else {
                                            paint.row_number
                                        })
                                        .border_r_1()
                                        .border_color(theme.v1.border)
                                        .cursor_pointer()
                                        .text_color(if is_deleted {
                                            theme.v1.destructive
                                        } else {
                                            theme.v1.muted_foreground
                                        })
                                        .on_click(move |ev, _w, cx| {
                                            if ev.click_count() >= 2 {
                                                let _ = weak_rn.update(cx, |grid, cx| {
                                                    grid.transpose_row_idx = existing_vis;
                                                    grid.transpose_mode = true;
                                                    cx.notify();
                                                });
                                            }
                                        })
                                        .child(if is_deleted {
                                            format!("−{}", row_number_base + orig_row_idx + 1)
                                        } else {
                                            format!("{}", row_number_base + orig_row_idx + 1)
                                        }),
                                );

                            let mut scroll_cells = h_flex().h_full().ml(px(-scroll_x));
                            if let Some(row) = list_result.rows.get(orig_row_idx) {
                                for &col_idx in &list_frozen {
                                    pinned = pinned.child(build_existing_cell(row, col_idx, true));
                                }
                                for &col_idx in &list_scrollable {
                                    scroll_cells =
                                        scroll_cells.child(build_existing_cell(row, col_idx, false));
                                }
                            }

                            h_flex()
                                .h(px(ROW_HEIGHT))
                                .w_full()
                                .bg(row_bg)
                                .border_b_1()
                                .border_color(theme.v1.border)
                                .font_family(TABLE_FONT)
                                .text_size(px(TABLE_FONT_SIZE))
                                .child(pinned)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .h_full()
                                        .overflow_hidden()
                                        .child(scroll_cells),
                                )
                        })
                        .collect()
                },
            )
            .track_scroll(&self.scroll_handle)
            .flex_1()
            .w_full()
            .bg(theme.v1.background);

            // Crisp macOS-style interactive horizontal scrollbar when columns overflow horizontally
            let h_scrollbar = if max_scroll_x > 1.0 {
                let track_w = est_viewport_w.max(120.0);
                let ratio = (est_viewport_w / scrollable_total_w.max(1.0)).clamp(0.12, 0.92);
                let thumb_w = (track_w * ratio).max(36.0);
                let thumb_travel = (track_w - thumb_w).max(1.0);
                let thumb_left = (scroll_x / max_scroll_x) * thumb_travel;

                Some(
                    h_flex()
                        .h(px(11.0))
                        .w_full()
                        .flex_shrink_0()
                        .bg(theme.bg_header)
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .child(
                            div()
                                .w(px(frozen_total_w))
                                .h_full()
                                .flex_shrink_0()
                                .border_r_1()
                                .border_color(theme.border_subtle),
                        )
                        .child(
                            div()
                                .id("grid-h-scrollbar-track")
                                .relative()
                                .flex_1()
                                .h_full()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                                        let click_x = f32::from(ev.position.x);
                                        // Nudge left/right on track click
                                        if click_x > thumb_left + frozen_total_w + thumb_w {
                                            this.horizontal_scroll_px = (this.horizontal_scroll_px
                                                + est_viewport_w * 0.6)
                                                .clamp(0.0, max_scroll_x);
                                        } else {
                                            this.horizontal_scroll_px = (this.horizontal_scroll_px
                                                - est_viewport_w * 0.6)
                                                .clamp(0.0, max_scroll_x);
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    div()
                                        .id("grid-h-scrollbar-thumb")
                                        .absolute()
                                        .top(px(2.0))
                                        .left(px(thumb_left))
                                        .w(px(thumb_w))
                                        .h(px(7.0))
                                        .rounded(px(4.0))
                                        .bg(theme.border_focus)
                                        .cursor_grab()
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, ev: &MouseDownEvent, _w, cx| {
                                                cx.stop_propagation();
                                                this.dragging_h_scrollbar = Some((
                                                    f32::from(ev.position.x),
                                                    this.horizontal_scroll_px,
                                                    max_scroll_x / thumb_travel,
                                                ));
                                                cx.notify();
                                            }),
                                        ),
                                ),
                        ),
                )
            } else {
                None
            };

            v_flex()
                .id("grid-2d-viewport")
                .flex_1()
                .h_full()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .w_full()
                .overflow_hidden()
                .on_scroll(cx.listener(move |this, ev: &ScrollEvent, _w, cx| {
                    if max_scroll_x <= 0.0 {
                        return;
                    }
                    let delta = ev.delta.pixel_delta(px(ROW_HEIGHT));
                    let dx = f32::from(delta.x);
                    let dy = f32::from(delta.y);
                    let h_delta = if dx.abs() > 0.01 {
                        dx
                    } else if ev.modifiers.shift && dy.abs() > 0.01 {
                        dy
                    } else {
                        0.0
                    };
                    if h_delta.abs() > 0.01 {
                        let next = (this.horizontal_scroll_px - h_delta).clamp(0.0, max_scroll_x);
                        if (next - this.horizontal_scroll_px).abs() > 0.05 {
                            this.horizontal_scroll_px = next;
                            cx.notify();
                        }
                    }
                }))
                .child(header_row)
                .child(rows_list)
                .children(h_scrollbar)
                .into_any_element()
        };

        // 7. Right Cell Detail Drawer (Metadata, Formatted JSON / Full Text, Hex Dump, Copy, Edit)
        let detail_drawer = if self.show_detail_drawer {
            let detail_info = self.selected_cell.and_then(|(rk, c)| {
                let col_name = result.columns.get(c)?.clone();
                let col_type = result.column_types.get(c).cloned().unwrap_or_default();
                let full = match rk {
                    GridRowKey::Existing(r) => result
                        .rows
                        .get(r)?
                        .get(c)
                        .map(|v| self.effective_existing_cell_text(r, c, v))
                        .unwrap_or_default(),
                    GridRowKey::Inserted(i) => match self.inserted_rows.get(i)?.get(c)? {
                        PendingCellValue::Null => "NULL".to_string(),
                        PendingCellValue::Text(s) => s.clone(),
                    },
                };
                let pretty = serde_json::from_str::<serde_json::Value>(&full)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or_else(|| full.clone());
                let hex_preview: String = full
                    .as_bytes()
                    .iter()
                    .take(64)
                    .map(|b| format!("{b:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                Some((rk, c, col_name, col_type, full, pretty, hex_preview))
            });

            Some(
                v_flex()
                    .w(px(320.0))
                    .h_full()
                    .bg(theme.bg_sidebar)
                    .border_l_1()
                    .border_color(theme.border)
                    .child(
                        h_flex()
                            .h(px(32.0))
                            .px(px(10.0))
                            .justify_between()
                            .bg(theme.bg_header)
                            .border_b_1()
                            .border_color(theme.border)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Cell Detail"),
                            )
                            .child(toolbar_button("grid-detail-close", "✕", &theme).on_click(
                                cx.listener(|this, _ev, _w, cx| {
                                    this.show_detail_drawer = false;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(if let Some((rk, c, col_name, col_type, raw, pretty, hex)) = detail_info {
                        let copy_raw = raw.clone();
                        let len_bytes = raw.len();
                        v_flex()
                            .id("grid-detail-scroll")
                            .flex_1()
                            .p(px(10.0))
                            .gap(px(8.0))
                            .overflow_y_scroll()
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(badge(col_name, &theme))
                                    .when(!col_type.is_empty(), |el| el.child(badge(col_type, &theme)))
                                    .child(badge(format!("{len_bytes} B"), &theme)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(4.0))
                                    .child(toolbar_button("detail-copy", "Copy", &theme).on_click(
                                        cx.listener(move |_this, _ev, _w, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(copy_raw.clone()));
                                            cx.emit(DataGridEvent::Notification("Copied cell detail".to_string()));
                                        }),
                                    ))
                                    .child(toolbar_button("detail-edit", "Edit", &theme).on_click(
                                        cx.listener(move |this, _ev, window, cx| {
                                            this.begin_inline_edit(rk, c, window, cx);
                                        }),
                                    ))
                                    .child(toolbar_button("detail-null", "NULL", &theme).on_click(
                                        cx.listener(|this, _ev, _w, cx| {
                                            this.set_selected_cells_null(cx);
                                        }),
                                    )),
                            )
                            .child(
                                div()
                                    .p(px(8.0))
                                    .rounded(theme.r_sm())
                                    .bg(theme.bg_editor)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_primary)
                                    .child(pretty),
                            )
                            .child(
                                v_flex()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_muted)
                                            .child("Hex Preview (first 64 bytes)"),
                                    )
                                    .child(
                                        div()
                                            .p(px(6.0))
                                            .rounded(theme.r_sm())
                                            .bg(theme.bg_editor)
                                            .text_size(px(10.0))
                                            .font_family("Menlo")
                                            .text_color(theme.text_secondary)
                                            .child(hex),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        v_flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("Select a cell to inspect."),
                            )
                            .into_any_element()
                    }),
            )
        } else {
            None
        };

        // 8. Bottom Staged DML Preview Pane
        let dml_preview_bottom = if self.show_dml_preview {
            let stmts = self.generate_dml_statements();
            let mut box_el = v_flex()
                .id("grid-dml-preview-scroll")
                .h(px(110.0))
                .w_full()
                .p(px(10.0))
                .gap(px(4.0))
                .bg(theme.bg_surface)
                .border_t_1()
                .border_color(theme.border)
                .font_family("Menlo")
                .overflow_y_scroll();
            if stmts.is_empty() {
                box_el = box_el.items_center().justify_center().child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("No pending SQL changes to preview."),
                );
            } else {
                for stmt in stmts {
                    let highlights = highlight_sql_line(&stmt, &theme);
                    box_el = box_el.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(
                                StyledText::new(SharedString::from(stmt))
                                    .with_highlights(highlights),
                            ),
                    );
                }
            }
            Some(box_el)
        } else {
            None
        };

        // 9. V1-Parity Footer Bar (`Total: 51 | Shown: 51 | 5 ms | SELECT ...`  ...  `1 page  100 / page ▾  « ‹ 1 ›  Copy  Export ▾`)
        let stats_badge = self.selection_stats().map(|(cells, _nums, numeric)| {
            if let Some((sum, avg, min_v, max_v)) = numeric {
                format!("{cells} cells • Sum {sum:.2} • Avg {avg:.2} • Min {min_v:.2} • Max {max_v:.2}")
            } else {
                format!("{cells} cells selected")
            }
        });
        let total_display = self
            .exact_row_count
            .map(|c| c.to_string())
            .unwrap_or_else(|| total_row_count.to_string());
        let current_page = (self.server_page_offset / self.server_page_size.max(1)) + 1;
        let total_pages = self
            .exact_row_count
            .map(|c| ((c as usize).max(1) + self.server_page_size.max(1) - 1) / self.server_page_size.max(1))
            .unwrap_or(1);
        let can_prev = self.server_page_offset > 0;
        let is_query_page = !is_table_scoped && self.query_page_base_sql.is_some();
        let can_next = (is_table_scoped || is_query_page)
            && match self.exact_row_count {
                Some(total) => (self.server_page_offset + self.server_page_size) < total as usize,
                None => total_row_count >= self.server_page_size,
            };
        let executed_sql_preview: Option<String> = self.executed_sql.as_ref().map(|s| {
            let one_line: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
            if one_line.chars().count() > 86 {
                format!("{}…", one_line.chars().take(85).collect::<String>())
            } else {
                one_line
            }
        });

        // `LightDropdown` (`content-class="w-52"`, `align="end"`) of `DataGridPagination`.
        let page_size_popover = self.show_page_size_menu.then(|| {
            let v1 = theme.v1;
            let mut sizes: Vec<usize> = PAGE_SIZE_OPTIONS.to_vec();
            if !sizes.contains(&self.server_page_size) {
                sizes.push(self.server_page_size);
                sizes.sort_unstable();
            }
            let current = self.server_page_size;
            let default = self.default_page_size;
            gpui::deferred(
                dbx_gpui_ui::v1ui::menu_surface(&theme)
                    .id("grid-page-size-popover")
                    .absolute()
                    .bottom(px(24.0))
                    .right(px(0.0))
                    .w(px(208.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(sizes.into_iter().map(|size| {
                        dbx_gpui_ui::v1ui::menu_item(("grid-pg-sz-opt", size), None, format!("{size} rows"), false, &theme)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _ev, _w, cx| this.change_page_size(size, cx)))
                    }))
                    .child(dbx_gpui_ui::v1ui::menu_separator(&theme))
                    .child(
                        div()
                            .px(px(8.0))
                            .pt(px(8.0))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(v1.foreground)
                            .child("Custom rows"),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .pb(px(8.0))
                            .text_size(px(11.0))
                            .line_height(px(16.0))
                            .text_color(v1.muted_foreground)
                            .child(format!("Current: {current} · Default: {default}")),
                    )
                    .child(
                        h_flex()
                            .px(px(8.0))
                            .pb(px(8.0))
                            .gap(px(6.0))
                            .child(div().flex_1().min_w(px(0.0)).child(self.custom_page_size_input.clone()))
                            .child(
                                div()
                                    .id("grid-custom-page-size-apply")
                                    .size(px(28.0))
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_center()
                                    .rounded(theme.r_md())
                                    .border_1()
                                    .border_color(v1.input)
                                    .bg(v1.background)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(v1.accent))
                                    .on_click(cx.listener(|this, _ev, _w, cx| this.apply_custom_page_size(false, cx)))
                                    .child(dbx_gpui_ui::lucide("check", 14.0, v1.foreground)),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .px(px(8.0))
                            .py(px(8.0))
                            .border_t_1()
                            .border_color(v1.border)
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .child(
                                div()
                                    .id("grid-page-size-for-now")
                                    .flex_1()
                                    .flex()
                                    .justify_center()
                                    .py(px(6.0))
                                    .px(px(8.0))
                                    .rounded(theme.r_md())
                                    .border_1()
                                    .border_color(v1.border)
                                    .text_color(v1.muted_foreground)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(v1.accent).text_color(v1.accent_foreground))
                                    .on_click(cx.listener(|this, _ev, _w, cx| this.apply_custom_page_size(false, cx)))
                                    .child("For now"),
                            )
                            .child(
                                div()
                                    .id("grid-page-size-set-default")
                                    .flex_1()
                                    .flex()
                                    .justify_center()
                                    .py(px(6.0))
                                    .px(px(8.0))
                                    .rounded(theme.r_md())
                                    .bg(v1.primary)
                                    .text_color(v1.primary_foreground)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(dbx_gpui_ui::with_alpha(v1.primary, 0.9)))
                                    .on_click(cx.listener(|this, _ev, _w, cx| this.apply_custom_page_size(true, cx)))
                                    .child("Set default"),
                            ),
                    ),
            )
            .with_priority(1)
        });

        // `DataGrid.vue` bottom status bar: `grid grid-cols-[max-content_minmax(0,1fr)_max-content]
        // gap-2 px-3 py-1 border-t text-xs text-muted-foreground bg-muted/30`, with
        // `DataGridPagination` on the right.
        let v1 = theme.v1;
        let muted = v1.muted_foreground;
        let footer_icon_btn = |id: &'static str, name: &'static str, enabled: bool| {
            div()
                .id(id)
                .size(px(20.0))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(theme.r_md())
                .when(!enabled, |el| el.opacity(0.5))
                .when(enabled, |el| el.cursor_pointer().hover(move |s| s.bg(v1.accent)))
                .child(dbx_gpui_ui::lucide(name, 12.0, v1.foreground))
        };
        let grid_footer = h_flex()
            .w_full()
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(4.0))
            .gap(px(8.0))
            .bg(dbx_gpui_ui::with_alpha(v1.muted, 0.3))
            .border_t_1()
            .border_color(v1.border)
            .text_size(px(12.0))
            .line_height(px(16.0))
            .text_color(muted)
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(8.0))
                    .whitespace_nowrap()
                    .child(
                        h_flex()
                            .gap(px(4.0))
                            .child(format!("Total {visible_existing_count} rows"))
                            .child(
                                div()
                                    .id("grid-count-btn")
                                    .text_color(dbx_gpui_ui::with_alpha(muted, 0.7))
                                    .underline()
                                    .cursor_pointer()
                                    .hover(move |s| s.text_color(v1.foreground))
                                    .on_click(cx.listener(move |this, _ev, _w, cx| {
                                        if is_table_scoped {
                                            let w = this.where_input.read(cx).value().trim().to_string();
                                            cx.emit(DataGridEvent::RequestExactCount { where_clause: w });
                                        }
                                    }))
                                    .child(format!("({total_display} total)")),
                            ),
                    )
                    .child(format!("{total_cols} columns"))
                    .child(format!("{} ms", result.execution_time_ms))
                    .when(pending_count > 0, |el| {
                        el.child(div().text_color(v1.foreground).child(format!("{pending_count} pending changes")))
                    }),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .when_some(executed_sql_preview, |el, sql_text| {
                        let copy_sql = self.executed_sql.clone().unwrap_or_default();
                        el.child(
                            div()
                                .id("grid-footer-sql")
                                .min_w(px(0.0))
                                .truncate()
                                .cursor_pointer()
                                .hover(move |s| s.text_color(v1.foreground))
                                .on_click(cx.listener(move |_this, _ev, _w, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copy_sql.to_string()));
                                    cx.emit(DataGridEvent::Notification("Copied SQL to clipboard".to_string()));
                                }))
                                .child(if is_query_page {
                                    format!("Current page SQL: {sql_text}")
                                } else {
                                    sql_text
                                }),
                        )
                        // `context === 'table-data'`: an `h-6 w-6` copy button after the SQL.
                        .when(is_table_scoped, |el| {
                            let copy_sql = self.executed_sql.clone().unwrap_or_default();
                            el.child(
                                div()
                                    .id("grid-footer-copy-sql")
                                    .size(px(24.0))
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_center()
                                    .rounded(theme.r_md())
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(v1.accent))
                                    .on_click(cx.listener(move |_this, _ev, _w, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(copy_sql.to_string()));
                                        cx.emit(DataGridEvent::Notification("Copied SQL to clipboard".to_string()));
                                    }))
                                    .child(dbx_gpui_ui::lucide("copy", 12.0, v1.foreground)),
                            )
                        })
                    }),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_end()
                    .gap(px(4.0))
                    .whitespace_nowrap()
                    .when_some(stats_badge, |el, s| el.child(div().px(px(6.0)).child(s)))
                    // V1 `maximumPage`: unknown while more pages may follow.
                    .when(self.exact_row_count.is_some() || !can_next, |el| {
                        el.child(format!(
                            "{} pages",
                            if self.exact_row_count.is_some() { total_pages } else { current_page }
                        ))
                    })
                    .child(div().relative().children(page_size_popover).child(
                        h_flex()
                            .id("grid-page-size-btn")
                            .h(px(20.0))
                            .px(px(6.0))
                            .rounded(theme.r_md())
                            .text_color(v1.foreground)
                            .cursor_pointer()
                            .hover(move |s| s.bg(v1.accent))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                let size = this.server_page_size.to_string();
                                this.custom_page_size_input.update(cx, |f, cx| f.set_value(size, cx));
                                this.show_page_size_menu = !this.show_page_size_menu;
                                this.show_export_menu = false;
                                this.show_column_layout = false;
                                this.show_goto_column = false;
                                cx.notify();
                            }))
                            .child(format!("{} rows", self.server_page_size))
                            .child(dbx_gpui_ui::lucide("chevron-down", 12.0, dbx_gpui_ui::with_alpha(v1.foreground, 0.5))),
                    ))
                    .child(footer_icon_btn("grid-page-first", "chevrons-left", can_prev).on_click(cx.listener(
                        move |this, _ev, _w, cx| {
                            if can_prev {
                                this.server_page_offset = 0;
                                this.emit_server_query(cx);
                            }
                        },
                    )))
                    .child(footer_icon_btn("grid-page-prev", "chevron-left", can_prev).on_click(cx.listener(
                        move |this, _ev, _w, cx| {
                            if can_prev {
                                this.server_page_offset =
                                    this.server_page_offset.saturating_sub(this.server_page_size);
                                this.emit_server_query(cx);
                            }
                        },
                    )))
                    .child(
                        div()
                            .w(px(56.0))
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme.r_md())
                            .border_1()
                            .border_color(v1.input)
                            .bg(v1.background)
                            .text_color(v1.foreground)
                            .child(current_page.to_string()),
                    )
                    .child(footer_icon_btn("grid-page-next", "chevron-right", can_next).on_click(cx.listener(
                        move |this, _ev, _w, cx| {
                            if can_next {
                                this.server_page_offset += this.server_page_size;
                                this.emit_server_query(cx);
                            }
                        },
                    )))
                    .child(footer_icon_btn("grid-page-last", "chevrons-right", can_next && self.exact_row_count.is_some()).on_click(
                        cx.listener(move |this, _ev, _w, cx| {
                            if let Some(total) = this.exact_row_count.filter(|_| can_next) {
                                let size = this.server_page_size.max(1);
                                this.server_page_offset = (total as usize).saturating_sub(1) / size * size;
                                this.emit_server_query(cx);
                            }
                        }),
                    ))
                    .child(footer_icon_btn("grid-load-all", "chevrons-down", false))
                    .child(
                        h_flex()
                            .id("grid-export-menu-btn")
                            .h(px(20.0))
                            .px(px(6.0))
                            .gap(px(4.0))
                            .rounded(theme.r_md())
                            .text_color(v1.foreground)
                            .cursor_pointer()
                            .when(self.show_export_menu, |el| el.bg(v1.accent))
                            .hover(move |s| s.bg(v1.accent))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.show_export_menu = !this.show_export_menu;
                                this.show_column_layout = false;
                                this.show_goto_column = false;
                                this.show_page_size_menu = false;
                                cx.notify();
                            }))
                            .child(dbx_gpui_ui::lucide("upload", 14.0, v1.foreground))
                            .child("Export")
                            .child(dbx_gpui_ui::lucide("chevron-down", 12.0, muted)),
                    ),
            );

        // 10. Context Menu Overlay
        let ctx_menu_overlay = self.context_menu.as_ref().map(|(_, menu)| {
            let weak_sel = cx.entity().downgrade();
            let weak_cls = cx.entity().downgrade();
            render_context_menu(
                menu,
                win_w,
                win_h,
                &theme,
                move |action_id, window, cx| {
                    let _ = weak_sel.update(cx, |grid, cx| {
                        grid.handle_context_action(action_id, window, cx);
                    });
                },
                move |_window, cx| {
                    let _ = weak_cls.update(cx, |grid, cx| {
                        grid.context_menu = None;
                        cx.notify();
                    });
                },
            )
        });

        v_flex()
            .id("dbx-data-grid-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_grid_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _w, cx| {
                    if this.show_column_layout
                        || this.show_goto_column
                        || this.show_page_size_menu
                        || this.show_export_menu
                    {
                        this.show_column_layout = false;
                        this.show_goto_column = false;
                        this.show_page_size_menu = false;
                        this.show_export_menu = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _w, cx| {
                if let Some((col_idx, start_x, start_w)) = this.resizing_col {
                    let delta = f32::from(ev.position.x) - start_x;
                    if let Some(slot) = this.col_widths.get_mut(col_idx) {
                        *slot = (start_w + delta).clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
                        cx.notify();
                    }
                } else if let Some((start_x, start_scroll, px_per_thumb_px)) =
                    this.dragging_h_scrollbar
                {
                    let delta = f32::from(ev.position.x) - start_x;
                    this.horizontal_scroll_px =
                        (start_scroll + delta * px_per_thumb_px).clamp(0.0, max_scroll_x);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _w, cx| {
                    if this.resizing_col.is_some() || this.dragging_h_scrollbar.is_some() {
                        this.resizing_col = None;
                        this.dragging_h_scrollbar = None;
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .bg(theme.bg_surface)
            .when(!self.external_toolbar, |el| match v1_table_toolbar {
                Some(v1_bar) => el.child(v1_bar),
                None => el.child(grid_toolbar),
            })
            .children(server_query_bar)
            .children(dml_feedback_banner)
            .child(
                h_flex()
                    .items_stretch()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .child(main_surface)
                    .children(detail_drawer),
            )
            .child(grid_footer)
            .children(dml_preview_bottom)
            .children(col_layout_popover)
            .children(goto_column_popover)
            .children(export_popover)
            .children(floating_cell_editor)
            .children(ctx_menu_overlay)
            .into_any_element()
    }
}

/// `.data-grid-header-cell` background and `hover:bg-gray-200 / dark:hover:bg-gray-800`.
fn header_cell_colors(theme: &DbxTheme) -> (gpui::Rgba, gpui::Rgba) {
    if theme.is_dark {
        (gpui::rgb(0x202022), gpui::rgb(0x2e2f33))
    } else {
        (gpui::rgb(0xefefef), gpui::rgb(0xe5e7eb))
    }
}

/// The light/dark constants of V1 `dataGridPaintTheme.ts`.
struct GridPaint {
    row_number: gpui::Rgba,
    row_striped: gpui::Rgba,
    row_active: gpui::Rgba,
    row_deleted: gpui::Rgba,
    cell_selected: gpui::Rgba,
}

fn grid_paint(theme: &DbxTheme) -> GridPaint {
    if theme.is_dark {
        GridPaint {
            row_number: gpui::rgb(0x23252a),
            row_striped: gpui::rgb(0x28282b),
            row_active: gpui::rgb(0x1b2e46),
            row_deleted: gpui::rgb(0x371f20),
            cell_selected: gpui::rgb(0x1e4060),
        }
    } else {
        GridPaint {
            row_number: gpui::rgb(0xffffff),
            row_striped: gpui::rgb(0xf0f0f0),
            row_active: gpui::rgb(0xdbeafe),
            row_deleted: gpui::rgb(0xfff4f4),
            cell_selected: gpui::rgb(0xbfdbfe),
        }
    }
}

/// Numeric column types, right-aligned like V1's `integer` / `numeric` type kinds.
fn is_numeric_sql_type(ty: &str) -> bool {
    let t = ty.to_ascii_lowercase();
    let base = t.split(['(', ' ']).next().unwrap_or("");
    matches!(
        base,
        "int" | "int2" | "int4" | "int8" | "integer" | "smallint" | "bigint" | "tinyint" | "mediumint"
            | "serial" | "smallserial" | "bigserial" | "numeric" | "decimal" | "real" | "float"
            | "float4" | "float8" | "double" | "money" | "number" | "uint8" | "uint16" | "uint32"
            | "uint64" | "int16" | "int32" | "int64" | "float32" | "float64"
    )
}

/// V1 `shortHeaderTypeName`: shorten verbose SQL type names, keeping a `(len)` / `(p,s)` suffix.
fn short_header_type_name(data_type: &str) -> String {
    let trimmed = data_type.trim();
    let (base, suffix) = match (trimmed.ends_with(')'), trimmed.find('(')) {
        (true, Some(open)) => (trimmed[..open].trim(), &trimmed[open..]),
        _ => (trimmed, ""),
    };
    let short = match base.to_ascii_lowercase().as_str() {
        "character varying" => "varchar",
        "character" => "char",
        "double precision" => "double",
        "timestamp without time zone" => "timestamp",
        "timestamp with time zone" => "timestamptz",
        "time without time zone" => "time",
        "time with time zone" => "timetz",
        "boolean" => "bool",
        "integer" => "int",
        "smallint" => "int2",
        "real" => "float4",
        _ => return trimmed.to_string(),
    };
    format!("{short}{suffix}")
}

/// V1 `formatMetadataColumnTypeLabel`: append the declared length / precision.
pub fn format_metadata_column_type_label(
    data_type: &str,
    character_maximum_length: Option<i32>,
    numeric_precision: Option<i32>,
    numeric_scale: Option<i32>,
) -> String {
    let name = data_type.trim();
    if name.is_empty() || (name.ends_with(')') && name.contains('(')) {
        return name.to_string();
    }
    let lower = name.to_ascii_lowercase();
    let collapsed: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    let char_type = matches!(
        collapsed.as_str(),
        "char" | "varchar" | "nchar" | "nvarchar" | "varchar2" | "nvarchar2" | "character"
            | "character varying" | "national character" | "national character varying"
    );
    if let Some(len) = character_maximum_length.filter(|l| *l > 0) {
        if char_type {
            return format!("{name}({len})");
        }
    }
    if let Some(p) = numeric_precision {
        if collapsed == "numeric" || collapsed == "decimal" {
            return format!("{name}({p},{})", numeric_scale.unwrap_or(0));
        }
    }
    name.to_string()
}
