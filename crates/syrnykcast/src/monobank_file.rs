//! Donations to the streamer's monobank jar from a file on the server's own computer (requirement
//! В-626), the second way beside the token ([`crate::monobank`]).
//!
//! Whoever has a monobank token sees the statements of all its owner's cards, so an owner may not
//! want this server to have one at all. Then another program on the same computer reads the
//! statement and puts the donations into a file, and that file is all this server sees. The path is
//! `monobank_file` in the server's settings file, never in the panel. While it is set, the server
//! asks for no token, forgets the one saved before and does not contact monobank.
//!
//! The file is JSON, `{"rows": [{"id", "at", "sum", "text", "wallet"}]}`, replaced as a whole on every
//! write. `id` is twelve hexadecimal digits that never change for one donation, `at` is Unix seconds,
//! `sum` is kopiyky, `text` the donor's comment and `wallet` an optional `SC-…` code. Everything else
//! in it is ignored. The server looks at the file every few seconds and parses it only when it changed.
//!
//! The file holds the whole history, so a list of the last ids is not enough to count each donation
//! once. The server keeps a moment, before which nothing counts, and the id of every donation it
//! counted since. The moment starts at the first connection and later follows the newest donation
//! at a distance of [`REMEMBERED_S`], so the list does not grow for ever, while a donation may still
//! turn up in the file that much later than its neighbours.
//!
//! The file is data from outside: its size, the types, the lengths, the sums and the times are
//! checked, a wrong row is skipped, and neither comments nor any part of the file reach the logs.

use crate::app::{App, AppError};
use crate::donatello::{shorten, without_code};
use crate::monobank::{FileStatus, HRYVNIA, MonobankStatus};
use serde::de::{IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::fs::Metadata;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use syrnyk_bridge::now_ms;
use thiserror::Error;

/// Settings key of what was counted, [`Counted`].
const COUNTED_KEY: &str = "monobank_file";
/// Largest file read. The whole history of a busy channel, tens of thousands of donations with full
/// comments, fits; anything larger is not a list of donations.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Hexadecimal digits of a donation's id.
const ID_CHARS: usize = 12;
/// Longest comment kept, as long as monobank's own.
const MAX_TEXT_CHARS: usize = 160;
/// Longest text looked at for a wallet code; a code has nine characters.
const MAX_WALLET_CHARS: usize = 16;
/// Largest donation, kopiyky: a million hryvnias, the same as one the owner adds by hand.
const MAX_SUM: i64 = 100_000_000;
/// How far ahead of this computer's clock a donation may be, in seconds.
const CLOCK_MARGIN_S: i64 = 600;
/// 1 December 2026, before this reader existed. A clock that says less was never set: a small computer
/// without a battery wakes up in 1970 and learns the time from the network a little later.
const EARLIEST_CLOCK_S: i64 = 1_796_083_200;
/// A donation made this long before the first connection still counts when the file did not have it
/// yet at that moment, in seconds: the other program learns of a donation with a delay.
const LATE_AT_START_S: i64 = 600;
/// How long counted ids are kept behind the newest donation, in seconds: the 31 days monobank keeps
/// a statement, so a donation cannot turn up later than that.
const REMEMBERED_S: i64 = 31 * 24 * 60 * 60;
/// Old donations counted between two saves. A server stopped in between counts them again, which
/// changes nothing: the goal remembers its last 500 donations and a wallet every one of them.
const SAVE_EVERY: usize = 100;

/// Why the file gave no donations; the text is for the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FileError {
    /// There is no such file.
    #[error(
        "Файлу з донатами ще немає. Перевірте, чи працює програма, яка його пише, і чи правильний шлях у рядку monobank_file файлу налаштувань сервера."
    )]
    Missing,
    /// The server may not open it.
    #[error(
        "Сервер не має права прочитати файл з донатами. Дайте користувачеві, від імені якого працює сервер, право читати цей файл і відкривати його теку. Якщо теку створено після запуску сервера, перезапустіть сервер."
    )]
    Denied,
    /// A folder, a pipe or a device stands at the path.
    #[error("За шляхом monobank_file лежить не звичайний файл. Вкажіть сам файл з донатами.")]
    NotAFile,
    /// Larger than [`MAX_FILE_BYTES`].
    #[error(
        "Файл з донатами більший за 16 МБ, тож сервер його не читає. Перевірте, чи це той файл, і чи програма, яка його пише, не дописує його замість замінювати."
    )]
    TooBig,
    /// Not the JSON it should be.
    #[error(
        "Файл з донатами пошкоджено: у ньому немає списку rows у форматі JSON. Сервер прочитає його знову, щойно файл зміниться."
    )]
    Damaged,
    /// This computer does not know the time yet.
    #[error(
        "Годинник цього комп'ютера показує минулі роки, тож сервер не відрізнить нові донати від старих і поки не читає файл. Увімкніть синхронізацію часу: щойно час стане правильним, сервер продовжить сам."
    )]
    Clock,
    /// The disk failed.
    #[error("Файл з донатами не читається: диск повернув помилку. Перевірте диск.")]
    Unreadable,
}

