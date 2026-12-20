//! Stickers and packs that moderators banned (requirement В-771).
//!
//! A moderator bans one sticker or the whole subscriber's pack it came from, straight from the
//! chat. The ban keeps the hashes of the files, so the same pictures under another name or in
//! another pack stay banned, and it outlives the pack. A banned picture is not sent, not added to
//! a pack, and stickers already in the chat show «Наліпку заборонено» in its place. Every ban goes
//! to the moderation journal and can be lifted from the list «Заборонені набори».
//!
//! There is no automatic recognition of what a picture shows: people decide.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::Sticker;

/// Longest reason, in characters.
pub const MAX_REASON_CHARS: usize = 200;

/// SQL that is true for a pack `p` nobody banned; for queries of shared packs.
pub(crate) const PACK_NOT_BANNED: &str =
    "NOT EXISTS (SELECT 1 FROM sticker_bans b WHERE b.kind = 'pack' AND b.pack_id = p.id)";

/// What a ban covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BanKind {
    /// A subscriber's pack and every picture it held.
    Pack,
    /// One picture.
    Sticker,
}

impl BanKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pack => "pack",
            Self::Sticker => "sticker",
        }
    }

    fn parse(text: &str) -> Self {
        if text == "pack" {
            Self::Pack
        } else {
            Self::Sticker
        }
    }
}

/// One ban, for the list «Заборонені набори».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ban {
    /// Id, to lift it.
    pub id: String,
    /// What it covers.
    pub kind: BanKind,
    /// Name of the pack or the sticker when it was banned.
    pub name: String,
    /// Why, in the moderator's words; may be empty.
    pub reason: String,
    /// Who banned it.
    pub actor: String,
    /// When, ms.
    pub created_at: i64,
    /// Pictures the ban covers.
    pub files: i64,
}

/// Why a ban was refused.
#[derive(Debug, thiserror::Error)]
pub enum BanError {
    /// No such message, or it holds no sticker.
    #[error("У цьому повідомленні немає наліпки.")]
    NoSticker,
    /// The whole pack was asked for, but the sticker is not from a subscriber's pack.
    #[error("Ця наліпка не з пакунка передплатника. Заборонити можна лише її саму.")]
    NoPack,
    /// The reason is too long.
    #[error("Причина — не довше {MAX_REASON_CHARS} знаків.")]
    Reason,
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for BanError {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

/// Whether the picture or the pack is banned; checked before a sticker is sent.
///
/// # Errors
/// Fails when the database fails.
pub async fn is_banned(app: &App, hash: &str, pack: Option<&str>) -> Result<bool, AppError> {
    let (hash, pack) = (hash.to_owned(), pack.map(str::to_owned));
    Ok(app
        .db
        .run(move |db| banned(db, &hash, pack.as_deref()))
        .await?)
}

/// [`is_banned`] inside a transaction.
pub(crate) fn banned(db: &Connection, hash: &str, pack: Option<&str>) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS (SELECT 1 FROM sticker_ban_files WHERE hash = ?1)
             OR EXISTS (SELECT 1 FROM sticker_bans WHERE kind = 'pack' AND pack_id = ?2)",
        params![hash, pack],
        |row| row.get(0),
    )
}

/// Bans the sticker of a chat message, or the whole pack it came from, and marks every sticker
/// already in the chat with those pictures. Banning what is already banned returns that ban.
///
/// # Errors
/// Refuses a message without a sticker, a whole pack for the channel's own or a saved sticker,
/// or a reason that is too long.
pub async fn ban_from_message(
    app: &App,
    actor: &str,
    message_id: String,
    whole_pack: bool,
    reason: &str,
) -> Result<Ban, BanError> {
    let reason = reason.trim().to_owned();
    if reason.chars().count() > MAX_REASON_CHARS {
        return Err(BanError::Reason);
    }
    let sticker: Option<String> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT sticker FROM messages WHERE id = ?1 AND sticker IS NOT NULL",
                [&message_id],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    let sticker: Sticker = sticker
        .and_then(|json| serde_json::from_str(&json).ok())
        .ok_or(BanError::NoSticker)?;
    let pack = if whole_pack {
        Some(sticker.pack.clone().ok_or(BanError::NoPack)?)
    } else {
        None
    };
    let id = random_id().map_err(AppError::from)?;
    let now = now_ms();
    let (owned_actor, owned_reason) = (actor.to_owned(), reason.clone());
    let (ban, hashes, new) = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let found = store(
                &transaction,
                &id,
                &sticker,
                pack.as_deref(),
                &owned_actor,
                &owned_reason,
                now,
            )?;
            transaction.commit()?;
            Ok(found)
        })
        .await?;
    if new {
        let target = match ban.kind {
            BanKind::Pack => format!("pack:{}", ban.name),
            BanKind::Sticker => format!("sticker:{}", ban.name),
        };
        app.audit(actor, "sticker_bans.added", &target, &reason)
            .await?;
        app.publish(ServerEvent::StickersBanned { hashes });
    }
    Ok(ban)
}

