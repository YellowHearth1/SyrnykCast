//! A recording as one file, for the owner: to cut it in an editor or to put it on YouTube.
//!
//! The site keeps a recording in parts, with the sound as the browsers sent it (Opus), which many
//! editors do not open. FFmpeg joins the parts without touching the picture and makes the sound
//! AAC. The file is a copy beside the recordings, made when the owner asks and removed a day later.

use super::{folder, is_recording_name, parts, settings};
use crate::app::{App, AppError};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use syrnyk_media::clip::low_priority;
use syrnyk_media::record::Part;
use tokio::io::{AsyncBufReadExt, BufReader};

/// Inside the recordings folder. Its name is no recording's, so neither the list nor the limits of
/// the recordings see it.
const FOLDER: &str = "whole";
/// How long a ready file waits for its owner.
const KEEP_READY: Duration = Duration::from_secs(24 * 60 * 60);
const GB: u64 = 1_000_000_000;

/// The file being made now, and why the last ones were not made.
#[derive(Default)]
pub struct Wholes(Mutex<Work>);

#[derive(Default)]
struct Work {
    making: Option<Making>,
    /// Recording and what to tell the owner.
    failed: BTreeMap<i64, String>,
}

struct Making {
    recording: i64,
    percent: u8,
    task: tokio::task::AbortHandle,
}

/// How one recording's file stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum WholeState {
    /// Nobody asked for it, or it was removed.
    None,
    /// FFmpeg joins the parts.
    Making {
        /// Done so far, 0 to 99.
        percent: u8,
    },
    /// It can be downloaded.
    Ready {
        /// Its size.
        bytes: u64,
        /// When it is removed, Unix milliseconds.
        until_ms: i64,
    },
    /// It was not made.
    Failed {
        /// Why, in words for the owner.
        words: String,
    },
}

/// Why no file is made now.
#[derive(Debug, thiserror::Error)]
pub enum WholeError {
    /// No such recording, or it has no complete part.
    #[error("Такого запису немає.")]
    Missing,
    /// One at a time: two would only slow each other down.
    #[error("Зараз готується файл іншого запису. Зачекайте, доки він буде готовий.")]
    Busy,
    /// The copy would not fit.
    #[error(
        "На диску замало місця: копія займе близько {need_gb} ГБ, а «Лишати вільними на диску» має лишитися незайманим."
    )]
    NoSpace {
        /// Gigabytes the copy takes.
        need_gb: u64,
    },
    /// The database failed.
    #[error(transparent)]
    Internal(#[from] AppError),
}

impl Wholes {
    fn work(&self) -> std::sync::MutexGuard<'_, Work> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn dir(app: &App) -> PathBuf {
    folder(app).join(FOLDER)
}

fn ready_file(app: &App, id: i64) -> PathBuf {
    dir(app).join(format!("{id}.mp4"))
}

/// When a file made at `made` goes away.
fn until_ms(made: std::time::SystemTime) -> i64 {
    made.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|age| i64::try_from((age + KEEP_READY).as_millis()).ok())
        .unwrap_or(0)
}

fn on_disk(app: &App, id: i64) -> Option<WholeState> {
    let info = std::fs::metadata(ready_file(app, id)).ok()?;
    Some(WholeState::Ready {
        bytes: info.len(),
        until_ms: until_ms(info.modified().ok()?),
    })
}

/// How the file of this recording stands.
#[must_use]
pub fn state(app: &App, id: i64) -> WholeState {
    let work = app.recordings.wholes.work();
    if let Some(making) = work.making.as_ref().filter(|one| one.recording == id) {
        return WholeState::Making {
            percent: making.percent,
        };
    }
    if let Some(words) = work.failed.get(&id) {
        return WholeState::Failed {
            words: words.clone(),
        };
    }
    drop(work);
    on_disk(app, id).unwrap_or(WholeState::None)
}

/// The ready file of a recording.
#[must_use]
pub fn file(app: &App, id: i64) -> Option<PathBuf> {
    let path = ready_file(app, id);
    path.is_file().then_some(path)
}

