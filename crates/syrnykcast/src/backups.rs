//! Backups the site makes by itself: the same archive as «Перенесення сайту», made on a schedule
//! and before a new version changes the database, kept in a folder of the owner's choice. The
//! newest few stay, older ones go.
//!
//! An archive holds the key that opens every stored secret, so it is as private as the data folder
//! itself: only the server's user can read it, and only the owner downloads it.

use crate::app::{App, AppError};
use crate::config::Config;
use crate::moving::{self, Contents, MoveError};
use crate::webhooks::{Job, enqueue};
use rusqlite::{Connection, ErrorCode, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use syrnyk_bridge::now_ms;

const SETTINGS_KEY: &str = "backups";
const RESULT_KEY: &str = "backups_last";
/// The folder inside the data folder, unless `backup_dir` names another.
const FOLDER: &str = "backups";
/// How the file of a scheduled copy begins; the rest is its moment in Unix milliseconds.
const SCHEDULED: &str = "syrnykcast-";
/// The same for a copy made before an update.
const BEFORE_UPDATE: &str = "before-update-";
const SUFFIX: &str = ".tar";
/// A copy being written; what a power cut leaves of it is removed at the next one.
const PART: &str = "backup-part-";
/// Copies kept from before updates, besides the scheduled ones.
const KEPT_BEFORE_UPDATES: usize = 2;
/// Most scheduled copies the panel lets the owner keep.
pub const MAX_KEEP: u32 = 30;
/// Longest time between two copies, in days.
pub const MAX_DAYS: u32 = 30;
const DAY_MS: i64 = 86_400_000;
/// How often the schedule is looked at.
const EVERY: Duration = Duration::from_secs(10 * 60);
/// A failed copy is tried again after this long, not at every look.
const RETRY_MS: i64 = 6 * 60 * 60 * 1000;
/// How often the owner hears again that copies fail for the same reason.
const REMIND_MS: i64 = DAY_MS;

/// What the owner chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupSettings {
    /// Copies are made by themselves.
    pub enabled: bool,
    /// Days between two copies.
    pub every_days: u32,
    /// How many are kept.
    pub keep: u32,
    /// The recordings of broadcasts too.
    pub recordings: bool,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            every_days: 1,
            keep: 3,
            recordings: false,
        }
    }
}

/// How the last copy went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastResult {
    /// When it ended, Unix milliseconds.
    pub at: i64,
    /// Why it failed; empty when it did not.
    pub error: String,
}

/// A copy in the folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Backup {
    /// File name.
    pub name: String,
    /// When it was begun, Unix milliseconds.
    pub at: i64,
    /// Size of the file.
    pub bytes: u64,
    /// Made before a new version changed the database.
    pub before_update: bool,
}

/// Why a copy could not be made or used; the text is for the owner.
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    /// The settings are out of range.
    #[error("Копії робляться раз на 1–{MAX_DAYS} днів, зберігати можна від 1 до {MAX_KEEP}.")]
    Range,
    /// No such copy.
    #[error("Такої копії вже немає.")]
    Missing,
    /// The disk for the copies is not mounted.
    #[error("Диск для копій не підключено: {0}. Підключіть його й перезапустіть сервер.")]
    DiskMissing(String),
    /// The database itself is damaged. A copy of it would push out the good ones.
    #[error(
        "База даних пошкоджена, тож нову копію не зроблено, а попередні лишаються. Так буває, коли раптом зникло живлення або псується диск. Перевірте диск і відновіть найновішу копію."
    )]
    Damaged,
    /// A copy is being made right now.
    #[error("Копія вже робиться.")]
    Busy,
    /// The archive could not be written or read.
    #[error(transparent)]
    Archive(#[from] MoveError),
    /// Internal failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

impl From<std::io::Error> for BackupError {
    fn from(error: std::io::Error) -> Self {
        Self::Archive(error.into())
    }
}

/// Where the copies are kept.
#[must_use]
pub fn folder(config: &Config) -> PathBuf {
    config
        .backup_dir
        .clone()
        .unwrap_or_else(|| config.data_dir.join(FOLDER))
}

/// The owner's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<BackupSettings, AppError> {
    Ok(app.load_setting(SETTINGS_KEY).await?.unwrap_or_default())
}

