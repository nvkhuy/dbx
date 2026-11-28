use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldView, badge, checkbox_control, danger_button, h_flex,
    highlight_sql_line, icon, primary_button, toolbar_button, v_flex,
};
use dbx_types::types::{ColumnInfo, ForeignKeyInfo, IndexInfo};
use gpui::{
    ClipboardItem, Context, Entity, EventEmitter, SharedString, StyledText, Window, div,
    prelude::*, px,
};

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
    ApplyDdl(Vec<String>),
    Refresh,
    Close,
}

#[derive(Clone, Debug)]
struct DraftColumn {
    name: String,
    data_type: String,
    nullable: bool,
    is_primary_key: bool,
    default_value: String,
    is_new: bool,
    marked_drop: bool,
}

#[derive(Clone, Debug)]
struct DraftIndex {
    name: String,
    columns: String,
    unique: bool,
    is_new: bool,
    marked_drop: bool,
}

/// Interactive Table Structure Designer & DDL Inspector supporting both Create Table and Edit Table modes.
pub struct TableStructureView {
    theme: DbxTheme,
    active_tab: StructureTab,
    loading: bool,
    error: Option<SharedString>,
    snapshot: Option<TableStructureSnapshot>,
    create_mode: bool,

    draft_table_name: Entity<TextFieldView>,
    new_col_name: Entity<TextFieldView>,
    new_col_type: Entity<TextFieldView>,
    new_col_default: Entity<TextFieldView>,
    new_col_nullable: bool,
    new_col_pk: bool,

    new_idx_name: Entity<TextFieldView>,
    new_idx_cols: Entity<TextFieldView>,
    new_idx_unique: bool,

    draft_columns: Vec<DraftColumn>,
    draft_indexes: Vec<DraftIndex>,
    show_sql_preview: bool,
}

impl EventEmitter<StructureViewEvent> for TableStructureView {}

impl TableStructureView {
    pub fn new(theme: DbxTheme, cx: &mut Context<Self>) -> Self {
        let draft_table_name = cx.new(|cx| {
            TextFieldView::new("struct-tbl-name", "new_table_name", theme, cx).with_monospace(true)
        });
        let new_col_name = cx.new(|cx| {
            TextFieldView::new("struct-col-name", "column_name", theme, cx).with_monospace(true)
        });
        let new_col_type = cx.new(|cx| {
            TextFieldView::new("struct-col-type", "VARCHAR(255)", theme, cx)
                .with_value("TEXT")
                .with_monospace(true)
        });
        let new_col_default = cx.new(|cx| {
            TextFieldView::new("struct-col-def", "Default (optional)", theme, cx)
                .with_monospace(true)
        });
        let new_idx_name = cx.new(|cx| {
            TextFieldView::new("struct-idx-name", "idx_name", theme, cx).with_monospace(true)
        });
        let new_idx_cols = cx.new(|cx| {
            TextFieldView::new("struct-idx-cols", "col1, col2", theme, cx).with_monospace(true)
        });

        Self {
            theme,
            active_tab: StructureTab::Columns,
            loading: false,
            error: None,
            snapshot: None,
            create_mode: false,
            draft_table_name,
            new_col_name,
            new_col_type,
            new_col_default,
            new_col_nullable: true,
            new_col_pk: false,
            new_idx_name,
            new_idx_cols,
            new_idx_unique: false,
            draft_columns: Vec::new(),
            draft_indexes: Vec::new(),
            show_sql_preview: true,
        }
    }

    pub fn start_create_table(&mut self, schema: String, cx: &mut Context<Self>) {
        self.create_mode = true;
        self.loading = false;
        self.error = None;
        self.snapshot = Some(TableStructureSnapshot {
            table_name: "new_table".to_string(),
            schema,
            columns: Vec::new(),
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            ddl: String::new(),
        });
        self.draft_table_name
            .update(cx, |f, cx| f.set_value("new_table", cx));
        self.draft_columns = vec![DraftColumn {
            name: "id".to_string(),
            data_type: "BIGINT".to_string(),
            nullable: false,
            is_primary_key: true,
            default_value: String::new(),
            is_new: true,
            marked_drop: false,
        }];
        self.draft_indexes.clear();
        self.active_tab = StructureTab::Columns;
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.draft_table_name,
            &self.new_col_name,
            &self.new_col_type,
            &self.new_col_default,
            &self.new_idx_name,
            &self.new_idx_cols,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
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
        self.create_mode = false;
        self.draft_table_name
            .update(cx, |f, cx| f.set_value(snapshot.table_name.clone(), cx));
        self.draft_columns = snapshot
            .columns
            .iter()
            .map(|c| DraftColumn {
                name: c.name.clone(),
                data_type: c.data_type.clone(),
                nullable: c.is_nullable,
                is_primary_key: c.is_primary_key,
                default_value: c.column_default.clone().unwrap_or_default(),
                is_new: false,
                marked_drop: false,
            })
            .collect();
        self.draft_indexes = snapshot
            .indexes
            .iter()
            .map(|i| DraftIndex {
                name: i.name.clone(),
                columns: i.columns.join(", "),
                unique: i.is_unique,
                is_new: false,
                marked_drop: false,
            })
            .collect();
        self.snapshot = Some(snapshot);
        cx.notify();
    }