/// Writes the ban and marks the chat. Returns the ban, the hashes it covers, and whether it is new.
fn store(
    db: &Connection,
    id: &str,
    sticker: &Sticker,
    pack: Option<&str>,
    actor: &str,
    reason: &str,
    now: i64,
) -> rusqlite::Result<(Ban, Vec<String>, bool)> {
    let existing: Option<String> = match pack {
        Some(pack) => db
            .query_row(
                "SELECT id FROM sticker_bans WHERE kind = 'pack' AND pack_id = ?1",
                [pack],
                |row| row.get(0),
            )
            .optional()?,
        None => db
            .query_row(
                "SELECT b.id FROM sticker_bans b JOIN sticker_ban_files f ON f.ban_id = b.id
                 WHERE b.kind = 'sticker' AND f.hash = ?1",
                [&sticker.hash],
                |row| row.get(0),
            )
            .optional()?,
    };
    if let Some(existing) = existing {
        let ban = one(db, &existing)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        return Ok((ban, Vec::new(), false));
    }
    let (kind, name, mut hashes) = match pack {
        Some(pack) => {
            let name: Option<String> = db
                .query_row("SELECT name FROM packs WHERE id = ?1", [pack], |row| {
                    row.get(0)
                })
                .optional()?;
            let mut statement = db.prepare("SELECT hash FROM pack_items WHERE pack_id = ?1")?;
            let hashes = statement
                .query_map([pack], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            // A pack deleted since keeps at least the picture the moderator saw.
            (
                BanKind::Pack,
                name.unwrap_or_else(|| sticker.name.clone()),
                hashes,
            )
        }
        None => (BanKind::Sticker, sticker.name.clone(), Vec::new()),
    };
    hashes.push(sticker.hash.clone());
    hashes.sort_unstable();
    hashes.dedup();
    db.execute(
        "INSERT INTO sticker_bans (id, kind, pack_id, name, reason, actor, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, kind.as_str(), pack, name, reason, actor, now],
    )?;
    for hash in &hashes {
        db.execute(
            "INSERT OR IGNORE INTO sticker_ban_files (ban_id, hash) VALUES (?1, ?2)",
            params![id, hash],
        )?;
    }
    db.execute(
        "UPDATE messages SET sticker = json_set(sticker, '$.banned', json('true'))
         WHERE sticker IS NOT NULL
           AND (json_extract(sticker, '$.hash') IN (SELECT hash FROM sticker_ban_files WHERE ban_id = ?1)
                OR (?2 IS NOT NULL AND json_extract(sticker, '$.pack') = ?2))",
        params![id, pack],
    )?;
    let ban = one(db, id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    Ok((ban, hashes, true))
}

const BAN_COLUMNS: &str = "b.id, b.kind, b.name, b.reason, b.actor, b.created_at,
     (SELECT COUNT(*) FROM sticker_ban_files f WHERE f.ban_id = b.id)";

fn ban_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Ban> {
    Ok(Ban {
        id: row.get(0)?,
        kind: BanKind::parse(&row.get::<_, String>(1)?),
        name: row.get(2)?,
        reason: row.get(3)?,
        actor: row.get(4)?,
        created_at: row.get(5)?,
        files: row.get(6)?,
    })
}

fn one(db: &Connection, id: &str) -> rusqlite::Result<Option<Ban>> {
    db.query_row(
        &format!("SELECT {BAN_COLUMNS} FROM sticker_bans b WHERE b.id = ?1"),
        [id],
        ban_from_row,
    )
    .optional()
}

/// Every ban, newest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn list(app: &App) -> Result<Vec<Ban>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(&format!(
                "SELECT {BAN_COLUMNS} FROM sticker_bans b ORDER BY b.created_at DESC, b.rowid DESC"
            ))?;
            let bans = statement
                .query_map([], ban_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(bans)
        })
        .await?)
}

/// Lifts a ban («Скасувати»): the pictures may be sent again, and stickers in the chat that no
/// other ban covers show again after the page reloads. Returns `false` for an unknown ban.
///
/// # Errors
/// Fails when the database fails.
pub async fn lift(app: &App, actor: &str, id: String) -> Result<bool, AppError> {
    let lifted = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let Some(ban) = one(&transaction, &id)? else {
                return Ok(None);
            };
            transaction.execute("DELETE FROM sticker_bans WHERE id = ?1", [&id])?;
            transaction.execute(
                "UPDATE messages SET sticker = json_remove(sticker, '$.banned')
                 WHERE sticker IS NOT NULL AND json_extract(sticker, '$.banned') = 1
                   AND NOT EXISTS (SELECT 1 FROM sticker_ban_files f
                                   WHERE f.hash = json_extract(messages.sticker, '$.hash'))
                   AND NOT EXISTS (SELECT 1 FROM sticker_bans b
                                   WHERE b.kind = 'pack' AND b.pack_id = json_extract(messages.sticker, '$.pack'))",
                [],
            )?;
            transaction.commit()?;
            Ok(Some(ban))
        })
        .await?;
    let Some(ban) = lifted else {
        return Ok(false);
    };
    let target = match ban.kind {
        BanKind::Pack => format!("pack:{}", ban.name),
        BanKind::Sticker => format!("sticker:{}", ban.name),
    };
    app.audit(actor, "sticker_bans.lifted", &target, "").await?;
    Ok(true)
}