/// Every recording with a file ready or on its way, for the panel's list.
#[must_use]
pub fn all(app: &App, recordings: impl Iterator<Item = i64>) -> BTreeMap<i64, WholeState> {
    recordings
        .map(|id| (id, state(app, id)))
        .filter(|(_, state)| *state != WholeState::None)
        .collect()
}

/// What FFmpeg reads: the parts in order, with the lengths the recorder noted.
fn parts_list(recording: &str, parts: &[Part]) -> String {
    let mut list = String::from("ffconcat version 1.0\n");
    for part in parts {
        // Both names are digits and fixed words, checked where they were read.
        let _ = writeln!(list, "file '../{recording}/{}'", part.file);
        let _ = writeln!(list, "duration {:.6}", part.end - part.start);
    }
    list
}

fn ffmpeg_args(list: &Path, output: &Path) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> = [
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-progress",
        "pipe:1",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    args.push(list.into());
    args.extend(
        [
            "-map",
            "0:v:0?",
            "-map",
            "0:a:0?",
            "-c:v",
            "copy",
            // A gap between parts stays silence, so the sound never drifts from the picture.
            "-af",
            "aresample=async=1",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-f",
            "mp4",
        ]
        .into_iter()
        .map(std::ffi::OsString::from),
    );
    args.push(output.into());
    args
}

/// The share done, from a line of FFmpeg's `-progress`.
fn percent_of(line: &str, total: f64) -> Option<u8> {
    let done: f64 = line.strip_prefix("out_time_us=")?.trim().parse().ok()?;
    let share = (done / 1_000_000.0 / total.max(0.001) * 100.0).clamp(0.0, 99.0);
    // Between 0 and 99 by the line above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(share as u8)
}

/// Starts making the file of a recording; asked again while it is made or ready, changes nothing.
///
/// # Errors
/// Fails when there is no such recording, another file is being made, the copy would not fit or
/// the database fails.
pub async fn start(app: &Arc<App>, id: i64) -> Result<(), WholeError> {
    let Some((path, parts)) = parts(app, id).await? else {
        return Err(WholeError::Missing);
    };
    let recording = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| is_recording_name(name))
        .ok_or(WholeError::Missing)?;
    let bytes: u64 = parts
        .iter()
        .filter_map(|part| std::fs::metadata(path.join(&part.file)).ok())
        .map(|info| info.len())
        .sum();
    if parts.is_empty() || bytes == 0 {
        return Err(WholeError::Missing);
    }
    // The sound may grow a little; the picture stays as it is.
    let need = bytes + bytes / 20;
    let floor = u64::from(settings(app).await?.min_free_gb) * GB;
    if file(app, id).is_none()
        && crate::disk::free_bytes(&folder(app)).is_some_and(|free| free < need + floor)
    {
        return Err(WholeError::NoSpace {
            need_gb: need.div_ceil(GB),
        });
    }
    let mut work = app.recordings.wholes.work();
    match &work.making {
        Some(making) if making.recording == id => return Ok(()),
        Some(_) => return Err(WholeError::Busy),
        None if file(app, id).is_some() => return Ok(()),
        None => {}
    }
    work.failed.remove(&id);
    let task = tokio::spawn({
        let app = Arc::clone(app);
        async move {
            let made = make(&app, id, &recording, &parts).await;
            let mut work = app.recordings.wholes.work();
            work.making = None;
            if let Err(words) = made {
                work.failed.insert(id, words);
            }
        }
    });
    work.making = Some(Making {
        recording: id,
        percent: 0,
        task: task.abort_handle(),
    });
    Ok(())
}

async fn make(app: &App, id: i64, recording: &str, parts: &[Part]) -> Result<(), String> {
    let failed = |error: std::io::Error| {
        tracing::warn!(%error, "a recording was not joined into one file");
        "Не вдалося записати файл на диск.".to_owned()
    };
    let dir = dir(app);
    tokio::fs::create_dir_all(&dir).await.map_err(failed)?;
    let list = dir.join(format!("{id}.txt"));
    let making = dir.join(format!("{id}.tmp"));
    tokio::fs::write(&list, parts_list(recording, parts))
        .await
        .map_err(failed)?;
    let total: f64 = parts.iter().map(|part| part.end - part.start).sum();
    let result = join(app, id, total, &list, &making).await;
    let _ = tokio::fs::remove_file(&list).await;
    if let Err(words) = result {
        let _ = tokio::fs::remove_file(&making).await;
        return Err(words);
    }
    tokio::fs::rename(&making, ready_file(app, id))
        .await
        .map_err(failed)
}

