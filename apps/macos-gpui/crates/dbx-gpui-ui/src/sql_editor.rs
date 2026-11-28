use std::collections::HashMap;

use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, SharedString, StyledText, Subscription, Window, div, prelude::*, px,
};

use crate::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, h_flex, icon,
    sql_syntax::{SQL_FUNCTIONS, SQL_KEYWORDS, format_sql, fuzzy_score, highlight_sql_line},
    toolbar_button, v_flex,
};

const MAX_UNDO_HISTORY: usize = 100;

#[derive(Clone, Debug)]
pub enum SqlEditorEvent {
    /// Execute statement at cursor (Cmd+Enter).
    RunAtCursor,
    /// Execute full script (Shift+Cmd+Enter).
    RunAll,
    /// Save current SQL snippet (Cmd+S).
    SaveSql,
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Table,
    Column,
    Keyword,
    Function,
}

impl CompletionKind {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::Table => "TBL",
            Self::Column => "COL",
            Self::Keyword => "KW",
            Self::Function => "FN",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompletionItem {
    pub label: String,
    pub detail: String,
    pub kind: CompletionKind,
}

/// Interactive multi-line native GPUI SQL editor with:
/// - GPU-accelerated SQL syntax highlighting (`StyledText::with_highlights`)
/// - Schema-aware autocomplete popup (`Ctrl+Space` or auto-triggered)
/// - Undo / Redo stack (`Cmd+Z` / `Shift+Cmd+Z`)
/// - Inline Find bar (`Cmd+F` with match count and Next/Prev jump)
/// - Native SQL Formatter (`Shift+Cmd+F`)
/// - Click-to-place cursor on any line
pub struct SqlEditorView {
    theme: DbxTheme,
    focus_handle: FocusHandle,
    text: String,
    cursor: usize,
    select_all: bool,

    // Undo / Redo history
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,

    // Inline Find bar (`Cmd+F`)
    find_open: bool,
    find_input: Entity<TextFieldView>,
    _find_sub: Subscription,
    find_matches: Vec<usize>,
    find_index: usize,

    // Schema completion catalog
    table_names: Vec<String>,
    table_columns: HashMap<String, Vec<(String, String)>>,

