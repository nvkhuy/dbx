use std::collections::HashMap;

use dbx_types::types::QueryResult;

use crate::{EditableTableContext, PendingCellValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridCopyFormat {
    Csv,
    Tsv,
    Json,
    JsonLines,
    Markdown,
    Html,
    SqlInsert,
    SqlInList,
}

impl GridCopyFormat {
    pub const ALL: &'static [Self] = &[
        Self::Csv,
        Self::Tsv,
        Self::Json,
        Self::JsonLines,
        Self::Markdown,
        Self::Html,
        Self::SqlInsert,
        Self::SqlInList,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Json => "JSON",
            Self::JsonLines => "JSON Lines",
            Self::Markdown => "Markdown",
            Self::Html => "HTML Table",
            Self::SqlInsert => "SQL INSERT",
            Self::SqlInList => "SQL IN (...)",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Json => "json",
            Self::JsonLines => "jsonl",
            Self::Markdown => "md",
            Self::Html => "html",
            Self::SqlInsert | Self::SqlInList => "sql",
        }
    }
}

/// Dialect-aware SQL identifier quoting matching `v1` (`postgres`/`sqlite`/`clickhouse` -> `"..."`,
/// `mysql`/`mariadb` -> `` `...` ``, `sqlserver` -> `[...]`).
pub fn quote_ident_for_dialect(name: &str, dialect: &str) -> String {
    match dialect.trim().to_ascii_lowercase().as_str() {
        "mysql" | "mariadb" => format!("`{}`", name.replace('`', "``")),
        "sqlserver" | "mssql" => format!("[{}]", name.replace(']', "]]")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

/// Only PostgreSQL uses `::jsonb`, `::json`, `::uuid`, `::timestamptz` type cast suffixes.
pub fn sql_type_cast_suffix(col_type: Option<&str>, dialect: &str) -> &'static str {
    if !dialect.eq_ignore_ascii_case("postgres") && !dialect.eq_ignore_ascii_case("postgresql") {
        return "";
    }
    match col_type.map(|t| t.trim().to_ascii_lowercase()).as_deref() {
        Some("jsonb") => "::jsonb",
        Some("json") => "::json",
        Some("uuid") => "::uuid",
        Some("timestamptz") | Some("timestamp with time zone") => "::timestamptz",
        _ => "",
    }
}

pub fn format_json_sql_literal(
    value: &serde_json::Value,
    col_type: Option<&str>,
    dialect: &str,
) -> String {
    let cast = sql_type_cast_suffix(col_type, dialect);
    match value {
        serde_json::Value::Null => "NULL".to_string(),
        serde_json::Value::Bool(b) => {
            if dialect.eq_ignore_ascii_case("sqlserver") || dialect.eq_ignore_ascii_case("mssql") {
                if *b { "1" } else { "0" }.to_string()
            } else if *b {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => format!("'{}'{cast}", s.replace('\'', "''")),
        other => format!("'{}'{cast}", other.to_string().replace('\'', "''")),
    }
}

pub fn format_pending_sql_literal(
    pending: &PendingCellValue,
    original: Option<&serde_json::Value>,
    col_type: Option<&str>,
    dialect: &str,
) -> String {
    let cast = sql_type_cast_suffix(col_type, dialect);
    let numeric_type = col_type
        .map(|t| {
            let l = t.to_ascii_lowercase();
            l.contains("int")
                || l.contains("num")
                || l.contains("dec")
                || l.contains("float")
                || l.contains("real")
                || l.contains("double")
        })
        .unwrap_or(false);

    match pending {
        PendingCellValue::Null => "NULL".to_string(),
        PendingCellValue::Text(s) => {
            if cast.is_empty()
                && (numeric_type || matches!(original, Some(serde_json::Value::Number(_))))
                && (s.trim().parse::<i64>().is_ok() || s.trim().parse::<f64>().is_ok())
            {
                s.trim().to_string()
            } else {
                format!("'{}'{cast}", s.replace('\'', "''"))
            }
        }
    }
}

pub fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn tsv_escape(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn export_rows_formatted(
    result: &QueryResult,
    row_indices: &[usize],
    col_indices: &[usize],
    staged_edits: &HashMap<(usize, usize), PendingCellValue>,
    edit_ctx: &EditableTableContext,
    format: GridCopyFormat,
) -> String {
    let cell_text = |r: usize, c: usize| -> String {
        match staged_edits.get(&(r, c)) {
            Some(PendingCellValue::Null) => "NULL".to_string(),
            Some(PendingCellValue::Text(s)) => s.clone(),
            None => match result.rows.get(r).and_then(|row| row.get(c)) {
                None | Some(serde_json::Value::Null) => "NULL".to_string(),
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
            },
        }
    };

    let cell_json = |r: usize, c: usize| -> serde_json::Value {
        match staged_edits.get(&(r, c)) {
            Some(PendingCellValue::Null) => serde_json::Value::Null,
            Some(PendingCellValue::Text(s)) => serde_json::Value::String(s.clone()),
            None => result
                .rows
                .get(r)
                .and_then(|row| row.get(c))
                .cloned()
                .unwrap_or(serde_json::Value::Null),
        }
    };

    let dialect = edit_ctx.dialect.as_str();
    match format {
        GridCopyFormat::Csv => {
            let mut out = String::new();
            let header = col_indices
                .iter()
                .filter_map(|&c| result.columns.get(c))
                .map(|c| csv_escape(c))
                .collect::<Vec<_>>()
                .join(",");
            out.push_str(&header);
            out.push('\n');
            for &r in row_indices {
                let line = col_indices
                    .iter()
                    .map(|&c| csv_escape(&cell_text(r, c)))
                    .collect::<Vec<_>>()
                    .join(",");
                out.push_str(&line);
                out.push('\n');
            }
            out
        }
        GridCopyFormat::Tsv => {
            let mut out = String::new();
            let header = col_indices
                .iter()
                .filter_map(|&c| result.columns.get(c))
                .map(|c| tsv_escape(c))
                .collect::<Vec<_>>()
                .join("\t");
            out.push_str(&header);
            out.push('\n');
            for &r in row_indices {
                let line = col_indices
                    .iter()
                    .map(|&c| tsv_escape(&cell_text(r, c)))
                    .collect::<Vec<_>>()
                    .join("\t");
                out.push_str(&line);
                out.push('\n');
            }
            out
        }
        GridCopyFormat::Json => {
            let rows: Vec<serde_json::Map<String, serde_json::Value>> = row_indices
                .iter()
                .map(|&r| {
                    let mut obj = serde_json::Map::new();
                    for &c in col_indices {
                        if let Some(name) = result.columns.get(c) {
                            obj.insert(name.clone(), cell_json(r, c));
                        }
                    }
                    obj
                })
                .collect();
            serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".to_string())
        }
        GridCopyFormat::JsonLines => {
            let mut out = String::new();
            for &r in row_indices {
                let mut obj = serde_json::Map::new();
                for &c in col_indices {
                    if let Some(name) = result.columns.get(c) {
                        obj.insert(name.clone(), cell_json(r, c));
                    }
                }
                if let Ok(line) = serde_json::to_string(&obj) {
                    out.push_str(&line);
                    out.push('\n');
                }
            }
            out
        }
        GridCopyFormat::Markdown => {
            let mut out = String::new();
            let headers: Vec<&str> = col_indices
                .iter()
                .filter_map(|&c| result.columns.get(c).map(String::as_str))
                .collect();
            out.push_str("| ");
            out.push_str(&headers.join(" | "));
            out.push_str(" |\n| ");
            out.push_str(&headers.iter().map(|_| "---").collect::<Vec<_>>().join(" | "));
            out.push_str(" |\n");
            for &r in row_indices {
                let vals: Vec<String> = col_indices
                    .iter()
                    .map(|&c| cell_text(r, c).replace('|', "\\|").replace(['\n', '\r'], " "))
                    .collect();
                out.push_str("| ");
                out.push_str(&vals.join(" | "));
                out.push_str(" |\n");
            }
            out
        }
        GridCopyFormat::Html => {
            let mut out = String::from("<table>\n<thead><tr>");
            for &c in col_indices {
                if let Some(name) = result.columns.get(c) {
                    out.push_str(&format!("<th>{}</th>", html_escape(name)));
                }
            }
            out.push_str("</tr></thead>\n<tbody>\n");
            for &r in row_indices {
                out.push_str("<tr>");
                for &c in col_indices {
                    out.push_str(&format!("<td>{}</td>", html_escape(&cell_text(r, c))));
                }
                out.push_str("</tr>\n");
            }
            out.push_str("</tbody>\n</table>\n");
            out
        }
        GridCopyFormat::SqlInsert => {
            let table = edit_ctx.table_name.as_deref().unwrap_or("table_name");
            let table_ident = match edit_ctx.schema.as_deref() {
                Some(s) if !s.is_empty() && s != "main" => {
                    format!(
                        "{}.{}",
                        quote_ident_for_dialect(s, dialect),
                        quote_ident_for_dialect(table, dialect)
                    )
                }
                _ => quote_ident_for_dialect(table, dialect),
            };
            let cols_sql = col_indices
                .iter()
                .filter_map(|&c| result.columns.get(c))
                .map(|c| quote_ident_for_dialect(c, dialect))
                .collect::<Vec<_>>()
                .join(", ");
            let mut out = String::new();
            for &r in row_indices {
                let vals_sql = col_indices
                    .iter()
                    .map(|&c| {
                        let col_type = result.column_types.get(c).map(String::as_str);
                        let val = cell_json(r, c);
                        format_json_sql_literal(&val, col_type, dialect)
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!(
                    "INSERT INTO {table_ident} ({cols_sql}) VALUES ({vals_sql});\n"
                ));
            }
            out
        }
        GridCopyFormat::SqlInList => {
            let col = col_indices.first().copied().unwrap_or(0);
            let col_type = result.column_types.get(col).map(String::as_str);
            let vals: Vec<String> = row_indices
                .iter()
                .map(|&r| format_json_sql_literal(&cell_json(r, col), col_type, dialect))
                .collect();
            format!("IN ({})", vals.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialect_quoting_and_casts_match_engine() {
        assert_eq!(quote_ident_for_dialect("users", "postgres"), "\"users\"");
        assert_eq!(quote_ident_for_dialect("users", "mysql"), "`users`");
        assert_eq!(quote_ident_for_dialect("users", "sqlserver"), "[users]");
        assert_eq!(sql_type_cast_suffix(Some("jsonb"), "postgres"), "::jsonb");
        assert_eq!(sql_type_cast_suffix(Some("jsonb"), "mysql"), "");
        assert_eq!(sql_type_cast_suffix(Some("json"), "sqlite"), "");
    }
}