/// Saves the owner's choice.
///
/// # Errors
/// Fails when a number is out of range or the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    chosen: BackupSettings,
) -> Result<(), BackupError> {
    if !(1..=MAX_DAYS).contains(&chosen.every_days) || !(1..=MAX_KEEP).contains(&chosen.keep) {
        return Err(BackupError::Range);
    }
    app.save_setting(SETTINGS_KEY, &chosen).await?;
    app.audit(actor, "backups_changed", "", "").await?;
    Ok(())
}

/// How the last copy went; `None` before the first one.
///
/// # Errors
/// Fails when the database fails.
pub async fn last_result(app: &App) -> Result<Option<LastResult>, AppError> {
    app.load_setting(RESULT_KEY).await
}

/// Reads the moment out of a copy's file name; other names are not copies.
fn parse(name: &str) -> Option<(i64, bool)> {
    let rest = name.strip_suffix(SUFFIX)?;
    let (digits, before_update) = match rest.strip_prefix(BEFORE_UPDATE) {
        Some(digits) => (digits, true),
        None => (rest.strip_prefix(SCHEDULED)?, false),
    };
    (!digits.is_empty() && digits.len() <= 15 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
        .map(|at| (at, before_update))
}

/// The copies in `dir`, newest first.
#[must_use]
pub fn list(dir: &Path) -> Vec<Backup> {
    let mut found: Vec<Backup> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let (at, before_update) = parse(&name)?;
                    let info = entry.metadata().ok().filter(fs::Metadata::is_file)?;
                    Some(Backup {
                        name,
                        at,
                        bytes: info.len(),
                        before_update,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by_key(|copy| std::cmp::Reverse(copy.at));
    found
}

/// The file of the copy with this name, when it is one of ours and there.
#[must_use]
pub fn file(config: &Config, name: &str) -> Option<PathBuf> {
    parse(name)?;
    Some(folder(config).join(name)).filter(|path| path.is_file())
}

/// Removes the copies beyond the newest `keep` of one kind.
fn thin_out(dir: &Path, before_update: bool, keep: usize) {
    let old = list(dir)
        .into_iter()
        .filter(|copy| copy.before_update == before_update)
        .skip(keep);
    for copy in old {
        if let Err(error) = fs::remove_file(dir.join(&copy.name)) {
            tracing::warn!(%error, name = copy.name, "an old backup could not be removed");
        }
    }
}

/// Removes every scheduled copy but the newest, when the disk has almost no room left.
pub fn keep_only_newest(config: &Config) {
    thin_out(&folder(config), false, 1);
}

/// Whether `SQLite` finds the database whole: every page, and every index against its table. The
/// snapshot alone would not tell: it takes a wrong index along as it is.
fn whole(database: &Path) -> Result<bool, MoveError> {
    let look = || -> rusqlite::Result<Vec<String>> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(database, flags)?;
        connection
            .prepare("PRAGMA integrity_check(20)")?
            .query_map([], |row| row.get(0))?
            .collect()
    };
    let found = match look() {
        Ok(found) => found,
        Err(error)
            if matches!(
                error.sqlite_error_code(),
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
            ) =>
        {
            vec![error.to_string()]
        }
        Err(error) => return Err(error.into()),
    };
    // A value that breaks a rule of its table is a mistake of ours and not a damaged file.
    let rule = |line: &str| line.starts_with("NULL value in") || line.starts_with("CHECK");
    let damage = found.iter().find(|line| *line != "ok" && !rule(line));
    if let Some(line) = damage {
        tracing::error!(what = line, "the database is damaged");
    }
    Ok(damage.is_none())
}

/// What to do about a damaged database, when it is why the server did not start: for the terminal
/// and the log of the service, with a command to paste. `settings` names the settings file for that
/// command; `None` inside the container. Nothing when the database is whole or not there yet.
#[must_use]
pub fn explain_damage(config: &Config, settings: Option<&Path>) -> Option<String> {
    let database = config.data_dir.join(moving::DATABASE);
    if !database.is_file() || whole(&database).unwrap_or(true) {
        return None;
    }
    let dir = folder(config);
    let (what, archive) = match list(&dir).first() {
        Some(copy) => (
            "Поверніть найновішу копію".to_owned(),
            format!("'{}'", dir.join(&copy.name).display()),
        ),
        None => (
            format!(
                "Копій у теці {} немає. Якщо ви зберігали архів сайту деінде, поверніть його",
                dir.display()
            ),
            "АРХІВ".to_owned(),
        ),
    };
    Some(format!(
        "База даних сайту пошкоджена, тому сервер не запустився. Так буває, коли раптом зникло живлення або псується диск.\n1. Перевірте диск, на якому лежить тека {}.\n2. {what}. Пошкоджена база нікуди не зникне, вона перейде в теку before-import-… у теці даних. {}\nДокладно: docs/guide/backup.uk.md.",
        config.data_dir.display(),
        import_command(settings, &archive)
    ))
}

/// Makes one copy in the backup folder and thins the older ones out. Slow: it copies the database
/// and reads the finished archive back.
///
/// # Errors
/// Fails when the disk is missing or full, or a file cannot be read.
pub fn make(
    config: &Config,
    before_update: bool,
    recordings: bool,
    keep: usize,
) -> Result<Backup, BackupError> {
    let dir = folder(config);
    if let Some(chosen) = &config.backup_dir
        && let Some(disk) = crate::storage::missing_disk(chosen)
    {
        return Err(BackupError::DiskMissing(disk.display().to_string()));
    }
    fs::create_dir_all(&dir)?;
    let own: fs::Permissions = std::os::unix::fs::PermissionsExt::from_mode(0o700);
    // A folder on a disk without Unix rights stays as it is.
    let _ = fs::set_permissions(&dir, own);
    for entry in fs::read_dir(&dir)?.filter_map(Result::ok) {
        if entry.file_name().to_string_lossy().starts_with(PART) {
            let _ = fs::remove_file(entry.path());
        }
    }
    let at = now_ms();
    let prefix = if before_update {
        BEFORE_UPDATE
    } else {
        SCHEDULED
    };
    let name = format!("{prefix}{at}{SUFFIX}");
    let copy = dir.join(format!("{PART}{at}.db"));
    let part = dir.join(format!("{PART}{at}{SUFFIX}"));
    let contents = Contents {
        clips_dir: config.clips_dir.clone(),
        recordings,
    };
    let database = config.data_dir.join(moving::DATABASE);
    if !whole(&database)? {
        return Err(BackupError::Damaged);
    }
    let made = moving::snapshot(&database, &copy).and_then(|()| {
        moving::write_archive(&config.data_dir, &copy, &config.origin(), &contents, &part)
    });
    let _ = fs::remove_file(&copy);
    if let Err(error) = made {
        let _ = fs::remove_file(&part);
        return Err(error.into());
    }
    fs::rename(&part, dir.join(&name))?;
    let bytes = fs::metadata(dir.join(&name))?.len();
    // Only after the new one is whole.
    thin_out(&dir, before_update, keep.max(1));
    Ok(Backup {
        name,
        at,
        bytes,
        before_update,
    })
}

/// The command that puts an archive in the place of the data, and whom it is for. `settings` names
/// the settings file; `None` inside the container.
fn import_command(settings: Option<&Path>, archive: &str) -> String {
    match settings {
        // The service's user must stay the owner of the files; a server started by hand has none.
        Some(path) => format!(
            "Команда для служби (сервер, запущений власноруч, відновлюйте без «sudo -u syrnykcast»):\n   sudo -u syrnykcast syrnykcast import --config '{}' {archive}",
            path.display()
        ),
        None => format!(
            "Команда, у теці з compose-файлом:\n   docker compose stop syrnykcast && docker compose run --rm syrnykcast import {archive} && docker compose up -d syrnykcast"
        ),
    }
}

/// Set to `1`, it starts a version older than the one that last changed the database.
pub const NEWER_DATABASE: &str = "SYRNYKCAST_NEWER_DATABASE";

/// The database was changed by a newer version than this program (somebody went back after an
/// update). An older program knows nothing of the new tables and rules, so it would write into them
/// wrongly without a word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewerDatabase {
    /// How many changes the database has had.
    pub stored: usize,
    /// How many this program knows.
    pub known: usize,
    /// The newest copy this program can read.
    pub copy: Option<PathBuf>,
}

impl NewerDatabase {
    /// What happened and the ways out, for the terminal and the log of the service. `settings` names
    /// the settings file for the other commands; `None` inside the container.
    #[must_use]
    pub fn explain(&self, config: &Config, settings: Option<&Path>) -> String {
        let Self { stored, known, .. } = self;
        let back = match &self.copy {
            Some(copy) => format!(
                "Щоб лишитися на цій версії, поверніть копію, яку вона прочитає. База з усім, що сталося після копії, перейде в теку before-import-… у теці даних; записи етерів і решта копій лишаться на місці. {}",
                import_command(settings, &format!("'{}'", copy.display()))
            ),
            None => format!(
                "Щоб лишитися на цій версії, потрібен архів сайту, зроблений до оновлення: у теці {} такого немає. Якщо ви маєте свій, поверніть його. {}",
                folder(config).display(),
                import_command(settings, "АРХІВ")
            ),
        };
        format!(
            "Базу цього сайту вже змінила новіша версія SyrnykCast (змін у базі {stored}, а ця програма знає {known}). Стара програма писала б у неї неправильно, тому сервер не запущено; у базі нічого не змінено.\n1. Найпростіше — поставити новішу версію знову: сайт працюватиме з усіма даними.\n2. {back}\n3. Запустити цю версію на новішій базі попри ризик, що частина розділів не працюватиме: змінна середовища {NEWER_DATABASE}=1.\nДокладно: docs/guide/update.uk.md, «Відкат»."
        )
    }
}

/// Looks whether a newer version has already changed the database; changes nothing.
#[must_use]
pub fn newer_database(config: &Config) -> Option<NewerDatabase> {
    let stored = crate::db::stored_version(&config.data_dir.join(moving::DATABASE))?;
    let known = crate::db::schema_version();
    (stored > known).then(|| {
        let dir = folder(config);
        let copy = list(&dir)
            .into_iter()
            .map(|copy| dir.join(copy.name))
            .find(|path| {
                moving::manifest(path).is_ok_and(|manifest| (1..=known).contains(&manifest.schema))
            });
        NewerDatabase {
            stored,
            known,
            copy,
        }
    })
}

/// Keeps a copy of the data as it is before this version changes the database. Called before the
/// database is opened; a copy that cannot be made does not stop the server.
pub fn before_update(config: &Config) {
    let database = config.data_dir.join(moving::DATABASE);
    let Some(stored) = crate::db::stored_version(&database) else {
        return;
    };
    if stored == 0 || stored >= crate::db::schema_version() {
        return;
    }
    tracing::info!("this version changes the database; making a backup first");
    match make(config, true, false, KEPT_BEFORE_UPDATES) {
        Ok(copy) => tracing::info!(name = copy.name, "the backup before the update is ready"),
        Err(error) => {
            tracing::warn!(%error, "no backup was made before the update; the server goes on");
        }
    }
}

/// Makes a copy now and writes down how it went.
///
/// # Errors
/// [`BackupError::Busy`] when one is being made; otherwise as [`make`].
pub async fn make_now(app: &Arc<App>) -> Result<Backup, BackupError> {
    let Ok(_turn) = app.backup_turn.try_lock() else {
        return Err(BackupError::Busy);
    };
    let chosen = settings(app).await?;
    let config = app.config.clone();
    let made = tokio::task::spawn_blocking(move || {
        make(&config, false, chosen.recordings, chosen.keep as usize)
    })
    .await
    .unwrap_or_else(|_| Err(std::io::Error::other("the backup stopped").into()));
    let result = LastResult {
        at: now_ms(),
        error: made
            .as_ref()
            .err()
            .map(ToString::to_string)
            .unwrap_or_default(),
    };
    app.save_setting(RESULT_KEY, &result).await?;
    made
}

/// Whether a scheduled copy is due: the newest is older than the chosen days, and a failed try was
/// not a moment ago.
fn due(chosen: &BackupSettings, newest: Option<i64>, last: Option<&LastResult>, now: i64) -> bool {
    let failed_lately = last.is_some_and(|last| !last.error.is_empty() && now - last.at < RETRY_MS);
    chosen.enabled
        && !failed_lately
        && newest.is_none_or(|at| now - at >= i64::from(chosen.every_days) * DAY_MS)
}

/// Makes the scheduled copies. A broadcast is never disturbed: the copy waits until it ends, for a
/// day at most.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + EVERY, EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut reminded = None;
        loop {
            tick.tick().await;
            match scheduled(&app).await {
                Ok(true) => reminded = None,
                Ok(false) | Err(BackupError::Busy) => {}
                Err(error) => {
                    tracing::warn!(%error, "the scheduled backup was not made");
                    remind(&app, &mut reminded, &error.to_string(), now_ms());
                }
            }
        }
    })
}

