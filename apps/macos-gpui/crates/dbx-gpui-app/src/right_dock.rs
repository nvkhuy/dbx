use dbx_core::persistence::history::HistoryEntry;
use dbx_core::persistence::saved_sql::SavedSqlFile;
use dbx_gpui_ui::{DbxTheme, badge, h_flex, toolbar_button, v_flex};
use gpui::{Context, EventEmitter, SharedString, Window, div, prelude::*, px};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightDockTab {
    History,
    SavedSql,
}

#[derive(Clone, Debug)]
pub enum RightDockEvent {
    LoadSql { title: String, sql: String },
    SaveActiveSql,
    DeleteSavedSql(String),
    Close,
}

/// Phase 3 Toggleable Right Dock hosting Query History (`history.jsonl`) and Saved SQL Library.
pub struct RightDockView {
    theme: DbxTheme,
    active_tab: RightDockTab,
    history: Vec<HistoryEntry>,
    saved_sql: Vec<SavedSqlFile>,
}

impl EventEmitter<RightDockEvent> for RightDockView {}

impl RightDockView {
    pub fn new(
        theme: DbxTheme,
        history: Vec<HistoryEntry>,
        saved_sql: Vec<SavedSqlFile>,
    ) -> Self {
        Self {
            theme,
            active_tab: RightDockTab::History,
            history,
            saved_sql,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_active_tab(&mut self, tab: RightDockTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        cx.notify();
    }

    pub fn set_history(&mut self, history: Vec<HistoryEntry>, cx: &mut Context<Self>) {
        self.history = history;
        cx.notify();
    }

    pub fn set_saved_sql(&mut self, saved_sql: Vec<SavedSqlFile>, cx: &mut Context<Self>) {
        self.saved_sql = saved_sql;
        cx.notify();
    }

    pub fn saved_sql(&self) -> &[SavedSqlFile] {
        &self.saved_sql
    }
}

impl Render for RightDockView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let is_history = self.active_tab == RightDockTab::History;

        let header = h_flex()
            .h(px(34.0))
            .px(px(8.0))
            .gap(px(4.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .id("dock-tab-history")
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if is_history {
                        theme.bg_elevated
                    } else {
                        theme.bg_header
                    })
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if is_history {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    })
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.active_tab = RightDockTab::History;
                        cx.notify();
                    }))
                    .child(format!("History ({})", self.history.len())),
            )
            .child(
                div()
                    .id("dock-tab-saved")
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if !is_history {
                        theme.bg_elevated
                    } else {
                        theme.bg_header
                    })
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if !is_history {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    })
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.active_tab = RightDockTab::SavedSql;
                        cx.notify();
                    }))
                    .child(format!("Saved ({})", self.saved_sql.len())),
            )
            .child(div().flex_1())
            .when(!is_history, |el| {
                el.child(
                    toolbar_button("dock-save-current", "+ Save", &theme).on_click(cx.listener(
                        |_this, _ev, _window, cx| {
                            cx.emit(RightDockEvent::SaveActiveSql);
                        },
                    )),
                )
            })
            .child(
                div()
                    .id("dock-close")
                    .px(px(6.0))
                    .py(px(2.0))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .on_click(cx.listener(|_this, _ev, _window, cx| {
                        cx.emit(RightDockEvent::Close);
                    }))
                    .child("✕"),
            );

        let mut body = v_flex().p(px(6.0)).gap(px(6.0));
        if is_history {
            if self.history.is_empty() {
                body = body.child(
                    div()
                        .p(px(10.0))
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Executed SQL queries will appear here automatically."),
                );
            } else {
                for (idx, entry) in self.history.iter().enumerate() {
                    let sql_clone = entry.sql.clone();
                    let preview: String = entry
                        .sql
                        .replace('\n', " ")
                        .chars()
                        .take(90)
                        .collect();
                    let ok = entry.success;
                    body = body.child(
                        v_flex()
                            .id(("hist-entry", idx))
                            .p(px(8.0))
                            .gap(px(4.0))
                            .rounded(px(5.0))
                            .bg(theme.bg_elevated)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.bg_hover))
                            .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                cx.emit(RightDockEvent::LoadSql {
                                    title: "From History".to_string(),
                                    sql: sql_clone.clone(),
                                });
                            }))
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .w(px(6.0))
                                            .h(px(6.0))
                                            .rounded_full()
                                            .bg(if ok { theme.success } else { theme.danger }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .overflow_hidden()
                                            .child(format!(
                                                "{} • {}",
                                                entry.connection_name, entry.database
                                            )),
                                    )
                                    .child(badge(format!("{}ms", entry.execution_time_ms), &theme)),
                            )
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .overflow_hidden()
                                    .child(SharedString::from(preview)),
                            ),
                    );
                }
            }
        } else if self.saved_sql.is_empty() {
            body = body.child(
                div()
                    .p(px(10.0))
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Press Cmd+S or click '+ Save' to save the active SQL query."),
            );
        } else {
            for (idx, file) in self.saved_sql.iter().enumerate() {
                let sql_clone = file.sql.clone();
                let name_clone = file.name.clone();
                let del_id = file.id.clone();
                let preview: String = file.sql.replace('\n', " ").chars().take(90).collect();
                body = body.child(
                    v_flex()
                        .id(("saved-sql", idx))
                        .p(px(8.0))
                        .gap(px(4.0))
                        .rounded(px(5.0))
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.bg_hover))
                        .on_click(cx.listener(move |_this, _ev, _window, cx| {
                            cx.emit(RightDockEvent::LoadSql {
                                title: name_clone.clone(),
                                sql: sql_clone.clone(),
                            });
                        }))
                        .child(
                            h_flex()
                                .justify_between()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .overflow_hidden()
                                        .child(file.name.clone()),
                                )
                                .child(
                                    div()
                                        .id(("saved-sql-del", idx))
                                        .px(px(4.0))
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .hover(move |s| s.text_color(theme.danger))
                                        .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                            cx.stop_propagation();
                                            cx.emit(RightDockEvent::DeleteSavedSql(del_id.clone()));
                                        }))
                                        .child("×"),
                                ),
                        )
                        .child(
                            div()
                                .font_family("Menlo")
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .overflow_hidden()
                                .child(SharedString::from(preview)),
                        ),
                );
            }
        }

        v_flex()
            .w(px(290.0))
            .h_full()
            .rounded(px(6.0))
            .bg(theme.bg_sidebar)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .child(
                div()
                    .id("right-dock-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
