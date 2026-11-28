use std::sync::Arc;

use dbx_core::document_ops::ElasticsearchIndexMetadataKind;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldEvent, TextFieldView, badge, h_flex, icon, primary_button,
    toolbar_button, v_flex,
};
use dbx_types::types::QueryResult;
use gpui::{ClipboardItem, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, es_find_documents, es_get_index_metadata, es_list_indices, execute_sql,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EsSubTab {
    Documents,
    DslConsole,
    Mapping,
    Settings,
    Stats,
}

/// v1-parity Elasticsearch Index Browser, HTTP+JSON DSL Console, and Mapping/Settings/Stats Inspector.
pub struct ElasticsearchBrowserView {
    theme: DbxTheme,
    connection_id: String,
    connection_name: SharedString,
    active_index: String,
    indices: Vec<String>,
    sub_tab: EsSubTab,

    filter_input: Entity<TextFieldView>,
    dsl_input: Entity<TextFieldView>,
    _subs: Vec<Subscription>,

    documents: Vec<serde_json::Value>,
    total: u64,
    page: usize,
    page_size: usize,
    dsl_result: Option<Arc<QueryResult>>,
    meta_json: Option<SharedString>,
    loading: bool,
    status: SharedString,
}

impl ElasticsearchBrowserView {
    pub fn new(
        connection_id: String,
        connection_name: String,
        initial_index: String,
        theme: DbxTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let default_dsl = if initial_index.is_empty() {
            "GET /_cat/indices?format=json".to_string()
        } else {
            format!("POST /{initial_index}/_search\n{{\"query\": {{\"match_all\": {{}}}}, \"size\": 25}}")
        };

        let filter_input = cx.new(|cx| {
            TextFieldView::new("es-filter", r#"Query JSON e.g. {"match_all":{}}"#, theme, cx)
                .with_value("{}")
                .with_monospace(true)
        });
        let dsl_input = cx.new(|cx| {
            TextFieldView::new("es-dsl", "GET /_search or POST /index/_search {...}", theme, cx)
                .with_value(default_dsl)
                .with_monospace(true)
        });

        let sub1 = cx.subscribe(&filter_input, |this, _, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.page = 0;
                this.fetch_documents(cx);
            }
        });
        let sub2 = cx.subscribe(&dsl_input, |this, _, ev: &TextFieldEvent, cx| {
            if matches!(ev, TextFieldEvent::Submit(_)) {
                this.run_dsl(cx);
            }
        });

        let mut view = Self {
            theme,
            connection_id,
            connection_name: SharedString::from(connection_name),
            active_index: initial_index,
            indices: Vec::new(),
            sub_tab: EsSubTab::Documents,
            filter_input,
            dsl_input,
            _subs: vec![sub1, sub2],
            documents: Vec::new(),
            total: 0,
            page: 0,
            page_size: 50,
            dsl_result: None,
            meta_json: None,
            loading: false,
            status: SharedString::from("Loading Elasticsearch indices..."),
        };
        view.load_indices(cx);
        if !view.active_index.is_empty() {
            view.fetch_documents(cx);
        }
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.filter_input.update(cx, |i, cx| i.set_theme(theme, cx));
        self.dsl_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    fn load_indices(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let task = Tokio::spawn(cx, async move { es_list_indices(&state, &conn_id).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(cols)) = task.await {
                let _ = this.update(cx, |v, cx| {
                    v.indices = cols.into_iter().map(|c| c.name).collect();
                    if v.active_index.is_empty() {
                        if let Some(first) = v.indices.first().cloned() {
                            v.active_index = first;
                            v.fetch_documents(cx);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn fetch_documents(&mut self, cx: &mut Context<Self>) {
        if self.active_index.is_empty() {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let index = self.active_index.clone();
        let skip = (self.page * self.page_size) as u64;
        let limit = self.page_size as i64;
        let filter = {
            let v = self.filter_input.read(cx).value().trim().to_string();
            if v.is_empty() || v == "{}" {
                None
            } else {
                Some(v)
            }
        };

        self.loading = true;
        self.status = SharedString::from(format!("Searching {index}..."));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            es_find_documents(&state, &conn_id, &index, skip, limit, filter.as_deref(), None).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.total = res.total;
                    v.documents = res.documents;
                    v.status = SharedString::from(format!(
                        "{} docs (total {}) in {}",
                        v.documents.len(),
                        v.total,
                        v.active_index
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

    fn load_metadata(&mut self, kind: ElasticsearchIndexMetadataKind, cx: &mut Context<Self>) {
        if self.active_index.is_empty() {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let index = self.active_index.clone();
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            es_get_index_metadata(&state, &conn_id, &index, kind).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(val)) => {
                let pretty =
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string());
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.meta_json = Some(SharedString::from(pretty));
                    v.status = SharedString::from(format!("Loaded metadata for {}", v.active_index));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.meta_json = Some(SharedString::from(format!("Error: {err}")));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn run_dsl(&mut self, cx: &mut Context<Self>) {
        let dsl = self.dsl_input.read(cx).value().trim().to_string();
        if dsl.is_empty() {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.active_index.clone();
        self.loading = true;
        self.status = SharedString::from("Executing Elasticsearch DSL request...");
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            execute_sql(&state, &conn_id, &db, None, &dsl, None, 500).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(res)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!(
                        "200 OK • {} row(s) • {} ms",
                        res.rows.len(),
                        res.execution_time_ms
                    ));
                    v.dsl_result = Some(res);
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("DSL Error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }
}

impl Render for ElasticsearchBrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        let tabs = [
            (EsSubTab::Documents, "Documents"),
            (EsSubTab::DslConsole, "REST / DSL Console"),
            (EsSubTab::Mapping, "Mapping"),
            (EsSubTab::Settings, "Settings"),
            (EsSubTab::Stats, "Stats"),
        ];

        let mut header = h_flex()
            .h(px(38.0))
            .px(px(12.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Database, 14.0, theme.accent))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(format!("{} / {}", self.connection_name, self.active_index)),
            );

        for (t, lbl) in tabs {
            let active = self.sub_tab == t;
            header = header.child(
                div()
                    .id(SharedString::from(format!("es-tab-{lbl}")))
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
                        this.sub_tab = t;
                        match t {
                            EsSubTab::Mapping => {
                                this.load_metadata(ElasticsearchIndexMetadataKind::Mapping, cx)
                            }
                            EsSubTab::Settings => {
                                this.load_metadata(ElasticsearchIndexMetadataKind::Settings, cx)
                            }
                            EsSubTab::Stats => {
                                this.load_metadata(ElasticsearchIndexMetadataKind::Stats, cx)
                            }
                            EsSubTab::Documents => this.fetch_documents(cx),
                            EsSubTab::DslConsole => cx.notify(),
                        }
                    }))
                    .child(lbl),
            );
        }

        header = header
            .child(div().flex_1())
            .child(badge(self.status.clone(), &theme));

        // Left index rail
        let mut index_rail = v_flex()
            .id("es-index-rail")
            .w(px(200.0))
            .h_full()
            .overflow_y_scroll()
            .p(px(6.0))
            .gap(px(2.0))
            .bg(theme.bg_sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .px(px(6.0))
                    .py(px(4.0))
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child(format!("INDICES ({})", self.indices.len())),
            );
        for (i, idx_name) in self.indices.iter().enumerate() {
            let active = *idx_name == self.active_index;
            let name_c = idx_name.clone();
            index_rail = index_rail.child(
                div()
                    .id(("es-idx", i))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_selected
                    } else {
                        theme.bg_sidebar
                    })
                    .text_color(if active {
                        theme.accent
                    } else {
                        theme.text_primary
                    })
                    .truncate()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_index = name_c.clone();
                        this.page = 0;
                        this.fetch_documents(cx);
                    }))
                    .child(idx_name.clone()),
            );
        }

        let main_body: gpui::AnyElement = match self.sub_tab {
            EsSubTab::Documents => {
                let mut doc_list = v_flex().p(px(10.0)).gap(px(8.0));
                for (i, doc) in self.documents.iter().enumerate() {
                    let pretty =
                        serde_json::to_string_pretty(doc).unwrap_or_else(|_| doc.to_string());
                    let copy_txt = pretty.clone();
                    doc_list = doc_list.child(
                        v_flex()
                            .id(("es-doc", i))
                            .p(px(10.0))
                            .gap(px(6.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_editor)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(badge(format!("Hit #{}", self.page * self.page_size + i + 1), &theme))
                                    .child(
                                        toolbar_button(("es-doc-copy", i), "Copy JSON", &theme)
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_txt.clone(),
                                                ));
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(pretty),
                            ),
                    );
                }
                v_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        h_flex()
                            .p(px(8.0))
                            .gap(px(6.0))
                            .bg(theme.bg_elevated)
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(div().flex_1().child(self.filter_input.clone()))
                            .child(
                                primary_button("es-search-btn", "Search", &theme).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.page = 0;
                                        this.fetch_documents(cx);
                                    }),
                                ),
                            )
                            .child(
                                toolbar_button("es-prev", "← Prev", &theme).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        if this.page > 0 {
                                            this.page -= 1;
                                            this.fetch_documents(cx);
                                        }
                                    },
                                )),
                            )
                            .child(badge(format!("Page {}", self.page + 1), &theme))
                            .child(
                                toolbar_button("es-next", "Next →", &theme).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.page += 1;
                                        this.fetch_documents(cx);
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id("es-docs-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .child(doc_list),
                    )
                    .into_any_element()
            }
            EsSubTab::DslConsole => {
                let mut out_text = String::from("Enter an Elasticsearch REST/DSL query above (e.g. GET /_cat/indices?format=json) and click Run.");
                if let Some(res) = &self.dsl_result {
                    out_text = res
                        .rows
                        .iter()
                        .map(|r| {
                            r.iter()
                                .map(|v| match v {
                                    serde_json::Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                })
                                .collect::<Vec<_>>()
                                .join(" | ")
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                v_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        h_flex()
                            .p(px(8.0))
                            .gap(px(6.0))
                            .bg(theme.bg_elevated)
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(div().flex_1().child(self.dsl_input.clone()))
                            .child(
                                primary_button("es-run-dsl", "Run DSL", &theme)
                                    .on_click(cx.listener(|this, _, _, cx| this.run_dsl(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("es-dsl-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .p(px(12.0))
                            .bg(theme.bg_editor)
                            .font_family("Menlo")
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(out_text),
                    )
                    .into_any_element()
            }
            EsSubTab::Mapping | EsSubTab::Settings | EsSubTab::Stats => {
                let txt = self
                    .meta_json
                    .clone()
                    .unwrap_or_else(|| SharedString::from("Loading..."));
                div()
                    .id("es-meta-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(12.0))
                    .bg(theme.bg_editor)
                    .font_family("Menlo")
                    .text_xs()
                    .text_color(theme.text_primary)
                    .child(txt)
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .items_stretch()
                    .child(index_rail)
                    .child(main_body),
            )
    }
}
