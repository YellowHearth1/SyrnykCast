//! Piper voices with one button (owner's word of 27 December 2026): the panel lists the Ukrainian
//! and English voices of Piper's official voice collection and downloads the chosen one into
//! `<data_dir>/piper/`, where `crate::piper` finds it.
//!
//! The collection's own list, `voices.json`, names each voice's files with their size and MD5
//! digest. The server downloads only the files that list names for the voice, refuses any other
//! path, and keeps a file only when its size and digest are the list's: that catches a cut or
//! broken download, while HTTPS to the collection's host vouches for the source. MD5 is what the
//! list offers; no digest is made up here. Nothing is contacted until the owner opens the list,
//! and the `piper` program itself is never downloaded or run here: the owner installs it.
//!
//! One download runs at a time per site; the panel follows its progress.

use crate::app::App;
use md5::Digest;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use tokio::io::AsyncWriteExt;

/// The collection's list is about a megabyte; a far larger one is not it.
const MAX_LIST_BYTES: usize = 16 * 1024 * 1024;
/// The largest Piper voices are about 120 MB.
const MAX_MODEL_BYTES: u64 = 300 * 1024 * 1024;
/// A voice's settings and its card are a few kilobytes.
const MAX_SMALL_BYTES: u64 = 1024 * 1024;
/// Languages offered, by the list's family code: the site's own first.
const FAMILIES: [&str; 2] = ["uk", "en"];
/// Most voices listed.
const MAX_LISTED: usize = 80;

/// One voice of the collection the panel can download.
#[derive(Debug, Clone, Serialize)]
pub struct Offered {
    /// The voice's key, which is also its file name: `uk_UA-ukrainian_tts-medium`.
    pub key: String,
    /// Its language as the language writes itself.
    pub language: String,
    /// `x_low`, `low`, `medium` or `high`.
    pub quality: String,
    /// Voices in the model.
    pub speakers: u64,
    /// The model's size, bytes.
    pub size_bytes: u64,
    /// Already in the voices folder.
    pub installed: bool,
}

/// What the latest download did.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Progress {
    /// None started since the server started.
    #[default]
    Idle,
    /// Downloading.
    Running {
        /// The voice.
        key: String,
        /// Bytes so far.
        received: u64,
        /// Bytes in all.
        total: u64,
    },
    /// The voice is in the folder and checked.
    Done {
        /// The voice.
        key: String,
    },
    /// It failed; nothing of it was kept.
    Failed {
        /// The voice.
        key: String,
        /// Why, for the owner.
        error: String,
    },
}

/// Why a download did not start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// Another one is running.
    #[error("Уже завантажується інший голос. Дочекайтеся його.")]
    Busy,
    /// The list has no such voice, or its files are not as expected.
    #[error("Такого голосу немає в списку Piper.")]
    Unknown,
    /// The list could not be read.
    #[error("{0}")]
    List(String),
}

/// The collection's list: voice key → voice.
type List = HashMap<String, ListedVoice>;

#[derive(Debug, Deserialize)]
struct ListedVoice {
    #[serde(default)]
    key: String,
    #[serde(default)]
    language: ListedLanguage,
    #[serde(default)]
    quality: String,
    #[serde(default)]
    num_speakers: u64,
    #[serde(default)]
    files: HashMap<String, ListedFile>,
}

#[derive(Debug, Default, Deserialize)]
struct ListedLanguage {
    #[serde(default)]
    family: String,
    #[serde(default)]
    name_native: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ListedFile {
    size_bytes: u64,
    md5_digest: String,
}

/// A file to download: where it is in the collection, where it goes, and what it must be.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Planned {
    path: String,
    name: String,
    size: u64,
    md5: String,
}

fn progress_by_site() -> &'static Mutex<HashMap<PathBuf, Progress>> {
    static PROGRESS: OnceLock<Mutex<HashMap<PathBuf, Progress>>> = OnceLock::new();
    PROGRESS.get_or_init(Mutex::default)
}

