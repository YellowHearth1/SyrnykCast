//! Room on the server's disk: what takes it, a warning before it runs out and the clean-up that
//! needs nobody. A full disk stops the database, and with it the chat, sign-ins and donations.

use crate::app::{App, AppError};
use crate::webhooks::{Job, enqueue};
use serde::Serialize;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// How often the free space is looked at.
const EVERY: Duration = Duration::from_secs(5 * 60);
/// Below this the owner is warned, or below a tenth of a small disk.
const LOW_BYTES: u64 = 10_000_000_000;
/// Below this the server frees what it can by itself; uploads stop soon after
/// ([`crate::disk::almost_full`]).
const CRITICAL_BYTES: u64 = 1_500_000_000;
/// The warning is repeated once a day while the disk stays short of room.
const REPEAT_MS: i64 = 24 * 60 * 60 * 1000;
/// Files of an interrupted download or upload are removed after this long.
const LEFTOVER_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// How such files begin; nothing else in the data folder does.
const LEFTOVERS: &[&str] = &["export-", "import-upload.part", ".speed-test-"];

/// How much room there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Enough, or the system does not say.
    Ok,
    /// Time to free some.
    Low,
    /// Uploads are about to stop.
    Critical,
}

/// Judges the free space of a disk.
#[must_use]
pub fn level(free: Option<u64>, total: Option<u64>) -> Level {
    let Some(free) = free else {
        return Level::Ok;
    };
    if free < CRITICAL_BYTES {
        return Level::Critical;
    }
    if free < total.map_or(LOW_BYTES, |total| LOW_BYTES.min(total / 10)) {
        return Level::Low;
    }
    Level::Ok
}

/// One kind of data and the room it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    /// `database`, `recordings`, `clips`, `backups`, `voices`, `before_import` or `other`.
    pub kind: &'static str,
    /// Bytes.
    pub bytes: u64,
}

/// What the owner sees about the disk.
#[derive(Debug, Clone, Serialize)]
pub struct Space {
    /// How urgent it is.
    pub level: Level,
    /// Bytes the server may still write.
    pub free: Option<u64>,
    /// Size of the disk.
    pub total: Option<u64>,
    /// What takes the room in the data folder, biggest first.
    pub parts: Vec<Part>,
    /// Bytes inside the database file that hold nothing now.
    pub database_unused: u64,
    /// Bytes the pictures take in the database.
    pub pictures: u64,
}

fn bytes_of(path: &Path) -> u64 {
    let Ok(info) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !info.is_dir() {
        return info.len();
    }
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| bytes_of(&entry.path()))
                .sum()
        })
        .unwrap_or(0)
}

/// What lies in the data folder, by kind, biggest first.
#[must_use]
pub fn parts(data_dir: &Path) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let entries = std::fs::read_dir(data_dir).into_iter().flatten();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = match name.as_str() {
            "recordings" => "recordings",
            "clips" => "clips",
            "backups" => "backups",
            "piper" => "voices",
            name if name.starts_with(crate::moving::DATABASE) => "database",
            name if name.starts_with(crate::moving::KEPT_ASIDE) => "before_import",
            _ => "other",
        };
        let bytes = bytes_of(&entry.path());
        match parts.iter_mut().find(|part| part.kind == kind) {
            Some(part) => part.bytes += bytes,
            None => parts.push(Part { kind, bytes }),
        }
    }
    parts.sort_by_key(|part| std::cmp::Reverse(part.bytes));
    parts
}

/// Looks at the disk with the site's data.
///
/// # Errors
/// Fails when the database fails.
pub async fn look(app: &App) -> Result<Space, AppError> {
    let data_dir = app.config.data_dir.clone();
    let (free, total, parts) = tokio::task::spawn_blocking(move || {
        (
            crate::disk::free_bytes(&data_dir),
            crate::disk::total_bytes(&data_dir),
            parts(&data_dir),
        )
    })
    .await
    .unwrap_or_default();
    let (unused, pictures): (i64, i64) = app
        .db
        .read(|db| {
            let pages: i64 = db.query_row("PRAGMA freelist_count", [], |row| row.get(0))?;
            let page: i64 = db.query_row("PRAGMA page_size", [], |row| row.get(0))?;
            let pictures = db.query_row(
                "SELECT COALESCE(SUM(length(data)), 0) FROM avatars",
                [],
                |row| row.get(0),
            )?;
            Ok((pages * page, pictures))
        })
        .await?;
    Ok(Space {
        level: level(free, total),
        free,
        total,
        parts,
        database_unused: u64::try_from(unused).unwrap_or(0),
        pictures: u64::try_from(pictures).unwrap_or(0),
    })
}

