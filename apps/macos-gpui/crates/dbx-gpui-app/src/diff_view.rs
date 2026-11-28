use std::collections::{BTreeMap, BTreeSet};

use dbx_core::models::connection::ConnectionConfig;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldView, badge, h_flex, icon, primary_button, toolbar_button, v_flex,
};
use dbx_types::types::ColumnInfo;
use gpui::{Context, Entity, EventEmitter, SharedString, Window, div, prelude::*, px, rgb};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, execute_sql, load_database_tables, load_table_columns,
};
use crate::transfer_view::build_single_insert;

#[derive(Clone, Debug)]
pub enum DiffViewEvent {
    OpenSqlInEditor { title: String, sql: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffMode {
    SchemaDiff,
    DataCompare,
}

#[derive(Clone, Debug)]
struct TableSchemaDiffRow {
    table: String,
    kind: &'static str, // "ADDED", "REMOVED", "MODIFIED", "SAME"
    detail: String,
}

#[derive(Clone, Debug)]
struct DataDiffSummary {
    identical: usize,
    only_in_source: usize,
    only_in_target: usize,
    modified: usize,
    preview_rows: Vec<(String, &'static str, String)>,
    sync_sql: String,
}

/// Native GPUI Schema Diff & Data Compare Workbench wired directly to `dbx-core`.
pub struct DiffCompareView {
    theme: DbxTheme,
    mode: DiffMode,
    connections: Vec<ConnectionConfig>,
    src_conn_idx: usize,
    dst_conn_idx: usize,

    src_db_input: Entity<TextFieldView>,
    dst_db_input: Entity<TextFieldView>,
    src_table_input: Entity<TextFieldView>,
    dst_table_input: Entity<TextFieldView>,

    running: bool,
    schema_diffs: Vec<TableSchemaDiffRow>,
    migration_sql: SharedString,
    data_diff: Option<DataDiffSummary>,
    error: Option<SharedString>,
}

impl EventEmitter<DiffViewEvent> for DiffCompareView {}

impl DiffCompareView {
    pub fn new(
        theme: DbxTheme,
        mode: DiffMode,
        connections: Vec<ConnectionConfig>,
        active_db: String,
        cx: &mut Context<Self>,
    ) -> Self {
        let src_db_input = cx.new(|cx| {
            TextFieldView::new("diff-src-db", "Source DB", theme, cx)
                .with_value(active_db.clone())
                .with_monospace(true)
        });
        let dst_db_input = cx.new(|cx| {
            TextFieldView::new("diff-dst-db", "Target DB", theme, cx)
                .with_value(active_db)
                .with_monospace(true)
        });
        let src_table_input = cx.new(|cx| {
            TextFieldView::new("diff-src-tbl", "Source table (Data Compare)", theme, cx)
                .with_value("users")
                .with_monospace(true)
        });
        let dst_table_input = cx.new(|cx| {
            TextFieldView::new("diff-dst-tbl", "Target table (Data Compare)", theme, cx)
                .with_value("users")
                .with_monospace(true)
        });

        Self {
            theme,
            mode,
            connections,
            src_conn_idx: 0,
            dst_conn_idx: 0,
            src_db_input,
            dst_db_input,
            src_table_input,
            dst_table_input,
            running: false,
            schema_diffs: Vec::new(),
            migration_sql: SharedString::default(),
            data_diff: None,
            error: None,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.src_db_input,
            &self.dst_db_input,
            &self.src_table_input,
            &self.dst_table_input,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn run_schema_diff(&mut self, cx: &mut Context<Self>) {
        let (Some(src), Some(dst)) = (
            self.connections.get(self.src_conn_idx).cloned(),
            self.connections.get(self.dst_conn_idx).cloned(),
        ) else {
            self.error = Some(SharedString::from("Select both Source and Target connections"));
            cx.notify();
            return;
        };

        let src_db = self.src_db_input.read(cx).value().trim().to_string();
        let dst_db = self.dst_db_input.read(cx).value().trim().to_string();
        let state = cx.global::<DbxCoreGlobal>().state.clone();

        self.running = true;
        self.error = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            {
                let mut map = state.configs.write().await;
                map.insert(src.id.clone(), src.clone());
                map.insert(dst.id.clone(), dst.clone());
            }
            let s_db = if src_db.is_empty() {
                src.database.clone().unwrap_or_else(|| "main".to_string())
            } else {
                src_db
            };
            let d_db = if dst_db.is_empty() {
                dst.database.clone().unwrap_or_else(|| "main".to_string())
            } else {
                dst_db
            };

            let (_, s_schema, s_tables) =
                load_database_tables(&state, &src.id, src.db_type, &s_db).await?;
            let (_, d_schema, d_tables) =
                load_database_tables(&state, &dst.id, dst.db_type, &d_db).await?;

            let mut s_map: BTreeMap<String, Vec<ColumnInfo>> = BTreeMap::new();
            for t in s_tables.iter().take(60) {
                let cols = load_table_columns(
                    &state,
                    &src.id,
                    &s_db,
                    s_schema.as_deref().unwrap_or(""),
                    &t.name,
                )
                .await
                .unwrap_or_default();
                s_map.insert(t.name.clone(), cols);
            }

            let mut d_map: BTreeMap<String, Vec<ColumnInfo>> = BTreeMap::new();
            for t in d_tables.iter().take(60) {
                let cols = load_table_columns(
                    &state,
                    &dst.id,
                    &d_db,
                    d_schema.as_deref().unwrap_or(""),
                    &t.name,
                )
                .await
                .unwrap_or_default();
                d_map.insert(t.name.clone(), cols);
            }

            Ok::<_, String>(compute_schema_diff(&s_map, &d_map))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((rows, sql))) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.schema_diffs = rows;
                    v.migration_sql = SharedString::from(sql);
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.error = Some(SharedString::from(err));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.error = Some(SharedString::from(err.to_string()));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run_data_compare(&mut self, cx: &mut Context<Self>) {
        let (Some(src), Some(dst)) = (
            self.connections.get(self.src_conn_idx).cloned(),
            self.connections.get(self.dst_conn_idx).cloned(),
        ) else {
            self.error = Some(SharedString::from("Select both Source and Target connections"));
            cx.notify();
            return;
        };
        let src_db = self.src_db_input.read(cx).value().trim().to_string();
        let dst_db = self.dst_db_input.read(cx).value().trim().to_string();
        let src_tbl = self.src_table_input.read(cx).value().trim().to_string();
        let dst_tbl = self.dst_table_input.read(cx).value().trim().to_string();
        if src_tbl.is_empty() || dst_tbl.is_empty() {
            self.error = Some(SharedString::from("Enter both Source and Target table names"));
            cx.notify();
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        self.running = true;
        self.error = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            {
                let mut map = state.configs.write().await;
                map.insert(src.id.clone(), src.clone());
                map.insert(dst.id.clone(), dst.clone());
            }
            let s_db = if src_db.is_empty() { "main".to_string() } else { src_db };
            let d_db = if dst_db.is_empty() { "main".to_string() } else { dst_db };

            let s_res = execute_sql(
                &state,
                &src.id,
                &s_db,
                None,
                &format!("SELECT * FROM \"{}\" LIMIT 5000;", src_tbl.replace('"', "\"\"")),
                None,
                5000,
            )
            .await?;
            let d_res = execute_sql(
                &state,
                &dst.id,
                &d_db,
                None,
                &format!("SELECT * FROM \"{}\" LIMIT 5000;", dst_tbl.replace('"', "\"\"")),
                None,
                5000,
            )
            .await?;

            Ok::<_, String>(compute_data_diff(&dst_tbl, &s_res.columns, &s_res.rows, &d_res.columns, &d_res.rows))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(summary)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.data_diff = Some(summary);
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.error = Some(SharedString::from(err));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.error = Some(SharedString::from(err.to_string()));
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for DiffCompareView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        let conn_selector = |prefix: &'static str, selected: usize, is_src: bool| {
            let mut row = h_flex().gap(px(4.0)).flex_wrap();
            for (idx, c) in self.connections.iter().enumerate() {
                let sel = idx == selected;
                row = row.child(
                    div()
                        .id((prefix, idx))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .bg(if sel { theme.accent } else { theme.bg_elevated })
                        .text_xs()
                        .text_color(if sel { rgb(0xffffff) } else { theme.text_primary })
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            if is_src {
                                this.src_conn_idx = idx;
                            } else {
                                this.dst_conn_idx = idx;
                            }
                            cx.notify();
                        }))
                        .child(c.name.clone()),
                );
            }
            row
        };

        let header = h_flex()
            .px(px(12.0))
            .py(px(8.0))
            .gap(px(8.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::GitCompare, 14.0, theme.accent))
            .child(
                div()
                    .id("mode-schema-diff")
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(if self.mode == DiffMode::SchemaDiff {
                        theme.accent
                    } else {
                        theme.bg_elevated
                    })
                    .text_xs()
                    .text_color(if self.mode == DiffMode::SchemaDiff {
                        rgb(0xffffff)
                    } else {
                        theme.text_primary
                    })
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.mode = DiffMode::SchemaDiff;
                        cx.notify();
                    }))
                    .child("Schema Diff"),
            )
            .child(
                div()
                    .id("mode-data-cmp")
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(if self.mode == DiffMode::DataCompare {
                        theme.accent
                    } else {
                        theme.bg_elevated
                    })
                    .text_xs()
                    .text_color(if self.mode == DiffMode::DataCompare {
                        rgb(0xffffff)
                    } else {
                        theme.text_primary
                    })
                    .on_click(cx.listener(|this, _ev, _window, cx| {
                        this.mode = DiffMode::DataCompare;
                        cx.notify();
                    }))
                    .child("Data Compare"),
            )
            .child(div().flex_1())
            .child(
                primary_button(
                    "run-diff",
                    if self.running {
                        "Comparing..."
                    } else if self.mode == DiffMode::SchemaDiff {
                        "Compare Schemas"
                    } else {
                        "Compare Table Data"
                    },
                    &theme,
                )
                .on_click(cx.listener(|this, _ev, _window, cx| {
                    if !this.running {
                        match this.mode {
                            DiffMode::SchemaDiff => this.run_schema_diff(cx),
                            DiffMode::DataCompare => this.run_data_compare(cx),
                        }
                    }
                })),
            );