impl From<std::io::Error> for FileError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory => Self::Missing,
            ErrorKind::PermissionDenied => Self::Denied,
            _ => Self::Unreadable,
        }
    }
}

#[derive(Debug, Error)]
enum CheckError {
    #[error(transparent)]
    File(#[from] FileError),
    #[error(transparent)]
    App(#[from] AppError),
}

/// One donation, already checked and cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    id: String,
    /// Unix seconds.
    at: i64,
    /// Kopiyky.
    sum: i64,
    text: String,
    /// The wallet code, or empty.
    wallet: String,
}

/// A row as the file has it.
#[derive(Deserialize)]
struct RawRow {
    id: String,
    at: i64,
    sum: i64,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    wallet: Option<String>,
}

impl RawRow {
    /// The donation, or `None` when the row cannot be one at `now_s`.
    fn checked(self, now_s: i64) -> Option<Row> {
        let sound = self.id.len() == ID_CHARS
            && self.id.bytes().all(|byte| byte.is_ascii_hexdigit())
            && (1..=now_s + CLOCK_MARGIN_S).contains(&self.at)
            && (1..=MAX_SUM).contains(&self.sum);
        sound.then(|| Row {
            id: self.id.to_ascii_lowercase(),
            at: self.at,
            sum: self.sum,
            text: shorten(
                &without_code(self.text.as_deref().unwrap_or_default()),
                MAX_TEXT_CHARS,
            ),
            wallet: self
                .wallet
                .filter(|code| code.chars().count() <= MAX_WALLET_CHARS)
                .and_then(|code| syrnyk_core::wallet::find_code(&code))
                .unwrap_or_default(),
        })
    }
}

/// What the file held.
#[derive(Debug, Default, PartialEq, Eq)]
struct Rows {
    good: Vec<Row>,
    /// Rows left out because something in them was wrong.
    skipped: usize,
}

/// Reads the rows one by one, so a wrong one costs nothing but itself.
struct RowsVisitor {
    now_s: i64,
}

/// A row, or anything else in its place.
#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Row(RawRow),
    Other(IgnoredAny),
}

impl<'de> Visitor<'de> for RowsVisitor {
    type Value = Rows;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a list of donations")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Rows, A::Error> {
        let mut rows = Rows::default();
        while let Some(entry) = list.next_element::<Entry>()? {
            let row = match entry {
                Entry::Row(raw) => raw.checked(self.now_s),
                Entry::Other(_) => None,
            };
            match row {
                Some(row) => rows.good.push(row),
                None => rows.skipped += 1,
            }
        }
        Ok(rows)
    }
}

/// The whole file; only `rows` is read.
#[derive(Deserialize)]
struct Document {
    #[serde(deserialize_with = "rows_now")]
    rows: Rows,
}

fn rows_now<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Rows, D::Error> {
    deserializer.deserialize_seq(RowsVisitor {
        now_s: now_ms() / 1000,
    })
}

fn parse(bytes: &[u8]) -> Result<Rows, FileError> {
    // The error of the JSON library may quote the file, so it goes no further.
    serde_json::from_slice::<Document>(bytes)
        .map(|document| document.rows)
        .map_err(|_| FileError::Damaged)
}

/// How a file is told from the one read before. A replaced file is another inode even when the size
/// and the time stay the same.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    bytes: u64,
    modified: (i64, i64),
}

impl Stamp {
    fn of(about: &Metadata) -> Self {
        Self {
            device: about.dev(),
            inode: about.ino(),
            bytes: about.len(),
            modified: (about.mtime(), about.mtime_nsec()),
        }
    }
}

/// A look at the file.
enum Look {
    /// Nothing changed since the last read.
    Same,
    /// Another file than before, with what was in it.
    New {
        stamp: Stamp,
        written_at: i64,
        content: Result<Rows, FileError>,
    },
}

