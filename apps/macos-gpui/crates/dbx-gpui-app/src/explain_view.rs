use std::sync::Arc;

use dbx_gpui_ui::{DbxIcon, DbxTheme, badge, h_flex, icon, toolbar_button, v_flex};
use dbx_types::types::QueryResult;
use gpui::{ClipboardItem, Context, EventEmitter, SharedString, Window, div, prelude::*, px};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExplainMode {
    Canvas,
    Tree,
    Summary,
    Raw,
}

#[derive(Clone, Debug)]
struct PlanNode {
    id: usize,
    depth: usize,
    op: String,
    relation: String,
    detail: String,
    cost: Option<f64>,
    rows: Option<f64>,
    actual_ms: Option<f64>,
    is_full_scan: bool,
}

#[derive(Clone, Debug)]
pub enum ExplainViewEvent {
    RunAnalyze(bool),
    Close,
}

/// v1-parity Query Explain Plan Visualizer (`Canvas`, `Tree`, `Summary`, `Raw`) with EXPLAIN ANALYZE toggle.
pub struct ExplainPlanView {
    theme: DbxTheme,
    mode: ExplainMode,
    analyze: bool,
    explain_sql: SharedString,
    result: Option<Arc<QueryResult>>,
    nodes: Vec<PlanNode>,
    selected_node: Option<usize>,
    error: Option<SharedString>,
    loading: bool,
}

impl EventEmitter<ExplainViewEvent> for ExplainPlanView {}

impl ExplainPlanView {
    pub fn new(theme: DbxTheme) -> Self {
        Self {
            theme,
            mode: ExplainMode::Canvas,
            analyze: false,
            explain_sql: SharedString::default(),
            result: None,
            nodes: Vec::new(),
            selected_node: None,
            error: None,
            loading: false,
        }
    }

