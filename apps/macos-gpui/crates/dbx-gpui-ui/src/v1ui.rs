//! GPUI ports of the V1 shadcn/Tailwind building blocks.
//!
//! Each helper mirrors one V1 class recipe exactly (sizes in CSS px, Tailwind scale):
//! - `ghost_text_button`  = `<Button variant="ghost" size="sm" class="h-8 px-2 text-xs gap-1">` (AppToolbar text buttons)
//! - `ghost_icon_button`  = `<Button variant="ghost" size="icon" class="h-8 w-8">` + `.toolbar-panel-status` dot
//! - `menu_surface`/`menu_item`/`menu_separator` = `LightDropdown` + `.cn-menu-translucent`
//!
//! Keep these the single source for V1 control geometry so views stop hand-tuning pixels.

use gpui::{
    BoxShadow, Div, ElementId, Hsla, SharedString, Stateful, div, point, prelude::*, px, rgba,
};

use crate::icons::lucide;
use crate::theme::{DbxTheme, with_alpha};

/// Tailwind font sizes in px.
pub const TEXT_XS: f32 = 12.0;
pub const TEXT_SM: f32 = 14.0;

fn ghost_hover_bg(theme: &DbxTheme) -> gpui::Rgba {
    // `hover:bg-muted dark:hover:bg-muted/50`
    if theme.is_dark {
        with_alpha(theme.v1.muted, 0.5)
    } else {
        theme.v1.muted
    }
}

/// `variant="ghost" size="sm" class="h-8 px-2 text-xs gap-1 leading-none"` with a `h-3.5 w-3.5` Lucide icon.
pub fn ghost_text_button(
    id: impl Into<ElementId>,
    icon_name: &str,
    label: impl Into<SharedString>,
    theme: &DbxTheme,
) -> Stateful<Div> {
    let hover = ghost_hover_bg(theme);
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(32.0))
        .px(px(8.0))
        .gap(px(4.0))
        .rounded(theme.r_md())
        .text_size(px(TEXT_XS))
        .line_height(px(TEXT_XS))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.v1.foreground)
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover))
        .child(lucide(icon_name, 14.0, theme.v1.foreground))
        .child(
            // `translate-y-px` on the label span.
            div().pt(px(1.0)).child(label.into()),
        )
}

/// `variant="ghost" size="icon" class="toolbar-action-button h-8 w-8"`; `active` adds
/// `bg-accent`, primary icon tint (`.toolbar-action-icon--active`) and the 3px status dot.
pub fn ghost_icon_button(
    id: impl Into<ElementId>,
    icon_name: &str,
    active: bool,
    theme: &DbxTheme,
) -> Stateful<Div> {
    let hover = ghost_hover_bg(theme);
    let icon_color = if active { theme.v1.primary } else { theme.v1.foreground };
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(32.0))
        .rounded(theme.r_md())
        .when(active, |el| el.bg(theme.v1.accent))
        .hover(move |s| s.bg(hover))
        .child(
            div()
                .when(active, |el| el.mt(px(-1.0)))
                .child(lucide(icon_name, if active { 17.0 } else { 16.0 }, icon_color)),
        )
        .when(active, |el| el.child(panel_status_dot(theme)))
}

/// `.toolbar-panel-status`: 3px primary dot, 3px above the bottom edge, centered.
pub fn panel_status_dot(theme: &DbxTheme) -> Div {
    div()
        .absolute()
        .bottom(px(3.0))
        .left(px(14.5))
        .size(px(3.0))
        .rounded_full()
        .bg(theme.v1.primary)
}

/// `.cn-menu-translucent` dropdown surface: `rounded-md p-1 min-w-32`, opaque popover,
/// 1px hairline border and `0 12px 32px` shadow.
pub fn menu_surface(theme: &DbxTheme) -> Div {
    let (bg, border, shadow) = if theme.is_dark {
        (rgba(0x171717ff), rgba(0xffffff1f), Hsla::from(rgba(0x00000073)))
    } else {
        (rgba(0xffffffff), rgba(0x0000001a), Hsla::from(rgba(0x0000001f)))
    };
    div()
        .flex()
        .flex_col()
        .min_w(px(128.0))
        .p(px(4.0))
        .rounded(theme.r_md())
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(theme.v1.popover_foreground)
        .shadow(vec![BoxShadow {
            color: shadow,
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(32.0),
            spread_radius: px(0.0),
            inset: false,
        }])
}

/// `LightDropdown` item: `flex items-center gap-1.5 rounded-md px-1.5 py-1 text-sm
/// hover:bg-accent`, icon `h-3 w-3 text-muted-foreground`.
pub fn menu_item(
    id: impl Into<ElementId>,
    icon_name: Option<&str>,
    label: impl Into<SharedString>,
    disabled: bool,
    theme: &DbxTheme,
) -> Stateful<Div> {
    let hover_bg = theme.v1.accent;
    let hover_fg = theme.v1.accent_foreground;
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(6.0))
        .px(px(6.0))
        .py(px(4.0))
        .rounded(theme.r_md())
        .text_size(px(TEXT_SM))
        .line_height(px(20.0))
        .when(disabled, |el| el.opacity(0.5))
        .when(!disabled, |el| el.hover(move |s| s.bg(hover_bg).text_color(hover_fg)))
        .when_some(icon_name, |el, name| {
            el.child(lucide(name, 12.0, theme.v1.muted_foreground))
        })
        .child(div().min_w_0().flex_1().truncate().child(label.into()))
}

/// `bg-border -mx-1 my-1 h-px`.
pub fn menu_separator(theme: &DbxTheme) -> Div {
    div().mx(px(-4.0)).my(px(4.0)).h(px(1.0)).bg(theme.v1.border)
}

/// `ConnectionBadgeIcon` (sidebar `badge` icon style): 16px rounded-[4px] square in the engine
/// brand color (`#737373` while disconnected) with the white engine mark inset 2px.
/// Returns `None` when V1 has no badge art for `logo_key` (caller falls back to the logo).
pub fn connection_badge(logo_key: &str, connected: bool) -> Option<Div> {
    let path = format!("sidebar_badges/{logo_key}.svg");
    crate::badge_assets::sidebar_badge_svg_bytes(&path)?;
    let color = crate::badge_assets::sidebar_badge_color(logo_key).unwrap_or(0x315f9b);
    let bg = if connected { gpui::rgb(color) } else { gpui::rgb(0x737373) };
    // `.connection-badge[data-connection-badge="redis"] .connection-badge__mark { inset: 20% }`
    let inset = if logo_key == "redis" { 3.2 } else { 2.0 };
    Some(
        div()
            .relative()
            .flex_shrink_0()
            .size(px(16.0))
            .rounded(px(4.0))
            .overflow_hidden()
            .bg(bg)
            .child(
                gpui::svg()
                    .absolute()
                    .top(px(inset))
                    .left(px(if logo_key == "sqlserver" { 2.0 } else { inset }))
                    .size(px(16.0 - inset * 2.0))
                    .path(path)
                    .text_color(gpui::rgb(0xffffff)),
            ),
    )
}
