//! Imports a folder of emoji, such as one exported from another streaming server, into the database.
//!
//! Every file goes through the same checks and compression as an upload in the admin page, so an
//! imported emoji is no larger than one added by hand. Names come from file names, cleaned to the
//! characters chat accepts in `:name:`. Existing emoji are kept unless replacing is asked for.

use crate::images::{self, ImageKind};
use rusqlite::{Connection, params};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Shortest and longest emoji name, the same as the admin page and the chat parser use.
const NAME_CHARS: (usize, usize) = (2, 32);
/// Files larger than this are skipped before anything reads them whole.
const MAX_FILE_BYTES: u64 = images::MAX_UPLOAD_BYTES as u64;
/// Recorded as the author of imported emoji in the audit columns.
const IMPORTER: &str = "import";

/// What happened to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Stored under this name.
    Added(String),
    /// An emoji with this name was there before the import and was kept.
    Kept(String),
    /// Not imported, with the reason.
    Skipped(String),
}

/// Turns a file name into an emoji name: letters, digits and `_`, at most 32 characters.
#[must_use]
pub fn emote_name_from_file(stem: &str) -> Option<String> {
    let mut name = String::new();
    for c in stem.chars() {
        let c = if c.is_alphanumeric() { c } else { '_' };
        if c == '_' && (name.is_empty() || name.ends_with('_')) {
            continue;
        }
        name.push(c);
    }
    let name: String = name
        .trim_end_matches('_')
        .chars()
        .take(NAME_CHARS.1)
        .collect();
    let name = name.trim_end_matches('_').to_owned();
    (name.chars().count() >= NAME_CHARS.0).then_some(name)
}

/// Gives a name that is not in `taken`, adding `_2`, `_3` and so on when needed.
fn unique_name(base: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(&base.to_lowercase()) {
        return base.to_owned();
    }
    (2..)
        .map(|number| {
            let suffix = format!("_{number}");
            let room = NAME_CHARS.1 - suffix.len();
            format!("{}{suffix}", base.chars().take(room).collect::<String>())
        })
        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
        .unwrap_or_else(|| base.to_owned())
}

/// Picture files in `folder`, sorted so repeated imports name things the same way.
fn picture_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = std::fs::read_dir(folder)
        .map_err(|error| format!("Не вдалося відкрити теку {}: {error}", folder.display()))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    matches!(
                        extension.to_ascii_lowercase().as_str(),
                        "png" | "gif" | "webp" | "jpg" | "jpeg"
                    )
                })
        })
        .collect();
    files.sort();
    Ok(files)
}

/// Prepares one picture: files already within the limits are kept, others are compressed.
async fn prepare(ffmpeg: &str, file: &Path, work: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(file)
        .map_err(|_| "файл не читається".to_owned())?
        .len();
    if size > MAX_FILE_BYTES {
        return Err("файл більший за 64 МіБ".into());
    }
    let bytes = tokio::fs::read(file)
        .await
        .map_err(|_| "файл не читається".to_owned())?;
    if images::check_prepared(&bytes, ImageKind::Emote).is_ok() {
        return Ok(bytes);
    }
    images::inspect(&bytes).ok_or("це не PNG, JPEG, GIF чи WebP")?;
    let source = work.join("source");
    let target = work.join("result.webp");
    tokio::fs::write(&source, &bytes)
        .await
        .map_err(|_| "не вдалося записати тимчасовий файл".to_owned())?;
    let outcome = images::optimize(ffmpeg, &source, &target, ImageKind::Emote).await;
    let produced = tokio::fs::read(&target).await;
    let _ = tokio::fs::remove_file(&source).await;
    let _ = tokio::fs::remove_file(&target).await;
    outcome?;
    produced.map_err(|_| "FFmpeg не створив результат".to_owned())
}

fn existing_names(db: &Connection) -> rusqlite::Result<HashSet<String>> {
    let mut statement = db.prepare("SELECT name FROM emotes")?;
    let names = statement.query_map([], |row| row.get::<_, String>(0))?;
    names
        .map(|name| name.map(|name| name.to_lowercase()))
        .collect()
}

fn store(
    db: &Connection,
    name: &str,
    data: &[u8],
    category: &str,
    now_ms: i64,
) -> Result<(), String> {
    // An imported emoji is rebuilt like an upload (В-713).
    let cleaned = syrnyk_core::image_clean::clean(data)?;
    let data = cleaned.bytes.as_slice();
    let info = images::check_prepared(data, ImageKind::Emote)?;
    let hash = crate::crypto::sha256_hex(data);
    let bytes = i64::try_from(data.len()).unwrap_or(i64::MAX);
    db.execute(
        "INSERT OR IGNORE INTO avatars (hash, mime, data, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![hash, info.mime, data, now_ms],
    )
    .and_then(|_| {
        if !category.is_empty() {
            db.execute(
                "INSERT OR IGNORE INTO emote_categories (name, position) VALUES (?1, (SELECT COALESCE(MAX(position), -1) + 1 FROM emote_categories))",
                [category],
            )?;
        }
        db.execute(
            "INSERT OR REPLACE INTO emotes (name, hash, animated, bytes, created_by, created_at, category) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![name, hash, info.animated, bytes, IMPORTER, now_ms, category],
        )
    })
    .map(|_| ())
    .map_err(|error| format!("база даних: {error}"))
}

