//! Clip jobs (requirements В-733, В-734): a signed-in viewer asks for a clip of the broadcast being
//! recorded or of a finished recording, the server cuts it in the background ([`syrnyk_media::clip`])
//! and the viewer downloads the MP4 file; the server keeps it only for a quarter of an hour. One
//! clip is made at a time and each person has at most one waiting, so clips never compete with
//! the broadcast; a clip made taller runs FFmpeg on two cores at the lowest priority.

use crate::app::App;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use syrnyk_media::clip::{
    ClipError, MAX_CLIP_SECONDS, MIN_CLIP_SECONDS, UPSCALE_HEIGHTS, ffmpeg_args, from_chunks,
    low_priority, prepare,
};
use syrnyk_media::clip_buffer::BufferedClip;

/// How long a made clip waits for its download.
const KEEP_READY: Duration = Duration::from_secs(15 * 60);
/// Clips waiting at once, for the whole site.
const MAX_WAITING: usize = 4;
/// The longest FFmpeg may take for one clip.
const CLIP_TIMEOUT: Duration = Duration::from_secs(300);
/// Folder of clips being made and waiting for download, inside the data folder.
const FOLDER: &str = "clips";

/// Where a clip is cut from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The broadcast being recorded.
    Writing,
    /// A finished recording, by its id.
    Recording(i64),
}

/// What happens to a clip, for the viewer's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ClipState {
    /// Waits for the clip before it.
    Waiting,
    /// Being cut.
    Working,
    /// Ready for download.
    Ready {
        /// Size of the file.
        bytes: u64,
    },
    /// Could not be made, with the reason in plain words.
    Failed {
        /// What went wrong.
        words: String,
    },
}

/// Why a clip is not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Too short or backwards; or a height that is not offered, or scaling of a clip longer than
    /// a minute.
    Choice,
    /// Longer than the owner allows; the longest allowed length in seconds.
    TooLong(u32),
    /// Nothing is being recorded, or no such recording.
    NoRecording,
    /// This person already waits for a clip, or the site makes too many.
    Busy,
    /// The disk has less free space than the owner's floor (requirement В-142).
    NoSpace,
}

struct Job {
    person: String,
    state: ClipState,
    dir: PathBuf,
    name: String,
    made: Instant,
    /// Length in seconds.
    seconds: f64,
    /// Kept on the site already (requirement В-121).
    kept: bool,
}

/// The clips being made and waiting for download.
#[derive(Default)]
pub struct ClipJobs {
    jobs: Mutex<HashMap<u64, Job>>,
    next: AtomicU64,
    /// One clip at a time.
    worker: tokio::sync::Mutex<()>,
}

impl ClipJobs {
    fn jobs(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Job>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, id: u64, state: ClipState) {
        if let Some(job) = self.jobs().get_mut(&id) {
            // The quarter of an hour for the download starts when the clip is ready.
            if !matches!(state, ClipState::Waiting | ClipState::Working) {
                job.made = Instant::now();
            }
            job.state = state;
        }
    }

