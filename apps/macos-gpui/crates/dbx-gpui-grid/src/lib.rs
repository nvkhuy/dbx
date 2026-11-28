pub mod export;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use dbx_gpui_ui::{
    ContextMenuItem, ContextMenuState, DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge,
    h_flex, highlight_sql_line, icon, primary_button, render_context_menu, toolbar_button, v_flex,
};
use dbx_types::types::QueryResult;
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, Pixels, Point, SharedString, StyledText, Subscription, UniformListScrollHandle,
    Window, div, prelude::*, px, uniform_list,
};

pub use export::{
    GridCopyFormat, csv_escape, export_rows_formatted, format_json_sql_literal,
    format_pending_sql_literal, quote_ident_for_dialect, sql_type_cast_suffix,
};

const ROW_NUM_COL_WIDTH: f32 = 52.0;
const DEFAULT_COL_WIDTH: f32 = 164.0;
const MIN_COL_WIDTH: f32 = 72.0;
const MAX_COL_WIDTH: f32 = 640.0;
const HORIZONTAL_WINDOW_COLS: usize = 12;
const MAX_GRID_UNDO: usize = 64;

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
    horizontal_col_offset: usize,
    scroll_handle: UniformListScrollHandle,
    colorize_types: bool,
    transpose_mode: bool,
    transpose_row_idx: usize,
    show_detail_drawer: bool,
    show_column_layout: bool,
    show_export_menu: bool,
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

    pub fn new(theme: DbxTheme, cx: &mut Context<Self>) -> Self {
        let filter_input = cx.new(|cx| {
            TextFieldView::new("grid-filter-input", "Quick filter rows...", theme, cx)
        });
        let _filter_sub = cx.subscribe(&filter_input, |this, _input, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(text) = ev {
                this.filter_text = text.clone();
                this.recompute_visible_rows();
                cx.notify();
            }
        });

        let where_input = cx.new(|cx| {
            TextFieldView::new("grid-server-where", "SQL WHERE (Enter to query)...", theme, cx)
                .with_monospace(true)
        });
        let _where_sub = cx.subscribe(&where_input, |this, _in, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Submit(_) = ev {
                this.server_page_offset = 0;
                this.emit_server_query(cx);
            }
        });

        let order_by_input = cx.new(|cx| {
            TextFieldView::new("grid-server-order", "ORDER BY...", theme, cx)
                .with_monospace(true)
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
            frozen_cols: 1,
            horizontal_col_offset: 0,
            scroll_handle: UniformListScrollHandle::new(),
            colorize_types: true,
            transpose_mode: false,
            transpose_row_idx: 0,
            show_detail_drawer: false,
            show_column_layout: false,
            show_export_menu: false,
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
            context_menu: None,
        }
    }

    pub fn set_colorize_types(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.colorize_types = enabled;
        cx.notify();
    }

    pub fn set_page_size(&mut self, page_size: usize, cx: &mut Context<Self>) {
        self.server_page_size = page_size.clamp(10, 100_000);
        cx.notify();
    }

    pub fn set_exact_row_count(&mut self, count: Option<u64>, cx: &mut Context<Self>) {
        self.exact_row_count = count;
        cx.notify();
    }

    pub fn set_executed_sql(&mut self, sql: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.executed_sql = Some(sql.into());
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

    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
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
        self.horizontal_col_offset = 0;
        self.transpose_row_idx = 0;
        self.context_menu = None;
        self.edit_context = edit_context;
        self.col_widths = result
            .columns
            .iter()
            .enumerate()
            .map(|(col_idx, name)| {
                let col_type = result
                    .column_types
                    .get(col_idx)
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let mut max_chars = name.chars().count().max(col_type.chars().count());
                for row in result.rows.iter().take(24) {
                    if let Some(val) = row.get(col_idx) {
                        let len = match val {
                            serde_json::Value::Null => 4,
                            serde_json::Value::String(s) => s.chars().count().min(44),
                            other => other.to_string().chars().count().min(44),
                        };
                        max_chars = max_chars.max(len);
                    }
                }
                if col_type.contains("json") || name.eq_ignore_ascii_case("payload") {
                    260.0
                } else {
                    (max_chars as f32 * 7.6 + 34.0).clamp(84.0, 290.0)
                }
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
                            .map(|p| p + self.inserted_rows.len()),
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
                        let key = if vr < self.inserted_rows.len() {
                            GridRowKey::Inserted(vr)
                        } else if let Some(&orig) =
                            self.visible_row_indices.get(vr - self.inserted_rows.len())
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

    fn recompute_visible_rows(&mut self) {
        let Some(result) = &self.result else {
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
                self.horizontal_col_offset = 0;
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
            self.filter_input.update(cx, |f, cx| f.focus(window, cx));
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
                .map(|p| p + self.inserted_rows.len()),
        });
        let total_visual_rows = self.inserted_rows.len() + self.visible_row_indices.len();
        let cur_row = current_visual_row.unwrap_or(0);
        let cur_col = self.selected_cell.map(|(_, c)| c).unwrap_or(0);

        let key_for_visual = |v: usize| -> Option<GridRowKey> {
            if v < self.inserted_rows.len() {
                Some(GridRowKey::Inserted(v))
            } else {
                self.visible_row_indices
                    .get(v - self.inserted_rows.len())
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
                    if next_c >= self.frozen_cols + self.horizontal_col_offset + HORIZONTAL_WINDOW_COLS {
                        self.horizontal_col_offset =
                            next_c.saturating_sub(self.frozen_cols + HORIZONTAL_WINDOW_COLS - 1);
                    }
                    cx.notify();
                }
            }
            "left" => {
                let prev_c = cur_col.saturating_sub(1);
                if let Some(rk) = key_for_visual(cur_row) {
                    self.select_cell_with_modifiers(rk, prev_c, shift, false);
                    if prev_c >= self.frozen_cols && prev_c < self.frozen_cols + self.horizontal_col_offset {
                        self.horizontal_col_offset = prev_c.saturating_sub(self.frozen_cols);
                    }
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
                    self.horizontal_col_offset = 0;
                    cx.notify();
                }
            }
            "end" => {
                let last_c = total_cols.saturating_sub(1);
                if let Some(rk) = key_for_visual(cur_row) {
                    self.select_cell_with_modifiers(rk, last_c, shift, false);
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

    fn visible_column_indices(&self, total_cols: usize) -> Vec<(usize, bool)> {
        let active = self.active_col_indices(total_cols);
        let frozen = self.frozen_cols.min(active.len());
        let mut cols = Vec::new();
        for &c in active.iter().take(frozen) {
            cols.push((c, true));
        }
        let scrollable_start = (frozen + self.horizontal_col_offset).min(active.len());
        let scrollable_end = (scrollable_start + HORIZONTAL_WINDOW_COLS).min(active.len());
        for &c in &active[scrollable_start..scrollable_end] {
            cols.push((c, false));
        }
        cols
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
                .bg(theme.bg_surface)
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child("Running query on dbx-core..."),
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
        let visible_cols = self.visible_column_indices(total_cols);
        let visible_existing_count = self.visible_row_indices.len();
        let inserted_count = self.inserted_rows.len();
        let total_visual_rows = inserted_count + visible_existing_count;
        let total_row_count = result.rows.len();
        let pending_count = self.total_pending_changes();
        let max_h_offset = active_col_count.saturating_sub(self.frozen_cols + HORIZONTAL_WINDOW_COLS);
        let is_table_scoped = self
            .edit_context
            .table_name
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty());

        let ghost_action = |id: &'static str, ic: DbxIcon, label: &'static str, tint: gpui::Rgba, muted: bool| {
            h_flex()
                .id(id)
                .h(px(26.0))
                .px(px(7.0))
                .gap(px(4.0))
                .rounded(theme.r_sm())
                .cursor_pointer()
                .hover(move |s| s.bg(theme.bg_hover))
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(if muted {
                    theme.text_muted
                } else {
                    theme.text_primary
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

        // 1. Main DataGrid Toolbar
        let grid_toolbar = h_flex()
            .h(px(36.0))
            .px(px(10.0))
            .gap(px(5.0))
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .w(px(210.0))
                    .gap(px(4.0))
                    .child(icon(DbxIcon::Search, 12.0, theme.text_muted))
                    .child(div().flex_1().child(self.filter_input.clone())),
            )
            .when(max_h_offset > 0 || self.horizontal_col_offset > 0, |el| {
                el.child(
                    toolbar_button("grid-col-left", "◀", &theme).on_click(cx.listener(
                        |this, _ev, _window, cx| {
                            this.horizontal_col_offset =
                                this.horizontal_col_offset.saturating_sub(3);
                            cx.notify();
                        },
                    )),
                )
                .child(
                    toolbar_button("grid-col-right", "▶", &theme).on_click(cx.listener(
                        move |this, _ev, _window, cx| {
                            this.horizontal_col_offset =
                                (this.horizontal_col_offset + 3).min(max_h_offset);
                            cx.notify();
                        },
                    )),
                )
            })
            .child(div().flex_1())
            .child(
                toolbar_button("grid-transpose-btn", if self.transpose_mode { "Grid" } else { "Transpose" }, &theme)
                    .when(self.transpose_mode, |el| el.bg(theme.bg_selected))
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.transpose_mode = !this.transpose_mode;
                        cx.notify();
                    })),
            )
            .child(
                toolbar_button("grid-columns-btn", format!("Cols ({}/{})", active_col_count, total_cols), &theme)
                    .when(self.show_column_layout, |el| el.bg(theme.bg_selected))
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.show_column_layout = !this.show_column_layout;
                        this.show_export_menu = false;
                        cx.notify();
                    })),
            )
            .child(
                toolbar_button("grid-detail-btn", "Detail", &theme)
                    .when(self.show_detail_drawer, |el| el.bg(theme.bg_selected))
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.show_detail_drawer = !this.show_detail_drawer;
                        cx.notify();
                    })),
            )
            .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            .child(
                ghost_action("grid-refresh", DbxIcon::Refresh, "Refresh", theme.text_secondary, false)
                    .on_click(cx.listener(|_this, _ev, _w, cx| cx.emit(DataGridEvent::Refresh))),
            )
            .child(
                ghost_action("grid-add-row", DbxIcon::Plus, "Add", theme.text_primary, false)
                    .on_click(cx.listener(|this, _ev, window, cx| this.add_new_row(window, cx))),
            )
            .child(
                ghost_action(
                    "grid-delete-row",
                    DbxIcon::Trash,
                    if selected_is_deleted { "Restore" } else { "Delete" },
                    theme.danger,
                    !has_selected_row,
                )
                .on_click(cx.listener(|this, _ev, _w, cx| {
                    if this.selected_cell.is_some() {
                        this.toggle_delete_selected_row(cx);
                    }
                })),
            )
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
                    .h(px(26.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(theme.r_sm())
                    .cursor_pointer()
                    .bg(if pending_count > 0 { theme.accent } else { theme.bg_elevated })
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(if pending_count > 0 {
                        gpui::rgb(0xffffff)
                    } else {
                        theme.text_muted
                    })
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
                    .child(icon(
                        DbxIcon::Save,
                        12.0,
                        if pending_count > 0 {
                            gpui::rgb(0xffffff)
                        } else {
                            theme.text_muted
                        },
                    ))
                    .child(if self.committing {
                        "Saving...".to_string()
                    } else if pending_count > 0 {
                        format!("Save ({pending_count})")
                    } else {
                        "Save".to_string()
                    }),
            )
            .child(
                ghost_action(
                    "grid-revert-edits",
                    DbxIcon::Undo,
                    "Rollback",
                    theme.text_secondary,
                    pending_count == 0,
                )
                .on_click(cx.listener(|this, _ev, _w, cx| {
                    if this.total_pending_changes() > 0 {
                        this.clear_staged_edits(cx);
                    }
                })),
            );

        // 1b. Server-side WHERE / ORDER BY bar (for table-scoped tabs)
        let server_query_bar = if is_table_scoped {
            Some(
                h_flex()
                    .h(px(32.0))
                    .px(px(10.0))
                    .gap(px(8.0))
                    .bg(theme.bg_header)
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.info)
                            .child("WHERE"),
                    )
                    .child(div().flex_1().child(self.where_input.clone()))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.info)
                            .child("ORDER BY"),
                    )
                    .child(div().w(px(210.0)).child(self.order_by_input.clone()))
                    .child(
                        primary_button("grid-apply-where", "Apply", &theme).on_click(cx.listener(
                            |this, _ev, _w, cx| {
                                this.server_page_offset = 0;
                                this.emit_server_query(cx);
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
            // Header row
            let mut header_row = h_flex()
                .h(px(38.0))
                .w_full()
                .bg(theme.bg_header)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .w(px(ROW_NUM_COL_WIDTH))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .border_r_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("#"),
                );

            for &(col_idx, is_frozen) in &visible_cols {
                let col_w = self.col_widths.get(col_idx).copied().unwrap_or(DEFAULT_COL_WIDTH);
                let col_name = result.columns[col_idx].clone();
                let col_type = result.column_types.get(col_idx).cloned().unwrap_or_default();
                let (sort_glyph, sort_active) = match &self.sort_col {
                    Some((c, SortDirection::Asc)) if *c == col_idx => ("▲", true),
                    Some((c, SortDirection::Desc)) if *c == col_idx => ("▼", true),
                    _ => ("⇅", false),
                };
                let is_pk = self
                    .edit_context
                    .primary_keys
                    .iter()
                    .any(|pk| pk.eq_ignore_ascii_case(&col_name));

                header_row = header_row.child(
                    h_flex()
                        .id(("grid-col-hdr", col_idx))
                        .w(px(col_w))
                        .h_full()
                        .flex_shrink_0()
                        .px(px(8.0))
                        .gap(px(4.0))
                        .overflow_hidden()
                        .cursor_pointer()
                        .bg(theme.bg_header)
                        .hover(move |s| s.bg(theme.bg_hover))
                        .border_r_1()
                        .border_color(if is_frozen {
                            theme.border_focus
                        } else {
                            theme.border
                        })
                        .on_click(cx.listener(move |this, _ev, _w, cx| {
                            this.toggle_sort(col_idx, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &gpui::MouseDownEvent, _w, cx| {
                                cx.stop_propagation();
                                this.open_header_context_menu(col_idx, ev.position, cx);
                            }),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(px(0.0))
                                .justify_center()
                                .overflow_hidden()
                                .child(
                                    h_flex()
                                        .gap(px(4.0))
                                        .w_full()
                                        .overflow_hidden()
                                        .child(if is_pk {
                                            icon(DbxIcon::Key, 11.0, theme.warning).into_any_element()
                                        } else {
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child("#")
                                                .into_any_element()
                                        })
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .whitespace_nowrap()
                                                .overflow_hidden()
                                                .child(col_name),
                                        ),
                                )
                                .when(!col_type.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .pl(px(14.0))
                                            .text_size(px(10.0))
                                            .text_color(theme.text_muted)
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .child(col_type),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(if sort_active {
                                    theme.accent
                                } else {
                                    theme.text_muted
                                })
                                .flex_shrink_0()
                                .child(sort_glyph),
                        ),
                );
            }

            let list_result = result.clone();
            let list_indices = self.visible_row_indices.clone();
            let list_inserted = self.inserted_rows.clone();
            let list_deleted = self.deleted_rows.clone();
            let list_cols = visible_cols.clone();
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
                                let mut row_el = h_flex()
                                    .h(px(28.0))
                                    .w_full()
                                    .bg(theme.success_bg)
                                    .border_b_1()
                                    .border_color(theme.success)
                                    .child(
                                        div()
                                            .w(px(ROW_NUM_COL_WIDTH))
                                            .h_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .border_r_1()
                                            .border_color(theme.border_subtle)
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(theme.success)
                                            .child(format!("+{}", ins_idx + 1)),
                                    );

                                for &(col_idx, is_frozen) in &list_cols {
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

                                    row_el = row_el.child(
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
                                                    .border_color(theme.border_focus)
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
                                                let cmd = ev.modifiers().platform || ev.modifiers().control;
                                                let _ = weak.update(cx, |grid, cx| {
                                                    window.focus(&grid.focus_handle, cx);
                                                    if clicks >= 2 {
                                                        grid.begin_inline_edit(rk, col_idx, window, cx);
                                                    } else {
                                                        grid.select_cell_with_modifiers(rk, col_idx, shift, cmd);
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
                                            .child(text),
                                    );
                                }
                                return row_el;
                            }

                            let existing_vis = vis_idx - list_inserted.len();
                            let orig_row_idx = list_indices[existing_vis];
                            let is_deleted = list_deleted.contains(&orig_row_idx);
                            let row_selected = matches!(
                                selected_cell,
                                Some((GridRowKey::Existing(r), _)) if r == orig_row_idx
                            );
                            let row_bg = if is_deleted {
                                theme.danger_bg
                            } else if row_selected {
                                theme.bg_selected
                            } else if existing_vis % 2 == 0 {
                                theme.bg_surface
                            } else {
                                theme.bg_row_alt
                            };

                            let weak_rn = grid_entity.clone();
                            let mut row_el = h_flex()
                                .h(px(28.0))
                                .w_full()
                                .bg(row_bg)
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    div()
                                        .id(("grid-rn", orig_row_idx))
                                        .w(px(ROW_NUM_COL_WIDTH))
                                        .h_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .border_r_1()
                                        .border_color(theme.border_subtle)
                                        .cursor_pointer()
                                        .text_xs()
                                        .text_color(if is_deleted {
                                            theme.danger
                                        } else {
                                            theme.text_muted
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
                                            format!("−{}", orig_row_idx + 1)
                                        } else {
                                            format!("{}", orig_row_idx + 1)
                                        }),
                                );

                            if let Some(row) = list_result.rows.get(orig_row_idx) {
                                let rk = GridRowKey::Existing(orig_row_idx);
                                for &(col_idx, is_frozen) in &list_cols {
                                    let col_w = list_widths
                                        .get(col_idx)
                                        .copied()
                                        .unwrap_or(DEFAULT_COL_WIDTH);
                                    let staged = list_staged.get(&(orig_row_idx, col_idx));
                                    let raw_val = row.get(col_idx);
                                    let is_number =
                                        matches!(raw_val, Some(serde_json::Value::Number(_)));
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

                                    row_el = row_el.child(
                                        div()
                                            .id(("grid-cell", orig_row_idx * 4096 + col_idx))
                                            .w(px(col_w))
                                            .h_full()
                                            .flex()
                                            .items_center()
                                            .when(is_number, |el| el.justify_end())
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
                                            .when(is_modified && !is_deleted, |el| {
                                                el.bg(theme.warning_bg)
                                            })
                                            .when(is_selected, |el| el.bg(theme.bg_selected))
                                            .when(is_focus, |el| {
                                                el.border_1().border_color(theme.border_focus)
                                            })
                                            .text_xs()
                                            .font_family("Menlo")
                                            .text_color(if is_deleted {
                                                theme.danger
                                            } else if is_modified {
                                                theme.warning
                                            } else if is_null {
                                                theme.text_null
                                            } else if let Some(tc) = type_color {
                                                tc
                                            } else {
                                                theme.text_primary
                                            })
                                            .cursor_pointer()
                                            .on_click(move |ev, window, cx| {
                                                let click_count = ev.click_count();
                                                let shift = ev.modifiers().shift;
                                                let cmd = ev.modifiers().platform || ev.modifiers().control;
                                                let _ = weak.update(cx, |grid, cx| {
                                                    window.focus(&grid.focus_handle, cx);
                                                    if click_count >= 2 {
                                                        grid.begin_inline_edit(rk, col_idx, window, cx);
                                                    } else {
                                                        grid.select_cell_with_modifiers(rk, col_idx, shift, cmd);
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
                                            .child(text),
                                    );
                                }
                            }
                            row_el
                        })
                        .collect()
                },
            )
            .track_scroll(&self.scroll_handle)
            .flex_1()
            .w_full();

            v_flex()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .overflow_hidden()
                .child(header_row)
                .child(rows_list)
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

        // 9. Footer Bar (Row count, COUNT(*), Selection Stats, Pagination, Freeze, Multi-format Export)
        let stats_badge = self.selection_stats().map(|(cells, _nums, numeric)| {
            if let Some((sum, avg, min_v, max_v)) = numeric {
                format!("{cells} cells • Sum {sum:.2} • Avg {avg:.2} • Min {min_v:.2} • Max {max_v:.2}")
            } else {
                format!("{cells} cells selected")
            }
        });
        let count_label = if let Some(exact) = self.exact_row_count {
            format!("{visible_existing_count}/{exact} rows • {total_cols} cols • {} ms", result.execution_time_ms)
        } else {
            format!("{visible_existing_count}/{total_row_count} rows • {total_cols} cols • {} ms", result.execution_time_ms)
        };
        let current_page = (self.server_page_offset / self.server_page_size.max(1)) + 1;

        let grid_footer = h_flex()
            .h(px(30.0))
            .w_full()
            .px(px(10.0))
            .gap(px(8.0))
            .bg(theme.bg_header)
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .whitespace_nowrap()
                    .child(count_label),
            )
            .when(is_table_scoped, |el| {
                el.child(toolbar_button("grid-count-btn", "COUNT(*)", &theme).on_click(
                    cx.listener(|this, _ev, _w, cx| {
                        let w = this.where_input.read(cx).value().trim().to_string();
                        cx.emit(DataGridEvent::RequestExactCount { where_clause: w });
                    }),
                ))
            })
            .when_some(stats_badge, |el, s| el.child(badge(s, &theme)))
            .child(div().flex_1())
            .when(is_table_scoped, |el| {
                el.child(
                    toolbar_button("grid-page-prev", "◀", &theme).on_click(cx.listener(
                        |this, _ev, _w, cx| {
                            if this.server_page_offset > 0 {
                                this.server_page_offset = this
                                    .server_page_offset
                                    .saturating_sub(this.server_page_size);
                                this.emit_server_query(cx);
                            }
                        },
                    )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(format!("P{current_page} ({})", self.server_page_size)),
                )
                .child(
                    toolbar_button("grid-page-next", "▶", &theme).on_click(cx.listener(
                        |this, _ev, _w, cx| {
                            this.server_page_offset += this.server_page_size;
                            this.emit_server_query(cx);
                        },
                    )),
                )
            })
            .child(
                toolbar_button("grid-freeze-toggle", format!("Freeze {}", self.frozen_cols), &theme)
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.frozen_cols = (this.frozen_cols + 1) % 3;
                        this.horizontal_col_offset = 0;
                        cx.notify();
                    })),
            )
            .child(
                toolbar_button("grid-copy-active-fmt", format!("Copy {}", self.copy_format.label()), &theme)
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.copy_visible_formatted(this.copy_format, cx);
                    })),
            )
            .child(
                h_flex()
                    .id("grid-export-menu-btn")
                    .px(px(7.0))
                    .py(px(3.0))
                    .gap(px(4.0))
                    .rounded(theme.r_sm())
                    .cursor_pointer()
                    .bg(if self.show_export_menu { theme.bg_selected } else { theme.bg_header })
                    .hover(move |s| s.bg(theme.bg_hover))
                    .text_xs()
                    .text_color(theme.text_primary)
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.show_export_menu = !this.show_export_menu;
                        this.show_column_layout = false;
                        cx.notify();
                    }))
                    .child(icon(DbxIcon::Download, 11.0, theme.text_secondary))
                    .child("Export ▾"),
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
            .size_full()
            .bg(theme.bg_surface)
            .child(grid_toolbar)
            .children(server_query_bar)
            .children(dml_feedback_banner)
            .child(
                h_flex()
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
            .children(export_popover)
            .children(floating_cell_editor)
            .children(ctx_menu_overlay)
            .into_any_element()
    }
}
