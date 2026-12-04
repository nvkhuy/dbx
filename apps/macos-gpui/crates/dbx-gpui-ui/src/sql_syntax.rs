use std::ops::Range;

use gpui::{FontStyle, FontWeight, HighlightStyle};

use crate::DbxTheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlDialect {
    Generic,
    Postgres,
    Mysql,
    Sqlite,
    SqlServer,
    ClickHouse,
    Elasticsearch,
    MongoShell,
}

pub const SQL_KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "OUTER", "CROSS",
    "ON", "USING", "GROUP", "BY", "HAVING", "ORDER", "ASC", "DESC", "NULLS", "FIRST", "LAST",
    "LIMIT", "OFFSET", "FETCH", "NEXT", "ROWS", "ONLY", "DISTINCT", "ALL", "AS", "AND", "OR",
    "NOT", "IN", "IS", "NULL", "TRUE", "FALSE", "BETWEEN", "LIKE", "ILIKE", "EXISTS", "CASE",
    "WHEN", "THEN", "ELSE", "END", "UNION", "INTERSECT", "EXCEPT", "WITH", "RECURSIVE",
    "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "MERGE", "RETURNING", "CREATE",
    "ALTER", "DROP", "TRUNCATE", "TABLE", "VIEW", "MATERIALIZED", "INDEX", "UNIQUE", "PRIMARY",
    "KEY", "FOREIGN", "REFERENCES", "CONSTRAINT", "DEFAULT", "CHECK", "IF", "REPLACE", "TEMP",
    "TEMPORARY", "SCHEMA", "DATABASE", "BEGIN", "COMMIT", "ROLLBACK", "TRANSACTION", "EXPLAIN",
    "ANALYZE", "VACUUM", "PRAGMA", "SHOW", "DESCRIBE", "USE", "OVER", "PARTITION", "WINDOW",
    "CAST", "FILTER", "IGNORE", "CONFLICT", "DO", "NOTHING", "TOP", "EXEC", "EXECUTE", "DECLARE",
    "FUNCTION", "PROCEDURE", "TRIGGER", "EVENT", "SEQUENCE", "ENGINE", "FINAL", "PREWHERE",
    "SAMPLE", "SETTINGS", "FORMAT", "GET", "POST", "PUT", "HEAD",
];

pub const SQL_FUNCTIONS: &[&str] = &[
    "COUNT", "SUM", "AVG", "MIN", "MAX", "COALESCE", "NULLIF", "IFNULL", "CONCAT", "CONCAT_WS",
    "SUBSTR", "SUBSTRING", "LENGTH", "CHAR_LENGTH", "LOWER", "UPPER", "TRIM", "LTRIM", "RTRIM",
    "REPLACE", "ROUND", "FLOOR", "CEIL", "CEILING", "ABS", "MOD", "POWER", "NOW", "GETDATE",
    "CURRENT_TIMESTAMP", "CURRENT_DATE", "DATE", "DATETIME", "STRFTIME", "EXTRACT", "DATE_TRUNC",
    "DATE_ADD", "DATE_SUB", "DATEDIFF", "TO_CHAR", "TO_DATE", "PRINTF", "ROW_NUMBER", "RANK",
    "DENSE_RANK", "NTILE", "LAG", "LEAD", "FIRST_VALUE", "LAST_VALUE", "JSON_EXTRACT",
    "JSON_OBJECT", "JSON_ARRAY", "JSONB_BUILD_OBJECT", "JSONB_AGG", "GROUP_CONCAT", "STRING_AGG",
    "ARRAY_AGG", "UNNEST", "GENERATE_SERIES", "SPLIT_PART", "REGEXP_MATCHES", "REGEXP_REPLACE",
    "MD5", "SHA256", "UUID", "GEN_RANDOM_UUID", "GREATEST", "LEAST", "IIF", "ISNULL",
    "TO_START_OF_DAY", "TO_YYYYMM", "UNIQ", "UNIQEXACT",
];

