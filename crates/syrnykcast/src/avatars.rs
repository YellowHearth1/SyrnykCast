//! The site's store of pictures, alert sounds and fonts, each kept once under its content hash.
//! Profile pictures are copied here, so viewers never contact other services.
//!
//! Nothing says who uses a file: emoji, packs, messages, settings and other rows only name its
//! hash. So the clean-up ([`forget_unused`]) looks for the hash in every text of the database, and
//! a file goes only when no row names it.

use crate::app::{App, AppError};
use crate::crypto::sha256_hex;
use crate::netguard::GuardError;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use syrnyk_bridge::now_ms;
use url::Url;

/// Largest accepted picture.
pub const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;

/// Recognises safe raster formats from their first bytes. SVG is refused because it can carry
/// scripts, and the sender's `Content-Type` is ignored because it can lie.
#[must_use]
pub fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

/// Why a picture could not be used.
#[derive(Debug, thiserror::Error)]
pub enum AvatarError {
    /// Download failed.
    #[error("не вдалося завантажити зображення: {0}")]
    Fetch(#[from] GuardError),
    /// Not a supported picture.
    #[error("підтримуються лише PNG, JPEG, GIF і WebP")]
    Format,
    /// The linked account has no picture.
    #[error("у цього акаунта немає зображення")]
    Missing,
    /// Storage failed.
    #[error(transparent)]
    App(#[from] AppError),
}

/// Downloads a picture and stores it under its content hash.
pub async fn import(app: &App, source: &str) -> Result<String, AvatarError> {
    let url = Url::parse(source).map_err(|_| AvatarError::Missing)?;
    let data = app
        .guarded
        .fetch(
            &url,
            "image/png,image/jpeg,image/gif,image/webp",
            MAX_AVATAR_BYTES,
        )
        .await?;
    // A picture from another site is rebuilt like an upload (В-713).
    let data = syrnyk_core::image_clean::clean(&data)
        .map_err(|_| AvatarError::Format)?
        .bytes;
    let mime = sniff_image(&data).ok_or(AvatarError::Format)?;
    let hash = sha256_hex(&data);
    store(app, hash.clone(), mime, data).await?;
    Ok(hash)
}

/// Keeps a file under its content hash. A file that is already there counts as uploaded now, so
/// the clean-up gives it time to be used again.
pub(crate) fn put(
    db: &Connection,
    hash: &str,
    mime: &str,
    data: &[u8],
    now: i64,
) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO avatars (hash, mime, data, created_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(hash) DO UPDATE SET created_at = excluded.created_at",
        params![hash, mime, data, now],
    )
    .map(|_| ())
}

/// [`put`] from outside a database closure.
pub(crate) async fn store(
    app: &App,
    hash: String,
    mime: &'static str,
    data: Vec<u8>,
) -> Result<(), AppError> {
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| put(db, &hash, mime, &data, now))
        .await?)
}

/// Lets the next clean-up take a file that was stored but not used after all, such as a picture
/// that did not fit into its pack. The clean-up keeps it when something else shows it.
pub(crate) async fn release(app: &App, hash: String) -> Result<(), AppError> {
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE avatars SET created_at = ?2 WHERE hash = ?1",
                params![hash, RELEASED],
            )
        })
        .await?;
    Ok(())
}

/// A stored file as the server sends it.
pub struct Stored {
    /// Media type.
    pub mime: String,
    /// Contents.
    pub data: Vec<u8>,
    /// Only the staff and its author may see it now: it waits for the owner, or it is banned.
    pub hidden: bool,
}

/// SQL that is true for the picture `?1` while it must not be shown to everybody: it is banned
/// (В-771), or it waits for the owner in a pack and is shown nowhere else.
pub(crate) const HIDDEN: &str = "(EXISTS(SELECT 1 FROM sticker_ban_files WHERE hash = ?1)
  OR (EXISTS(SELECT 1 FROM pack_items WHERE hash = ?1 AND state = 'review')
      AND NOT EXISTS(SELECT 1 FROM pack_items WHERE hash = ?1 AND state = 'ready')
      AND NOT EXISTS(SELECT 1 FROM emotes WHERE hash = ?1)
      AND NOT EXISTS(SELECT 1 FROM stickers WHERE hash = ?1)))";

