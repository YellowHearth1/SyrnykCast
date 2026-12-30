//! How long the chat is kept (owner's decision, 25 December 2026): as long as the streamer chooses,
//! one day on a new site. A site that already has a chat keeps everything until its streamer picks
//! a period in the panel, because the first clean-up would remove the old chat for good.
//!
//! A removed message leaves only a count behind (`chat_tallies`: per day, author and platform), so
//! the statistics and ratings for a week or a month stay right. Follows, subscriptions, gifts and
//! raids stay as events without the words people wrote with them, and so does a clip whose
//! message the staff hid, so that the clip stays hidden too.

use crate::app::App;
use rusqlite::{Connection, OptionalExtension, params};
use std::sync::Arc;
use std::time::Duration;

/// One day in milliseconds.
pub const DAY_MS: i64 = 86_400_000;
/// The longest period the panel offers, in days.
pub const MAX_DAYS: u32 = 3_650;
/// How often the clean-up runs.
const EVERY: Duration = Duration::from_secs(60 * 60);
/// Messages handled in one write, so the chat never waits long for the database.
const BATCH: usize = 500;
/// The pause between two such writes.
const PAUSE: Duration = Duration::from_millis(100);
/// The last message already handled, so the next run starts after it.
const MARK_SETTING: &str = "chat_forgotten_until";

/// Removes old messages every hour once the streamer has chosen how long to keep them.
pub async fn run(app: Arc<App>) {
    let mut tick = tokio::time::interval(EVERY);
    loop {
        tick.tick().await;
        let Some(days) = app.site().chat_keep_days else {
            continue;
        };
        if days == 0 {
            continue;
        }
        let cutoff = syrnyk_bridge::now_ms() - i64::from(days.min(MAX_DAYS)) * DAY_MS;
        match forget(&app.db, cutoff).await {
            Ok(0) => {}
            Ok(removed) => tracing::info!(removed, days, "old chat messages were removed"),
            Err(error) => tracing::warn!(%error, "old chat messages could not be removed"),
        }
    }
}

/// [`forget_before`] in small steps with pauses, so the chat and the rest of the site write in
/// between: a first run on an old site may have a million messages to go through.
async fn forget(db: &crate::db::Db, cutoff: i64) -> Result<usize, crate::db::DbError> {
    db.run(move |db| count_streams(db, cutoff)).await?;
    let mut handled = 0;
    loop {
        let step = db.run(move |db| forget_step(db, cutoff)).await?;
        handled += step;
        if step < BATCH {
            return Ok(handled);
        }
        tokio::time::sleep(PAUSE).await;
    }
}

/// Whether the chat holds a message older than the one day a new site keeps.
///
/// # Errors
/// Fails when the database fails.
pub async fn has_old_chat(app: &App) -> Result<bool, crate::app::AppError> {
    let cutoff = syrnyk_bridge::now_ms() - DAY_MS;
    Ok(app
        .db
        .read(move |db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE sent_at < ?1)",
                [cutoff],
                |row| row.get(0),
            )
        })
        .await?)
}

/// Removes or empties every message sent before `cutoff` (Unix milliseconds) and returns how many
/// were handled.
///
/// # Errors
/// Fails when the database fails; what was done before the failure stays done.
pub fn forget_before(db: &mut Connection, cutoff: i64) -> rusqlite::Result<usize> {
    count_streams(db, cutoff)?;
    let mut handled = 0;
    loop {
        let step = forget_step(db, cutoff)?;
        handled += step;
        if step < BATCH {
            return Ok(handled);
        }
    }
}

/// Writes down how many messages each broadcast had while they are all still there.
fn count_streams(db: &Connection, cutoff: i64) -> rusqlite::Result<()> {
    db.execute(
        &format!(
            "UPDATE streams SET chat_messages = (SELECT COUNT(*) FROM messages
               WHERE {PEOPLE} AND sent_at >= streams.started_at AND sent_at <= streams.ended_at)
             WHERE chat_messages IS NULL AND ended_at IS NOT NULL AND started_at < ?1"
        ),
        [cutoff],
    )?;
    Ok(())
}

