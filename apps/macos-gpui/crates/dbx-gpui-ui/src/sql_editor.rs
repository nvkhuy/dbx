use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, Pixels, Point, SharedString, StyledText, Subscription, Window, div, prelude::*,
    px,
};
use regex::RegexBuilder;

use crate::{
    DbxIcon, DbxTheme, SqlDialect, TextFieldEvent, TextFieldView, badge, h_flex, icon,
    sql_syntax::{
        SQL_FUNCTIONS, SQL_KEYWORDS, compress_sql, format_sql_with_options, fuzzy_score,
        highlight_sql_lines, recase_sql_keywords, toggle_block_comment, toggle_line_comments,
    },
    toolbar_button, v_flex,
};

const MAX_UNDO_HISTORY: usize = 128;

#[derive(Clone, Debug)]
pub enum SqlEditorEvent {
    /// Execute selected text or statement at cursor (`Mod+Enter`).
    RunAtCursor,
    /// Execute full script (`Alt+X`).
    RunAll,
    /// Execute SQL into a new pinned result run (`Mod+\`).
    RunInNewResultTab,
    /// Execute a specific statement from the Run Statement gutter.
    RunStatement(String),
    /// Run EXPLAIN on statement at cursor (`Mod+E`).
    Explain,
    /// Save current SQL (`Mod+S`).
    SaveSql,
    /// Right-click context menu requested at window coordinates.
    ContextMenu(Point<Pixels>),
    /// Bookmarks changed (1-based line numbers).
    BookmarksChanged(Vec<usize>),
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Table,
    Column,
    Keyword,
    Function,
    Snippet,
}

impl CompletionKind {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::Table => "TBL",
            Self::Column => "COL",
            Self::Keyword => "KW",
            Self::Function => "FN",
            Self::Snippet => "SNP",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompletionItem {
    pub label: String,
    pub detail: String,
    pub kind: CompletionKind,
}

/// Interactive multi-line native GPUI SQL editor matching `V1_UI_UX_SPECIFICATION.md` §9.2:
/// - Multi-line stateful dialect syntax highlighting (`Postgres`, `MySQL`, `SQLite`, `SQL Server`, `ClickHouse`, `Elasticsearch`, `MongoShell`)
/// - Full range selection, word navigation, double/triple click, line ops, comment toggles
/// - Run Statement gutter, Bookmarks gutter (`Mod+F2`/`F2`/`Shift+F2`), Line Numbers toggle
/// - Schema-aware autocomplete (`Alt+/` or `Ctrl+Space` or auto-trigger) + user snippets
/// - Find & Replace (`Mod+F` / `Mod+R`: Case Sensitive, Whole Word, Regex, Replace / Replace All)
/// - Go-to-Line (`Mod+Alt+G` / `Mod+G`), SQL Format / Compress / Keyword Case (`a`/`A`), Intentions (`Shift+Mod+Enter`)
pub struct SqlEditorView {
    theme: DbxTheme,
    focus_handle: FocusHandle,
    text: String,
    anchor: usize,
    cursor: usize,

    // Editor display & dialect settings
    dialect: SqlDialect,
    font_family: SharedString,
    font_size_px: f32,
    show_line_numbers: bool,
    show_run_gutter: bool,
    word_wrap: bool,
    uppercase_keywords: bool,
    indent_spaces: u8,

    // Bookmarks (1-based line numbers)
    bookmarks: BTreeSet<usize>,

    // Undo / Redo history
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,

    // Find & Replace (`Mod+F` / `Mod+R`)
    find_open: bool,
    replace_open: bool,
    find_case_sensitive: bool,
    find_whole_word: bool,
    find_regex: bool,
    find_input: Entity<TextFieldView>,
    replace_input: Entity<TextFieldView>,
    _find_sub: Subscription,
    _replace_sub: Subscription,
    find_matches: Vec<Range<usize>>,
    find_index: usize,

    // Go-to-Line (`Mod+Alt+G` / `Mod+G`)
    goto_open: bool,
    goto_input: Entity<TextFieldView>,
    _goto_sub: Subscription,

    // Schema completion catalog + user snippets
    table_names: Vec<String>,
    table_columns: HashMap<String, Vec<(String, String)>>,
    snippets: Vec<(String, String, String)>, // (prefix, label, body)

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
        let replace_input = cx.new(|cx| {
            TextFieldView::new("sql-replace-input", "Replace with...", theme, cx)
                .with_monospace(true)
        });
        let goto_input = cx.new(|cx| {
            TextFieldView::new("sql-goto-input", "Line number...", theme, cx)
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
                this.replace_open = false;
                cx.notify();
            }
        });

        let _replace_sub =
            cx.subscribe(&replace_input, |this, _r, ev: &TextFieldEvent, cx| match ev {
                TextFieldEvent::Submit(_) => {
                    this.replace_current_match(cx);
                }
                TextFieldEvent::Cancel => {
                    this.find_open = false;
                    this.replace_open = false;
                    cx.notify();
                }
                TextFieldEvent::Changed(_) => {}
            });

        let _goto_sub = cx.subscribe(&goto_input, |this, _g, ev: &TextFieldEvent, cx| match ev {
            TextFieldEvent::Submit(val) => {
                if let Ok(line_num) = val.trim().parse::<usize>() {
                    this.jump_to_line(line_num.max(1), cx);
                }
                this.goto_open = false;
                cx.notify();
            }
            TextFieldEvent::Cancel => {
                this.goto_open = false;
                cx.notify();
            }
            TextFieldEvent::Changed(_) => {}
        });

        Self {
            theme,
            focus_handle: cx.focus_handle(),
            text,
            anchor: cursor,
            cursor,
            dialect: SqlDialect::Generic,
            font_family: SharedString::from("Menlo"),
            font_size_px: 13.0,
            show_line_numbers: true,
            show_run_gutter: true,
            word_wrap: false,
            uppercase_keywords: true,
            indent_spaces: 2,
            bookmarks: BTreeSet::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            find_open: false,
            replace_open: false,
            find_case_sensitive: false,
            find_whole_word: false,
            find_regex: false,
            find_input,
            replace_input,
            _find_sub,
            _replace_sub,
            find_matches: Vec::new(),
            find_index: 0,
            goto_open: false,
            goto_input,
            _goto_sub,
            table_names: Vec::new(),
            table_columns: HashMap::new(),
            snippets: Vec::new(),
            completions: Vec::new(),
            completion_index: 0,
            completion_open: false,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.find_input.update(cx, |f, cx| f.set_theme(theme, cx));
        self.replace_input.update(cx, |f, cx| f.set_theme(theme, cx));
        self.goto_input.update(cx, |f, cx| f.set_theme(theme, cx));
        cx.notify();
    }

