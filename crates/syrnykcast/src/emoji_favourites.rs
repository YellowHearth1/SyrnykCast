//! A viewer's favourite emoji kept in their account, so the emoji menu shows the same favourites on
//! every device (requirement В-196). The browser keeps its own copy and asks for the account's
//! when it may be newer, as it does for the look (`viewer_look`).

use crate::app::{App, AppError};
use rusqlite::params;
use serde::Serialize;
use serde_json::Value;

/// Most favourites, as in the emoji menu.
pub const MAX_FAVOURITES: usize = 200;
/// Longest key. A key is a streamer's emoji name or `u:` and a standard emoji; the longest standard
/// emoji is ten UTF-16 units.
pub const MAX_KEY_CHARS: usize = 64;

/// Favourites kept in an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeptFavourites {
    /// The keys, newest first; `None` before the first save.
    pub favourites: Option<Vec<String>>,
    /// Version of the kept copy: milliseconds, larger after every save.
    pub updated_at: i64,
}

/// Keeps only short text keys without control characters, each once, in the order given.
#[must_use]
pub fn sanitize(value: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let usable = !key.is_empty()
            && key.chars().count() <= MAX_KEY_CHARS
            && !key.chars().any(char::is_control);
        if usable && !out.iter().any(|kept| kept == key) {
            out.push(key.to_owned());
            if out.len() == MAX_FAVOURITES {
                break;
            }
        }
    }
    out
}

/// The favourites kept in a person's account.
///
/// # Errors
/// Fails when the database fails.
pub async fn get(app: &App, person_id: String) -> Result<KeptFavourites, AppError> {
    let (text, updated_at): (String, i64) = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT emoji_favourites, emoji_favourites_at FROM people WHERE id = ?1",
                [person_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
        })
        .await?;
    let favourites = serde_json::from_str::<Value>(&text)
        .ok()
        .map(|value| sanitize(&value));
    Ok(KeptFavourites {
        favourites,
        updated_at,
    })
}

/// Checks and keeps favourites; the version always grows, even if the clock went back.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(
    app: &App,
    person_id: String,
    favourites: &Value,
) -> Result<KeptFavourites, AppError> {
    let favourites = sanitize(favourites);
    let text = serde_json::to_string(&favourites)?;
    let now = syrnyk_bridge::now_ms();
    let updated_at: i64 = app
        .db
        .run(move |db| {
            db.query_row(
                "UPDATE people SET emoji_favourites = ?2,
                 emoji_favourites_at = MAX(?3, emoji_favourites_at + 1)
                 WHERE id = ?1 RETURNING emoji_favourites_at",
                params![person_id, text, now],
                |row| row.get(0),
            )
        })
        .await?;
    Ok(KeptFavourites {
        favourites: Some(favourites),
        updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_short_distinct_text_keys_are_kept_in_order() {
        let long = "x".repeat(MAX_KEY_CHARS + 1);
        let kept = sanitize(&json!([
            "u:🇺🇦",
            "Kappa",
            5,
            null,
            "",
            "Kappa",
            long,
            "bad\nkey",
            "u:👍🏽"
        ]));
        assert_eq!(kept, ["u:🇺🇦", "Kappa", "u:👍🏽"]);
        assert!(sanitize(&json!({"Kappa": true})).is_empty());
    }

    #[test]
    fn there_are_never_more_than_the_menu_holds() {
        let many: Vec<String> = (0..MAX_FAVOURITES + 50).map(|n| format!("e{n}")).collect();
        let kept = sanitize(&json!(many));
        assert_eq!(kept.len(), MAX_FAVOURITES);
        assert_eq!(kept[0], "e0");
    }
}
