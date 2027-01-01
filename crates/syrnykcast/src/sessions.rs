//! Where a person is signed in: the list they see, ending the other places, and telling open
//! connections that a sign-in or a person's rights changed.
//!
//! A page keeps its chat connection open for hours, so the session it came with is looked at again
//! whenever the person's sign-ins or roles change here, and now and then besides
//! (`http::chat::run_socket`): an ended session must not go on reading and writing the chat.

use crate::app::{App, AppError};
use crate::crypto::sha256_hex;
use serde::Serialize;
use syrnyk_bridge::now_ms;
use tokio::sync::broadcast;

/// Hex characters of a session's public id.
const ID_CHARS: usize = 16;

/// Changes an open connection may fall behind by before it looks at its own session to be sure.
const CHANGES_KEPT: usize = 64;

/// An open session as its person sees it. The site keeps no address and no browser name for it.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct OpenSession {
    /// Derived from the stored hash, so it opens nothing by itself.
    pub id: String,
    /// When the person signed in, Unix milliseconds.
    pub created_at: i64,
    /// When the session ends by itself, Unix milliseconds.
    pub expires_at: i64,
    /// The one that asks.
    pub current: bool,
}

/// The channel that names the people and the programs whose rights changed.
#[must_use]
pub fn change_channel() -> broadcast::Sender<String> {
    broadcast::channel(CHANGES_KEPT).0
}

/// Tells the open connections of a person, or of a program with a token, to look at their right to
/// be there again. Ids are random, so the two kinds never meet.
pub fn changed(app: &App, id: &str) {
    // Nobody listening is fine: then there is no open page of anyone signed in.
    let _ = app.rights_changed.send(id.to_owned());
}

/// A session's public id.
#[must_use]
pub fn public_id(token_hash: &str) -> String {
    sha256_hex(token_hash.as_bytes())[..ID_CHARS].to_owned()
}

/// The person's open sessions, the newest first. `current` is the hash of the one that asks.
///
/// # Errors
/// Fails on database errors.
pub async fn open(app: &App, person: &str, current: &str) -> Result<Vec<OpenSession>, AppError> {
    let (person, current) = (person.to_owned(), current.to_owned());
    Ok(app
        .db
        .run(move |db| {
            db.prepare(
                "SELECT token_hash, created_at, expires_at FROM sessions
                 WHERE person_id = ?1 AND expires_at > ?2 ORDER BY created_at DESC",
            )?
            .query_map((person, now_ms()), |row| {
                let hash: String = row.get(0)?;
                Ok(OpenSession {
                    id: public_id(&hash),
                    created_at: row.get(1)?,
                    expires_at: row.get(2)?,
                    current: hash == current,
                })
            })?
            .collect()
        })
        .await?)
}

/// Ends one session of the person by its public id; `false` when they have no such session.
///
/// # Errors
/// Fails on database errors.
pub async fn end_one(app: &App, person: &str, id: String) -> Result<bool, AppError> {
    let owned = person.to_owned();
    let ended = app
        .db
        .run(move |db| {
            let hashes = db
                .prepare("SELECT token_hash FROM sessions WHERE person_id = ?1")?
                .query_map([&owned], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            let Some(hash) = hashes.into_iter().find(|hash| public_id(hash) == id) else {
                return Ok(false);
            };
            db.execute(
                "DELETE FROM sessions WHERE person_id = ?1 AND token_hash = ?2",
                (owned, hash),
            )
            .map(|ended| ended > 0)
        })
        .await?;
    changed(app, person);
    Ok(ended)
}

/// Ends every session of the person but the one with the hash `keep`; tells how many ended.
///
/// # Errors
/// Fails on database errors.
pub async fn end_others(app: &App, person: &str, keep: &str) -> Result<usize, AppError> {
    let (owned, keep) = (person.to_owned(), keep.to_owned());
    let ended = app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM sessions WHERE person_id = ?1 AND token_hash <> ?2",
                (owned, keep),
            )
        })
        .await?;
    changed(app, person);
    Ok(ended)
}

/// Ends every session of the person, wherever they are signed in; tells how many ended.
///
/// # Errors
/// Fails on database errors.
pub async fn end_all(app: &App, person: &str) -> Result<usize, AppError> {
    // No session has an empty hash, so nothing is kept.
    end_others(app, person, "").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_id_is_neither_the_hash_nor_a_part_of_it() {
        let hash = sha256_hex(b"token");
        let id = public_id(&hash);
        assert_eq!(id.len(), ID_CHARS);
        assert!(!hash.contains(&id));
        assert_eq!(id, public_id(&hash));
    }
}
