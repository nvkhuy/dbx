use gpui::{Div, ElementId, MouseButton, Point, Pixels, SharedString, Stateful, div, prelude::*, px, rgb};

use crate::{DbxIcon, DbxTheme, h_flex, icon, v_flex};

/// Reusable context menu item model used by Sidebar, Tab Bar, SQL Editor, and Data Grid.
#[derive(Clone, Debug)]
pub enum ContextMenuItem {
    Action {
        id: SharedString,
        label: SharedString,
        shortcut: Option<SharedString>,
        icon: Option<DbxIcon>,
        destructive: bool,
        disabled: bool,
    },
    Header(SharedString),
    Separator,
}

impl ContextMenuItem {
    pub fn action(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self::Action {
            id: id.into(),
            label: label.into(),
            shortcut: None,
            icon: None,
            destructive: false,
            disabled: false,
        }
    }

    pub fn with_shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        if let Self::Action { shortcut: s, .. } = &mut self {
            *s = Some(shortcut.into());
        }
        self
    }

    pub fn with_icon(mut self, ic: DbxIcon) -> Self {
        if let Self::Action { icon: i, .. } = &mut self {
            *i = Some(ic);
        }
        self
    }

    pub fn destructive(mut self) -> Self {
        if let Self::Action { destructive: d, .. } = &mut self {
            *d = true;
        }
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        if let Self::Action { disabled: d, .. } = &mut self {
            *d = is_disabled;
        }
        self
    }
}

/// Active context menu overlay state positioned at cursor coordinates.
#[derive(Clone, Debug)]
pub struct ContextMenuState {
    pub position: Point<Pixels>,
    pub items: Vec<ContextMenuItem>,
}

/// Render a viewport-clamped floating context menu with click-outside dismissal.
pub fn render_context_menu(
    menu: &ContextMenuState,
    window_width: f32,
    window_height: f32,
    theme: &DbxTheme,
    on_select: impl Fn(SharedString, &mut gpui::Window, &mut gpui::App) + 'static + Clone,
    on_close: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static + Clone,
) -> Stateful<Div> {
    let est_width = 232.0f32;
    let est_height = (menu.items.len() as f32 * 28.0 + 16.0).min(460.0);
    let x = f32::from(menu.position.x).min((window_width - est_width - 12.0).max(8.0)).max(8.0);
    let y = f32::from(menu.position.y).min((window_height - est_height - 12.0).max(8.0)).max(8.0);

    let on_close_bg = on_close.clone();
    let on_close_right = on_close.clone();

    div()
        .id("dbx-context-menu-backdrop")
        .absolute()
        .inset_0()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            on_close_bg(window, cx);
        })
        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
            on_close_right(window, cx);
        })
        .child(
            v_flex()
                .id("dbx-context-menu-surface")
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(est_width))
                .max_h(px(460.0))
                .overflow_y_scroll()
                .py(px(4.0))
                .rounded(theme.r_md())
                .bg(theme.bg_popover)
                .border_1()
                .border_color(theme.border)
                .shadow_lg()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .children(menu.items.iter().enumerate().map(|(idx, item)| match item {
                    ContextMenuItem::Separator => div()
                        .my(px(4.0))
                        .h(px(1.0))
                        .bg(theme.border)
                        .into_any_element(),
                    ContextMenuItem::Header(title) => div()
                        .px(px(10.0))
                        .py(px(3.0))
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(title.clone())
                        .into_any_element(),
                    ContextMenuItem::Action {
                        id,
                        label,
                        shortcut,
                        icon: ic,
                        destructive,
                        disabled,
                    } => {
                        let action_id = id.clone();
                        let on_sel = on_select.clone();
                        let on_cls = on_close.clone();
                        let is_disabled = *disabled;
                        let is_destructive = *destructive;
                        let fg = if is_disabled {
                            theme.text_muted
                        } else if is_destructive {
                            theme.danger
                        } else {
                            theme.text_primary
                        };
                        let hover_bg = if is_destructive {
                            theme.danger_bg
                        } else {
                            theme.bg_hover
                        };
                        h_flex()
                            .id(SharedString::from(format!("ctx-item-{idx}-{id}")))
                            .mx(px(4.0))
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .text_xs()
                            .text_color(fg)
                            .when(!is_disabled, |el| {
                                el.cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg))
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        cx.stop_propagation();
                                        on_cls(window, cx);
                                        on_sel(action_id.clone(), window, cx);
                                    })
                            })
                            .when_some(*ic, |el, icon_kind| el.child(icon(icon_kind, 13.0, fg)))
                            .child(div().flex_1().truncate().child(label.clone()))
                            .when_some(shortcut.clone(), |el, sc| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(sc),
                                )
                            })
                            .into_any_element()
                    }
                })),
        )
}