    pub fn set_error(&mut self, err: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.loading = false;
        self.error = Some(err.into());
        cx.notify();
    }

    fn add_draft_column(&mut self, cx: &mut Context<Self>) {
        let name = self.new_col_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let dtype = self.new_col_type.read(cx).value().trim().to_string();
        let dtype = if dtype.is_empty() {
            "TEXT".to_string()
        } else {
            dtype
        };
        let def = self.new_col_default.read(cx).value().trim().to_string();
        self.draft_columns.push(DraftColumn {
            name,
            data_type: dtype,
            nullable: self.new_col_nullable,
            is_primary_key: self.new_col_pk,
            default_value: def,
            is_new: true,
            marked_drop: false,
        });
        self.new_col_name.update(cx, |f, cx| f.set_value("", cx));
        self.new_col_default.update(cx, |f, cx| f.set_value("", cx));
        self.new_col_pk = false;
        cx.notify();
    }

    fn add_draft_index(&mut self, cx: &mut Context<Self>) {
        let name = self.new_idx_name.read(cx).value().trim().to_string();
        let cols = self.new_idx_cols.read(cx).value().trim().to_string();
        if name.is_empty() || cols.is_empty() {
            return;
        }
        self.draft_indexes.push(DraftIndex {
            name,
            columns: cols,
            unique: self.new_idx_unique,
            is_new: true,
            marked_drop: false,
        });
        self.new_idx_name.update(cx, |f, cx| f.set_value("", cx));
        self.new_idx_cols.update(cx, |f, cx| f.set_value("", cx));
        self.new_idx_unique = false;
        cx.notify();
    }