pub const SQL_TYPES: &[&str] = &[
    "INT", "INTEGER", "BIGINT", "SMALLINT", "TINYINT", "SERIAL", "BIGSERIAL", "REAL", "FLOAT",
    "DOUBLE", "DECIMAL", "NUMERIC", "TEXT", "VARCHAR", "CHAR", "CHARACTER", "NVARCHAR", "CLOB",
    "BLOB", "BYTEA", "VARBINARY", "BOOL", "BOOLEAN", "TIMESTAMP", "TIMESTAMPTZ", "DATETIME2",
    "TIME", "INTERVAL", "JSON", "JSONB", "UUID", "UNIQUEIDENTIFIER", "XML", "UINT8", "UINT16",
    "UINT32", "UINT64", "INT8", "INT16", "INT32", "INT64", "FLOAT32", "FLOAT64", "STRING",
    "LOWCARDINALITY", "NULLABLE", "ARRAY", "MAP", "TUPLE",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LexState {
    Normal,
    BlockComment,
    SingleString,
    DollarQuote,
}

/// Stateful multi-line dialect highlighter for SQL, Elasticsearch REST+JSON, and Mongo Shell.
pub fn highlight_sql_lines(
    lines: &[&str],
    dialect: SqlDialect,
    theme: &DbxTheme,
) -> Vec<Vec<(Range<usize>, HighlightStyle)>> {
    let mut state = LexState::Normal;
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let (spans, next_state) = highlight_line_with_state(line, dialect, theme, state);
        state = next_state;
        out.push(spans);
    }
    out
}

/// Tokenize a single SQL line into GPUI `(Range<usize>, HighlightStyle)` spans for `StyledText`.
pub fn highlight_sql_line(line: &str, theme: &DbxTheme) -> Vec<(Range<usize>, HighlightStyle)> {
    highlight_line_with_state(line, SqlDialect::Generic, theme, LexState::Normal).0
}

