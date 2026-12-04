//! `AppToolbar` port (apps/desktop/src/components/layout/AppToolbar.vue).
//!
//! Geometry: `h-10 flex items-center gap-1 px-2 border-b`, background `--dbx-chrome`,
//! macOS traffic-light inset `70px / uiScale` (`MAC_TRAFFIC_LIGHT_RESERVED_INSET`).
//! Left: [Expand Sidebar] New Connection · New Query · Data Transfer · More ▾
//! Right: SQL Library · SQL Files · History · Theme · labels chevron (`w-5`) · Settings.

use dbx_gpui_ui::v1ui::{
    TEXT_XS, ghost_icon_button, ghost_text_button, menu_item, menu_surface,
};
use dbx_gpui_ui::{ThemeMode, lucide};
use gpui::{
    AnyElement, Context, MouseButton, Window, WindowControlArea, anchored, deferred, div,
    prelude::*, px,
};

use super::DbxWorkspace;
use crate::diff_view::DiffMode;
use crate::right_dock::RightDockTab;
use crate::transfer_view::TransferSubTab;

/// V1 measures `reserved_inset = zoomButton.maxX + 8` after centering the traffic lights on
/// the New Connection label (`set_macos_traffic_light_position`); on current macOS the
/// three 14pt buttons at x=16 with ~23pt pitch give 85pt.
const MAC_TRAFFIC_LIGHT_RESERVED_INSET: f32 = 85.0;

impl DbxWorkspace {
    fn right_dock_tab_open(&self, tab: RightDockTab, cx: &gpui::App) -> bool {
        self.right_dock_open && self.right_dock.read(cx).active_tab() == tab
    }

    fn toggle_right_dock_tab(&mut self, tab: RightDockTab, cx: &mut Context<Self>) {
        let same = self.right_dock_tab_open(tab, cx);
        self.right_dock.update(cx, |d, cx| d.set_active_tab(tab, cx));
        self.right_dock_open = !same;
        cx.notify();
    }

    /// V1 `toggleSqlFilesPanel`: when the dock shows Bookmarks, switch to Files instead of closing.
    fn toggle_sql_files_dock(&mut self, cx: &mut Context<Self>) {
        if self.right_dock_tab_open(RightDockTab::Bookmarks, cx) {
            self.right_dock
                .update(cx, |d, cx| d.set_active_tab(RightDockTab::SqlFiles, cx));
            cx.notify();
        } else {
            self.toggle_right_dock_tab(RightDockTab::SqlFiles, cx);
        }
    }

