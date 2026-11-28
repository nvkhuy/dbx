use std::path::PathBuf;

use dbx_core::models::connection::ConnectionConfig;
use dbx_core::xlsx_export::{XlsxWorksheetData, build_xlsx_workbook};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldView, badge, h_flex, icon, primary_button, toolbar_button, v_flex,
};
use dbx_types::types::{ColumnInfo, TableInfo};
use gpui::{
    ClipboardItem, Context, Entity, PathPromptOptions, SharedString, Window, div, prelude::*, px,
    rgb,
};
use gpui_tokio::Tokio;

use crate::core_bridge::{
    DbxCoreGlobal, execute_dml_statements, execute_sql, load_table_columns,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferSubTab {
    Export,
    ImportSql,
    CrossDbTransfer,
    DataGenerate,
    ModelGenerate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelLang {
    TypeScript,
    Rust,
    Go,
    Python,
    Java,
}

impl ModelLang {
    fn label(self) -> &'static str {
        match self {
            Self::TypeScript => "TypeScript",
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::Python => "Python",
            Self::Java => "Java",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Json,
    SqlInserts,
    ExcelXlsx,
}

impl ExportFormat {
    fn label(self) -> &'static str {
        match self {
            Self::Csv => "CSV (.csv)",
            Self::Json => "JSON (.json)",
            Self::SqlInserts => "SQL Inserts (.sql)",
            Self::ExcelXlsx => "Excel (.xlsx)",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::SqlInserts => "sql",
            Self::ExcelXlsx => "xlsx",
        }
    }
}

/// Native GPUI Data Transfer, Table Export (CSV/JSON/SQL/Excel .xlsx), CSV/JSON Import & SQL File Runner.
pub struct DataTransferView {
    theme: DbxTheme,
    sub_tab: TransferSubTab,

    // Context synced from workspace
    connections: Vec<ConnectionConfig>,
    active_connection_id: Option<String>,
    active_database: String,
    active_schema: Option<String>,
    tables: Vec<TableInfo>,

    // Export state
    selected_export_table: usize,
    export_format: ExportFormat,
    export_limit_input: Entity<TextFieldView>,

    // Import / SQL Runner state
    picked_file: Option<PathBuf>,
    file_preview: SharedString,
    import_target_table: Entity<TextFieldView>,

    // Cross-DB Transfer state
    target_conn_idx: usize,
    source_table_input: Entity<TextFieldView>,
    target_table_input: Entity<TextFieldView>,
    target_db_input: Entity<TextFieldView>,

    // Data Generate & Model Generate state
    gen_rows_input: Entity<TextFieldView>,
    gen_sql_preview: String,
    model_lang: ModelLang,
    model_code_preview: String,
    cached_columns: Vec<ColumnInfo>,

    running: bool,
    log_lines: Vec<String>,
    status: Option<(bool, SharedString)>,
}

impl DataTransferView {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        theme: DbxTheme,
        initial_tab: TransferSubTab,
        connections: Vec<ConnectionConfig>,
        active_connection_id: Option<String>,
        active_database: String,
        active_schema: Option<String>,
        tables: Vec<TableInfo>,
        cx: &mut Context<Self>,
    ) -> Self {
        let first_tbl = tables.first().map(|t| t.name.clone()).unwrap_or_default();
        let export_limit_input = cx.new(|cx| {
            TextFieldView::new("export-limit", "Max rows (e.g. 50000)", theme, cx)
                .with_value("50000")
                .with_monospace(true)
        });
        let import_target_table = cx.new(|cx| {
            TextFieldView::new("import-target", "Target table name (for CSV/JSON)", theme, cx)
                .with_value(first_tbl.clone())
                .with_monospace(true)
        });
        let source_table_input = cx.new(|cx| {
            TextFieldView::new("xfer-src-tbl", "Source table name", theme, cx)
                .with_value(first_tbl.clone())
                .with_monospace(true)
        });
        let target_table_input = cx.new(|cx| {
            TextFieldView::new("xfer-dst-tbl", "Target table name", theme, cx)
                .with_value(format!("{first_tbl}_copy"))
                .with_monospace(true)
        });
        let target_db_input = cx.new(|cx| {
            TextFieldView::new("xfer-dst-db", "Target database (e.g. main)", theme, cx)
                .with_value(active_database.clone())
                .with_monospace(true)
        });
        let gen_rows_input = cx.new(|cx| {
            TextFieldView::new("xfer-gen-rows", "Rows to generate (e.g. 25)", theme, cx)
                .with_value("25")
                .with_monospace(true)
        });

        Self {
            theme,
            sub_tab: initial_tab,
            connections,
            active_connection_id,
            active_database,
            active_schema,
            tables,
            selected_export_table: 0,
            export_format: ExportFormat::ExcelXlsx,
            export_limit_input,
            picked_file: None,
            file_preview: SharedString::default(),
            import_target_table,
            target_conn_idx: 0,
            source_table_input,
            target_table_input,
            target_db_input,
            gen_rows_input,
            gen_sql_preview: String::new(),
            model_lang: ModelLang::TypeScript,
            model_code_preview: String::new(),
            cached_columns: Vec::new(),
            running: false,
            log_lines: Vec::new(),
            status: None,
        }
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.export_limit_input,
            &self.import_target_table,
            &self.source_table_input,
            &self.target_table_input,
            &self.target_db_input,
            &self.gen_rows_input,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn load_columns_and_generate(&mut self, execute_inserts: bool, cx: &mut Context<Self>) {
        let Some(conn_id) = self.active_connection_id.clone() else {
            self.status = Some((false, SharedString::from("Connect to a database first")));
            cx.notify();
            return;
        };
        let Some(table) = self.tables.get(self.selected_export_table).cloned() else {
            self.status = Some((false, SharedString::from("Select a table first")));
            cx.notify();
            return;
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let db = self.active_database.clone();
        let schema = self.active_schema.clone();
        let table_name = table.name.clone();
        let row_count = self
            .gen_rows_input
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(25)
            .clamp(1, 5000);
        let lang = self.model_lang;
        let is_model = self.sub_tab == TransferSubTab::ModelGenerate;

        self.running = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let cols = load_table_columns(
                &state,
                &conn_id,
                &db,
                schema.as_deref().unwrap_or(""),
                &table_name,
            )
            .await?;
            if !is_model && execute_inserts {
                let stmts = generate_fake_inserts(&table_name, &cols, row_count);
                let ok_count = execute_dml_statements(&state, &conn_id, &db, schema.as_deref(), &stmts).await?;
                Ok::<_, String>((cols, Some(ok_count)))
            } else {
                Ok::<_, String>((cols, None))
            }
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((cols, inserted))) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.cached_columns = cols.clone();
                    if is_model {
                        v.model_code_preview = generate_model_code(&table.name, &cols, lang);
                        v.status = Some((
                            true,
                            SharedString::from(format!(
                                "Generated {} model for `{}` ({} fields)",
                                lang.label(),
                                table.name,
                                cols.len()
                            )),
                        ));
                    } else {
                        let stmts = generate_fake_inserts(&table.name, &cols, row_count);
                        v.gen_sql_preview = stmts.join("\n");
                        if let Some(cnt) = inserted {
                            v.log_lines.push(format!(
                                "Inserted {cnt} generated rows into `{}`",
                                table.name
                            ));
                            v.status = Some((
                                true,
                                SharedString::from(format!(
                                    "Inserted {cnt} generated rows into `{}`",
                                    table.name
                                )),
                            ));
                        } else {
                            v.status = Some((
                                true,
                                SharedString::from(format!(
                                    "Previewed {row_count} INSERT statements for `{}`",
                                    table.name
                                )),
                            ));
                        }
                    }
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
            Err(err) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.status = Some((false, SharedString::from(err.to_string())));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run_table_export(&mut self, cx: &mut Context<Self>) {
        let Some(conn_id) = self.active_connection_id.clone() else {
            self.status = Some((false, SharedString::from("Connect to a database first")));
            cx.notify();
            return;
        };
        let Some(table) = self.tables.get(self.selected_export_table).cloned() else {
            self.status = Some((false, SharedString::from("No table selected to export")));
            cx.notify();
            return;
        };

        let format = self.export_format;
        let suggested = format!("{}.{}", table.name, format.extension());
        let dir = dirs::download_dir()
            .or_else(dirs::desktop_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let receiver = cx.prompt_for_new_path(&dir, Some(&suggested));

        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let db = self.active_database.clone();
        let schema = self.active_schema.clone();
        let max_rows = self
            .export_limit_input
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .unwrap_or(50_000)
            .clamp(1, 500_000);

        let sql = match schema.as_deref() {
            Some(sc) if !sc.is_empty() && sc != "main" => format!(
                "SELECT * FROM \"{}\".\"{}\" LIMIT {max_rows};",
                sc.replace('"', "\"\""),
                table.name.replace('"', "\"\"")
            ),
            _ => format!(
                "SELECT * FROM \"{}\" LIMIT {max_rows};",
                table.name.replace('"', "\"\"")
            ),
        };

        self.running = true;
        self.status = None;
        cx.notify();

        let tbl_name = table.name.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    cx.notify();
                });
                return;
            };

            let task = Tokio::spawn(cx, async move {
                let res = execute_sql(&state, &conn_id, &db, schema.as_deref(), &sql, None, max_rows)
                    .await?;
                let bytes = serialize_export_bytes(format, &tbl_name, &res.columns, &res.rows)?;
                std::fs::write(&path, &bytes)
                    .map_err(|e| format!("Failed writing {}: {e}", path.display()))?;
                Ok::<_, String>((path, res.rows.len(), bytes.len()))
            });

            match task.await {
                Ok(Ok((path, rows, byte_len))) => {
                    let msg = format!(
                        "Exported {rows} rows ({} KB) to {}",
                        (byte_len + 1023) / 1024,
                        path.display()
                    );
                    let _ = this.update(cx, |v, cx| {
                        v.running = false;
                        v.log_lines.push(msg.clone());
                        v.status = Some((true, SharedString::from(msg)));
                        cx.notify();
                    });
                }
                Ok(Err(err)) => {
                    let _ = this.update(cx, |v, cx| {
                        v.running = false;
                        v.log_lines.push(format!("ERROR: {err}"));
                        v.status = Some((false, SharedString::from(err)));
                        cx.notify();
                    });
                }
                Err(err) => {
                    let _ = this.update(cx, |v, cx| {
                        v.running = false;
                        v.status = Some((false, SharedString::from(err.to_string())));
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn pick_import_file(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(SharedString::from("Select .sql, .csv, or .json file")),
        });

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(path) = paths.into_iter().next() {
                    let preview = std::fs::read_to_string(&path)
                        .map(|s| s.lines().take(12).collect::<Vec<_>>().join("\n"))
                        .unwrap_or_else(|e| format!("Cannot read file: {e}"));
                    let _ = this.update(cx, |v, cx| {
                        v.picked_file = Some(path);
                        v.file_preview = SharedString::from(preview);
                        v.status = None;
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn execute_import_or_sql_file(&mut self, cx: &mut Context<Self>) {
        let Some(conn_id) = self.active_connection_id.clone() else {
            self.status = Some((false, SharedString::from("Connect to a database first")));
            cx.notify();
            return;
        };
        let Some(path) = self.picked_file.clone() else {
            self.status = Some((false, SharedString::from("Pick a .sql, .csv, or .json file first")));
            cx.notify();
            return;
        };

        let target_table = self.import_target_table.read(cx).value().trim().to_string();
        let db = self.active_database.clone();
        let schema = self.active_schema.clone();
        let state = cx.global::<DbxCoreGlobal>().state.clone();

        self.running = true;
        self.status = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let content = std::fs::read_to_string(&path)
                .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            let statements = if ext == "sql" {
                split_sql_statements(&content)
            } else if ext == "json" {
                if target_table.is_empty() {
                    return Err("Target table name is required for JSON import".to_string());
                }
                build_inserts_from_json(&target_table, &content)?
            } else {
                if target_table.is_empty() {
                    return Err("Target table name is required for CSV import".to_string());
                }
                build_inserts_from_csv(&target_table, &content)?
            };

            if statements.is_empty() {
                return Err("No executable statements found in file".to_string());
            }

            let count = statements.len();
            let affected =
                execute_dml_statements(&state, &conn_id, &db, schema.as_deref(), &statements)
                    .await?;
            Ok::<_, String>((count, affected))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((count, affected))) => {
                let msg = format!(
                    "Executed {count} statement(s) successfully ({affected} row(s) affected)"
                );
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.log_lines.push(msg.clone());
                    v.status = Some((true, SharedString::from(msg)));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.log_lines.push(format!("ERROR: {err}"));
                    v.status = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.status = Some((false, SharedString::from(err.to_string())));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn run_cross_db_transfer(&mut self, cx: &mut Context<Self>) {
        let Some(src_conn_id) = self.active_connection_id.clone() else {
            self.status = Some((false, SharedString::from("No active source connection")));
            cx.notify();
            return;
        };
        let Some(dst_conn) = self.connections.get(self.target_conn_idx).cloned() else {
            self.status = Some((false, SharedString::from("Select a target connection")));
            cx.notify();
            return;
        };

        let src_table = self.source_table_input.read(cx).value().trim().to_string();
        let dst_table = self.target_table_input.read(cx).value().trim().to_string();
        let dst_db = self.target_db_input.read(cx).value().trim().to_string();
        if src_table.is_empty() || dst_table.is_empty() {
            self.status = Some((
                false,
                SharedString::from("Source and Target table names are required"),
            ));
            cx.notify();
            return;
        }

        let src_db = self.active_database.clone();
        let src_schema = self.active_schema.clone();
        let state = cx.global::<DbxCoreGlobal>().state.clone();

        self.running = true;
        self.status = None;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let select_sql = format!(
                "SELECT * FROM \"{}\" LIMIT 10000;",
                src_table.replace('"', "\"\"")
            );
            let res =
                execute_sql(&state, &src_conn_id, &src_db, src_schema.as_deref(), &select_sql, None, 10_000)
                    .await?;
            if res.columns.is_empty() {
                return Err("Source table returned no columns".to_string());
            }

            // Ensure target pool is registered
            state
                .configs
                .write()
                .await
                .insert(dst_conn.id.clone(), dst_conn.clone());
            let target_db_eff = if dst_db.is_empty() {
                dst_conn
                    .database
                    .clone()
                    .unwrap_or_else(|| "main".to_string())
            } else {
                dst_db
            };

            let col_defs = res
                .columns
                .iter()
                .map(|c| format!("\"{}\" TEXT", c.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(", ");
            let create_sql = format!(
                "CREATE TABLE IF NOT EXISTS \"{}\" ({col_defs});",
                dst_table.replace('"', "\"\"")
            );
            let _ = execute_sql(&state, &dst_conn.id, &target_db_eff, None, &create_sql, None, 100)
                .await?;

            let mut inserts = Vec::with_capacity(res.rows.len());
            for row in &res.rows {
                inserts.push(build_single_insert(&dst_table, &res.columns, row));
            }
            let affected =
                execute_dml_statements(&state, &dst_conn.id, &target_db_eff, None, &inserts)
                    .await?;
            Ok::<_, String>((res.rows.len(), affected, dst_conn.name, dst_table))
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((rows, affected, dst_name, dst_table))) => {
                let msg = format!(
                    "Transferred {rows} rows ({affected} written) → {dst_name}.{dst_table}"
                );
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.log_lines.push(msg.clone());
                    v.status = Some((true, SharedString::from(msg)));
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.log_lines.push(format!("TRANSFER ERROR: {err}"));
                    v.status = Some((false, SharedString::from(err)));
                    cx.notify();
                });
            }
            Err(err) => {
                let _ = this.update(cx, |v, cx| {
                    v.running = false;
                    v.status = Some((false, SharedString::from(err.to_string())));
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Render for DataTransferView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        let sub_tabs = [
            (TransferSubTab::Export, "Export (CSV / JSON / SQL / Excel)", DbxIcon::Download),
            (TransferSubTab::ImportSql, "Import & SQL Runner", DbxIcon::Upload),
            (TransferSubTab::CrossDbTransfer, "Cross-DB Transfer", DbxIcon::ArrowLeftRight),
            (TransferSubTab::DataGenerate, "Data Generator", DbxIcon::Play),
            (TransferSubTab::ModelGenerate, "Model Codegen", DbxIcon::Code),
        ];

        let mut header_tabs = h_flex()
            .px(px(12.0))
            .py(px(8.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border);

        for (idx, (tab, label, ic)) in sub_tabs.into_iter().enumerate() {
            let active = self.sub_tab == tab;
            header_tabs = header_tabs.child(
                h_flex()
                    .id(("xfer-subtab", idx))
                    .px(px(10.0))
                    .py(px(5.0))
                    .gap(px(6.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if active {
                        theme.accent
                    } else {
                        theme.bg_elevated
                    })
                    .text_xs()
                    .text_color(if active {
                        rgb(0xffffff)
                    } else {
                        theme.text_primary
                    })
                    .on_click(cx.listener(move |this, _ev, _window, cx| {
                        this.sub_tab = tab;
                        this.status = None;
                        cx.notify();
                    }))
                    .child(icon(
                        ic,
                        12.0,
                        if active {
                            rgb(0xffffff)
                        } else {
                            theme.text_secondary
                        },
                    ))
                    .child(label),
            );
        }

        let body: gpui::AnyElement = match self.sub_tab {
            TransferSubTab::Export => {
                let mut table_pills = h_flex().gap(px(6.0)).flex_wrap();
                for (idx, tbl) in self.tables.iter().take(30).enumerate() {
                    let sel = idx == self.selected_export_table;
                    table_pills = table_pills.child(
                        div()
                            .id(("exp-tbl", idx))
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if sel { theme.bg_selected } else { theme.bg_elevated })
                            .border_1()
                            .border_color(if sel { theme.border_focus } else { theme.border })
                            .text_xs()
                            .text_color(theme.text_primary)
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.selected_export_table = idx;
                                cx.notify();
                            }))
                            .child(tbl.name.clone()),
                    );
                }

                let formats = [
                    ExportFormat::ExcelXlsx,
                    ExportFormat::Csv,
                    ExportFormat::Json,
                    ExportFormat::SqlInserts,
                ];
                let mut fmt_pills = h_flex().gap(px(6.0));
                for (idx, fmt) in formats.into_iter().enumerate() {
                    let sel = self.export_format == fmt;
                    fmt_pills = fmt_pills.child(
                        div()
                            .id(("exp-fmt", idx))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if sel { theme.accent } else { theme.bg_elevated })
                            .text_xs()
                            .text_color(if sel { rgb(0xffffff) } else { theme.text_primary })
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.export_format = fmt;
                                cx.notify();
                            }))
                            .child(fmt.label()),
                    );
                }

                v_flex()
                    .gap(px(14.0))
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .child(format!("1. Select Source Table ({})", self.active_database)),
                            )
                            .child(table_pills),
                    )
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .child("2. Export Format (Excel uses native Rust dbx-formats xlsx_export)"),
                            )
                            .child(fmt_pills),
                    )
                    .child(
                        h_flex()
                            .gap(px(12.0))
                            .items_center()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child("Max Rows:"),
                            )
                            .child(div().w(px(150.0)).child(self.export_limit_input.clone()))
                            .child(
                                primary_button(
                                    "run-export",
                                    if self.running {
                                        "Exporting..."
                                    } else {
                                        "Choose File & Export"
                                    },
                                    &theme,
                                )
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    if !this.running {
                                        this.run_table_export(cx);
                                    }
                                })),
                            ),
                    )
                    .into_any_element()
            }

            TransferSubTab::ImportSql => v_flex()
                .gap(px(14.0))
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .child(
                            toolbar_button("pick-import-file", "Choose .sql / .csv / .json File", &theme)
                                .on_click(cx.listener(|this, _ev, _window, cx| {
                                    this.pick_import_file(cx);
                                })),
                        )
                        .when_some(self.picked_file.as_ref(), |el, p| {
                            el.child(badge(p.display().to_string(), &theme))
                        }),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child("Target Table (CSV/JSON only):"),
                        )
                        .child(div().w(px(260.0)).child(self.import_target_table.clone()))
                        .child(
                            primary_button(
                                "run-import-file",
                                if self.running {
                                    "Running..."
                                } else {
                                    "Run Import / Execute SQL"
                                },
                                &theme,
                            )
                            .on_click(cx.listener(|this, _ev, _window, cx| {
                                if !this.running {
                                    this.execute_import_or_sql_file(cx);
                                }
                            })),
                        ),
                )
                .when(!self.file_preview.is_empty(), |el| {
                    el.child(
                        div()
                            .p(px(10.0))
                            .rounded(px(6.0))
                            .bg(theme.bg_editor)
                            .border_1()
                            .border_color(theme.border)
                            .text_xs()
                            .font_family("Menlo")
                            .text_color(theme.text_primary)
                            .child(self.file_preview.clone()),
                    )
                })
                .into_any_element(),

            TransferSubTab::CrossDbTransfer => {
                let mut conn_pills = h_flex().gap(px(6.0)).flex_wrap();
                for (idx, conn) in self.connections.iter().enumerate() {
                    let sel = idx == self.target_conn_idx;
                    conn_pills = conn_pills.child(
                        div()
                            .id(("xfer-dst-conn", idx))
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if sel { theme.accent } else { theme.bg_elevated })
                            .text_xs()
                            .text_color(if sel { rgb(0xffffff) } else { theme.text_primary })
                            .on_click(cx.listener(move |this, _ev, _window, cx| {
                                this.target_conn_idx = idx;
                                cx.notify();
                            }))
                            .child(conn.name.clone()),
                    );
                }

                v_flex()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child("Transfer rows from the active connection directly into any target connection (auto-creates target table if missing)."),
                    )
                    .child(
                        v_flex()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_secondary)
                                    .child("Target Connection"),
                            )
                            .child(conn_pills),
                    )
                    .child(
                        h_flex()
                            .gap(px(12.0))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap(px(4.0))
                                    .child(div().text_xs().text_color(theme.text_muted).child("Source Table"))
                                    .child(self.source_table_input.clone()),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap(px(4.0))
                                    .child(div().text_xs().text_color(theme.text_muted).child("Target Database"))
                                    .child(self.target_db_input.clone()),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .gap(px(4.0))
                                    .child(div().text_xs().text_color(theme.text_muted).child("Target Table"))
                                    .child(self.target_table_input.clone()),
                            ),
                    )
                    .child(
                        primary_button(
                            "run-cross-transfer",
                            if self.running {
                                "Transferring..."
                            } else {
                                "Start Cross-DB Transfer"
                            },
                            &theme,
                        )
                        .on_click(cx.listener(|this, _ev, _window, cx| {
                            if !this.running {
                                this.run_cross_db_transfer(cx);
                            }
                        })),
                    )
                    .into_any_element()
            }
            TransferSubTab::DataGenerate => {
                let mut table_pills = h_flex().gap(px(6.0)).flex_wrap();
                for (idx, tbl) in self.tables.iter().take(30).enumerate() {
                    let sel = idx == self.selected_export_table;
                    table_pills = table_pills.child(
                        div()
                            .id(("gen-tbl", idx))
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if sel { theme.bg_selected } else { theme.bg_elevated })
                            .border_1()
                            .border_color(if sel { theme.border_focus } else { theme.border })
                            .text_xs()
                            .text_color(theme.text_primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_export_table = idx;
                                cx.notify();
                            }))
                            .child(tbl.name.clone()),
                    );
                }
                let copy_sql = self.gen_sql_preview.clone();
                v_flex()
                    .gap(px(12.0))
                    .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme.text_primary).child("Synthetic Test Data Generator"))
                    .child(table_pills)
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(div().w(px(180.0)).child(self.gen_rows_input.clone()))
                            .child(
                                toolbar_button("gen-preview-btn", "Preview SQL", &theme).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.load_columns_and_generate(false, cx);
                                    }),
                                ),
                            )
                            .child(
                                primary_button("gen-insert-btn", "Generate & Insert", &theme)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.load_columns_and_generate(true, cx);
                                    })),
                            )
                            .when(!self.gen_sql_preview.is_empty(), |el| {
                                el.child(
                                    toolbar_button("gen-copy-sql", "Copy SQL", &theme).on_click(
                                        cx.listener(move |_, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_sql.clone(),
                                            ));
                                        }),
                                    ),
                                )
                            }),
                    )
                    .when(!self.gen_sql_preview.is_empty(), |el| {
                        el.child(
                            div()
                                .p(px(10.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_editor)
                                .border_1()
                                .border_color(theme.border)
                                .font_family("Menlo")
                                .text_xs()
                                .text_color(theme.text_primary)
                                .child(
                                    self.gen_sql_preview
                                        .lines()
                                        .take(30)
                                        .collect::<Vec<_>>()
                                        .join("\n"),
                                ),
                        )
                    })
                    .into_any_element()
            }
            TransferSubTab::ModelGenerate => {
                let mut table_pills = h_flex().gap(px(6.0)).flex_wrap();
                for (idx, tbl) in self.tables.iter().take(30).enumerate() {
                    let sel = idx == self.selected_export_table;
                    table_pills = table_pills.child(
                        div()
                            .id(("mdl-tbl", idx))
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .bg(if sel { theme.bg_selected } else { theme.bg_elevated })
                            .border_1()
                            .border_color(if sel { theme.border_focus } else { theme.border })
                            .text_xs()
                            .text_color(theme.text_primary)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_export_table = idx;
                                this.load_columns_and_generate(false, cx);
                            }))
                            .child(tbl.name.clone()),
                    );
                }
                let langs = [
                    ModelLang::TypeScript,
                    ModelLang::Rust,
                    ModelLang::Go,
                    ModelLang::Python,
                    ModelLang::Java,
                ];
                let copy_code = self.model_code_preview.clone();
                v_flex()
                    .gap(px(12.0))
                    .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme.text_primary).child("Table-to-Model Code Generator"))
                    .child(table_pills)
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .children(langs.into_iter().map(|lang| {
                                let active = self.model_lang == lang;
                                div()
                                    .id(SharedString::from(format!("mdl-lang-{}", lang.label())))
                                    .px(px(9.0))
                                    .py(px(4.0))
                                    .rounded(theme.r_sm())
                                    .text_xs()
                                    .cursor_pointer()
                                    .bg(if active { theme.bg_selected } else { theme.bg_elevated })
                                    .text_color(if active { theme.accent } else { theme.text_secondary })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.model_lang = lang;
                                        if let Some(t) = this.tables.get(this.selected_export_table) {
                                            if !this.cached_columns.is_empty() {
                                                this.model_code_preview = generate_model_code(
                                                    &t.name,
                                                    &this.cached_columns,
                                                    lang,
                                                );
                                                cx.notify();
                                                return;
                                            }
                                        }
                                        this.load_columns_and_generate(false, cx);
                                    }))
                                    .child(lang.label())
                            }))
                            .child(
                                primary_button("mdl-gen-btn", "Generate Model", &theme).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.load_columns_and_generate(false, cx);
                                    }),
                                ),
                            )
                            .when(!self.model_code_preview.is_empty(), |el| {
                                el.child(
                                    toolbar_button("mdl-copy-btn", "Copy Code", &theme).on_click(
                                        cx.listener(move |_, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_code.clone(),
                                            ));
                                        }),
                                    ),
                                )
                            }),
                    )
                    .when(!self.model_code_preview.is_empty(), |el| {
                        el.child(
                            div()
                                .p(px(12.0))
                                .rounded(theme.r_sm())
                                .bg(theme.bg_editor)
                                .border_1()
                                .border_color(theme.border)
                                .font_family("Menlo")
                                .text_xs()
                                .text_color(theme.text_primary)
                                .child(self.model_code_preview.clone()),
                        )
                    })
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_app)
            .child(header_tabs)
            .child(
                div()
                    .id("xfer-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .p(px(20.0))
                    .child(
                        v_flex()
                            .max_w(px(900.0))
                            .gap(px(14.0))
                            .child(body)
                            .when_some(self.status.clone(), |el, (ok, msg)| {
                                el.child(
                                    div()
                                        .p(px(10.0))
                                        .rounded(px(6.0))
                                        .bg(if ok { theme.success_bg } else { theme.danger_bg })
                                        .text_xs()
                                        .text_color(if ok { theme.success } else { theme.danger })
                                        .child(msg),
                                )
                            })
                            .when(!self.log_lines.is_empty(), |el| {
                                el.child(
                                    v_flex()
                                        .p(px(10.0))
                                        .gap(px(4.0))
                                        .rounded(px(6.0))
                                        .bg(theme.bg_surface)
                                        .border_1()
                                        .border_color(theme.border)
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_secondary)
                                                .child("Activity Log"),
                                        )
                                        .children(self.log_lines.iter().rev().take(15).map(|line| {
                                            div()
                                                .text_xs()
                                                .font_family("Menlo")
                                                .text_color(theme.text_primary)
                                                .child(line.clone())
                                        })),
                                )
                            }),
                    ),
            )
    }
}

