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

/// Reusable single-line GPUI text input used across Connection Editor, Quick Open,
/// Sidebar Filter, DataGrid Filter, and Inline Cell Editing.
pub struct TextFieldView {
    id: SharedString,
    theme: DbxTheme,
    focus_handle: FocusHandle,
    value: String,
    placeholder: SharedString,
    cursor: usize,
    select_all: bool,
    masked: bool,
    monospace: bool,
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
            cursor: 0,
            select_all: false,
            masked: false,
            monospace: false,
        }
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self.cursor = self.value.len();
        self
    }

    pub fn with_masked(mut self, masked: bool) -> Self {
        self.masked = masked;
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
        self.select_all = false;
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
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

    fn insert_str(&mut self, s: &str) {
        let single_line = s.replace(['\r', '\n'], " ");
        if self.select_all {
            self.value.clear();
            self.cursor = 0;
            self.select_all = false;
        }
        self.value.insert_str(self.cursor, &single_line);
        self.cursor += single_line.len();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;

        if cmd && ks.key.eq_ignore_ascii_case("a") {
            self.select_all = !self.value.is_empty();
            self.cursor = self.value.len();
            cx.notify();
            return;
        }
        if cmd && ks.key.eq_ignore_ascii_case("c") {
            if !self.masked {
                cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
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
            if self.select_all {
                if !self.masked {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
                }
                self.value.clear();
                self.cursor = 0;
                self.select_all = false;
                cx.emit(TextFieldEvent::Changed(self.value.clone()));
                cx.notify();
            }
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
                if self.select_all {
                    self.value.clear();
                    self.cursor = 0;
                    self.select_all = false;
                } else if self.cursor > 0 {
                    let prev = self.prev_char_boundary(self.cursor);
                    self.value.drain(prev..self.cursor);
                    self.cursor = prev;
                }
                cx.emit(TextFieldEvent::Changed(self.value.clone()));
                cx.notify();
            }
            "delete" => {
                if self.select_all {
                    self.value.clear();
                    self.cursor = 0;
                    self.select_all = false;
                } else if self.cursor < self.value.len() {
                    let next = self.next_char_boundary(self.cursor);
                    self.value.drain(self.cursor..next);
                }
                cx.emit(TextFieldEvent::Changed(self.value.clone()));
                cx.notify();
            }
            "left" => {
                self.select_all = false;
                self.cursor = self.prev_char_boundary(self.cursor);
                cx.notify();
            }
            "right" => {
                self.select_all = false;
                self.cursor = self.next_char_boundary(self.cursor);
                cx.notify();
            }
            "home" => {
                self.select_all = false;
                self.cursor = 0;
                cx.notify();
            }
            "end" => {
                self.select_all = false;
                self.cursor = self.value.len();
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

        let display_cursor = if self.masked {
            let chars_before = self.value[..self.cursor].chars().count();
            chars_before * '•'.len_utf8()
        } else {
            self.cursor
        };

        let content = if display_text.is_empty() && !is_focused {
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child(self.placeholder.clone())
                .into_any_element()
        } else if is_focused {
            let before = display_text[..display_cursor].to_string();
            let after = display_text[display_cursor..].to_string();
            h_flex()
                .flex_1()
                .overflow_hidden()
                .when(self.select_all && !display_text.is_empty(), |el| {
                    el.bg(theme.bg_selected)
                })
                .child(div().text_xs().text_color(theme.text_primary).child(before))
                .child(div().w(px(1.5)).h(px(14.0)).bg(theme.border_focus))
                .child(div().text_xs().text_color(theme.text_primary).child(after))
                .when(display_text.is_empty(), |el| {
                    el.child(
                        div()
                            .ml(px(2.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(self.placeholder.clone()),
                    )
                })
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(theme.text_primary)
                .overflow_hidden()
                .child(display_text)
                .into_any_element()
        };

        h_flex()
            .id(self.id.clone())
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
            .h(px(28.0))
            .w_full()
            .px(px(8.0))
            .rounded(px(5.0))
            .bg(theme.bg_editor)
            .border_1()
            .border_color(if is_focused {
                theme.border_focus
            } else {
                theme.border
            })
            .when(self.monospace, |el| el.font_family("Menlo"))
            .overflow_hidden()
            .cursor_text()
            .child(content)
    }
}