    /// Forgets finished clips nobody downloaded in time and deletes their files.
    fn sweep(&self) {
        let old: Vec<PathBuf> = {
            let mut jobs = self.jobs();
            let gone: Vec<u64> = jobs
                .iter()
                .filter(|(_, job)| {
                    !matches!(job.state, ClipState::Waiting | ClipState::Working)
                        && job.made.elapsed() > KEEP_READY
                })
                .map(|(id, _)| *id)
                .collect();
            gone.iter()
                .filter_map(|id| jobs.remove(id))
                .map(|job| job.dir)
                .collect()
        };
        for dir in old {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn words(error: ClipError) -> String {
    match error {
        ClipError::Length => "Кліп триває від 1 секунди до 5 хвилин.".into(),
        ClipError::Outside => {
            "Цих хвилин уже немає в записі. Виберіть інший момент або спробуйте ще раз.".into()
        }
        ClipError::Files => "Сервер не зміг записати файл кліпу.".into(),
    }
}

/// Starts a clip from `start` to `end` seconds of `source`, made `upscale` pixels high if asked.
///
/// # Errors
/// [`Refusal`] says why the clip was not started.
pub async fn start(
    app: &Arc<App>,
    person: &str,
    source: Source,
    start: f64,
    end: f64,
    upscale: Option<u32>,
) -> Result<u64, Refusal> {
    let jobs = &app.recordings.clips;
    jobs.sweep();
    let chosen = super::settings(app).await.unwrap_or_default();
    let seconds = end - start;
    if upscale.is_some_and(|height| {
        !UPSCALE_HEIGHTS.contains(&height) || seconds > super::UPSCALE_UP_TO_SECONDS + 0.001
    }) || !(start.is_finite() && end.is_finite())
        || start < 0.0
        || !(MIN_CLIP_SECONDS..=MAX_CLIP_SECONDS + 0.001).contains(&seconds)
    {
        return Err(if seconds > MAX_CLIP_SECONDS + 0.001 {
            Refusal::TooLong(chosen.max_clip_seconds)
        } else {
            Refusal::Choice
        });
    }
    if seconds > f64::from(chosen.max_clip_seconds) + 0.001 {
        return Err(Refusal::TooLong(chosen.max_clip_seconds));
    }
    // Free space is checked before every clip, not only when it is kept (docs/CLIPS.md).
    if !super::kept::disk_has_room(app, chosen.min_free_gb) {
        return Err(Refusal::NoSpace);
    }
    // The newest minutes come from the clip buffer at the broadcast's own quality when it holds
    // them all; otherwise from the recording.
    let cut = match source {
        Source::Writing => match super::buffer_clip(app, start, end) {
            Some((cut, stem)) => Some((Cut::Buffer(cut), stem)),
            None => super::writing_folder(app).map(|folder| {
                let stem = stem_of(&folder);
                (Cut::Folder(folder), stem)
            }),
        },
        Source::Recording(id) => super::parts(app, id)
            .await
            .ok()
            .flatten()
            .map(|(folder, _)| (Cut::Folder(folder.clone()), stem_of(&folder))),
    };
    let (cut, stem) = cut.ok_or(Refusal::NoRecording)?;
    let id = {
        let mut list = jobs.jobs();
        let waiting = list
            .values()
            .filter(|job| matches!(job.state, ClipState::Waiting | ClipState::Working))
            .count();
        let mine = list.values().any(|job| {
            job.person == person && matches!(job.state, ClipState::Waiting | ClipState::Working)
        });
        if mine || waiting >= MAX_WAITING {
            return Err(Refusal::Busy);
        }
        let id = jobs.next.fetch_add(1, Ordering::Relaxed) + 1;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a moment of a recording, a few hours at most"
        )]
        let at = start.max(0.0) as u64;
        list.insert(
            id,
            Job {
                person: person.to_owned(),
                state: ClipState::Waiting,
                dir: app.config.data_dir.join(FOLDER).join(id.to_string()),
                name: format!("clip-{stem}-{at}.mp4"),
                made: Instant::now(),
                seconds: end - start,
                kept: false,
            },
        );
        id
    };
    let app = Arc::clone(app);
    tokio::spawn(async move {
        let jobs = &app.recordings.clips;
        let _turn = jobs.worker.lock().await;
        jobs.set(id, ClipState::Working);
        let state = make(&app, id, cut, start, end, upscale).await;
        jobs.set(id, state);
    });
    Ok(id)
}

/// Removes the working folders of clips from before a restart: their numbers start from one again,
/// and nobody can download them any more. Kept clips lie beside them and stay.
pub(super) fn remove_leftovers(data_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(data_dir.join(FOLDER)) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let numbered = name
            .to_str()
            .is_some_and(|name| name.parse::<u64>().is_ok());
        if numbered && let Err(error) = std::fs::remove_dir_all(entry.path()) {
            tracing::warn!(%error, folder = %entry.path().display(), "an old clip could not be removed");
        }
    }
}

/// Where the pictures of a clip are read from.
enum Cut {
    /// A recording's folder: its complete parts and live window.
    Folder(PathBuf),
    /// The clip buffer's bytes, already taken, and where in them the clip starts.
    Buffer(BufferedClip),
}

/// A recording's folder name without the mark of one being written: the start, Unix milliseconds.
fn stem_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().replace(".part", ""))
        .unwrap_or_default()
}

