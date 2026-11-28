use dbx_gpui_ui::{
    DbxIcon, DbxTheme, badge, h_flex, highlight_sql_line, icon, toolbar_button, v_flex,
};
use dbx_types::types::{ColumnInfo, ForeignKeyInfo, IndexInfo};
use gpui::{ClipboardItem, Context, EventEmitter, SharedString, StyledText, Window, div, prelude::*, px};

#[derive(Clone, Debug)]
pub struct TableStructureSnapshot {
    pub table_name: String,
    pub schema: String,
    pub columns: Vec<ColumnInfo>,
    pub indexes: Vec<IndexInfo>,
    pub foreign_keys: Vec<ForeignKeyInfo>,
    pub ddl: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureTab {
    Columns,
    Indexes,
    ForeignKeys,
    Ddl,
}

#[derive(Clone, Debug)]
pub enum StructureViewEvent {
    OpenSqlInEditor(String),
    Close,
}

/// Native Table Structure & DDL Inspector (`Columns`, `Indexes`, `Foreign Keys`, `CREATE TABLE DDL`).
pub struct TableStructureView {
    theme: DbxTheme,
    active_tab: StructureTab,
    loading: bool,
    error: Option<SharedString>,
    snapshot: Option<TableStructureSnapshot>,
}

impl EventEmitter<StructureViewEvent> for TableStructureView {}

impl TableStructureView {
    pub fn new(theme: DbxTheme) -> Self {
        Self {
            theme,
            active_tab: StructureTab::Columns,
            loading: false,
            error: None,
            snapshot: None,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        self.loading = loading;
        if loading {
            self.error = None;
        }
        cx.notify();
    }

    pub fn set_snapshot(&mut self, snapshot: TableStructureSnapshot, cx: &mut Context<Self>) {
        self.loading = false;
        self.error = None;
        self.snapshot = Some(snapshot);
        cx.notify();
    }

    pub fn set_error(&mut self, err: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.loading = false;
        self.error = Some(err.into());
        cx.notify();
    }
}

impl Render for TableStructureView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        if self.loading {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .bg(theme.bg_surface)
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child("Loading table structure & DDL from dbx-core..."),
                )
                .into_any_element();
        }

        if let Some(err) = &self.error {
            return v_flex()
                .size_full()
                .p(px(14.0))
                .bg(theme.bg_surface)
                .child(
                    div()
                        .p(px(12.0))
                        .rounded(px(6.0))
                        .bg(theme.danger_bg)
                        .border_1()
                        .border_color(theme.danger)
                        .text_xs()
                        .text_color(theme.danger)
                        .child(err.clone()),
                )
                .into_any_element();
        }