/// Reads a stored file.
pub async fn load(app: &App, hash: String) -> Result<Option<Stored>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                &format!("SELECT mime, data, {HIDDEN} FROM avatars WHERE hash = ?1"),
                [hash],
                |row| {
                    Ok(Stored {
                        mime: row.get(0)?,
                        data: row.get(1)?,
                        hidden: row.get(2)?,
                    })
                },
            )
            .optional()
        })
        .await?)
}

/// Whether the person has this picture in a pack of their own.
pub async fn is_author(app: &App, hash: String, person_id: String) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM pack_items i JOIN packs p ON p.id = i.pack_id
                               WHERE i.hash = ?1 AND p.person_id = ?2)",
                [hash, person_id],
                |row| row.get(0),
            )
        })
        .await?)
}

// ---- Files nothing shows any more -------------------------------------------------------------

/// `created_at` of a file its user let go of: the next clean-up looks at it first.
const RELEASED: i64 = 0;
/// How long an uploaded file may wait to be used: a picture is uploaded first and named by the
/// settings or an alert when the form is saved.
pub const UNUSED_FOR_MS: i64 = 3 * 24 * 60 * 60 * 1000;
/// How often released files are looked at.
const SWEEP: Duration = Duration::from_secs(60 * 60);
/// Every how many sweeps all old files are looked at: once a day.
const FULL_SWEEP_EVERY: u64 = 24;
/// Rows read, and files removed, before other work with the database gets its turn.
const ROWS_AT_ONCE: usize = 5_000;
const FILES_AT_ONCE: usize = 50;
/// Characters of a content hash.
const HASH_CHARS: usize = 64;

/// Takes the hashes that `text` names out of `unused`.
fn spare_named(text: &str, unused: &mut HashSet<String>) {
    for run in text.split(|c: char| !c.is_ascii_hexdigit()) {
        for start in 0..(run.len() + 1).saturating_sub(HASH_CHARS) {
            unused.remove(&run[start..start + HASH_CHARS]);
        }
    }
}

/// A table with the columns that may name a file.
struct Named {
    table: String,
    columns: Vec<String>,
    /// The table has row numbers, so it can be read in parts.
    numbered: bool,
}

/// Every table but the store itself.
fn tables(db: &Connection) -> rusqlite::Result<Vec<Named>> {
    let mut statement = db.prepare(
        "SELECT name, wr FROM pragma_table_list
         WHERE schema = 'main' AND type = 'table' AND name <> 'avatars' AND name NOT LIKE 'sqlite_%'",
    )?;
    let names: Vec<(String, bool)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut columns = db.prepare("SELECT name FROM pragma_table_info(?1)")?;
    names
        .into_iter()
        .map(|(table, without_numbers)| {
            Ok(Named {
                columns: columns
                    .query_map([&table], |row| row.get(0))?
                    .collect::<Result<_, _>>()?,
                table,
                numbered: !without_numbers,
            })
        })
        .collect()
}

/// Reads the rows after `after`, takes every named hash out of `unused` and returns the last row
/// read, or `None` at the end of the table.
fn read_part(
    db: &Connection,
    named: &Named,
    after: i64,
    unused: &mut HashSet<String>,
) -> rusqlite::Result<Option<i64>> {
    // Table and column names come from the database's own schema.
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let texts: Vec<String> = named
        .columns
        .iter()
        .map(|column| {
            let column = quote(column);
            format!("CASE WHEN typeof({column}) = 'text' AND length({column}) >= {HASH_CHARS} THEN {column} END")
        })
        .collect();
    let table = quote(&named.table);
    let (number, rows) = if named.numbered {
        (
            "rowid",
            format!("WHERE rowid > ?1 ORDER BY rowid LIMIT {ROWS_AT_ONCE}"),
        )
    } else {
        ("0", "WHERE ?1 IS NOT NULL".to_owned())
    };
    let mut statement = db.prepare(&format!(
        "SELECT {number}, {} FROM {table} {rows}",
        texts.join(", ")
    ))?;
    let mut found = statement.query([after])?;
    let (mut last, mut count) = (after, 0);
    while let Some(row) = found.next()? {
        last = row.get(0)?;
        count += 1;
        for index in 1..=texts.len() {
            if let Some(text) = row.get_ref(index)?.as_str_or_null()? {
                spare_named(text, unused);
            }
        }
    }
    Ok((named.numbered && count == ROWS_AT_ONCE).then_some(last))
}