    fn pending_ddl_statements(&self, cx: &Context<Self>) -> Vec<String> {
        let Some(snap) = &self.snapshot else {
            return Vec::new();
        };
        let tbl_name = self.draft_table_name.read(cx).value().trim().to_string();
        let tbl_name = if tbl_name.is_empty() {
            snap.table_name.clone()
        } else {
            tbl_name
        };
        let qualified = if snap.schema.trim().is_empty() {
            format!("\"{tbl_name}\"")
        } else {
            format!("\"{}\".\"{tbl_name}\"", snap.schema.trim())
        };

        let mut stmts = Vec::new();
        if self.create_mode {
            let mut col_defs = Vec::new();
            let mut pks = Vec::new();
            for col in self.draft_columns.iter().filter(|c| !c.marked_drop) {
                let mut def = format!("  \"{}\" {}", col.name, col.data_type);
                if !col.nullable {
                    def.push_str(" NOT NULL");
                }
                if !col.default_value.is_empty() {
                    def.push_str(&format!(" DEFAULT {}", col.default_value));
                }
                col_defs.push(def);
                if col.is_primary_key {
                    pks.push(format!("\"{}\"", col.name));
                }
            }
            if !pks.is_empty() {
                col_defs.push(format!("  PRIMARY KEY ({})", pks.join(", ")));
            }
            if !col_defs.is_empty() {
                stmts.push(format!(
                    "CREATE TABLE {qualified} (\n{}\n);",
                    col_defs.join(",\n")
                ));
            }
        } else {
            for col in &self.draft_columns {
                if col.is_new && !col.marked_drop {
                    let mut sql = format!(
                        "ALTER TABLE {qualified} ADD COLUMN \"{}\" {}",
                        col.name, col.data_type
                    );
                    if !col.nullable {
                        sql.push_str(" NOT NULL");
                    }
                    if !col.default_value.is_empty() {
                        sql.push_str(&format!(" DEFAULT {}", col.default_value));
                    }
                    sql.push(';');
                    stmts.push(sql);
                } else if !col.is_new && col.marked_drop {
                    stmts.push(format!(
                        "ALTER TABLE {qualified} DROP COLUMN \"{}\";",
                        col.name
                    ));
                }
            }
        }

        for idx in &self.draft_indexes {
            if idx.is_new && !idx.marked_drop {
                let uniq = if idx.unique { "UNIQUE " } else { "" };
                let cols_fmt = idx
                    .columns
                    .split(',')
                    .map(|c| format!("\"{}\"", c.trim()))
                    .collect::<Vec<_>>()
                    .join(", ");
                stmts.push(format!(
                    "CREATE {uniq}INDEX \"{}\" ON {qualified} ({cols_fmt});",
                    idx.name
                ));
            } else if !idx.is_new && idx.marked_drop {
                stmts.push(format!("DROP INDEX \"{}\";", idx.name));
            }
        }
        stmts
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
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .bg(theme.bg_surface)
                .child(div().text_sm().text_color(theme.danger).child(err.clone()))
                .child(
                    toolbar_button("struct-err-retry", "Retry", &theme)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(StructureViewEvent::Refresh))),
                )
                .into_any_element();
        }

        let Some(snap) = self.snapshot.clone() else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .bg(theme.bg_surface)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Select a table or click 'Design Table' to inspect or alter structure."),
                )
                .into_any_element();
        };

        let pending_stmts = self.pending_ddl_statements(cx);
        let pending_count = pending_stmts.len();
        let pending_preview_sql = pending_stmts.join("\n");

        let header = h_flex()
            .h(px(36.0))
            .px(px(10.0))
            .gap(px(8.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Table, 14.0, theme.accent))
            .child(if self.create_mode {
                div()
                    .w(px(200.0))
                    .child(self.draft_table_name.clone())
                    .into_any_element()
            } else {
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(if snap.schema.is_empty() {
                        snap.table_name.clone()
                    } else {
                        format!("{}.{}", snap.schema, snap.table_name)
                    })
                    .into_any_element()
            })
            .child(badge(
                if self.create_mode {
                    "CREATE TABLE"
                } else {
                    "EDIT STRUCTURE"
                },
                &theme,
            ))
            .child(div().flex_1())
            .child(
                toolbar_button("struct-refresh", "Refresh", &theme)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(StructureViewEvent::Refresh))),
            )
            .when(pending_count > 0, |el| {
                let stmts = pending_stmts.clone();
                let open_sql = pending_preview_sql.clone();
                el.child(
                    toolbar_button("struct-open-diff", "Open SQL", &theme).on_click(cx.listener(
                        move |_, _, _, cx| {
                            cx.emit(StructureViewEvent::OpenSqlInEditor(open_sql.clone()));
                        },
                    )),
                )
                .child(
                    primary_button(
                        "struct-apply-ddl",
                        format!("Apply ({pending_count})"),
                        &theme,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(StructureViewEvent::ApplyDdl(stmts.clone()));
                    })),
                )
            })
            .child(
                toolbar_button("struct-close", "×", &theme)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(StructureViewEvent::Close))),
            );

        let tabs = [
            (
                StructureTab::Columns,
                format!("Columns ({})", self.draft_columns.len()),
            ),
            (
                StructureTab::Indexes,
                format!("Indexes ({})", self.draft_indexes.len()),
            ),
            (
                StructureTab::ForeignKeys,
                format!("Foreign Keys ({})", snap.foreign_keys.len()),
            ),
            (StructureTab::Ddl, "DDL".to_string()),
        ];

        let mut tab_strip = h_flex()
            .h(px(32.0))
            .px(px(10.0))
            .gap(px(4.0))
            .bg(theme.bg_elevated)
            .border_b_1()
            .border_color(theme.border_subtle);
        for (tab, label) in tabs {
            let active = self.active_tab == tab;
            tab_strip = tab_strip.child(
                div()
                    .id(SharedString::from(format!("struct-tab-{tab:?}")))
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .bg(if active {
                        theme.bg_surface
                    } else {
                        theme.bg_elevated
                    })
                    .text_color(if active {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = tab;
                        cx.notify();
                    }))
                    .child(label),
            );
        }

        let body: gpui::AnyElement = match self.active_tab {
            StructureTab::Columns => {
                let mut col_list = v_flex().p(px(10.0)).gap(px(4.0));
                // Add column bar
                col_list = col_list.child(
                    h_flex()
                        .p(px(8.0))
                        .mb(px(6.0))
                        .gap(px(6.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(div().w(px(150.0)).child(self.new_col_name.clone()))
                        .child(div().w(px(130.0)).child(self.new_col_type.clone()))
                        .child(div().w(px(120.0)).child(self.new_col_default.clone()))
                        .child(
                            h_flex()
                                .id("new-col-null-row")
                                .gap(px(4.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.new_col_nullable = !this.new_col_nullable;
                                    cx.notify();
                                }))
                                .child(checkbox_control(
                                    "new-col-null",
                                    self.new_col_nullable,
                                    &theme,
                                ))
                                .child(div().text_xs().text_color(theme.text_secondary).child("Null")),
                        )
                        .child(
                            h_flex()
                                .id("new-col-pk-row")
                                .gap(px(4.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.new_col_pk = !this.new_col_pk;
                                    cx.notify();
                                }))
                                .child(checkbox_control("new-col-pk", self.new_col_pk, &theme))
                                .child(div().text_xs().text_color(theme.text_secondary).child("PK")),
                        )
                        .child(
                            primary_button("struct-add-col", "+ Add Column", &theme)
                                .on_click(cx.listener(|this, _, _, cx| this.add_draft_column(cx))),
                        ),
                );

                for (idx, col) in self.draft_columns.iter().enumerate() {
                    let bg = if col.marked_drop {
                        theme.danger_bg
                    } else if col.is_new {
                        theme.success_bg
                    } else if idx % 2 == 1 {
                        theme.bg_row_alt
                    } else {
                        theme.bg_surface
                    };
                    col_list = col_list.child(
                        h_flex()
                            .id(("struct-col-row", idx))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(10.0))
                            .rounded(theme.r_sm())
                            .bg(bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .w(px(180.0))
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(if col.marked_drop {
                                        theme.danger
                                    } else {
                                        theme.text_primary
                                    })
                                    .truncate()
                                    .child(col.name.clone()),
                            )
                            .child(
                                div()
                                    .w(px(140.0))
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.sql_type)
                                    .truncate()
                                    .child(col.data_type.clone()),
                            )
                            .child(badge(
                                if col.nullable { "NULL" } else { "NOT NULL" },
                                &theme,
                            ))
                            .when(col.is_primary_key, |d| d.child(badge("PK", &theme)))
                            .when(col.is_new, |d| d.child(badge("NEW", &theme)))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .truncate()
                                    .child(if col.default_value.is_empty() {
                                        "—".to_string()
                                    } else {
                                        format!("DEFAULT {}", col.default_value)
                                    }),
                            )
                            .child(if col.marked_drop {
                                toolbar_button(("col-restore", idx), "Restore", &theme)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(c) = this.draft_columns.get_mut(idx) {
                                            c.marked_drop = false;
                                            cx.notify();
                                        }
                                    }))
                            } else {
                                danger_button(
                                    ("col-drop", idx),
                                    if col.is_new { "Remove" } else { "Drop" },
                                    &theme,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(c) = this.draft_columns.get_mut(idx) {
                                        if c.is_new {
                                            this.draft_columns.remove(idx);
                                        } else {
                                            c.marked_drop = true;
                                        }
                                        cx.notify();
                                    }
                                }))
                            }),
                    );
                }

                div()
                    .id("struct-cols-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(col_list)
                    .into_any_element()
            }
            StructureTab::Indexes => {
                let mut idx_list = v_flex().p(px(10.0)).gap(px(4.0));
                idx_list = idx_list.child(
                    h_flex()
                        .p(px(8.0))
                        .mb(px(6.0))
                        .gap(px(6.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(div().w(px(160.0)).child(self.new_idx_name.clone()))
                        .child(div().flex_1().child(self.new_idx_cols.clone()))
                        .child(
                            h_flex()
                                .id("new-idx-uniq-row")
                                .gap(px(4.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.new_idx_unique = !this.new_idx_unique;
                                    cx.notify();
                                }))
                                .child(checkbox_control("new-idx-uniq", self.new_idx_unique, &theme))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child("UNIQUE"),
                                ),
                        )
                        .child(
                            primary_button("struct-add-idx", "+ Add Index", &theme)
                                .on_click(cx.listener(|this, _, _, cx| this.add_draft_index(cx))),
                        ),
                );

                for (i, idx_row) in self.draft_indexes.iter().enumerate() {
                    let bg = if idx_row.marked_drop {
                        theme.danger_bg
                    } else if idx_row.is_new {
                        theme.success_bg
                    } else {
                        theme.bg_surface
                    };
                    idx_list = idx_list.child(
                        h_flex()
                            .id(("struct-idx-row", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(10.0))
                            .rounded(theme.r_sm())
                            .bg(bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .w(px(200.0))
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(idx_row.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_secondary)
                                    .child(idx_row.columns.clone()),
                            )
                            .when(idx_row.unique, |d| d.child(badge("UNIQUE", &theme)))
                            .child(if idx_row.marked_drop {
                                toolbar_button(("idx-restore", i), "Restore", &theme).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        if let Some(x) = this.draft_indexes.get_mut(i) {
                                            x.marked_drop = false;
                                            cx.notify();
                                        }
                                    }),
                                )
                            } else {
                                danger_button(
                                    ("idx-drop", i),
                                    if idx_row.is_new { "Remove" } else { "Drop" },
                                    &theme,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(x) = this.draft_indexes.get_mut(i) {
                                            if x.is_new {
                                                this.draft_indexes.remove(i);
                                            } else {
                                                x.marked_drop = true;
                                            }
                                            cx.notify();
                                        }
                                    },
                                ))
                            }),
                    );
                }

                div()
                    .id("struct-idx-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(idx_list)
                    .into_any_element()
            }
            StructureTab::ForeignKeys => {
                let mut fk_list = v_flex().p(px(10.0)).gap(px(6.0));
                if snap.foreign_keys.is_empty() {
                    fk_list = fk_list.child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("No foreign key constraints defined on this table."),
                    );
                } else {
                    for (i, fk) in snap.foreign_keys.iter().enumerate() {
                        fk_list = fk_list.child(
                            h_flex()
                                .id(("struct-fk-row", i))
                                .px(px(10.0))
                                .py(px(6.0))
                                .gap(px(10.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_elevated)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(fk.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.sql_function)
                                        .child(format!(
                                            "{} → {}.{}",
                                            fk.column, fk.ref_table, fk.ref_column
                                        )),
                                ),
                        );
                    }
                }
                div()
                    .id("struct-fk-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(fk_list)
                    .into_any_element()
            }
            StructureTab::Ddl => {
                let ddl_text = if snap.ddl.is_empty() {
                    pending_preview_sql.clone()
                } else {
                    snap.ddl.clone()
                };
                let copy_ddl = ddl_text.clone();
                let open_ddl = ddl_text.clone();
                let mut lines_box = v_flex().p(px(12.0)).gap(px(2.0)).font_family("Menlo");
                for line in ddl_text.lines() {
                    let highlights = highlight_sql_line(line, &theme);
                    lines_box = lines_box.child(
                        div()
                            .text_xs()
                            .child(StyledText::new(line.to_string()).with_highlights(highlights)),
                    );
                }
                v_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        h_flex()
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(6.0))
                            .justify_end()
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(
                                toolbar_button("ddl-copy", "Copy DDL", &theme).on_click(
                                    cx.listener(move |_, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_ddl.clone(),
                                        ));
                                    }),
                                ),
                            )
                            .child(
                                toolbar_button("ddl-open-ed", "Open in Editor", &theme).on_click(
                                    cx.listener(move |_, _, _, cx| {
                                        cx.emit(StructureViewEvent::OpenSqlInEditor(
                                            open_ddl.clone(),
                                        ));
                                    }),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .id("struct-ddl-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .bg(theme.bg_editor)
                            .child(lines_box),
                    )
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(tab_strip)
            .child(body)
            .when(self.show_sql_preview && pending_count > 0, |el| {
                el.child(
                    v_flex()
                        .max_h(px(140.0))
                        .bg(theme.bg_editor)
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .px(px(10.0))
                                .py(px(4.0))
                                .justify_between()
                                .bg(theme.bg_header)
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_secondary)
                                        .child(format!(
                                            "SQL Preview ({pending_count} pending statement(s))"
                                        )),
                                )
                                .child(
                                    toolbar_button("struct-toggle-preview", "Hide", &theme)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.show_sql_preview = false;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .id("struct-preview-scroll")
                                .flex_1()
                                .overflow_y_scroll()
                                .p(px(8.0))
                                .font_family("Menlo")
                                .text_xs()
                                .text_color(theme.sql_keyword)
                                .child(pending_preview_sql),
                        ),
                )
            })
            .into_any_element()
    }
}