    // Autocomplete popup state
    completions: Vec<CompletionItem>,
    completion_index: usize,
    completion_open: bool,
}

impl EventEmitter<SqlEditorEvent> for SqlEditorView {}

impl Focusable for SqlEditorView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl SqlEditorView {
    pub fn new(initial_sql: impl Into<String>, theme: DbxTheme, cx: &mut Context<Self>) -> Self {
        let text = initial_sql.into();
        let cursor = text.len();

        let find_input = cx.new(|cx| {
            TextFieldView::new("sql-find-input", "Find in SQL (Enter for next)...", theme, cx)
                .with_monospace(true)
        });
        let _find_sub = cx.subscribe(&find_input, |this, _f, ev: &TextFieldEvent, cx| match ev {
            TextFieldEvent::Changed(q) => {
                this.recompute_find_matches(q);
                this.jump_to_current_match();
                cx.notify();
            }
            TextFieldEvent::Submit(_) => {
                this.find_next(cx);
            }
            TextFieldEvent::Cancel => {
                this.find_open = false;
                cx.notify();
            }
        });

        Self {
            theme,
            focus_handle: cx.focus_handle(),
            text,
            cursor,
            select_all: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            find_open: false,
            find_input,
            _find_sub,
            find_matches: Vec::new(),
            find_index: 0,
            table_names: Vec::new(),
            table_columns: HashMap::new(),
            completions: Vec::new(),
            completion_index: 0,
            completion_open: false,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.find_input.update(cx, |f, cx| f.set_theme(theme, cx));
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor_byte_offset(&self) -> usize {
        self.cursor
    }

    pub fn set_text(&mut self, sql: impl Into<String>, cx: &mut Context<Self>) {
        self.push_undo();
        self.text = sql.into();
        self.cursor = self.text.len();
        self.select_all = false;
        self.completion_open = false;
        cx.notify();
    }

    pub fn format_current_sql(&mut self, cx: &mut Context<Self>) {
        let formatted = format_sql(&self.text);
        if formatted != self.text {
            self.push_undo();
            self.text = formatted;
            self.cursor = self.text.len();
            self.select_all = false;
            self.completion_open = false;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = true;
        self.find_input.update(cx, |f, cx| f.focus(window, cx));
        let query = self.find_input.read(cx).value().to_string();
        self.recompute_find_matches(&query);
        cx.notify();
    }

    pub fn set_schema_tables(&mut self, tables: Vec<String>, cx: &mut Context<Self>) {
        self.table_names = tables;
        cx.notify();
    }

    pub fn set_table_columns(
        &mut self,
        table: String,
        columns: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        self.table_columns.insert(table.to_ascii_lowercase(), columns);
        cx.notify();
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((self.text.clone(), self.cursor));
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some((prev_text, prev_cursor)) = self.undo_stack.pop() {
            self.redo_stack.push((self.text.clone(), self.cursor));
            self.text = prev_text;
            self.cursor = prev_cursor.min(self.text.len());
            self.select_all = false;
            self.completion_open = false;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some((next_text, next_cursor)) = self.redo_stack.pop() {
            self.undo_stack.push((self.text.clone(), self.cursor));
            self.text = next_text;
            self.cursor = next_cursor.min(self.text.len());
            self.select_all = false;
            self.completion_open = false;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
        }
    }

    fn recompute_find_matches(&mut self, query: &str) {
        self.find_matches.clear();
        self.find_index = 0;
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return;
        }
        let hay = self.text.to_ascii_lowercase();
        let mut start = 0;
        while let Some(rel) = hay[start..].find(&q) {
            let pos = start + rel;
            self.find_matches.push(pos);
            start = pos + q.len().max(1);
        }
    }

    fn jump_to_current_match(&mut self) {
        if let Some(&pos) = self.find_matches.get(self.find_index) {
            if self.text.is_char_boundary(pos) {
                self.cursor = pos;
            }
        }
    }

    fn find_next(&mut self, cx: &mut Context<Self>) {
        if !self.find_matches.is_empty() {
            self.find_index = (self.find_index + 1) % self.find_matches.len();
            self.jump_to_current_match();
            cx.notify();
        }
    }

    fn find_prev(&mut self, cx: &mut Context<Self>) {
        if !self.find_matches.is_empty() {
            self.find_index = if self.find_index == 0 {
                self.find_matches.len() - 1
            } else {
                self.find_index - 1
            };
            self.jump_to_current_match();
            cx.notify();
        }
    }

    fn prev_char_boundary(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        let mut p = pos.saturating_sub(1);
        while p > 0 && !self.text.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    fn next_char_boundary(&self, pos: usize) -> usize {
        if pos >= self.text.len() {
            return self.text.len();
        }
        let mut p = pos + 1;
        while p < self.text.len() && !self.text.is_char_boundary(p) {
            p += 1;
        }
        p
    }

    fn insert_str(&mut self, s: &str) {
        self.push_undo();
        if self.select_all {
            self.text.clear();
            self.cursor = 0;
            self.select_all = false;
        }
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    fn current_completion_context(&self) -> (usize, Option<String>, String) {
        let before = &self.text[..self.cursor];
        let mut start = self.cursor;
        for (idx, ch) in before.char_indices().rev() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                start = idx;
            } else {
                break;
            }
        }
        let prefix = self.text[start..self.cursor].to_string();

        let qualifier = if start > 0 && self.text.as_bytes()[start - 1] == b'.' {
            let mut q_start = start - 1;
            for (idx, ch) in self.text[..start - 1].char_indices().rev() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    q_start = idx;
                } else {
                    break;
                }
            }
            let raw_q = &self.text[q_start..start - 1];
            if raw_q.is_empty() {
                None
            } else {
                Some(self.resolve_table_alias(raw_q))
            }
        } else {
            None
        };

        (start, qualifier, prefix)
    }

    fn resolve_table_alias(&self, alias: &str) -> String {
        let lower_alias = alias.to_ascii_lowercase();
        if self.table_columns.contains_key(&lower_alias) {
            return lower_alias;
        }
        let tokens: Vec<&str> = self
            .text
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|t| !t.is_empty())
            .collect();
        for w in tokens.windows(3) {
            if (w[0].eq_ignore_ascii_case("FROM") || w[0].eq_ignore_ascii_case("JOIN"))
                && w[2].eq_ignore_ascii_case(alias)
            {
                return w[1].to_ascii_lowercase();
            }
        }
        for w in tokens.windows(4) {
            if (w[0].eq_ignore_ascii_case("FROM") || w[0].eq_ignore_ascii_case("JOIN"))
                && w[2].eq_ignore_ascii_case("AS")
                && w[3].eq_ignore_ascii_case(alias)
            {
                return w[1].to_ascii_lowercase();
            }
        }
        lower_alias
    }

