//! V1 `ContentArea.vue` data-mode toolbar row (`data-toolbar-row`):
//! `h-9 border-b bg-background/80 px-3 gap-2 text-xs`, a capped context breadcrumb
//! (`Database` connection button / `schema@database` / ChevronRight / filled table chip /
//! "N Columns") and ghost `h-5 px-1.5 text-xs` actions. Like V1, actions only appear once the
//! grid is mounted (not in the "Table data needs to be reloaded" state).

use dbx_gpui_grid::DataGridView;
use dbx_gpui_ui::{lucide, with_alpha};
use gpui::{AnyElement, Context, Entity, SharedString, div, prelude::*, px};

use super::{DbxWorkspace, TabContent, TableTabMode, TransferSubTab};

pub(super) struct TableHeaderInfo {
    pub connection_name: String,
    pub database: String,
    pub schema: Option<String>,
    pub table_name: String,
    pub column_count: Option<usize>,
    pub mode: TableTabMode,
    pub grid: Entity<DataGridView>,
}

impl DbxWorkspace {
    pub(super) fn render_table_data_header(&self, info: TableHeaderInfo, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let muted = theme.v1.muted_foreground;
        let fg = theme.v1.foreground;
        let grid_state = info.grid.read(cx);
        let has_result = grid_state.result().is_some_and(|r| !r.columns.is_empty());
        let mounted = !grid_state.needs_reload();
        let col_layout_open = grid_state.is_column_layout_open();
        let goto_open = grid_state.is_goto_column_open();
        let info_open = grid_state.is_detail_drawer_open();
        let cur_mode = info.mode;

        // shadcn `Button variant=ghost size=sm` + `h-5 text-xs px-1.5`.
        let action = move |id: &'static str, icon_name: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(px(4.0))
                .h(px(20.0))
                .px(px(6.0))
                .rounded(theme.r_md())
                .border_1()
                .border_color(gpui::transparent_black())
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(fg)
                .whitespace_nowrap()
                .when(active, |el| el.bg(theme.v1.accent))
                .hover(move |s| s.bg(theme.v1.muted))
                .child(lucide(icon_name, 14.0, fg))
                .child(label)
        };

        let db_label = match info.schema.as_deref() {
            Some(sc) if !sc.is_empty() => format!("{sc}@{}", info.database),
            _ => info.database.clone(),
        };
        let crumb_button = |id: &'static str| {
            div()
                .id(id)
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .px(px(4.0))
                .py(px(2.0))
                .rounded(theme.r_sm())
                .text_color(muted)
                .hover(move |s| s.bg(theme.v1.accent).text_color(theme.v1.accent_foreground))
        };

        let breadcrumb = div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w(px(288.0))
            .items_center()
            .gap(px(4.0))
            .overflow_hidden()
            .when(!info.connection_name.trim().is_empty(), |el| {
                el.child(
                    crumb_button("data-header-connection")
                        .min_w(px(56.0))
                        .max_w(px(208.0))
                        .child(div().flex_shrink_0().opacity(0.7).child(lucide("database", 12.0, muted)))
                        .child(div().truncate().child(SharedString::from(info.connection_name.clone()))),
                )
                .child(div().flex_shrink_0().text_color(with_alpha(muted, 0.4)).child("/"))
            })
            .child(
                crumb_button("data-header-database")
                    .min_w(px(40.0))
                    .max_w(px(192.0))
                    .child(div().truncate().child(SharedString::from(db_label))),
            )
            .child(div().flex_shrink_0().child(lucide("chevron-right", 12.0, with_alpha(muted, 0.4))))
            .child(
                div()
                    .flex()
                    .min_w(px(96.0))
                    .items_center()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(theme.r_md())
                    .bg(with_alpha(theme.v1.muted, 0.6))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(fg)
                    .child(div().truncate().child(SharedString::from(info.table_name.clone()))),
            )
            .when_some(info.column_count.filter(|n| *n > 0), |el, n| {
                el.child(div().flex_shrink_0().whitespace_nowrap().text_color(muted).child(format!("{n} Columns")))
            });

        let table_for_struct = info.table_name.clone();
        let grid_cols = info.grid.clone();
        let grid_goto = info.grid.clone();
        let grid_info = info.grid.clone();

        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(36.0))
            .w_full()
            .flex_shrink_0()
            .px(px(12.0))
            .gap(px(8.0))
            .overflow_hidden()
            .border_b_1()
            .border_color(theme.v1.border)
            .bg(with_alpha(theme.v1.background, 0.8))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .child(breadcrumb)
            .when(mounted, |el| {
                el.child(
                    action(
                        "tbl-btn-structure",
                        "pencil-ruler",
                        if cur_mode == TableTabMode::Structure { "Table Data" } else { "Edit Structure" },
                        cur_mode == TableTabMode::Structure,
                    )
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        if cur_mode == TableTabMode::Structure {
                            if let Some(TabContent::TableData { mode, .. }) =
                                this.tabs.get_mut(this.active_tab_index).map(|t| &mut t.content)
                            {
                                *mode = TableTabMode::Data;
                            }
                            cx.notify();
                        } else {
                            this.open_table_structure(table_for_struct.clone(), cx);
                        }
                    })),
                )
                .when(has_result, |el| {
                    el.child(
                        action("tbl-btn-columns", "list-checks", "Columns", col_layout_open).on_click(cx.listener(
                            move |_this, _ev, _window, cx| {
                                grid_cols.update(cx, |g, cx| g.toggle_column_layout(cx));
                            },
                        )),
                    )
                })
                .child(
                    action("tbl-btn-goto-col", "columns-3", "Go to column", goto_open).on_click(cx.listener(
                        move |_this, _ev, _window, cx| {
                            grid_goto.update(cx, |g, cx| g.toggle_goto_column(cx));
                        },
                    )),
                )
                .when(has_result, |el| {
                    el.child(
                        action("tbl-btn-table-info", "table-properties", "Table Info", info_open).on_click(cx.listener(
                            move |_this, _ev, _window, cx| {
                                grid_info.update(cx, |g, cx| g.toggle_detail_drawer(cx));
                            },
                        )),
                    )
                    .child(
                        action("tbl-btn-tools", "toolbox", "Data Tools", false).on_click(cx.listener(
                            |this, _ev, _window, cx| {
                                this.open_transfer_tab(TransferSubTab::Export, cx);
                            },
                        )),
                    )
                })
            })
            .into_any_element()
    }
}