    pub(super) fn open_sql_file_from_disk(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let sql = std::fs::read_to_string(&path).unwrap_or_default();
            let title = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "query.sql".to_string());
            let _ = this.update(cx, |ws, cx| {
                ws.add_sql_tab(title, None, &sql, cx);
            });
        })
        .detach();
    }

    pub(super) fn render_app_toolbar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let ui_scale = theme.ui_scale.max(0.5);
        let inset = if window.is_fullscreen() {
            8.0
        } else {
            (MAC_TRAFFIC_LIGHT_RESERVED_INSET / ui_scale).ceil()
        };
        let has_connections = !self.connections.is_empty();
        let can_new_query = has_connections;
        let settings_active = !self.show_welcome
            && self
                .tabs
                .get(self.active_tab_index)
                .is_some_and(|t| t.is_settings());
        let labels = self.right_toolbar_labels;

        let library_open = self.right_dock_tab_open(RightDockTab::SavedSql, cx);
        let files_open = self.right_dock_tab_open(RightDockTab::SqlFiles, cx)
            || self.right_dock_tab_open(RightDockTab::Bookmarks, cx);
        let history_open = self.right_dock_tab_open(RightDockTab::History, cx);

        // Right group buttons grow inline labels when the chevron toggle is on.
        let right_button = |id: &'static str,
                            icon_name: &'static str,
                            label: &'static str,
                            active: bool|
         -> gpui::Stateful<gpui::Div> {
            let mut btn = ghost_icon_button(id, icon_name, active, &theme);
            if labels {
                btn = btn
                    .w_auto()
                    .min_w(px(32.0))
                    .px(px(6.0))
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(TEXT_XS))
                            .text_color(theme.v1.foreground)
                            .whitespace_nowrap()
                            .child(label),
                    );
            }
            btn
        };

        let theme_icon = match self.theme_mode {
            ThemeMode::System => "sun-moon",
            _ if theme.is_dark => "moon",
            _ => "sun",
        };

        let more_open = self.more_menu_open;
        let more_trigger = div()
            .relative()
            .flex_shrink_0()
            .child(
                div()
                    .id("toolbar-more")
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(32.0))
                    .px(px(8.0))
                    .gap(px(4.0))
                    .rounded(px(6.0))
                    .text_size(px(TEXT_XS))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.v1.foreground)
                    .whitespace_nowrap()
                    .when(more_open, |el| el.bg(theme.v1.muted))
                    .hover(move |s| s.bg(theme.v1.muted))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.more_menu_open = !this.more_menu_open;
                        cx.notify();
                    }))
                    .child(div().pt(px(1.0)).child("More"))
                    .child(div().opacity(0.5).child(lucide(
                        "chevron-down",
                        12.0,
                        theme.v1.foreground,
                    ))),
            )
            .when(more_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(36.0))
                        .left(px(0.0))
                        .child(deferred(
                            anchored()
                                .snap_to_window_with_margin(px(8.0))
                                .child(self.render_more_menu(has_connections, cx)),
                        )
                        .with_priority(10)),
                )
            });

        div()
            .id("app-toolbar")
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .h(px(40.0))
            .w_full()
            .gap(px(4.0))
            .pl(px(inset))
            .pr(px(8.0))
            .border_b_1()
            .border_color(theme.v1.border)
            .bg(theme.v1.chrome)
            .overflow_hidden()
            .when(self.sidebar_collapsed && !self.zen_mode, |el| {
                el.child(
                    ghost_icon_button("toolbar-expand-sidebar", "chevrons-right", false, &theme)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sidebar_collapsed = false;
                            cx.notify();
                        })),
                )
            })
            .child(
                ghost_text_button("toolbar-new-connection", "database-zap", "New Connection", &theme)
                    .on_click(cx.listener(|this, _, _, cx| this.open_connection_modal(None, cx))),
            )
            .when(can_new_query, |el| {
                el.child(
                    ghost_text_button("toolbar-new-query", "file-plus-corner", "New Query", &theme)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_new_query_for_active_context(cx)
                        })),
                )
            })
            .child(
                ghost_text_button(
                    "toolbar-data-transfer",
                    "arrow-left-right",
                    "Data Transfer",
                    &theme,
                )
                .when(!has_connections, |el| el.opacity(0.5))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has_connections {
                        this.open_transfer_tab(TransferSubTab::CrossDbTransfer, cx);
                    }
                })),
            )
            .child(more_trigger)
            .child(
                div()
                    .id("toolbar-drag-region")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, ev: &gpui::MouseDownEvent, window, _| {
                            if ev.click_count == 2 {
                                window.zoom_window();
                            }
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        right_button("toolbar-sql-library", "book-bookmark", "SQL Library", library_open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_right_dock_tab(RightDockTab::SavedSql, cx)
                            })),
                    )
                    .child(
                        right_button("toolbar-sql-files", "folder-tree", "SQL Files", files_open)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_sql_files_dock(cx))),
                    )
                    .child(
                        right_button("toolbar-history", "rotate-ccw-clock", "History", history_open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_right_dock_tab(RightDockTab::History, cx)
                            })),
                    )
                    .child(
                        right_button("toolbar-theme", theme_icon, "Theme", false)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx))),
                    ),
            )
            .child(
                // `toolbar-label-toggle h-8 w-5 p-0`
                div()
                    .id("toolbar-labels-toggle")
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .h(px(32.0))
                    .w(px(20.0))
                    .rounded(theme.r_md())
                    .hover(move |s| s.bg(theme.v1.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.right_toolbar_labels = !this.right_toolbar_labels;
                        cx.notify();
                    }))
                    .child(lucide(
                        if labels { "chevrons-right" } else { "chevrons-left" },
                        16.0,
                        theme.v1.foreground,
                    )),
            )
            .child({
                let mut btn = ghost_icon_button("toolbar-settings", "settings", settings_active, &theme);
                if labels {
                    btn = btn.w_auto().min_w(px(32.0)).px(px(6.0)).gap(px(4.0)).child(
                        div()
                            .text_size(px(TEXT_XS))
                            .whitespace_nowrap()
                            .child("Settings"),
                    );
                }
                btn.on_click(cx.listener(|this, _, _, cx| this.open_settings_tab(cx)))
            })
            .into_any_element()
    }

    /// `More` dropdown items in V1 `buildToolbarMenuItems` order.
    fn render_more_menu(&self, has_connections: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let has_closed = !self.closed_sql_tabs.is_empty();
        menu_surface(&theme)
            .id("toolbar-more-menu")
            .w(px(208.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                menu_item("more-bookmarks", Some("book-bookmark"), "Bookmarks", false, &theme)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.more_menu_open = false;
                        this.zen_mode = false;
                        this.right_dock
                            .update(cx, |d, cx| d.set_active_tab(RightDockTab::Bookmarks, cx));
                        this.right_dock_open = true;
                        cx.notify();
                    })),
            )
            .when(has_closed, |el| {
                el.child(
                    menu_item("more-recent-closed", Some("rotate-ccw-clock"), "Recently Closed Tabs", false, &theme)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.more_menu_open = false;
                            this.reopen_closed_tab(cx);
                        })),
                )
            })
            .child(
                menu_item("more-open-sql", Some("folder-open"), "Open SQL file", false, &theme)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.more_menu_open = false;
                        this.open_sql_file_from_disk(cx);
                        cx.notify();
                    })),
            )
            .child(
                menu_item("more-sql-file", Some("file-code"), "Execute SQL File", !has_connections, &theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.more_menu_open = false;
                        if has_connections {
                            this.open_transfer_tab(TransferSubTab::ImportSql, cx);
                        }
                        cx.notify();
                    })),
            )
            .child(
                menu_item("more-schema-diff", Some("git-compare-arrows"), "Compare Schemas", !has_connections, &theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.more_menu_open = false;
                        if has_connections {
                            this.open_diff_tab(DiffMode::SchemaDiff, cx);
                        }
                        cx.notify();
                    })),
            )
            .child(
                menu_item("more-data-compare", Some("table-properties"), "Compare Data", !has_connections, &theme)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.more_menu_open = false;
                        if has_connections {
                            this.open_diff_tab(DiffMode::DataCompare, cx);
                        }
                        cx.notify();
                    })),
            )
            .child(
                menu_item("more-backups", Some("calendar-clock"), "Database Backups", false, &theme)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.more_menu_open = false;
                        this.open_settings_tab(cx);
                    })),
            )
            .into_any_element()
    }
}

