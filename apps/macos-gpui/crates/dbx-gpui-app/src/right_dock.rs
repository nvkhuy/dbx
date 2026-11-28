use std::path::PathBuf;

use dbx_core::persistence::history::HistoryEntry;
use dbx_core::persistence::saved_sql::SavedSqlFile;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, h_flex, icon, toolbar_button, v_flex,
};
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, SharedString, Subscription, Window, div,
    prelude::*, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightDockTab {
    History,
    SavedSql,
    SqlFiles,
    Bookmarks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HistoryFilter {
    All,
    Success,
    Failed,
}

#[derive(Clone, Debug)]
pub struct BookmarkItem {
    pub tab_id: u64,
    pub tab_title: String,
    pub line: usize,
    pub preview: String,
}

#[derive(Clone, Debug)]
pub enum RightDockEvent {
    LoadSql { title: String, sql: String },
    SaveActiveSql,
    DeleteSavedSql(String),
    ClearHistory,
    RefreshHistory,
    JumpToBookmark { tab_id: u64, line: usize },
    SetMountedSqlDir(Option<String>),
    Close,
}

/// v1-parity Right Dock hosting Query History, Saved SQL Library, Local SQL Files, and Editor Bookmarks.
pub struct RightDockView {
    theme: DbxTheme,
    active_tab: RightDockTab,
    history: Vec<HistoryEntry>,
    history_filter: HistoryFilter,
    saved_sql: Vec<SavedSqlFile>,
    bookmarks: Vec<BookmarkItem>,
    mounted_sql_dir: Option<String>,
    local_sql_files: Vec<(String, PathBuf)>,
    expanded_width: bool,

    search_input: Entity<TextFieldView>,
    dir_input: Entity<TextFieldView>,
    _subs: Vec<Subscription>,
    search_query: String,
}

impl EventEmitter<RightDockEvent> for RightDockView {}

impl RightDockView {
    pub fn new(
        theme: DbxTheme,
        history: Vec<HistoryEntry>,
        saved_sql: Vec<SavedSqlFile>,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input =
            cx.new(|cx| TextFieldView::new("dock-search", "Filter items...", theme, cx));
        let dir_input = cx.new(|cx| {
            TextFieldView::new("dock-sql-dir", "/path/to/sql/folder", theme, cx).with_monospace(true)
        });
        let mut _subs = Vec::new();
        _subs.push(cx.subscribe(&search_input, |this, _, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(txt) = ev {
                this.search_query = txt.clone();
                cx.notify();
            }
        }));
        _subs.push(cx.subscribe(&dir_input, |this, _, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Submit(dir) = ev {
                this.mount_sql_dir(dir.clone(), cx);
            }
        }));

        Self {
            theme,
            active_tab: RightDockTab::History,
            history,
            history_filter: HistoryFilter::All,
            saved_sql,
            bookmarks: Vec::new(),
            mounted_sql_dir: None,
            local_sql_files: Vec::new(),
            expanded_width: false,
            search_input,
            dir_input,
            _subs,
            search_query: String::new(),
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.search_input.update(cx, |i, cx| i.set_theme(theme, cx));
        self.dir_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    pub fn active_tab(&self) -> RightDockTab {
        self.active_tab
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

    pub fn set_bookmarks(&mut self, bookmarks: Vec<BookmarkItem>, cx: &mut Context<Self>) {
        self.bookmarks = bookmarks;
        cx.notify();
    }

    pub fn set_mounted_sql_dir(&mut self, dir: Option<String>, cx: &mut Context<Self>) {
        self.mounted_sql_dir = dir.clone();
        if let Some(ref path_str) = dir {
            self.dir_input
                .update(cx, |i, cx| i.set_value(path_str.clone(), cx));
            self.scan_local_sql_dir(path_str);
        } else {
            self.local_sql_files.clear();
        }
        cx.notify();
    }

    fn mount_sql_dir(&mut self, dir: String, cx: &mut Context<Self>) {
        let trimmed = dir.trim().to_string();
        if trimmed.is_empty() {
            self.mounted_sql_dir = None;
            self.local_sql_files.clear();
            cx.emit(RightDockEvent::SetMountedSqlDir(None));
        } else {
            self.mounted_sql_dir = Some(trimmed.clone());
            self.scan_local_sql_dir(&trimmed);
            cx.emit(RightDockEvent::SetMountedSqlDir(Some(trimmed)));
        }
        cx.notify();
    }

    fn scan_local_sql_dir(&mut self, dir: &str) {
        let mut files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("sql"))
                {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        files.push((name.to_string(), path));
                    }
                }
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));
        self.local_sql_files = files;
    }

    pub fn saved_sql(&self) -> &[SavedSqlFile] {
        &self.saved_sql
    }
}

