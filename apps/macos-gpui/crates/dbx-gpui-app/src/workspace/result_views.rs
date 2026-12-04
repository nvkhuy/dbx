//! V1 query output views beside the data grid (`ContentArea.vue`):
//! - Execution summary (`activeOutputView === 'summary'`): one row per statement with
//!   status, rows and time (`executionSummaryItems`).
//! - Messages (`QueryMessagesView`): server notices / warnings of the result.

use dbx_gpui_grid::DataGridView;
use dbx_gpui_ui::{lucide, with_alpha, DbxTheme};
use gpui::{div, prelude::*, px, rgb, AnyElement, Context, Entity, FontWeight, Rgba};

use super::DbxWorkspace;

const MONO: &str = "JetBrains Mono";

/// `formatQueryDuration`.
pub(super) fn format_query_duration(ms: u64) -> String {
    if ms < 1000 {
        return format!("{ms} ms");
    }
    if ms < 60_000 {
        return format!("{:.1} s", (ms / 100) as f64 / 10.0);
    }
    let total_s = ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    if total_m < 60 {
        return format!("{total_m}m {s}s");
    }
    format!("{}h {}m {s}s", total_m / 60, total_m % 60)
}

/// `toLocaleString()` for a row count (`en-US` grouping).
fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Status pill: `inline-flex h-5 items-center gap-1 rounded-full border px-2 text-[10px]`.
fn status_pill(ok: bool, theme: &DbxTheme) -> gpui::Div {
    let (border, bg, fg, icon, label) = if ok {
        let fg = if theme.is_dark { rgb(0x6ee7b7) } else { rgb(0x047857) };
        (with_alpha(rgb(0x10b981), 0.3), with_alpha(rgb(0x10b981), 0.1), fg, "check", "Success")
    } else {
        let d = theme.v1.destructive;
        (with_alpha(d, 0.4), with_alpha(d, 0.1), d, "x", "Error")
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .h(px(20.0))
        .px(px(8.0))
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(10.0))
        .text_color(fg)
        .child(lucide(icon, 12.0, fg))
        .child(label)
}

/// `grid-cols-[4rem_minmax(14rem,1fr)_7rem_7rem_6rem]` row cells.
fn summary_row(cells: [AnyElement; 5]) -> gpui::Div {
    let [stmt, sql, status, rows, time] = cells;
    div()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(736.0))
        .px(px(12.0))
        .py(px(8.0))
        .text_size(px(12.0))
        .line_height(px(16.0))
        .child(div().w(px(64.0)).flex_shrink_0().child(stmt))
        .child(div().flex_1().min_w(px(224.0)).child(sql))
        .child(div().w(px(112.0)).flex_shrink_0().flex().flex_row().child(status))
        .child(div().w(px(112.0)).flex_shrink_0().flex().justify_end().child(rows))
        .child(div().w(px(96.0)).flex_shrink_0().flex().justify_end().child(time))
}

impl DbxWorkspace {
    pub(super) fn render_execution_summary(&self, grid: &Entity<DataGridView>, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let v1 = theme.v1;
        let g = grid.read(cx);
        let result = g.result();
        let error = g.error_message();
        let loading = g.is_loading();
        let sql = g.source_sql().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "));

        let container = div()
            .id("result-summary")
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_h(px(0.0))
            .overflow_scroll()
            .bg(v1.background);

        if result.is_none() && error.is_none() {
            return container
                .items_center()
                .justify_center()
                .text_size(px(14.0))
                .text_color(v1.muted_foreground)
                .child(if loading { "Executing..." } else { "No summary" })
                .into_any_element();
        }

        let ok = error.is_none();
        let (row_count, ms) = match &result {
            Some(r) if ok => {
                let count = if r.columns.is_empty() { r.affected_rows as u64 } else { r.rows.len() as u64 };
                (count, r.execution_time_ms as u64)
            }
            _ => (0, 0),
        };
        let muted = v1.muted_foreground;
        let header = summary_row([
            div().child("Statement").into_any_element(),
            div().child("SQL").into_any_element(),
            div().child("Status").into_any_element(),
            div().child("Rows").into_any_element(),
            div().child("Time").into_any_element(),
        ])
        .flex_shrink_0()
        .border_b_1()
        .border_color(v1.border)
        .bg(with_alpha(v1.muted, 0.3))
        .font_weight(FontWeight::MEDIUM)
        .text_color(muted);

        let sql_cell = div()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .truncate()
                    .font_family(MONO)
                    .text_size(px(11.0))
                    .text_color(v1.foreground)
                    .child(sql.unwrap_or_else(|| "SQL unavailable".into())),
            )
            .when_some(error.clone(), |el, err| {
                el.child(
                    div()
                        .mt(px(2.0))
                        .truncate()
                        .text_size(px(11.0))
                        .text_color(v1.destructive)
                        .child(err.to_string()),
                )
            });
        let row = summary_row([
            div().font_family(MONO).text_color(muted).child("#1").into_any_element(),
            sql_cell.into_any_element(),
            status_pill(ok, &theme).into_any_element(),
            div().text_color(v1.foreground).child(group_thousands(row_count)).into_any_element(),
            div().text_color(v1.foreground).child(format_query_duration(ms)).into_any_element(),
        ])
        .id("result-summary-row-0")
        .border_b_1()
        .border_color(v1.border)
        .cursor_pointer()
        .hover(move |s| s.bg(with_alpha(v1.muted, 0.35)));

