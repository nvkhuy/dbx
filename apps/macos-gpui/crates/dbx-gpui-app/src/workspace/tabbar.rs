//! V1 `EditorGroupTabBar.vue` (horizontal, `tabGroupMode: none`) + `appTabBar.css`.
//!
//! Separated layout: `h-10 items-center px-2 border-b` (`.app-tab-bar { background: var(--dbx-chrome) }`), a `.tab-organization-button`
//! (ListFilter), the pill strip (`py-1.5`, `column-gap: 4px`) and the trailing New Query
//! `.tab-bar-action-button` (FilePlus2). Classic layout: `h-9 bg-muted`, flush `h-full` pills with
//! `border-r` and a 2px bottom indicator on the active tab.
//!
//! Pills follow `tabColorStyle` (`lib/tabs/tabPresentation.ts`): a connection-colored wash
//! (configured `color`, else the FNV-hashed HSL color V1 generates), `.24/.09` background and
//! `.72/.18` border for active/inactive tabs.

use dbx_gpui_ui::{DbxTheme, lucide, with_alpha};
use gpui::{
    AnyElement, Context, MouseButton, MouseDownEvent, Rgba, Window, div, prelude::*,
    px,
};

use super::{
    ContextMenuItem, ContextMenuState, ContextMenuTarget, DbxWorkspace, HoverTooltipKind,
    TabContent, WorkspaceTab,
};

/// Linear sRGB mix (`color-mix(in srgb, a t, b)`).
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba {
        r: a.r * t + b.r * (1.0 - t),
        g: a.g * t + b.g * (1.0 - t),
        b: a.b * t + b.b * (1.0 - t),
        a: a.a * t + b.a * (1.0 - t),
    }
}

fn hex(c: u32) -> Rgba {
    gpui::rgb(c)
}

