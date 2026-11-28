use gpui::{Div, ElementId, SharedString, Stateful, div, prelude::*, px};

use crate::DbxTheme;

pub fn h_flex() -> Div {
    div().flex().flex_row().items_center()
}

pub fn v_flex() -> Div {
    div().flex().flex_col()
}

/// Clean flat ghost-style button matching DBX main's toolbar & grid actions (no heavy border clutter).
pub fn toolbar_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &DbxTheme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(8.0))
        .py(px(4.0))
        .rounded(theme.r_sm())
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.text_primary)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover({
            let bg = theme.bg_hover;
            move |s| s.bg(bg)
        })
        .child(label.into())
}

pub fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &DbxTheme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(10.0))
        .py(px(4.0))
        .rounded(theme.r_sm())
        .bg(theme.accent)
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(gpui::rgb(0xffffff))
        .whitespace_nowrap()
        .cursor_pointer()
        .hover({
            let bg = theme.accent_hover;
            move |s| s.bg(bg)
        })
        .child(label.into())
}

pub fn danger_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &DbxTheme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(9.0))
        .py(px(4.0))
        .rounded(theme.r_sm())
        .bg(theme.danger_bg)
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.danger)
        .whitespace_nowrap()
        .cursor_pointer()
        .child(label.into())
}

pub fn badge(label: impl Into<SharedString>, theme: &DbxTheme) -> Div {
    div()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(theme.r_sm())
        .bg(theme.bg_elevated)
        .text_xs()
        .text_color(theme.text_secondary)
        .whitespace_nowrap()
        .child(label.into())
}

pub fn section_header(label: impl Into<SharedString>, theme: &DbxTheme) -> Div {
    div()
        .px(px(10.0))
        .py(px(5.0))
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(label.into())
}
