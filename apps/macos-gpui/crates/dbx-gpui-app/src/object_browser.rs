use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, danger_button, h_flex, icon,
    primary_button, toolbar_button, v_flex,
};
use dbx_types::types::{ExtensionInfo, FunctionInfo, SequenceInfo, TableInfo};
use gpui::{Context, Entity, EventEmitter, SharedString, Subscription, Window, div, prelude::*, px};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ObjectCategory {
    All,
    Tables,
    Views,
    Routines,
    Sequences,
    Extensions,
}

#[derive(Clone, Debug)]
pub enum ObjectBrowserEvent {
    OpenTableData(String),
    EditTableStructure(String),
    CreateNewTable,
    ViewObjectDdl { name: String, kind: String },
    DropTable(String),
    TruncateTable(String),
    Refresh,
}

#[derive(Clone, Debug)]
struct ObjectRow {
    name: String,
    kind: String,
    detail: String,
}

/// v1-parity Object Browser Tab (`Tables`, `Views`, `Functions/Procedures`, `Sequences`, `Extensions`)
/// with category filters, search, list/grid modes, and details drawer.
pub struct ObjectBrowserView {
    theme: DbxTheme,
    database: String,
    schema: String,
    tables: Vec<TableInfo>,
    functions: Vec<FunctionInfo>,
    sequences: Vec<SequenceInfo>,
    extensions: Vec<ExtensionInfo>,

    category: ObjectCategory,
    grid_mode: bool,
    selected: Option<ObjectRow>,

    search_input: Entity<TextFieldView>,
    _search_sub: Subscription,
    search_query: String,
}

impl EventEmitter<ObjectBrowserEvent> for ObjectBrowserView {}

