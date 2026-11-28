use std::collections::HashMap;

use dbx_gpui_ui::{DbxIcon, DbxTheme, badge, h_flex, icon, primary_button, toolbar_button, v_flex};
use dbx_types::types::{ColumnInfo, ForeignKeyInfo};
use gpui::{
    Bounds, Context, MouseButton, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, SharedString,
    Window, canvas, div, point, prelude::*, px,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{DbxCoreGlobal, load_table_columns};

#[derive(Clone, Debug)]
struct ErTableNode {
    name: String,
    columns: Vec<ColumnInfo>,
    foreign_keys: Vec<ForeignKeyInfo>,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Debug)]
struct ErEdge {
    from_table: String,
    to_table: String,
    label: String,
}

/// Native GPUI Visual ER Diagram Canvas with GPU-rendered relationship paths, pan & zoom.
pub struct ErDiagramView {
    theme: DbxTheme,
    connection_id: String,
    database: String,
    schema: String,
    table_names: Vec<String>,

    nodes: Vec<ErTableNode>,
    edges: Vec<ErEdge>,
    pan_x: f32,
    pan_y: f32,
    zoom: f32,
    panning: Option<(f32, f32, f32, f32)>,

    loading: bool,
    status: SharedString,
}

impl ErDiagramView {
    pub fn new(
        theme: DbxTheme,
        connection_id: String,
        database: String,
        schema: String,
        table_names: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            theme,
            connection_id,
            database,
            schema,
            table_names,
            nodes: Vec::new(),
            edges: Vec::new(),
            pan_x: 32.0,
            pan_y: 32.0,
            zoom: 1.0,
            panning: None,
            loading: false,
            status: SharedString::from("Introspecting tables & foreign keys..."),
        };
        view.reload(cx);
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.table_names.is_empty() {
            self.status = SharedString::from("No tables available in active schema");
            cx.notify();
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let db = self.database.clone();
        let schema = self.schema.clone();
        let tables: Vec<String> = self.table_names.iter().take(24).cloned().collect();

        self.loading = true;
        self.status = SharedString::from(format!("Building ER Diagram for {} tables...", tables.len()));
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let mut nodes = Vec::new();
            let mut edges = Vec::new();
            let cols_per_row = 3usize;
            let card_w = 240.0f32;
            let gap_x = 76.0f32;
            let gap_y = 56.0f32;

            for (idx, tbl) in tables.iter().enumerate() {
                let cols = load_table_columns(&state, &conn_id, &db, &schema, tbl)
                    .await
                    .unwrap_or_default();
                let fks = dbx_core::schema::list_foreign_keys_core(
                    &state, &conn_id, &db, &schema, tbl,
                )
                .await
                .unwrap_or_default();

                let visible_cols = cols.len().min(10);
                let card_h = 34.0 + (visible_cols.max(1) as f32) * 22.0 + 12.0;
                let col_idx = idx % cols_per_row;
                let row_idx = idx / cols_per_row;
                let x = col_idx as f32 * (card_w + gap_x);
                let y = row_idx as f32 * (260.0 + gap_y);

                for fk in &fks {
                    edges.push(ErEdge {
                        from_table: tbl.clone(),
                        to_table: fk.ref_table.clone(),
                        label: format!("{} → {}", fk.column, fk.ref_column),
                    });
                }

                // Also infer implicit *_id links when DB has no declared FK constraints (e.g. demo SQLite)
                if fks.is_empty() {
                    for c in &cols {
                        if let Some(stem) = c.name.strip_suffix("_id") {
                            let plural = format!("{stem}s");
                            if let Some(target) = tables.iter().find(|t| {
                                t.eq_ignore_ascii_case(stem) || t.eq_ignore_ascii_case(&plural)
                            }) {
                                if target != tbl {
                                    edges.push(ErEdge {
                                        from_table: tbl.clone(),
                                        to_table: target.clone(),
                                        label: format!("{} → id (inferred)", c.name),
                                    });
                                }
                            }
                        }
                    }
                }

                nodes.push(ErTableNode {
                    name: tbl.clone(),
                    columns: cols,
                    foreign_keys: fks,
                    x,
                    y,
                    width: card_w,
                    height: card_h,
                });
            }
            (nodes, edges)
        });

        cx.spawn(async move |this, cx| {
            if let Ok((nodes, edges)) = task.await {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!(
                        "{} entities • {} relationship(s) • Drag canvas to pan",
                        nodes.len(),
                        edges.len()
                    ));
                    v.nodes = nodes;
                    v.edges = edges;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn on_mouse_move(
        &mut self,
        ev: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((sx, sy, ox, oy)) = self.panning {
            self.pan_x = ox + (f32::from(ev.position.x) - sx);
            self.pan_y = oy + (f32::from(ev.position.y) - sy);
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _ev: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.panning.is_some() {
            self.panning = None;
            cx.notify();
        }
    }
}

impl Render for ErDiagramView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let zoom = self.zoom;
        let pan_x = self.pan_x;
        let pan_y = self.pan_y;

        // Precompute node anchor coordinates for GPUI canvas edge painter
        let mut node_map: HashMap<String, (f32, f32, f32, f32)> = HashMap::new();
        for n in &self.nodes {
            node_map.insert(
                n.name.clone(),
                (
                    pan_x + n.x * zoom,
                    pan_y + n.y * zoom,
                    n.width * zoom,
                    n.height * zoom,
                ),
            );
        }

        let edge_segments: Vec<((f32, f32), (f32, f32))> = self
            .edges
            .iter()
            .filter_map(|e| {
                let &(fx, fy, fw, fh) = node_map.get(&e.from_table)?;
                let &(tx, ty, tw, th) = node_map.get(&e.to_table)?;
                let start = if fx + fw < tx {
                    (fx + fw, fy + fh * 0.45)
                } else {
                    (fx, fy + fh * 0.45)
                };
                let end = if fx + fw < tx {
                    (tx, ty + th * 0.45)
                } else {
                    (tx + tw, ty + th * 0.45)
                };
                Some((start, end))
            })
            .collect();

        let edge_color = theme.accent;

        let edge_canvas = canvas(
            move |_bounds, _window, _cx| {},
            move |bounds: Bounds<Pixels>, _, window, _cx| {
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                for &((x1, y1), (x2, y2)) in &edge_segments {
                    let mut pb = PathBuilder::stroke(px(1.8));
                    let mid_x = (x1 + x2) * 0.5;
                    pb.move_to(point(px(ox + x1), px(oy + y1)));
                    pb.curve_to(
                        point(px(ox + x2), px(oy + y2)),
                        point(px(ox + mid_x), px(oy + y1)),
                    );
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, edge_color);
                    }
                }
            },
        )
        .absolute()
        .inset_0();

        let mut cards_layer = div().absolute().inset_0();
        for node in &self.nodes {
            let nx = pan_x + node.x * zoom;
            let ny = pan_y + node.y * zoom;
            let nw = node.width * zoom;
            let fk_cols: Vec<&str> = node
                .foreign_keys
                .iter()
                .map(|f| f.column.as_str())
                .collect();

            let mut col_rows = v_flex().p(px(6.0)).gap(px(2.0));
            for col in node.columns.iter().take(10) {
                let is_fk = fk_cols.iter().any(|f| f.eq_ignore_ascii_case(&col.name))
                    || col.name.ends_with("_id");
                col_rows = col_rows.child(
                    h_flex()
                        .justify_between()
                        .gap(px(6.0))
                        .px(px(4.0))
                        .py(px(1.5))
                        .child(
                            h_flex()
                                .gap(px(4.0))
                                .child(if col.is_primary_key {
                                    icon(DbxIcon::Key, 10.0, theme.warning).into_any_element()
                                } else if is_fk {
                                    div()
                                        .text_xs()
                                        .text_color(theme.accent)
                                        .child("FK")
                                        .into_any_element()
                                } else {
                                    div()
                                        .w(px(10.0))
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child("•")
                                        .into_any_element()
                                })
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(col.name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(col.data_type.clone()),
                        ),
                );
            }

            cards_layer = cards_layer.child(
                v_flex()
                    .absolute()
                    .left(px(nx))
                    .top(px(ny))
                    .w(px(nw))
                    .rounded(px(7.0))
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(6.0))
                            .bg(theme.bg_header)
                            .border_b_1()
                            .border_color(theme.border)
                            .child(icon(DbxIcon::Table, 12.0, theme.info))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.text_primary)
                                    .child(node.name.clone()),
                            )
                            .child(badge(format!("{}", node.columns.len()), &theme)),
                    )
                    .child(col_rows),
            );
        }

        v_flex()
            .size_full()
            .bg(theme.bg_app)
            .child(
                h_flex()
                    .px(px(12.0))
                    .py(px(7.0))
                    .gap(px(8.0))
                    .bg(theme.bg_header)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(icon(DbxIcon::Network, 14.0, theme.accent))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child(format!("ER Diagram • {}", self.database)),
                    )
                    .child(badge(format!("{}%", (self.zoom * 100.0).round() as i32), &theme))
                    .child(toolbar_button("er-zoom-out", "−", &theme).on_click(cx.listener(
                        |this, _ev, _window, cx| {
                            this.zoom = (this.zoom - 0.1).clamp(0.5, 1.8);
                            cx.notify();
                        },
                    )))
                    .child(toolbar_button("er-zoom-in", "+", &theme).on_click(cx.listener(
                        |this, _ev, _window, cx| {
                            this.zoom = (this.zoom + 0.1).clamp(0.5, 1.8);
                            cx.notify();
                        },
                    )))
                    .child(toolbar_button("er-reset", "Reset View", &theme).on_click(
                        cx.listener(|this, _ev, _window, cx| {
                            this.pan_x = 32.0;
                            this.pan_y = 32.0;
                            this.zoom = 1.0;
                            cx.notify();
                        }),
                    ))
                    .child(
                        primary_button("er-refresh", if self.loading { "Loading..." } else { "Refresh" }, &theme)
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                this.reload(cx);
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(self.status.clone()),
                    ),
            )
            .child(
                div()
                    .id("er-canvas-viewport")
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _window, _cx| {
                            this.panning = Some((
                                f32::from(ev.position.x),
                                f32::from(ev.position.y),
                                this.pan_x,
                                this.pan_y,
                            ));
                        }),
                    )
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .child(edge_canvas)
                    .child(cards_layer),
            )
            .when(!self.edges.is_empty(), |el| {
                el.child(
                    h_flex()
                        .px(px(12.0))
                        .py(px(5.0))
                        .gap(px(8.0))
                        .bg(theme.bg_header)
                        .border_t_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_secondary)
                                .child("Relationships:"),
                        )
                        .children(self.edges.iter().take(6).map(|e| {
                            badge(format!("{} → {} ({})", e.from_table, e.to_table, e.label), &theme)
                        })),
                )
            })
    }
}
