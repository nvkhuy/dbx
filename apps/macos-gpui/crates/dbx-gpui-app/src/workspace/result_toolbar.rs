//! V1 query result surface chrome (`ContentArea.vue` `data-query-result-surface`):
//!
//! 1. The result toolbar `flex h-10 gap-1 border-b bg-muted/20 px-2`: pin (auto keep results),
//!    close result, the result set tab (`ResultSetNavigator`, active = `default` button), then on
//!    the right Smart Copy, Columns, Go to column, view options, maximize and hide.
//! 2. The `DataGrid` topbar `flex h-8 items-center border-b bg-muted/20`: the
//!    `QueryResultViewSwitcher` (Table Data / summary / chart / messages) in the leading slot,
//!    then `DataGridToolbar` (`QueryResultToolbarActions` explain + archive, the read-only badge,
//!    refresh, auto refresh, Transpose Row).

use dbx_gpui_grid::DataGridView;
use dbx_gpui_ui::{DbxTheme, lucide, with_alpha};
use gpui::{AnyElement, Context, Entity, Rgba, div, prelude::*, px};

use super::{BottomPaneMode, DbxWorkspace, TabContent};

/// shadcn ghost `Button` shell: `rounded-md`, `hover:bg-accent`.
fn ghost(id: &'static str, theme: &DbxTheme, h: f32) -> gpui::Stateful<gpui::Div> {
    let accent = theme.v1.accent;
    div()
        .id(id)
        .h(px(h))
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(theme.r_md())
        .cursor_pointer()
        .hover(move |s| s.bg(accent))
}

/// `variant=secondary|ghost size=sm class="h-5 text-xs"` view switch button.
fn view_button(
    id: &'static str,
    icon: Option<&'static str>,
    label: Option<&'static str>,
    active: bool,
    enabled: bool,
    theme: &DbxTheme,
) -> gpui::Stateful<gpui::Div> {
    let v1 = theme.v1;
    let fg = if active { v1.secondary_foreground } else { v1.foreground };
    let mut el = ghost(id, theme, 20.0)
        .gap(px(4.0))
        .text_size(px(12.0))
        .text_color(fg)
        .when(label.is_some(), |el| el.px(px(8.0)))
        .when(label.is_none(), |el| el.w(px(24.0)))
        .when(active, |el| el.bg(v1.secondary))
        .when(!enabled, |el| el.opacity(0.5).cursor_default());
    if let Some(icon) = icon {
        el = el.child(lucide(icon, 14.0, fg));
    }
    if let Some(label) = label {
        el = el.child(label);
    }
    el
}

impl DbxWorkspace {
    pub(super) fn active_sql_grid(&self) -> Option<Entity<DataGridView>> {
        match &self.tabs.get(self.active_tab_index)?.content {
            TabContent::Sql { grid, .. } => Some(grid.clone()),
            _ => None,
        }
    }

    fn select_result_view(&mut self, mode: BottomPaneMode, cx: &mut Context<Self>) {
        if mode == BottomPaneMode::Chart {
            if let Some(grid) = self.active_sql_grid() {
                let res = grid.read(cx).result();
                self.chart_view.update(cx, |c, cx| c.set_result(res, cx));
            }
        }
        self.bottom_mode = mode;
        cx.notify();
    }

    /// Row 1: the `h-10` result toolbar.
    pub(super) fn render_result_toolbar(&self, grid: &Entity<DataGridView>, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let v1 = theme.v1;
        let muted = v1.muted_foreground;
        let fg = v1.foreground;
        let g = grid.read(cx);
        let has_result = g.result().is_some();
        let tabular = has_result && self.bottom_mode == BottomPaneMode::DataGrid;
        let cols_open = g.is_column_layout_open();
        let goto_open = g.is_goto_column_open();
        let pinned = self.result_auto_keep;
        let fullscreen = self.result_fullscreen;

        // `h-6 w-7` icon buttons; shadcn sizes their icons to 16px.
        let icon_btn = |id: &'static str, icon: &'static str, color: Rgba| {
            ghost(id, &theme, 24.0).w(px(28.0)).child(lucide(icon, 16.0, color))
        };
        // `variant=ghost size=sm class="h-6 gap-1 px-1.5 text-xs"` labelled actions.
        let labelled = |id: &'static str, icon: &'static str, label: &'static str, active: bool| {
            ghost(id, &theme, 24.0)
                .gap(px(4.0))
                .px(px(6.0))
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(fg)
                .when(active, |el| el.bg(v1.accent))
                .child(lucide(icon, 16.0, fg))
                .child(label)
        };