impl ObjectBrowserView {
    pub fn new(
        theme: DbxTheme,
        database: String,
        schema: String,
        tables: Vec<TableInfo>,
        functions: Vec<FunctionInfo>,
        sequences: Vec<SequenceInfo>,
        extensions: Vec<ExtensionInfo>,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input =
            cx.new(|cx| TextFieldView::new("obj-browser-search", "Filter objects...", theme, cx));
        let _search_sub = cx.subscribe(&search_input, |this, _, ev: &TextFieldEvent, cx| {
            if let TextFieldEvent::Changed(q) = ev {
                this.search_query = q.clone();
                cx.notify();
            }
        });

        Self {
            theme,
            database,
            schema,
            tables,
            functions,
            sequences,
            extensions,
            category: ObjectCategory::All,
            grid_mode: false,
            selected: None,
            search_input,
            _search_sub,
            search_query: String::new(),
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.search_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    pub fn sync_objects(
        &mut self,
        database: String,
        schema: String,
        tables: Vec<TableInfo>,
        functions: Vec<FunctionInfo>,
        sequences: Vec<SequenceInfo>,
        extensions: Vec<ExtensionInfo>,
        cx: &mut Context<Self>,
    ) {
        self.database = database;
        self.schema = schema;
        self.tables = tables;
        self.functions = functions;
        self.sequences = sequences;
        self.extensions = extensions;
        cx.notify();
    }

    fn collect_rows(&self) -> Vec<ObjectRow> {
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for t in &self.tables {
            let is_view = t.table_type.to_ascii_uppercase().contains("VIEW");
            let match_cat = match self.category {
                ObjectCategory::All => true,
                ObjectCategory::Tables => !is_view,
                ObjectCategory::Views => is_view,
                _ => false,
            };
            if match_cat && (q.is_empty() || t.name.to_ascii_lowercase().contains(&q)) {
                out.push(ObjectRow {
                    name: t.name.clone(),
                    kind: if is_view {
                        "VIEW".to_string()
                    } else {
                        t.table_type.clone()
                    },
                    detail: t.comment.clone().unwrap_or_default(),
                });
            }
        }
        if matches!(self.category, ObjectCategory::All | ObjectCategory::Routines) {
            for f in &self.functions {
                if q.is_empty() || f.name.to_ascii_lowercase().contains(&q) {
                    out.push(ObjectRow {
                        name: f.name.clone(),
                        kind: f.function_type.clone(),
                        detail: f.arguments.clone(),
                    });
                }
            }
        }
        if matches!(self.category, ObjectCategory::All | ObjectCategory::Sequences) {
            for s in &self.sequences {
                if q.is_empty() || s.name.to_ascii_lowercase().contains(&q) {
                    out.push(ObjectRow {
                        name: s.name.clone(),
                        kind: "SEQUENCE".to_string(),
                        detail: format!("{} (inc {})", s.data_type, s.increment),
                    });
                }
            }
        }
        if matches!(self.category, ObjectCategory::All | ObjectCategory::Extensions) {
            for e in &self.extensions {
                if q.is_empty() || e.name.to_ascii_lowercase().contains(&q) {
                    out.push(ObjectRow {
                        name: e.name.clone(),
                        kind: "EXTENSION".to_string(),
                        detail: format!("v{}", e.version),
                    });
                }
            }
        }
        out
    }
}

impl Render for ObjectBrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let rows = self.collect_rows();

        let header = h_flex()
            .h(px(36.0))
            .px(px(12.0))
            .gap(px(8.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Database, 14.0, theme.accent))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(if self.schema.is_empty() {
                        format!("Object Browser — {}", self.database)
                    } else {
                        format!("Object Browser — {}.{}", self.database, self.schema)
                    }),
            )
            .child(badge(format!("{} objects", rows.len()), &theme))
            .child(div().flex_1())
            .child(div().w(px(180.0)).child(self.search_input.clone()))
            .child(
                toolbar_button(
                    "obj-view-toggle",
                    if self.grid_mode { "List" } else { "Grid" },
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.grid_mode = !this.grid_mode;
                    cx.notify();
                })),
            )
            .child(
                primary_button("obj-new-table", "+ New Table", &theme).on_click(cx.listener(
                    |_, _, _, cx| cx.emit(ObjectBrowserEvent::CreateNewTable),
                )),
            )
            .child(
                toolbar_button("obj-refresh", "Refresh", &theme)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ObjectBrowserEvent::Refresh))),
            );

        let cats = [
            (ObjectCategory::All, "All"),
            (ObjectCategory::Tables, "Tables"),
            (ObjectCategory::Views, "Views"),
            (ObjectCategory::Routines, "Functions & Procs"),
            (ObjectCategory::Sequences, "Sequences"),
            (ObjectCategory::Extensions, "Extensions"),
        ];
        let mut cat_bar = h_flex()
            .px(px(12.0))
            .py(px(6.0))
            .gap(px(4.0))
            .bg(theme.bg_elevated)
            .border_b_1()
            .border_color(theme.border_subtle);
        for (c, lbl) in cats {
            let active = self.category == c;
            cat_bar = cat_bar.child(
                div()
                    .id(SharedString::from(format!("obj-cat-{lbl}")))
                    .px(px(9.0))
                    .py(px(3.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_selected
                    } else {
                        theme.bg_surface
                    })
                    .text_color(if active {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.category = c;
                        cx.notify();
                    }))
                    .child(lbl),
            );
        }

        let main_list: gpui::AnyElement = if self.grid_mode {
            let mut grid = h_flex().p(px(12.0)).gap(px(10.0)).flex_wrap();
            for (idx, row) in rows.iter().enumerate() {
                let r_click = row.clone();
                let r_name = row.name.clone();
                grid = grid.child(
                    v_flex()
                        .id(("obj-card", idx))
                        .w(px(210.0))
                        .p(px(10.0))
                        .gap(px(6.0))
                        .rounded(theme.r_md())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .cursor_pointer()
                        .hover(move |s| s.border_color(theme.accent))
                        .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                            this.selected = Some(r_click.clone());
                            if ev.click_count() >= 2 {
                                cx.emit(ObjectBrowserEvent::OpenTableData(r_name.clone()));
                            }
                            cx.notify();
                        }))
                        .child(
                            h_flex()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(row.name.clone()),
                                )
                                .child(badge(row.kind.clone(), &theme)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(if row.detail.is_empty() {
                                    "—".to_string()
                                } else {
                                    row.detail.clone()
                                }),
                        ),
                );
            }
            div()
                .id("obj-grid-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .child(grid)
                .into_any_element()
        } else {
            let mut list = v_flex().p(px(10.0)).gap(px(3.0));
            for (idx, row) in rows.iter().enumerate() {
                let r_click = row.clone();
                let r_name = row.name.clone();
                let r_struct = row.name.clone();
                let selected = self
                    .selected
                    .as_ref()
                    .is_some_and(|s| s.name == row.name && s.kind == row.kind);
                list = list.child(
                    h_flex()
                        .id(("obj-row", idx))
                        .px(px(10.0))
                        .py(px(6.0))
                        .gap(px(10.0))
                        .rounded(theme.r_sm())
                        .bg(if selected {
                            theme.bg_selected
                        } else if idx % 2 == 1 {
                            theme.bg_row_alt
                        } else {
                            theme.bg_surface
                        })
                        .border_1()
                        .border_color(theme.border_subtle)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                            this.selected = Some(r_click.clone());
                            if ev.click_count() >= 2 {
                                cx.emit(ObjectBrowserEvent::OpenTableData(r_name.clone()));
                            }
                            cx.notify();
                        }))
                        .child(icon(DbxIcon::Table, 13.0, theme.accent))
                        .child(
                            div()
                                .w(px(220.0))
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(row.name.clone()),
                        )
                        .child(badge(row.kind.clone(), &theme))
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(row.detail.clone()),
                        )
                        .child(
                            toolbar_button(("obj-open-struct", idx), "Structure", &theme)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(ObjectBrowserEvent::EditTableStructure(
                                        r_struct.clone(),
                                    ));
                                })),
                        ),
                );
            }
            div()
                .id("obj-list-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .child(list)
                .into_any_element()
        };

        let drawer = self.selected.clone().map(|sel| {
            let name_data = sel.name.clone();
            let name_struct = sel.name.clone();
            let name_ddl = sel.name.clone();
            let kind_ddl = sel.kind.clone();
            let name_trunc = sel.name.clone();
            let name_drop = sel.name.clone();
            v_flex()
                .w(px(240.0))
                .h_full()
                .p(px(12.0))
                .gap(px(8.0))
                .bg(theme.bg_sidebar)
                .border_l_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child("OBJECT ACTIONS"),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child(sel.name.clone()),
                )
                .child(badge(sel.kind.clone(), &theme))
                .child(
                    primary_button("obj-act-data", "View Data", &theme).on_click(cx.listener(
                        move |_, _, _, cx| {
                            cx.emit(ObjectBrowserEvent::OpenTableData(name_data.clone()));
                        },
                    )),
                )
                .child(
                    toolbar_button("obj-act-struct", "Edit Structure", &theme).on_click(
                        cx.listener(move |_, _, _, cx| {
                            cx.emit(ObjectBrowserEvent::EditTableStructure(name_struct.clone()));
                        }),
                    ),
                )
                .child(
                    toolbar_button("obj-act-ddl", "View DDL / Source", &theme).on_click(
                        cx.listener(move |_, _, _, cx| {
                            cx.emit(ObjectBrowserEvent::ViewObjectDdl {
                                name: name_ddl.clone(),
                                kind: kind_ddl.clone(),
                            });
                        }),
                    ),
                )
                .child(
                    danger_button("obj-act-trunc", "Truncate Table", &theme).on_click(cx.listener(
                        move |_, _, _, cx| {
                            cx.emit(ObjectBrowserEvent::TruncateTable(name_trunc.clone()));
                        },
                    )),
                )
                .child(
                    danger_button("obj-act-drop", "Drop Table", &theme).on_click(cx.listener(
                        move |_, _, _, cx| {
                            cx.emit(ObjectBrowserEvent::DropTable(name_drop.clone()));
                        },
                    )),
                )
        });

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(cat_bar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .items_stretch()
                    .child(main_list)
                    .when_some(drawer, |el, d| el.child(d)),
            )
    }
}