/// Imports every picture from `folder` into the database in `data_dir`.
///
/// The server may keep running: SQLite waits for its turn. With `replace`, emoji of the same name
/// are overwritten; otherwise they are kept and the file is reported as such.
///
/// # Errors
/// Fails when the folder or the database cannot be opened; problems with single files are
/// returned as [`Outcome::Skipped`] instead.
pub async fn import_folder(
    data_dir: &Path,
    ffmpeg: &str,
    folder: &Path,
    replace: bool,
    category: &str,
) -> Result<Vec<(PathBuf, Outcome)>, String> {
    let database = data_dir.join("syrnykcast.db");
    if !database.exists() {
        return Err("Базу даних ще не створено. Запустіть сервер один раз і повторіть.".into());
    }
    let db = Connection::open(&database).map_err(|error| error.to_string())?;
    db.busy_timeout(std::time::Duration::from_secs(10))
        .map_err(|error| error.to_string())?;
    let mut taken = existing_names(&db).map_err(|error| error.to_string())?;
    // Two files of this folder may clean up to one name; the second then gets a number, while a
    // name that was there before the import is left alone, so running it again changes nothing.
    let mut added_now: HashSet<String> = HashSet::new();
    let work = tempfile_dir(data_dir)?;
    let mut results = Vec::new();
    for file in picture_files(folder)? {
        let stem = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let Some(base) = emote_name_from_file(stem) else {
            results.push((file, Outcome::Skipped("назва з файлу закоротка".into())));
            continue;
        };
        // Names are compared without case, as people type them in chat.
        let key = base.to_lowercase();
        let from_this_folder = added_now.contains(&key);
        let existed_before = taken.contains(&key) && !from_this_folder;
        if existed_before && !replace {
            results.push((file, Outcome::Kept(base)));
            continue;
        }
        let name = if existed_before {
            base.clone()
        } else {
            unique_name(&base, &taken)
        };
        let outcome = match prepare(ffmpeg, &file, &work).await {
            Ok(data) => match store(&db, &name, &data, category, syrnyk_bridge::now_ms()) {
                Ok(()) => {
                    taken.insert(name.to_lowercase());
                    added_now.insert(base.to_lowercase());
                    Outcome::Added(name)
                }
                Err(reason) => Outcome::Skipped(reason),
            },
            Err(reason) => Outcome::Skipped(reason),
        };
        results.push((file, outcome));
    }
    let _ = std::fs::remove_dir_all(&work);
    Ok(results)
}

/// A private scratch folder inside the data directory, where the sandboxed server may also write.
fn tempfile_dir(data_dir: &Path) -> Result<PathBuf, String> {
    let folder = data_dir.join(format!(
        "import-{}",
        crate::crypto::random_id().map_err(|error| error.to_string())?
    ));
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    Ok(folder)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn file_names_become_chat_names() {
        assert_eq!(
            emote_name_from_file("blobcat_comfy_reading").as_deref(),
            Some("blobcat_comfy_reading")
        );
        assert_eq!(
            emote_name_from_file("BONKTHESTREAMER-4x").as_deref(),
            Some("BONKTHESTREAMER_4x")
        );
        assert_eq!(
            emote_name_from_file("cirno-touhou-ezgif.com-crop").as_deref(),
            Some("cirno_touhou_ezgif_com_crop")
        );
        assert_eq!(
            emote_name_from_file("--усмішка--").as_deref(),
            Some("усмішка")
        );
        assert_eq!(emote_name_from_file("x"), None);
        assert_eq!(emote_name_from_file("-.-"), None);
        let long =
            emote_name_from_file("blobcat_fu_drawing-ezgif.com-apng-to-gif-converter").unwrap();
        assert!(long.chars().count() <= 32 && !long.ends_with('_'), "{long}");
    }

    #[test]
    fn repeated_names_get_a_number() {
        let taken: HashSet<String> = ["harold", "harold_2"].map(str::to_owned).into();
        assert_eq!(unique_name("Harold", &taken), "Harold_3");
        assert_eq!(unique_name("vibe", &taken), "vibe");
        let base = "a".repeat(32);
        let full: HashSet<String> = [base.clone()].into();
        let numbered = unique_name(&base, &full);
        assert_eq!(numbered.chars().count(), 32);
        assert!(numbered.ends_with("_2"));
    }
}
