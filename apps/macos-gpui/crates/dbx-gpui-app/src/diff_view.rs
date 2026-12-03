use std::collections::{BTreeMap, BTreeSet};

use dbx_core::models::connection::ConnectionConfig;
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldView, badge, h_flex, icon, primary_button, toolbar_button, v_flex,
};
use dbx_types::types::ColumnInfo;
use gpui::{ClipboardItem, Context, Entity, EventEmitter, SharedString, Window, div, prelude::*, px};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, execute_dml_statements, execute_sql, load_database_tables, load_table_columns,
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
    sync_statements: Vec<String>,
    sync_sql: String,
}

/// v1-parity Schema Diff & Data Compare Workbench:
/// - Schema Diff: ADDED/REMOVED/MODIFIED tables & columns + CREATE/ALTER/DROP SQL + direct Deploy to Target
/// - Data Compare: custom Key Column picker + INSERT, UPDATE, and DELETE sync SQL + direct Execute Sync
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
    key_col_input: Entity<TextFieldView>,

    running: bool,
    applying: bool,
    schema_diffs: Vec<TableSchemaDiffRow>,
    migration_statements: Vec<String>,
    migration_sql: SharedString,
    data_diff: Option<DataDiffSummary>,
    status: Option<(bool, SharedString)>,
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
            TextFieldView::new("diff-src-tbl", "Source table", theme, cx)
                .with_value("users")
                .with_monospace(true)
        });
        let dst_table_input = cx.new(|cx| {
            TextFieldView::new("diff-dst-tbl", "Target table", theme, cx)
                .with_value("users")
                .with_monospace(true)
        });
        let key_col_input = cx.new(|cx| {
            TextFieldView::new("diff-key-col", "Key col (empty = col 0)", theme, cx)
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
            key_col_input,
            running: false,
            applying: false,
            schema_diffs: Vec::new(),
            migration_statements: Vec::new(),
            migration_sql: SharedString::default(),
            data_diff: None,
            status: None,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.src_db_input,
            &self.dst_db_input,
            &self.src_table_input,
            &self.dst_table_input,
            &self.key_col_input,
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
            self.status = Some((false, SharedString::from("Select source and target connections")));
            cx.notify();
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let src_db = self.src_db_input.read(cx).value().trim().to_string();
        let dst_db = self.dst_db_input.read(cx).value().trim().to_string();

        self.running = true;
        self.status = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let (_, _, src_sc, src_tables, _) =
                load_database_tables(&state, &src.id, src.db_type, &src_db).await?;
            let (_, _, dst_sc, dst_tables, _) =
                load_database_tables(&state, &dst.id, dst.db_type, &dst_db).await?;
            let src_schema = src_sc.unwrap_or_default();
            let dst_schema = dst_sc.unwrap_or_default();

            let src_set: BTreeSet<String> = src_tables.iter().map(|t| t.name.clone()).collect();
            let dst_set: BTreeSet<String> = dst_tables.iter().map(|t| t.name.clone()).collect();
            let all_names: BTreeSet<String> = src_set.union(&dst_set).cloned().collect();

            let mut rows = Vec::new();
            let mut stmts = Vec::new();

            for tbl in all_names {
                match (src_set.contains(&tbl), dst_set.contains(&tbl)) {
                    (true, false) => {
                        let cols =
                            load_table_columns(&state, &src.id, &src_db, &src_schema, &tbl)
                                .await
                                .unwrap_or_default();
                        let col_defs: Vec<String> = cols
                            .iter()
                            .map(|c| {
                                format!(
                                    "  \"{}\" {}{}",
                                    c.name,
                                    c.data_type,
                                    if c.is_nullable { "" } else { " NOT NULL" }
                                )
                            })
                            .collect();
                        stmts.push(format!(
                            "CREATE TABLE \"{tbl}\" (\n{}\n);",
                            col_defs.join(",\n")
                        ));
                        rows.push(TableSchemaDiffRow {
                            table: tbl,
                            kind: "ADDED",
                            detail: format!("Missing in target ({} columns)", cols.len()),
                        });
                    }
                    (false, true) => {
                        stmts.push(format!("-- DROP TABLE \"{tbl}\";"));
                        rows.push(TableSchemaDiffRow {
                            table: tbl,
                            kind: "REMOVED",
                            detail: "Only exists in target".to_string(),
                        });
                    }
                    (true, true) => {
                        let scols: Vec<ColumnInfo> =
                            load_table_columns(&state, &src.id, &src_db, &src_schema, &tbl)
                                .await
                                .unwrap_or_default();
                        let dcols: Vec<ColumnInfo> =
                            load_table_columns(&state, &dst.id, &dst_db, &dst_schema, &tbl)
                                .await
                                .unwrap_or_default();
                        let smap: BTreeMap<String, &ColumnInfo> =
                            scols.iter().map(|c| (c.name.clone(), c)).collect();
                        let dmap: BTreeMap<String, &ColumnInfo> =
                            dcols.iter().map(|c| (c.name.clone(), c)).collect();
                        let mut diffs = Vec::new();
                        for (cname, c) in &smap {
                            match dmap.get(cname) {
                                None => {
                                    diffs.push(format!("+ {cname} ({})", c.data_type));
                                    stmts.push(format!(
                                        "ALTER TABLE \"{tbl}\" ADD COLUMN \"{cname}\" {};",
                                        c.data_type
                                    ));
                                }
                                Some(dc) if !dc.data_type.eq_ignore_ascii_case(&c.data_type) => {
                                    diffs.push(format!(
                                        "~ {cname}: {} → {}",
                                        dc.data_type, c.data_type
                                    ));
                                    stmts.push(format!(
                                        "ALTER TABLE \"{tbl}\" ALTER COLUMN \"{cname}\" TYPE {};",
                                        c.data_type
                                    ));
                                }
                                _ => {}
                            }
                        }
                        for cname in dmap.keys() {
                            if !smap.contains_key(cname) {
                                diffs.push(format!("- {cname}"));
                                stmts.push(format!(
                                    "ALTER TABLE \"{tbl}\" DROP COLUMN \"{cname}\";"
                                ));
                            }
                        }
                        if diffs.is_empty() {
                            rows.push(TableSchemaDiffRow {
                                table: tbl,
                                kind: "SAME",
                                detail: format!("Identical ({} cols)", scols.len()),
                            });
                        } else {
                            rows.push(TableSchemaDiffRow {
                                table: tbl,
                                kind: "MODIFIED",
                                detail: diffs.join(", "),
                            });
                        }
                    }
                    (false, false) => {}
                }
            }

            Ok::<_, String>((rows, stmts))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((rows, stmts))) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    let sql = stmts.join("\n");
                    v.schema_diffs = rows;
                    v.migration_statements = stmts;
                    v.migration_sql = SharedString::from(sql);
                    v.status = Some((
                        true,
                        SharedString::from(format!(
                            "Compared {} tables • {} DDL statement(s)",
                            v.schema_diffs.len(),
                            v.migration_statements.len()
                        )),
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.status = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn run_data_compare(&mut self, cx: &mut Context<Self>) {
        let (Some(src), Some(dst)) = (
            self.connections.get(self.src_conn_idx).cloned(),
            self.connections.get(self.dst_conn_idx).cloned(),
        ) else {
            self.status = Some((false, SharedString::from("Select source and target connections")));
            cx.notify();
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let src_db = self.src_db_input.read(cx).value().trim().to_string();
        let dst_db = self.dst_db_input.read(cx).value().trim().to_string();
        let src_tbl = self.src_table_input.read(cx).value().trim().to_string();
        let dst_tbl = self.dst_table_input.read(cx).value().trim().to_string();
        let key_col_name = self.key_col_input.read(cx).value().trim().to_string();

        self.running = true;
        self.status = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let src_res = execute_sql(
                &state,
                &src.id,
                &src_db,
                None,
                &format!("SELECT * FROM \"{src_tbl}\" LIMIT 5000;"),
                None,
                5000,
            )
            .await?;
            let dst_res = execute_sql(
                &state,
                &dst.id,
                &dst_db,
                None,
                &format!("SELECT * FROM \"{dst_tbl}\" LIMIT 5000;"),
                None,
                5000,
            )
            .await?;

            let key_idx = if key_col_name.is_empty() {
                0
            } else {
                src_res
                    .columns
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(&key_col_name))
                    .unwrap_or(0)
            };
            let pk_col = src_res
                .columns
                .get(key_idx)
                .cloned()
                .unwrap_or_else(|| "id".to_string());

            let key_of = |row: &[serde_json::Value]| -> String {
                row.get(key_idx)
                    .map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => "NULL".to_string(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default()
            };

            let src_map: BTreeMap<String, &Vec<serde_json::Value>> =
                src_res.rows.iter().map(|r| (key_of(r), r)).collect();
            let dst_map: BTreeMap<String, &Vec<serde_json::Value>> =
                dst_res.rows.iter().map(|r| (key_of(r), r)).collect();

            let mut identical = 0usize;
            let mut only_in_source = 0usize;
            let mut only_in_target = 0usize;
            let mut modified = 0usize;
            let mut preview_rows = Vec::new();
            let mut stmts = Vec::new();

            for (k, srow) in &src_map {
                match dst_map.get(k) {
                    None => {
                        only_in_source += 1;
                        stmts.push(build_single_insert(&dst_tbl, &src_res.columns, srow));
                        if preview_rows.len() < 80 {
                            preview_rows.push((k.clone(), "INSERT", "Missing in target".to_string()));
                        }
                    }
                    Some(drow) => {
                        if *srow == *drow {
                            identical += 1;
                        } else {
                            modified += 1;
                            // Generate exact UPDATE statement for changed columns
                            let mut sets = Vec::new();
                            for (ci, col) in src_res.columns.iter().enumerate() {
                                if ci == key_idx {
                                    continue;
                                }
                                let sv = srow.get(ci);
                                let dv = drow.get(ci);
                                if sv != dv {
                                    let lit = sql_literal(sv.unwrap_or(&serde_json::Value::Null));
                                    sets.push(format!("\"{col}\" = {lit}"));
                                }
                            }
                            if !sets.is_empty() {
                                let pk_lit =
                                    sql_literal(srow.get(key_idx).unwrap_or(&serde_json::Value::Null));
                                stmts.push(format!(
                                    "UPDATE \"{dst_tbl}\" SET {} WHERE \"{pk_col}\" = {pk_lit};",
                                    sets.join(", ")
                                ));
                            }
                            if preview_rows.len() < 80 {
                                preview_rows.push((
                                    k.clone(),
                                    "UPDATE",
                                    format!("{} column(s) differ", sets.len()),
                                ));
                            }
                        }
                    }
                }
            }

            for (k, drow) in &dst_map {
                if !src_map.contains_key(k) {
                    only_in_target += 1;
                    let pk_lit =
                        sql_literal(drow.get(key_idx).unwrap_or(&serde_json::Value::Null));
                    stmts.push(format!(
                        "DELETE FROM \"{dst_tbl}\" WHERE \"{pk_col}\" = {pk_lit};"
                    ));
                    if preview_rows.len() < 80 {
                        preview_rows.push((k.clone(), "DELETE", "Extra row in target".to_string()));
                    }
                }
            }

            let sync_sql = stmts.join("\n");
            Ok::<_, String>(DataDiffSummary {
                identical,
                only_in_source,
                only_in_target,
                modified,
                preview_rows,
                sync_statements: stmts,
                sync_sql,
            })
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(summary)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.status = Some((
                        true,
                        SharedString::from(format!(
                            "Same: {} • +Insert: {} • ~Update: {} • -Delete: {}",
                            summary.identical,
                            summary.only_in_source,
                            summary.modified,
                            summary.only_in_target
                        )),
                    ));
                    v.data_diff = Some(summary);
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.status = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn execute_on_target(&mut self, statements: Vec<String>, cx: &mut Context<Self>) {
        let Some(dst) = self.connections.get(self.dst_conn_idx).cloned() else {
            return;
        };
        let active_stmts: Vec<String> = statements
            .into_iter()
            .filter(|s| !s.trim().starts_with("--") && !s.trim().is_empty())
            .collect();
        if active_stmts.is_empty() {
            return;
        }
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let dst_db = self.dst_db_input.read(cx).value().trim().to_string();
        self.applying = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            execute_dml_statements(&state, &dst.id, &dst_db, None, &active_stmts).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(affected)) => {
                let _ = this.update(cx, |v, cx| {
                    v.applying = false;
                    v.status = Some((
                        true,
                        SharedString::from(format!("Applied sync to target ({affected} rows affected)")),
                    ));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.applying = false;
                    v.status = Some((false, SharedString::from(format!("Sync failed: {err}"))));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }
}

fn sql_literal(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::Null => "NULL".to_string(),
        serde_json::Value::Bool(b) => {
            if *b {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

impl Render for DiffCompareView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let is_schema = self.mode == DiffMode::SchemaDiff;
        let src_name = self
            .connections
            .get(self.src_conn_idx)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "None".to_string());
        let dst_name = self
            .connections
            .get(self.dst_conn_idx)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "None".to_string());
        let conn_len = self.connections.len().max(1);

        let header = h_flex()
            .h(px(38.0))
            .px(px(12.0))
            .gap(px(8.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Layers, 14.0, theme.accent))
            .child(
                div()
                    .id("diff-mode-schema")
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .cursor_pointer()
                    .bg(if is_schema {
                        theme.bg_selected
                    } else {
                        theme.bg_header
                    })
                    .text_color(if is_schema {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mode = DiffMode::SchemaDiff;
                        cx.notify();
                    }))
                    .child("Schema Diff"),
            )
            .child(
                div()
                    .id("diff-mode-data")
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .cursor_pointer()
                    .bg(if !is_schema {
                        theme.bg_selected
                    } else {
                        theme.bg_header
                    })
                    .text_color(if !is_schema {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mode = DiffMode::DataCompare;
                        cx.notify();
                    }))
                    .child("Data Compare"),
            )
            .child(div().flex_1())
            .when_some(self.status.clone(), |el, (ok, msg)| {
                el.child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(theme.r_sm())
                        .bg(if ok {
                            theme.success_bg
                        } else {
                            theme.danger_bg
                        })
                        .text_xs()
                        .text_color(if ok { theme.success } else { theme.danger })
                        .child(msg),
                )
            })
            .child(
                primary_button(
                    "diff-run-btn",
                    if self.running {
                        "Comparing..."
                    } else {
                        "Run Compare"
                    },
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.running {
                        if this.mode == DiffMode::SchemaDiff {
                            this.run_schema_diff(cx);
                        } else {
                            this.run_data_compare(cx);
                        }
                    }
                })),
            );

        let config_bar = h_flex()
            .p(px(10.0))
            .gap(px(8.0))
            .flex_wrap()
            .bg(theme.bg_elevated)
            .border_b_1()
            .border_color(theme.border_subtle)
            .child(
                toolbar_button("diff-src-conn", format!("Source: {src_name} ▾"), &theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.src_conn_idx = (this.src_conn_idx + 1) % conn_len;
                        cx.notify();
                    }),
                ),
            )
            .child(div().w(px(120.0)).child(self.src_db_input.clone()))
            .child(div().text_xs().text_color(theme.text_muted).child("→"))
            .child(
                toolbar_button("diff-dst-conn", format!("Target: {dst_name} ▾"), &theme).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.dst_conn_idx = (this.dst_conn_idx + 1) % conn_len;
                        cx.notify();
                    }),
                ),
            )
            .child(div().w(px(120.0)).child(self.dst_db_input.clone()))
            .when(!is_schema, |el| {
                el.child(div().w(px(120.0)).child(self.src_table_input.clone()))
                    .child(div().w(px(120.0)).child(self.dst_table_input.clone()))
                    .child(div().w(px(130.0)).child(self.key_col_input.clone()))
            });

        let body: gpui::AnyElement = if is_schema {
            let mut list = v_flex().p(px(12.0)).gap(px(4.0));
            for (i, row) in self.schema_diffs.iter().enumerate() {
                let bg = match row.kind {
                    "ADDED" => theme.success_bg,
                    "REMOVED" => theme.danger_bg,
                    "MODIFIED" => theme.warning_bg,
                    _ => theme.bg_surface,
                };
                list = list.child(
                    h_flex()
                        .id(("sdiff-row", i))
                        .px(px(10.0))
                        .py(px(6.0))
                        .gap(px(10.0))
                        .rounded(theme.r_sm())
                        .bg(bg)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(badge(row.kind, &theme))
                        .child(
                            div()
                                .w(px(180.0))
                                .text_xs()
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
                        ),
                );
            }
            let sql_clone = self.migration_sql.to_string();
            let stmts_clone = self.migration_statements.clone();
            v_flex()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    div()
                        .id("sdiff-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .child(list),
                )
                .when(!self.migration_sql.is_empty(), |el| {
                    let sql_copy = sql_clone.clone();
                    el.child(
                        v_flex()
                            .h(px(170.0))
                            .border_t_1()
                            .border_color(theme.border)
                            .bg(theme.bg_editor)
                            .child(
                                h_flex()
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .gap(px(6.0))
                                    .bg(theme.bg_header)
                                    .border_b_1()
                                    .border_color(theme.border_subtle)
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_secondary)
                                            .child("Migration SQL"),
                                    )
                                    .child(
                                        toolbar_button("sdiff-copy", "Copy SQL", &theme).on_click(
                                            cx.listener(move |_, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    sql_copy.clone(),
                                                ));
                                            }),
                                        ),
                                    )
                                    .child(
                                        toolbar_button("sdiff-open", "Open in Editor", &theme)
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                cx.emit(DiffViewEvent::OpenSqlInEditor {
                                                    title: "Schema Migration".to_string(),
                                                    sql: sql_clone.clone(),
                                                });
                                            })),
                                    )
                                    .child(
                                        primary_button(
                                            "sdiff-deploy",
                                            if self.applying {
                                                "Deploying..."
                                            } else {
                                                "Deploy to Target"
                                            },
                                            &theme,
                                        )
                                        .on_click(cx.listener(
                                            move |this, _, _, cx| {
                                                if !this.applying {
                                                    this.execute_on_target(stmts_clone.clone(), cx);
                                                }
                                            },
                                        )),
                                    ),
                            )
                            .child(
                                div()
                                    .id("sdiff-sql-scroll")
                                    .flex_1()
                                    .overflow_y_scroll()
                                    .p(px(10.0))
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(self.migration_sql.clone()),
                            ),
                    )
                })
                .into_any_element()
        } else if let Some(summary) = self.data_diff.clone() {
            let mut rows_box = v_flex().p(px(12.0)).gap(px(4.0));
            for (i, (k, action, desc)) in summary.preview_rows.iter().enumerate() {
                let bg = match *action {
                    "INSERT" => theme.success_bg,
                    "UPDATE" => theme.warning_bg,
                    "DELETE" => theme.danger_bg,
                    _ => theme.bg_surface,
                };
                rows_box = rows_box.child(
                    h_flex()
                        .id(("ddiff-row", i))
                        .px(px(10.0))
                        .py(px(5.0))
                        .gap(px(10.0))
                        .rounded(theme.r_sm())
                        .bg(bg)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(badge(*action, &theme))
                        .child(
                            div()
                                .w(px(160.0))
                                .text_xs()
                                .font_family("Menlo")
                                .text_color(theme.text_primary)
                                .child(format!("key = {k}")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(desc.clone()),
                        ),
                );
            }
            let sync_sql = summary.sync_sql.clone();
            let sync_copy = summary.sync_sql.clone();
            let sync_stmts = summary.sync_statements.clone();
            v_flex()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    div()
                        .id("ddiff-scroll")
                        .flex_1()
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .child(rows_box),
                )
                .when(!sync_sql.is_empty(), |el| {
                    el.child(
                        v_flex()
                            .h(px(170.0))
                            .border_t_1()
                            .border_color(theme.border)
                            .bg(theme.bg_editor)
                            .child(
                                h_flex()
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .gap(px(6.0))
                                    .bg(theme.bg_header)
                                    .border_b_1()
                                    .border_color(theme.border_subtle)
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_secondary)
                                            .child(format!(
                                                "Sync SQL ({} statements: INSERT + UPDATE + DELETE)",
                                                sync_stmts.len()
                                            )),
                                    )
                                    .child(
                                        toolbar_button("ddiff-copy", "Copy SQL", &theme).on_click(
                                            cx.listener(move |_, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    sync_copy.clone(),
                                                ));
                                            }),
                                        ),
                                    )
                                    .child(
                                        toolbar_button("ddiff-open", "Open in Editor", &theme)
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                cx.emit(DiffViewEvent::OpenSqlInEditor {
                                                    title: "Data Sync SQL".to_string(),
                                                    sql: sync_sql.clone(),
                                                });
                                            })),
                                    )
                                    .child(
                                        primary_button(
                                            "ddiff-apply",
                                            if self.applying {
                                                "Syncing..."
                                            } else {
                                                "Execute Sync"
                                            },
                                            &theme,
                                        )
                                        .on_click(cx.listener(
                                            move |this, _, _, cx| {
                                                if !this.applying {
                                                    this.execute_on_target(sync_stmts.clone(), cx);
                                                }
                                            },
                                        )),
                                    ),
                            )
                            .child(
                                div()
                                    .id("ddiff-sql-scroll")
                                    .flex_1()
                                    .overflow_y_scroll()
                                    .p(px(10.0))
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(summary.sync_sql),
                            ),
                    )
                })
                .into_any_element()
        } else {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Configure Source and Target above and click 'Run Compare'.")
                .into_any_element()
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(config_bar)
            .child(body)
    }
}