/// Why the database cannot be made smaller now; the text is for the owner.
#[derive(Debug, thiserror::Error)]
pub enum CompactError {
    /// A broadcast runs, and the site would stand still for a moment.
    #[error("Зараз триває етер. Стисніть базу після нього: на час стискання сайт завмирає.")]
    Live,
    /// The new file needs room next to the old one.
    #[error("Для стискання потрібно стільки вільного місця, скільки займає сама база.")]
    Space,
    /// Internal failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

/// Rewrites the database without its unused pages and returns how many bytes that freed.
///
/// # Errors
/// Fails during a broadcast, without room for the new file, or when the database fails.
pub async fn compact(app: &App) -> Result<u64, CompactError> {
    let status = crate::lifecycle::public_status(app);
    if status.live || status.returning {
        return Err(CompactError::Live);
    }
    let file = app.config.data_dir.join(crate::moving::DATABASE);
    let before = bytes_of(&file);
    // The new file and its journal each may take as much as the database.
    if crate::disk::free_bytes(&app.config.data_dir).is_some_and(|free| free < before * 2) {
        return Err(CompactError::Space);
    }
    app.db
        .run(|db| db.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);"))
        .await
        .map_err(AppError::from)?;
    Ok(before.saturating_sub(bytes_of(&file)))
}

/// Removes files an interrupted download or upload of the whole site left in the data folder: each
/// may be as big as the site.
fn remove_leftovers(data_dir: &Path) {
    let entries = std::fs::read_dir(data_dir).into_iter().flatten();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old = entry
            .metadata()
            .ok()
            .filter(std::fs::Metadata::is_file)
            .and_then(|info| info.modified().ok()?.elapsed().ok())
            .is_some_and(|age| age > LEFTOVER_AGE);
        if old && LEFTOVERS.iter().any(|start| name.starts_with(start)) {
            tracing::info!(name, "a leftover file was removed");
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Watches the free space: warns the owner once when it gets low and once a day after, and on the
/// last gigabytes keeps only the newest of the scheduled backups lying on the same disk.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut warned: Option<(Level, i64)> = None;
        loop {
            tick.tick().await;
            let config = app.config.clone();
            let looked = tokio::task::spawn_blocking(move || {
                remove_leftovers(&config.data_dir);
                let look = || {
                    let free = crate::disk::free_bytes(&config.data_dir);
                    (
                        free,
                        level(free, crate::disk::total_bytes(&config.data_dir)),
                    )
                };
                let (free, now) = look();
                if now == Level::Critical && config.backup_dir.is_none() {
                    crate::backups::keep_only_newest(&config);
                    return look();
                }
                (free, now)
            });
            let Ok((free, now)) = looked.await else {
                continue;
            };
            let at = syrnyk_bridge::now_ms();
            if !should_warn(warned, now, at) {
                if now == Level::Ok {
                    warned = None;
                }
                continue;
            }
            warned = Some((now, at));
            #[expect(clippy::cast_precision_loss, reason = "shown with one digit")]
            let left = free.unwrap_or(0) as f64 / 1e9;
            let left = format!("{left:.1}").replace('.', ",");
            tracing::warn!(left, "the disk is running out of room");
            let text = if now == Level::Critical {
                format!(
                    "На диску сервера лишилося {left} ГБ. Скоро сайт перестане приймати файли, а потім зупиниться чат. Звільніть місце: панель автора → «Місце на диску»."
                )
            } else {
                format!(
                    "На диску сервера лишилося {left} ГБ. Варто звільнити місце: панель автора → «Місце на диску»."
                )
            };
            enqueue(
                &app,
                Job {
                    event: "security_reminder",
                    text,
                    data: json!({ "level": now, "free_bytes": free }),
                },
            );
        }
    })
}

/// Whether to warn now: when it got worse than what was last warned of, or a day after that.
fn should_warn(warned: Option<(Level, i64)>, now: Level, at: i64) -> bool {
    now != Level::Ok && warned.is_none_or(|(level, last)| now > level || at - last >= REPEAT_MS)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_small_disk_is_low_by_its_tenth_and_a_big_one_by_gigabytes() {
        const GB: u64 = 1_000_000_000;
        assert_eq!(level(Some(11 * GB), Some(2_000 * GB)), Level::Ok);
        assert_eq!(level(Some(9 * GB), Some(2_000 * GB)), Level::Low);
        assert_eq!(level(Some(5 * GB), Some(40 * GB)), Level::Ok);
        assert_eq!(level(Some(3 * GB), Some(40 * GB)), Level::Low);
        assert_eq!(level(Some(GB), Some(8 * GB)), Level::Critical);
        assert_eq!(level(None, None), Level::Ok);
    }

    #[test]
    fn the_owner_is_warned_when_it_gets_worse_and_once_a_day() {
        assert!(!should_warn(None, Level::Ok, 0));
        assert!(should_warn(None, Level::Low, 0));
        assert!(!should_warn(Some((Level::Low, 0)), Level::Low, 1));
        assert!(should_warn(Some((Level::Low, 0)), Level::Critical, 1));
        assert!(!should_warn(Some((Level::Critical, 0)), Level::Low, 1));
        assert!(should_warn(Some((Level::Low, 0)), Level::Low, REPEAT_MS));
    }

    #[test]
    fn the_folder_is_read_by_kind_and_only_old_leftovers_go() {
        let dir = std::env::temp_dir().join(format!("syrnyk-space-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("recordings/1000")).unwrap();
        std::fs::write(dir.join("recordings/1000/0.mp4"), [0; 500]).unwrap();
        std::fs::write(dir.join("syrnykcast.db"), [0; 200]).unwrap();
        std::fs::write(dir.join("syrnykcast.db-wal"), [0; 100]).unwrap();
        std::fs::write(dir.join("secret.key"), [0; 10]).unwrap();
        let found: Vec<(&str, u64)> = parts(&dir)
            .into_iter()
            .map(|part| (part.kind, part.bytes))
            .collect();
        assert_eq!(
            found,
            [("recordings", 500), ("database", 300), ("other", 10)]
        );
        for name in ["export-old.tar", "export-new.tar"] {
            std::fs::write(dir.join(name), [0; 5]).unwrap();
        }
        let old = std::fs::File::options()
            .write(true)
            .open(dir.join("export-old.tar"))
            .unwrap();
        old.set_modified(std::time::SystemTime::now() - LEFTOVER_AGE * 2)
            .unwrap();
        remove_leftovers(&dir);
        assert!(!dir.join("export-old.tar").exists());
        assert!(dir.join("export-new.tar").exists(), "still being sent");
        assert!(dir.join("secret.key").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