        container
            .child(header)
            .child(div().flex().flex_col().flex_1().border_b_1().border_color(v1.border).child(row))
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(11.0))
                    .text_color(muted)
                    .child("Click a row to preview its SQL; double-click to focus it in the editor."),
            )
            .into_any_element()
    }

    pub(super) fn render_query_messages(&self, grid: &Entity<DataGridView>, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let v1 = theme.v1;
        let messages = grid
            .read(cx)
            .result()
            .map(|r| r.messages.clone())
            .unwrap_or_default();
        let container = div()
            .id("result-messages")
            .flex()
            .flex_col()
            .size_full()
            .overflow_scroll()
            .bg(v1.background);
        if messages.is_empty() {
            return container
                .items_center()
                .justify_center()
                .text_size(px(14.0))
                .text_color(v1.muted_foreground)
                .child("No messages")
                .into_any_element();
        }
        container
            .children(messages.into_iter().enumerate().map(|(i, m)| {
                let sev = m.severity.to_lowercase();
                // `severityBadgeClasses[severityTone(severity)]`.
                let (border, bg, fg): (Rgba, Rgba, Rgba) = if matches!(sev.as_str(), "error" | "fatal" | "panic") {
                    let d = v1.destructive;
                    (with_alpha(d, 0.4), with_alpha(d, 0.1), d)
                } else if sev.contains("warn") {
                    let fg = if theme.is_dark { rgb(0xfcd34d) } else { rgb(0xb45309) };
                    (with_alpha(rgb(0xf59e0b), 0.35), with_alpha(rgb(0xf59e0b), 0.1), fg)
                } else {
                    (v1.border, with_alpha(v1.muted, 0.4), v1.muted_foreground)
                };
                let mono_line = |text: String, color: Rgba| {
                    div()
                        .mt(px(2.0))
                        .font_family(MONO)
                        .text_size(px(11.0))
                        .text_color(color)
                        .child(text)
                };
                div()
                    .id(("result-message", i))
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(v1.border)
                    .text_size(px(12.0))
                    .child(
                        div()
                            .mt(px(1.0))
                            .flex_shrink_0()
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .px(px(8.0))
                            .rounded_full()
                            .border_1()
                            .border_color(border)
                            .bg(bg)
                            .font_family(MONO)
                            .text_size(px(10.0))
                            .line_height(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg)
                            .child(m.severity.to_uppercase()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .font_family(MONO)
                                    .text_size(px(11.0))
                                    .text_color(v1.foreground)
                                    .child(m.message.clone()),
                            )
                            .when_some(m.detail.clone(), |el, d| el.child(mono_line(d, v1.muted_foreground)))
                            .when_some(m.hint.clone(), |el, h| el.child(mono_line(h, v1.muted_foreground)))
                            .when_some(m.code.clone(), |el, c| {
                                el.child(
                                    div()
                                        .mt(px(2.0))
                                        .font_family(MONO)
                                        .text_size(px(10.0))
                                        .text_color(v1.muted_foreground)
                                        .child(format!("Code: {c}")),
                                )
                            }),
                    )
            }))
            .into_any_element()
    }
}