/// Tells the owner's webhooks why no copy was made: once for a reason, then once a day.
fn remind(app: &App, reminded: &mut Option<(String, i64)>, why: &str, now: i64) {
    let told = reminded
        .as_ref()
        .is_some_and(|(what, at)| what == why && now - at < REMIND_MS);
    if told {
        return;
    }
    *reminded = Some((why.to_owned(), now));
    enqueue(
        app,
        Job {
            event: "security_reminder",
            text: format!("Резервну копію сайту не зроблено. {why}"),
            data: json!({ "backup_error": why }),
        },
    );
}

/// Makes a copy when it is time; `false` when it is not.
async fn scheduled(app: &Arc<App>) -> Result<bool, BackupError> {
    let chosen = settings(app).await?;
    let last = last_result(app).await?;
    let dir = folder(&app.config);
    let newest = tokio::task::spawn_blocking(move || {
        list(&dir)
            .into_iter()
            .find(|copy| !copy.before_update)
            .map(|copy| copy.at)
    })
    .await
    .unwrap_or_default();
    let now = now_ms();
    if !due(&chosen, newest, last.as_ref(), now) {
        return Ok(false);
    }
    let status = crate::lifecycle::public_status(app);
    let overdue = newest.is_none_or(|at| now - at >= i64::from(chosen.every_days + 1) * DAY_MS);
    if (status.live || status.returning) && !overdue {
        return Ok(false);
    }
    make_now(app).await.map(|_| true)
}