fn highlight_line_with_state(
    line: &str,
    dialect: SqlDialect,
    theme: &DbxTheme,
    mut state: LexState,
) -> (Vec<(Range<usize>, HighlightStyle)>, LexState) {
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        match state {
            LexState::BlockComment => {
                let start = i;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                if i + 1 < len {
                    i += 2;
                    state = LexState::Normal;
                } else {
                    i = len;
                }
                spans.push((
                    start..i,
                    HighlightStyle {
                        color: Some(theme.sql_comment.into()),
                        font_style: Some(FontStyle::Italic),
                        ..Default::default()
                    },
                ));
                continue;
            }
            LexState::SingleString => {
                let start = i;
                while i < len {
                    if bytes[i] == b'\'' {
                        i += 1;
                        if i < len && bytes[i] == b'\'' {
                            i += 1;
                            continue;
                        }
                        state = LexState::Normal;
                        break;
                    }
                    i += 1;
                }
                spans.push((
                    start..i,
                    HighlightStyle {
                        color: Some(theme.sql_string.into()),
                        ..Default::default()
                    },
                ));
                continue;
            }
            LexState::DollarQuote => {
                let start = i;
                while i + 1 < len && !(bytes[i] == b'$' && bytes[i + 1] == b'$') {
                    i += 1;
                }
                if i + 1 < len {
                    i += 2;
                    state = LexState::Normal;
                } else {
                    i = len;
                }
                spans.push((
                    start..i,
                    HighlightStyle {
                        color: Some(theme.sql_string.into()),
                        ..Default::default()
                    },
                ));
                continue;
            }
            LexState::Normal => {}
        }

        let b = bytes[i];

        // Single-line comments: `--`, MySQL `#`, MongoShell/ES `//`
        let is_dash_comment = b == b'-' && i + 1 < len && bytes[i + 1] == b'-';
        let is_hash_comment = b == b'#' && dialect == SqlDialect::Mysql;
        let is_slash_comment = b == b'/'
            && i + 1 < len
            && bytes[i + 1] == b'/'
            && matches!(dialect, SqlDialect::MongoShell | SqlDialect::Elasticsearch | SqlDialect::ClickHouse);
        if is_dash_comment || is_hash_comment || is_slash_comment {
            spans.push((
                i..len,
                HighlightStyle {
                    color: Some(theme.sql_comment.into()),
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
            ));
            break;
        }

        // Block comment `/* ... */` (multi-line aware)
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
                state = LexState::BlockComment;
            }
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(theme.sql_comment.into()),
                    font_style: Some(FontStyle::Italic),
                    ..Default::default()
                },
            ));
            continue;
        }

        // PostgreSQL `$$ ... $$` dollar-quoted string
        if b == b'$' && i + 1 < len && bytes[i + 1] == b'$' && dialect == SqlDialect::Postgres {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'$' && bytes[i + 1] == b'$') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
                state = LexState::DollarQuote;
            }
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(theme.sql_string.into()),
                    ..Default::default()
                },
            ));
            continue;
        }

        // Single-quoted string literal `'...'` (multi-line aware)
        if b == b'\'' {
            let start = i;
            i += 1;
            let mut closed = false;
            while i < len {
                if bytes[i] == b'\'' {
                    i += 1;
                    if i < len && bytes[i] == b'\'' {
                        i += 1;
                        continue;
                    }
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                state = LexState::SingleString;
            }
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(theme.sql_string.into()),
                    ..Default::default()
                },
            ));
            continue;
        }

        // Quoted identifier `"..."`, `` `...` ``, or SQL Server `[...]`
        if b == b'"' || b == b'`' || (b == b'[' && dialect == SqlDialect::SqlServer) {
            let end_quote = if b == b'[' { b']' } else { b };
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == end_quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let color = if dialect == SqlDialect::Elasticsearch && b == b'"' {
                theme.sql_string
            } else {
                theme.sql_identifier
            };
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(color.into()),
                    ..Default::default()
                },
            ));
            continue;
        }

        // SQL template parameters `:param`, `@var`, `${param}`
        if (b == b':' || b == b'@') && i + 1 < len && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'_') {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(theme.warning.into()),
                    font_weight: Some(FontWeight::MEDIUM),
                    ..Default::default()
                },
            ));
            continue;
        }

        // Number literal
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_') {
                i += 1;
            }
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(theme.sql_number.into()),
                    ..Default::default()
                },
            ));
            continue;
        }

        // Identifier / keyword / function / type
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                i += 1;
            }
            let word = &line[start..i];
            let upper = word.to_ascii_uppercase();
            if SQL_KEYWORDS.contains(&upper.as_str()) {
                spans.push((
                    start..i,
                    HighlightStyle {
                        color: Some(theme.sql_keyword.into()),
                        // CodeMirror themes bold keywords only where the theme says so.
                        font_weight: theme.editor.keyword_bold.then_some(FontWeight::BOLD),
                        ..Default::default()
                    },
                ));
            } else if SQL_FUNCTIONS.contains(&upper.as_str()) {
                spans.push((
                    start..i,
                    HighlightStyle {
                        color: Some(theme.sql_function.into()),
                        ..Default::default()
                    },
                ));
            } else if SQL_TYPES.contains(&upper.as_str()) {
                spans.push((
                    start..i,
                    HighlightStyle {
                        color: Some(theme.sql_type.into()),
                        ..Default::default()
                    },
                ));
            }
            continue;
        }

        // Operators
        if matches!(b, b'=' | b'<' | b'>' | b'!' | b'+' | b'-' | b'*' | b'/' | b'%' | b'|') {
            let start = i;
            i += 1;
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(theme.sql_operator.into()),
                    ..Default::default()
                },
            ));
            continue;
        }

        let ch_len = line[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i += ch_len;
    }

    (spans, state)
}

/// Fast fuzzy subsequence scorer (exact prefix > word boundary > consecutive chars).
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c = candidate.to_ascii_lowercase();
    if c == q {
        return Some(10_000);
    }
    if c.starts_with(&q) {
        return Some(5_000 - (c.len() as i32));
    }

    let q_chars: Vec<char> = q.chars().collect();
    let c_chars: Vec<char> = c.chars().collect();
    let mut qi = 0usize;
    let mut score = 0i32;
    let mut prev_match: Option<usize> = None;

    for (ci, &ch) in c_chars.iter().enumerate() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            score += 10;
            if let Some(prev) = prev_match {
                if ci == prev + 1 {
                    score += 15;
                }
            }
            if ci == 0 || matches!(c_chars[ci - 1], '_' | '.' | '-' | ' ') {
                score += 20;
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        Some(score - (c_chars.len() as i32))
    } else {
        None
    }
}

pub fn format_sql(sql: &str) -> String {
    format_sql_with_options(sql, true, 2)
}