/// Persistent or transient toast notification entry (`V1_UI_UX_SPECIFICATION.md` §3.2).
#[derive(Clone, Debug)]
pub struct ToastEntry {
    pub id: u64,
    pub message: SharedString,
    pub loading: bool,
    pub is_error: bool,
    pub action_label: Option<SharedString>,
}

/// Toggle switch primitive matching `v1` Settings & Dialog switches.
pub fn toggle_switch(
    id: impl Into<ElementId>,
    checked: bool,
    theme: &DbxTheme,
) -> Stateful<Div> {
    let track_bg = if checked { theme.accent } else { theme.bg_elevated };
    div()
        .id(id)
        .w(px(32.0))
        .h(px(18.0))
        .p(px(2.0))
        .rounded(px(999.0))
        .bg(track_bg)
        .border_1()
        .border_color(if checked { theme.accent } else { theme.border })
        .flex()
        .items_center()
        .when(checked, |el| el.justify_end())
        .cursor_pointer()
        .child(
            div()
                .w(px(12.0))
                .h(px(12.0))
                .rounded(px(999.0))
                .bg(rgb(0xffffff)),
        )
}

/// Checkbox control primitive.
pub fn checkbox_control(
    id: impl Into<ElementId>,
    checked: bool,
    theme: &DbxTheme,
) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(15.0))
        .h(px(15.0))
        .rounded(px(3.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .border_1()
        .border_color(if checked { theme.accent } else { theme.border })
        .bg(if checked { theme.accent } else { theme.bg_editor })
        .when(checked, |el| {
            el.child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(rgb(0xffffff))
                    .child("✓"),
            )
        })
}

/// Compact keyboard shortcut cap chip.
pub fn kbd_chip(label: impl Into<SharedString>, theme: &DbxTheme) -> Div {
    div()
        .px(px(5.0))
        .py(px(1.5))
        .rounded(px(4.0))
        .bg(theme.bg_elevated)
        .border_1()
        .border_color(theme.border)
        .text_xs()
        .text_color(theme.text_secondary)
        .whitespace_nowrap()
        .child(label.into())
}

/// PROD safety badge (`V1_UI_UX_SPECIFICATION.md` §8.2).
pub fn prod_badge(theme: &DbxTheme) -> Div {
    div()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .bg(theme.danger_bg)
        .border_1()
        .border_color(theme.danger)
        .text_xs()
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(theme.danger)
        .whitespace_nowrap()
        .child("PROD")
}

/// Read-Only / temporary unlock countdown badge (`V1_UI_UX_SPECIFICATION.md` §8.2).
pub fn readonly_badge(unlock_remaining_secs: Option<u64>, theme: &DbxTheme) -> Div {
    match unlock_remaining_secs {
        Some(secs) if secs > 0 => {
            let mins = secs / 60;
            let rem = secs % 60;
            div()
                .px(px(5.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .bg(theme.warning_bg)
                .border_1()
                .border_color(theme.warning)
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.warning)
                .whitespace_nowrap()
                .child(format!("UNLOCK {mins}:{rem:02}"))
        }
        _ => div()
            .px(px(5.0))
            .py(px(1.0))
            .rounded(px(4.0))
            .bg(theme.bg_elevated)
            .border_1()
            .border_color(theme.border)
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.text_secondary)
            .whitespace_nowrap()
            .child("RO"),
    }
}