pub fn serialize_export_bytes(
    format: ExportFormat,
    table_name: &str,
    columns: &[String],
    rows: &[Vec<serde_json::Value>],
) -> Result<Vec<u8>, String> {
    match format {
        ExportFormat::ExcelXlsx => {
            let sheet = XlsxWorksheetData::new(
                Some(table_name.chars().take(31).collect()),
                columns.to_vec(),
                rows.to_vec(),
            );
            build_xlsx_workbook(&sheet)
        }
        ExportFormat::Csv => {
            let mut out = String::new();
            out.push_str(
                &columns
                    .iter()
                    .map(|c| csv_escape(c))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            out.push('\n');
            for row in rows {
                let line = row
                    .iter()
                    .map(|v| match v {
                        serde_json::Value::Null => String::new(),
                        serde_json::Value::String(s) => csv_escape(s),
                        other => csv_escape(&other.to_string()),
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                out.push_str(&line);
                out.push('\n');
            }
            Ok(out.into_bytes())
        }
        ExportFormat::Json => {
            let objs: Vec<serde_json::Map<String, serde_json::Value>> = rows
                .iter()
                .map(|row| {
                    columns
                        .iter()
                        .enumerate()
                        .map(|(i, c)| {
                            (
                                c.clone(),
                                row.get(i).cloned().unwrap_or(serde_json::Value::Null),
                            )
                        })
                        .collect()
                })
                .collect();
            serde_json::to_vec_pretty(&objs).map_err(|e| e.to_string())
        }
        ExportFormat::SqlInserts => {
            let mut out = String::new();
            for row in rows {
                out.push_str(&build_single_insert(table_name, columns, row));
                out.push('\n');
            }
            Ok(out.into_bytes())
        }
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn build_single_insert(table: &str, columns: &[String], row: &[serde_json::Value]) -> String {
    let cols = columns
        .iter()
        .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(", ");
    let vals = row
        .iter()
        .map(sql_literal_from_json)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "INSERT INTO \"{}\" ({cols}) VALUES ({vals});",
        table.replace('"', "\"\"")
    )
}

fn sql_literal_from_json(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "NULL".to_string(),
        serde_json::Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

pub fn split_sql_statements(script: &str) -> Vec<String> {
    let mut stmts = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut chars = script.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            in_single = !in_single;
            cur.push(ch);
        } else if ch == ';' && !in_single {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                stmts.push(format!("{trimmed};"));
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    let trimmed = cur.trim();
    if !trimmed.is_empty() {
        stmts.push(format!("{trimmed};"));
    }
    stmts
}

fn build_inserts_from_csv(table: &str, csv: &str) -> Result<Vec<String>, String> {
    let mut lines = csv.lines().filter(|l| !l.trim().is_empty());
    let header_line = lines.next().ok_or("CSV file is empty")?;
    let columns: Vec<String> = parse_csv_line(header_line);
    if columns.is_empty() {
        return Err("CSV header has no columns".to_string());
    }
    let mut stmts = Vec::new();
    for line in lines {
        let fields = parse_csv_line(line);
        let vals: Vec<serde_json::Value> = (0..columns.len())
            .map(|i| match fields.get(i) {
                Some(s) if !s.is_empty() => serde_json::Value::String(s.clone()),
                _ => serde_json::Value::Null,
            })
            .collect();
        stmts.push(build_single_insert(table, &columns, &vals));
    }
    Ok(stmts)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if c == ',' && !in_quotes {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    out.push(cur.trim().to_string());
    out
}

fn build_inserts_from_json(table: &str, raw: &str) -> Result<Vec<String>, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid JSON: {e}"))?;
    let arr = parsed
        .as_array()
        .ok_or("JSON import expects a top-level array of objects")?;
    let mut stmts = Vec::new();
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let cols: Vec<String> = obj.keys().cloned().collect();
        let vals: Vec<serde_json::Value> = cols.iter().map(|k| obj[k].clone()).collect();
        stmts.push(build_single_insert(table, &cols, &vals));
    }
    Ok(stmts)
}

pub fn generate_fake_inserts(
    table: &str,
    columns: &[ColumnInfo],
    count: usize,
) -> Vec<String> {
    let cols: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
    if cols.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 1..=count {
        let row: Vec<serde_json::Value> = columns
            .iter()
            .map(|c| {
                let dt = c.data_type.to_ascii_lowercase();
                let nm = c.name.to_ascii_lowercase();
                if dt.contains("bool") {
                    serde_json::json!(i % 2 == 0)
                } else if dt.contains("int") || dt.contains("serial") {
                    serde_json::json!(i as i64)
                } else if dt.contains("float")
                    || dt.contains("double")
                    || dt.contains("dec")
                    || dt.contains("num")
                    || dt.contains("real")
                {
                    serde_json::json!((i as f64) * 12.5)
                } else if nm.contains("email") {
                    serde_json::json!(format!("user{i}@example.com"))
                } else if dt.contains("date") || dt.contains("time") {
                    serde_json::json!(format!("2026-01-{:02}T10:00:00Z", ((i - 1) % 28) + 1))
                } else if dt.contains("json") {
                    serde_json::json!(format!("{{\"idx\":{i}}}"))
                } else {
                    serde_json::json!(format!("{}_{i}", c.name))
                }
            })
            .collect();
        out.push(build_single_insert(table, &cols, &row));
    }
    out
}

fn to_pascal_case(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chs = p.chars();
            match chs.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chs.as_str()),
                None => String::new(),
            }
        })
        .collect()
}