/// Configurable SQL formatter honoring `sql_uppercase_keywords` and `sql_indent_spaces`.
pub fn format_sql_with_options(sql: &str, uppercase_keywords: bool, indent_spaces: u8) -> String {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let indent = " ".repeat((indent_spaces as usize).clamp(1, 8));
    let mut out = String::with_capacity(trimmed.len() + 32);
    let bytes = trimmed.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut at_line_start = true;
    let mut last_was_space = false;

    let push_newline = |out: &mut String, at_start: &mut bool, last_space: &mut bool| {
        while out.ends_with(' ') {
            out.pop();
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        *at_start = true;
        *last_space = false;
    };

    const CLAUSE_BREAKS: &[&str] = &[
        "SELECT", "FROM", "WHERE", "LEFT", "RIGHT", "INNER", "OUTER", "FULL", "CROSS", "JOIN",
        "GROUP", "HAVING", "ORDER", "LIMIT", "OFFSET", "UNION", "INTERSECT", "EXCEPT", "SET",
        "VALUES", "RETURNING",
    ];
    const CONTINUATION_INDENT: &[&str] = &["AND", "OR", "ON"];

    let case_kw = |upper: &str| -> String {
        if uppercase_keywords {
            upper.to_string()
        } else {
            upper.to_ascii_lowercase()
        }
    };

    while i < len {
        let b = bytes[i];

        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            if !at_line_start && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&trimmed[start..i]);
            out.push('\n');
            at_line_start = true;
            last_was_space = false;
            if i < len && bytes[i] == b'\n' {
                i += 1;
            }
            continue;
        }

        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < len { i + 2 } else { len };
            out.push_str(&trimmed[start..i]);
            at_line_start = false;
            last_was_space = false;
            continue;
        }

        if matches!(b, b'\'' | b'"' | b'`') {
            let q = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == q {
                    i += 1;
                    if q == b'\'' && i < len && bytes[i] == b'\'' {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            out.push_str(&trimmed[start..i]);
            at_line_start = false;
            last_was_space = false;
            continue;
        }

        if b.is_ascii_whitespace() {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if !at_line_start && !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
            continue;
        }

        if b == b';' {
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(';');
            out.push_str("\n\n");
            at_line_start = true;
            last_was_space = false;
            i += 1;
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                i += 1;
            }
            let word = &trimmed[start..i];
            let upper = word.to_ascii_uppercase();

            let out_upper_tail: String = out
                .chars()
                .rev()
                .take(8)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
                .to_ascii_uppercase();
            let prev_is_join_mod = upper == "JOIN"
                && ["LEFT ", "RIGHT ", "INNER ", "OUTER ", "FULL ", "CROSS "]
                    .iter()
                    .any(|p| out_upper_tail.ends_with(p));

            if CLAUSE_BREAKS.contains(&upper.as_str()) && !prev_is_join_mod {
                push_newline(&mut out, &mut at_line_start, &mut last_was_space);
                out.push_str(&case_kw(&upper));
            } else if CONTINUATION_INDENT.contains(&upper.as_str()) {
                push_newline(&mut out, &mut at_line_start, &mut last_was_space);
                out.push_str(&indent);
                out.push_str(&case_kw(&upper));
            } else if SQL_KEYWORDS.contains(&upper.as_str()) {
                out.push_str(&case_kw(&upper));
            } else {
                out.push_str(word);
            }
            at_line_start = false;
            last_was_space = false;
            continue;
        }

        let ch_len = trimmed[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        out.push_str(&trimmed[i..i + ch_len]);
        at_line_start = false;
        last_was_space = false;
        i += ch_len;
    }

    out.trim().to_string()
}