async fn make(
    app: &App,
    id: u64,
    cut: Cut,
    start: f64,
    end: f64,
    upscale: Option<u32>,
) -> ClipState {
    let dir = app.config.data_dir.join(FOLDER).join(id.to_string());
    let output = dir.join("clip.mp4");
    let ffmpeg = app.config.media.ffmpeg.clone();
    let prepared = {
        let dir = dir.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&dir).map_err(|_| ClipError::Files)?;
            match cut {
                Cut::Folder(folder) => prepare(&folder, start, end, &dir),
                Cut::Buffer(cut) => from_chunks(&cut.chunks, cut.offset, end - start, &dir),
            }
        })
        .await
        .unwrap_or(Err(ClipError::Files))
    };
    let input = match prepared {
        Ok(input) => input,
        Err(error) => {
            return ClipState::Failed {
                words: words(error),
            };
        }
    };
    let args = ffmpeg_args(&input, upscale, &output);
    let mut command = match low_priority() {
        Some(nice) => {
            let mut command = tokio::process::Command::new(nice);
            command.args(["-n", "19"]).arg(&ffmpeg).args(&args);
            command
        }
        None => {
            let mut command = tokio::process::Command::new(&ffmpeg);
            command.args(&args);
            command
        }
    };
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let finished = tokio::time::timeout(CLIP_TIMEOUT, async { command.status().await }).await;
    match finished {
        Ok(Ok(status)) if status.success() => {
            let bytes = tokio::fs::metadata(&output)
                .await
                .map(|meta| meta.len())
                .unwrap_or(0);
            if bytes == 0 {
                ClipState::Failed {
                    words: words(ClipError::Files),
                }
            } else {
                ClipState::Ready { bytes }
            }
        }
        Ok(Err(_)) => ClipState::Failed {
            words: "На сервері немає FFmpeg, тож кліп не вирізати.".into(),
        },
        _ => ClipState::Failed {
            words: "FFmpeg не зміг вирізати кліп. Спробуйте інший момент.".into(),
        },
    }
}

/// The state of a clip, for the person who asked for it.
#[must_use]
pub fn state(app: &App, id: u64, person: &str) -> Option<ClipState> {
    let jobs = app.recordings.clips.jobs();
    jobs.get(&id)
        .filter(|job| job.person == person)
        .map(|job| job.state.clone())
}

/// The file of a ready clip and the name to save it under, for the person who asked for it.
#[must_use]
pub fn file(app: &App, id: u64, person: &str) -> Option<(PathBuf, String)> {
    let jobs = app.recordings.clips.jobs();
    jobs.get(&id)
        .filter(|job| job.person == person && matches!(job.state, ClipState::Ready { .. }))
        .map(|job| (job.dir.join("clip.mp4"), job.name.clone()))
}

/// Marks a ready clip of `person` as kept on the site, once: its file, size and length. The clip
/// stays offered for download until it expires.
#[must_use]
pub fn mark_kept(app: &App, id: u64, person: &str) -> Option<(PathBuf, u64, f64)> {
    let mut jobs = app.recordings.clips.jobs();
    let job = jobs
        .get_mut(&id)
        .filter(|job| job.person == person && !job.kept)?;
    let ClipState::Ready { bytes } = job.state else {
        return None;
    };
    job.kept = true;
    Some((job.dir.join("clip.mp4"), bytes, job.seconds))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_working_folders_go_after_a_restart() {
        let data = std::env::temp_dir().join(format!("syrnyk-clip-rest-{}", std::process::id()));
        let clips = data.join(super::FOLDER);
        for folder in ["1", "27", "kept"] {
            std::fs::create_dir_all(clips.join(folder)).unwrap();
            std::fs::write(clips.join(folder).join("clip.mp4"), b"x").unwrap();
        }
        super::remove_leftovers(&data);
        let left: Vec<_> = std::fs::read_dir(&clips)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["kept"]);
        assert!(clips.join("kept/clip.mp4").exists());
        std::fs::remove_dir_all(&data).unwrap();
        // A site that never made a clip has no such folder.
        super::remove_leftovers(&data);
    }
}
