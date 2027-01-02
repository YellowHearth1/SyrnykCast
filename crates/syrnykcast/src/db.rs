//! SQLite access. All queries run on blocking threads and use bound parameters.

use rusqlite::Connection;
use std::fs::{OpenOptions, Permissions};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use thiserror::Error;

/// Ordered schema migrations; `PRAGMA user_version` stores how many were applied.
pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_profiles.sql"),
    include_str!("../migrations/0003_channel.sql"),
    include_str!("../migrations/0004_emote_categories.sql"),
    include_str!("../migrations/0005_rewards.sql"),
    include_str!("../migrations/0006_chat_details.sql"),
    include_str!("../migrations/0007_chat_rules.sql"),
    include_str!("../migrations/0008_filter_queue.sql"),
    include_str!("../migrations/0009_achievements.sql"),
    include_str!("../migrations/0010_follows.sql"),
    include_str!("../migrations/0011_command_uses.sql"),
    include_str!("../migrations/0012_subscriptions.sql"),
    include_str!("../migrations/0013_media_requests.sql"),
    include_str!("../migrations/0014_cinema.sql"),
    include_str!("../migrations/0015_push.sql"),
    include_str!("../migrations/0016_stickers.sql"),
    include_str!("../migrations/0017_push_apps.sql"),
    include_str!("../migrations/0018_packs.sql"),
    include_str!("../migrations/0019_own_emotes.sql"),
    include_str!("../migrations/0020_saved_stickers.sql"),
    include_str!("../migrations/0021_votes.sql"),
    include_str!("../migrations/0022_link_previews.sql"),
    include_str!("../migrations/0023_watch_streaks.sql"),
    include_str!("../migrations/0024_author_color.sql"),
    include_str!("../migrations/0025_platform_badges.sql"),
    include_str!("../migrations/0026_name_style.sql"),
    include_str!("../migrations/0027_name_plate.sql"),
    include_str!("../migrations/0028_name_history.sql"),
    include_str!("../migrations/0029_ratings.sql"),
    include_str!("../migrations/0030_chat_admission.sql"),
    include_str!("../migrations/0031_subscription_trial.sql"),
    include_str!("../migrations/0032_country_allowlist.sql"),
    include_str!("../migrations/0033_ban_evasion.sql"),
    include_str!("../migrations/0034_recordings.sql"),
    include_str!("../migrations/0035_kept_clips.sql"),
    include_str!("../migrations/0036_set_marks.sql"),
    include_str!("../migrations/0037_sticker_bans.sql"),
    include_str!("../migrations/0038_complaints.sql"),
    include_str!("../migrations/0039_msg_relay.sql"),
    include_str!("../migrations/0040_menu_usage.sql"),
    include_str!("../migrations/0041_viewer_look.sql"),
    include_str!("../migrations/0042_emoji_favourites.sql"),
    include_str!("../migrations/0043_design_suggestions.sql"),
    include_str!("../migrations/0044_pack_use.sql"),
    include_str!("../migrations/0045_fluxer_roles.sql"),
    include_str!("../migrations/0046_audit_indexes.sql"),
    include_str!("../migrations/0047_person_indexes.sql"),
    include_str!("../migrations/0048_message_notices.sql"),
    include_str!("../migrations/0049_chat_keeping.sql"),
    include_str!("../migrations/0050_foreign_payments.sql"),
    include_str!("../migrations/0051_name_fonts.sql"),
    include_str!("../migrations/0052_patreon_waiting.sql"),
    include_str!("../migrations/0053_unused_pictures.sql"),
    include_str!("../migrations/0054_broadcast_seen.sql"),
    include_str!("../migrations/0055_subscription_later.sql"),
    include_str!("../migrations/0056_kept_clip_ids.sql"),
];

/// How many migrations this version knows: the schema version a database ends up with. An
/// archive from a newer version has a higher number and is refused (`moving`).
#[must_use]
pub const fn schema_version() -> usize {
    MIGRATIONS.len()
}