/// Collapse SQL whitespace to compact single-line form while preserving strings and comments.
pub fn compress_sql(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut last_space = true;

    while i < len {
        let b = bytes[i];
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if matches!(b, b'\'' | b'"' | b'`') {
            let q = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == q {
                    i += 1;
                    if q == b'\'' && i < len && bytes[i] == b'\'' {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            out.push_str(&sql[start..i]);
            last_space = false;
            continue;
        }
        if b.is_ascii_whitespace() {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if !last_space {
                out.push(' ');
                last_space = true;
            }
            continue;
        }
        let ch_len = sql[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        out.push_str(&sql[i..i + ch_len]);
        last_space = false;
        i += ch_len;
    }
    out.trim().to_string()
}

/// Re-case SQL keywords only (`a` / `A` toolbar toggle) without touching strings, identifiers, or formatting.
pub fn recase_sql_keywords(sql: &str, uppercase: bool) -> String {
    let mut out = String::with_capacity(sql.len());
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&sql[start..i]);
            continue;
        }
        if matches!(b, b'\'' | b'"' | b'`') {
            let q = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == q {
                    i += 1;
                    if q == b'\'' && i < len && bytes[i] == b'\'' {
                        i += 1;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            out.push_str(&sql[start..i]);
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                i += 1;
            }
            let word = &sql[start..i];
            let upper = word.to_ascii_uppercase();
            if SQL_KEYWORDS.contains(&upper.as_str()) {
                if uppercase {
                    out.push_str(&upper);
                } else {
                    out.push_str(&upper.to_ascii_lowercase());
                }
            } else {
                out.push_str(word);
            }
            continue;
        }
        let ch_len = sql[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        out.push_str(&sql[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Toggle `-- ` line comments across all lines intersecting `range`.
pub fn toggle_line_comments(text: &str, range: Range<usize>) -> (String, Range<usize>) {
    let start_line_pos = text[..range.start.min(text.len())]
        .rfind('\n')
        .map(|p| p + 1)
        .unwrap_or(0);
    let end_line_pos = text[range.end.min(text.len())..]
        .find('\n')
        .map(|off| range.end.min(text.len()) + off)
        .unwrap_or(text.len());
    let block = &text[start_line_pos..end_line_pos];
    let lines: Vec<&str> = block.split('\n').collect();
    let all_commented = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with("--"));

    let updated_lines: Vec<String> = lines
        .iter()
        .map(|l| {
            if all_commented {
                if let Some(pos) = l.find("-- ") {
                    format!("{}{}", &l[..pos], &l[pos + 3..])
                } else if let Some(pos) = l.find("--") {
                    format!("{}{}", &l[..pos], &l[pos + 2..])
                } else {
                    (*l).to_string()
                }
            } else {
                format!("-- {l}")
            }
        })
        .collect();

    let replacement = updated_lines.join("\n");
    let mut next = String::with_capacity(text.len() + 16);
    next.push_str(&text[..start_line_pos]);
    next.push_str(&replacement);
    next.push_str(&text[end_line_pos..]);
    let new_end = start_line_pos + replacement.len();
    (next, start_line_pos..new_end)
}

/// Toggle `/* ... */` block comment around `range`.
pub fn toggle_block_comment(text: &str, range: Range<usize>) -> (String, Range<usize>) {
    let start = range.start.min(text.len());
    let end = range.end.min(text.len());
    let selected = &text[start..end];
    let (replacement, new_range) = if selected.starts_with("/*") && selected.ends_with("*/") && selected.len() >= 4 {
        let inner = selected[2..selected.len() - 2].trim().to_string();
        let len = inner.len();
        (inner, start..start + len)
    } else {
        let wrapped = format!("/* {selected} */");
        let len = wrapped.len();
        (wrapped, start..start + len)
    };
    let mut next = String::with_capacity(text.len() + 8);
    next.push_str(&text[..start]);
    next.push_str(&replacement);
    next.push_str(&text[end..]);
    (next, new_range)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_multiline_block_comments() {
        let theme = DbxTheme::dark();
        let lines = &["SELECT /* start", "still comment */ 42"];
        let spans = highlight_sql_lines(lines, SqlDialect::Postgres, &theme);
        assert_eq!(spans.len(), 2);
        assert!(spans[1].len() >= 2);
    }

    #[test]
    fn recase_and_compress_preserve_literals() {
        let sql = "select 'select from' from users -- select\nwhere id = 1;";
        let recased = recase_sql_keywords(sql, true);
        assert!(recased.starts_with("SELECT 'select from' FROM users -- select"));
        let compressed = compress_sql("SELECT *\n  FROM users\nWHERE name = 'a  b';");
        assert_eq!(compressed, "SELECT * FROM users WHERE name = 'a  b';");
    }

    #[test]
    fn toggle_line_comments_roundtrips() {
        let src = "SELECT 1;\nSELECT 2;";
        let (commented, r) = toggle_line_comments(src, 0..src.len());
        assert_eq!(commented, "-- SELECT 1;\n-- SELECT 2;");
        let (uncommented, _) = toggle_line_comments(&commented, r);
        assert_eq!(uncommented, src);
    }
}