    pub fn set_dialect(&mut self, dialect: SqlDialect, cx: &mut Context<Self>) {
        self.dialect = dialect;
        cx.notify();
    }

    pub fn apply_editor_options(
        &mut self,
        font_family: &str,
        font_size_px: f32,
        show_line_numbers: bool,
        word_wrap: bool,
        uppercase_keywords: bool,
        indent_spaces: u8,
        cx: &mut Context<Self>,
    ) {
        if !font_family.trim().is_empty() {
            self.font_family = SharedString::from(font_family.trim().to_string());
        }
        self.font_size_px = font_size_px.clamp(10.0, 24.0);
        self.show_line_numbers = show_line_numbers;
        self.word_wrap = word_wrap;
        self.uppercase_keywords = uppercase_keywords;
        self.indent_spaces = indent_spaces.clamp(1, 8);
        cx.notify();
    }

    pub fn set_snippets(&mut self, snippets: Vec<(String, String, String)>) {
        self.snippets = snippets;
    }

    pub fn toggle_word_wrap(&mut self, cx: &mut Context<Self>) {
        self.word_wrap = !self.word_wrap;
        cx.notify();
    }

    pub fn word_wrap(&self) -> bool {
        self.word_wrap
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn cursor_byte_offset(&self) -> usize {
        self.cursor
    }

    pub fn selected_range(&self) -> Range<usize> {
        let a = self.anchor.min(self.text.len());
        let b = self.cursor.min(self.text.len());
        if a <= b { a..b } else { b..a }
    }

    pub fn has_selection(&self) -> bool {
        let r = self.selected_range();
        r.start != r.end
    }

    pub fn selected_text(&self) -> Option<&str> {
        let r = self.selected_range();
        if r.start < r.end && self.text.is_char_boundary(r.start) && self.text.is_char_boundary(r.end)
        {
            Some(&self.text[r])
        } else {
            None
        }
    }

    pub fn bookmarks(&self) -> Vec<(usize, String)> {
        let lines: Vec<&str> = self.text.split('\n').collect();
        self.bookmarks
            .iter()
            .filter_map(|&line_no| {
                let text = lines.get(line_no.saturating_sub(1))?;
                Some((line_no, text.trim().to_string()))
            })
            .collect()
    }

    pub fn toggle_bookmark_on_line(&mut self, line_no: usize, cx: &mut Context<Self>) {
        if line_no == 0 {
            return;
        }
        if !self.bookmarks.remove(&line_no) {
            self.bookmarks.insert(line_no);
        }
        let list: Vec<usize> = self.bookmarks.iter().copied().collect();
        cx.emit(SqlEditorEvent::BookmarksChanged(list));
        cx.notify();
    }

    pub fn jump_to_line(&mut self, line_no: usize, cx: &mut Context<Self>) {
        let target_idx = line_no.saturating_sub(1);
        let mut offset = 0usize;
        for (idx, seg) in self.text.split('\n').enumerate() {
            if idx == target_idx {
                self.cursor = offset;
                self.anchor = offset;
                cx.notify();
                return;
            }
            offset += seg.len() + 1;
        }
        self.cursor = self.text.len();
        self.anchor = self.cursor;
        cx.notify();
    }

    pub fn set_text(&mut self, sql: impl Into<String>, cx: &mut Context<Self>) {
        self.push_undo();
        self.text = sql.into();
        self.cursor = self.text.len();
        self.anchor = self.cursor;
        self.completion_open = false;
        cx.notify();
    }

    pub fn insert_at_cursor(&mut self, snippet: &str, cx: &mut Context<Self>) {
        self.insert_str(snippet);
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    pub fn format_current_sql(&mut self, cx: &mut Context<Self>) {
        let formatted = format_sql_with_options(
            &self.text,
            self.uppercase_keywords,
            self.indent_spaces,
        );
        if formatted != self.text {
            self.push_undo();
            self.text = formatted;
            self.cursor = self.text.len();
            self.anchor = self.cursor;
            self.completion_open = false;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn compress_current_sql(&mut self, cx: &mut Context<Self>) {
        let compressed = compress_sql(&self.text);
        if compressed != self.text {
            self.push_undo();
            self.text = compressed;
            self.cursor = self.text.len();
            self.anchor = self.cursor;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn recase_keywords(&mut self, uppercase: bool, cx: &mut Context<Self>) {
        self.uppercase_keywords = uppercase;
        let recased = recase_sql_keywords(&self.text, uppercase);
        if recased != self.text {
            self.push_undo();
            self.text = recased;
            self.cursor = self.cursor.min(self.text.len());
            self.anchor = self.cursor;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn toggle_line_comment(&mut self, cx: &mut Context<Self>) {
        self.push_undo();
        let range = self.selected_range();
        let (next, new_range) = toggle_line_comments(&self.text, range);
        self.text = next;
        self.anchor = new_range.start;
        self.cursor = new_range.end;
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    pub fn toggle_block_comment_action(&mut self, cx: &mut Context<Self>) {
        self.push_undo();
        let range = self.selected_range();
        let (next, new_range) = toggle_block_comment(&self.text, range);
        self.text = next;
        self.anchor = new_range.start;
        self.cursor = new_range.end;
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    pub fn expand_select_star(&mut self, cx: &mut Context<Self>) -> bool {
        let from_table = self.detect_first_from_table();
        let Some(table) = from_table else {
            return false;
        };
        let Some(cols) = self.table_columns.get(&table.to_ascii_lowercase()) else {
            return false;
        };
        if cols.is_empty() {
            return false;
        }
        let col_list = cols
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if let Some(star_pos) = self.text.find('*') {
            self.push_undo();
            self.text.replace_range(star_pos..star_pos + 1, &col_list);
            self.cursor = star_pos + col_list.len();
            self.anchor = self.cursor;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
            return true;
        }
        false
    }

    fn detect_first_from_table(&self) -> Option<String> {
        let tokens: Vec<&str> = self
            .text
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|t| !t.is_empty())
            .collect();
        for w in tokens.windows(2) {
            if w[0].eq_ignore_ascii_case("FROM") {
                return Some(w[1].to_string());
            }
        }
        None
    }

    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goto_open = false;
        self.find_open = true;
        if let Some(sel) = self.selected_text().filter(|s| !s.contains('\n')).map(str::to_string) {
            self.find_input.update(cx, |f, cx| f.set_value(sel, cx));
        }
        self.find_input.update(cx, |f, cx| {
            f.focus(window, cx);
            f.select_all_text(cx);
        });
        let query = self.find_input.read(cx).value().to_string();
        self.recompute_find_matches(&query);
        cx.notify();
    }

    pub fn open_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_open = true;
        self.open_find(window, cx);
    }

    pub fn open_goto_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        self.replace_open = false;
        self.goto_open = true;
        let cur_line = self.current_line_number();
        self.goto_input.update(cx, |g, cx| {
            g.set_value(cur_line.to_string(), cx);
            g.focus(window, cx);
            g.select_all_text(cx);
        });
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

    fn current_line_number(&self) -> usize {
        self.text[..self.cursor.min(self.text.len())]
            .bytes()
            .filter(|&b| b == b'\n')
            .count()
            + 1
    }

    fn push_undo(&mut self) {
        if self
            .undo_stack
            .last()
            .is_some_and(|(s, _)| s == &self.text)
        {
            return;
        }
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
            self.anchor = self.cursor;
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
            self.anchor = self.cursor;
            self.completion_open = false;
            cx.emit(SqlEditorEvent::Changed);
            cx.notify();
        }
    }

    fn recompute_find_matches(&mut self, query: &str) {
        self.find_matches.clear();
        self.find_index = 0;
        if query.is_empty() {
            return;
        }
        let pattern = if self.find_regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        let pattern = if self.find_whole_word {
            format!(r"\b(?:{pattern})\b")
        } else {
            pattern
        };
        let Ok(re) = RegexBuilder::new(&pattern)
            .case_insensitive(!self.find_case_sensitive)
            .build()
        else {
            return;
        };
        for m in re.find_iter(&self.text).take(1000) {
            if m.start() < m.end() {
                self.find_matches.push(m.start()..m.end());
            }
        }
    }

    fn jump_to_current_match(&mut self) {
        if let Some(range) = self.find_matches.get(self.find_index).cloned() {
            if self.text.is_char_boundary(range.start) && self.text.is_char_boundary(range.end) {
                self.anchor = range.start;
                self.cursor = range.end;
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

    fn replace_current_match(&mut self, cx: &mut Context<Self>) {
        let Some(range) = self.find_matches.get(self.find_index).cloned() else {
            return;
        };
        let replacement = self.replace_input.read(cx).value().to_string();
        self.push_undo();
        self.text.replace_range(range.clone(), &replacement);
        self.cursor = range.start + replacement.len();
        self.anchor = self.cursor;
        let query = self.find_input.read(cx).value().to_string();
        self.recompute_find_matches(&query);
        self.jump_to_current_match();
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    fn replace_all_matches(&mut self, cx: &mut Context<Self>) {
        let query = self.find_input.read(cx).value().to_string();
        let replacement = self.replace_input.read(cx).value().to_string();
        self.recompute_find_matches(&query);
        if self.find_matches.is_empty() {
            return;
        }
        self.push_undo();
        for range in self.find_matches.iter().rev() {
            self.text.replace_range(range.clone(), &replacement);
        }
        self.cursor = self.cursor.min(self.text.len());
        self.anchor = self.cursor;
        self.recompute_find_matches(&query);
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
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

    fn prev_word_boundary(&self, pos: usize) -> usize {
        let mut p = self.prev_char_boundary(pos);
        while p > 0 {
            let ch = self.text[p..].chars().next().unwrap_or(' ');
            if ch.is_alphanumeric() || ch == '_' {
                break;
            }
            p = self.prev_char_boundary(p);
        }
        while p > 0 {
            let prev = self.prev_char_boundary(p);
            let ch = self.text[prev..].chars().next().unwrap_or(' ');
            if !(ch.is_alphanumeric() || ch == '_') {
                break;
            }
            p = prev;
        }
        p
    }

    fn next_word_boundary(&self, pos: usize) -> usize {
        let len = self.text.len();
        let mut p = pos;
        while p < len {
            let ch = self.text[p..].chars().next().unwrap_or(' ');
            if ch.is_alphanumeric() || ch == '_' {
                break;
            }
            p = self.next_char_boundary(p);
        }
        while p < len {
            let ch = self.text[p..].chars().next().unwrap_or(' ');
            if !(ch.is_alphanumeric() || ch == '_') {
                break;
            }
            p = self.next_char_boundary(p);
        }
        p
    }

    fn delete_selection(&mut self) -> bool {
        let range = self.selected_range();
        if range.start == range.end {
            return false;
        }
        self.text.drain(range.clone());
        self.cursor = range.start;
        self.anchor = range.start;
        true
    }

    fn insert_str(&mut self, s: &str) {
        self.push_undo();
        self.delete_selection();
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
        self.anchor = self.cursor;
    }

    fn move_cursor(&mut self, pos: usize, keep_anchor: bool) {
        self.cursor = pos.min(self.text.len());
        if !keep_anchor {
            self.anchor = self.cursor;
        }
    }

    fn current_line_bounds(&self) -> (usize, usize) {
        let c = self.cursor.min(self.text.len());
        let start = self.text[..c].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let end = self.text[c..].find('\n').map(|off| c + off).unwrap_or(self.text.len());
        (start, end)
    }

    fn duplicate_current_line(&mut self, cx: &mut Context<Self>) {
        self.push_undo();
        let (start, end) = self.current_line_bounds();
        let line = self.text[start..end].to_string();
        self.text.insert_str(end, &format!("\n{line}"));
        self.cursor = end + 1 + line.len();
        self.anchor = self.cursor;
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    fn delete_current_line(&mut self, cx: &mut Context<Self>) {
        self.push_undo();
        let (start, end) = self.current_line_bounds();
        let drain_end = if end < self.text.len() { end + 1 } else { end };
        let drain_start = if drain_end == end && start > 0 { start - 1 } else { start };
        self.text.drain(drain_start..drain_end);
        self.cursor = drain_start.min(self.text.len());
        self.anchor = self.cursor;
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    fn join_with_next_line(&mut self, cx: &mut Context<Self>) {
        let (_, end) = self.current_line_bounds();
        if end >= self.text.len() {
            return;
        }
        self.push_undo();
        let next_start = end + 1;
        let next_non_ws = self.text[next_start..]
            .find(|c: char| !c.is_whitespace() || c == '\n')
            .map(|off| next_start + off)
            .unwrap_or(self.text.len());
        self.text.replace_range(end..next_non_ws, " ");
        self.cursor = end + 1;
        self.anchor = self.cursor;
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    fn move_current_line(&mut self, up: bool, cx: &mut Context<Self>) {
        let mut lines: Vec<String> = self.text.split('\n').map(str::to_string).collect();
        let cur_idx = self.current_line_number().saturating_sub(1);
        if up {
            if cur_idx == 0 || cur_idx >= lines.len() {
                return;
            }
            self.push_undo();
            lines.swap(cur_idx - 1, cur_idx);
            self.text = lines.join("\n");
            self.jump_to_line(cur_idx, cx);
        } else {
            if cur_idx + 1 >= lines.len() {
                return;
            }
            self.push_undo();
            lines.swap(cur_idx, cur_idx + 1);
            self.text = lines.join("\n");
            self.jump_to_line(cur_idx + 2, cx);
        }
        cx.emit(SqlEditorEvent::Changed);
    }

    fn transform_selection_case(&mut self, uppercase: bool, cx: &mut Context<Self>) {
        let range = self.selected_range();
        if range.start == range.end {
            return;
        }
        self.push_undo();
        let transformed = if uppercase {
            self.text[range.clone()].to_uppercase()
        } else {
            self.text[range.clone()].to_lowercase()
        };
        let len = transformed.len();
        self.text.replace_range(range.clone(), &transformed);
        self.anchor = range.start;
        self.cursor = range.start + len;
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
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
            for (snp_prefix, snp_label, _body) in &self.snippets {
                if let Some(s) = fuzzy_score(&prefix, snp_prefix) {
                    scored.push((
                        s + 460,
                        CompletionItem {
                            label: snp_prefix.clone(),
                            detail: format!("snippet • {snp_label}"),
                            kind: CompletionKind::Snippet,
                        },
                    ));
                }
            }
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
                    let display = if self.uppercase_keywords {
                        kw.to_string()
                    } else {
                        kw.to_ascii_lowercase()
                    };
                    scored.push((
                        s + 100,
                        CompletionItem {
                            label: display,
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
            .take(10)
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
        let insert_text = if item.kind == CompletionKind::Snippet {
            self.snippets
                .iter()
                .find(|(p, _, _)| p == &item.label)
                .map(|(_, _, body)| body.clone())
                .unwrap_or_else(|| item.label.clone())
        } else {
            item.label.clone()
        };
        self.text.replace_range(start..self.cursor, &insert_text);
        self.cursor = start + insert_text.len();
        if item.kind == CompletionKind::Function && insert_text.ends_with("()") {
            self.cursor = self.cursor.saturating_sub(1);
        }
        self.anchor = self.cursor;
        self.completion_open = false;
        self.completions.clear();
        cx.emit(SqlEditorEvent::Changed);
        cx.notify();
    }

    fn move_vertical(&mut self, delta: isize, keep_anchor: bool) {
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
        self.move_cursor(target_start + offset, keep_anchor);
    }

    /// Trimmed byte ranges of the `;`-separated statements (delimiter included), skipping
    /// delimiters inside quotes and comments.
    fn statement_ranges(&self) -> Vec<Range<usize>> {
        let bytes = self.text.as_bytes();
        let mut out = Vec::new();
        let mut start = 0usize;
        let mut i = 0usize;
        let push = |out: &mut Vec<Range<usize>>, from: usize, to: usize| {
            let seg = &self.text[from..to];
            let lead = seg.len() - seg.trim_start().len();
            let trail = seg.len() - seg.trim_end().len();
            if from + lead < to - trail {
                out.push(from + lead..to - trail);
            }
        };
        while i < bytes.len() {
            match bytes[i] {
                q @ (b'\'' | b'"' | b'`') => {
                    i += 1;
                    while i < bytes.len() && bytes[i] != q {
                        i += 1;
                    }
                    i += 1;
                }
                b'-' if bytes.get(i + 1) == Some(&b'-') => {
                    while i < bytes.len() && bytes[i] != b'\n' {
                        i += 1;
                    }
                }
                b'/' if bytes.get(i + 1) == Some(&b'*') => {
                    i += 2;
                    while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                        i += 1;
                    }
                    i += 2;
                }
                // PostgreSQL dollar quoting: `$$ ... $$` / `$tag$ ... $tag$`.
                b'$' if i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') => {
                    let mut j = i + 1;
                    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                        j += 1;
                    }
                    let tag_ok = bytes.get(j) == Some(&b'$') && !bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
                    if tag_ok {
                        let tag = &self.text[i..=j];
                        match self.text[j + 1..].find(tag) {
                            Some(close) => i = j + 1 + close + tag.len(),
                            None => i = bytes.len(),
                        }
                    } else {
                        i += 1;
                    }
                }
                b';' => {
                    push(&mut out, start, i + 1);
                    i += 1;
                    start = i;
                }
                _ => i += 1,
            }
        }
        push(&mut out, start.min(self.text.len()), self.text.len());
        out
    }

    /// V1 current-statement frame target: the statement around the caret, else the
    /// statements touching the caret's line.
    fn current_statement_range(&self) -> Option<Range<usize>> {
        let ranges = self.statement_ranges();
        let cursor = self.cursor;
        if let Some(r) = ranges.iter().find(|r| r.start <= cursor && cursor <= r.end) {
            return Some(r.clone());
        }
        let line_start = self.text[..cursor].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let line_end = self.text[cursor..].find('\n').map(|i| cursor + i).unwrap_or(self.text.len());
        let touching: Vec<_> = ranges.iter().filter(|r| r.start <= line_end && r.end >= line_start).collect();
        Some(touching.first()?.start..touching.last()?.end)
    }

    fn statement_start_lines(&self) -> HashMap<usize, String> {
        let mut map = HashMap::new();
        let mut stmt_start_line: Option<usize> = None;
        let mut buf = String::new();
        for (idx, line) in self.text.split('\n').enumerate() {
            let trimmed = line.trim();
            if stmt_start_line.is_none() && !trimmed.is_empty() && !trimmed.starts_with("--") {
                stmt_start_line = Some(idx);
            }
            if stmt_start_line.is_some() {
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(line);
                if trimmed.ends_with(';') {
                    if let Some(sl) = stmt_start_line.take() {
                        map.insert(sl, buf.trim().to_string());
                    }
                    buf.clear();
                }
            }
        }
        if let Some(sl) = stmt_start_line {
            let trimmed = buf.trim().to_string();
            if !trimmed.is_empty() {
                map.insert(sl, trimmed);
            }
        }
        map
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform;
        let ctrl = ks.modifiers.control;
        let alt = ks.modifiers.alt;
        let shift = ks.modifiers.shift;

        // Autocomplete trigger: Alt+/ (v1) or Ctrl+Space
        if (ctrl && ks.key == "space") || (alt && !cmd && ks.key == "/") {
            self.refresh_completions(true);
            cx.notify();
            return;
        }

        // Alt+X -> Run All (`v1` §15.1)
        if alt && !cmd && !ctrl && ks.key.eq_ignore_ascii_case("x") {
            self.completion_open = false;
            cx.emit(SqlEditorEvent::RunAll);
            return;
        }

        // Shift+Alt+A -> Toggle Block Comment (`v1` §15.1)
        if alt && shift && !cmd && ks.key.eq_ignore_ascii_case("a") {
            self.toggle_block_comment_action(cx);
            return;
        }

        // Shift+Alt+U / Shift+Alt+L -> Uppercase / Lowercase selection (`v1` §15.1)
        if alt && shift && !cmd && ks.key.eq_ignore_ascii_case("u") {
            self.transform_selection_case(true, cx);
            return;
        }
        if alt && shift && !cmd && ks.key.eq_ignore_ascii_case("l") {
            self.transform_selection_case(false, cx);
            return;
        }

        // Alt+Up / Alt+Down -> Move line up / down (`v1` §15.1)
        if alt && !cmd && !shift && ks.key == "up" {
            self.move_current_line(true, cx);
            return;
        }
        if alt && !cmd && !shift && ks.key == "down" {
            self.move_current_line(false, cx);
            return;
        }

        // Bookmarks: Mod+F2 toggle, F2 next, Shift+F2 previous
        if cmd && ks.key == "f2" {
            let line = self.current_line_number();
            self.toggle_bookmark_on_line(line, cx);
            return;
        }
        if !cmd && !ctrl && !alt && ks.key == "f2" {
            let cur = self.current_line_number();
            let target = if shift {
                self.bookmarks
                    .range(..cur)
                    .next_back()
                    .or_else(|| self.bookmarks.iter().next_back())
                    .copied()
            } else {
                self.bookmarks
                    .range((cur + 1)..)
                    .next()
                    .or_else(|| self.bookmarks.iter().next())
                    .copied()
            };
            if let Some(line) = target {
                self.jump_to_line(line, cx);
            }
            return;
        }

        // Mod+Enter -> Run selection/at cursor | Shift+Mod+Enter -> Intentions (`Expand *`) or RunAll fallback
        if (cmd || ctrl) && ks.key == "enter" {
            self.completion_open = false;
            if shift {
                if !self.expand_select_star(cx) {
                    cx.emit(SqlEditorEvent::RunAll);
                }
            } else {
                cx.emit(SqlEditorEvent::RunAtCursor);
            }
            return;
        }

        // Mod+\ -> Run in New Result Tab (`v1` §15.1)
        if cmd && ks.key == "\\" {
            self.completion_open = false;
            cx.emit(SqlEditorEvent::RunInNewResultTab);
            return;
        }

        // Mod+E -> Explain Plan (`v1` §15.1)
        if cmd && !shift && ks.key.eq_ignore_ascii_case("e") {
            self.completion_open = false;
            cx.emit(SqlEditorEvent::Explain);
            return;
        }

        // Mod+/ -> Toggle Line Comment (`v1` §15.1)
        if cmd && ks.key == "/" {
            self.toggle_line_comment(cx);
            return;
        }

        // Mod+Shift+X -> Expand SELECT * (`v1` §15.1)
        if cmd && shift && ks.key.eq_ignore_ascii_case("x") {
            self.expand_select_star(cx);
            return;
        }

        // Mod+D -> Duplicate line | Shift+Mod+K -> Delete line | Mod+J -> Join lines
        if cmd && !shift && ks.key.eq_ignore_ascii_case("d") {
            self.duplicate_current_line(cx);
            return;
        }
        if cmd && shift && ks.key.eq_ignore_ascii_case("k") {
            self.delete_current_line(cx);
            return;
        }
        if cmd && !shift && ks.key.eq_ignore_ascii_case("j") {
            self.join_with_next_line(cx);
            return;
        }

        // Mod+F -> Find | Shift+Mod+F -> Format SQL | Mod+R -> Replace | Mod+Alt+G -> Go to line
        if cmd && ks.key.eq_ignore_ascii_case("f") {
            if shift {
                self.format_current_sql(cx);
            } else {
                self.open_find(window, cx);
            }
            return;
        }
        if cmd && !shift && !alt && ks.key.eq_ignore_ascii_case("r") {
            self.open_replace(window, cx);
            return;
        }
        if cmd && alt && ks.key.eq_ignore_ascii_case("g") {
            self.open_goto_line(window, cx);
            return;
        }

        // Cmd+Z / Shift+Cmd+Z -> Undo / Redo
        if cmd && ks.key.eq_ignore_ascii_case("z") {
            if shift {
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
            self.anchor = 0;
            self.cursor = self.text.len();
            cx.notify();
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("c") {
            let copied = if let Some(sel) = self.selected_text() {
                sel.to_string()
            } else {
                let (s, e) = self.current_line_bounds();
                self.text[s..e].to_string()
            };
            cx.write_to_clipboard(ClipboardItem::new_string(copied));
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
            if let Some(sel) = self.selected_text().map(str::to_string) {
                cx.write_to_clipboard(ClipboardItem::new_string(sel));
                self.push_undo();
                self.delete_selection();
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            } else {
                let (s, e) = self.current_line_bounds();
                cx.write_to_clipboard(ClipboardItem::new_string(self.text[s..e].to_string()));
                self.delete_current_line(cx);
            }
            return;
        }

        // Cmd+Left/Right/Up/Down -> line/doc boundaries
        if cmd && ks.key == "left" {
            let (s, _) = self.current_line_bounds();
            self.move_cursor(s, shift);
            cx.notify();
            return;
        }
        if cmd && ks.key == "right" {
            let (_, e) = self.current_line_bounds();
            self.move_cursor(e, shift);
            cx.notify();
            return;
        }
        if cmd && ks.key == "up" {
            self.move_cursor(0, shift);
            cx.notify();
            return;
        }
        if cmd && ks.key == "down" {
            self.move_cursor(self.text.len(), shift);
            cx.notify();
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
            "escape" if self.find_open || self.goto_open => {
                self.find_open = false;
                self.replace_open = false;
                self.goto_open = false;
                cx.notify();
            }
            "backspace" => {
                if self.has_selection() || self.cursor > 0 {
                    self.push_undo();
                }
                if !self.delete_selection() && self.cursor > 0 {
                    let prev = if alt {
                        self.prev_word_boundary(self.cursor)
                    } else {
                        self.prev_char_boundary(self.cursor)
                    };
                    self.text.drain(prev..self.cursor);
                    self.cursor = prev;
                    self.anchor = prev;
                }
                self.refresh_completions(false);
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "delete" => {
                if self.has_selection() || self.cursor < self.text.len() {
                    self.push_undo();
                }
                if !self.delete_selection() && self.cursor < self.text.len() {
                    let next = if alt {
                        self.next_word_boundary(self.cursor)
                    } else {
                        self.next_char_boundary(self.cursor)
                    };
                    self.text.drain(self.cursor..next);
                }
                self.refresh_completions(false);
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "enter" => {
                if shift {
                    let (_, end) = self.current_line_bounds();
                    self.move_cursor(end, false);
                }
                self.insert_str("\n");
                self.completion_open = false;
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "tab" => {
                let indent = " ".repeat((self.indent_spaces as usize).clamp(1, 8));
                if shift {
                    let (start, _) = self.current_line_bounds();
                    if self.text[start..].starts_with(&indent) {
                        self.push_undo();
                        self.text.drain(start..start + indent.len());
                        self.cursor = self.cursor.saturating_sub(indent.len());
                        self.anchor = self.cursor;
                    }
                } else {
                    self.insert_str(&indent);
                }
                self.completion_open = false;
                cx.emit(SqlEditorEvent::Changed);
                cx.notify();
            }
            "left" => {
                let target = if !shift && self.has_selection() {
                    self.selected_range().start
                } else if alt {
                    self.prev_word_boundary(self.cursor)
                } else {
                    self.prev_char_boundary(self.cursor)
                };
                self.move_cursor(target, shift);
                self.completion_open = false;
                cx.notify();
            }
            "right" => {
                let target = if !shift && self.has_selection() {
                    self.selected_range().end
                } else if alt {
                    self.next_word_boundary(self.cursor)
                } else {
                    self.next_char_boundary(self.cursor)
                };
                self.move_cursor(target, shift);
                self.completion_open = false;
                cx.notify();
            }
            "up" => {
                self.move_vertical(-1, shift);
                self.completion_open = false;
                cx.notify();
            }
            "down" => {
                self.move_vertical(1, shift);
                self.completion_open = false;
                cx.notify();
            }
            "home" => {
                let (s, _) = self.current_line_bounds();
                self.move_cursor(s, shift);
                self.completion_open = false;
                cx.notify();
            }
            "end" => {
                let (_, e) = self.current_line_bounds();
                self.move_cursor(e, shift);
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
}

impl Render for SqlEditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let is_focused = self.focus_handle.is_focused(window);
        let sel = self.selected_range();

        let raw_lines: Vec<&str> = self.text.split('\n').collect();
        let line_highlights = highlight_sql_lines(&raw_lines, self.dialect, &theme);
        let stmt_starts = if self.show_run_gutter {
            self.statement_start_lines()
        } else {
            HashMap::new()
        };

        let mut lines: Vec<(usize, &str, usize)> = Vec::with_capacity(raw_lines.len().max(1));
        let mut start = 0usize;
        for (line_idx, segment) in raw_lines.iter().enumerate() {
            lines.push((line_idx, *segment, start));
            start += segment.len() + 1;
        }
        if lines.is_empty() {
            lines.push((0, "", 0));
        }

        let cursor = self.cursor;
        let mut active_line_idx = 0usize;
        let font_px = self.font_size_px;
        // V1 `.cm-content { line-height: 1.6 }`.
        let line_h = font_px * 1.6;
        let ed = theme.editor;
        // CodeMirror gutters, left to right: run statement (28px), bookmarks (14px), line
        // numbers (`padding: 0 8px 0 5px`, sized to the widest number) and folding (16px).
        let char_w = {
            let font_id = window.text_system().resolve_font(&gpui::font(self.font_family.clone()));
            window
                .text_system()
                .advance(font_id, px(font_px), 'm')
                .map(|size| f32::from(size.width))
                .unwrap_or(font_px * 0.6)
        };
        let digits = lines.len().max(1).to_string().len() as f32;
        let run_w = if self.show_run_gutter { 28.0 } else { 0.0 };
        let ln_w = if self.show_line_numbers { 5.0 + digits * char_w + 8.0 } else { 0.0 };
        let caret_only = sel.start == sel.end;
        // `cm-db-currentStatementFrame`: one rectangle around the caret's statement,
        // `FRAME_INSET_PX` (2px) outside the text, hidden while text is selected.
        let statement_frame = caret_only.then(|| self.current_statement_range()).flatten().map(|range| {
            let text = &self.text;
            let first_line = text[..range.start].matches('\n').count();
            let last_line = text[..range.end].matches('\n').count();
            let mut min_col = usize::MAX;
            let mut max_col = 0usize;
            let mut offset = 0usize;
            for (ix, line) in text.split('\n').enumerate() {
                let (ls, le) = (offset, offset + line.len());
                offset = le + 1;
                if ix < first_line || ix > last_line {
                    continue;
                }
                let from = range.start.max(ls);
                let to = range.end.min(le);
                let lead = line[from - ls..].len() - line[from - ls..].trim_start().len();
                let c0 = line[..(from - ls + lead).min(line.len())].chars().count();
                let c1 = line[..to - ls].chars().count();
                if c1 > c0 || ix == first_line {
                    min_col = min_col.min(c0);
                    max_col = max_col.max(c1);
                }
            }
            (first_line, last_line, min_col.min(max_col), max_col)
        });
        let gutter_w = run_w + 14.0 + ln_w + 16.0;
        let marker = line_h.min(24.0);
        let (run_fg, run_hover_fg) = if theme.is_dark {
            (gpui::rgb(0x6ee7b7), gpui::rgb(0xa7f3d0))
        } else {
            (gpui::rgb(0x047857), gpui::rgb(0x065f46))
        };
        let mut lines_container = v_flex().w_full().flex_shrink_0();

        for (line_idx, segment, line_start) in lines {
            let line_end = line_start + segment.len();
            // `highlightActiveLine` marks the cursor line whether or not the editor is focused.
            let is_active_line = caret_only && cursor >= line_start && cursor <= line_end;
            let has_cursor = is_focused && is_active_line;
            if is_active_line {
                active_line_idx = line_idx;
            }
            let line_no = line_idx + 1;
            let is_bookmarked = self.bookmarks.contains(&line_no);
            let stmt_to_run = stmt_starts.get(&line_idx).cloned();

            let mut spans = line_highlights
                .get(line_idx)
                .cloned()
                .unwrap_or_default();

            // Apply selection background highlight on intersecting span
            if sel.start < sel.end && sel.end > line_start && sel.start < line_end {
                let s0 = sel.start.saturating_sub(line_start).min(segment.len());
                let s1 = sel.end.saturating_sub(line_start).min(segment.len());
                if s0 < s1 {
                    spans.push((
                        s0..s1,
                        gpui::HighlightStyle {
                            background_color: Some(ed.selection.into()),
                            ..Default::default()
                        },
                    ));
                    spans.sort_by_key(|(r, _)| r.start);
                }
            }

            let line_content = if has_cursor && sel.start == sel.end {
                let rel = (cursor - line_start).min(segment.len());
                let before = &segment[..rel];
                let after = &segment[rel..];
                let before_spans: Vec<_> = spans
                    .iter()
                    .filter(|(r, _)| r.start < rel)
                    .map(|(r, s)| (r.start..r.end.min(rel), *s))
                    .collect();
                let after_spans: Vec<_> = spans
                    .iter()
                    .filter(|(r, _)| r.end > rel)
                    .map(|(r, s)| (r.start.saturating_sub(rel)..(r.end - rel), *s))
                    .collect();
                h_flex()
                    .flex_1()
                    .min_h(px(line_h))
                    .when(!self.word_wrap, |el| el.whitespace_nowrap())
                    .child(if before.is_empty() {
                        div().into_any_element()
                    } else {
                        StyledText::new(SharedString::from(before.to_string()))
                            .with_highlights(before_spans)
                            .into_any_element()
                    })
                    // `.cm-cursor { height: 1.6em; border-left-width: 2px; margin-left: -1px }`.
                    .child(div().w(px(2.0)).ml(px(-1.0)).mr(px(-1.0)).h(px(line_h)).bg(ed.caret))
                    .child(if after.is_empty() {
                        div().into_any_element()
                    } else {
                        StyledText::new(SharedString::from(after.to_string()))
                            .with_highlights(after_spans)
                            .into_any_element()
                    })
            } else {
                h_flex()
                    .flex_1()
                    .min_h(px(line_h))
                    .when(!self.word_wrap, |el| el.whitespace_nowrap())
                    .child(if segment.is_empty() {
                        div().child(SharedString::from(" ")).into_any_element()
                    } else {
                        StyledText::new(SharedString::from(segment.to_string()))
                            .with_highlights(spans)
                            .into_any_element()
                    })
            };

            let seg_len = segment.len();
            let line_number_color = if is_active_line { ed.gutter_active_foreground } else { ed.gutter_foreground };
            let gutter = h_flex()
                .flex_shrink_0()
                .w(px(gutter_w))
                .h_full()
                .min_h(px(line_h))
                .bg(ed.gutter_background)
                .child(
                    h_flex()
                        .size_full()
                        .when(is_active_line, |el| el.bg(ed.line_highlight))
                        // 1. Run statement gutter (`.cm-run-statement-marker--active`).
                        .when(self.show_run_gutter, |row| {
                            row.child(
                                div()
                                    .w(px(28.0))
                                    .h(px(line_h))
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_center()
                                    .px(px(2.0))
                                    .when_some(stmt_to_run, |el, stmt_sql| {
                                        el.child(
                                            div()
                                                .id(("sql-run-gutter", line_idx))
                                                .group("sql-run-marker")
                                                .size(px(marker))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded(theme.r_md())
                                                .bg(gpui::rgba(0x10b9811a))
                                                .cursor_pointer()
                                                .hover(|s| s.bg(gpui::rgba(0x10b98133)))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |_this, _ev, _window, cx| {
                                                        cx.stop_propagation();
                                                        cx.emit(SqlEditorEvent::RunStatement(stmt_sql.clone()));
                                                    }),
                                                )
                                                .child(
                                                    crate::lucide("play", (marker * 0.7).min(14.0), run_fg)
                                                        .group_hover("sql-run-marker", move |s| s.text_color(run_hover_fg)),
                                                ),
                                        )
                                    }),
                            )
                        })
                        // 2. Bookmark gutter.
                        .child(
                            div()
                                .id(("sql-bm-gutter", line_idx))
                                .w(px(14.0))
                                .h(px(line_h))
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _ev, _window, cx| {
                                        cx.stop_propagation();
                                        this.toggle_bookmark_on_line(line_no, cx);
                                    }),
                                )
                                .when(is_bookmarked, |el| {
                                    el.child(div().w(px(6.0)).h(px(6.0)).rounded(px(99.0)).bg(theme.v1.primary))
                                }),
                        )
                        // 3. Line numbers: right-aligned, `padding-right: 8px`.
                        .when(self.show_line_numbers, |row| {
                            row.child(
                                div()
                                    .id(("sql-ln-gutter", line_idx))
                                    .w(px(ln_w))
                                    .h(px(line_h))
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_end()
                                    .pr(px(8.0))
                                    .cursor_pointer()
                                    .text_color(line_number_color)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _ev, window, cx| {
                                            cx.stop_propagation();
                                            window.focus(&this.focus_handle, cx);
                                            this.anchor = line_start;
                                            this.cursor = line_end.min(this.text.len());
                                            cx.notify();
                                        }),
                                    )
                                    .child(format!("{line_no}")),
                            )
                        })
                        // 4. Fold gutter.
                        .child(div().w(px(16.0)).flex_shrink_0()),
                );
            lines_container = lines_container.child(
                h_flex()
                    .id(("sql-line", line_idx))
                    .w_full()
                    .items_start()
                    .min_h(px(line_h))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&this.focus_handle, cx);
                            if ev.click_count >= 3 {
                                this.anchor = line_start;
                                this.cursor = line_end.min(this.text.len());
                            } else if ev.click_count == 2 {
                                let approx = line_start + (seg_len / 2);
                                let pos = approx.min(this.text.len());
                                let w_start = this.prev_word_boundary(pos);
                                let w_end = this.next_word_boundary(pos);
                                this.anchor = w_start;
                                this.cursor = w_end;
                            } else {
                                this.cursor = line_end.min(this.text.len());
                                if !ev.modifiers.shift {
                                    this.anchor = this.cursor;
                                }
                            }
                            this.completion_open = false;
                            cx.notify();
                        }),
                    )
                    .child(gutter)
                    // `.cm-gutters:after` hairline, then `.cm-line { padding: 0 2px }`.
                    .child(div().w(px(1.0)).flex_shrink_0())
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(line_h))
                            .px(px(2.0))
                            .when(is_active_line, |el| el.bg(ed.line_highlight))
                            .child(line_content),
                    ),
            );
        }

        // Inline Find & Replace bar (`Mod+F` / `Mod+R`)
        let find_bar = if self.find_open {
            let match_label = if self.find_matches.is_empty() {
                "0/0".to_string()
            } else {
                format!("{}/{}", self.find_index + 1, self.find_matches.len())
            };
            Some(
                v_flex()
                    .absolute()
                    .top(px(6.0))
                    .right(px(10.0))
                    .w(px(420.0))
                    .p(px(6.0))
                    .gap(px(5.0))
                    .rounded(theme.r_md())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .shadow_md()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .gap(px(4.0))
                            .child(icon(DbxIcon::Search, 13.0, theme.text_muted))
                            .child(div().flex_1().child(self.find_input.clone()))
                            .child(
                                toolbar_button("sql-find-case", "Aa", &theme)
                                    .when(self.find_case_sensitive, |el| el.bg(theme.bg_selected))
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.find_case_sensitive = !this.find_case_sensitive;
                                        let q = this.find_input.read(cx).value().to_string();
                                        this.recompute_find_matches(&q);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                toolbar_button("sql-find-word", "W", &theme)
                                    .when(self.find_whole_word, |el| el.bg(theme.bg_selected))
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.find_whole_word = !this.find_whole_word;
                                        let q = this.find_input.read(cx).value().to_string();
                                        this.recompute_find_matches(&q);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                toolbar_button("sql-find-regex", ".*", &theme)
                                    .when(self.find_regex, |el| el.bg(theme.bg_selected))
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.find_regex = !this.find_regex;
                                        let q = this.find_input.read(cx).value().to_string();
                                        this.recompute_find_matches(&q);
                                        cx.notify();
                                    })),
                            )
                            .child(badge(match_label, &theme))
                            .child(toolbar_button("sql-find-prev", "↑", &theme).on_click(
                                cx.listener(|this, _ev, _w, cx| this.find_prev(cx)),
                            ))
                            .child(toolbar_button("sql-find-next", "↓", &theme).on_click(
                                cx.listener(|this, _ev, _w, cx| this.find_next(cx)),
                            ))
                            .child(
                                toolbar_button("sql-toggle-replace", "⇄", &theme)
                                    .when(self.replace_open, |el| el.bg(theme.bg_selected))
                                    .on_click(cx.listener(|this, _ev, _w, cx| {
                                        this.replace_open = !this.replace_open;
                                        cx.notify();
                                    })),
                            )
                            .child(toolbar_button("sql-find-close", "×", &theme).on_click(
                                cx.listener(|this, _ev, window, cx| {
                                    this.find_open = false;
                                    this.replace_open = false;
                                    window.focus(&this.focus_handle, cx);
                                    cx.notify();
                                }),
                            )),
                    )
                    .when(self.replace_open, |bar| {
                        bar.child(
                            h_flex()
                                .gap(px(4.0))
                                .child(div().w(px(13.0)))
                                .child(div().flex_1().child(self.replace_input.clone()))
                                .child(toolbar_button("sql-replace-one", "Replace", &theme).on_click(
                                    cx.listener(|this, _ev, _w, cx| this.replace_current_match(cx)),
                                ))
                                .child(toolbar_button("sql-replace-all", "All", &theme).on_click(
                                    cx.listener(|this, _ev, _w, cx| this.replace_all_matches(cx)),
                                )),
                        )
                    }),
            )
        } else {
            None
        };

        // Go-to-Line bar (`Mod+Alt+G`)
        let goto_bar = if self.goto_open {
            Some(
                h_flex()
                    .absolute()
                    .top(px(6.0))
                    .right(px(10.0))
                    .w(px(230.0))
                    .p(px(6.0))
                    .gap(px(6.0))
                    .rounded(theme.r_md())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .shadow_md()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().text_xs().text_color(theme.text_muted).child("Line:"))
                    .child(div().flex_1().child(self.goto_input.clone()))
                    .child(toolbar_button("sql-goto-close", "×", &theme).on_click(cx.listener(
                        |this, _ev, window, cx| {
                            this.goto_open = false;
                            window.focus(&this.focus_handle, cx);
                            cx.notify();
                        },
                    ))),
            )
        } else {
            None
        };

        // Autocomplete popup
        let completion_popup = if self.completion_open && !self.completions.is_empty() && is_focused
        {
            let top_px = ((active_line_idx + 1) as f32 * line_h + 4.0).min(175.0);
            let mut list = v_flex()
                .absolute()
                .top(px(top_px))
                .left(px(gutter_w + 3.0))
                .w(px(340.0))
                .p(px(4.0))
                .rounded(theme.r_md())
                .bg(theme.bg_popover)
                .border_1()
                .border_color(theme.border_focus)
                .shadow_md()
                .gap(px(2.0));

            for (idx, item) in self.completions.iter().enumerate() {
                let selected = idx == self.completion_index;
                let badge_color = match item.kind {
                    CompletionKind::Table => theme.info,
                    CompletionKind::Column => theme.success,
                    CompletionKind::Keyword => theme.sql_keyword,
                    CompletionKind::Function => theme.sql_function,
                    CompletionKind::Snippet => theme.warning,
                };
                list = list.child(
                    h_flex()
                        .id(("sql-comp", idx))
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(theme.r_sm())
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
                                .w(px(30.0))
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
                    this.anchor = this.cursor;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle, cx);
                    cx.emit(SqlEditorEvent::ContextMenu(ev.position));
                }),
            )
            .size_full()
            .bg(ed.background)
            .font_family(self.font_family.clone())
            .text_size(px(font_px))
            .line_height(px(line_h))
            .text_color(ed.foreground)
            .cursor_text()
            // Gutter column background and its `rgba(148,163,184,.38)` hairline span the full
            // editor height, below the last line too.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(px(gutter_w))
                    .bg(ed.gutter_background),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(gutter_w))
                    .w(px(1.0))
                    .bg(gpui::rgba(0x94a3b861)),
            )
            .child(
                div()
                    .id("dbx-sql-editor-scroll")
                    .relative()
                    .size_full()
                    .overflow_y_scroll()
                    .child(lines_container)
                    .when_some(statement_frame, |el, (l0, l1, c0, c1)| {
                        let content_x = gutter_w + 1.0 + 2.0;
                        el.child(
                            div()
                                .absolute()
                                .left(px(content_x + c0 as f32 * char_w - 2.0))
                                .top(px(l0 as f32 * line_h + 1.0))
                                .w(px((c1 - c0) as f32 * char_w + 4.0))
                                .h(px((l1 - l0 + 1) as f32 * line_h - 2.0))
                                .border_1()
                                .border_color(gpui::rgba(0x22c55ebf))
                                .rounded(px(2.0)),
                        )
                    }),
            )
            .children(find_bar)
            .children(goto_bar)
            .children(completion_popup)
    }
}
