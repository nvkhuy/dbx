use std::sync::Arc;

use dbx_gpui_ui::{DbxIcon, DbxTheme, badge, h_flex, icon, toolbar_button, v_flex};
use dbx_types::types::QueryResult;
use gpui::{Context, EventEmitter, SharedString, Window, div, prelude::*, px};

#[derive(Clone, Debug)]
pub enum ExplainViewEvent {
    Close,
}

/// Native GPUI Query Explain Plan Viewer (renders PostgreSQL / MySQL / SQLite / DuckDB EXPLAIN output).
pub struct ExplainPlanView {
    theme: DbxTheme,
    explain_sql: SharedString,
    result: Option<Arc<QueryResult>>,
    error: Option<SharedString>,
    loading: bool,
}

impl EventEmitter<ExplainViewEvent> for ExplainPlanView {}

impl ExplainPlanView {
    pub fn new(theme: DbxTheme) -> Self {
        Self {
            theme,
            explain_sql: SharedString::default(),
            result: None,
            error: None,
            loading: false,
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

    pub fn set_result(
        &mut self,
        explain_sql: String,
        result: Arc<QueryResult>,
        cx: &mut Context<Self>,
    ) {
        self.loading = false;
        self.error = None;
        self.explain_sql = SharedString::from(explain_sql);
        self.result = Some(result);
        cx.notify();
    }

    pub fn set_error(&mut self, err: String, cx: &mut Context<Self>) {
        self.loading = false;
        self.error = Some(SharedString::from(err));
        cx.notify();
    }

    fn format_plan_text(res: &QueryResult) -> String {
        let mut out = String::new();
        for row in &res.rows {
            let line = row
                .iter()
                .map(|v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => "NULL".to_string(),
                    other => other.to_string(),
                })
                .collect::<Vec<_>>()
                .join("  |  ");
            out.push_str(&line);
            out.push('\n');
        }
        out
    }
}

impl Render for ExplainPlanView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let copy_text = self.result.as_ref().map(|r| Self::format_plan_text(r));

        let header = h_flex()
            .h(px(32.0))
            .px(px(10.0))
            .gap(px(8.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Activity, 13.0, theme.warning))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child("Execution Plan (EXPLAIN)"),
            )
            .when_some(self.result.as_ref(), |el, res| {
                el.child(badge(
                    format!("{} step(s) • {} ms", res.rows.len(), res.execution_time_ms),
                    &theme,
                ))
            })
            .child(div().flex_1())
            .when_some(copy_text, |el, text| {
                el.child(
                    toolbar_button("explain-copy", "Copy Plan", &theme).on_click(cx.listener(
                        move |_this, _ev, _window, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                        },
                    )),
                )
            })
            .child(
                toolbar_button("explain-close", "×", &theme).on_click(cx.listener(
                    |_this, _ev, _window, cx| {
                        cx.emit(ExplainViewEvent::Close);
                    },
                )),
            );

        let body: gpui::AnyElement = if self.loading {
            div()
                .p(px(16.0))
                .text_xs()
                .text_color(theme.text_muted)
                .child("Computing execution plan on dbx-core...")
                .into_any_element()
        } else if let Some(err) = &self.error {
            div()
                .p(px(14.0))
                .text_xs()
                .text_color(theme.danger)
                .child(err.clone())
                .into_any_element()
        } else if let Some(res) = &self.result {
            let mut rows_col = v_flex().gap(px(4.0)).p(px(12.0));
            if !self.explain_sql.is_empty() {
                rows_col = rows_col.child(
                    div()
                        .p(px(8.0))
                        .mb(px(6.0))
                        .rounded(px(5.0))
                        .bg(theme.bg_editor)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .text_xs()
                        .font_family("Menlo")
                        .text_color(theme.sql_comment)
                        .child(self.explain_sql.clone()),
                );
            }

            // Column headers if multi-column EXPLAIN (e.g. MySQL / SQLite QUERY PLAN)
            if res.columns.len() > 1 {
                let mut hdr = h_flex()
                    .px(px(8.0))
                    .py(px(5.0))
                    .gap(px(12.0))
                    .rounded(px(4.0))
                    .bg(theme.bg_elevated);
                for col in &res.columns {
                    hdr = hdr.child(
                        div()
                            .flex_1()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_secondary)
                            .child(col.clone()),
                    );
                }
                rows_col = rows_col.child(hdr);
            }

            for (idx, row) in res.rows.iter().enumerate() {
                let mut r_el = h_flex()
                    .px(px(8.0))
                    .py(px(5.0))
                    .gap(px(12.0))
                    .rounded(px(4.0))
                    .bg(if idx % 2 == 1 {
                        theme.bg_row_alt
                    } else {
                        theme.bg_app
                    })
                    .border_1()
                    .border_color(theme.border_subtle);
                for cell in row {
                    let text = match cell {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => "NULL".to_string(),
                        other => other.to_string(),
                    };
                    let highlight = text.contains("SCAN")
                        || text.contains("Seq Scan")
                        || text.contains("Index")
                        || text.contains("SEARCH");
                    r_el = r_el.child(
                        div()
                            .flex_1()
                            .text_xs()
                            .font_family("Menlo")
                            .text_color(if highlight {
                                theme.sql_function
                            } else {
                                theme.text_primary
                            })
                            .child(text),
                    );
                }
                rows_col = rows_col.child(r_el);
            }

            div()
                .id("explain-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .child(rows_col)
                .into_any_element()
        } else {
            div()
                .p(px(16.0))
                .text_xs()
                .text_color(theme.text_muted)
                .child("Click 'Explain' in the SQL Editor toolbar to inspect the query execution plan.")
                .into_any_element()
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(body)
    }
}