        let results: gpui::AnyElement = match self.mode {
            DiffMode::SchemaDiff => {
                let mig_sql = self.migration_sql.to_string();
                v_flex()
                    .gap(px(10.0))
                    .children(self.schema_diffs.iter().map(|row| {
                        let (bg, fg) = match row.kind {
                            "ADDED" => (theme.success_bg, theme.success),
                            "REMOVED" => (theme.danger_bg, theme.danger),
                            "MODIFIED" => (theme.warning_bg, theme.warning),
                            _ => (theme.bg_elevated, theme.text_muted),
                        };
                        h_flex()
                            .p(px(8.0))
                            .gap(px(10.0))
                            .rounded(px(5.0))
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(bg)
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(fg)
                                    .child(row.kind),
                            )
                            .child(
                                div()
                                    .w(px(180.0))
                                    .text_xs()
                                    .font_family("Menlo")
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(row.table.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(row.detail.clone()),
                            )
                    }))
                    .when(!self.migration_sql.is_empty(), |el| {
                        let open_sql = mig_sql.clone();
                        el.child(
                            v_flex()
                                .gap(px(6.0))
                                .p(px(10.0))
                                .rounded(px(6.0))
                                .bg(theme.bg_surface)
                                .border_1()
                                .border_color(theme.border)
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child("Generated Migration DDL"),
                                        )
                                        .child(
                                            toolbar_button("open-mig-sql", "Open in SQL Editor", &theme)
                                                .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                                    cx.emit(DiffViewEvent::OpenSqlInEditor {
                                                        title: "Schema Migration".to_string(),
                                                        sql: open_sql.clone(),
                                                    });
                                                })),
                                        ),
                                )
                                .child(
                                    div()
                                        .p(px(8.0))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_editor)
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_primary)
                                        .child(self.migration_sql.clone()),
                                ),
                        )
                    })
                    .into_any_element()
            }
            DiffMode::DataCompare => {
                if let Some(diff) = &self.data_diff {
                    let sync_sql = diff.sync_sql.clone();
                    v_flex()
                        .gap(px(10.0))
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .child(badge(format!("Identical: {}", diff.identical), &theme))
                                .child(badge(format!("+ Source Only: {}", diff.only_in_source), &theme))
                                .child(badge(format!("- Target Only: {}", diff.only_in_target), &theme))
                                .child(badge(format!("~ Modified: {}", diff.modified), &theme))
                                .child(div().flex_1())
                                .when(!sync_sql.is_empty(), |el| {
                                    el.child(
                                        toolbar_button("open-sync-dml", "Open Sync SQL in Editor", &theme)
                                            .on_click(cx.listener(move |_this, _ev, _window, cx| {
                                                cx.emit(DiffViewEvent::OpenSqlInEditor {
                                                    title: "Data Sync DML".to_string(),
                                                    sql: sync_sql.clone(),
                                                });
                                            })),
                                    )
                                }),
                        )
                        .children(diff.preview_rows.iter().take(100).map(|(pk, kind, detail)| {
                            h_flex()
                                .p(px(7.0))
                                .gap(px(10.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_surface)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .child(badge(*kind, &theme))
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.sql_identifier)
                                        .child(format!("key={pk}")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_xs()
                                        .font_family("Menlo")
                                        .text_color(theme.text_secondary)
                                        .child(detail.clone()),
                                )
                        }))
                        .into_any_element()
                } else {
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Select Source and Target connections/tables above and click 'Compare Table Data'.")
                        .into_any_element()
                }
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_app)
            .child(header)
            .child(
                div()
                    .id("diff-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(18.0))
                    .child(
                        v_flex()
                            .gap(px(14.0))
                            .child(
                                h_flex()
                                    .gap(px(14.0))
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .p(px(12.0))
                                            .gap(px(8.0))
                                            .rounded(px(6.0))
                                            .bg(theme.bg_surface)
                                            .border_1()
                                            .border_color(theme.border)
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(theme.text_primary)
                                                    .child("Source (Desired)"),
                                            )
                                            .child(conn_selector("diff-src-c", self.src_conn_idx, true))
                                            .child(self.src_db_input.clone())
                                            .when(self.mode == DiffMode::DataCompare, |el| {
                                                el.child(self.src_table_input.clone())
                                            }),
                                    )
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .p(px(12.0))
                                            .gap(px(8.0))
                                            .rounded(px(6.0))
                                            .bg(theme.bg_surface)
                                            .border_1()
                                            .border_color(theme.border)
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(theme.text_primary)
                                                    .child("Target (Current)"),
                                            )
                                            .child(conn_selector("diff-dst-c", self.dst_conn_idx, false))
                                            .child(self.dst_db_input.clone())
                                            .when(self.mode == DiffMode::DataCompare, |el| {
                                                el.child(self.dst_table_input.clone())
                                            }),
                                    ),
                            )
                            .when_some(self.error.clone(), |el, err| {
                                el.child(
                                    div()
                                        .p(px(10.0))
                                        .rounded(px(5.0))
                                        .bg(theme.danger_bg)
                                        .text_xs()
                                        .text_color(theme.danger)
                                        .child(err),
                                )
                            })
                            .child(results),
                    ),
            )
    }
}

