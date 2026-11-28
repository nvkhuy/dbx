use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, h_flex,
    highlight_sql_line, icon, primary_button, toolbar_button, v_flex,
};
use dbx_types::types::QueryResult;
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    SharedString, StyledText, Subscription, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};

const ROW_NUM_COL_WIDTH: f32 = 52.0;
const DEFAULT_COL_WIDTH: f32 = 164.0;
const MIN_COL_WIDTH: f32 = 72.0;
const MAX_COL_WIDTH: f32 = 480.0;
const HORIZONTAL_WINDOW_COLS: usize = 10;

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
}

#[derive(Clone, Debug)]
pub enum DataGridEvent {
    CommitDml(Vec<String>),
    Refresh,
    Notification(String),
}

/// Full CRUD 2D Virtualized & Editable DataGrid over zero-copy `Arc<QueryResult>`:
/// - Vertical virtualization via GPUI `uniform_list` + Horizontal column windowing & Frozen columns
/// - Keyboard cell navigation (`↑`/`↓`/`←`/`→` + `Enter` to edit)
/// - Full staged CRUD: `UPDATE` cells, `+ Add Row` (`INSERT`), `Delete Row` (`DELETE`)
/// - Dialect-safe Postgres (`::jsonb`, `::uuid`, `::timestamptz`) / MySQL / SQLite DML preview & commit
/// - Native macOS Save dialog export (CSV / JSON) + clipboard copy
pub struct DataGridView {
    theme: DbxTheme,
    focus_handle: FocusHandle,
    result: Option<Arc<QueryResult>>,
    error: Option<SharedString>,
    loading: bool,

    // Table metadata for DML generation
    edit_context: EditableTableContext,

    // 2D virtualization & layout state
    col_widths: Vec<f32>,
    frozen_cols: usize,
    horizontal_col_offset: usize,
    scroll_handle: UniformListScrollHandle,

    // Filter & sort over row indices (zero-copy over `Arc<QueryResult>`)
    filter_input: Entity<TextFieldView>,
    _filter_sub: Subscription,
    filter_text: String,
    sort_col: Option<(usize, SortDirection)>,
    visible_row_indices: Vec<usize>,

