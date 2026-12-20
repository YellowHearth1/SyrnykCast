//! «Поскаржитися» (requirement В-772): any signed-in viewer reports a message or a sticker, and
//! the complaint goes straight to the moderators.
//!
//! A complaint lands in the same queue as the messages the filters removed, so moderators decide
//! in one place with the same buttons: ban, timeout or dismiss. The message stays in chat until
//! they do. Several complaints about one message make one entry that lists who complained. Each
//! person complains about a message once and about [`MAX_PER_HOUR`] messages an hour, so the queue
//! cannot be flooded by one account.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::filter_queue::{CatchReason, KEEP_MS};
use crate::people::Viewer;
use rusqlite::{OptionalExtension, params};
use syrnyk_bridge::now_ms;

/// Most complaints one person sends in an hour.
pub const MAX_PER_HOUR: i64 = 10;
/// Names of reporters an entry lists; the rest are counted, not named.
const MAX_NAMES: usize = 20;
/// Longest text kept, as in the filter queue.
const MAX_TEXT_CHARS: usize = 600;
const HOUR_MS: i64 = 60 * 60 * 1_000;

/// Why a complaint was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ComplaintError {
    /// No such message, or it is already gone.
    #[error("Цього повідомлення вже немає в чаті.")]
    Gone,
    /// One's own message.
    #[error("На власне повідомлення скаржитися не можна.")]
    Own,
    /// Too many in the last hour.
    #[error("Забагато скарг за годину. Модератори вже бачать ваші попередні.")]
    TooMany,
}

/// What a complaint did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filed {
    /// A new complaint reached the moderators.
    New,
    /// This person had already complained about this message; nothing changed.
    Already,
}

/// The reported message as the database holds it.
struct Reported {
    platform: String,
    author_id: String,
    person_id: Option<String>,
    author_name: String,
    text: String,
    sticker: Option<String>,
}

/// Files `viewer`'s complaint about message `message_id`.
///
/// # Errors
/// Returns why the complaint was refused, or fails when the database or randomness fails.
pub async fn file(
    app: &App,
    viewer: &Viewer,
    message_id: String,
) -> Result<Result<Filed, ComplaintError>, AppError> {
    let entry_id = random_id()?;
    let reporter = viewer.id.clone();
    let reporter_name: String = viewer.display_name.chars().take(64).collect();
    let now = now_ms();
    let outcome = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let message = transaction
                .query_row(
                    "SELECT platform, author_id, person_id, author_name, text, sticker FROM messages
                     WHERE id = ?1 AND deleted_at IS NULL",
                    [&message_id],
                    |row| {
                        Ok(Reported {
                            platform: row.get(0)?,
                            author_id: row.get(1)?,
                            person_id: row.get(2)?,
                            author_name: row.get(3)?,
                            text: row.get(4)?,
                            sticker: row.get(5)?,
                        })
                    },
                )
                .optional()?;
            let Some(Reported {
                platform,
                author_id,
                person_id,
                author_name,
                text,
                sticker,
            }) = message
            else {
                return Ok(Err(ComplaintError::Gone));
            };
            if person_id.as_deref() == Some(reporter.as_str()) {
                return Ok(Err(ComplaintError::Own));
            }
            let known: bool = transaction
                .query_row(
                    "SELECT 1 FROM complaints WHERE message_id = ?1 AND reporter_id = ?2",
                    params![message_id, reporter],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if known {
                return Ok(Ok(None));
            }
            let recent: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM complaints WHERE reporter_id = ?1 AND created_at > ?2",
                params![reporter, now - HOUR_MS],
                |row| row.get(0),
            )?;
            if recent >= MAX_PER_HOUR {
                return Ok(Err(ComplaintError::TooMany));
            }
            transaction.execute(
                "DELETE FROM complaints WHERE created_at < ?1",
                [now.saturating_sub(KEEP_MS)],
            )?;
            transaction.execute(
                "INSERT INTO complaints (message_id, reporter_id, created_at) VALUES (?1, ?2, ?3)",
                params![message_id, reporter, now],
            )?;
            let open: Option<(String, String)> = transaction
                .query_row(
                    "SELECT id, rules FROM filter_catches
                     WHERE message_id = ?1 AND reason = ?2 AND decided_at IS NULL",
                    params![message_id, CatchReason::Complaint.as_str()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            if let Some((id, rules)) = open {
                let mut names: Vec<&str> = rules.split(',').filter(|name| !name.is_empty()).collect();
                // Names hold no commas, so the list reads back the way it was written.
                let name = reporter_name.replace(',', " ");
                if names.len() < MAX_NAMES {
                    names.push(&name);
                }
                transaction.execute(
                    "UPDATE filter_catches SET rules = ?2 WHERE id = ?1",
                    params![id, names.join(",")],
                )?;
            } else {
                // A sticker has no text of its own, so the entry names it.
                let sticker_name = sticker
                    .and_then(|sticker| serde_json::from_str::<serde_json::Value>(&sticker).ok())
                    .and_then(|sticker| sticker["name"].as_str().map(str::to_owned));
                let shown = match sticker_name {
                    Some(name) => format!("[наліпка «{name}»]"),
                    None => text,
                };
                let shown: String = shown.chars().take(MAX_TEXT_CHARS).collect();
                transaction.execute(
                    "INSERT INTO filter_catches (id, platform, account_id, person_id, author_name, text, reason, rules, action, caught_at, message_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'allow', ?9, ?10)",
                    params![
                        entry_id,
                        platform,
                        author_id,
                        person_id,
                        author_name,
                        shown,
                        CatchReason::Complaint.as_str(),
                        reporter_name.replace(',', " "),
                        now,
                        message_id
                    ],
                )?;
            }
            let open: u32 = transaction.query_row(
                "SELECT COUNT(*) FROM filter_catches WHERE decided_at IS NULL",
                [],
                |row| row.get(0),
            )?;
            transaction.commit()?;
            Ok(Ok(Some(open)))
        })
        .await?;
    Ok(match outcome {
        Ok(Some(open)) => {
            app.publish(ServerEvent::FilterQueue { open });
            Ok(Filed::New)
        }
        Ok(None) => Ok(Filed::Already),
        Err(error) => Err(error),
    })
}

/// Closes the open complaint about a message a moderator deleted by hand: the deletion is the
/// decision, so the entry does not wait in the queue.
///
/// # Errors
/// Fails when the database fails.
pub async fn settled_by_deletion(
    app: &App,
    actor: &str,
    message_id: String,
) -> Result<(), AppError> {
    let actor = actor.to_owned();
    let now = now_ms();
    let closed = app
        .db
        .run(move |db| {
            let closed = db.execute(
                "UPDATE filter_catches SET decided_at = ?3, decided_by = ?4, decision = 'deleted'
                 WHERE message_id = ?1 AND reason = ?2 AND decided_at IS NULL",
                params![message_id, CatchReason::Complaint.as_str(), now, actor],
            )?;
            let open: u32 = db.query_row(
                "SELECT COUNT(*) FROM filter_catches WHERE decided_at IS NULL",
                [],
                |row| row.get(0),
            )?;
            Ok((closed, open))
        })
        .await?;
    if closed.0 > 0 {
        app.publish(ServerEvent::FilterQueue { open: closed.1 });
    }
    Ok(())
}
