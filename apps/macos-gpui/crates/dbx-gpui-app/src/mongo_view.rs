use dbx_core::db::mongo_driver::MongoIndexSpec;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, danger_button, h_flex, icon,
    primary_button, toolbar_button, v_flex,
};
use gpui::{ClipboardItem, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, mongo_create_index, mongo_delete_document, mongo_drop_index,
    mongo_find_documents, mongo_insert_document, mongo_list_indexes, mongo_replace_document,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MongoViewMode {
    Document,
    Table,
    Indexes,
}

/// v1-parity MongoDB Document & Index Browser:
/// - Document View (30/70 split with editable JSON replace)
/// - Table View (flat key columns)
/// - Index Manager (list, create, drop indexes)
/// - Pagination (`skip`/`limit`) + Filter/Sort JSON + Insert & Delete
pub struct MongoBrowserView {
    theme: DbxTheme,
    connection_id: String,
    database: String,
    collection: String,
    mode: MongoViewMode,

    filter_input: Entity<TextFieldView>,
    sort_input: Entity<TextFieldView>,
    insert_input: Entity<TextFieldView>,
    edit_doc_input: Entity<TextFieldView>,
    new_index_keys_input: Entity<TextFieldView>,
    _subs: Vec<Subscription>,

    documents: Vec<serde_json::Value>,
    selected_idx: Option<usize>,
    indexes: Vec<MongoIndexSpec>,
    total: u64,
    page: usize,
    page_size: usize,
    show_insert: bool,
    loading: bool,
    status: SharedString,
}

impl MongoBrowserView {
    pub fn new(
        connection_id: String,
        database: String,
        collection: String,
        theme: DbxTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter_input = cx.new(|cx| {
            TextFieldView::new("mongo-filter", r#"Filter JSON e.g. {"status":"active"}"#, theme, cx)
                .with_value("{}")
                .with_monospace(true)
        });
        let sort_input = cx.new(|cx| {
            TextFieldView::new("mongo-sort", r#"Sort JSON e.g. {"_id":-1}"#, theme, cx)
                .with_value("{}")
                .with_monospace(true)
        });
        let insert_input = cx.new(|cx| {
            TextFieldView::new("mongo-insert", r#"{"name": "example"}"#, theme, cx)
                .with_value(r#"{"created_by": "dbx"}"#)
                .with_monospace(true)
        });
        let edit_doc_input = cx.new(|cx| {
            TextFieldView::new("mongo-edit-doc", "Edit selected JSON document...", theme, cx)
                .with_monospace(true)
        });
        let new_index_keys_input = cx.new(|cx| {
            TextFieldView::new("mongo-new-idx", r#"Keys JSON e.g. {"email": 1}"#, theme, cx)
                .with_value(r#"{"created_at": -1}"#)
                .with_monospace(true)
        });

        let sub1 = cx.subscribe(&filter_input, |this, _, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.page = 0;
                this.fetch_documents(cx);
            }
        });
        let sub2 = cx.subscribe(&sort_input, |this, _, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.page = 0;
                this.fetch_documents(cx);
            }
        });

        let mut view = Self {
            theme,
            connection_id,
            database,
            collection,
            mode: MongoViewMode::Document,
            filter_input,
            sort_input,
            insert_input,
            edit_doc_input,
            new_index_keys_input,
            _subs: vec![sub1, sub2],
            documents: Vec::new(),
            selected_idx: None,
            indexes: Vec::new(),
            total: 0,
            page: 0,
            page_size: 50,
            show_insert: false,
            loading: false,
            status: SharedString::from("Loading MongoDB documents..."),
        };
        view.fetch_documents(cx);
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.filter_input,
            &self.sort_input,
            &self.insert_input,
            &self.edit_doc_input,
            &self.new_index_keys_input,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn doc_id_string(doc: &serde_json::Value) -> Option<String> {
        let id = doc.get("_id")?;
        match id {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Object(map) => map
                .get("$oid")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| Some(id.to_string())),
            other => Some(other.to_string()),
        }
    }

    pub fn fetch_documents(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();
        let skip = (self.page * self.page_size) as u64;
        let limit = self.page_size as i64;
        let filter = {
            let v = self.filter_input.read(cx).value().trim().to_string();
            if v.is_empty() || v == "{}" { None } else { Some(v) }
        };
        let sort = {
            let v = self.sort_input.read(cx).value().trim().to_string();
            if v.is_empty() || v == "{}" { None } else { Some(v) }
        };

        self.loading = true;
        self.status = SharedString::from(format!("Querying {db}.{col}..."));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            mongo_find_documents(
                &state,
                &conn_id,
                &db,
                &col,
                skip,
                limit,
                filter.as_deref(),
                sort.as_deref(),
            )
            .await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.total = res.total;
                    v.documents = res.documents;
                    v.selected_idx = if v.documents.is_empty() { None } else { Some(0) };
                    if let Some(first) = v.documents.first() {
                        let txt = first.to_string();
                        v.edit_doc_input.update(cx, |f, cx| f.set_value(txt, cx));
                    }
                    v.status = SharedString::from(format!(
                        "Page {} • {} of {} documents",
                        v.page + 1,
                        v.documents.len(),
                        v.total
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn load_indexes(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            mongo_list_indexes(&state, &conn_id, &db, &col).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(idxs)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("{} index(es)", idxs.len()));
                    v.indexes = idxs;
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Index load error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn insert_document(&mut self, cx: &mut Context<Self>) {
        let raw = self.insert_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            mongo_insert_document(&state, &conn_id, &db, &col, &raw).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(id)) => {
                let _ = this.update(cx, |v, cx| {
                    v.show_insert = false;
                    v.status = SharedString::from(format!("Inserted document _id={id}"));
                    v.fetch_documents(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Insert failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn save_selected_document(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.selected_idx else {
            return;
        };
        let Some(doc) = self.documents.get(idx) else {
            return;
        };
        let Some(id) = Self::doc_id_string(doc) else {
            self.status = SharedString::from("Document has no _id to update");
            cx.notify();
            return;
        };
        let updated_json = self.edit_doc_input.read(cx).value().trim().to_string();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            mongo_replace_document(&state, &conn_id, &db, &col, &id, &updated_json).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(_)) => {
                let _ = this.update(cx, |v, cx| {
                    v.status = SharedString::from("Updated document");
                    v.fetch_documents(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Update failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn delete_document_by_id(&mut self, id: String, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            mongo_delete_document(&state, &conn_id, &db, &col, &id).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(_)) => {
                let _ = this.update(cx, |v, cx| {
                    v.status = SharedString::from("Deleted document");
                    v.fetch_documents(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Delete failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }
}

impl Render for MongoBrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        let header = h_flex()
            .h(px(36.0))
            .px(px(12.0))
            .gap(px(8.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Database, 14.0, theme.success))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(format!("{}.{}", self.database, self.collection)),
            )
            .children(
                [
                    (MongoViewMode::Document, "Documents"),
                    (MongoViewMode::Table, "Table"),
                    (MongoViewMode::Indexes, "Indexes"),
                ]
                .into_iter()
                .map(|(m, lbl)| {
                    let active = self.mode == m;
                    div()
                        .id(SharedString::from(format!("mongo-mode-{lbl}")))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(theme.r_sm())
                        .text_xs()
                        .cursor_pointer()
                        .bg(if active {
                            theme.bg_selected
                        } else {
                            theme.bg_header
                        })
                        .text_color(if active {
                            theme.accent
                        } else {
                            theme.text_secondary
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.mode = m;
                            if m == MongoViewMode::Indexes {
                                this.load_indexes(cx);
                            } else {
                                cx.notify();
                            }
                        }))
                        .child(lbl)
                }),
            )
            .child(div().flex_1())
            .child(badge(self.status.clone(), &theme))
            .child(
                toolbar_button("mongo-toggle-insert", "+ Insert Doc", &theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.show_insert = !this.show_insert;
                        cx.notify();
                    },
                )),
            );

        let filter_bar = h_flex()
            .p(px(8.0))
            .gap(px(6.0))
            .bg(theme.bg_elevated)
            .border_b_1()
            .border_color(theme.border_subtle)
            .child(div().flex_1().child(self.filter_input.clone()))
            .child(div().w(px(200.0)).child(self.sort_input.clone()))
            .child(
                primary_button("mongo-find-btn", "Find", &theme).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.page = 0;
                        this.fetch_documents(cx);
                    },
                )),
            )
            .child(
                toolbar_button("mongo-prev", "←", &theme).on_click(cx.listener(|this, _, _, cx| {
                    if this.page > 0 {
                        this.page -= 1;
                        this.fetch_documents(cx);
                    }
                })),
            )
            .child(badge(format!("P{}", self.page + 1), &theme))
            .child(
                toolbar_button("mongo-next", "→", &theme).on_click(cx.listener(|this, _, _, cx| {
                    this.page += 1;
                    this.fetch_documents(cx);
                })),
            );

        let body: gpui::AnyElement = match self.mode {
            MongoViewMode::Document => {
                let mut left_list = v_flex()
                    .id("mongo-doc-list")
                    .w(px(260.0))
                    .h_full()
                    .overflow_y_scroll()
                    .p(px(6.0))
                    .gap(px(4.0))
                    .bg(theme.bg_sidebar)
                    .border_r_1()
                    .border_color(theme.border);
                for (i, doc) in self.documents.iter().enumerate() {
                    let selected = self.selected_idx == Some(i);
                    let id_str =
                        Self::doc_id_string(doc).unwrap_or_else(|| format!("Doc #{}", i + 1));
                    let doc_str = doc.to_string();
                    left_list = left_list.child(
                        div()
                            .id(("mongo-doc-item", i))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(theme.r_sm())
                            .cursor_pointer()
                            .bg(if selected {
                                theme.bg_selected
                            } else {
                                theme.bg_sidebar
                            })
                            .border_1()
                            .border_color(if selected {
                                theme.border_focus
                            } else {
                                theme.border_subtle
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_idx = Some(i);
                                this.edit_doc_input
                                    .update(cx, |f, cx| f.set_value(doc_str.clone(), cx));
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_xs()
                                    .font_family("Menlo")
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(id_str),
                            ),
                    );
                }

                let selected_doc = self.selected_idx.and_then(|i| self.documents.get(i));
                let pretty = selected_doc
                    .map(|d| serde_json::to_string_pretty(d).unwrap_or_else(|_| d.to_string()))
                    .unwrap_or_else(|| "Select a document on the left to inspect or edit.".to_string());
                let pretty_copy = pretty.clone();
                let del_id = selected_doc.and_then(Self::doc_id_string);

                let right_pane = v_flex()
                    .flex_1()
                    .h_full()
                    .min_h(px(0.0))
                    .child(
                        h_flex()
                            .p(px(8.0))
                            .gap(px(6.0))
                            .bg(theme.bg_elevated)
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(div().flex_1().child(self.edit_doc_input.clone()))
                            .child(
                                primary_button("mongo-save-doc", "Replace Doc", &theme).on_click(
                                    cx.listener(|this, _, _, cx| this.save_selected_document(cx)),
                                ),
                            )
                            .child(
                                toolbar_button("mongo-copy-doc", "Copy", &theme).on_click(
                                    cx.listener(move |_, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            pretty_copy.clone(),
                                        ));
                                    }),
                                ),
                            )
                            .when_some(del_id, |el, id| {
                                el.child(danger_button("mongo-del-doc", "Delete", &theme).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.delete_document_by_id(id.clone(), cx);
                                    }),
                                ))
                            }),
                    )
                    .child(
                        div()
                            .id("mongo-json-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .p(px(12.0))
                            .bg(theme.bg_editor)
                            .font_family("Menlo")
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(pretty),
                    );

                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .items_stretch()
                    .child(left_list)
                    .child(right_pane)
                    .into_any_element()
            }
            MongoViewMode::Table => {
                // Collect top-level keys across visible documents
                let mut cols: Vec<String> = Vec::new();
                for doc in self.documents.iter().take(30) {
                    if let Some(obj) = doc.as_object() {
                        for k in obj.keys() {
                            if !cols.contains(k) && cols.len() < 12 {
                                cols.push(k.clone());
                            }
                        }
                    }
                }
                let mut table = v_flex().p(px(10.0)).gap(px(3.0));
                if !cols.is_empty() {
                    table = table.child(
                        h_flex()
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .children(cols.iter().map(|c| {
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(c.clone())
                            })),
                    );
                }
                for (i, doc) in self.documents.iter().enumerate() {
                    let obj = doc.as_object();
                    table = table.child(
                        h_flex()
                            .id(("mongo-tbl-row", i))
                            .px(px(8.0))
                            .py(px(5.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(if i % 2 == 1 {
                                theme.bg_row_alt
                            } else {
                                theme.bg_surface
                            })
                            .children(cols.iter().map(|c| {
                                let txt = obj
                                    .and_then(|m| m.get(c))
                                    .map(|v| match v {
                                        serde_json::Value::String(s) => s.clone(),
                                        serde_json::Value::Null => "NULL".to_string(),
                                        other => other.to_string(),
                                    })
                                    .unwrap_or_else(|| "—".to_string());
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(txt)
                            })),
                    );
                }
                div()
                    .id("mongo-tbl-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(table)
                    .into_any_element()
            }
            MongoViewMode::Indexes => {
                let mut list = v_flex().p(px(12.0)).gap(px(6.0));
                list = list.child(
                    h_flex()
                        .p(px(8.0))
                        .gap(px(8.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(div().flex_1().child(self.new_index_keys_input.clone()))
                        .child(
                            primary_button("mongo-create-idx", "+ Create Index", &theme).on_click(
                                cx.listener(|this, _, _, cx| {
                                    let keys = this
                                        .new_index_keys_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    let state = cx.global::<DbxCoreGlobal>().state.clone();
                                    let cid = this.connection_id.clone();
                                    let db = this.database.clone();
                                    let col = this.collection.clone();
                                    let task = Tokio::spawn(cx, async move {
                                        mongo_create_index(&state, &cid, &db, &col, &keys, None)
                                            .await
                                    });
                                    cx.spawn(async move |this, cx| {
                                        if let Ok(Ok(_)) = task.await {
                                            let _ = this.update(cx, |v, cx| v.load_indexes(cx));
                                        }
                                    })
                                    .detach();
                                }),
                            ),
                        ),
                );
                for (i, idx) in self.indexes.iter().enumerate() {
                    let name_del = idx.name.clone();
                    list = list.child(
                        h_flex()
                            .id(("mongo-idx-row", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .w(px(180.0))
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(idx.name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_family("Menlo")
                                    .text_color(theme.text_secondary)
                                    .child(format!("{:?}", idx.keys)),
                            )
                            .when(idx.is_unique, |d| d.child(badge("UNIQUE", &theme)))
                            .when(idx.name != "_id_", |d| {
                                d.child(
                                    danger_button(("mongo-drop-idx", i), "Drop", &theme).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            let state = cx.global::<DbxCoreGlobal>().state.clone();
                                            let cid = this.connection_id.clone();
                                            let db = this.database.clone();
                                            let col = this.collection.clone();
                                            let nm = name_del.clone();
                                            let task = Tokio::spawn(cx, async move {
                                                mongo_drop_index(&state, &cid, &db, &col, &nm).await
                                            });
                                            cx.spawn(async move |this, cx| {
                                                if let Ok(Ok(_)) = task.await {
                                                    let _ =
                                                        this.update(cx, |v, cx| v.load_indexes(cx));
                                                }
                                            })
                                            .detach();
                                        }),
                                    ),
                                )
                            }),
                    );
                }
                div()
                    .id("mongo-idx-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .when(self.show_insert, |el| {
                el.child(
                    h_flex()
                        .p(px(8.0))
                        .gap(px(6.0))
                        .bg(theme.bg_elevated)
                        .border_b_1()
                        .border_color(theme.border_subtle)
                        .child(div().flex_1().child(self.insert_input.clone()))
                        .child(
                            primary_button("mongo-do-insert", "Insert", &theme)
                                .on_click(cx.listener(|this, _, _, cx| this.insert_document(cx))),
                        ),
                )
            })
            .when(self.mode != MongoViewMode::Indexes, |el| el.child(filter_bar))
            .child(body)
    }
}