/// Removes the files no row of the database names. With `all` it looks at every file older than
/// [`UNUSED_FOR_MS`], otherwise only at released ones. Returns how many went.
///
/// Reading goes through the connection that only reads, in parts, so the chat does not wait for
/// it. A file stored again meanwhile is younger than the limit and stays.
///
/// # Errors
/// Fails when the database fails.
pub async fn forget_unused(app: &App, now: i64, all: bool) -> Result<usize, AppError> {
    let before = if all {
        now - UNUSED_FOR_MS
    } else {
        RELEASED + 1
    };
    let mut unused: HashSet<String> = app
        .db
        .read(move |db| {
            db.prepare("SELECT hash FROM avatars WHERE created_at < ?1")?
                .query_map([before], |row| row.get(0))?
                .collect()
        })
        .await?;
    let looked_at: Vec<String> = unused.iter().cloned().collect();
    for named in app.db.read(|db| tables(db)).await? {
        let named = Arc::new(named);
        let mut after = Some(i64::MIN);
        while let Some(from) = after {
            if unused.is_empty() {
                break;
            }
            let part = Arc::clone(&named);
            (after, unused) = app
                .db
                .read(move |db| {
                    let last = read_part(db, &part, from, &mut unused)?;
                    Ok((last, unused))
                })
                .await?;
        }
    }
    let unused: Vec<String> = unused.into_iter().collect();
    let mut gone = 0;
    for part in unused.chunks(FILES_AT_ONCE) {
        let part = part.to_vec();
        gone += app
            .db
            .run(move |db| {
                let transaction = db.transaction()?;
                let mut gone = 0;
                for hash in &part {
                    gone += transaction.execute(
                        "DELETE FROM avatars WHERE hash = ?1 AND created_at < ?2",
                        params![hash, before],
                    )?;
                }
                transaction.commit()?;
                Ok(gone)
            })
            .await?;
    }
    if !all {
        // Released, but still shown somewhere: from now on an ordinary file again.
        app.db
            .run(move |db| {
                let transaction = db.transaction()?;
                for hash in &looked_at {
                    transaction.execute(
                        "UPDATE avatars SET created_at = ?2 WHERE hash = ?1 AND created_at = ?3",
                        params![hash, now, RELEASED],
                    )?;
                }
                transaction.commit()
            })
            .await?;
    }
    Ok(gone)
}

/// Removes files nothing shows: released ones every hour, all of them once a day.
pub fn spawn_cleanup(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let start = tokio::time::Instant::now() + Duration::from_secs(5 * 60);
        let mut tick = tokio::time::interval_at(start, SWEEP);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut sweeps = 0_u64;
        loop {
            tick.tick().await;
            match forget_unused(&app, now_ms(), sweeps.is_multiple_of(FULL_SWEEP_EVERY)).await {
                Ok(0) => {}
                Ok(gone) => tracing::info!(gone, "unused pictures were removed"),
                Err(error) => tracing::warn!(%error, "unused pictures could not be removed"),
            }
            sweeps += 1;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_is_found_anywhere_in_a_text() {
        let (a, b) = ("a1".repeat(32), "0f".repeat(32));
        let all = || HashSet::from([a.clone(), b.clone()]);
        let left = |text: &str| {
            let mut unused = all();
            spare_named(text, &mut unused);
            unused
        };
        assert_eq!(left(&a), HashSet::from([b.clone()]));
        assert_eq!(
            left(&format!("{{\"hash\":\"{a}\",\"other\":\"/avatars/{b}\"}}")),
            HashSet::new()
        );
        // A hash next to other hexadecimal characters is still seen.
        assert_eq!(left(&format!("ff{a}")), HashSet::from([b.clone()]));
        assert_eq!(left("nothing here"), all());
        assert_eq!(left(&a[..63]), all());
    }

    #[test]
    fn only_raster_images_are_accepted() {
        assert_eq!(sniff_image(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(sniff_image(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
        assert_eq!(sniff_image(b"GIF89a"), Some("image/gif"));
        assert_eq!(sniff_image(b"RIFF1234WEBPVP8 "), Some("image/webp"));
        assert_eq!(
            sniff_image(b"<svg xmlns='http://www.w3.org/2000/svg'>"),
            None
        );
        assert_eq!(sniff_image(b"<html>"), None);
    }
}