/// Runs FFmpeg, last in line for the processor, and notes how far it is.
async fn join(app: &App, id: i64, total: f64, list: &Path, output: &Path) -> Result<(), String> {
    let ffmpeg = &app.config.media.ffmpeg;
    let args = ffmpeg_args(list, output);
    let mut command = match low_priority() {
        Some(nice) => {
            let mut command = tokio::process::Command::new(nice);
            command.args(["-n", "19"]).arg(ffmpeg).args(&args);
            command
        }
        None => {
            let mut command = tokio::process::Command::new(ffmpeg);
            command.args(&args);
            command
        }
    };
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "На сервері немає FFmpeg, тож файл не зробити.".to_owned())?;
    if let Some(told) = child.stdout.take() {
        let mut lines = BufReader::new(told).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let Some(percent) = percent_of(&line, total) else {
                continue;
            };
            let mut work = app.recordings.wholes.work();
            if let Some(making) = work.making.as_mut().filter(|one| one.recording == id) {
                making.percent = percent;
            }
        }
    }
    match child.wait().await {
        Ok(status) if status.success() => Ok(()),
        _ => Err("FFmpeg не зміг з'єднати частини запису.".to_owned()),
    }
}

/// Stops making the file of a recording, or removes the ready one.
pub async fn remove(app: &App, id: i64) {
    {
        let mut work = app.recordings.wholes.work();
        work.failed.remove(&id);
        if let Some(making) = work.making.take_if(|one| one.recording == id) {
            // The dropped task takes FFmpeg with it.
            making.task.abort();
        }
    }
    for ending in ["mp4", "tmp", "txt"] {
        let _ = tokio::fs::remove_file(dir(app).join(format!("{id}.{ending}"))).await;
    }
}

/// Removes the files whose day is over, and what a stopped server left half-made.
pub fn tidy(app: &App) {
    let making = app
        .recordings
        .wholes
        .work()
        .making
        .as_ref()
        .map(|one| one.recording.to_string());
    let Ok(entries) = std::fs::read_dir(dir(app)) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if making.is_some() && path.file_stem().and_then(|name| name.to_str()) == making.as_deref()
        {
            continue;
        }
        let ready = path.extension().is_some_and(|ending| ending == "mp4");
        let age = entry
            .metadata()
            .and_then(|info| info.modified())
            .ok()
            .and_then(|made| made.elapsed().ok());
        if !ready || age.is_some_and(|age| age >= KEEP_READY) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_gets_the_parts_in_order_with_their_lengths() {
        let part = |file: &str, start: f64, end: f64| Part {
            file: file.into(),
            start,
            end,
        };
        assert_eq!(
            parts_list(
                "1700000000000",
                &[
                    part("part-00000.mp4", 0.0, 900.04),
                    part("part-00001.mp4", 900.04, 1000.0)
                ]
            ),
            "ffconcat version 1.0\n\
             file '../1700000000000/part-00000.mp4'\nduration 900.040000\n\
             file '../1700000000000/part-00001.mp4'\nduration 99.960000\n"
        );
    }

    #[test]
    fn the_share_done_comes_from_ffmpegs_own_words() {
        assert_eq!(percent_of("out_time_us=5000000", 10.0), Some(50));
        assert_eq!(percent_of("out_time_us=99000000", 10.0), Some(99));
        // The first line comes before any frame.
        assert_eq!(percent_of("out_time_us=N/A", 10.0), None);
        assert_eq!(percent_of("out_time_us=-20000", 10.0), Some(0));
        assert_eq!(percent_of("speed=40x", 10.0), None);
    }
}
