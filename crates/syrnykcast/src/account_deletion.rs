//! A person's account and everything the site keeps about them, removed at their own word or by the
//! owner. Tables that belong to a person go with the row in `people`; the rest is named here.
//!
//! While a ban or a timeout is in force the person cannot do it themselves: signing in again would
//! give a clean account. The owner can.

use crate::app::{App, AppError, ServerEvent};
use rusqlite::{OptionalExtension, params};
use syrnyk_bridge::now_ms;
use syrnyk_core::roles::BuiltinRole;

/// Tables with rows of a person that nothing removes together with the account.
const LOOSE: &[&str] = &[
    "login_flows",
    "proofs",
    "chat_tallies",
    "filter_catches",
    "kept_clips",
];

/// Why the account stays; the text is for the person.
#[derive(Debug, thiserror::Error)]
pub enum DeletionError {
    /// The name typed to confirm is another one.
    #[error("Впишіть своє ім'я на сайті точно так, як воно написане.")]
    Name,
    /// The owner's account holds the site.
    #[error("Обліковий запис власника видалити не можна: на ньому тримається сайт.")]
    Owner,
    /// A ban or a timeout is in force.
    #[error(
        "Поки діє блокування, видалити обліковий запис може лише власник каналу. Напишіть йому."
    )]
    Blocked,
    /// No such person.
    #[error("Такої людини на сайті немає.")]
    Missing,
    /// Internal failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

impl From<crate::db::DbError> for DeletionError {
    fn from(error: crate::db::DbError) -> Self {
        Self::Internal(error.into())
    }
}

/// Deletes the person's own account; `typed` is their name, typed to confirm.
///
/// # Errors
/// Fails when the name does not match, a ban is in force, or the database fails.
pub async fn delete_own(app: &App, person_id: &str, typed: &str) -> Result<(), DeletionError> {
    let id = person_id.to_owned();
    let name: Option<String> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT display_name FROM people WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    let name = name.ok_or(DeletionError::Missing)?;
    if typed.trim() != name.trim() {
        return Err(DeletionError::Name);
    }
    if crate::moderation::block_reason(app, person_id)
        .await?
        .is_some()
    {
        return Err(DeletionError::Blocked);
    }
    delete(app, person_id).await
}

/// Deletes an account with everything in it. Sanctions on the person's accounts at other platforms
/// stay, without the name, because they are those platforms' own.
///
/// # Errors
/// Fails for the owner's account, for an unknown person, or when the database fails.
pub async fn delete(app: &App, person_id: &str) -> Result<(), DeletionError> {
    let person = person_id.to_owned();
    let clips: Option<Vec<i64>> = app
        .db
        .run(move |db| {
            let is_owner: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM person_roles WHERE person_id = ?1 AND role_id = ?2)",
                (&person, BuiltinRole::Owner.id()),
                |row| row.get(0),
            )?;
            if is_owner {
                return Ok(None);
            }
            db.prepare("SELECT id FROM kept_clips WHERE person_id = ?1")?
                .query_map([&person], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()
                .map(Some)
        })
        .await?;
    for clip in clips.ok_or(DeletionError::Owner)? {
        crate::recordings::kept::discard(app, clip).await?;
    }
    crate::fluxer_community::release(app, person_id).await;
    let person = person_id.to_owned();
    let now = now_ms();
    let existed = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            transaction.execute(
                "DELETE FROM relay_copies WHERE source_id IN (SELECT id FROM messages WHERE person_id = ?1)",
                [&person],
            )?;
            // What others quoted from this person goes too.
            transaction.execute(
                "UPDATE messages SET reply_to = NULL, reply_author = NULL, reply_handle = NULL,
                   reply_excerpt = NULL
                 WHERE reply_to IN (SELECT id FROM messages WHERE person_id = ?1)",
                [&person],
            )?;
            transaction.execute(
                "DELETE FROM complaints WHERE message_id IN (SELECT id FROM messages WHERE person_id = ?1)",
                [&person],
            )?;
            transaction.execute("DELETE FROM messages WHERE person_id = ?1", [&person])?;
            for table in LOOSE {
                transaction.execute(
                    &format!("DELETE FROM {table} WHERE person_id = ?1"),
                    [&person],
                )?;
            }
            transaction.execute(
                "UPDATE sanctions SET person_id = NULL, display_name = ''
                 WHERE person_id = ?1 AND platform_user_id IS NOT NULL AND lifted_at IS NULL
                   AND (expires_at IS NULL OR expires_at > ?2)",
                params![person, now],
            )?;
            transaction.execute("DELETE FROM sanctions WHERE person_id = ?1", [&person])?;
            // The order stays in the channel's history, the name does not.
            transaction.execute(
                "UPDATE film_orders SET person_name = '' WHERE person_id = ?1",
                [&person],
            )?;
            let gone = transaction.execute("DELETE FROM people WHERE id = ?1", [&person])?;
            transaction.commit()?;
            Ok(gone > 0)
        })
        .await?;
    if !existed {
        return Err(DeletionError::Missing);
    }
    crate::sessions::changed(app, person_id);
    app.publish(ServerEvent::UserCleared {
        person_id: Some(person_id.to_owned()),
        author_id: None,
    });
    Ok(())
}
