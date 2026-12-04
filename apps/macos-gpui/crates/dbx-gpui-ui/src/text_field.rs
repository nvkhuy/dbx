use std::ops::Range;

use gpui::{
    ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    SharedString, Window, div, prelude::*, px,
};

use crate::{DbxTheme, h_flex};

#[derive(Clone, Debug)]
pub enum TextFieldEvent {
    Changed(String),
    Submit(String),
    Cancel,
}

const MAX_FIELD_UNDO: usize = 64;

/// Reusable single-line GPUI text input with range selection, word navigation,
/// undo/redo, clipboard operations on selection, and double/triple-click selection.
pub struct TextFieldView {
    id: SharedString,
    theme: DbxTheme,
    focus_handle: FocusHandle,
    value: String,
    placeholder: SharedString,
    anchor: usize,
    cursor: usize,
    masked: bool,
    monospace: bool,
    height_px: f32,
    bare: bool,
    text_size_px: f32,
    placeholder_color: Option<gpui::Rgba>,
    font_family: Option<SharedString>,
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,
}

impl EventEmitter<TextFieldEvent> for TextFieldView {}

impl Focusable for TextFieldView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextFieldView {
    pub fn new(
        id: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        theme: DbxTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            theme,
            focus_handle: cx.focus_handle(),
            value: String::new(),
            placeholder: placeholder.into(),
            anchor: 0,
            cursor: 0,
            masked: false,
            monospace: false,
            height_px: 28.0,
            bare: false,
            text_size_px: 12.0,
            placeholder_color: None,
            font_family: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    pub fn with_height(mut self, height_px: f32) -> Self {
        self.height_px = height_px.clamp(20.0, 44.0);
        self
    }

    /// Render only the text (no border, background or padding): the caller supplies the
    /// V1 input chrome, e.g. the sidebar search `h-6 pl-7 rounded border` box.
    pub fn with_bare(mut self, bare: bool) -> Self {
        self.bare = bare;
        self
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self.cursor = self.value.len();
        self.anchor = self.cursor;
        self
    }

    pub fn with_masked(mut self, masked: bool) -> Self {
        self.masked = masked;
        self
    }

    pub fn with_text_size(mut self, size_px: f32) -> Self {
        self.text_size_px = size_px;
        self
    }

    pub fn with_placeholder_color(mut self, color: gpui::Rgba) -> Self {
        self.placeholder_color = Some(color);
        self
    }

    pub fn with_font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn with_monospace(mut self, monospace: bool) -> Self {
        self.monospace = monospace;
        self
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        self.cursor = self.value.len();
        self.anchor = self.cursor;
        cx.notify();
    }

    pub fn select_all_text(&mut self, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.cursor = self.value.len();
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
    }

    pub fn selected_range(&self) -> Range<usize> {
        let a = self.anchor.min(self.value.len());
        let b = self.cursor.min(self.value.len());
        if a <= b { a..b } else { b..a }
    }

    pub fn has_selection(&self) -> bool {
        let r = self.selected_range();
        r.start != r.end
    }

    fn push_undo(&mut self) {
        if self
            .undo_stack
            .last()
            .is_some_and(|(s, _)| s == &self.value)
        {
            return;
        }
        if self.undo_stack.len() >= MAX_FIELD_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((self.value.clone(), self.cursor));
        self.redo_stack.clear();
    }

    fn prev_char_boundary(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        let mut p = pos.saturating_sub(1);
        while p > 0 && !self.value.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    fn next_char_boundary(&self, pos: usize) -> usize {
        if pos >= self.value.len() {
            return self.value.len();
        }
        let mut p = pos + 1;
        while p < self.value.len() && !self.value.is_char_boundary(p) {
            p += 1;
        }
        p
    }

    fn prev_word_boundary(&self, pos: usize) -> usize {
        let mut p = self.prev_char_boundary(pos);
        while p > 0 {
            let ch = self.value[p..].chars().next().unwrap_or(' ');
            if ch.is_alphanumeric() || ch == '_' {
                break;
            }
            p = self.prev_char_boundary(p);
        }
        while p > 0 {
            let prev = self.prev_char_boundary(p);
            let ch = self.value[prev..].chars().next().unwrap_or(' ');
            if !(ch.is_alphanumeric() || ch == '_') {
                break;
            }
            p = prev;
        }
        p
    }

    fn next_word_boundary(&self, pos: usize) -> usize {
        let len = self.value.len();
        let mut p = pos;
        while p < len {
            let ch = self.value[p..].chars().next().unwrap_or(' ');
            if ch.is_alphanumeric() || ch == '_' {
                break;
            }
            p = self.next_char_boundary(p);
        }
        while p < len {
            let ch = self.value[p..].chars().next().unwrap_or(' ');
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
        self.value.drain(range.clone());
        self.cursor = range.start;
        self.anchor = range.start;
        true
    }

    fn insert_str(&mut self, s: &str) {
        let single_line = s.replace(['\r', '\n'], " ");
        self.push_undo();
        self.delete_selection();
        self.value.insert_str(self.cursor, &single_line);
        self.cursor += single_line.len();
        self.anchor = self.cursor;
    }

    fn move_cursor(&mut self, next_pos: usize, keep_anchor: bool) {
        self.cursor = next_pos.min(self.value.len());
        if !keep_anchor {
            self.anchor = self.cursor;
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;
        let alt = ks.modifiers.alt;
        let shift = ks.modifiers.shift;

        if cmd && ks.key.eq_ignore_ascii_case("a") {
            self.anchor = 0;
            self.cursor = self.value.len();
            cx.notify();
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("c") {
            if !self.masked {
                let text = if self.has_selection() {
                    self.value[self.selected_range()].to_string()
                } else {
                    self.value.clone()
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard() {
                if let Some(pasted) = item.text() {
                    self.insert_str(&pasted);
                    cx.emit(TextFieldEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            }
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("x") {
            if self.has_selection() {
                if !self.masked {
                    let text = self.value[self.selected_range()].to_string();
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                self.push_undo();
                self.delete_selection();
                cx.emit(TextFieldEvent::Changed(self.value.clone()));
                cx.notify();
            }
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("z") {
            if shift {
                if let Some((next_val, next_cur)) = self.redo_stack.pop() {
                    self.undo_stack.push((self.value.clone(), self.cursor));
                    self.value = next_val;
                    self.cursor = next_cur.min(self.value.len());
                    self.anchor = self.cursor;
                    cx.emit(TextFieldEvent::Changed(self.value.clone()));
                    cx.notify();
                }
            } else if let Some((prev_val, prev_cur)) = self.undo_stack.pop() {
                self.redo_stack.push((self.value.clone(), self.cursor));
                self.value = prev_val;
                self.cursor = prev_cur.min(self.value.len());
                self.anchor = self.cursor;
                cx.emit(TextFieldEvent::Changed(self.value.clone()));
                cx.notify();
            }
            return;
        }
        if cmd && ks.key == "left" {
            self.move_cursor(0, shift);
            cx.notify();
            return;
        }
        if cmd && ks.key == "right" {
            self.move_cursor(self.value.len(), shift);
            cx.notify();
            return;
        }
        if cmd && ks.key == "backspace" {
            self.push_undo();
            if !self.delete_selection() && self.cursor > 0 {
                self.value.drain(0..self.cursor);
                self.cursor = 0;
                self.anchor = 0;
            }
            cx.emit(TextFieldEvent::Changed(self.value.clone()));
            cx.notify();
            return;
        }
        if cmd {
            return;
        }

        match ks.key.as_str() {
            "enter" => {
                cx.emit(TextFieldEvent::Submit(self.value.clone()));
            }
            "escape" => {
                cx.emit(TextFieldEvent::Cancel);
            }
            "backspace" => {
                self.push_undo();
                if !self.delete_selection() && self.cursor > 0 {
                    let prev = if alt {
                        self.prev_word_boundary(self.cursor)
                    } else {
                        self.prev_char_boundary(self.cursor)
                    };
                    self.value.drain(prev..self.cursor);
                    self.cursor = prev;
                    self.anchor = prev;
                }
                cx.emit(TextFieldEvent::Changed(self.value.clone()));
                cx.notify();
            }
            "delete" => {
                self.push_undo();
                if !self.delete_selection() && self.cursor < self.value.len() {
                    let next = if alt {
                        self.next_word_boundary(self.cursor)
                    } else {
                        self.next_char_boundary(self.cursor)
                    };
                    self.value.drain(self.cursor..next);
                }
                cx.emit(TextFieldEvent::Changed(self.value.clone()));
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
                cx.notify();
            }
            "home" => {
                self.move_cursor(0, shift);
                cx.notify();
            }
            "end" => {
                self.move_cursor(self.value.len(), shift);
                cx.notify();
            }
            _ => {
                if let Some(ch) = &ks.key_char {
                    if !ch.is_empty() && !ch.chars().all(char::is_control) {
                        self.insert_str(ch);
                        cx.emit(TextFieldEvent::Changed(self.value.clone()));
                        cx.notify();
                    }
                }
            }
        }
    }
}

impl Render for TextFieldView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let is_focused = self.focus_handle.is_focused(window);
        let display_text = if self.masked {
            "•".repeat(self.value.chars().count())
        } else {
            self.value.clone()
        };

        let map_pos = |byte_pos: usize| -> usize {
            let clamped = byte_pos.min(self.value.len());
            if self.masked {
                self.value[..clamped].chars().count() * '•'.len_utf8()
            } else {
                clamped
            }
        };

        let sel = self.selected_range();
        let d_start = map_pos(sel.start);
        let d_end = map_pos(sel.end);
        let d_cursor = map_pos(self.cursor);

        let fs = self.text_size_px;
        let placeholder_color = self.placeholder_color.unwrap_or(theme.text_muted);
        let content = if display_text.is_empty() && !is_focused {
            div()
                .text_size(px(fs))
                .text_color(placeholder_color)
                .child(self.placeholder.clone())
                .into_any_element()
        } else if is_focused {
            if d_start < d_end {
                let before = display_text[..d_start].to_string();
                let selected = display_text[d_start..d_end].to_string();
                let after = display_text[d_end..].to_string();
                h_flex()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(div().text_size(px(fs)).text_color(theme.text_primary).child(before))
                    .child(
                        div()
                            .text_size(px(fs))
                            .bg(theme.bg_selected)
                            .text_color(theme.text_primary)
                            .child(selected),
                    )
                    .child(div().text_size(px(fs)).text_color(theme.text_primary).child(after))
                    .into_any_element()
            } else {
                let before = display_text[..d_cursor].to_string();
                let after = display_text[d_cursor..].to_string();
                h_flex()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(div().text_size(px(fs)).text_color(theme.text_primary).child(before))
                    .child(div().w(px(1.5)).h(px(fs + 2.0)).bg(theme.border_focus))
                    .child(div().text_size(px(fs)).text_color(theme.text_primary).child(after))
                    .when(display_text.is_empty(), |el| {
                        el.child(
                            div()
                                .ml(px(2.0))
                                .text_size(px(fs))
                                .text_color(placeholder_color)
                                .child(self.placeholder.clone()),
                        )
                    })
                    .into_any_element()
            }
        } else {
            div()
                .text_size(px(fs))
                .text_color(theme.text_primary)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(display_text)
                .into_any_element()
        };

        h_flex()
            .id(self.id.clone())
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    if ev.click_count >= 3 {
                        this.anchor = 0;
                        this.cursor = this.value.len();
                    } else if ev.click_count == 2 {
                        let start = this.prev_word_boundary(this.cursor);
                        let end = this.next_word_boundary(this.cursor);
                        this.anchor = start;
                        this.cursor = end;
                    } else {
                        this.anchor = this.cursor;
                    }
                    cx.notify();
                }),
            )
            .h(px(self.height_px))
            .w_full()
            .when(!self.bare, |el| {
                el.px(px(8.0))
                    .rounded(theme.r_sm())
                    .bg(theme.bg_editor)
                    .border_1()
                    .border_color(if is_focused {
                        theme.border_focus
                    } else {
                        theme.border
                    })
            })
            .when(self.monospace, |el| el.font_family("Menlo"))
            .when_some(self.font_family.clone(), |el, f| el.font_family(f))
            .overflow_hidden()
            .cursor_text()
            .child(content)
    }
}