/// What the latest download of this site did.
#[must_use]
pub fn progress(app: &App) -> Progress {
    progress_by_site()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&app.config.data_dir)
        .cloned()
        .unwrap_or_default()
}

fn set_progress(data_dir: &Path, progress: Progress) {
    progress_by_site()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(data_dir.to_owned(), progress);
}

fn safe_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 100
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// A path inside the collection: plain names joined by slashes, nothing that climbs out.
fn safe_path(path: &str) -> bool {
    path.len() <= 300
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        })
}

fn safe_digest(digest: &str) -> bool {
    digest.len() == 32 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The voice's model, its settings and, when listed, its card, in the order they are kept: the
/// model last, so a voice shows only once all of it is there.
fn plan(key: &str, voice: &ListedVoice) -> Option<Vec<Planned>> {
    if !safe_key(key) || voice.key != key {
        return None;
    }
    let find = |ending: &str, limit: u64| {
        let wanted = format!("{key}{ending}");
        let mut found = voice
            .files
            .iter()
            .filter(|(path, _)| path.rsplit('/').next() == Some(wanted.as_str()));
        let (path, file) = found.next()?;
        // Two files of the same name would make the choice the list's order.
        if found.next().is_some()
            || !safe_path(path)
            || !safe_digest(&file.md5_digest)
            || file.size_bytes == 0
            || file.size_bytes > limit
        {
            return None;
        }
        Some(Planned {
            path: path.clone(),
            name: wanted,
            size: file.size_bytes,
            md5: file.md5_digest.to_ascii_lowercase(),
        })
    };
    let settings = find(".onnx.json", MAX_SMALL_BYTES)?;
    let model = find(".onnx", MAX_MODEL_BYTES)?;
    let card = voice
        .files
        .iter()
        .find(|(path, _)| path.rsplit('/').next() == Some("MODEL_CARD"))
        .and_then(|(path, file)| {
            (safe_path(path) && safe_digest(&file.md5_digest) && file.size_bytes <= MAX_SMALL_BYTES)
                .then(|| Planned {
                    path: path.clone(),
                    name: format!("{key}.MODEL_CARD.txt"),
                    size: file.size_bytes,
                    md5: file.md5_digest.to_ascii_lowercase(),
                })
        });
    Some(card.into_iter().chain([settings, model]).collect())
}

/// The client for the collection: a test points it at a local imitation.
fn client(app: &App) -> &reqwest::Client {
    if app.endpoints.allow_local_instances {
        &app.http
    } else {
        // The collection answers with a redirect to its file storage; the guarded client follows
        // it to public addresses only.
        app.guarded.inner()
    }
}

async fn list(app: &App) -> Result<List, StartError> {
    let failed =
        || StartError::List("Не вдалося прочитати список голосів Piper. Спробуйте пізніше.".into());
    let response = client(app)
        .get(format!("{}/voices.json", app.endpoints.piper_voices))
        .send()
        .await
        .map_err(|_| failed())?;
    let body = crate::netguard::read_limited(response, MAX_LIST_BYTES)
        .await
        .map_err(|_| failed())?;
    serde_json::from_slice(&body).map_err(|_| failed())
}

/// The voices the panel offers, the site's language first, with what is already installed.
///
/// # Errors
/// [`StartError::List`] when the collection does not answer.
pub async fn offered(app: &App) -> Result<Vec<Offered>, StartError> {
    let list = list(app).await?;
    let installed: Vec<String> = {
        let data_dir = app.config.data_dir.clone();
        tokio::task::spawn_blocking(move || installed_models(&data_dir))
            .await
            .unwrap_or_default()
    };
    let mut voices: Vec<Offered> = list
        .iter()
        .filter(|(_, voice)| FAMILIES.contains(&voice.language.family.as_str()))
        .filter_map(|(key, voice)| {
            let files = plan(key, voice)?;
            let model = files.last()?;
            Some(Offered {
                key: key.clone(),
                language: crate::donatello::shorten(&voice.language.name_native, 40),
                quality: crate::donatello::shorten(&voice.quality, 10),
                speakers: voice.num_speakers.max(1),
                size_bytes: model.size,
                installed: installed.contains(key),
            })
        })
        .collect();
    voices.sort_by(|a, b| {
        let family = |key: &str| FAMILIES.iter().position(|family| key.starts_with(family));
        family(&a.key).cmp(&family(&b.key)).then(a.key.cmp(&b.key))
    });
    voices.truncate(MAX_LISTED);
    Ok(voices)
}

/// Model files already in the voices folder, by name without `.onnx`.
fn installed_models(data_dir: &Path) -> Vec<String> {
    std::fs::read_dir(data_dir.join("piper"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    entry
                        .file_name()
                        .to_str()?
                        .strip_suffix(".onnx")
                        .map(str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Starts downloading the voice; [`progress`] follows it.
///
/// # Errors
/// [`StartError::Busy`], [`StartError::Unknown`] or [`StartError::List`].
pub async fn start(app: &std::sync::Arc<App>, actor: &str, key: &str) -> Result<(), StartError> {
    if matches!(progress(app), Progress::Running { .. }) {
        return Err(StartError::Busy);
    }
    let list = list(app).await?;
    let files = list
        .get(key)
        .and_then(|voice| plan(key, voice))
        .ok_or(StartError::Unknown)?;
    let total = files.iter().map(|file| file.size).sum();
    {
        let mut all = progress_by_site()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let slot = all.entry(app.config.data_dir.clone()).or_default();
        if matches!(slot, Progress::Running { .. }) {
            return Err(StartError::Busy);
        }
        *slot = Progress::Running {
            key: key.to_owned(),
            received: 0,
            total,
        };
    }
    let _ = app.audit(actor, "piper_voice_download", key, "").await;
    let app = app.clone();
    let key = key.to_owned();
    tokio::spawn(async move {
        let data_dir = app.config.data_dir.clone();
        let outcome = download(&app, &key, &files, total).await;
        set_progress(
            &data_dir,
            match outcome {
                Ok(()) => Progress::Done { key },
                Err(error) => Progress::Failed { key, error },
            },
        );
    });
    Ok(())
}

/// Downloads every file to a `.part` beside its place, checks it, and only then puts them all in
/// place; on any failure every part is removed.
async fn download(app: &App, key: &str, files: &[Planned], total: u64) -> Result<(), String> {
    let folder = app.config.data_dir.join("piper");
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|error| format!("Не вдалося створити теку голосів: {error}"))?;
    let mut parts = Vec::new();
    let mut received = 0;
    let mut result = Ok(());
    for file in files {
        let part = folder.join(format!("{}.part", file.name));
        parts.push((part.clone(), folder.join(&file.name)));
        if let Err(error) = fetch_one(app, key, file, &part, &mut received, total).await {
            result = Err(error);
            break;
        }
    }
    if result.is_ok() {
        for (part, place) in &parts {
            if let Err(error) = tokio::fs::rename(part, place).await {
                result = Err(format!("Не вдалося зберегти голос: {error}"));
                break;
            }
        }
    }
    if result.is_err() {
        for (part, _) in &parts {
            let _ = tokio::fs::remove_file(part).await;
        }
    }
    result
}

async fn fetch_one(
    app: &App,
    key: &str,
    file: &Planned,
    part: &Path,
    received: &mut u64,
    total: u64,
) -> Result<(), String> {
    let mut response = client(app)
        .get(format!("{}/{}", app.endpoints.piper_voices, file.path))
        .send()
        .await
        .map_err(|_| "Сервер голосів Piper не відповів. Спробуйте пізніше.".to_owned())?;
    if !response.status().is_success() {
        return Err(format!(
            "Сервер голосів Piper відповів кодом {}.",
            response.status().as_u16()
        ));
    }
    let mut out = tokio::fs::File::create(part)
        .await
        .map_err(|error| format!("Не вдалося записати файл: {error}"))?;
    let mut hasher = md5::Md5::new();
    let mut size: u64 = 0;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Завантаження обірвалося. Спробуйте ще раз.".to_owned())?
    {
        size += chunk.len() as u64;
        if size > file.size {
            return Err("Файл більший, ніж каже список Piper: його не збережено.".into());
        }
        hasher.update(&chunk);
        out.write_all(&chunk)
            .await
            .map_err(|error| format!("Не вдалося записати файл: {error}"))?;
        *received += chunk.len() as u64;
        set_progress(
            &app.config.data_dir,
            Progress::Running {
                key: key.to_owned(),
                received: *received,
                total,
            },
        );
    }
    out.flush()
        .await
        .map_err(|error| format!("Не вдалося записати файл: {error}"))?;
    if size != file.size || hex::encode(hasher.finalize()) != file.md5 {
        return Err(
            "Файл не збігся з контрольною сумою зі списку Piper: його не збережено.".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn voice(key: &str, files: serde_json::Value) -> ListedVoice {
        serde_json::from_value(serde_json::json!({
            "key": key, "language": {"family": "uk", "name_native": "українська"},
            "quality": "medium", "num_speakers": 3, "files": files
        }))
        .unwrap()
    }

    const DIGEST: &str = "0123456789abcdef0123456789ABCDEF";

    #[test]
    fn a_voice_is_its_model_and_settings_with_the_lists_sizes_and_digests() {
        let key = "uk_UA-ukrainian_tts-medium";
        let files = serde_json::json!({
            "uk/uk_UA/ukrainian_tts/medium/uk_UA-ukrainian_tts-medium.onnx": {"size_bytes": 1000, "md5_digest": DIGEST},
            "uk/uk_UA/ukrainian_tts/medium/uk_UA-ukrainian_tts-medium.onnx.json": {"size_bytes": 10, "md5_digest": DIGEST},
            "uk/uk_UA/ukrainian_tts/medium/MODEL_CARD": {"size_bytes": 5, "md5_digest": DIGEST},
        });
        let planned = plan(key, &voice(key, files)).unwrap();
        let names: Vec<&str> = planned.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "uk_UA-ukrainian_tts-medium.MODEL_CARD.txt",
                "uk_UA-ukrainian_tts-medium.onnx.json",
                "uk_UA-ukrainian_tts-medium.onnx"
            ],
            "the model comes last, so a voice shows only when whole"
        );
        assert_eq!(planned[2].size, 1000);
        assert_eq!(planned[2].md5, DIGEST.to_ascii_lowercase());
    }

    #[test]
    fn paths_that_climb_out_odd_keys_and_missing_digests_are_refused() {
        let good = |path: &str| {
            serde_json::json!({
                path: {"size_bytes": 1000, "md5_digest": DIGEST},
                "uk/v.onnx.json": {"size_bytes": 10, "md5_digest": DIGEST},
            })
        };
        assert!(plan("v", &voice("v", good("uk/v.onnx"))).is_some());
        assert!(plan("v", &voice("v", good("../v.onnx"))).is_none());
        assert!(plan("v", &voice("v", good("uk//v.onnx"))).is_none());
        assert!(plan("v", &voice("v", good("/etc/v.onnx"))).is_none());
        assert!(plan("v", &voice("other", good("uk/v.onnx"))).is_none());
        assert!(plan("../v", &voice("../v", good("uk/../v.onnx"))).is_none());
        let no_digest = serde_json::json!({
            "uk/v.onnx": {"size_bytes": 1000, "md5_digest": "made-up"},
            "uk/v.onnx.json": {"size_bytes": 10, "md5_digest": DIGEST},
        });
        assert!(plan("v", &voice("v", no_digest)).is_none());
        let too_big = serde_json::json!({
            "uk/v.onnx": {"size_bytes": MAX_MODEL_BYTES + 1, "md5_digest": DIGEST},
            "uk/v.onnx.json": {"size_bytes": 10, "md5_digest": DIGEST},
        });
        assert!(plan("v", &voice("v", too_big)).is_none());
    }
}