/// Reads and parses the file unless it is the one `known` was taken from.
fn look(path: &Path, known: Option<&Stamp>) -> Result<Look, FileError> {
    let about = std::fs::metadata(path)?;
    if known == Some(&Stamp::of(&about)) {
        return Ok(Look::Same);
    }
    // Without `O_NONBLOCK` opening a pipe would wait for its writer for ever.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
        .open(path)?;
    let about = file.metadata()?;
    if !about.is_file() {
        return Err(FileError::NotAFile);
    }
    let content = if about.len() > MAX_FILE_BYTES {
        Err(FileError::TooBig)
    } else {
        let mut bytes = Vec::new();
        // The file may grow while it is read.
        file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            Err(FileError::TooBig)
        } else {
            parse(&bytes)
        }
    };
    let written_at = about
        .modified()
        .ok()
        .and_then(|at: SystemTime| at.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or(0);
    Ok(Look::New {
        stamp: Stamp::of(&about),
        written_at,
        content,
    })
}

/// What was counted, as the database keeps it.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Counted {
    /// Donations made before this moment never count, Unix seconds.
    from: i64,
    /// Ids counted since, with the time of each donation.
    ids: BTreeMap<String, i64>,
}

impl Counted {
    /// The first connection: what the file already has is old. `rows` is `None` when the file could
    /// not be read yet; then everything made before `now_s` is old.
    fn begin(rows: Option<&Rows>, now_s: i64, late: bool) -> Self {
        let Some(rows) = rows else {
            return Self {
                from: now_s,
                ids: BTreeMap::new(),
            };
        };
        let from = if late { now_s - LATE_AT_START_S } else { now_s };
        Self {
            from,
            ids: rows
                .good
                .iter()
                .filter(|row| row.at >= from)
                .map(|row| (row.id.clone(), row.at))
                .collect(),
        }
    }

    /// Brings back a moment that lies ahead of the clock: the first connection came while the clock ran
    /// ahead, and nothing would count until that day. Donations made before now stay old. Returns
    /// whether there was something to change.
    fn follow_clock(&mut self, now_s: i64) -> bool {
        let ahead = self.from > now_s + CLOCK_MARGIN_S;
        if ahead {
            self.from = now_s;
        }
        ahead
    }

    fn is_new(&self, row: &Row) -> bool {
        row.at >= self.from && !self.ids.contains_key(&row.id)
    }

    /// Moves the moment after the newest donation and forgets the ids before it.
    fn forget_old(&mut self, now_s: i64) {
        let newest = self.ids.values().copied().max().unwrap_or(self.from);
        let from = newest.min(now_s) - REMEMBERED_S;
        if from > self.from {
            self.from = from;
            self.ids.retain(|_, at| *at >= from);
        }
    }
}

/// What the reader keeps between two looks.
#[derive(Default)]
struct Reader {
    counted: Option<Counted>,
    /// The file last read to the end, with what came out of it.
    read: Option<(Stamp, Result<(), FileError>)>,
    /// A token was saved before, so its reader may have counted the last minutes' donations.
    after_token: bool,
}

/// Starts reading the file at server start.
///
/// A token saved before is forgotten: this way exists so that the server holds none.
///
/// # Errors
/// Fails when the database fails.
pub(crate) async fn resume(app: &Arc<App>, path: &Path) -> Result<(), AppError> {
    let after_token = crate::monobank::forget_token(app).await?;
    app.monobank.set_status(Some(MonobankStatus {
        file: Some(FileStatus {
            name: path
                .file_name()
                .map(|name| shorten(&name.to_string_lossy(), 80))
                .unwrap_or_default(),
            ..FileStatus::default()
        }),
        ..MonobankStatus::default()
    }));
    let reader = Reader {
        after_token,
        ..Reader::default()
    };
    let task = tokio::spawn(watch(Arc::clone(app), path.to_owned(), reader));
    app.monobank.replace_task(Some(task));
    Ok(())
}

