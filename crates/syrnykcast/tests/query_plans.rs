//! No statement of the server reads a whole table that grows with the chat.
//!
//! One connection writes for the whole site, so a ban that looks through a million messages stops
//! the chat of everyone. This reads every SQL statement out of the source, asks SQLite how it would
//! run it, and names the ones that go through all rows of a table that never stops growing.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Tables with a row for every message, event or payment.
const GROWING: &[&str] = &[
    "messages",
    "relay_copies",
    "sanctions",
    "redemptions",
    "wallet_entries",
    "audit",
    "media_requests",
    "chat_tallies",
];

/// Indexes that are short, or whose order lets a statement with a limit stop early.
const SHORT_WALKS: &[&str] = &[
    "messages_time",
    "messages_notices",
    "messages_sticker",
    "messages_clip",
    "redemptions_time",
];

/// Statements that may go through everything, each with the reason.
const ALLOWED: &[(&str, &str)] = &[
    (
        "FROM sanctions WHERE lifted_at IS NULL AND (expires_at IS NULL OR expires_at > ?1) ORDER BY created_at DESC",
        "the list a moderator opens by hand",
    ),
    (
        "SELECT reward_title, COUNT(*) AS n, SUM(cost)",
        "the streamer's statistics, on the connection that only reads",
    ),
];

/// The string literals of a Rust file with the line each begins on.
fn literals(source: &str) -> Vec<(usize, String)> {
    let chars: Vec<char> = source.chars().collect();
    let (mut at, mut line, mut found) = (0, 1, Vec::new());
    let starts = |at: usize, text: &str| {
        text.chars()
            .enumerate()
            .all(|(i, c)| chars.get(at + i) == Some(&c))
    };
    while at < chars.len() {
        match chars[at] {
            '\n' => line += 1,
            '/' if starts(at, "//") => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
                continue;
            }
            // A character such as '"' is not the start of a string.
            '\'' if starts(at + 2, "'") => at += 2,
            '\'' if starts(at + 1, "\\") && starts(at + 3, "'") => at += 3,
            'r' if starts(at, "r#\"") => {
                let (from, began) = (at + 3, line);
                at = from;
                while at < chars.len() && !starts(at, "\"#") {
                    line += usize::from(chars[at] == '\n');
                    at += 1;
                }
                found.push((began, chars[from..at].iter().collect()));
                at += 1;
            }
            '"' => {
                let (mut text, began) = (String::new(), line);
                at += 1;
                while at < chars.len() && chars[at] != '"' {
                    if chars[at] == '\\' {
                        at += 1;
                        match chars[at] {
                            // The rest of the line break and the indent are not in the string.
                            '\n' => {
                                line += 1;
                                while chars[at + 1].is_whitespace() {
                                    at += 1;
                                    line += usize::from(chars[at] == '\n');
                                }
                            }
                            'n' => text.push('\n'),
                            other => text.push(other),
                        }
                    } else {
                        line += usize::from(chars[at] == '\n');
                        text.push(chars[at]);
                    }
                    at += 1;
                }
                found.push((began, text));
            }
            _ => {}
        }
        at += 1;
    }
    found
}

/// `const NAME: &str = "…"` and `const NAME: u32 = 500` of a file, for the `{NAME}` in its SQL.
fn constants(source: &str) -> HashMap<String, String> {
    let mut known = HashMap::new();
    for declared in source.split("const ").skip(1) {
        let Some((name, rest)) = declared.split_once(':') else {
            continue;
        };
        let Some((kind, value)) = rest.split_once('=') else {
            continue;
        };
        if !name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
        {
            continue;
        }
        if kind.trim() == "&str" {
            let end = value.find(";\n").map_or(value, |end| &value[..=end]);
            if let Some((_, text)) = literals(end).into_iter().next() {
                known.insert(name.to_owned(), text);
            }
        } else if let Some((number, _)) = value.split_once(';') {
            let number = number.trim().replace('_', "");
            if number.parse::<i64>().is_ok() {
                known.insert(name.to_owned(), number);
            }
        }
    }
    known
}

fn files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            found.push(path);
        }
    }
}

/// The growing table a line of the plan goes through from end to end, if it does.
fn walked<'a>(step: &str, sql: &str, tables: &[&'a str]) -> Option<&'a str> {
    let scanned = step.strip_prefix("SCAN ")?;
    if SHORT_WALKS.iter().any(|index| scanned.contains(index)) {
        return None;
    }
    let name = scanned.split(' ').next()?;
    tables.iter().copied().find(|table| {
        // The plan names an alias where the statement gives one: `messages m`.
        name == *table
            || sql.contains(&format!("{table} {name} "))
            || sql.contains(&format!("{table} AS {name} "))
    })
}

#[tokio::test]
async fn no_statement_reads_everything_ever_written() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = Vec::new();
    files(&source, &mut paths);
    paths.sort();
    let mut statements = Vec::new();
    for path in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        // The tests of a module come last in it and may count whatever they like.
        let code = text.split("#[cfg(test)]\nmod ").next().unwrap();
        let code = code.split("#[cfg(test)]\n#[allow").next().unwrap();
        let known = constants(code);
        for (line, literal) in literals(code) {
            // The beginning that several statements share is looked at with the rest of each.
            let shared = known
                .iter()
                .any(|(name, value)| *value == literal && code.contains(&format!("{{{name}}}")));
            let mut sql = literal;
            for (name, value) in &known {
                sql = sql.replace(&format!("{{{name}}}"), value);
            }
            let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ") + " ";
            let begins = ["SELECT ", "UPDATE ", "DELETE ", "WITH ", "INSERT "];
            if shared || !begins.iter().any(|word| sql.starts_with(word)) {
                continue;
            }
            let place = path.strip_prefix(&source).unwrap().display();
            statements.push((format!("{place}:{line}"), sql));
        }
    }
    assert!(
        statements.len() > 500,
        "only {} statements found",
        statements.len()
    );

    let folder = std::env::temp_dir().join(format!("syrnyk-plans-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let db = syrnykcast::db::Db::open(&folder.join("plans.db")).unwrap();
    let (explained, slow) = db
        .run(move |db| {
            let (mut explained, mut slow) = (0, Vec::new());
            for (place, sql) in statements {
                // A part of a statement, or one whose table is chosen while it runs.
                let Ok(mut statement) = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}")) else {
                    continue;
                };
                explained += 1;
                if ALLOWED.iter().any(|(part, _)| sql.contains(part)) {
                    continue;
                }
                let steps = statement
                    .raw_query()
                    .mapped(|row| row.get::<_, String>(3))
                    .collect::<Result<Vec<_>, _>>()?;
                for step in steps {
                    if let Some(table) = walked(&step, &sql, GROWING) {
                        slow.push(format!("{place} reads all of {table} ({step}):\n  {sql}"));
                    }
                }
            }
            Ok((explained, slow))
        })
        .await
        .unwrap();
    drop(db);
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(
        explained > 450,
        "only {explained} statements were understood"
    );
    assert!(slow.is_empty(), "{}", slow.join("\n\n"));
}