        let Some(snap) = &self.snapshot else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .bg(theme.bg_surface)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Click 'DDL' on any table in the sidebar to inspect columns, indexes, foreign keys & DDL."),
                )
                .into_any_element();
        };

        let tabs = [
            (StructureTab::Columns, format!("Columns ({})", snap.columns.len())),
            (StructureTab::Indexes, format!("Indexes ({})", snap.indexes.len())),
            (
                StructureTab::ForeignKeys,
                format!("Foreign Keys ({})", snap.foreign_keys.len()),
            ),
            (StructureTab::Ddl, "DDL SQL".to_string()),
        ];

        let mut header = h_flex()
            .h(px(36.0))
            .px(px(10.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Table, 13.0, theme.info))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(if snap.schema.is_empty() {
                        snap.table_name.clone()
                    } else {
                        format!("{}.{}", snap.schema, snap.table_name)
                    }),
            )
            .child(div().w(px(1.0)).h(px(16.0)).bg(theme.border));

        for (idx, (tab, label)) in tabs.into_iter().enumerate() {
            let active = tab == self.active_tab;
            header = header.child(
                div()
                    .id(("struct-tab", idx))
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_elevated
                    } else {
                        theme.bg_header
                    })
                    .text_xs()
                    .text_color(if active {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    })
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.active_tab = tab;
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        let ddl_copy = snap.ddl.clone();
        let ddl_open = snap.ddl.clone();
        header = header
            .child(div().flex_1())
            .child(
                toolbar_button("struct-copy-ddl", "Copy DDL", &theme).on_click(cx.listener(
                    move |_this, _ev, _window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(ddl_copy.clone()));
                    },
                )),
            )
            .child(
                toolbar_button("struct-open-ddl", "Open in Editor", &theme).on_click(cx.listener(
                    move |_this, _ev, _window, cx| {
                        cx.emit(StructureViewEvent::OpenSqlInEditor(ddl_open.clone()));
                    },
                )),
            )
            .child(
                toolbar_button("struct-close", "Back to Grid", &theme).on_click(cx.listener(
                    |_this, _ev, _window, cx| {
                        cx.emit(StructureViewEvent::Close);
                    },
                )),
            );

        let body = match self.active_tab {
            StructureTab::Columns => {
                let mut rows = v_flex().w_full();
                rows = rows.child(
                    h_flex()
                        .h(px(28.0))
                        .px(px(10.0))
                        .gap(px(10.0))
                        .bg(theme.bg_elevated)
                        .border_b_1()
                        .border_color(theme.border)
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_secondary)
                        .child(div().w(px(200.0)).child("Column"))
                        .child(div().w(px(150.0)).child("Type"))
                        .child(div().w(px(80.0)).child("Nullable"))
                        .child(div().w(px(70.0)).child("Key"))
                        .child(div().flex_1().child("Default / Comment")),
                );
                for (i, col) in snap.columns.iter().enumerate() {
                    let row_bg = if i % 2 == 0 {
                        theme.bg_surface
                    } else {
                        theme.bg_row_alt
                    };
                    let extra = col
                        .column_default
                        .clone()
                        .or_else(|| col.comment.clone())
                        .unwrap_or_default();
                    rows = rows.child(
                        h_flex()
                            .h(px(28.0))
                            .px(px(10.0))
                            .gap(px(10.0))
                            .bg(row_bg)
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .text_xs()
                            .child(
                                div()
                                    .w(px(200.0))
                                    .font_family("Menlo")
                                    .text_color(theme.text_primary)
                                    .child(col.name.clone()),
                            )
                            .child(
                                div()
                                    .w(px(150.0))
                                    .font_family("Menlo")
                                    .text_color(theme.sql_type)
                                    .child(col.data_type.clone()),
                            )
                            .child(
                                div()
                                    .w(px(80.0))
                                    .text_color(theme.text_secondary)
                                    .child(if col.is_nullable { "YES" } else { "NOT NULL" }),
                            )
                            .child(
                                div().w(px(70.0)).child(if col.is_primary_key {
                                    badge("PK", &theme)
                                } else if col.is_unique {
                                    badge("UQ", &theme)
                                } else {
                                    div()
                                }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(theme.text_muted)
                                    .overflow_hidden()
                                    .child(extra),
                            ),
                    );
                }
                rows.into_any_element()
            }
            StructureTab::Indexes => {
                let mut rows = v_flex().w_full().p(px(10.0)).gap(px(6.0));
                if snap.indexes.is_empty() {
                    rows = rows.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("No indexes reported for this table."),
                    );
                } else {
                    for idx in &snap.indexes {
                        rows = rows.child(
                            h_flex()
                                .p(px(8.0))
                                .gap(px(8.0))
                                .rounded(px(5.0))
                                .bg(theme.bg_elevated)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    div()
                                        .w(px(220.0))
                                        .font_family("Menlo")
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .child(idx.name.clone()),
                                )
                                .when(idx.is_primary, |el| el.child(badge("PRIMARY", &theme)))
                                .when(idx.is_unique && !idx.is_primary, |el| {
                                    el.child(badge("UNIQUE", &theme))
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .font_family("Menlo")
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(format!("({})", idx.columns.join(", "))),
                                ),
                        );
                    }
                }
                rows.into_any_element()
            }
            StructureTab::ForeignKeys => {
                let mut rows = v_flex().w_full().p(px(10.0)).gap(px(6.0));
                if snap.foreign_keys.is_empty() {
                    rows = rows.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("No foreign keys on this table."),
                    );
                } else {
                    for fk in &snap.foreign_keys {
                        rows = rows.child(
                            h_flex()
                                .p(px(8.0))
                                .gap(px(8.0))
                                .rounded(px(5.0))
                                .bg(theme.bg_elevated)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .text_xs()
                                .font_family("Menlo")
                                .child(div().text_color(theme.text_primary).child(fk.name.clone()))
                                .child(
                                    div()
                                        .text_color(theme.info)
                                        .child(format!("{} → {}.{}", fk.column, fk.ref_table, fk.ref_column)),
                                ),
                        );
                    }
                }
                rows.into_any_element()
            }
            StructureTab::Ddl => {
                let mut code = v_flex()
                    .w_full()
                    .p(px(12.0))
                    .gap(px(3.0))
                    .bg(theme.bg_editor)
                    .font_family("Menlo");
                for line in snap.ddl.lines() {
                    let highlights = highlight_sql_line(line, &theme);
                    code = code.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(
                                StyledText::new(SharedString::from(if line.is_empty() {
                                    " ".to_string()
                                } else {
                                    line.to_string()
                                }))
                                .with_highlights(highlights),
                            ),
                    );
                }
                code.into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(
                div()
                    .id("structure-view-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(body),
            )
            .into_any_element()
    }
}