/// Forgets what was counted when the site starts without the file, so a file named again later is a
/// first connection: until then the donations may have been counted another way.
///
/// # Errors
/// Fails when the database fails.
pub(crate) async fn forget(app: &App) -> Result<(), AppError> {
    app.db
        .run(|db| {
            db.execute("DELETE FROM settings WHERE key = ?1", [COUNTED_KEY])
                .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Looks at the file every few seconds.
async fn watch(app: Arc<App>, path: PathBuf, mut reader: Reader) {
    let mut last_error = String::new();
    loop {
        let error = match check(&app, &path, &mut reader).await {
            Ok(()) => String::new(),
            Err(error) => error.to_string(),
        };
        // One line in the log per problem, not one per look.
        if error != last_error && !error.is_empty() {
            tracing::warn!(%error, "the file with monobank donations was not read");
        }
        app.monobank.update(|status| {
            status.connected = error.is_empty();
            if error.is_empty() {
                status.checked_at = now_ms();
            }
            status.error.clone_from(&error);
        });
        last_error = error;
        tokio::time::sleep(app.endpoints.monobank_file_poll).await;
    }
}

/// One look: counts the donations a changed file brings.
async fn check(app: &App, path: &Path, reader: &mut Reader) -> Result<(), CheckError> {
    check_at(app, path, reader, now_ms() / 1000).await
}

/// The same at a given moment of this computer's clock.
async fn check_at(
    app: &App,
    path: &Path,
    reader: &mut Reader,
    now_s: i64,
) -> Result<(), CheckError> {
    if now_s < EARLIEST_CLOCK_S {
        // The file is read afresh once the time is known: its rows all seemed to be ahead of it.
        reader.read = None;
        return Err(FileError::Clock.into());
    }
    if reader.counted.is_none() {
        reader.counted = app.load_setting(COUNTED_KEY).await?;
    }
    if let Some(counted) = &mut reader.counted
        && counted.follow_clock(now_s)
    {
        app.save_setting(COUNTED_KEY, counted).await?;
    }
    let known = reader.read.as_ref().map(|(stamp, _)| stamp.clone());
    let place = path.to_owned();
    let looked = tokio::task::spawn_blocking(move || look(&place, known.as_ref()))
        .await
        .unwrap_or(Err(FileError::Unreadable));
    let first = reader.counted.is_none();
    if first {
        let rows = match &looked {
            Ok(Look::New {
                content: Ok(rows), ..
            }) => Some(rows),
            _ => None,
        };
        let begun = Counted::begin(rows, now_s, !reader.after_token);
        app.save_setting(COUNTED_KEY, &begun).await?;
        reader.counted = Some(begun);
    }
    let (stamp, written_at, content) = match looked {
        Ok(Look::Same) => {
            return match reader.read {
                Some((_, Err(error))) => Err(error.into()),
                _ => Ok(()),
            };
        }
        Ok(Look::New {
            stamp,
            written_at,
            content,
        }) => (stamp, written_at, content),
        Err(error) => {
            reader.read = None;
            return Err(error.into());
        }
    };
    let outcome = match content {
        Ok(rows) => {
            let skipped = rows.skipped;
            if let Some(counted) = &mut reader.counted
                && let Err(error) = take(app, counted, rows.good).await
            {
                // The database knows better than this copy what was noted, as after a restart.
                reader.counted = None;
                return Err(error.into());
            }
            let mut before = 0;
            app.monobank.update(|status| {
                if let Some(file) = &mut status.file {
                    before = std::mem::replace(&mut file.skipped, skipped);
                    file.written_at = written_at;
                }
            });
            if skipped > before {
                tracing::warn!(
                    skipped,
                    "rows of the file with monobank donations were wrong"
                );
            }
            Ok(())
        }
        Err(error) => Err(error),
    };
    // Only now: a database failure above has to read the same file again.
    reader.read = Some((stamp, outcome));
    outcome.map_err(Into::into)
}

/// Counts the donations not counted before, oldest first: a fresh one with a line in chat and an
/// alert, an old one only into the wallet and the goal.
///
/// The money comes first and the note that it was counted second: counting twice does nothing, while
/// a donation noted too early would be lost if the server stopped in between. The line in chat
/// comes last, so it never shows twice.
async fn take(app: &App, counted: &mut Counted, mut rows: Vec<Row>) -> Result<(), AppError> {
    rows.retain(|row| counted.is_new(row));
    rows.sort_by_key(|row| row.at);
    let mut unsaved = 0;
    for row in rows {
        // The same id twice in one file.
        if !counted.is_new(&row) {
            continue;
        }
        crate::monobank::credit(app, &row.id, row.sum, &row.wallet).await?;
        counted.ids.insert(row.id.clone(), row.at);
        unsaved += 1;
        let fresh = now_ms() - row.at * 1000 <= crate::monobank::FRESH_MS;
        let comment = crate::donation_codes::read(app, &row.text).await?;
        if fresh || unsaved >= SAVE_EVERY {
            save(app, counted).await?;
            unsaved = 0;
        }
        let choice =
            crate::monobank::start_choice(app, &row.id, row.at, Some(row.sum), fresh, &comment)
                .await;
        if fresh {
            crate::monobank::announce(app, &row.id, row.sum, HRYVNIA, comment.text, choice).await?;
        }
    }
    if unsaved > 0 {
        save(app, counted).await?;
    }
    Ok(())
}

async fn save(app: &App, counted: &mut Counted) -> Result<(), AppError> {
    counted.forget_old(now_ms() / 1000);
    app.save_setting(COUNTED_KEY, counted).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// A site without its background work, and the folder where the other program writes.
    struct Site {
        app: Arc<App>,
        base: PathBuf,
        file: PathBuf,
    }

    impl Drop for Site {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.base).ok();
        }
    }

    impl Site {
        async fn new() -> Self {
            let base = std::env::temp_dir().join(format!(
                "syrnyk-jar-{}",
                crate::crypto::random_id().unwrap()
            ));
            let file = base.join("jar/donations.json");
            std::fs::create_dir_all(base.join("jar")).unwrap();
            let udp = std::net::UdpSocket::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap();
            let config = crate::config::Config::parse(&format!(
                "base_url = 'http://localhost:1'\ndata_dir = '{}'\nmonobank_file = '{}'\n[media]\nudp_bind = '{udp}'\nannounce = '{udp}'",
                base.join("data").display(),
                file.display()
            ))
            .unwrap();
            let (app, _background) =
                crate::server::build(config, crate::oauth::Endpoints::default())
                    .await
                    .unwrap();
            Self { app, base, file }
        }

        /// Replaces the file by a new one, the way the other program does.
        fn write(&self, content: &[u8]) {
            let next = self.file.with_extension("next");
            std::fs::write(&next, content).unwrap();
            std::fs::rename(&next, &self.file).unwrap();
        }

        fn rows(&self, rows: &[Value]) {
            self.write(json!({ "rows": rows }).to_string().as_bytes());
        }

        async fn look(&self, reader: &mut Reader) -> Result<(), CheckError> {
            check(&self.app, &self.file, reader).await
        }

        /// The ids of the lines in chat, in order.
        async fn lines(&self) -> Vec<String> {
            self.app
                .db
                .run(|db| {
                    db.prepare("SELECT id FROM messages WHERE id LIKE 'mono-%' ORDER BY rowid")?
                        .query_map([], |row| row.get(0))?
                        .collect()
                })
                .await
                .unwrap()
        }

        async fn start_goal(&self) {
            crate::fund_goal::start(&self.app, "test", "", 1_000_000, "")
                .await
                .unwrap()
                .unwrap();
        }

        async fn raised(&self) -> i64 {
            crate::fund_goal::load(&self.app).await.unwrap().raised
        }
    }

    fn now_s() -> i64 {
        now_ms() / 1000
    }

    fn id(number: usize) -> String {
        format!("{number:012x}")
    }

    fn row(number: usize, at: i64, sum: i64) -> Value {
        json!({ "id": id(number), "at": at, "sum": sum, "text": "На мікрофон" })
    }

    fn line(number: usize) -> String {
        format!("mono-{}", id(number))
    }

    #[test]
    fn a_wrong_row_is_skipped_and_the_rest_are_read() {
        let now = now_s();
        let good = json!({"id": "5F0C1A2B3D4E", "at": now, "sum": 5000, "text": " <b>Дякую</b>\u{202e} sc-7f3k9q ", "extra": {"a": [1]}});
        let file = json!({
            "account": "UA000000000000000000000000000",
            "rows": [
                good,
                null, 7, "row", [], {},
                {"id": 123_456_789_012_i64, "at": now, "sum": 1, "text": ""},
                {"id": "5f0c1a2b3d4", "at": now, "sum": 1, "text": ""},
                {"id": "../../../etc", "at": now, "sum": 1, "text": ""},
                {"id": id(1), "at": "1767268800", "sum": 1, "text": ""},
                {"id": id(1), "at": now, "sum": "5000", "text": ""},
                {"id": id(1), "at": now, "sum": 50.5, "text": ""},
                {"id": id(1), "at": now, "sum": 0, "text": ""},
                {"id": id(1), "at": now, "sum": -5000, "text": ""},
                {"id": id(1), "at": now, "sum": MAX_SUM + 1, "text": ""},
                {"id": id(1), "at": now, "sum": u64::MAX, "text": ""},
                {"id": id(1), "at": 0, "sum": 1, "text": ""},
                {"id": id(1), "at": i64::MIN, "sum": 1, "text": ""},
                {"id": id(1), "at": now + CLOCK_MARGIN_S + 60, "sum": 1, "text": ""},
                {"id": id(1), "at": now, "sum": 1, "text": {"html": "<script>"}},
                {"id": id(1), "at": now, "sum": 1, "text": "", "wallet": 5},
                {"id": id(2), "at": now, "sum": MAX_SUM, "text": "я".repeat(5000), "wallet": "SC-7F3K9Q"},
                {"id": id(3), "at": now, "sum": 1, "wallet": "а".repeat(5000)},
            ],
        });
        let rows = parse(file.to_string().as_bytes()).unwrap();
        assert_eq!(rows.skipped, 20);
        let [first, long, bare] = rows.good.as_slice() else {
            panic!("{rows:?}");
        };
        assert_eq!(first.id, "5f0c1a2b3d4e");
        // The words stay as typed: pages show them as text, never as HTML. The wallet code and the
        // characters that turn text around go.
        assert_eq!(first.text, "<b>Дякую</b>");
        assert_eq!(first.wallet, "", "a code counts only in its own field");
        assert_eq!(long.text.chars().count(), MAX_TEXT_CHARS);
        assert_eq!(long.wallet, "SC-7F3K9Q");
        assert_eq!((bare.text.as_str(), bare.wallet.as_str()), ("", ""));
    }

    #[test]
    fn anything_but_a_list_of_rows_is_a_damaged_file() {
        for content in [
            "",
            "{",
            "null",
            "[]",
            "{}",
            r#"{"rows": null}"#,
            r#"{"rows": {"id": "5f0c1a2b3d4e"}}"#,
            r#"{"rows": [{"id": "5f0c1a2b3d4e", "at": 1"#,
            r#"{"rows": []} trailing"#,
        ] {
            assert_eq!(
                parse(content.as_bytes()),
                Err(FileError::Damaged),
                "{content}"
            );
        }
        assert_eq!(parse(b"{\"rows\": [\"\xff\"]}"), Err(FileError::Damaged));
        assert_eq!(
            parse("[".repeat(100_000).as_bytes()),
            Err(FileError::Damaged)
        );
        assert_eq!(parse(br#"{"rows": []}"#), Ok(Rows::default()));
        assert!(!FileError::Damaged.to_string().contains("5f0c1a2b3d4e"));
    }

    #[test]
    fn a_damaged_file_gives_only_sound_rows() {
        let now = now_s();
        let file = json!({ "rows": [
            {"id": id(1), "at": now, "sum": 5_000, "text": "Привіт \"світе\" \u{202e}", "wallet": "SC-7F3K9Q"},
            {"id": id(2), "at": now - 60, "sum": 10_050, "text": null},
        ]})
        .to_string()
        .into_bytes();
        // The same «random» changes on every run: a linear congruential generator.
        let mut seed = 1_u64;
        let mut below = |limit: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            usize::try_from(seed >> 33).unwrap() % limit
        };
        let telling = br#"{}[]",:0189-.eEun\x"#;
        let (mut read, mut damaged) = (0, 0);
        for _ in 0..5_000 {
            let mut bytes = file.clone();
            for _ in 0..=below(3) {
                let at = below(bytes.len());
                match below(4) {
                    0 => bytes[at] = u8::try_from(below(256)).unwrap(),
                    1 => bytes[at] = telling[below(telling.len())],
                    2 => {
                        bytes.remove(at);
                    }
                    _ => bytes.insert(at, telling[below(telling.len())]),
                }
            }
            let Ok(rows) = parse(&bytes) else {
                damaged += 1;
                continue;
            };
            read += 1;
            assert!(rows.good.len() + rows.skipped <= 4, "{rows:?}");
            for row in rows.good {
                assert!(row.id.len() == ID_CHARS && row.id.bytes().all(|b| b.is_ascii_hexdigit()));
                assert!((1..=now_s() + CLOCK_MARGIN_S).contains(&row.at));
                assert!((1..=MAX_SUM).contains(&row.sum));
                assert!(row.text.chars().count() <= MAX_TEXT_CHARS);
                assert!(!row.text.chars().any(|c| c.is_control() || c == '\u{202e}'));
                assert!(row.wallet.is_empty() || row.wallet.starts_with("SC-"));
            }
        }
        assert!(
            read > 500 && damaged > 500,
            "{read} read, {damaged} damaged"
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_says_why() {
        let folder = std::env::temp_dir().join(format!(
            "syrnyk-look-{}",
            crate::crypto::random_id().unwrap()
        ));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("donations.json");
        let error = |path: &Path| look(path, None).err();
        assert_eq!(error(&path), Some(FileError::Missing));
        assert_eq!(error(&folder), Some(FileError::NotAFile));
        let pipe = folder.join("pipe");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &pipe,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
            0,
        )
        .unwrap();
        assert_eq!(error(&pipe), Some(FileError::NotAFile), "and does not hang");
        // Root reads everything, so there the closed file proves nothing.
        std::fs::write(&path, b"{}").unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o000))
            .unwrap();
        if std::fs::read(&path).is_err() {
            assert_eq!(error(&path), Some(FileError::Denied));
        }
        assert_eq!(
            FileError::from(std::io::Error::from(ErrorKind::PermissionDenied)),
            FileError::Denied
        );
        // A sparse file: too long by one byte, and no byte of it is read.
        std::fs::remove_file(&path).unwrap();
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        let Ok(Look::New { stamp, content, .. }) = look(&path, None) else {
            panic!("a long file is still a file");
        };
        assert_eq!(content, Err(FileError::TooBig));
        assert!(matches!(look(&path, Some(&stamp)), Ok(Look::Same)));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_list_of_counted_donations_does_not_grow_for_ever() {
        let now = now_s();
        let mut counted = Counted {
            from: now - 2 * REMEMBERED_S,
            ids: (0..100_usize)
                .map(|day| (id(day), now - i64::try_from(day).unwrap() * 24 * 60 * 60))
                .collect(),
        };
        counted.forget_old(now);
        assert_eq!(counted.from, now - REMEMBERED_S);
        assert_eq!(counted.ids.len(), 32);
        // What was forgotten is not new again: it lies before the moment.
        let old = parse(
            json!({"rows": [row(40, now - 40 * 24 * 60 * 60, 100)]})
                .to_string()
                .as_bytes(),
        );
        assert!(!counted.is_new(&old.unwrap().good[0]));
        // A clock of the other program that runs ahead does not push the moment past today.
        counted.ids.insert(id(500), now + CLOCK_MARGIN_S);
        counted.forget_old(now);
        assert_eq!(counted.from, now - REMEMBERED_S);
    }

    #[tokio::test]
    async fn each_donation_counts_once_through_repeats_restarts_and_delays() {
        let site = Site::new().await;
        site.start_goal().await;
        let now = now_s();
        let mut reader = Reader::default();

        // The first connection: what is in the file already is old, even a minute old.
        let mut rows = vec![row(1, now - 90_000, 10_000), row(2, now - 60, 20_000)];
        site.rows(&rows);
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await, Vec::<String>::new());
        assert_eq!(site.raised().await, 0);

        // A new one shows and counts once, however often the file is read or written again.
        rows.push(row(3, now, 5_000));
        site.rows(&rows);
        for _ in 0..3 {
            site.look(&mut reader).await.unwrap();
            site.rows(&rows);
        }
        assert_eq!(site.lines().await, [line(3)]);
        assert_eq!(site.raised().await, 50);

        // A restart remembers.
        let mut reader = Reader::default();
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await, [line(3)]);

        // One that turns up late, older than those already counted.
        rows.insert(0, row(4, now - 30, 1_000));
        rows.push(row(4, now - 30, 1_000));
        site.rows(&rows);
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await, [line(3), line(4)]);
        assert_eq!(site.raised().await, 60);

        // The rows leave the file and come back.
        site.rows(&[]);
        site.look(&mut reader).await.unwrap();
        site.rows(&rows);
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await.len(), 2);
        assert_eq!(site.raised().await, 60);
    }

    #[tokio::test]
    async fn donations_missed_while_the_site_was_off_count_without_old_lines() {
        let site = Site::new().await;
        site.start_goal().await;
        let now = now_s();
        site.rows(&[row(1, now - 5000, 10_000)]);
        site.look(&mut Reader::default()).await.unwrap();
        // The site connected two hours ago and was off since.
        let stored = Counted {
            from: now - 7200,
            ids: BTreeMap::new(),
        };
        site.app.save_setting(COUNTED_KEY, &stored).await.unwrap();

        // Far more than 500 donations, one of them fresh.
        let mut rows: Vec<Value> = (10..1510_usize)
            .map(|number| row(number, now - 7000 + i64::try_from(number).unwrap(), 100))
            .collect();
        rows.push(row(5000, now - 20, 700));
        rows.push(row(5001, now - 7300, 90_000));
        site.rows(&rows);
        site.look(&mut Reader::default()).await.unwrap();
        assert_eq!(site.lines().await, [line(5000)], "old ones bring no line");
        assert_eq!(
            site.raised().await,
            1507,
            "one from before the connection does not count"
        );

        // After a restart and another write nothing repeats, the first of the 1500 included.
        rows.push(row(5002, now, 100));
        site.rows(&rows);
        for _ in 0..2 {
            site.look(&mut Reader::default()).await.unwrap();
        }
        assert_eq!(site.lines().await, [line(5000), line(5002)]);
        assert_eq!(site.raised().await, 1508);
    }

    #[tokio::test]
    async fn a_file_that_appears_after_the_site_brings_no_history() {
        let site = Site::new().await;
        let mut reader = Reader::default();
        assert!(matches!(
            site.look(&mut reader).await,
            Err(CheckError::File(FileError::Missing))
        ));
        let now = now_s();
        site.write(b"{\"rows\": [");
        for _ in 0..2 {
            assert!(matches!(
                site.look(&mut reader).await,
                Err(CheckError::File(FileError::Damaged))
            ));
        }
        site.rows(&[row(1, now - 60, 100), row(2, now + 1, 200)]);
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await, [line(2)]);
        // The file disappears and comes back.
        std::fs::remove_file(&site.file).unwrap();
        assert!(site.look(&mut reader).await.is_err());
        site.rows(&[
            row(1, now - 60, 100),
            row(2, now + 1, 200),
            row(3, now + 1, 300),
        ]);
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await, [line(2), line(3)]);
    }

    #[tokio::test]
    async fn a_clock_that_was_never_set_starts_nothing() {
        let site = Site::new().await;
        site.start_goal().await;
        let now = now_s();
        site.rows(&[row(1, now - 9000, 10_000)]);
        let mut reader = Reader::default();
        for wrong in [0, 60, EARLIEST_CLOCK_S - 1] {
            assert!(matches!(
                check_at(&site.app, &site.file, &mut reader, wrong).await,
                Err(CheckError::File(FileError::Clock))
            ));
        }
        let kept: Option<Counted> = site.app.load_setting(COUNTED_KEY).await.unwrap();
        assert!(kept.is_none(), "the connection waits for the real time");
        // The time came from the network: the old donation is old, the next one is new.
        site.look(&mut reader).await.unwrap();
        site.rows(&[row(1, now - 9000, 10_000), row(2, now, 200)]);
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await, [line(2)]);
        assert_eq!(site.raised().await, 2);
    }

    #[tokio::test]
    async fn a_connection_made_by_a_fast_clock_does_not_lose_donations() {
        let site = Site::new().await;
        site.start_goal().await;
        let now = now_s();
        let ahead = now + 40 * 86_400;
        let mut reader = Reader::default();
        site.rows(&[row(1, now - 60, 100)]);
        check_at(&site.app, &site.file, &mut reader, ahead)
            .await
            .unwrap();
        assert!(site.lines().await.is_empty());
        // The clock was put right; the file is written again a little later.
        site.rows(&[row(1, now - 60, 100), row(2, now + 1, 200)]);
        site.look(&mut reader).await.unwrap();
        assert_eq!(site.lines().await, [line(2)]);
        assert_eq!(site.raised().await, 2);
        // The same after a restart.
        site.look(&mut Reader::default()).await.unwrap();
        assert_eq!(site.lines().await, [line(2)]);
    }

    #[test]
    fn the_first_connection_waits_for_a_late_donation_unless_a_token_counted_it() {
        let now = now_s();
        let known = parse(
            json!({"rows": [row(1, now - 60, 100)]})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
        let late = |seconds: i64| {
            parse(
                json!({"rows": [row(2, now - seconds, 100)]})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap()
            .good
            .remove(0)
        };
        let begun = Counted::begin(Some(&known), now, true);
        assert!(!begun.is_new(&known.good[0]));
        assert!(begun.is_new(&late(120)));
        assert!(!begun.is_new(&late(LATE_AT_START_S + 1)));
        let after_token = Counted::begin(Some(&known), now, false);
        assert!(!after_token.is_new(&late(120)));
        assert!(after_token.is_new(&late(-1)));
    }

    #[tokio::test]
    async fn a_wallet_code_in_its_field_tops_the_wallet_up() {
        let site = Site::new().await;
        site.app
            .db
            .run(|db| {
                db.execute_batch(
                    "INSERT INTO people (id, display_name, name_key, created_at) VALUES ('p1', 'Оля', 'оля', 1);
                     INSERT INTO wallet_codes (person_id, code) VALUES ('p1', 'SC-7F3K9Q');",
                )
            })
            .await
            .unwrap();
        let mut reader = Reader::default();
        site.rows(&[]);
        site.look(&mut reader).await.unwrap();
        let mut donation = row(1, now_s(), 15_050);
        donation["wallet"] = json!("sc-7f3k9q");
        site.rows(&[donation.clone()]);
        site.look(&mut reader).await.unwrap();
        site.rows(&[donation]);
        site.look(&mut Reader::default()).await.unwrap();
        let balance = crate::wallet::balance(&site.app, "p1".into())
            .await
            .unwrap();
        assert_eq!(balance, 150);
    }
}