    pub fn has_output(&self) -> bool {
        self.result.is_some() || self.error.is_some()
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
        self.nodes = Self::parse_plan_nodes(&result);
        self.selected_node = if self.nodes.is_empty() { None } else { Some(0) };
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

    fn parse_plan_nodes(res: &QueryResult) -> Vec<PlanNode> {
        // Attempt PostgreSQL / MySQL JSON plan parsing first
        if let Some(first_cell) = res.rows.first().and_then(|r| r.first()) {
            let json_val = match first_cell {
                serde_json::Value::String(s) if s.trim_start().starts_with('[') || s.trim_start().starts_with('{') => {
                    serde_json::from_str::<serde_json::Value>(s).ok()
                }
                v @ (serde_json::Value::Array(_) | serde_json::Value::Object(_)) => Some(v.clone()),
                _ => None,
            };
            if let Some(val) = json_val {
                let mut out = Vec::new();
                if let Some(arr) = val.as_array() {
                    for entry in arr {
                        if let Some(plan) = entry.get("Plan") {
                            Self::walk_pg_json(plan, 0, &mut out);
                        }
                    }
                } else if let Some(plan) = val.get("Plan") {
                    Self::walk_pg_json(plan, 0, &mut out);
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }

        // Fallback: SQLite / Generic tabular EXPLAIN rows
        let mut nodes = Vec::new();
        for (i, row) in res.rows.iter().enumerate() {
            let text = row
                .iter()
                .map(|v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("  ");
            let upper = text.to_ascii_uppercase();
            let op = if upper.contains("SCAN") {
                "Table Scan"
            } else if upper.contains("SEARCH") || upper.contains("INDEX") {
                "Index Search"
            } else if upper.contains("SORT") || upper.contains("TEMP B-TREE") {
                "Sort / Temp B-Tree"
            } else if upper.contains("JOIN") {
                "Join"
            } else {
                "Plan Step"
            };
            let leading_spaces = text.chars().take_while(|c| *c == ' ').count();
            nodes.push(PlanNode {
                id: i,
                depth: leading_spaces / 2,
                op: op.to_string(),
                relation: String::new(),
                detail: text,
                cost: None,
                rows: None,
                actual_ms: None,
                is_full_scan: upper.contains("SCAN") && !upper.contains("INDEX"),
            });
        }
        nodes
    }

    fn walk_pg_json(node: &serde_json::Value, depth: usize, out: &mut Vec<PlanNode>) {
        let op = node
            .get("Node Type")
            .and_then(|v| v.as_str())
            .unwrap_or("Plan Node")
            .to_string();
        let relation = node
            .get("Relation Name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cost = node.get("Total Cost").and_then(|v| v.as_f64());
        let rows = node
            .get("Actual Rows")
            .or_else(|| node.get("Plan Rows"))
            .and_then(|v| v.as_f64());
        let actual_ms = node.get("Actual Total Time").and_then(|v| v.as_f64());
        let filter = node
            .get("Filter")
            .or_else(|| node.get("Index Cond"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let is_full_scan = op.contains("Seq Scan");

        out.push(PlanNode {
            id: out.len(),
            depth,
            op,
            relation,
            detail: filter.to_string(),
            cost,
            rows,
            actual_ms,
            is_full_scan,
        });

        if let Some(plans) = node.get("Plans").and_then(|v| v.as_array()) {
            for child in plans {
                Self::walk_pg_json(child, depth + 1, out);
            }
        }
    }
}

impl Render for ExplainPlanView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let copy_text = self.result.as_ref().map(|r| Self::format_plan_text(r));
        let max_cost = self
            .nodes
            .iter()
            .filter_map(|n| n.cost)
            .fold(0.0f64, f64::max)
            .max(1.0);

        let header = h_flex()
            .h(px(34.0))
            .px(px(10.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Activity, 13.0, theme.warning))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child("Execution Plan"),
            )
            .children(
                [
                    (ExplainMode::Canvas, "Canvas"),
                    (ExplainMode::Tree, "Tree"),
                    (ExplainMode::Summary, "Summary"),
                    (ExplainMode::Raw, "Raw"),
                ]
                .into_iter()
                .map(|(m, lbl)| {
                    let active = self.mode == m;
                    div()
                        .id(SharedString::from(format!("exp-mode-{lbl}")))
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
                            cx.notify();
                        }))
                        .child(lbl)
                }),
            )
            .child(
                div()
                    .id("exp-analyze-toggle")
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .bg(if self.analyze {
                        theme.warning_bg
                    } else {
                        theme.bg_elevated
                    })
                    .text_color(if self.analyze {
                        theme.warning
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.analyze = !this.analyze;
                        cx.emit(ExplainViewEvent::RunAnalyze(this.analyze));
                        cx.notify();
                    }))
                    .child(if self.analyze {
                        "ANALYZE: ON"
                    } else {
                        "ANALYZE: OFF"
                    }),
            )
            .when_some(self.result.as_ref(), |el, res| {
                el.child(badge(
                    format!("{} node(s) • {} ms", self.nodes.len(), res.execution_time_ms),
                    &theme,
                ))
            })
            .child(div().flex_1())
            .when_some(copy_text, |el, text| {
                el.child(
                    toolbar_button("explain-copy", "Copy Plan", &theme).on_click(cx.listener(
                        move |_, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        },
                    )),
                )
            })
            .child(
                toolbar_button("explain-close", "×", &theme)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ExplainViewEvent::Close))),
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
            match self.mode {
                ExplainMode::Canvas => {
                    let mut flow = v_flex().p(px(12.0)).gap(px(8.0));
                    for (idx, node) in self.nodes.iter().enumerate() {
                        let selected = self.selected_node == Some(idx);
                        let heat_ratio = node
                            .cost
                            .map(|c| (c / max_cost).clamp(0.05, 1.0) as f32)
                            .unwrap_or(0.2);
                        let heat_color = if node.is_full_scan || heat_ratio > 0.7 {
                            theme.danger
                        } else if heat_ratio > 0.35 {
                            theme.warning
                        } else {
                            theme.success
                        };
                        flow = flow.child(
                            v_flex()
                                .id(("exp-node", idx))
                                .ml(px((node.depth as f32 * 24.0).min(180.0)))
                                .p(px(10.0))
                                .gap(px(5.0))
                                .rounded(theme.r_md())
                                .bg(if selected {
                                    theme.bg_selected
                                } else {
                                    theme.bg_elevated
                                })
                                .border_1()
                                .border_color(if selected {
                                    theme.border_focus
                                } else {
                                    theme.border_subtle
                                })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.selected_node = Some(idx);
                                    cx.notify();
                                }))
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            h_flex()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(theme.text_primary)
                                                        .child(node.op.clone()),
                                                )
                                                .when(!node.relation.is_empty(), |d| {
                                                    d.child(badge(node.relation.clone(), &theme))
                                                })
                                                .when(node.is_full_scan, |d| {
                                                    d.child(badge("FULL SCAN", &theme))
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .gap(px(6.0))
                                                .when_some(node.cost, |d, c| {
                                                    d.child(badge(format!("cost {c:.1}"), &theme))
                                                })
                                                .when_some(node.rows, |d, r| {
                                                    d.child(badge(format!("rows {r:.0}"), &theme))
                                                })
                                                .when_some(node.actual_ms, |d, ms| {
                                                    d.child(badge(format!("{ms:.2}ms"), &theme))
                                                }),
                                        ),
                                )
                                .when(!node.detail.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .font_family("Menlo")
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .child(node.detail.clone()),
                                    )
                                })
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.0))
                                        .rounded(px(2.0))
                                        .bg(theme.bg_surface)
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(heat_ratio))
                                                .rounded(px(2.0))
                                                .bg(heat_color),
                                        ),
                                ),
                        );
                    }

                    let inspector = self.selected_node.and_then(|i| self.nodes.get(i)).map(|n| {
                        v_flex()
                            .w(px(240.0))
                            .p(px(12.0))
                            .gap(px(8.0))
                            .bg(theme.bg_sidebar)
                            .border_l_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.text_muted)
                                    .child("NODE INSPECTOR"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(n.op.clone()),
                            )
                            .when(!n.relation.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(format!("Target: {}", n.relation)),
                                )
                            })
                            .child(
                                div()
                                    .p(px(8.0))
                                    .rounded(theme.r_sm())
                                    .bg(theme.bg_editor)
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(if n.detail.is_empty() {
                                        "No additional filter / predicate.".to_string()
                                    } else {
                                        n.detail.clone()
                                    }),
                            )
                    });

                    h_flex()
                        .flex_1()
                        .min_h(px(0.0))
                        .items_stretch()
                        .child(
                            div()
                                .id("explain-canvas-scroll")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_y_scroll()
                                .child(flow),
                        )
                        .when_some(inspector, |el, insp| el.child(insp))
                        .into_any_element()
                }
                ExplainMode::Tree => {
                    let mut tree = v_flex().p(px(12.0)).gap(px(3.0)).font_family("Menlo");
                    for n in &self.nodes {
                        let indent = "  ".repeat(n.depth);
                        let line = format!(
                            "{indent}├─ {} {} {}",
                            n.op,
                            if n.relation.is_empty() {
                                String::new()
                            } else {
                                format!("on {}", n.relation)
                            },
                            n.detail
                        );
                        tree = tree.child(
                            div()
                                .text_xs()
                                .text_color(if n.is_full_scan {
                                    theme.warning
                                } else {
                                    theme.text_primary
                                })
                                .child(line),
                        );
                    }
                    div()
                        .id("explain-tree-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .child(tree)
                        .into_any_element()
                }
                ExplainMode::Summary => {
                    let full_scans = self.nodes.iter().filter(|n| n.is_full_scan).count();
                    let total_cost = self
                        .nodes
                        .first()
                        .and_then(|n| n.cost)
                        .map(|c| format!("{c:.2}"))
                        .unwrap_or_else(|| "N/A".to_string());
                    v_flex()
                        .p(px(16.0))
                        .gap(px(10.0))
                        .child(
                            h_flex()
                                .gap(px(10.0))
                                .child(badge(format!("Nodes: {}", self.nodes.len()), &theme))
                                .child(badge(format!("Total Cost: {total_cost}"), &theme))
                                .child(badge(
                                    format!("Execution Time: {} ms", res.execution_time_ms),
                                    &theme,
                                ))
                                .child(badge(format!("Full Table Scans: {full_scans}"), &theme)),
                        )
                        .child(
                            div()
                                .p(px(10.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_editor)
                                .font_family("Menlo")
                                .text_xs()
                                .text_color(theme.sql_comment)
                                .child(self.explain_sql.clone()),
                        )
                        .into_any_element()
                }
                ExplainMode::Raw => {
                    let raw = Self::format_plan_text(res);
                    div()
                        .id("explain-raw-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .p(px(12.0))
                        .bg(theme.bg_editor)
                        .font_family("Menlo")
                        .text_xs()
                        .text_color(theme.text_primary)
                        .child(raw)
                        .into_any_element()
                }
            }
        } else {
            div()
                .p(px(16.0))
                .text_xs()
                .text_color(theme.text_muted)
                .child("Press ⌘E or click 'Explain' in the SQL Editor toolbar to inspect the execution plan.")
                .into_any_element()
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(body)
    }
}