/// Puts a copy in the place of the data at the next start, like an uploaded archive.
///
/// # Errors
/// Fails when the copy is gone, broken, or does not fit on the disk.
pub fn restore(config: &Config, name: &str) -> Result<moving::Manifest, BackupError> {
    let source = file(config, name).ok_or(BackupError::Missing)?;
    let manifest = moving::verify(&source)?;
    let pending = config.data_dir.join(moving::PENDING);
    let part = config.data_dir.join(format!("{PART}restore{SUFFIX}"));
    let _ = fs::remove_file(&part);
    let size = fs::metadata(&source)?.len();
    if fs::hard_link(&source, &part).is_err() {
        if let Some(free) = crate::disk::free_bytes(&config.data_dir)
            && free < size * 2
        {
            return Err(MoveError::Space {
                need: (size * 2).div_ceil(1024 * 1024),
                free: free / (1024 * 1024),
            }
            .into());
        }
        fs::copy(&source, &part)?;
    }
    fs::rename(&part, &pending)?;
    Ok(manifest)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn config(name: &str) -> Config {
        let data =
            std::env::temp_dir().join(format!("syrnyk-backups-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("secret.key"), "ключ").unwrap();
        let text = format!(
            "base_url = 'https://stream.example.ua'\ndata_dir = '{}'",
            data.display()
        );
        Config::parse(&text).unwrap()
    }

    #[test]
    fn the_newest_copies_stay_and_one_goes_back_into_place() {
        let config = config("keep");
        drop(crate::db::Db::open(&config.data_dir.join(moving::DATABASE)).unwrap());
        let dir = folder(&config);
        for _ in 0..4 {
            make(&config, false, false, 2).unwrap();
            std::thread::sleep(Duration::from_millis(3));
        }
        let update = make(&config, true, false, 2).unwrap();
        fs::write(dir.join("нотатки.txt"), "не копія").unwrap();
        let copies = list(&dir);
        assert_eq!(copies.len(), 3, "{copies:?}");
        assert_eq!(copies.iter().filter(|copy| copy.before_update).count(), 1);
        assert!(!dir.join(format!("{PART}x")).exists());
        restore(&config, &update.name).unwrap();
        assert!(config.data_dir.join(moving::PENDING).is_file());
        assert!(dir.join(&update.name).is_file(), "the copy itself stays");
        for bad in ["../secret.key", "syrnykcast-.tar", "нотатки.txt"] {
            assert!(file(&config, bad).is_none(), "{bad}");
        }
        fs::remove_dir_all(&config.data_dir).unwrap();
    }

    /// Changes one word of an index and not of its table, as a write cut short does.
    fn spoil(database: &Path, index: &str, from: &str, to: &str) {
        let connection = Connection::open(database).unwrap();
        let (page, size): (i64, i64) = connection
            .query_row(
                "SELECT rootpage, page_size FROM sqlite_schema, pragma_page_size WHERE name = ?1",
                [index],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        drop(connection);
        let mut bytes = fs::read(database).unwrap();
        let start = usize::try_from((page - 1) * size).unwrap();
        let page = &mut bytes[start..start + usize::try_from(size).unwrap()];
        let at = page
            .windows(from.len())
            .position(|part| part == from.as_bytes())
            .unwrap();
        page[at..at + to.len()].copy_from_slice(to.as_bytes());
        fs::write(database, bytes).unwrap();
    }

    #[test]
    fn a_damaged_database_does_not_push_out_the_good_copies() {
        let config = config("damaged");
        let database = config.data_dir.join(moving::DATABASE);
        drop(crate::db::Db::open(&database).unwrap());
        let connection = Connection::open(&database).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE sample (id INTEGER PRIMARY KEY, word TEXT); CREATE INDEX sample_word ON sample(word);
                 INSERT INTO sample (word) VALUES ('сирник'), ('сметана'), ('варення'), ('чай');",
            )
            .unwrap();
        drop(connection);
        let good = make(&config, false, false, 1).unwrap();

        // One word in an index is wrong: a snapshot takes it along and says nothing.
        spoil(&database, "sample_word", "чай", "чад");
        let copy = config.data_dir.join("copy.db");
        moving::snapshot(&database, &copy).unwrap();
        assert!(!whole(&database).unwrap());
        let refused = make(&config, false, false, 1).unwrap_err();
        assert!(matches!(refused, BackupError::Damaged), "{refused}");
        assert_eq!(list(&folder(&config)), [good]);

        // A file that is no database at all, as after a disk that gave only zeros: the server does
        // not start, and the copy it names puts the site back.
        fs::write(&database, vec![7; 8192]).unwrap();
        assert!(!whole(&database).unwrap());
        let path = folder(&config).join(&list(&folder(&config))[0].name);
        let text = explain_damage(&config, Some(Path::new("/etc/syrnykcast/config.toml"))).unwrap();
        let command = format!(
            "import --config '/etc/syrnykcast/config.toml' '{}'",
            path.display()
        );
        assert!(text.contains(&command), "{text}");
        assert!(
            explain_damage(&config, None)
                .unwrap()
                .contains("docker compose run --rm")
        );
        moving::import(&config.data_dir, &path).unwrap();
        assert!(whole(&database).unwrap());
        assert_eq!(explain_damage(&config, None), None);
        fs::remove_dir_all(&config.data_dir).unwrap();
    }

    #[test]
    fn an_older_database_is_copied_before_it_changes() {
        let config = config("update");
        let database = config.data_dir.join(moving::DATABASE);
        before_update(&config);
        assert!(!folder(&config).exists(), "a new site has nothing to copy");
        drop(crate::db::Db::open(&database).unwrap());
        before_update(&config);
        assert!(!folder(&config).exists(), "nothing changes");
        rusqlite::Connection::open(&database)
            .unwrap()
            .pragma_update(None, "user_version", 50)
            .unwrap();
        before_update(&config);
        let copies = list(&folder(&config));
        assert_eq!(copies.len(), 1);
        assert!(copies[0].before_update);
        let manifest = moving::verify(&folder(&config).join(&copies[0].name)).unwrap();
        assert_eq!(manifest.schema, 50);
        fs::remove_dir_all(&config.data_dir).unwrap();
    }

    #[test]
    fn a_copy_is_due_by_the_newest_one_and_a_failure_waits() {
        let chosen = BackupSettings::default();
        let now = 100 * DAY_MS;
        assert!(due(&chosen, None, None, now));
        assert!(!due(&chosen, Some(now - DAY_MS + 1), None, now));
        assert!(due(&chosen, Some(now - DAY_MS), None, now));
        let failed = LastResult {
            at: now - 1,
            error: "мало місця".into(),
        };
        assert!(!due(&chosen, None, Some(&failed), now));
        assert!(due(&chosen, None, Some(&failed), now + RETRY_MS));
        let off = BackupSettings {
            enabled: false,
            ..chosen
        };
        assert!(!due(&off, None, None, now));
    }
}