    // Selection & full CRUD staging
    selected_cell: Option<(GridRowKey, usize)>,
    editing_cell: Option<(GridRowKey, usize)>,
    cell_editor: Entity<TextFieldView>,
    _cell_editor_sub: Subscription,
    staged_edits: HashMap<(usize, usize), PendingCellValue>,
    inserted_rows: Vec<Vec<PendingCellValue>>,
    deleted_rows: HashSet<usize>,
    show_dml_preview: bool,
    committing: bool,
    dml_feedback: Option<(bool, SharedString)>,
    executed_sql: Option<SharedString>,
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
            TextFieldView::new("grid-filter-input", "Filter visible rows...", theme, cx)
        });
        let _filter_sub = cx.subscribe(&filter_input, |this, _input, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(text) = ev {
                this.filter_text = text.clone();
                this.recompute_visible_rows();
                cx.notify();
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
            col_widths: Vec::new(),
            frozen_cols: 1,
            horizontal_col_offset: 0,
            scroll_handle: UniformListScrollHandle::new(),
            filter_input,
            _filter_sub,
            filter_text: String::new(),
            sort_col: None,
            visible_row_indices: Vec::new(),
            selected_cell: None,
            editing_cell: None,
            cell_editor,
            _cell_editor_sub,
            staged_edits: HashMap::new(),
            inserted_rows: Vec::new(),
            deleted_rows: HashSet::new(),
            show_dml_preview: false,
            committing: false,
            dml_feedback: None,
            executed_sql: None,
        }
    }

    pub fn set_executed_sql(&mut self, sql: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.executed_sql = Some(sql.into());
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.filter_input.update(cx, |f, cx| f.set_theme(theme, cx));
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
        self.editing_cell = None;
        self.staged_edits.clear();
        self.inserted_rows.clear();
        self.deleted_rows.clear();
        self.show_dml_preview = false;
        self.committing = false;
        self.sort_col = None;
        self.horizontal_col_offset = 0;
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

    pub fn clear_staged_edits(&mut self, cx: &mut Context<Self>) {
        self.staged_edits.clear();
        self.inserted_rows.clear();
        self.deleted_rows.clear();
        self.editing_cell = None;
        self.show_dml_preview = false;
        self.committing = false;
        self.dml_feedback = None;
        cx.notify();
    }

    fn add_new_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(result) = &self.result else {
            return;
        };
        if result.columns.is_empty() {
            return;
        }
        let col_count = result.columns.len();
        self.inserted_rows.push(vec![PendingCellValue::Null; col_count]);
        let new_idx = self.inserted_rows.len() - 1;
        let first_editable_col = if col_count > 1 && result.columns[0].eq_ignore_ascii_case("id") {
            1
        } else {
            0
        };
        self.begin_inline_edit(GridRowKey::Inserted(new_idx), first_editable_col, window, cx);
    }

    fn toggle_delete_selected_row(&mut self, cx: &mut Context<Self>) {
        let Some((row_key, _)) = self.selected_cell else {
            return;
        };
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
                    self.editing_cell = None;
                }
            }
        }
        cx.notify();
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

    #[allow(dead_code)]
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

        self.selected_cell = Some((row_key, col_idx));
        self.editing_cell = Some((row_key, col_idx));
        self.cell_editor.update(cx, |ed, cx| {
            ed.set_value(initial, cx);
            ed.focus(window, cx);
        });
        cx.notify();
    }

    fn commit_inline_edit(&mut self, new_value: PendingCellValue, cx: &mut Context<Self>) {
        if let Some((row_key, col_idx)) = self.editing_cell.take() {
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

    fn on_grid_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing_cell.is_some() {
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

        match ev.keystroke.key.as_str() {
            "down" => {
                let next = (cur_row + 1).min(total_visual_rows.saturating_sub(1));
                if let Some(rk) = key_for_visual(next) {
                    self.selected_cell = Some((rk, cur_col));
                    self.scroll_handle
                        .scroll_to_item(next, gpui::ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "up" => {
                let prev = cur_row.saturating_sub(1);
                if let Some(rk) = key_for_visual(prev) {
                    self.selected_cell = Some((rk, cur_col));
                    self.scroll_handle
                        .scroll_to_item(prev, gpui::ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            "right" => {
                let next_c = (cur_col + 1).min(total_cols.saturating_sub(1));
                if let Some(rk) = key_for_visual(cur_row) {
                    self.selected_cell = Some((rk, next_c));
                    cx.notify();
                }
            }
            "left" => {
                let prev_c = cur_col.saturating_sub(1);
                if let Some(rk) = key_for_visual(cur_row) {
                    self.selected_cell = Some((rk, prev_c));
                    cx.notify();
                }
            }
            "enter" => {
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
                if val.is_null() {
                    Some(format!("{} IS NULL", quote_ident(col_name)))
                } else {
                    Some(format!(
                        "{} = {}",
                        quote_ident(col_name),
                        format_json_sql_literal(val, col_type)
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

        let table_ident = match self.edit_context.schema.as_deref() {
            Some(schema) if !schema.is_empty() && schema != "main" => {
                format!("{}.{}", quote_ident(schema), quote_ident(table))
            }
            _ => quote_ident(table),
        };

        let mut statements = Vec::new();

        // 1. Staged INSERT rows (skip columns left NULL if the column is an auto-increment `id`)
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
                cols.push(quote_ident(col_name));
                vals.push(format_pending_sql_literal(cell, None, col_type));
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

        // 2. Staged UPDATE cells (skip rows marked for deletion)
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
                    let literal = format_pending_sql_literal(val, orig_val, col_type);
                    Some(format!("{} = {}", quote_ident(col_name), literal))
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

        // 3. Staged DELETE rows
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

    fn build_csv_string(&self) -> Option<String> {
        let result = self.result.as_ref()?;
        let mut out = String::new();
        out.push_str(
            &result
                .columns
                .iter()
                .map(|c| csv_escape(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
        for &row_idx in &self.visible_row_indices {
            if let Some(row) = result.rows.get(row_idx) {
                let line = row
                    .iter()
                    .enumerate()
                    .map(|(col_idx, val)| {
                        csv_escape(&self.effective_existing_cell_text(row_idx, col_idx, val))
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                out.push_str(&line);
                out.push('\n');
            }
        }
        Some(out)
    }

    fn build_json_string(&self) -> Option<String> {
        let result = self.result.as_ref()?;
        let rows: Vec<serde_json::Map<String, serde_json::Value>> = self
            .visible_row_indices
            .iter()
            .filter_map(|&row_idx| {
                let row = result.rows.get(row_idx)?;
                let mut obj = serde_json::Map::new();
                for (col_idx, col_name) in result.columns.iter().enumerate() {
                    let val = match self.staged_edits.get(&(row_idx, col_idx)) {
                        Some(PendingCellValue::Null) => serde_json::Value::Null,
                        Some(PendingCellValue::Text(t)) => serde_json::Value::String(t.clone()),
                        None => row.get(col_idx).cloned().unwrap_or(serde_json::Value::Null),
                    };
                    obj.insert(col_name.clone(), val);
                }
                Some(obj)
            })
            .collect();
        serde_json::to_string_pretty(&rows).ok()
    }

    fn export_to_file(&self, ext: &'static str, content: String, cx: &mut Context<Self>) {
        let default_dir = std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|h| h.join("Downloads"))
            .unwrap_or_else(|| PathBuf::from("."));
        let base = self
            .edit_context
            .table_name
            .as_deref()
            .unwrap_or("query_result");
        let suggested = format!("{base}.{ext}");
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

    fn copy_visible_as_csv(&self, cx: &mut Context<Self>) {
        if let Some(csv) = self.build_csv_string() {
            cx.write_to_clipboard(ClipboardItem::new_string(csv));
            cx.emit(DataGridEvent::Notification(format!(
                "Copied {} rows as CSV to clipboard",
                self.visible_row_indices.len()
            )));
        }
    }

    fn copy_visible_as_json(&self, cx: &mut Context<Self>) {
        if let Some(json) = self.build_json_string() {
            cx.write_to_clipboard(ClipboardItem::new_string(json));
            cx.emit(DataGridEvent::Notification(format!(
                "Copied {} rows as JSON to clipboard",
                self.visible_row_indices.len()
            )));
        }
    }

    fn visible_column_indices(&self, total_cols: usize) -> Vec<(usize, bool)> {
        let frozen = self.frozen_cols.min(total_cols);
        let mut cols = Vec::new();
        for c in 0..frozen {
            cols.push((c, true));
        }
        let scrollable_start = (frozen + self.horizontal_col_offset).min(total_cols);
        let scrollable_end = (scrollable_start + HORIZONTAL_WINDOW_COLS).min(total_cols);
        for c in scrollable_start..scrollable_end {
            cols.push((c, false));
        }
        cols
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn sql_type_cast_suffix(col_type: Option<&str>) -> &'static str {
    match col_type.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("jsonb") => "::jsonb",
        Some("json") => "::json",
        Some("uuid") => "::uuid",
        Some("timestamptz") | Some("timestamp with time zone") => "::timestamptz",
        _ => "",
    }
}

fn format_json_sql_literal(value: &serde_json::Value, col_type: Option<&str>) -> String {
    let cast = sql_type_cast_suffix(col_type);
    match value {
        serde_json::Value::Null => "NULL".to_string(),
        serde_json::Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => format!("'{}'{cast}", s.replace('\'', "''")),
        other => format!("'{}'{cast}", other.to_string().replace('\'', "''")),
    }
}

fn format_pending_sql_literal(
    pending: &PendingCellValue,
    original: Option<&serde_json::Value>,
    col_type: Option<&str>,
) -> String {
    let cast = sql_type_cast_suffix(col_type);
    let numeric_type = col_type
        .map(|t| {
            let l = t.to_ascii_lowercase();
            l.contains("int")
                || l.contains("num")
                || l.contains("dec")
                || l.contains("float")
                || l.contains("real")
                || l.contains("double")
        })
        .unwrap_or(false);

    match pending {
        PendingCellValue::Null => "NULL".to_string(),
        PendingCellValue::Text(s) => {
            if cast.is_empty()
                && (numeric_type || matches!(original, Some(serde_json::Value::Number(_))))
                && (s.trim().parse::<i64>().is_ok() || s.trim().parse::<f64>().is_ok())
            {
                s.trim().to_string()
            } else {
                format!("'{}'{cast}", s.replace('\'', "''"))
            }
        }
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dml_literals_and_csv_safely() {
        assert_eq!(
            format_pending_sql_literal(
                &PendingCellValue::Text("O'Reilly".to_string()),
                Some(&serde_json::json!("old")),
                Some("text")
            ),
            "'O''Reilly'"
        );
        assert_eq!(
            format_pending_sql_literal(
                &PendingCellValue::Text("42".to_string()),
                Some(&serde_json::json!(10)),
                Some("int4")
            ),
            "42"
        );
        assert_eq!(
            format_pending_sql_literal(
                &PendingCellValue::Text("{\"status\":\"ok\"}".to_string()),
                Some(&serde_json::json!({"status": "old"})),
                Some("jsonb")
            ),
            "'{\"status\":\"ok\"}'::jsonb"
        );
        assert_eq!(
            format_pending_sql_literal(
                &PendingCellValue::Null,
                Some(&serde_json::json!("x")),
                Some("text")
            ),
            "NULL"
        );
        assert_eq!(csv_escape("hello, \"world\""), "\"hello, \"\"world\"\"\"");
    }
}

impl Render for DataGridView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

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
                        .child("Executing query directly on dbx-core (Tokio)..."),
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
                        .rounded(px(6.0))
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
                        .child("Press Cmd+Enter (statement at cursor) or Shift+Cmd+Enter (all)"),
                )
                .into_any_element();
        };

        let total_cols = result.columns.len();
        let visible_cols = self.visible_column_indices(total_cols);
        let visible_existing_count = self.visible_row_indices.len();
        let inserted_count = self.inserted_rows.len();
        let total_visual_rows = inserted_count + visible_existing_count;
        let total_row_count = result.rows.len();
        let pending_count = self.total_pending_changes();
        let max_h_offset = total_cols.saturating_sub(self.frozen_cols + HORIZONTAL_WINDOW_COLS);

        // 1. Clean DBX-main DataGrid Toolbar (flat ghost controls, WHERE filter, Refresh, + Add Row, Delete, Commit/Rollback)
        let ghost_action = |id: &'static str, ic: DbxIcon, label: &'static str, tint: gpui::Rgba, muted: bool| {
            h_flex()
                .id(id)
                .h(px(26.0))
                .px(px(7.0))
                .gap(px(4.0))
                .rounded(px(5.0))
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

        let grid_toolbar = h_flex()
            .h(px(36.0))
            .px(px(10.0))
            .gap(px(6.0))
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_secondary)
                    .whitespace_nowrap()
                    .child("All rows"),
            )
            .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            .child(
                h_flex()
                    .flex_1()
                    .max_w(px(320.0))
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.info)
                            .whitespace_nowrap()
                            .child("WHERE"),
                    )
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
                ghost_action("grid-refresh", DbxIcon::Refresh, "Refresh", theme.text_secondary, false)
                    .on_click(cx.listener(|_this, _ev, _window, cx| {
                        cx.emit(DataGridEvent::Refresh);
                    })),
            )
            .child(
                ghost_action("grid-add-row", DbxIcon::Plus, "Add Row", theme.text_primary, false)
                    .on_click(cx.listener(|this, _ev, window, cx| {
                        this.add_new_row(window, cx);
                    })),
            )
            .child(
                ghost_action(
                    "grid-delete-row",
                    DbxIcon::Trash,
                    if selected_is_deleted { "Undo Del" } else { "Delete Row" },
                    theme.danger,
                    !has_selected_row,
                )
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    if this.selected_cell.is_some() {
                        this.toggle_delete_selected_row(cx);
                    }
                })),
            )
            .child(
                h_flex()
                    .id("grid-dml-preview")
                    .h(px(26.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(if self.show_dml_preview {
                        theme.bg_selected
                    } else if pending_count > 0 {
                        theme.bg_elevated
                    } else {
                        theme.bg_surface
                    })
                    .hover(move |s| s.bg(theme.bg_hover))
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if pending_count > 0 || self.show_dml_preview {
                        theme.accent
                    } else {
                        theme.text_muted
                    })
                    .whitespace_nowrap()
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.show_dml_preview = !this.show_dml_preview;
                        cx.notify();
                    }))
                    .child(icon(
                        DbxIcon::Code,
                        12.0,
                        if pending_count > 0 || self.show_dml_preview {
                            theme.accent
                        } else {
                            theme.text_muted
                        },
                    ))
                    .child("Preview SQL"),
            )
            .child(
                h_flex()
                    .id("grid-commit-dml")
                    .h(px(26.0))
                    .px(px(9.0))
                    .gap(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(if pending_count > 0 {
                        theme.accent
                    } else {
                        theme.bg_selected
                    })
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(if pending_count > 0 {
                        gpui::rgb(0xffffff)
                    } else {
                        theme.info
                    })
                    .whitespace_nowrap()
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        if this.committing || this.total_pending_changes() == 0 {
                            return;
                        }
                        match this.try_generate_dml_statements() {
                            Ok(stmts) if !stmts.is_empty() => {
                                this.set_committing(true, cx);
                                cx.emit(DataGridEvent::CommitDml(stmts));
                            }
                            Ok(_) => {
                                this.set_dml_error("No DML statements generated for staged edits", cx);
                            }
                            Err(err) => {
                                this.set_dml_error(err, cx);
                            }
                        }
                    }))
                    .child(icon(
                        DbxIcon::Save,
                        12.0,
                        if pending_count > 0 {
                            gpui::rgb(0xffffff)
                        } else {
                            theme.info
                        },
                    ))
                    .child(if self.committing {
                        "Committing...".to_string()
                    } else if pending_count > 0 {
                        format!("Commit ({pending_count})")
                    } else {
                        "Commit".to_string()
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
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    if this.total_pending_changes() > 0 {
                        this.clear_staged_edits(cx);
                    }
                })),
            );

        if result.columns.is_empty() {
            return v_flex()
                .size_full()
                .bg(theme.bg_surface)
                .child(grid_toolbar)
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
                .bg(if ok {
                    theme.success_bg
                } else {
                    theme.danger_bg
                })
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
                        .on_click(cx.listener(|this, _ev, _window, cx| {
                            this.dml_feedback = None;
                            cx.notify();
                        }))
                        .child("✕"),
                )
        });

        // 3. Floating Cell Editor Popover (matches DBX main Video 1: floats cleanly over grid without pushing headers!)
        let floating_cell_editor = self.editing_cell.and_then(|(rk, c)| {
            let col_name = result.columns.get(c)?.clone();
            let col_type = result.column_types.get(c).cloned().unwrap_or_default();
            let row_label = match rk {
                GridRowKey::Existing(r) => format!("Row {}", r + 1),
                GridRowKey::Inserted(i) => format!("New Row {}", i + 1),
            };
            // Position near the edited column & row cleanly
            let left_px = {
                let mut x = ROW_NUM_COL_WIDTH;
                for &(vis_c, _) in &visible_cols {
                    if vis_c == c {
                        break;
                    }
                    x += self.col_widths.get(vis_c).copied().unwrap_or(DEFAULT_COL_WIDTH);
                }
                x.clamp(24.0, 560.0)
            };
            let top_px = match rk {
                GridRowKey::Inserted(i) => 78.0 + (i as f32) * 28.0,
                GridRowKey::Existing(r) => {
                    let vis_pos = self
                        .visible_row_indices
                        .iter()
                        .position(|&orig| orig == r)
                        .unwrap_or(0);
                    (78.0 + ((self.inserted_rows.len() + vis_pos) as f32) * 28.0).min(360.0)
                }
            };

            Some(
                v_flex()
                    .id("grid-floating-cell-editor")
                    .absolute()
                    .left(px(left_px))
                    .top(px(top_px))
                    .w(px(440.0))
                    .p(px(10.0))
                    .gap(px(8.0))
                    .rounded(px(8.0))
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .on_mouse_down(gpui::MouseButton::Left, |_ev, _w, cx| cx.stop_propagation())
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
                                    .when(!col_type.is_empty(), |el| {
                                        el.child(badge(col_type, &theme))
                                    })
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(row_label),
                                    ),
                            )
                            .child(
                                div()
                                    .id("cell-edit-x")
                                    .px(px(4.0))
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .hover(move |s| s.text_color(theme.text_primary))
                                    .on_click(cx.listener(|this, _ev, _window, cx| {
                                        this.editing_cell = None;
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    )
                    .child(self.cell_editor.clone())
                    .child(
                        h_flex()
                            .justify_between()
                            .child(
                                toolbar_button("cell-edit-null", "Set NULL", &theme).on_click(
                                    cx.listener(|this, _ev, _window, cx| {
                                        this.commit_inline_edit(PendingCellValue::Null, cx);
                                    }),
                                ),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(
                                        toolbar_button("cell-edit-cancel", "Cancel (Esc)", &theme)
                                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                                this.editing_cell = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        primary_button("cell-edit-apply", "Save (↵)", &theme)
                                            .on_click(cx.listener(|this, _ev, _window, cx| {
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

        // 4. Bottom Staged DML Preview Pane (matches DBX main Video 1: sits below footer bar!)
        let dml_preview_bottom = if self.show_dml_preview {
            let stmts = self.generate_dml_statements();
            let mut box_el = v_flex()
                .h(px(110.0))
                .w_full()
                .p(px(10.0))
                .gap(px(4.0))
                .bg(theme.bg_surface)
                .border_t_1()
                .border_color(theme.border)
                .font_family("Menlo")
                .overflow_hidden();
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

        // 5. Crisp 2-Row Column Headers (exact DBX main layout: Name + Sort on line 1, Data Type on line 2, zero mid-word wrapping)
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
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.toggle_sort(col_idx, cx);
                    }))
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

        // 6. Virtualized Rows (inserted draft rows first, then filtered/sorted existing rows)
        let list_result = result.clone();
        let list_indices = self.visible_row_indices.clone();
        let list_inserted = self.inserted_rows.clone();
        let list_deleted = self.deleted_rows.clone();
        let list_cols = visible_cols.clone();
        let list_widths = self.col_widths.clone();
        let list_staged = self.staged_edits.clone();
        let selected_cell = self.selected_cell;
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
                                let is_selected = selected_cell == Some((rk, col_idx));
                                let weak = grid_entity.clone();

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
                                            let _ = weak.update(cx, |grid, cx| {
                                                window.focus(&grid.focus_handle, cx);
                                                if clicks >= 2 {
                                                    grid.begin_inline_edit(rk, col_idx, window, cx);
                                                } else {
                                                    grid.selected_cell = Some((rk, col_idx));
                                                    cx.notify();
                                                }
                                            });
                                        })
                                        .child(text),
                                );
                            }
                            return row_el;
                        }

                        // Existing row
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

                        let mut row_el = h_flex()
                            .h(px(28.0))
                            .w_full()
                            .bg(row_bg)
                            .border_b_1()
                            .border_color(theme.border_subtle)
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
                                    .text_color(if is_deleted {
                                        theme.danger
                                    } else {
                                        theme.text_muted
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
                                let is_selected = selected_cell == Some((rk, col_idx));
                                let weak = grid_entity.clone();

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
                                            el.bg(theme.success_bg)
                                        })
                                        .when(is_selected, |el| {
                                            el.border_1().border_color(theme.border_focus)
                                        })
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(if is_deleted {
                                            theme.danger
                                        } else if is_modified {
                                            theme.success
                                        } else if is_null {
                                            theme.text_null
                                        } else {
                                            theme.text_primary
                                        })
                                        .cursor_pointer()
                                        .on_click(move |ev, window, cx| {
                                            let click_count = ev.click_count();
                                            let _ = weak.update(cx, |grid, cx| {
                                                window.focus(&grid.focus_handle, cx);
                                                if click_count >= 2 {
                                                    grid.begin_inline_edit(rk, col_idx, window, cx);
                                                } else {
                                                    grid.selected_cell = Some((rk, col_idx));
                                                    cx.notify();
                                                }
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

        // 7. Cell Detail Inspector Bar (shown when a cell is selected)
        let inspector = selected_cell.and_then(|(rk, c)| {
            let col_name = result.columns.get(c)?;
            let (row_tag, full) = match rk {
                GridRowKey::Existing(r) => {
                    let orig_val = result.rows.get(r)?.get(c)?;
                    (format!("R{}", r + 1), self.effective_existing_cell_text(r, c, orig_val))
                }
                GridRowKey::Inserted(i) => {
                    let val = match self.inserted_rows.get(i)?.get(c)? {
                        PendingCellValue::Null => "NULL".to_string(),
                        PendingCellValue::Text(s) => s.clone(),
                    };
                    (format!("NEW {}", i + 1), val)
                }
            };
            let copy_val = full.clone();
            Some(
                h_flex()
                    .h(px(26.0))
                    .px(px(10.0))
                    .gap(px(8.0))
                    .bg(theme.bg_header)
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .overflow_hidden()
                    .child(badge(format!("{row_tag} • {col_name}"), &theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_xs()
                            .font_family("Menlo")
                            .text_color(theme.text_primary)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(full),
                    )
                    .child(
                        toolbar_button("grid-copy-cell", "Copy Cell", &theme).on_click(
                            cx.listener(move |_this, _ev, _window, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_val.clone()));
                                cx.emit(DataGridEvent::Notification(
                                    "Copied cell value to clipboard".to_string(),
                                ));
                            }),
                        ),
                    ),
            )
        });

        // 8. DBX-main Bottom Pagination & Export Summary Bar
        let sql_summary = self
            .executed_sql
            .as_ref()
            .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let sql_empty = sql_summary.is_empty();
        let sql_copy = sql_summary.clone();
        let grid_footer = h_flex()
            .h(px(28.0))
            .w_full()
            .px(px(10.0))
            .gap(px(10.0))
            .bg(theme.bg_header)
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .whitespace_nowrap()
                    .child(if visible_existing_count == total_row_count {
                        format!(
                            "Total {total_row_count} rows  •  {total_cols} columns  •  {} ms",
                            result.execution_time_ms
                        )
                    } else {
                        format!(
                            "Showing {visible_existing_count}/{total_row_count} rows  •  {total_cols} columns  •  {} ms",
                            result.execution_time_ms
                        )
                    }),
            )
            .when(!sql_empty, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_xs()
                        .font_family("Menlo")
                        .text_color(theme.text_muted)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(sql_summary),
                )
                .child(
                    div()
                        .id("grid-copy-sql")
                        .p(px(2.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |_this, _ev, _window, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(sql_copy.clone()));
                            cx.emit(DataGridEvent::Notification("Copied SQL".to_string()));
                        }))
                        .child(icon(DbxIcon::Copy, 11.0, theme.text_muted)),
                )
            })
            .when(sql_empty, |el| el.child(div().flex_1()))
            .child(
                toolbar_button(
                    "grid-freeze-toggle",
                    format!("Freeze {}", self.frozen_cols),
                    &theme,
                )
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    this.frozen_cols = (this.frozen_cols + 1) % 3;
                    this.horizontal_col_offset = 0;
                    cx.notify();
                })),
            )
            .child(
                toolbar_button("grid-copy-csv", "Copy CSV", &theme).on_click(cx.listener(
                    |this, _ev, _window, cx| {
                        this.copy_visible_as_csv(cx);
                    },
                )),
            )
            .child(
                toolbar_button("grid-copy-json", "JSON", &theme).on_click(cx.listener(
                    |this, _ev, _window, cx| {
                        this.copy_visible_as_json(cx);
                    },
                )),
            )
            .child(
                h_flex()
                    .id("grid-export-csv")
                    .px(px(7.0))
                    .py(px(2.0))
                    .gap(px(4.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.bg_hover))
                    .text_xs()
                    .text_color(theme.text_primary)
                    .whitespace_nowrap()
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        if let Some(csv) = this.build_csv_string() {
                            this.export_to_file("csv", csv, cx);
                        }
                    }))
                    .child(icon(DbxIcon::Download, 11.0, theme.text_secondary))
                    .child("Export"),
            );

        v_flex()
            .id("dbx-data-grid-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_grid_key_down))
            .size_full()
            .bg(theme.bg_surface)
            .child(grid_toolbar)
            .children(dml_feedback_banner)
            .child(header_row)
            .child(
                v_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .child(rows_list),
            )
            .children(inspector)
            .child(grid_footer)
            .children(dml_preview_bottom)
            .children(floating_cell_editor)
            .into_any_element()
    }
}