/// A database operation failed.
#[derive(Debug, Error)]
pub enum DbError {
    /// SQLite reported an error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// The database file could not be protected.
    #[error("database file error: {0}")]
    File(#[from] std::io::Error),
    /// The worker thread died.
    #[error("database worker stopped")]
    Worker,
}

/// Only the account running the server may read the database. SQLite gives its `-wal` and `-shm`
/// files the mode of the main file, so protecting that one first covers new companions too.
const PRIVATE_FILE_MODE: u32 = 0o600;

fn protect_files(path: &Path) -> std::io::Result<()> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(PRIVATE_FILE_MODE)
        .open(path)?;
    for suffix in ["", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        match std::fs::set_permissions(&name, Permissions::from_mode(PRIVATE_FILE_MODE)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// Indexes without which a large site reads a whole table while everything that writes waits: a ban,
/// a deleted account, a message of the chat that grew too old. An index changes no data and every
/// version of the program works with it, so these are made outside the numbered migrations. With a
/// million messages they take about a second, once.
const INDEXES: &str = "
CREATE INDEX IF NOT EXISTS messages_person ON messages(person_id) WHERE person_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS messages_reply ON messages(reply_to) WHERE reply_to IS NOT NULL;
CREATE INDEX IF NOT EXISTS messages_sticker ON messages(sent_at) WHERE sticker IS NOT NULL;
CREATE INDEX IF NOT EXISTS relay_copies_source ON relay_copies(source_id);
CREATE INDEX IF NOT EXISTS redemptions_time ON redemptions(created_at);
";

/// Shared database handle: the one connection that writes, and one more that only reads.
///
/// SQLite in WAL mode lets a reader work while the writer writes, but one connection does one
/// thing at a time. Long counts (the streamer's statistics, the ratings) go through
/// [`Db::read`], so the chat, sign-ins and everything else on [`Db::run`] do not wait for them:
/// with a million messages the chat history waited 1.7 s while the statistics were counted.
#[derive(Clone)]
pub struct Db {
    writer: Arc<Mutex<Connection>>,
    reader: Arc<Mutex<Connection>>,
}

/// How many migrations the database at `path` has had, without changing it; `None` when there is no
/// database yet or it cannot be read.
#[must_use]
pub fn stored_version(path: &Path) -> Option<usize> {
    if !path.is_file() {
        return None;
    }
    let version: i64 = Connection::open(path)
        .ok()?
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .ok()?;
    usize::try_from(version).ok()
}

impl Db {
    /// Opens the database and applies pending migrations.
    ///
    /// # Errors
    /// Fails when the file cannot be opened or a migration fails.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        protect_files(path)?;
        let mut connection = Connection::open(path)?;
        // Deleted messages are overwritten instead of lingering in free pages.
        connection.execute_batch("PRAGMA secure_delete = ON;")?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA temp_store = MEMORY;",
        )?;
        // After a big write (a migration, a long history deleted) the journal file would otherwise
        // keep its largest size on disk until the server stops.
        connection.execute_batch("PRAGMA journal_size_limit = 16777216;")?;
        let applied: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let applied = usize::try_from(applied).unwrap_or(0);
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(applied) {
            let transaction = connection.transaction()?;
            transaction.execute_batch(migration)?;
            transaction.pragma_update(
                None,
                "user_version",
                i64::try_from(index + 1).unwrap_or(i64::MAX),
            )?;
            transaction.commit()?;
        }
        connection.execute_batch(INDEXES)?;
        let reader = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        reader.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA temp_store = MEMORY; PRAGMA query_only = ON;",
        )?;
        Ok(Self {
            writer: Arc::new(Mutex::new(connection)),
            reader: Arc::new(Mutex::new(reader)),
        })
    }