pub fn generate_model_code(table: &str, columns: &[ColumnInfo], lang: ModelLang) -> String {
    let type_name = to_pascal_case(table);
    let mut out = String::new();
    match lang {
        ModelLang::TypeScript => {
            out.push_str(&format!("export interface {type_name} {{\n"));
            for c in columns {
                let dt = c.data_type.to_ascii_lowercase();
                let ts = if dt.contains("bool") {
                    "boolean"
                } else if dt.contains("int")
                    || dt.contains("float")
                    || dt.contains("double")
                    || dt.contains("dec")
                    || dt.contains("num")
                    || dt.contains("real")
                {
                    "number"
                } else if dt.contains("json") {
                    "Record<string, unknown>"
                } else {
                    "string"
                };
                let opt = if c.is_nullable { " | null" } else { "" };
                out.push_str(&format!("  {}: {ts}{opt};\n", c.name));
            }
            out.push_str("}\n");
        }
        ModelLang::Rust => {
            out.push_str("#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]\n");
            out.push_str(&format!("pub struct {type_name} {{\n"));
            for c in columns {
                let dt = c.data_type.to_ascii_lowercase();
                let base = if dt.contains("bool") {
                    "bool"
                } else if dt.contains("bigint") {
                    "i64"
                } else if dt.contains("int") {
                    "i32"
                } else if dt.contains("float")
                    || dt.contains("double")
                    || dt.contains("dec")
                    || dt.contains("real")
                {
                    "f64"
                } else if dt.contains("json") {
                    "serde_json::Value"
                } else {
                    "String"
                };
                let ty = if c.is_nullable {
                    format!("Option<{base}>")
                } else {
                    base.to_string()
                };
                out.push_str(&format!("    pub {}: {ty},\n", c.name));
            }
            out.push_str("}\n");
        }
        ModelLang::Go => {
            out.push_str(&format!("type {type_name} struct {{\n"));
            for c in columns {
                let dt = c.data_type.to_ascii_lowercase();
                let base = if dt.contains("bool") {
                    "bool"
                } else if dt.contains("int") {
                    "int64"
                } else if dt.contains("float") || dt.contains("double") || dt.contains("dec") {
                    "float64"
                } else {
                    "string"
                };
                let ptr = if c.is_nullable { "*" } else { "" };
                out.push_str(&format!(
                    "\t{} {ptr}{base} `json:\"{}\" db:\"{}\"`\n",
                    to_pascal_case(&c.name),
                    c.name,
                    c.name
                ));
            }
            out.push_str("}\n");
        }
        ModelLang::Python => {
            out.push_str("from dataclasses import dataclass\nfrom typing import Optional, Any\n\n@dataclass\n");
            out.push_str(&format!("class {type_name}:\n"));
            for c in columns {
                let dt = c.data_type.to_ascii_lowercase();
                let base = if dt.contains("bool") {
                    "bool"
                } else if dt.contains("int") {
                    "int"
                } else if dt.contains("float") || dt.contains("double") || dt.contains("dec") {
                    "float"
                } else if dt.contains("json") {
                    "dict[str, Any]"
                } else {
                    "str"
                };
                let ty = if c.is_nullable {
                    format!("Optional[{base}] = None")
                } else {
                    base.to_string()
                };
                out.push_str(&format!("    {}: {ty}\n", c.name));
            }
        }
        ModelLang::Java => {
            out.push_str(&format!("public record {type_name}(\n"));
            for (i, c) in columns.iter().enumerate() {
                let dt = c.data_type.to_ascii_lowercase();
                let ty = if dt.contains("bool") {
                    "Boolean"
                } else if dt.contains("bigint") {
                    "Long"
                } else if dt.contains("int") {
                    "Integer"
                } else if dt.contains("float") || dt.contains("double") || dt.contains("dec") {
                    "Double"
                } else {
                    "String"
                };
                let comma = if i + 1 < columns.len() { "," } else { "" };
                out.push_str(&format!("    {ty} {}{comma}\n", c.name));
            }
            out.push_str(") {}\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_valid_xlsx_zip_and_parses_csv_sql() {
        let cols = vec!["id".to_string(), "name".to_string()];
        let rows = vec![vec![serde_json::json!(1), serde_json::json!("Alice")]];
        let xlsx = serialize_export_bytes(ExportFormat::ExcelXlsx, "users", &cols, &rows)
            .expect("xlsx build");
        assert!(xlsx.starts_with(b"PK"), "XLSX must be a valid ZIP archive");

        let csv = serialize_export_bytes(ExportFormat::Csv, "users", &cols, &rows).unwrap();
        let inserts = build_inserts_from_csv("users", &String::from_utf8(csv).unwrap()).unwrap();
        assert_eq!(inserts.len(), 1);
        assert!(inserts[0].contains("INSERT INTO \"users\""));
    }

    #[test]
    fn generates_fake_inserts_and_models() {
        let cols: Vec<ColumnInfo> = vec![
            serde_json::from_value(serde_json::json!({
                "name": "id",
                "data_type": "INTEGER",
                "is_nullable": false,
                "is_primary_key": true
            }))
            .unwrap(),
            serde_json::from_value(serde_json::json!({
                "name": "email",
                "data_type": "TEXT",
                "is_nullable": true,
                "is_primary_key": false
            }))
            .unwrap(),
        ];
        let stmts = generate_fake_inserts("user_profiles", &cols, 3);
        assert_eq!(stmts.len(), 3);
        assert!(stmts[0].contains("user1@example.com"));

        let ts = generate_model_code("user_profiles", &cols, ModelLang::TypeScript);
        assert!(ts.contains("export interface UserProfiles"));
        assert!(ts.contains("email: string | null;"));

        let rs = generate_model_code("user_profiles", &cols, ModelLang::Rust);
        assert!(rs.contains("pub struct UserProfiles"));
        assert!(rs.contains("pub email: Option<String>,"));
    }
}
