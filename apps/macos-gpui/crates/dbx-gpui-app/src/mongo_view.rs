use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, danger_button, h_flex, icon,
    primary_button, toolbar_button, v_flex,
};
use gpui::{Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, mongo_delete_document, mongo_find_documents, mongo_insert_document,
};

/// Native GPUI MongoDB Document Browser wired directly to `dbx-core::mongo_ops`.
pub struct MongoBrowserView {
    theme: DbxTheme,
    connection_id: String,
    database: String,
    collection: String,

    filter_input: Entity<TextFieldView>,
    sort_input: Entity<TextFieldView>,
    insert_input: Entity<TextFieldView>,
    _subs: Vec<Subscription>,

    documents: Vec<serde_json::Value>,
    total: u64,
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
                .with_value(r#"{"created_by": "dbx-gpui"}"#)
                .with_monospace(true)
        });

        let sub1 = cx.subscribe(&filter_input, |this, _f, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.fetch_documents(cx);
            }
        });
        let sub2 = cx.subscribe(&sort_input, |this, _f, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.fetch_documents(cx);
            }
        });

        let mut view = Self {
            theme,
            connection_id,
            database,
            collection,
            filter_input,
            sort_input,
            insert_input,
            _subs: vec![sub1, sub2],
            documents: Vec::new(),
            total: 0,
            show_insert: false,
            loading: false,
            status: SharedString::from("Loading MongoDB documents..."),
        };
        view.fetch_documents(cx);
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.filter_input.update(cx, |i, cx| i.set_theme(theme, cx));
        self.sort_input.update(cx, |i, cx| i.set_theme(theme, cx));
        self.insert_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    pub fn fetch_documents(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();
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
                0,
                100,
                filter.as_deref(),
                sort.as_deref(),
            )
            .await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let _ = this.update(cx, |view, cx| {
                    view.loading = false;
                    view.total = res.total;
                    view.documents = res.documents;
                    view.status = SharedString::from(format!(
                        "{}.{} • Showing {} of {} documents",
                        view.database,
                        view.collection,
                        view.documents.len(),
                        view.total
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.loading = false;
                    view.status = SharedString::from(format!("Mongo query failed: {err}"));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |view, cx| {
                    view.loading = false;
                    view.status = SharedString::from(err.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn insert_document(&mut self, cx: &mut Context<Self>) {
        let doc_json = self.insert_input.read(cx).value().trim().to_string();
        if doc_json.is_empty() {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();

        let task = Tokio::spawn(cx, async move {
            mongo_insert_document(&state, &conn_id, &db, &col, &doc_json).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(inserted_id)) => {
                let _ = this.update(cx, |view, cx| {
                    view.show_insert = false;
                    view.status = SharedString::from(format!("Inserted document _id={inserted_id}"));
                    view.fetch_documents(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.status = SharedString::from(format!("Insert failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn delete_document(&mut self, id: String, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let col = self.collection.clone();

        let task = Tokio::spawn(cx, async move {
            mongo_delete_document(&state, &conn_id, &db, &col, &id).await
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(n)) => {
                let _ = this.update(cx, |view, cx| {
                    view.status = SharedString::from(format!("Deleted {n} document(s)"));
                    view.fetch_documents(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| {
                    view.status = SharedString::from(format!("Delete failed: {err}"));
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

        let mut cards = v_flex().gap(px(8.0)).p(px(12.0));
        if self.documents.is_empty() {
            cards = cards.child(
                div()
                    .p(px(18.0))
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(if self.loading {
                        "Fetching documents from MongoDB..."
                    } else {
                        "No documents found in this collection."
                    }),
            );
        } else {
            for (idx, doc) in self.documents.iter().enumerate() {
                let id_str = doc
                    .get("_id")
                    .map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Object(m) => m
                            .get("$oid")
                            .and_then(|o| o.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string()),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                let pretty =
                    serde_json::to_string_pretty(doc).unwrap_or_else(|_| doc.to_string());
                let pretty_copy = pretty.clone();
                let del_id = id_str.clone();

                cards = cards.child(
                    v_flex()
                        .rounded(px(6.0))
                        .bg(theme.bg_app)
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(
                            h_flex()
                                .px(px(10.0))
                                .py(px(5.0))
                                .justify_between()
                                .bg(theme.bg_header)
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    h_flex()
                                        .gap(px(6.0))
                                        .child(badge(format!("#{}", idx + 1), &theme))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.sql_identifier)
                                                .child(format!("_id: {id_str}")),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .gap(px(6.0))
                                        .child(
                                            toolbar_button(("mongo-copy", idx), "Copy JSON", &theme)
                                                .on_click(cx.listener(move |this, _ev, _window, cx| {
                                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                                        pretty_copy.clone(),
                                                    ));
                                                    this.status = SharedString::from("Copied document JSON");
                                                    cx.notify();
                                                })),
                                        )
                                        .when(!del_id.is_empty(), |el| {
                                            let id_for_del = del_id.clone();
                                            el.child(
                                                danger_button(("mongo-del", idx), "Delete", &theme)
                                                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                                                        this.delete_document(id_for_del.clone(), cx);
                                                    })),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .p(px(10.0))
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.text_primary)
                                .child(pretty),
                        ),
                );
            }
        }

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(
                h_flex()
                    .px(px(10.0))
                    .py(px(6.0))
                    .gap(px(8.0))
                    .bg(theme.bg_header)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(icon(DbxIcon::Braces, 14.0, theme.success))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child(format!("{}.{}", self.database, self.collection)),
                    )
                    .child(div().w(px(230.0)).child(self.filter_input.clone()))
                    .child(div().w(px(170.0)).child(self.sort_input.clone()))
                    .child(
                        primary_button("mongo-find", "Find", &theme).on_click(cx.listener(
                            |this, _ev, _window, cx| {
                                this.fetch_documents(cx);
                            },
                        )),
                    )
                    .child(
                        toolbar_button("mongo-toggle-insert", "+ Insert Doc", &theme).on_click(
                            cx.listener(|this, _ev, _window, cx| {
                                this.show_insert = !this.show_insert;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(self.status.clone()),
                    ),
            )
            .when(self.show_insert, |el| {
                el.child(
                    h_flex()
                        .px(px(10.0))
                        .py(px(8.0))
                        .gap(px(8.0))
                        .bg(theme.bg_app)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(div().flex_1().child(self.insert_input.clone()))
                        .child(
                            primary_button("mongo-do-insert", "Insert Document", &theme)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.insert_document(cx);
                                })),
                        ),
                )
            })
            .child(
                div()
                    .id("mongo-docs-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(cards),
            )
    }
}
