use std::sync::Arc;

use dbx_gpui_ui::{DbxIcon, DbxTheme, badge, h_flex, icon, toolbar_button, v_flex};
use dbx_types::types::QueryResult;
use gpui::{
    Bounds, ClipboardItem, Context, PathBuilder, Pixels, SharedString, Window, canvas, div, point,
    prelude::*, px, rgb,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChartKind {
    Bar,
    HorizontalBar,
    Line,
    Pie,
}

const SERIES_COLORS: &[u32] = &[
    0x3b82f6, 0x10b981, 0xf59e0b, 0xef4444, 0x8b5cf6, 0x06b6d4, 0xec4899, 0x84cc16,
];

/// Native GPU Query Results Chart Visualizer supporting Bar, Horizontal Bar, Line, and Pie charts
/// plus SVG/CSV export directly over zero-copy `Arc<QueryResult>`.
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

    fn export_svg(points: &[(String, f64)], kind: ChartKind) -> String {
        let w = 640.0;
        let h = 320.0;
        let max_v = points.iter().map(|(_, v)| *v).fold(0.0f64, f64::max).max(1.0);
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n"
        );
        match kind {
            ChartKind::Pie => {
                let sum: f64 = points.iter().map(|(_, v)| v.max(0.0)).sum::<f64>().max(1.0);
                let cx = 180.0;
                let cy = 160.0;
                let r = 110.0;
                let mut angle = -std::f64::consts::FRAC_PI_2;
                for (i, (_, v)) in points.iter().take(16).enumerate() {
                    let sweep = (v.max(0.0) / sum) * std::f64::consts::TAU;
                    let x1 = cx + r * angle.cos();
                    let y1 = cy + r * angle.sin();
                    angle += sweep;
                    let x2 = cx + r * angle.cos();
                    let y2 = cy + r * angle.sin();
                    let large = if sweep > std::f64::consts::PI { 1 } else { 0 };
                    let color = SERIES_COLORS[i % SERIES_COLORS.len()];
                    svg.push_str(&format!(
                        "  <path d=\"M {cx:.1} {cy:.1} L {x1:.1} {y1:.1} A {r} {r} 0 {large} 1 {x2:.1} {y2:.1} Z\" fill=\"#{color:06x}\" />\n"
                    ));
                }
            }
            _ => {
                let bar_w = ((w - 40.0) / points.len().max(1) as f64).max(4.0);
                for (i, (_, v)) in points.iter().enumerate() {
                    let bh = (v.max(0.0) / max_v) * (h - 60.0);
                    let x = 20.0 + i as f64 * bar_w;
                    let y = h - 30.0 - bh;
                    let color = SERIES_COLORS[i % SERIES_COLORS.len()];
                    svg.push_str(&format!(
                        "  <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{:.1}\" height=\"{bh:.1}\" fill=\"#{color:06x}\" />\n",
                        (bar_w - 2.0).max(2.0)
                    ));
                }
            }
        }
        svg.push_str("</svg>");
        svg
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
                .child("Run a SQL query to visualize numeric columns as Bar, Line, or Pie charts.")
                .into_any_element();
        };

        let points: Vec<(String, f64)> = res
            .rows
            .iter()
            .take(200)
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

        let svg_points = points.clone();
        let chart_kind = self.kind;
        let csv_points = points.clone();

        let toolbar = h_flex()
            .h(px(34.0))
            .px(px(10.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Activity, 13.0, theme.accent))
            .children(
                [
                    (ChartKind::Bar, "Bar"),
                    (ChartKind::HorizontalBar, "H-Bar"),
                    (ChartKind::Line, "Line"),
                    (ChartKind::Pie, "Pie"),
                ]
                .into_iter()
                .map(|(k, lbl)| {
                    let active = self.kind == k;
                    div()
                        .id(SharedString::from(format!("chart-kind-{lbl}")))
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
                            this.kind = k;
                            cx.notify();
                        }))
                        .child(lbl)
                }),
            )
            .child(div().flex_1())
            .child(badge(format!("{} pts", points.len()), &theme))
            .when(!points.is_empty(), |el| {
                el.child(badge(
                    format!("min {min_val:.1} • avg {avg_val:.1} • max {max_val:.1}"),
                    &theme,
                ))
            })
            .child(
                toolbar_button("chart-export-svg", "Copy SVG", &theme).on_click(cx.listener(
                    move |_, _, _, cx| {
                        let svg = Self::export_svg(&svg_points, chart_kind);
                        cx.write_to_clipboard(ClipboardItem::new_string(svg));
                    },
                )),
            )
            .child(
                toolbar_button("chart-export-csv", "Copy CSV", &theme).on_click(cx.listener(
                    move |_, _, _, cx| {
                        let mut csv = String::from("label,value\n");
                        for (l, v) in &csv_points {
                            csv.push_str(&format!("\"{}\",{v}\n", l.replace('"', "\"\"")));
                        }
                        cx.write_to_clipboard(ClipboardItem::new_string(csv));
                    },
                )),
            );

        // Column selector bar (supports all columns, scrollable)
        let mut col_bar = h_flex()
            .px(px(10.0))
            .py(px(5.0))
            .gap(px(6.0))
            .flex_wrap()
            .bg(theme.bg_elevated)
            .border_b_1()
            .border_color(theme.border_subtle)
            .child(div().text_xs().text_color(theme.text_muted).child("X:"));

        for (i, col) in res.columns.iter().enumerate() {
            let active = self.label_col == i;
            col_bar = col_bar.child(
                div()
                    .id(("chart-x-col", i))
                    .px(px(6.0))
                    .py(px(2.0))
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
                        this.label_col = i;
                        cx.notify();
                    }))
                    .child(col.clone()),
            );
        }

        col_bar = col_bar.child(div().pl(px(8.0)).text_xs().text_color(theme.text_muted).child("Y:"));
        for (i, col) in res.columns.iter().enumerate() {
            let active = self.value_col == i;
            col_bar = col_bar.child(
                div()
                    .id(("chart-y-col", i))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .cursor_pointer()
                    .bg(if active {
                        theme.accent
                    } else {
                        theme.bg_surface
                    })
                    .text_color(if active {
                        rgb(0xffffff)
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.value_col = i;
                        cx.notify();
                    }))
                    .child(col.clone()),
            );
        }

        let plot_body: gpui::AnyElement = if points.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Selected Y column has no numeric values.")
                .into_any_element()
        } else {
            match self.kind {
                ChartKind::Bar => {
                    let mut bars = h_flex()
                        .flex_1()
                        .p(px(16.0))
                        .gap(px(4.0))
                        .items_end()
                        .overflow_hidden();
                    for (idx, (lbl, val)) in points.iter().take(60).enumerate() {
                        let ratio = ((*val).max(0.0) / max_val).clamp(0.03, 1.0) as f32;
                        let color = rgb(SERIES_COLORS[idx % SERIES_COLORS.len()]);
                        bars = bars.child(
                            v_flex()
                                .flex_1()
                                .h_full()
                                .justify_end()
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .w_full()
                                        .max_w(px(36.0))
                                        .h(gpui::relative(ratio * 0.85))
                                        .rounded_t(px(3.0))
                                        .bg(color),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .truncate()
                                        .child(lbl.chars().take(8).collect::<String>()),
                                ),
                        );
                    }
                    bars.into_any_element()
                }
                ChartKind::HorizontalBar => {
                    let mut list = v_flex().p(px(14.0)).gap(px(6.0));
                    for (idx, (lbl, val)) in points.iter().take(60).enumerate() {
                        let ratio = ((*val).max(0.0) / max_val).clamp(0.02, 1.0) as f32;
                        let color = rgb(SERIES_COLORS[idx % SERIES_COLORS.len()]);
                        list = list.child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .w(px(130.0))
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .truncate()
                                        .child(lbl.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .h(px(14.0))
                                        .rounded(px(3.0))
                                        .bg(theme.bg_elevated)
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(ratio))
                                                .rounded(px(3.0))
                                                .bg(color),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(70.0))
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(format!("{val:.1}")),
                                ),
                        );
                    }
                    div()
                        .id("chart-hbar-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .child(list)
                        .into_any_element()
                }
                ChartKind::Line => {
                    let pts_for_canvas = points.clone();
                    let stroke_color = theme.accent;
                    let grid_color = theme.border_subtle;
                    canvas(
                        move |_bounds, _window, _cx| (),
                        move |bounds: Bounds<Pixels>, _, window, _| {
                            if pts_for_canvas.len() < 2 {
                                return;
                            }
                            let left = f32::from(bounds.origin.x) + 20.0;
                            let top = f32::from(bounds.origin.y) + 20.0;
                            let width = (f32::from(bounds.size.width) - 40.0).max(10.0);
                            let height = (f32::from(bounds.size.height) - 40.0).max(10.0);

                            // Horizontal guide lines
                            for step in 0..=4 {
                                let y = top + height * (step as f32 / 4.0);
                                let mut pb = PathBuilder::stroke(px(1.0));
                                pb.move_to(point(px(left), px(y)));
                                pb.line_to(point(px(left + width), px(y)));
                                if let Ok(path) = pb.build() {
                                    window.paint_path(path, grid_color);
                                }
                            }

                            let mut pb = PathBuilder::stroke(px(2.5));
                            let denom = (pts_for_canvas.len() - 1).max(1) as f32;
                            for (i, (_, v)) in pts_for_canvas.iter().enumerate() {
                                let x = left + (i as f32 / denom) * width;
                                let ratio = ((*v).max(0.0) / max_val).clamp(0.0, 1.0) as f32;
                                let y = top + height * (1.0 - ratio);
                                if i == 0 {
                                    pb.move_to(point(px(x), px(y)));
                                } else {
                                    pb.line_to(point(px(x), px(y)));
                                }
                            }
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, stroke_color);
                            }
                        },
                    )
                    .flex_1()
                    .w_full()
                    .into_any_element()
                }
                ChartKind::Pie => {
                    let slices: Vec<(String, f64)> = points.iter().take(12).cloned().collect();
                    let total: f64 = slices.iter().map(|(_, v)| v.max(0.0)).sum::<f64>().max(1.0);
                    let slices_canvas = slices.clone();

                    let pie_canvas = canvas(
                        move |_bounds, _window, _cx| (),
                        move |bounds: Bounds<Pixels>, _, window, _| {
                            let cx_pt = f32::from(bounds.origin.x)
                                + f32::from(bounds.size.width) * 0.5;
                            let cy_pt = f32::from(bounds.origin.y)
                                + f32::from(bounds.size.height) * 0.5;
                            let r = (f32::from(bounds.size.width)
                                .min(f32::from(bounds.size.height))
                                * 0.42)
                                .max(24.0);
                            let mut start_angle = -std::f32::consts::FRAC_PI_2;
                            for (i, (_, v)) in slices_canvas.iter().enumerate() {
                                let sweep = ((v.max(0.0) / total) as f32) * std::f32::consts::TAU;
                                if sweep <= 0.001 {
                                    continue;
                                }
                                let steps = ((sweep * 24.0).ceil() as usize).clamp(4, 48);
                                let mut pb = PathBuilder::fill();
                                pb.move_to(point(px(cx_pt), px(cy_pt)));
                                for s in 0..=steps {
                                    let a = start_angle + sweep * (s as f32 / steps as f32);
                                    pb.line_to(point(px(cx_pt + r * a.cos()), px(cy_pt + r * a.sin())));
                                }
                                pb.close();
                                if let Ok(path) = pb.build() {
                                    window.paint_path(
                                        path,
                                        rgb(SERIES_COLORS[i % SERIES_COLORS.len()]),
                                    );
                                }
                                start_angle += sweep;
                            }
                        },
                    )
                    .flex_1()
                    .h_full();

                    let mut legend = v_flex()
                        .id("chart-pie-legend")
                        .w(px(230.0))
                        .p(px(12.0))
                        .gap(px(5.0))
                        .overflow_y_scroll()
                        .border_l_1()
                        .border_color(theme.border_subtle);
                    for (i, (lbl, v)) in slices.iter().enumerate() {
                        let pct = (v.max(0.0) / total) * 100.0;
                        legend = legend.child(
                            h_flex()
                                .gap(px(6.0))
                                .items_center()
                                .child(
                                    div()
                                        .w(px(10.0))
                                        .h(px(10.0))
                                        .rounded(px(2.0))
                                        .bg(rgb(SERIES_COLORS[i % SERIES_COLORS.len()])),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .child(lbl.clone()),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_muted)
                                        .child(format!("{pct:.1}%")),
                                ),
                        );
                    }

                    h_flex()
                        .flex_1()
                        .min_h(px(0.0))
                        .items_stretch()
                        .child(pie_canvas)
                        .child(legend)
                        .into_any_element()
                }
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(toolbar)
            .child(col_bar)
            .child(plot_body)
            .into_any_element()
    }
}