/// Handles the next [`BATCH`] of messages after the mark; fewer mean the end.
fn forget_step(db: &mut Connection, cutoff: i64) -> rusqlite::Result<usize> {
    let mark: (i64, String) = db
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [MARK_SETTING],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or((i64::MIN, String::new()));
    let transaction = db.transaction()?;
    let rows: Vec<Old> = {
        let mut statement = transaction.prepare(&format!(
            "SELECT id, sent_at, platform, author_id, person_id, author_name,
                    notice IS NULL AND deleted_at IS NULL AND hidden = 0,
                    is_owner = 0 AND author_badges NOT LIKE '%\"bot\"%',
                    notice IS NOT NULL OR (clip IS NOT NULL AND (deleted_at IS NOT NULL OR hidden = 1))
             FROM messages WHERE sent_at < ?1 AND (sent_at, id) > (?2, ?3)
             ORDER BY sent_at, id LIMIT {BATCH}"
        ))?;
        statement
            .query_map(params![cutoff, mark.0, mark.1], |row| {
                Ok(Old {
                    id: row.get(0)?,
                    sent_at: row.get(1)?,
                    platform: row.get(2)?,
                    author_id: row.get(3)?,
                    person_id: row.get(4)?,
                    author_name: row.get(5)?,
                    counted: row.get(6)?,
                    person: row.get(7)?,
                    kept_bare: row.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?
    };
    let Some(last) = rows.last() else {
        return Ok(0);
    };
    let mark = (last.sent_at, last.id.clone());
    // Compiled once per batch: compiling a statement costs more than running it for one row.
    let mut tally = transaction.prepare_cached(
        "INSERT INTO chat_tallies (day, kind, platform, author_id, person_id, author_name, n, last_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)
         ON CONFLICT(day, kind, platform, author_id) DO UPDATE SET n = n + 1,
           person_id = COALESCE(excluded.person_id, person_id),
           author_name = CASE WHEN excluded.last_at >= last_at THEN excluded.author_name ELSE author_name END,
           last_at = MAX(last_at, excluded.last_at)",
    )?;
    let mut strip = transaction.prepare_cached(
        "UPDATE messages SET text = '', reply_excerpt = NULL, own_emotes = NULL WHERE id = ?1",
    )?;
    let mut forget_copies =
        transaction.prepare_cached("DELETE FROM relay_copies WHERE source_id = ?1")?;
    let mut forget = transaction.prepare_cached("DELETE FROM messages WHERE id = ?1")?;
    for row in &rows {
        if row.counted {
            tally.execute(params![
                row.sent_at.div_euclid(DAY_MS),
                if row.person { "people" } else { "other" },
                row.platform,
                row.author_id,
                row.person_id,
                row.author_name,
                row.sent_at,
            ])?;
        }
        if row.kept_bare {
            strip.execute([&row.id])?;
        } else {
            forget_copies.execute([&row.id])?;
            forget.execute([&row.id])?;
        }
    }
    drop((tally, strip, forget_copies, forget));
    transaction.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![
            MARK_SETTING,
            serde_json::json!([mark.0, mark.1]).to_string()
        ],
    )?;
    transaction.commit()?;
    Ok(rows.len())
}

/// People's visible messages, as the statistics count them.
const PEOPLE: &str = "notice IS NULL AND deleted_at IS NULL AND hidden = 0 AND is_owner = 0
    AND author_badges NOT LIKE '%\"bot\"%'";

struct Old {
    id: String,
    sent_at: i64,
    platform: String,
    author_id: String,
    person_id: Option<String>,
    author_name: String,
    counted: bool,
    person: bool,
    kept_bare: bool,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn message(db: &Connection, id: &str, author: &str, sent_at: i64, notice: Option<&str>) {
        db.execute(
            "INSERT INTO messages (id, platform, author_id, author_name, text, sent_at, notice)
             VALUES (?1, 'syrnykcast', ?2, ?2, 'слова людини', ?3, ?4)",
            params![id, author, sent_at, notice],
        )
        .unwrap();
    }

    #[tokio::test]
    async fn old_messages_go_and_leave_their_count_and_events_behind() {
        let dir = std::env::temp_dir().join(format!("syrnyk-chat-keeping-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("test.db")).unwrap();
        let day = 20_000 * DAY_MS;
        let left = db
            .run(move |db| {
                db.execute(
                    "INSERT INTO streams (id, title, game, started_at, ended_at) VALUES ('s', 't', 'g', ?1, ?2)",
                    params![day, day + 3_600_000],
                )?;
                for index in 0..2_500 {
                    message(db, &format!("old-{index:05}"), "olena", day + 10 + index, None);
                }
                message(db, "gift", "taras", day + 5_000, Some(r#"{"kind":"gift","count":1}"#));
                message(db, "new", "olena", day + 2 * DAY_MS, None);
                db.execute(
                    "INSERT INTO relay_copies (platform, platform_message_id, source_id) VALUES ('twitch', 'x', 'old-00000')",
                    [],
                )?;
                let handled = forget_before(db, day + DAY_MS)?;
                // A second run finds nothing more to do.
                let again = forget_before(db, day + DAY_MS)?;
                let count = |sql: &str| db.query_row(sql, [], |row| row.get::<_, i64>(0));
                Ok((
                    handled,
                    again,
                    count("SELECT COUNT(*) FROM messages WHERE id LIKE 'old-%'")?,
                    count("SELECT COUNT(*) FROM messages WHERE id = 'new'")?,
                    count("SELECT COUNT(*) FROM messages WHERE id = 'gift' AND text = ''")?,
                    count("SELECT n FROM chat_tallies WHERE author_id = 'olena' AND kind = 'people'")?,
                    count("SELECT COUNT(*) FROM relay_copies")?,
                    count("SELECT chat_messages FROM streams")?,
                ))
            })
            .await
            .unwrap();
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, (2_501, 0, 0, 1, 1, 2_500, 0, 2_500));
    }

    #[tokio::test]
    async fn others_write_while_a_long_clean_up_goes_on() {
        let dir = std::env::temp_dir().join(format!("syrnyk-chat-steps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("test.db")).unwrap();
        let day = 20_000 * DAY_MS;
        db.run(move |db| {
            for index in 0..2_000 {
                message(db, &format!("old-{index:05}"), "olena", day + index, None);
            }
            Ok(())
        })
        .await
        .unwrap();
        let other = db.clone();
        let clean_up = tokio::spawn(async move { forget(&other, day + DAY_MS).await.unwrap() });
        let left = || {
            db.run(|db| {
                db.query_row("SELECT COUNT(*) FROM messages", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
        };
        // Someone writes in the middle: part of the old messages is gone, part still waits.
        let mut in_between = false;
        while !clean_up.is_finished() {
            in_between |= (1..2_000).contains(&left().await.unwrap());
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(clean_up.await.unwrap(), 2_000);
        assert_eq!(left().await.unwrap(), 0);
        assert!(in_between);
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
