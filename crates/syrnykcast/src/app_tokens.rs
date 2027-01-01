//! Tokens for the streamer's own programs, such as the RustTheater OBS plugin. The owner makes a
//! token in the admin page, sees it once and pastes it into the program. Only its SHA-256 hash is
//! stored, so a copy of the database does not reveal it. A token opens the `/api/v1/app/…` routes and
//! nothing else: it never acts as a signed-in person.
//!
//! What a token may do is its list of scopes. Every token has [`SCOPE_REWARDS`]. [`SCOPE_STREAM`]
//! lets the program read the stream address and key, to fill in OBS by itself; a program gets it
//! only when it asked for it while connecting and the owner approved that request.

use crate::app::{App, AppError};
use crate::crypto::{random_id, random_token, sha256_hex};
use rusqlite::OptionalExtension;
use serde::Serialize;
use syrnyk_bridge::now_ms;

use crate::rewards::RewardError;

/// Every token starts with this, so a leaked one is easy to recognise in logs and secret scanners.
pub const TOKEN_PREFIX: &str = "sca_";
/// Read and change rewards, follow and handle redemptions and channel events. Every token has it.
pub const SCOPE_REWARDS: &str = "rewards";
/// Read the WHIP address and the stream key (`GET /api/v1/app/stream`), so the program can set up
/// OBS without the owner copying them. The key lets anyone stream as the owner, hence its own scope.
pub const SCOPE_STREAM: &str = "stream";
/// Longest token name.
const MAX_NAME_CHARS: usize = 60;
/// `last_used_at` is written at most this often, so busy programs do not write on every request.
const LAST_USED_RESOLUTION_MS: i64 = 60_000;

/// A token as the owner sees it in the list. The token itself is never shown again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppToken {
    /// Identifier.
    pub id: String,
    /// What it is for, for example «RustTheater у OBS».
    pub name: String,
    /// What it may do.
    pub scopes: Vec<String>,
    /// Creation time, Unix milliseconds.
    pub created_at: i64,
    /// Last use, Unix milliseconds.
    pub last_used_at: Option<i64>,
}

/// Checks a name: one line, not empty, not too long.
///
/// # Errors
/// Returns a message for the owner.
pub fn clean_name(name: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "Назва токена — від 1 до {MAX_NAME_CHARS} символів."
        ));
    }
    Ok(name)
}

/// The scopes for a token from what a program asked for: always [`SCOPE_REWARDS`], and
/// [`SCOPE_STREAM`] only when asked. Anything unknown is dropped, so a program cannot invent rights.
#[must_use]
pub fn granted_scopes(asked: &[String]) -> Vec<String> {
    let mut scopes = vec![SCOPE_REWARDS.to_owned()];
    if asked.iter().any(|scope| scope == SCOPE_STREAM) {
        scopes.push(SCOPE_STREAM.to_owned());
    }
    scopes
}

/// Makes a token with these scopes. Returns its description and the token, which the caller shows
/// exactly once.
///
/// # Errors
/// Fails on database or randomness errors.
pub async fn create(
    app: &App,
    name: String,
    scopes: Vec<String>,
) -> Result<(AppToken, String), RewardError> {
    let token = format!("{TOKEN_PREFIX}{}", random_token()?);
    let row = AppToken {
        id: random_id()?,
        name,
        scopes,
        created_at: now_ms(),
        last_used_at: None,
    };
    let stored = (
        row.id.clone(),
        row.name.clone(),
        sha256_hex(token.as_bytes()),
        row.scopes.join(" "),
        row.created_at,
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO app_tokens (id, name, token_hash, scopes, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                stored,
            )
            .map(|_| ())
        })
        .await?;
    Ok((row, token))
}

/// Tokens that still work, newest first.
///
/// # Errors
/// Fails on database errors.
pub async fn list(app: &App) -> Result<Vec<AppToken>, RewardError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT id, name, scopes, created_at, last_used_at FROM app_tokens WHERE revoked_at IS NULL \
                 ORDER BY created_at DESC",
            )?;
            statement
                .query_map([], |row| {
                    Ok(AppToken {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        scopes: row
                            .get::<_, String>(2)?
                            .split_whitespace()
                            .map(str::to_owned)
                            .collect(),
                        created_at: row.get(3)?,
                        last_used_at: row.get(4)?,
                    })
                })?
                .collect()
        })
        .await?)
}

/// Whether any program holds a token of this site.
///
/// # Errors
/// Fails on database errors.
pub async fn any(app: &App) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(|db| {
            db.query_row(
                "SELECT EXISTS (SELECT 1 FROM app_tokens WHERE revoked_at IS NULL)",
                [],
                |row| row.get(0),
            )
        })
        .await?)
}

/// Stops a token from working. Returns false when there was no such working token.
///
/// # Errors
/// Fails on database errors.
pub async fn revoke(app: &App, id: String) -> Result<bool, RewardError> {
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "UPDATE app_tokens SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
                (id, now),
            )
        })
        .await?
        > 0)
}

/// Whether the token with this id still works, for a program connected for a long time.
///
/// # Errors
/// Fails on database errors.
pub async fn works(app: &App, id: String) -> Result<bool, RewardError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM app_tokens WHERE id = ?1 AND revoked_at IS NULL)",
                [id],
                |row| row.get(0),
            )
        })
        .await?)
}

/// The working token behind `presented`, if any. Comparing hashes in SQL is safe here: the stored
/// value is a hash of a 256-bit random token, so timing reveals nothing useful.
///
/// # Errors
/// Fails on database errors.
pub async fn verify(app: &App, presented: &str) -> Result<Option<AppToken>, RewardError> {
    if !presented.starts_with(TOKEN_PREFIX) {
        return Ok(None);
    }
    let hash = sha256_hex(presented.as_bytes());
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            let found = db
                .query_row(
                    "SELECT id, name, scopes, created_at, last_used_at FROM app_tokens \
                     WHERE token_hash = ?1 AND revoked_at IS NULL",
                    [&hash],
                    |row| {
                        Ok(AppToken {
                            id: row.get(0)?,
                            name: row.get(1)?,
                            scopes: row
                                .get::<_, String>(2)?
                                .split_whitespace()
                                .map(str::to_owned)
                                .collect(),
                            created_at: row.get(3)?,
                            last_used_at: row.get(4)?,
                        })
                    },
                )
                .optional()?;
            if let Some(token) = &found
                && token
                    .last_used_at
                    .is_none_or(|last| now - last >= LAST_USED_RESOLUTION_MS)
            {
                db.execute(
                    "UPDATE app_tokens SET last_used_at = ?2 WHERE id = ?1",
                    (&token.id, now),
                )?;
            }
            Ok(found)
        })
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_one_short_line() {
        assert_eq!(
            clean_name("  RustTheater \n у OBS ").as_deref(),
            Ok("RustTheater у OBS")
        );
        assert!(clean_name("   ").is_err());
        assert!(clean_name(&"я".repeat(MAX_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn a_program_gets_only_known_scopes_and_always_rewards() {
        assert_eq!(granted_scopes(&[]), [SCOPE_REWARDS]);
        assert_eq!(
            granted_scopes(&["stream".into(), "admin".into(), "rewards".into()]),
            [SCOPE_REWARDS, SCOPE_STREAM]
        );
        assert_eq!(granted_scopes(&["admin".into()]), [SCOPE_REWARDS]);
    }
}
