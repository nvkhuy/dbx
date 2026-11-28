use std::ops::Range;

use gpui::{FontStyle, FontWeight, HighlightStyle};

use crate::DbxTheme;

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
    "CAST", "FILTER", "IGNORE", "CONFLICT", "DO", "NOTHING",
];

pub const SQL_FUNCTIONS: &[&str] = &[
    "COUNT", "SUM", "AVG", "MIN", "MAX", "COALESCE", "NULLIF", "IFNULL", "CONCAT", "SUBSTR",
    "SUBSTRING", "LENGTH", "CHAR_LENGTH", "LOWER", "UPPER", "TRIM", "LTRIM", "RTRIM", "REPLACE",
    "ROUND", "FLOOR", "CEIL", "ABS", "MOD", "POWER", "NOW", "CURRENT_TIMESTAMP", "CURRENT_DATE",
    "DATE", "DATETIME", "STRFTIME", "EXTRACT", "DATE_TRUNC", "PRINTF", "ROW_NUMBER", "RANK",
    "DENSE_RANK", "LAG", "LEAD", "FIRST_VALUE", "LAST_VALUE", "JSON_EXTRACT", "JSON_OBJECT",
    "JSON_ARRAY", "GROUP_CONCAT", "STRING_AGG", "ARRAY_AGG",
];

pub const SQL_TYPES: &[&str] = &[
    "INT", "INTEGER", "BIGINT", "SMALLINT", "TINYINT", "SERIAL", "BIGSERIAL", "REAL", "FLOAT",
    "DOUBLE", "DECIMAL", "NUMERIC", "TEXT", "VARCHAR", "CHAR", "CHARACTER", "NVARCHAR", "CLOB",
    "BLOB", "BYTEA", "BOOL", "BOOLEAN", "TIMESTAMP", "TIMESTAMPTZ", "TIME", "INTERVAL", "JSON",
    "JSONB", "UUID", "XML",
];

/// Tokenize a single SQL line into GPUI `(Range<usize>, HighlightStyle)` spans for `StyledText`.
pub fn highlight_sql_line(line: &str, theme: &DbxTheme) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];

        // Single-line comment `-- ...`
        if b == b'-' && i + 1 < len && bytes[i + 1] == b'-' {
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

        // Block comment `/* ... */` (within a line)
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = if i + 1 < len { i + 2 } else { len };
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

        // Single-quoted string literal `'...'`
        if b == b'\'' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\'' {
                    i += 1;
                    if i < len && bytes[i] == b'\'' {
                        i += 1;
                        continue;
                    }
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

        // Quoted identifier `"..."` or `` `...` ``
        if b == b'"' || b == b'`' {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            spans.push((
                start..i,
                HighlightStyle {
                    color: Some(theme.sql_identifier.into()),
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
                        font_weight: Some(FontWeight::SEMIBOLD),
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

        // Advance by full UTF-8 character width so spans stay on valid char boundaries
        let ch_len = line[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        i += ch_len;
    }

    spans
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

/// Fast native SQL formatter for SQL clauses while preserving comments and string literals.
pub fn format_sql(sql: &str) -> String {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return String::new();
    }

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

    while i < len {
        let b = bytes[i];

        // Preserve `--` single-line comments intact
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

        // Preserve quoted literals/identifiers verbatim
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

        // Collapse whitespace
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

        // Semicolon breaks statements cleanly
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

        // Word token
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                i += 1;
            }
            let word = &trimmed[start..i];
            let upper = word.to_ascii_uppercase();

            // Don't break before JOIN if preceded by LEFT/RIGHT/INNER/OUTER/FULL/CROSS
            let prev_is_join_mod = upper == "JOIN"
                && ["LEFT ", "RIGHT ", "INNER ", "OUTER ", "FULL ", "CROSS "]
                    .iter()
                    .any(|p| out.ends_with(p));

            if CLAUSE_BREAKS.contains(&upper.as_str()) && !prev_is_join_mod {
                push_newline(&mut out, &mut at_line_start, &mut last_was_space);
                out.push_str(&upper);
            } else if CONTINUATION_INDENT.contains(&upper.as_str()) {
                push_newline(&mut out, &mut at_line_start, &mut last_was_space);
                out.push_str("  ");
                out.push_str(&upper);
            } else if SQL_KEYWORDS.contains(&upper.as_str()) {
                out.push_str(&upper);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_sql_keywords_strings_numbers_and_comments() {
        let theme = DbxTheme::dark();
        let sql = "SELECT COUNT(id) FROM users WHERE plan = 'pro' AND id > 42 -- active";
        let spans = highlight_sql_line(sql, &theme);
        assert!(spans.len() >= 8, "expected rich syntax spans, got {}", spans.len());
        let mut prev_end = 0;
        for (range, _) in &spans {
            assert!(range.start >= prev_end);
            assert!(range.end <= sql.len());
            assert!(sql.is_char_boundary(range.start));
            assert!(sql.is_char_boundary(range.end));
            prev_end = range.end;
        }
    }

    #[test]
    fn fuzzy_scorer_ranks_prefix_above_subsequence() {
        let exact = fuzzy_score("users", "users").unwrap();
        let prefix = fuzzy_score("use", "users").unwrap();
        let subseq = fuzzy_score("usr", "users_archive").unwrap();
        assert!(exact > prefix);
        assert!(prefix > subseq);
        assert!(fuzzy_score("xyz", "users").is_none());
    }

    #[test]
    fn formats_sql_clauses_cleanly() {
        let formatted = format_sql("select id, name from users where plan = 'pro' and id > 5 order by id desc limit 10;");
        assert!(formatted.contains("SELECT id, name\nFROM users\nWHERE plan = 'pro'\n  AND id > 5\nORDER BY id DESC\nLIMIT 10;"), "got:\n{formatted}");
    }
}