/// `tabConnectionGeneratedColor`: FNV-1a over UTF-16 code points → HSL(h, 68%, 52%).
pub(super) fn generated_connection_color(connection_id: &str) -> Rgba {
    let mut hash: u32 = 2166136261;
    for ch in connection_id.chars() {
        hash ^= ch as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let hue = (hash % 360) as f32;
    let (s, l) = (0.68f32, 0.52f32);
    let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let sector = hue / 60.0;
    let x = chroma * (1.0 - ((sector % 2.0) - 1.0).abs());
    let m = l - chroma / 2.0;
    let (r, g, b) = match sector {
        s if s < 1.0 => (chroma, x, 0.0),
        s if s < 2.0 => (x, chroma, 0.0),
        s if s < 3.0 => (0.0, chroma, x),
        s if s < 4.0 => (0.0, x, chroma),
        s if s < 5.0 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let q = |v: f32| ((v + m) * 255.0).round() / 255.0;
    Rgba { r: q(r), g: q(g), b: q(b), a: 1.0 }
}

/// V1 `TabModeIcon` + `tabIconClass` for the GPUI tab kinds.
fn tab_mode_icon(tab: &WorkspaceTab, theme: &DbxTheme) -> (&'static str, Rgba) {
    let dark = theme.is_dark;
    let blue_600 = if dark { hex(0x60a5fa) } else { hex(0x2563eb) };
    match &tab.content {
        TabContent::TableData { .. } => ("table", hex(0x22c55e)),
        TabContent::Sql { .. } => ("file-code", hex(0x60a5fa)),
        TabContent::Redis { .. } => ("database", hex(0xf87171)),
        TabContent::Mongo { .. } => ("table", hex(0x4ade80)),
        TabContent::Elasticsearch { .. } => ("search", blue_600),
        TabContent::Mq { .. } => ("layers", blue_600),
        TabContent::ObjectBrowser { .. } => {
            ("table-properties", if dark { hex(0xfbbf24) } else { hex(0xf59e0b) })
        }
        TabContent::Transfer { .. } => ("arrow-left-right", blue_600),
        TabContent::Diff { .. } => ("git-compare", blue_600),
        TabContent::Diagram { .. } => ("network", blue_600),
        TabContent::Admin { .. } => ("users-round", theme.v1.primary),
        TabContent::Settings { .. } => ("settings", if dark { hex(0x38bdf8) } else { hex(0x0284c7) }),
    }
}

impl DbxWorkspace {
    /// Connection color for a tab: the configured `color`, else V1's generated hue.
    fn tab_connection_color(&self, connection_id: &str) -> Rgba {
        self.connections
            .iter()
            .find(|c| c.id == connection_id)
            .and_then(|c| c.color.as_deref())
            .and_then(super::sidebar::parse_hex_color)
            .unwrap_or_else(|| generated_connection_color(connection_id))
    }

    /// (background, hover background, border, bottom indicator) for one pill.
    fn tab_pill_colors(&self, tab: &WorkspaceTab, active: bool, classic: bool) -> (Option<Rgba>, Rgba, Rgba, Option<Rgba>) {
        let theme = &self.theme;
        let fg = theme.v1.foreground;
        let bg = theme.v1.background;
        // `.app-tab-pill` border: color-mix(foreground 14% / 42% active, border).
        let base_border = mix(fg, theme.v1.border, if active { 0.42 } else { 0.14 });
        let default_hover = with_alpha(fg, 0.08);
        let active_bg = mix(fg, bg, 0.18);
        let indicator = classic.then(|| with_alpha(fg, 0.72));
        let conn = tab
            .connection_id
            .as_deref()
            .filter(|_| !matches!(tab.content, TabContent::Settings { .. }));
        let colorize = self.v1_colorize_tabs && (self.v1_colorize_tabs_scope != "active" || active);
        match conn {
            Some(cid) if colorize => {
                // Ungrouped inactive tabs keep a wash only for a configured color.
                let configured = self
                    .connections
                    .iter()
                    .find(|c| c.id == cid)
                    .is_some_and(|c| c.color.as_deref().is_some_and(|s| !s.is_empty()));
                if !active && self.v1_colorize_tabs_scope == "active" && !configured {
                    return (None, default_hover, base_border, None);
                }
                let color = self.tab_connection_color(cid);
                if classic {
                    (
                        Some(with_alpha(color, if active { 0.24 } else { 0.07 })),
                        with_alpha(color, 0.14),
                        base_border,
                        active.then_some(indicator).flatten(),
                    )
                } else {
                    (
                        Some(with_alpha(color, if active { 0.24 } else { 0.09 })),
                        with_alpha(color, 0.16),
                        with_alpha(color, if active { 0.72 } else { 0.18 }),
                        None,
                    )
                }
            }
            _ => {
                if !active {
                    (None, default_hover, base_border, None)
                } else if classic {
                    (Some(active_bg), default_hover, base_border, indicator)
                } else {
                    (Some(active_bg), default_hover, theme.v1.ring, None)
                }
            }
        }
    }

    fn render_tab_pill(&self, idx: usize, tab: &WorkspaceTab, classic: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let active = !self.show_welcome && idx == self.active_tab_index;
        let (bg, hover_bg, border, indicator) = self.tab_pill_colors(tab, active, classic);
        let (icon_name, icon_color) = tab_mode_icon(tab, &theme);
        let is_pinned = tab.pinned;
        let text_color = if active { theme.v1.foreground } else { with_alpha(theme.v1.foreground, 0.7) };
        let title = tab.title.clone();
        let tab_id = tab.id;

        let mut pill = div()
            .id(("workspace-tab", tab_id))
            .relative()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .whitespace_nowrap()
            .text_color(text_color)
            .when_some(bg, |el, bg| el.bg(bg))
            .when(!active, move |el| el.hover(move |s| s.bg(hover_bg).text_color(with_alpha(theme.v1.foreground, 0.9))));
        pill = if classic {
            pill.h_full()
                .font_weight(gpui::FontWeight::MEDIUM)
                .border_r_1()
                .border_color(mix(theme.v1.border, theme.v1.background, 0.8))
                .when(active && bg.is_none(), |el| el.bg(theme.v1.background))
                .when_some(indicator, |el, c| {
                    el.child(div().absolute().left_0().right_0().bottom_0().h(px(2.0)).bg(c))
                })
        } else {
            pill.h(px(28.0))
                .rounded(theme.r_md())
                .border(px(0.5))
                .border_color(border)
                .when(active, |el| el.font_weight(gpui::FontWeight::MEDIUM))
        };

        pill.on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.close_tab(idx, cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                this.context_menu = Some((
                    ContextMenuState {
                        position: ev.position,
                        items: vec![
                            ContextMenuItem::action("tab-pin", if is_pinned { "Unpin Tab" } else { "Pin Tab" }),
                            ContextMenuItem::action("tab-dup", "Duplicate SQL Tab"),
                            ContextMenuItem::Separator,
                            ContextMenuItem::action("tab-close-others", "Close Other Tabs"),
                            ContextMenuItem::action("tab-close-all", "Close All Tabs"),
                            ContextMenuItem::action("tab-reopen", "Reopen Closed Tab").with_shortcut("⇧⌘T"),
                        ],
                    },
                    ContextMenuTarget::Tab(idx),
                ));
                cx.notify();
            }),
        )
        .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
            if *hovered {
                this.hover_tooltip = Some(HoverTooltipKind::Tab(idx));
            } else if this.hover_tooltip == Some(HoverTooltipKind::Tab(idx)) {
                this.hover_tooltip = None;
            }
            cx.notify();
        }))
        .on_click(cx.listener(move |this, _ev, _window, cx| {
            this.active_tab_index = idx;
            this.show_welcome = false;
            cx.notify();
        }))
        .child(div().flex_shrink_0().child(lucide(icon_name, 14.0, icon_color)))
        .child(
            div()
                .flex()
                .flex_row()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(2.0))
                .overflow_hidden()
                .text_color(theme.v1.foreground)
                .when(tab.dirty, |el| el.child("*"))
                .child(div().min_w(px(0.0)).truncate().text_color(text_color).child(title)),
        )
        .when(is_pinned, |el| {
            el.child(div().flex_shrink_0().p(px(2.0)).rounded(theme.r_sm()).child(lucide("pin", 12.0, theme.v1.primary)))
        })
        .child(
            div()
                .id(("tab-close", tab_id))
                .flex_shrink_0()
                .p(px(2.0))
                .rounded(theme.r_sm())
                .hover(move |s| s.bg(with_alpha(theme.v1.muted_foreground, 0.2)))
                .on_click(cx.listener(move |this, _ev, _window, cx| {
                    cx.stop_propagation();
                    this.close_tab(idx, cx);
                }))
                .child(lucide("x", 12.0, text_color)),
        )
        .into_any_element()
    }

    pub(super) fn render_tab_bar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let classic = !self.prefs.floating_panels;
        let muted_fg = theme.v1.muted_foreground;

        // `.tab-organization-button` / `.tab-bar-action-button`: 28px, transparent border,
        // hover border + bg-muted + foreground.
        let action_button = |id: &'static str, icon_name: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(theme.r_md())
                .border_1()
                .border_color(gpui::transparent_black())
                .hover(move |s| s.border_color(theme.v1.border).bg(theme.v1.muted))
                .child(lucide(icon_name, 16.0, muted_fg))
        };

        let pills: Vec<AnyElement> = (0..self.tabs.len())
            .map(|idx| self.render_tab_pill(idx, &self.tabs[idx], classic, cx))
            .collect();

        let strip = div()
            .id("app-tab-strip")
            .flex()
            .flex_row()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .items_center()
            .overflow_x_scroll()
            .when(!classic, |el| el.py(px(6.0)).gap(px(4.0)))
            .children(pills);

        div()
            .flex()
            .flex_row()
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .when(classic, |el| el.h(px(36.0)).items_stretch().bg(theme.v1.chrome))
            .when(!classic, |el| {
                el.h(px(40.0)).items_center().px(px(8.0)).bg(theme.v1.chrome)
            })
            .border_b_1()
            .border_color(theme.v1.border)
            .child(
                action_button("tab-organization", "list-filter")
                    .mx(px(4.0))
                    .when(classic, |el| el.mt(px(4.0))),
            )
            .child(strip)
            .child(
                action_button("tab-new-query", "file-plus-corner")
                    .mx(px(2.0))
                    .when(classic, |el| el.mt(px(4.0)))
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.open_new_query_for_active_context(cx);
                    })),
            )
            .into_any_element()
    }
}