    /// Runs a closure with the connection on a blocking thread.
    ///
    /// # Errors
    /// Returns the closure's error, or [`DbError::Worker`] if the thread failed.
    pub async fn run<T, F>(&self, work: F) -> Result<T, DbError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        Self::on(Arc::clone(&self.writer), work).await
    }

    /// Waits until everything written so far is on the disk itself. A write is safe from a crash of
    /// the program at once, but the system keeps it in memory for up to half a minute, and a power
    /// cut loses that. Fine for a line of the chat, not for a payment whose service has been told
    /// that it arrived and will not send it again. The chat does not wait meanwhile.
    ///
    /// # Errors
    /// Fails when the disk does.
    pub async fn settle(&self) -> Result<(), DbError> {
        let file = self.run(|db| Ok(db.path().map(str::to_owned))).await?;
        let Some(file) = file.filter(|file| !file.is_empty()) else {
            return Ok(());
        };
        let synced = tokio::task::spawn_blocking(move || {
            // The newest writes are in the journal; what has left it is on the disk already.
            match std::fs::File::open(format!("{file}-wal")) {
                Ok(journal) => journal.sync_data(),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            }
        });
        synced.await.map_err(|_| DbError::Worker)??;
        Ok(())
    }

    /// Like [`Db::run`] on the connection that only reads, for long counts that must not hold
    /// up the rest of the site. It sees what was written before it started; a write fails.
    ///
    /// # Errors
    /// Returns the closure's error, or [`DbError::Worker`] if the thread failed.
    pub async fn read<T, F>(&self, work: F) -> Result<T, DbError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        Self::on(Arc::clone(&self.reader), work).await
    }

    async fn on<T, F>(shared: Arc<Mutex<Connection>>, work: F) -> Result<T, DbError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        tokio::task::spawn_blocking(move || {
            let mut connection = shared.lock().unwrap_or_else(PoisonError::into_inner);
            work(&mut connection)
        })
        .await
        .map_err(|_| DbError::Worker)?
        .map_err(DbError::from)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_payment_reaches_the_disk_with_and_without_a_journal() {
        let dir = std::env::temp_dir().join(format!("syrnyk-db-settle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.db");
        let db = Db::open(&path).unwrap();
        db.run(|db| db.execute("INSERT INTO settings (key, value) VALUES ('k', 'v')", []))
            .await
            .unwrap();
        assert!(std::fs::metadata(dir.join("test.db-wal")).unwrap().len() > 0);
        db.settle().await.unwrap();
        std::fs::remove_file(dir.join("test.db-wal")).unwrap();
        db.settle().await.unwrap();
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn the_journal_file_shrinks_again_after_a_big_write() {
        let dir = std::env::temp_dir().join(format!("syrnyk-db-journal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.db");
        let db = Db::open(&path).unwrap();
        let journal = dir.join("test.db-wal");
        db.run(|db| {
            db.execute_batch("CREATE TABLE scratch (x BLOB); BEGIN;")?;
            for _ in 0..3000 {
                db.execute("INSERT INTO scratch VALUES (randomblob(10000))", [])?;
            }
            db.execute_batch("COMMIT;")?;
            Ok(())
        })
        .await
        .unwrap();
        let after_big = std::fs::metadata(&journal).unwrap().len();
        db.run(|db| {
            for _ in 0..2000 {
                db.execute("INSERT INTO scratch VALUES (randomblob(100))", [])?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let after_small = std::fs::metadata(&journal).unwrap().len();
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(after_big > 20 * 1024 * 1024, "{after_big}");
        assert!(after_small <= 16 * 1024 * 1024, "{after_small}");
    }

    #[tokio::test]
    async fn lookups_by_person_role_and_action_use_indexes() {
        let dir = std::env::temp_dir().join(format!("syrnyk-db-audit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("test.db")).unwrap();
        let plans = db
            .run(|db| {
                let plan = |sql: &str| -> rusqlite::Result<String> {
                    let mut statement = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                    let rows = statement.query_map([], |row| row.get::<_, String>(3))?;
                    Ok(rows.collect::<Result<Vec<_>, _>>()?.join("; "))
                };
                Ok([
                    plan("SELECT at FROM audit WHERE target = 'p' AND action IN ('a', 'b') ORDER BY at DESC, rowid DESC LIMIT 20")?,
                    plan("SELECT at, target FROM audit WHERE action = 'owner_login' ORDER BY id DESC LIMIT 10")?,
                    plan("SELECT action, target, MAX(at) FROM audit WHERE action IN ('a', 'b') GROUP BY action, target")?,
                    plan("SELECT platform FROM platform_links WHERE person_id = 'p'")?,
                    plan("SELECT EXISTS(SELECT 1 FROM person_roles WHERE role_id = 'owner')")?,
                    plan("SELECT token_hash FROM sessions WHERE person_id = 'p'")?,
                    plan("SELECT text FROM messages WHERE notice IS NOT NULL AND hidden = 0 ORDER BY sent_at DESC LIMIT 10")?,
                ])
            })
            .await
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(plans[0].contains("audit_target"), "{}", plans[0]);
        assert!(plans[1].contains("audit_action"), "{}", plans[1]);
        assert!(plans[2].contains("audit_action"), "{}", plans[2]);
        assert!(plans[3].contains("platform_links_person"), "{}", plans[3]);
        assert!(plans[4].contains("person_roles_role"), "{}", plans[4]);
        assert!(plans[5].contains("sessions_person"), "{}", plans[5]);
        assert!(plans[6].contains("messages_notices"), "{}", plans[6]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_long_count_does_not_hold_up_writes() {
        let dir = std::env::temp_dir().join(format!("syrnyk-db-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("test.db")).unwrap();
        // A count that takes a while, as the statistics of a large site do.
        let reading = {
            let db = db.clone();
            tokio::spawn(async move {
                db.read(|db| {
                    db.query_row(
                        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 3000000)
                         SELECT COUNT(*) FROM n",
                        [],
                        |row| row.get::<_, i64>(0),
                    )
                })
                .await
            })
        };
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let started = std::time::Instant::now();
        db.run(|db| db.execute("INSERT INTO settings (key, value) VALUES ('k', 'v')", []))
            .await
            .unwrap();
        let write_took = started.elapsed();
        assert_eq!(reading.await.unwrap().unwrap(), 3_000_000);
        let read_too = started.elapsed();
        assert!(
            write_took * 4 < read_too,
            "the write waited for the count: {write_took:?} of {read_too:?}"
        );
        // The reader sees what was written and cannot write itself.
        let value: String = db
            .read(|db| {
                db.query_row("SELECT value FROM settings WHERE key = 'k'", [], |row| {
                    row.get(0)
                })
            })
            .await
            .unwrap();
        assert_eq!(value, "v");
        assert!(
            db.read(|db| db.execute("DELETE FROM settings", []))
                .await
                .is_err()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
