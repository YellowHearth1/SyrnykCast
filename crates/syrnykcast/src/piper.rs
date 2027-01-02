//! The server's own voices for chat read aloud (requirement В-640, owner's decision of
//! 25 December 2026: Piper, several Ukrainian voices): the same voice in every browser and in OBS,
//! also on a computer whose system has no Ukrainian voice.
//!
//! No new library: the server runs the `piper` program (github.com/rhasspy/piper) the owner put
//! next to the voices, in `<data_dir>/piper/` (its release archive unpacks to a `piper/` folder
//! there), or one on `PATH`. The arguments (`--model`, `--speaker`, `--output_file`, words on
//! the standard input) are those of its 2023.11.14-2 release. Each voice is a model file
//! `<name>.onnx` with its `<name>.onnx.json`; a model with several speakers (the Ukrainian
//! `uk_UA-ukrainian_tts-medium` has three) gives one voice per speaker. Without the program or a
//! voice nothing here runs, and the reading page keeps the browser's voices.
//!
//! Only text the server itself sent to the reading pages a moment ago is spoken, found by its
//! message id, so nobody can make the server read anything else; one reading runs at a time,
//! and the last readings are kept for the viewers' pages that ask for the same message.

use crate::app::App;
use serde::Serialize;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// Messages the reading pages got lately, whose words may be spoken.
const RECENT: usize = 60;
/// Readings kept for pages that ask for the same message and voice.
const CACHED: usize = 30;
/// A reading that takes longer than this is given up.
const TIMEOUT: Duration = Duration::from_secs(30);
/// A larger sound file is not a reading of 500 characters.
const MAX_WAV_BYTES: u64 = 16 * 1024 * 1024;
/// Most voices listed.
const MAX_VOICES: usize = 50;
/// Requests waiting for their turn; more are refused rather than held, so a flood of requests
/// cannot pile up behind one slow reading.
const MAX_WAITING: usize = 8;

/// One voice the reading page may choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Voice {
    /// `<model>` or `<model>#<speaker number>`.
    pub id: String,
    /// The model's name, and the speaker's when there are several.
    pub name: String,
    /// The language as the model names it, such as `uk_UA`.
    pub language: String,
}

/// Why nothing was spoken.
#[derive(Debug, thiserror::Error)]
pub enum PiperError {
    /// No such message was sent to the reading pages lately.
    #[error("Це повідомлення вже не читається.")]
    Unknown,
    /// No such voice.
    #[error("Такого голосу на сервері немає.")]
    Voice,
    /// The program is not there.
    #[error("На сервері немає програми piper.")]
    Missing,
    /// The program failed or took too long.
    #[error("Голос сервера не зміг прочитати повідомлення.")]
    Failed,
    /// Too many readings wait already.
    #[error("Голос сервера зараз зайнятий, спробуйте трохи згодом.")]
    Busy,
}

type Recent = VecDeque<(String, String)>;
type Cache = VecDeque<((String, String), axum::body::Bytes)>;

fn recent() -> &'static Mutex<Recent> {
    static RECENT_TEXTS: OnceLock<Mutex<Recent>> = OnceLock::new();
    RECENT_TEXTS.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn cache() -> &'static Mutex<Cache> {
    static READINGS: OnceLock<Mutex<Cache>> = OnceLock::new();
    READINGS.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// One request waiting for, or holding, the turn; counted so that at most [`MAX_WAITING`] do.
struct Waiting;

static WAITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Waiting {
    fn enter() -> Option<Self> {
        use std::sync::atomic::Ordering;
        let before = WAITING.fetch_add(1, Ordering::AcqRel);
        if before >= MAX_WAITING {
            WAITING.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

fn one_at_a_time() -> &'static tokio::sync::Semaphore {
    static TURN: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    TURN.get_or_init(|| tokio::sync::Semaphore::new(1))
}

/// Remembers the words sent to the reading pages for a message, so they may be spoken.
pub fn remember(id: &str, words: String) {
    let Ok(mut recent) = recent().lock() else {
        return;
    };
    recent.retain(|(known, _)| known != id);
    recent.push_back((id.to_owned(), words));
    while recent.len() > RECENT {
        recent.pop_front();
    }
}

fn words_of(id: &str) -> Option<String> {
    recent()
        .lock()
        .ok()?
        .iter()
        .find(|(known, _)| known == id)
        .map(|(_, words)| words.clone())
}

fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("piper")
}

/// The `piper` program: next to the voices, in the `piper/` folder its release archive unpacks
/// to, or on `PATH`.
#[must_use]
pub fn program(data_dir: &Path) -> Option<PathBuf> {
    let beside = folder(data_dir).join("piper");
    for candidate in [beside.clone(), beside.join("piper")] {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|path| path.join("piper"))
            .find(|path| path.is_file())
    })
}

