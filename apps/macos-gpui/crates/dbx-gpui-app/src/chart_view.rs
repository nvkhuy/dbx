use std::sync::Arc;

use dbx_gpui_ui::{DbxIcon, DbxTheme, badge, h_flex, icon, v_flex};
use dbx_types::types::QueryResult;
use gpui::{Bounds, Context, PathBuilder, Pixels, Window, canvas, div, point, prelude::*, px, rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChartKind {
    Bar,
    HorizontalBar,
    Line,
}

/// Native GPU Query Results Chart Visualizer directly over zero-copy `Arc<QueryResult>`.
pub struct QueryChartView {
    theme: DbxTheme,
    result: Option<Arc<QueryResult>>,
    kind: ChartKind,
    label_col: usize,
    value_col: usize,
}

impl QueryChartView {
    pub fn new(theme: DbxTheme) -> Self {
        Self {
            theme,
            result: None,
            kind: ChartKind::Bar,
            label_col: 0,
            value_col: 1,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_result(&mut self, result: Option<Arc<QueryResult>>, cx: &mut Context<Self>) {
        if let Some(res) = &result {
            // Auto-detect best X (label) and Y (numeric) columns
            self.label_col = 0;
            self.value_col = res
                .columns
                .iter()
                .enumerate()
                .skip(1)
                .find(|(idx, _)| {
                    res.rows
                        .first()
                        .and_then(|r| r.get(*idx))
                        .and_then(json_to_f64)
                        .is_some()
                })
                .map(|(idx, _)| idx)
                .unwrap_or(0);
        }
        self.result = result;
        cx.notify();
    }
}

fn json_to_f64(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

impl Render for QueryChartView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let Some(res) = self.result.clone() else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.bg_surface)
                .text_xs()
                .text_color(theme.text_muted)
                .child("Run a SQL query to visualize numeric columns as Bar or Line charts.")
                .into_any_element();
        };

        let points: Vec<(String, f64)> = res
            .rows
            .iter()
            .take(40)
            .filter_map(|row| {
                let lbl = row
                    .get(self.label_col)
                    .map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => "NULL".to_string(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                let val = row.get(self.value_col).and_then(json_to_f64)?;
                Some((lbl, val))
            })
            .collect();

        let max_val = points
            .iter()
            .map(|(_, v)| *v)
            .fold(0.0f64, f64::max)
            .max(1.0);
        let min_val = points
            .iter()
            .map(|(_, v)| *v)
            .fold(f64::INFINITY, f64::min);
        let sum_val: f64 = points.iter().map(|(_, v)| *v).sum();
        let avg_val = if points.is_empty() {
            0.0
        } else {
            sum_val / points.len() as f64
        };

        // Column selector pills
        let mut x_pills = h_flex().gap(px(4.0));
        let mut y_pills = h_flex().gap(px(4.0));
        for (idx, col) in res.columns.iter().take(8).enumerate() {
            let is_x = idx == self.label_col;
            let is_y = idx == self.value_col;
            x_pills = x_pills.child(
                div()
                    .id(("chart-x", idx))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if is_x { theme.accent } else { theme.bg_elevated })
                    .text_xs()
                    .text_color(if is_x { rgb(0xffffff) } else { theme.text_secondary })
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.label_col = idx;
                        cx.notify();
                    }))
                    .child(col.clone()),
            );
            y_pills = y_pills.child(
                div()
                    .id(("chart-y", idx))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if is_y { theme.success } else { theme.bg_elevated })
                    .text_xs()
                    .text_color(if is_y { rgb(0x111111) } else { theme.text_secondary })
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.value_col = idx;
                        cx.notify();
                    }))
                    .child(col.clone()),
            );
        }

        let kinds = [
            (ChartKind::Bar, "Bar"),
            (ChartKind::HorizontalBar, "H-Bar"),
            (ChartKind::Line, "Line"),
        ];
        let mut kind_pills = h_flex().gap(px(4.0));
        for (idx, (k, lbl)) in kinds.into_iter().enumerate() {
            let sel = self.kind == k;
            kind_pills = kind_pills.child(
                div()
                    .id(("chart-kind", idx))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if sel { theme.bg_selected } else { theme.bg_elevated })
                    .text_xs()
                    .text_color(theme.text_primary)
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.kind = k;
                        cx.notify();
                    }))
                    .child(lbl),
            );
        }

        let chart_body: gpui::AnyElement = if points.is_empty() {
            div()
                .p(px(20.0))
                .text_xs()
                .text_color(theme.text_muted)
                .child("Selected Y column has no numeric values. Pick a numeric column for Y above.")
                .into_any_element()
        } else {
            match self.kind {
                ChartKind::Bar => {
                    let mut bars = h_flex()
                        .flex_1()
                        .w_full()
                        .h_full()
                        .items_end()
                        .gap(px(6.0))
                        .p(px(16.0));
                    for (lbl, val) in &points {
                        let frac = (*val / max_val).clamp(0.02, 1.0) as f32;
                        let h_px = (frac * 180.0).max(4.0);
                        let short_lbl: String = lbl.chars().take(10).collect();
                        bars = bars.child(
                            v_flex()
                                .flex_1()
                                .min_w(px(22.0))
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(format!("{val:.0}")),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .max_w(px(38.0))
                                        .h(px(h_px))
                                        .rounded_t(px(4.0))
                                        .bg(theme.accent),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .overflow_hidden()
                                        .child(short_lbl),
                                ),
                        );
                    }
                    bars.into_any_element()
                }
                ChartKind::HorizontalBar => {
                    let mut rows = v_flex().gap(px(6.0)).p(px(14.0));
                    for (lbl, val) in points.iter().take(25) {
                        let frac = (*val / max_val).clamp(0.02, 1.0) as f32;
                        rows = rows.child(
                            h_flex()
                                .gap(px(10.0))
                                .items_center()
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .overflow_hidden()
                                        .child(lbl.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .h(px(16.0))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_elevated)
                                        .child(
                                            div()
                                                .h_full()
                                                .w(px(frac * 460.0))
                                                .rounded(px(4.0))
                                                .bg(theme.accent),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(72.0))
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(format!("{val:.1}")),
                                ),
                        );
                    }
                    div()
                        .id("hbar-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .child(rows)
                        .into_any_element()
                }
                ChartKind::Line => {
                    let line_pts: Vec<f64> = points.iter().map(|(_, v)| *v).collect();
                    let line_color = theme.accent;
                    let grid_color = theme.border;
                    canvas(
                        move |_b, _w, _cx| {},
                        move |bounds: Bounds<Pixels>, _, window, _cx| {
                            let ox = f32::from(bounds.origin.x) + 24.0;
                            let oy = f32::from(bounds.origin.y) + 18.0;
                            let w = (f32::from(bounds.size.width) - 48.0).max(40.0);
                            let h = (f32::from(bounds.size.height) - 36.0).max(40.0);

                            // Horizontal baseline
                            let mut axis = PathBuilder::stroke(px(1.0));
                            axis.move_to(point(px(ox), px(oy + h)));
                            axis.line_to(point(px(ox + w), px(oy + h)));
                            if let Ok(p) = axis.build() {
                                window.paint_path(p, grid_color);
                            }

                            if line_pts.len() >= 2 {
                                let mut pb = PathBuilder::stroke(px(2.2));
                                for (i, val) in line_pts.iter().enumerate() {
                                    let x = ox + (i as f32 / (line_pts.len() - 1) as f32) * w;
                                    let y = oy + h - ((*val / max_val).clamp(0.0, 1.0) as f32) * h;
                                    if i == 0 {
                                        pb.move_to(point(px(x), px(y)));
                                    } else {
                                        pb.line_to(point(px(x), px(y)));
                                    }
                                }
                                if let Ok(p) = pb.build() {
                                    window.paint_path(p, line_color);
                                }
                            }
                        },
                    )
                    .flex_1()
                    .w_full()
                    .h_full()
                    .into_any_element()
                }
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(
                h_flex()
                    .px(px(10.0))
                    .py(px(6.0))
                    .gap(px(10.0))
                    .bg(theme.bg_header)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(icon(DbxIcon::BarChart, 13.0, theme.accent))
                    .child(kind_pills)
                    .child(div().text_xs().text_color(theme.text_muted).child("X:"))
                    .child(x_pills)
                    .child(div().text_xs().text_color(theme.text_muted).child("Y:"))
                    .child(y_pills)
                    .child(div().flex_1())
                    .when(!points.is_empty(), |el| {
                        el.child(badge(
                            format!("min {min_val:.0} • avg {avg_val:.1} • max {max_val:.0}"),
                            &theme,
                        ))
                    }),
            )
            .child(v_flex().flex_1().min_h(px(0.0)).w_full().child(chart_body))
            .into_any_element()
    }
}