        let grid_cols = grid.clone();
        let grid_goto = grid.clone();
        let grid_copy = grid.clone();
        let grid_close = grid.clone();

        div()
            .flex()
            .flex_row()
            .h(px(41.0))
            .w_full()
            .min_w(px(0.0))
            .flex_shrink_0()
            .items_center()
            .gap(px(4.0))
            .overflow_hidden()
            .border_b_1()
            .border_color(v1.border)
            .bg(with_alpha(v1.muted, 0.2))
            .px(px(8.0))
            .child(
                icon_btn("result-pin", "pin", if pinned { v1.primary } else { muted })
                    .when(pinned, |el| el.bg(with_alpha(v1.primary, 0.1)))
                    .on_click(cx.listener(|this, _ev, _w, cx| {
                        this.result_auto_keep = !this.result_auto_keep;
                        cx.notify();
                    })),
            )
            .child(icon_btn("result-close", "x", muted).on_click(cx.listener(move |this, _ev, _w, cx| {
                grid_close.update(cx, |g, cx| g.clear_output(cx));
                this.bottom_mode = BottomPaneMode::DataGrid;
                this.result_fullscreen = false;
                cx.notify();
            })))
            .child(div().mx(px(4.0)).h(px(16.0)).w(px(1.0)).flex_shrink_0().bg(v1.border))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w(px(160.0))
                    .h_full()
                    .items_center()
                    .px(px(4.0))
                    .child(
                        div()
                            .id("result-set-1")
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .px(px(8.0))
                            .rounded(theme.r_md())
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .map(|el| {
                                if self.bottom_mode == BottomPaneMode::DataGrid {
                                    el.bg(v1.primary)
                                        .text_color(v1.primary_foreground)
                                        .hover(move |s| s.bg(with_alpha(v1.primary, 0.9)))
                                } else {
                                    el.text_color(fg).hover(move |s| s.bg(v1.accent))
                                }
                            })
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.select_result_view(BottomPaneMode::DataGrid, cx);
                            }))
                            .child("Result 1"),
                    ),
            )
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.0))
                    .when(tabular, |el| {
                        el.child(
                            ghost("result-smart-copy", &theme, 20.0)
                                .gap(px(4.0))
                                .px(px(6.0))
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(fg)
                                .on_click(cx.listener(move |_this, _ev, _w, cx| {
                                    grid_copy.update(cx, |g, cx| g.copy_smart(cx));
                                }))
                                .child(lucide("copy", 16.0, fg))
                                .child("Smart Copy")
                                .child(lucide("chevron-down", 16.0, muted)),
                        )
                        .child(labelled("result-columns", "list-checks", "Columns", cols_open).on_click(
                            cx.listener(move |_this, _ev, _w, cx| {
                                grid_cols.update(cx, |g, cx| g.toggle_column_layout(cx));
                            }),
                        ))
                        .child(labelled("result-goto-col", "columns-3", "Go to column", goto_open).on_click(
                            cx.listener(move |_this, _ev, _w, cx| {
                                grid_goto.update(cx, |g, cx| g.toggle_goto_column(cx));
                            }),
                        ))
                        .child(icon_btn("result-view-options", "wrench", fg))
                    })
                    .child(
                        icon_btn("result-fullscreen", if fullscreen { "minimize-2" } else { "maximize-2" }, muted)
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.result_fullscreen = !this.result_fullscreen;
                                cx.notify();
                            })),
                    )
                    .child(icon_btn("result-hide", "chevron-down", muted).on_click(cx.listener(|this, _ev, _w, cx| {
                        this.results_pane_open = false;
                        this.result_fullscreen = false;
                        cx.notify();
                    }))),
            )
            .into_any_element()
    }

    /// Row 2: the `DataGrid` topbar (`h-8 border-b bg-muted/20`).
    pub(super) fn render_result_topbar(&self, grid: &Entity<DataGridView>, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let v1 = theme.v1;
        let muted = v1.muted_foreground;
        let fg = v1.foreground;
        let g = grid.read(cx);
        let has_result = g.result().is_some();
        let read_only = has_result && !g.is_table_scoped();
        let transposed = g.is_transposed();
        let mode = self.bottom_mode;
        let can_explain = self.explain_view.read(cx).has_output();
        // V1 `hasExecutionSummary` / `canShowMessagesOutput`.
        let can_summary = has_result || g.error_message().is_some() || g.is_loading();
        let can_messages = g.result().is_some_and(|r| !r.messages.is_empty());

        let grid_refresh = grid.clone();
        let grid_transpose = grid.clone();
        let grid_export = grid.clone();

        // `data-grid-topbar-action-button--compact`: a 20px icon-only button.
        let compact_action = |id: &'static str, icon: &'static str, color: Rgba| {
            ghost(id, &theme, 20.0).w(px(20.0)).child(lucide(icon, 16.0, color))
        };

        div()
            .flex()
            .flex_row()
            .h(px(33.0))
            .w_full()
            .min_w(px(0.0))
            .flex_shrink_0()
            .items_center()
            .border_b_1()
            .border_color(v1.border)
            .bg(with_alpha(v1.muted, 0.2))
            // Leading slot: `QueryResultViewSwitcher` (compact) in a `border-r` cell.
            .child(
                div()
                    .flex()
                    .flex_row()
                    .h_full()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(4.0))
                    .border_r_1()
                    .border_color(v1.border)
                    .child(
                        view_button("result-view-table", None, Some("Table Data"), mode == BottomPaneMode::DataGrid, true, &theme)
                            .on_click(cx.listener(|this, _ev, _w, cx| {
                                this.select_result_view(BottomPaneMode::DataGrid, cx)
                            })),
                    )
                    .child(
                        view_button("result-view-summary", Some("list-checks"), None, mode == BottomPaneMode::Summary, can_summary, &theme)
                            .when(can_summary, |el| {
                                el.on_click(cx.listener(|this, _ev, _w, cx| {
                                    this.select_result_view(BottomPaneMode::Summary, cx)
                                }))
                            }),
                    )
                    .child(
                        view_button("result-view-chart", Some("chart-column"), None, mode == BottomPaneMode::Chart, has_result, &theme)
                            .when(has_result, |el| {
                                el.on_click(cx.listener(|this, _ev, _w, cx| {
                                    this.select_result_view(BottomPaneMode::Chart, cx)
                                }))
                            }),
                    )
                    .child(
                        view_button("result-view-messages", Some("message-square-text"), None, mode == BottomPaneMode::Messages, can_messages, &theme)
                            .when(can_messages, |el| {
                                el.on_click(cx.listener(|this, _ev, _w, cx| {
                                    this.select_result_view(BottomPaneMode::Messages, cx)
                                }))
                            }),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(4.0))
                    // `QueryResultToolbarActions`: explain + result archive, `border-r px-1`.
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .px(px(4.0))
                            .border_r_1()
                            .border_color(v1.border)
                            .child(
                                view_button("result-view-explain", Some("git-branch"), None, mode == BottomPaneMode::ExplainPlan, can_explain, &theme)
                                    .when(can_explain, |el| {
                                        el.on_click(cx.listener(|this, _ev, _w, cx| {
                                            this.select_result_view(BottomPaneMode::ExplainPlan, cx)
                                        }))
                                    }),
                            )
                            .child(
                                compact_action("result-archive", "archive", muted)
                                    .w(px(24.0))
                                    .when(!has_result, |el| el.opacity(0.5))
                                    .on_click(cx.listener(move |_this, _ev, _w, cx| {
                                        grid_export.update(cx, |g, cx| g.toggle_export_menu(cx));
                                    })),
                            ),
                    )
                    .when(read_only, |el| {
                        el.child(
                            div()
                                .h(px(20.0))
                                .flex()
                                .items_center()
                                .px(px(6.0))
                                .rounded(theme.r_sm())
                                .border_1()
                                .border_color(with_alpha(muted, 0.3))
                                .bg(with_alpha(v1.muted, 0.6))
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(muted)
                                .child("Read-only result"),
                        )
                    })
                    .child(compact_action("result-refresh", "refresh-ccw", fg).on_click(cx.listener(
                        move |_this, _ev, _w, cx| {
                            grid_refresh.update(cx, |g, cx| g.request_refresh(cx));
                        },
                    )))
                    .child(grid.update(cx, |g, cx| g.render_auto_refresh_control(cx)))
                    .child(
                        ghost("result-transpose", &theme, 20.0)
                            .px(px(6.0))
                            .gap(px(4.0))
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if transposed { v1.primary } else { fg })
                            .when(transposed, |el| el.bg(with_alpha(v1.primary, 0.1)))
                            .when(!has_result, |el| el.opacity(0.5))
                            .on_click(cx.listener(move |_this, _ev, _w, cx| {
                                grid_transpose.update(cx, |g, cx| g.toggle_transpose(cx));
                            }))
                            .child(lucide("rows-3", 16.0, if transposed { v1.primary } else { fg }))
                            .child("Transpose Row"),
                    ),
            )
            .into_any_element()
    }
}