/// The voices in `<data_dir>/piper/`, Ukrainian first.
#[must_use]
pub fn voices(data_dir: &Path) -> Vec<Voice> {
    let Ok(entries) = std::fs::read_dir(folder(data_dir)) else {
        return Vec::new();
    };
    let mut models: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "onnx"))
        .collect();
    models.sort();
    let mut found = Vec::new();
    for model in models {
        let Some(stem) = model.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        // Names that are safe as an argument and in an address.
        if stem.is_empty()
            || !stem
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(model.with_extension("onnx.json")) else {
            continue;
        };
        let Ok(about) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let language = about["language"]["code"]
            .as_str()
            .unwrap_or("")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(12)
            .collect::<String>();
        let speakers: Vec<(String, u64)> = about["speaker_id_map"]
            .as_object()
            .map(|map| {
                let mut list: Vec<(String, u64)> = map
                    .iter()
                    .filter_map(|(name, number)| {
                        Some((name.chars().take(40).collect(), number.as_u64()?))
                    })
                    .collect();
                list.sort_by_key(|(_, number)| *number);
                list
            })
            .unwrap_or_default();
        if speakers.len() > 1 {
            for (name, number) in speakers {
                found.push(Voice {
                    id: format!("{stem}#{number}"),
                    name: format!("{stem}: {name}"),
                    language: language.clone(),
                });
            }
        } else {
            found.push(Voice {
                id: stem.to_owned(),
                name: stem.to_owned(),
                language,
            });
        }
    }
    found.sort_by_key(|voice| !voice.language.starts_with("uk"));
    found.truncate(MAX_VOICES);
    found
}

/// Reads the words sent for message `id` with `voice` and gives back a WAV file.
///
/// # Errors
/// [`PiperError`] says why nothing was spoken.
pub async fn speak(app: &App, id: &str, voice: &str) -> Result<axum::body::Bytes, PiperError> {
    let words = words_of(id).ok_or(PiperError::Unknown)?;
    let data_dir = app.config.data_dir.clone();
    let chosen = voices(&data_dir)
        .into_iter()
        .find(|known| known.id == voice)
        .ok_or(PiperError::Voice)?;
    let key = (id.to_owned(), chosen.id.clone());
    let cached = |key: &(String, String)| {
        cache().lock().ok().and_then(|cache| {
            cache
                .iter()
                .find(|(known, _)| known == key)
                .map(|(_, wav)| wav.clone())
        })
    };
    if let Some(wav) = cached(&key) {
        return Ok(wav);
    }
    let program = program(&data_dir).ok_or(PiperError::Missing)?;
    let _waiting = Waiting::enter().ok_or(PiperError::Busy)?;
    let _turn = one_at_a_time()
        .acquire()
        .await
        .map_err(|_| PiperError::Failed)?;
    // Another page may have asked for the same reading while this one waited.
    if let Some(wav) = cached(&key) {
        return Ok(wav);
    }
    let (model, speaker) = match chosen.id.split_once('#') {
        Some((model, speaker)) => (model.to_owned(), Some(speaker.to_owned())),
        None => (chosen.id.clone(), None),
    };
    let output = std::env::temp_dir().join(format!(
        "syrnyk-piper-{}.wav",
        crate::crypto::random_id().map_err(|_| PiperError::Failed)?
    ));
    let mut command = crate::aside::command(program, crate::aside::SOON);
    command
        .arg("--model")
        .arg(folder(&data_dir).join(format!("{model}.onnx")))
        .arg("--output_file")
        .arg(&output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(speaker) = speaker {
        command.arg("--speaker").arg(speaker);
    }
    let result = tokio::time::timeout(TIMEOUT, async {
        let mut child = crate::aside::spawn(&mut command, crate::aside::SOON)
            .map_err(|_| PiperError::Missing)?;
        if let Some(mut stdin) = child.stdin.take() {
            // One line: piper reads a line as one sentence group.
            let line = words.replace(['\n', '\r'], " ");
            stdin
                .write_all(line.as_bytes())
                .await
                .map_err(|_| PiperError::Failed)?;
            stdin
                .write_all(b"\n")
                .await
                .map_err(|_| PiperError::Failed)?;
        }
        let status = child.wait().await.map_err(|_| PiperError::Failed)?;
        if !status.success() {
            return Err(PiperError::Failed);
        }
        let size = tokio::fs::metadata(&output)
            .await
            .map_err(|_| PiperError::Failed)?
            .len();
        if size > MAX_WAV_BYTES {
            return Err(PiperError::Failed);
        }
        tokio::fs::read(&output)
            .await
            .map_err(|_| PiperError::Failed)
    })
    .await;
    let _ = tokio::fs::remove_file(&output).await;
    let wav = result.map_err(|_| PiperError::Failed)??;
    if !wav.starts_with(b"RIFF") {
        return Err(PiperError::Failed);
    }
    let wav = axum::body::Bytes::from(wav);
    if let Ok(mut cache) = cache().lock() {
        cache.push_back((key, wav.clone()));
        while cache.len() > CACHED {
            cache.pop_front();
        }
    }
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_few_readings_wait_at_once() {
        let held: Vec<Waiting> = (0..MAX_WAITING)
            .map(|_| Waiting::enter().unwrap())
            .collect();
        assert!(Waiting::enter().is_none());
        drop(held);
        assert!(Waiting::enter().is_some());
    }

    #[test]
    fn a_voice_name_cannot_leave_the_folder() {
        let folder = std::env::temp_dir().join(format!(
            "syrnyk-piper-names-{}",
            crate::crypto::random_id().unwrap()
        ));
        std::fs::create_dir_all(folder.join("piper")).unwrap();
        for name in ["good", "bad name", "évil"] {
            std::fs::write(folder.join("piper").join(format!("{name}.onnx")), b"x").unwrap();
            std::fs::write(
                folder.join("piper").join(format!("{name}.onnx.json")),
                br#"{"language": {"code": "uk_UA"}}"#,
            )
            .unwrap();
        }
        let found: Vec<String> = voices(&folder).into_iter().map(|voice| voice.id).collect();
        assert_eq!(found, ["good"]);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
