//! A viewer's own look kept in their account, so it is the same on every device and in the app
//! (requirement В-164). The rules of what is kept are in `syrnyk_core::viewer_look`; the browser
//! keeps its own copy and asks for the account's when it may be newer.

use crate::app::{App, AppError};
use rusqlite::params;
use serde::Serialize;
use serde_json::{Map, Value};
use syrnyk_core::viewer_look::sanitize;

/// The look kept in an account.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeptLook {
    /// The settings; `None` before the first save.
    pub prefs: Option<Map<String, Value>>,
    /// Version of the kept copy: milliseconds, larger after every save.
    pub updated_at: i64,
}

/// The look kept in a person's account.
///
/// # Errors
/// Fails when the database fails.
pub async fn get(app: &App, person_id: String) -> Result<KeptLook, AppError> {
    let (text, updated_at): (String, i64) = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT viewer_look, viewer_look_at FROM people WHERE id = ?1",
                [person_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
        })
        .await?;
    // Saved copies were checked on the way in; checking again drops keys removed since.
    let prefs = serde_json::from_str::<Value>(&text)
        .ok()
        .map(|value| sanitize(&value));
    Ok(KeptLook { prefs, updated_at })
}

/// Checks and keeps a look; the version always grows, even if the clock went back.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(app: &App, person_id: String, prefs: &Value) -> Result<KeptLook, AppError> {
    let prefs = sanitize(prefs);
    let text = serde_json::to_string(&prefs)?;
    let now = syrnyk_bridge::now_ms();
    let updated_at: i64 = app
        .db
        .run(move |db| {
            db.query_row(
                "UPDATE people SET viewer_look = ?2, viewer_look_at = MAX(?3, viewer_look_at + 1)
                 WHERE id = ?1 RETURNING viewer_look_at",
                params![person_id, text, now],
                |row| row.get(0),
            )
        })
        .await?;
    Ok(KeptLook {
        prefs: Some(prefs),
        updated_at,
    })
}
