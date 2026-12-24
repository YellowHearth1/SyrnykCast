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

/// Shared database handle.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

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
        Ok(Self(Arc::new(Mutex::new(connection))))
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
        let shared = Arc::clone(&self.0);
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
}