    fn refresh_completions(&mut self, explicit: bool) {
        let (_start, qualifier, prefix) = self.current_completion_context();

        if !explicit && qualifier.is_none() && prefix.len() < 2 {
            self.completion_open = false;
            self.completions.clear();
            return;
        }

        let mut scored: Vec<(i32, CompletionItem)> = Vec::new();

        if let Some(table_key) = qualifier {
            if let Some(cols) = self.table_columns.get(&table_key) {
                for (col_name, col_type) in cols {
                    if let Some(s) = fuzzy_score(&prefix, col_name) {
                        scored.push((
                            s + 500,
                            CompletionItem {
                                label: col_name.clone(),
                                detail: format!("{table_key} • {col_type}"),
                                kind: CompletionKind::Column,
                            },
                        ));
                    }
                }
            }
        } else {
            for table in &self.table_names {
                if let Some(s) = fuzzy_score(&prefix, table) {
                    scored.push((
                        s + 400,
                        CompletionItem {
                            label: table.clone(),
                            detail: "table".to_string(),
                            kind: CompletionKind::Table,
                        },
                    ));
                }
            }
            for (table_key, cols) in &self.table_columns {
                for (col_name, col_type) in cols {
                    if let Some(s) = fuzzy_score(&prefix, col_name) {
                        scored.push((
                            s + 250,
                            CompletionItem {
                                label: col_name.clone(),
                                detail: format!("{table_key} ({col_type})"),
                                kind: CompletionKind::Column,
                            },
                        ));
                    }
                }
            }
            for &kw in SQL_KEYWORDS {
                if let Some(s) = fuzzy_score(&prefix, kw) {
                    scored.push((
                        s + 100,
                        CompletionItem {
                            label: kw.to_string(),
                            detail: "keyword".to_string(),
                            kind: CompletionKind::Keyword,
                        },
                    ));
                }
            }
            for &func in SQL_FUNCTIONS {
                if let Some(s) = fuzzy_score(&prefix, func) {
                    scored.push((
                        s + 80,
                        CompletionItem {
                            label: format!("{func}()"),
                            detail: "function".to_string(),
                            kind: CompletionKind::Function,
                        },
                    ));
                }
            }
        }

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.label.cmp(&b.1.label)));
        let mut seen = std::collections::HashSet::new();
        self.completions = scored
            .into_iter()
            .filter(|(_, item)| seen.insert(item.label.clone()))
            .take(8)
            .map(|(_, item)| item)
            .collect();
        self.completion_index = 0;
        self.completion_open = !self.completions.is_empty();
    }

    fn accept_completion(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(item) = self.completions.get(index).cloned() else {
            return;
        };
        self.push_undo();
        let (start, _qualifier, _prefix) = self.current_completion_context();
        self.text.replace_range(start..self.cursor, &item.label);
        self.cursor = start + item.label.len();
        if item.kind == CompletionKind::Function && item.label.ends_with("()") {
            self.cursor = self.cursor.saturating_sub(1);
        }
        self.completion_open = false;
        self.completions.clear();
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    fn move_vertical(&mut self, delta: isize) {
        self.select_all = false;
        let line_starts: Vec<usize> = std::iter::once(0)
            .chain(self.text.match_indices('\n').map(|(idx, _)| idx + 1))
            .collect();

        let current_line = line_starts
            .partition_point(|&start| start <= self.cursor)
            .saturating_sub(1);
        let col_chars = self.text[line_starts[current_line]..self.cursor]
            .chars()
            .count();

        let target_line = if delta < 0 {
            current_line.saturating_sub(delta.unsigned_abs())
        } else {
            (current_line + delta as usize).min(line_starts.len().saturating_sub(1))
        };

        let target_start = line_starts[target_line];
        let target_end = line_starts
            .get(target_line + 1)
            .map(|&next| next.saturating_sub(1))
            .unwrap_or(self.text.len());
        let line_slice = &self.text[target_start..target_end];

        let mut offset = 0;
        for (i, ch) in line_slice.chars().enumerate() {
            if i == col_chars {
                break;
            }
            offset += ch.len_utf8();
        }
        self.cursor = target_start + offset;
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform;
        let ctrl = ks.modifiers.control;

        // Ctrl+Space -> Explicitly open schema autocomplete
        if ctrl && ks.key == "space" {
            self.refresh_completions(true);
            cx.notify();
            return;
        }

        // Cmd+Enter / Shift+Cmd+Enter -> Run SQL
        if (cmd || ctrl) && ks.key == "enter" {
            self.completion_open = false;
            if ks.modifiers.shift {
                cx.emit(SqlEditorEvent::RunAll);
            } else {
                cx.emit(SqlEditorEvent::RunAtCursor);
            }
            return;
        }

        // Cmd+F -> Open Find bar | Shift+Cmd+F -> Format SQL
        if cmd && ks.key.eq_ignore_ascii_case("f") {
            if ks.modifiers.shift {
                self.format_current_sql(cx);
            } else {
                self.open_find(window, cx);
            }
            return;
        }

        // Cmd+Z / Shift+Cmd+Z -> Undo / Redo
        if cmd && ks.key.eq_ignore_ascii_case("z") {
            if ks.modifiers.shift {
                self.redo(cx);
            } else {
                self.undo(cx);
            }
            return;
        }

        // Cmd+S -> Save SQL
        if cmd && ks.key.eq_ignore_ascii_case("s") {
            cx.emit(SqlEditorEvent::SaveSql);
            return;
        }

        // Cmd+A / C / V / X
        if cmd && ks.key.eq_ignore_ascii_case("a") {
            self.select_all = !self.text.is_empty();
            self.cursor = self.text.len();
            cx.notify();
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("c") {
            cx.write_to_clipboard(ClipboardItem::new_string(self.text.clone()));
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard() {
                if let Some(pasted) = item.text() {
                    self.insert_str(&pasted.replace("\r\n", "\n"));
                    self.completion_open = false;
                    cx.emit(SqlEditorEvent::Changed);
                    cx.notify();
                }
            }
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("x") {
            if self.select_all {
                self.push_undo();
                cx.write_to_clipboard(ClipboardItem::new_string(self.text.clone()));
                self.text.clear();
                self.cursor = 0;
                self.select_all = false;
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            return;
        }

        if cmd || ctrl {
            return;
        }

        if self.completion_open && !self.completions.is_empty() {
            match ks.key.as_str() {
                "escape" => {
                    self.completion_open = false;
                    cx.notify();
                    return;
                }
                "down" => {
                    self.completion_index = (self.completion_index + 1) % self.completions.len();
                    cx.notify();
                    return;
                }
                "up" => {
                    self.completion_index = if self.completion_index == 0 {
                        self.completions.len() - 1
                    } else {
                        self.completion_index - 1
                    };
                    cx.notify();
                    return;
                }
                "tab" | "enter" => {
                    self.accept_completion(self.completion_index, cx);
                    return;
                }
                _ => {}
            }
        }

        match ks.key.as_str() {
            "escape" if self.find_open => {
                self.find_open = false;
                cx.notify();
            }
            "backspace" => {
                if self.select_all || self.cursor > 0 {
                    self.push_undo();
                }
                if self.select_all {
                    self.text.clear();
                    self.cursor = 0;
                    self.select_all = false;
                } else if self.cursor > 0 {
                    let prev = self.prev_char_boundary(self.cursor);
                    self.text.drain(prev..self.cursor);
                    self.cursor = prev;
                }
                self.refresh_completions(false);
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "delete" => {
                if self.select_all || self.cursor < self.text.len() {
                    self.push_undo();
                }
                if self.select_all {
                    self.text.clear();
                    self.cursor = 0;
                    self.select_all = false;
                } else if self.cursor < self.text.len() {
                    let next = self.next_char_boundary(self.cursor);
                    self.text.drain(self.cursor..next);
                }
                self.refresh_completions(false);
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "enter" => {
                self.insert_str("\n");
                self.completion_open = false;
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "tab" => {
                self.insert_str("  ");
                self.completion_open = false;
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "left" => {
                self.select_all = false;
                self.cursor = self.prev_char_boundary(self.cursor);
                self.completion_open = false;
                cx.notify();
            }
            "right" => {
                self.select_all = false;
                self.cursor = self.next_char_boundary(self.cursor);
                self.completion_open = false;
                cx.notify();
            }
            "up" => {
                self.move_vertical(-1);
                self.completion_open = false;
                cx.notify();
            }
            "down" => {
                self.move_vertical(1);
                self.completion_open = false;
                cx.notify();
            }
            "home" => {
                self.select_all = false;
                self.cursor = self.text[..self.cursor]
                    .rfind('\n')
                    .map(|idx| idx + 1)
                    .unwrap_or(0);
                self.completion_open = false;
                cx.notify();
            }
            "end" => {
                self.select_all = false;
                self.cursor = self.text[self.cursor..]
                    .find('\n')
                    .map(|rel| self.cursor + rel)
                    .unwrap_or(self.text.len());
                self.completion_open = false;
                cx.notify();
            }
            _ => {
                if let Some(ch) = &ks.key_char {
                    if !ch.is_empty() && !ch.chars().all(char::is_control) {
                        self.insert_str(ch);
                        if ch == "." || ch.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                            self.refresh_completions(ch == ".");
                        } else {
                            self.completion_open = false;
                        }
                        cx.emit(SqlEditorEvent::Changed);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn render_highlighted_slice(segment: &str, theme: &DbxTheme) -> impl IntoElement {
        if segment.is_empty() {
            return div().child(SharedString::from("")).into_any_element();
        }
        let spans = highlight_sql_line(segment, theme);
        StyledText::new(SharedString::from(segment.to_string()))
            .with_highlights(spans)
            .into_any_element()
    }
}

impl Render for SqlEditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let is_focused = self.focus_handle.is_focused(window);
        let select_all = self.select_all;

        let mut lines: Vec<(usize, &str, usize)> = Vec::new();
        let mut start = 0;
        for (line_idx, segment) in self.text.split('\n').enumerate() {
            lines.push((line_idx, segment, start));
            start += segment.len() + 1;
        }
        if lines.is_empty() {
            lines.push((0, "", 0));
        }

        let cursor = self.cursor;
        let mut active_line_idx = 0usize;
        let mut lines_container = v_flex().flex_1().py(px(8.0)).gap(px(2.0));

        for (line_idx, segment, line_start) in lines {
            let line_end = line_start + segment.len();
            let has_cursor = is_focused && cursor >= line_start && cursor <= line_end;
            if has_cursor {
                active_line_idx = line_idx;
            }

            let line_content = if has_cursor {
                let rel = cursor - line_start;
                let before = &segment[..rel];
                let after = &segment[rel..];
                h_flex()
                    .flex_1()
                    .min_h(px(19.0))
                    .when(select_all, |el| el.bg(theme.bg_selected))
                    .child(Self::render_highlighted_slice(before, &theme))
                    .child(div().w(px(2.0)).h(px(16.0)).bg(theme.border_focus))
                    .child(Self::render_highlighted_slice(after, &theme))
            } else {
                h_flex()
                    .flex_1()
                    .min_h(px(19.0))
                    .when(select_all && !segment.is_empty(), |el| {
                        el.bg(theme.bg_selected)
                    })
                    .child(if segment.is_empty() {
                        div().child(SharedString::from(" ")).into_any_element()
                    } else {
                        Self::render_highlighted_slice(segment, &theme)
                            .into_any_element()
                    })
            };

            lines_container = lines_container.child(
                h_flex()
                    .id(("sql-line", line_idx))
                    .w_full()
                    .px(px(8.0))
                    .gap(px(12.0))
                    .when(has_cursor, |el| el.bg(theme.bg_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _ev, window, cx| {
                            cx.stop_propagation();
                            window.focus(&this.focus_handle, cx);
                            this.cursor = line_end.min(this.text.len());
                            this.select_all = false;
                            this.completion_open = false;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(30.0))
                            .flex()
                            .justify_end()
                            .text_xs()
                            .text_color(if has_cursor {
                                theme.text_primary
                            } else {
                                theme.text_muted
                            })
                            .child(format!("{}", line_idx + 1)),
                    )
                    .child(line_content),
            );
        }

        // Inline Find bar (`Cmd+F`)
        let find_bar = if self.find_open {
            let match_label = if self.find_matches.is_empty() {
                "0 matches".to_string()
            } else {
                format!("{}/{}", self.find_index + 1, self.find_matches.len())
            };
            Some(
                h_flex()
                    .absolute()
                    .top(px(6.0))
                    .right(px(10.0))
                    .w(px(340.0))
                    .p(px(6.0))
                    .gap(px(6.0))
                    .rounded(px(6.0))
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .child(icon(DbxIcon::Search, 13.0, theme.text_muted))
                    .child(div().flex_1().child(self.find_input.clone()))
                    .child(badge(match_label, &theme))
                    .child(
                        toolbar_button("sql-find-prev", "↑", &theme).on_click(cx.listener(
                            |this, _ev, _window, cx| {
                                this.find_prev(cx);
                            },
                        )),
                    )
                    .child(
                        toolbar_button("sql-find-next", "↓", &theme).on_click(cx.listener(
                            |this, _ev, _window, cx| {
                                this.find_next(cx);
                            },
                        )),
                    )
                    .child(
                        toolbar_button("sql-find-close", "×", &theme).on_click(cx.listener(
                            |this, _ev, window, cx| {
                                this.find_open = false;
                                window.focus(&this.focus_handle, cx);
                                cx.notify();
                            },
                        )),
                    ),
            )
        } else {
            None
        };

        // Schema-aware autocomplete popup anchored near active line
        let completion_popup = if self.completion_open && !self.completions.is_empty() && is_focused
        {
            let top_px = ((active_line_idx + 1) as f32 * 21.0 + 10.0).min(165.0);
            let mut list = v_flex()
                .absolute()
                .top(px(top_px))
                .left(px(54.0))
                .w(px(320.0))
                .p(px(4.0))
                .rounded(px(6.0))
                .bg(theme.bg_popover)
                .border_1()
                .border_color(theme.border_focus)
                .gap(px(2.0));

            for (idx, item) in self.completions.iter().enumerate() {
                let selected = idx == self.completion_index;
                let badge_color = match item.kind {
                    CompletionKind::Table => theme.info,
                    CompletionKind::Column => theme.success,
                    CompletionKind::Keyword => theme.sql_keyword,
                    CompletionKind::Function => theme.sql_function,
                };
                list = list.child(
                    h_flex()
                        .id(("sql-comp", idx))
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(4.0))
                        .gap(px(8.0))
                        .cursor_pointer()
                        .bg(if selected {
                            theme.bg_selected
                        } else {
                            theme.bg_popover
                        })
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.accept_completion(idx, cx);
                        }))
                        .child(
                            div()
                                .w(px(28.0))
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(badge_color)
                                .child(item.kind.badge()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.text_primary)
                                .child(item.label.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(item.detail.clone()),
                        ),
                );
            }
            Some(list)
        } else {
            None
        };

        div()
            .id("dbx-sql-editor")
            .relative()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.select_all = false;
                    cx.notify();
                }),
            )
            .size_full()
            .bg(theme.bg_editor)
            .border_1()
            .border_color(if is_focused {
                theme.border_focus
            } else {
                theme.border_subtle
            })
            .font_family("Menlo")
            .text_sm()
            .text_color(theme.text_primary)
            .overflow_y_scroll()
            .cursor_text()
            .child(lines_container)
            .children(find_bar)
            .children(completion_popup)
    }
}