impl Render for RightDockView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let q = self.search_query.trim().to_ascii_lowercase();

        let tabs = [
            (RightDockTab::History, format!("History ({})", self.history.len())),
            (RightDockTab::SavedSql, format!("Saved ({})", self.saved_sql.len())),
            (RightDockTab::SqlFiles, "Files".to_string()),
            (RightDockTab::Bookmarks, format!("★ ({})", self.bookmarks.len())),
        ];

        let mut header = h_flex()
            .h(px(34.0))
            .px(px(6.0))
            .gap(px(3.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border);

        for (tab, label) in tabs {
            let active = self.active_tab == tab;
            header = header.child(
                div()
                    .id(SharedString::from(format!("dock-tab-{tab:?}")))
                    .px(px(6.0))
                    .py(px(4.0))
                    .rounded(theme.r_sm())
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_elevated
                    } else {
                        theme.bg_header
                    })
                    .text_xs()
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if active {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = tab;
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        header = header
            .child(div().flex_1())
            .child(
                div()
                    .id("dock-expand")
                    .px(px(4.0))
                    .py(px(2.0))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded_width = !this.expanded_width;
                        cx.notify();
                    }))
                    .child(if self.expanded_width { "⇥" } else { "⇤" }),
            )
            .child(
                div()
                    .id("dock-close")
                    .px(px(5.0))
                    .py(px(2.0))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(RightDockEvent::Close)))
                    .child("✕"),
            );

        let mut body = v_flex().p(px(6.0)).gap(px(6.0));
        match self.active_tab {
            RightDockTab::History => {
                // Status filter chips + Refresh + Clear
                body = body.child(
                    h_flex()
                        .gap(px(4.0))
                        .items_center()
                        .children([
                            (HistoryFilter::All, "All"),
                            (HistoryFilter::Success, "OK"),
                            (HistoryFilter::Failed, "Err"),
                        ].into_iter().map(|(f, label)| {
                            let active = self.history_filter == f;
                            div()
                                .id(SharedString::from(format!("hist-f-{label}")))
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(theme.r_sm())
                                .text_xs()
                                .cursor_pointer()
                                .bg(if active { theme.bg_selected } else { theme.bg_elevated })
                                .text_color(if active { theme.accent } else { theme.text_secondary })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.history_filter = f;
                                    cx.notify();
                                }))
                                .child(label)
                        }))
                        .child(div().flex_1())
                        .child(
                            toolbar_button("hist-refresh", "↻", &theme).on_click(cx.listener(
                                |_, _, _, cx| cx.emit(RightDockEvent::RefreshHistory),
                            )),
                        )
                        .child(
                            toolbar_button("hist-clear", "Clear", &theme).on_click(cx.listener(
                                |_, _, _, cx| cx.emit(RightDockEvent::ClearHistory),
                            )),
                        ),
                );

                let filtered: Vec<&HistoryEntry> = self
                    .history
                    .iter()
                    .filter(|e| match self.history_filter {
                        HistoryFilter::All => true,
                        HistoryFilter::Success => e.success,
                        HistoryFilter::Failed => !e.success,
                    })
                    .filter(|e| {
                        q.is_empty()
                            || e.sql.to_ascii_lowercase().contains(&q)
                            || e.connection_name.to_ascii_lowercase().contains(&q)
                            || e.database.to_ascii_lowercase().contains(&q)
                    })
                    .collect();

                if filtered.is_empty() {
                    body = body.child(
                        div()
                            .p(px(10.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("No matching history entries."),
                    );
                } else {
                    for (idx, entry) in filtered.into_iter().enumerate() {
                        let sql_clone = entry.sql.clone();
                        let sql_copy = entry.sql.clone();
                        let preview: String =
                            entry.sql.replace('\n', " ").chars().take(120).collect();
                        let ok = entry.success;
                        body = body.child(
                            v_flex()
                                .id(("hist-entry", idx))
                                .p(px(8.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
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
                                                .truncate()
                                                .child(format!(
                                                    "{} • {}",
                                                    entry.connection_name, entry.database
                                                )),
                                        )
                                        .child(badge(
                                            format!("{}ms", entry.execution_time_ms),
                                            &theme,
                                        ))
                                        .child(
                                            div()
                                                .id(("hist-copy", idx))
                                                .px(px(4.0))
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .hover(move |s| s.text_color(theme.accent))
                                                .on_click(cx.listener(move |_, _, _, cx| {
                                                    cx.stop_propagation();
                                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                                        sql_copy.clone(),
                                                    ));
                                                }))
                                                .child("Copy"),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family("Menlo")
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .overflow_hidden()
                                        .child(SharedString::from(preview)),
                                )
                                .when_some(entry.error.clone(), |el, err| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.danger)
                                            .truncate()
                                            .child(err),
                                    )
                                }),
                        );
                    }
                }
            }
            RightDockTab::SavedSql => {
                body = body.child(
                    h_flex()
                        .justify_end()
                        .child(
                            toolbar_button("dock-save-current", "+ Save Active SQL", &theme)
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.emit(RightDockEvent::SaveActiveSql);
                                })),
                        ),
                );
                let filtered: Vec<&SavedSqlFile> = self
                    .saved_sql
                    .iter()
                    .filter(|f| {
                        q.is_empty()
                            || f.name.to_ascii_lowercase().contains(&q)
                            || f.sql.to_ascii_lowercase().contains(&q)
                    })
                    .collect();

                if filtered.is_empty() {
                    body = body.child(
                        div()
                            .p(px(10.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("Press ⌘S or click '+ Save Active SQL' to save a query."),
                    );
                } else {
                    for (idx, file) in filtered.into_iter().enumerate() {
                        let sql_clone = file.sql.clone();
                        let name_clone = file.name.clone();
                        let del_id = file.id.clone();
                        let preview: String =
                            file.sql.replace('\n', " ").chars().take(110).collect();
                        body = body.child(
                            v_flex()
                                .id(("saved-sql", idx))
                                .p(px(8.0))
                                .gap(px(4.0))
                                .rounded(theme.r_sm())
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
                                        .child(icon(DbxIcon::Code, 12.0, theme.accent))
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .truncate()
                                                .child(file.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .id(("saved-sql-del", idx))
                                                .px(px(4.0))
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .hover(move |s| s.text_color(theme.danger))
                                                .on_click(cx.listener(move |_, _, _, cx| {
                                                    cx.stop_propagation();
                                                    cx.emit(RightDockEvent::DeleteSavedSql(
                                                        del_id.clone(),
                                                    ));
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
            }
            RightDockTab::SqlFiles => {
                body = body
                    .child(
                        h_flex()
                            .gap(px(4.0))
                            .child(div().flex_1().child(self.dir_input.clone()))
                            .child(
                                toolbar_button("dock-mount-dir", "Mount", &theme).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        let val = this.dir_input.read(cx).value().to_string();
                                        this.mount_sql_dir(val, cx);
                                    }),
                                ),
                            ),
                    );
                if self.local_sql_files.is_empty() {
                    body = body.child(
                        div()
                            .p(px(10.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("Enter a local folder path containing .sql files and click Mount."),
                    );
                } else {
                    for (idx, (name, path)) in self.local_sql_files.iter().enumerate() {
                        if !q.is_empty() && !name.to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        let name_c = name.clone();
                        let path_c = path.clone();
                        body = body.child(
                            h_flex()
                                .id(("local-sql-file", idx))
                                .px(px(8.0))
                                .py(px(6.0))
                                .gap(px(6.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_elevated)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    if let Ok(sql) = std::fs::read_to_string(&path_c) {
                                        cx.emit(RightDockEvent::LoadSql {
                                            title: name_c.clone(),
                                            sql,
                                        });
                                    }
                                }))
                                .child(icon(DbxIcon::Code, 13.0, theme.accent))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(name.clone()),
                                ),
                        );
                    }
                }
            }
            RightDockTab::Bookmarks => {
                if self.bookmarks.is_empty() {
                    body = body.child(
                        div()
                            .p(px(10.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("Press ⌘F2 or click the bookmark gutter in any SQL editor to bookmark lines."),
                    );
                } else {
                    for (idx, bm) in self.bookmarks.iter().enumerate() {
                        if !q.is_empty()
                            && !bm.preview.to_ascii_lowercase().contains(&q)
                            && !bm.tab_title.to_ascii_lowercase().contains(&q)
                        {
                            continue;
                        }
                        let tab_id = bm.tab_id;
                        let line = bm.line;
                        body = body.child(
                            v_flex()
                                .id(("dock-bm", idx))
                                .p(px(8.0))
                                .gap(px(3.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_elevated)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.bg_hover))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(RightDockEvent::JumpToBookmark { tab_id, line });
                                }))
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(bm.tab_title.clone()),
                                        )
                                        .child(badge(format!("Line {}", bm.line + 1), &theme)),
                                )
                                .child(
                                    div()
                                        .font_family("Menlo")
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .truncate()
                                        .child(bm.preview.clone()),
                                ),
                        );
                    }
                }
            }
        }

        v_flex()
            .w(px(if self.expanded_width { 440.0 } else { 300.0 }))
            .h_full()
            .rounded(theme.r_md())
            .bg(theme.bg_sidebar)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .child(
                div()
                    .p(px(6.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(self.search_input.clone()),
            )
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