fn compute_schema_diff(
    source: &BTreeMap<String, Vec<ColumnInfo>>,
    target: &BTreeMap<String, Vec<ColumnInfo>>,
) -> (Vec<TableSchemaDiffRow>, String) {
    let mut all_tables: BTreeSet<&String> = BTreeSet::new();
    all_tables.extend(source.keys());
    all_tables.extend(target.keys());

    let mut rows = Vec::new();
    let mut sql = String::new();

    for tbl in all_tables {
        match (source.get(tbl), target.get(tbl)) {
            (Some(s_cols), None) => {
                rows.push(TableSchemaDiffRow {
                    table: tbl.clone(),
                    kind: "ADDED",
                    detail: format!("Missing in target ({} columns)", s_cols.len()),
                });
                let defs = s_cols
                    .iter()
                    .map(|c| {
                        format!(
                            "  \"{}\" {}{}",
                            c.name,
                            c.data_type,
                            if c.is_nullable { "" } else { " NOT NULL" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",\n");
                sql.push_str(&format!("CREATE TABLE \"{tbl}\" (\n{defs}\n);\n\n"));
            }
            (None, Some(d_cols)) => {
                rows.push(TableSchemaDiffRow {
                    table: tbl.clone(),
                    kind: "REMOVED",
                    detail: format!("Exists only in target ({} columns)", d_cols.len()),
                });
                sql.push_str(&format!("-- DROP TABLE \"{tbl}\";\n"));
            }
            (Some(s_cols), Some(d_cols)) => {
                let d_map: BTreeMap<&str, &ColumnInfo> =
                    d_cols.iter().map(|c| (c.name.as_str(), c)).collect();
                let mut changes = Vec::new();
                for sc in s_cols {
                    match d_map.get(sc.name.as_str()) {
                        None => {
                            changes.push(format!("+ {}", sc.name));
                            sql.push_str(&format!(
                                "ALTER TABLE \"{tbl}\" ADD COLUMN \"{}\" {};\n",
                                sc.name, sc.data_type
                            ));
                        }
                        Some(dc) if !dc.data_type.eq_ignore_ascii_case(&sc.data_type) => {
                            changes.push(format!(
                                "~ {} ({} → {})",
                                sc.name, dc.data_type, sc.data_type
                            ));
                            sql.push_str(&format!(
                                "-- Column type change: \"{tbl}\".\"{}\" {} -> {}\n",
                                sc.name, dc.data_type, sc.data_type
                            ));
                        }
                        _ => {}
                    }
                }
                if changes.is_empty() {
                    rows.push(TableSchemaDiffRow {
                        table: tbl.clone(),
                        kind: "SAME",
                        detail: format!("{} columns identical", s_cols.len()),
                    });
                } else {
                    rows.push(TableSchemaDiffRow {
                        table: tbl.clone(),
                        kind: "MODIFIED",
                        detail: changes.join(", "),
                    });
                }
            }
            (None, None) => {}
        }
    }

    (rows, sql)
}

fn compute_data_diff(
    target_table: &str,
    s_cols: &[String],
    s_rows: &[Vec<serde_json::Value>],
    _d_cols: &[String],
    d_rows: &[Vec<serde_json::Value>],
) -> DataDiffSummary {
    let key_of = |row: &[serde_json::Value]| -> String {
        row.first()
            .map(|v| match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .unwrap_or_default()
    };

    let s_map: BTreeMap<String, &Vec<serde_json::Value>> =
        s_rows.iter().map(|r| (key_of(r), r)).collect();
    let d_map: BTreeMap<String, &Vec<serde_json::Value>> =
        d_rows.iter().map(|r| (key_of(r), r)).collect();

    let mut keys: BTreeSet<&String> = BTreeSet::new();
    keys.extend(s_map.keys());
    keys.extend(d_map.keys());

    let mut identical = 0;
    let mut only_in_source = 0;
    let mut only_in_target = 0;
    let mut modified = 0;
    let mut preview_rows = Vec::new();
    let mut sync_sql = String::new();

    for k in keys {
        match (s_map.get(k), d_map.get(k)) {
            (Some(sr), None) => {
                only_in_source += 1;
                preview_rows.push((k.clone(), "INSERT", format!("{sr:?}")));
                sync_sql.push_str(&build_single_insert(target_table, s_cols, sr));
                sync_sql.push('\n');
            }
            (None, Some(dr)) => {
                only_in_target += 1;
                preview_rows.push((k.clone(), "DELETE", format!("{dr:?}")));
                if let Some(pk_col) = s_cols.first() {
                    sync_sql.push_str(&format!(
                        "DELETE FROM \"{}\" WHERE \"{}\" = '{}';\n",
                        target_table.replace('"', "\"\""),
                        pk_col.replace('"', "\"\""),
                        k.replace('\'', "''")
                    ));
                }
            }
            (Some(sr), Some(dr)) => {
                if sr == dr {
                    identical += 1;
                } else {
                    modified += 1;
                    preview_rows.push((k.clone(), "DIFF", format!("src={sr:?} vs dst={dr:?}")));
                }
            }
            (None, None) => {}
        }
    }

    DataDiffSummary {
        identical,
        only_in_source,
        only_in_target,
        modified,
        preview_rows,
        sync_sql,
    }
}
