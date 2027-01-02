//! Recordings of broadcasts for watching later (requirement В-708).
//!
//! The media relay feeds a recorder ([`syrnyk_media::record`]) that writes each broadcast into
//! the folder `<data>/recordings/<start>/` as MP4 parts of a few minutes, without re-encoding. This module holds the owner's choice
//! (off by default), keeps the list of recordings in the database, and removes old ones: after
//! the chosen number of days and when the recordings outgrow their space, oldest first. A
//! recording marked «Keep» is never removed automatically. The recording stops by itself before
//! the disk's free space falls below the owner's floor; the broadcast goes on.

pub mod clips;
pub mod kept;
pub mod whole;

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use syrnyk_media::clip_buffer::{BUFFER_SECONDS, BufferView, ClipBuffer, DEFAULT_SECONDS};
use syrnyk_media::live_window::{LiveWindow, read_window};
use syrnyk_media::record::{
    DiskGuard, Finished, PART_SECONDS, Part, RecordQuality, RecordState, Recorder, WRITING_SUFFIX,
    done_path, folder_bytes, read_parts, tidy,
};

/// Database key of the owner's choice.
const SETTING: &str = "recordings";
/// Folder inside the data folder.
const FOLDER: &str = "recordings";
/// A recording's cover inside its folder.
const COVER: &str = "cover.jpg";
/// Height of a cover: enough for a card in a messenger.
const COVER_HEIGHT: u32 = 540;
const GB: u64 = 1_000_000_000;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How often old recordings are removed while the server runs.
pub const CLEANUP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3600);
/// Limits of the owner's numbers: up to ten years, up to 100 TB.
const MAX_DAYS: u32 = 3650;
const MAX_GB: u32 = 100_000;
/// The highest daily limit of clips the panel offers.
const MAX_CLIPS_PER_DAY: u32 = 1000;
/// Lengths the owner may allow for one clip, in seconds (requirement В-119).
pub const CLIP_SECONDS: std::ops::RangeInclusive<u32> = 60..=300;
/// Clips up to this long may be made taller: scaling a longer one would hold the server's two
/// encoding cores for minutes.
pub const UPSCALE_UP_TO_SECONDS: f64 = 60.0;

/// The owner's choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingSettings {
    /// Record every broadcast. Off until the owner switches it on.
    pub enabled: bool,
    /// Recordings older than this are removed; 0 keeps them until the space runs out.
    pub keep_days: u32,
    /// All recordings together stay below this many gigabytes.
    pub max_gb: u32,
    /// Recording stops before the disk's free space falls below this many gigabytes, like
    /// clips (requirement В-142), so the site and the system always have room.
    pub min_free_gb: u32,
    /// Length of one part in seconds. Not in the panel: the default suits every site, and tests
    /// make it short to cross parts quickly.
    pub part_seconds: u32,
    /// Encoder, size and bitrates of the recording (requirement В-711); by default the broadcast
    /// is kept as it is.
    pub quality: RecordQuality,
    /// Seconds of the broadcast kept in memory at its own quality for clips and going back
    /// (requirements В-119, В-122); 0 switches the buffer off. It works with recordings off too.
    pub buffer_seconds: u32,
    /// All clips kept on the site together stay below this many gigabytes; the oldest go first
    /// (docs/CLIPS.md).
    pub clips_gb: u32,
    /// Clips one person may show in the chat in 24 hours; 0 sets no limit. Moderators and the
    /// owner are not limited.
    pub clips_per_day: u32,
    /// The longest clip viewers may make, in seconds: from a minute to five (requirement В-119).
    pub max_clip_seconds: u32,
    /// The chat of the broadcast shows beside its recording. Off until the owner turns it on: the
    /// site's chat alone shows a newcomer only its last messages.
    pub show_chat: bool,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            keep_days: 30,
            max_gb: 100,
            min_free_gb: 50,
            part_seconds: PART_SECONDS,
            quality: RecordQuality::default(),
            buffer_seconds: DEFAULT_SECONDS,
            clips_gb: 20,
            clips_per_day: 5,
            max_clip_seconds: 60,
            show_chat: false,
        }
    }
}

impl RecordingSettings {
    /// Whether the numbers are within their limits.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.keep_days <= MAX_DAYS
            && (1..=MAX_GB).contains(&self.max_gb)
            && (1..=MAX_GB).contains(&self.min_free_gb)
            && (2..=1800).contains(&self.part_seconds)
            && self.quality.is_valid()
            && (self.buffer_seconds == 0 || BUFFER_SECONDS.contains(&self.buffer_seconds))
            && (1..=MAX_GB).contains(&self.clips_gb)
            && self.clips_per_day <= MAX_CLIPS_PER_DAY
            && CLIP_SECONDS.contains(&self.max_clip_seconds)
    }

    /// Whether `other` records and keeps the buffer as these settings do, differing at most in
    /// the clip limits, so the recorder need not start again.
    #[must_use]
    pub fn records_like(&self, other: &Self) -> bool {
        Self {
            clips_gb: other.clips_gb,
            clips_per_day: other.clips_per_day,
            max_clip_seconds: other.max_clip_seconds,
            show_chat: other.show_chat,
            ..self.clone()
        } == *other
    }
}

/// The running recorder.
#[derive(Default)]
pub struct RecordingControl {
    recorder: Mutex<Option<Recorder>>,
    /// The last minutes in memory (requirements В-119, В-122).
    buffer: Mutex<Option<ClipBuffer>>,
    /// Clips being cut from recordings (requirements В-733, В-734).
    pub(crate) clips: clips::ClipJobs,
    /// Held while a recording's cover is made, one at a time.
    covers: tokio::sync::Mutex<()>,
    /// Recordings joined into one file for the owner.
    pub(crate) wholes: whole::Wholes,
}

/// One recording as the pages list it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recording {
    /// Database id.
    pub id: i64,
    /// Folder name inside the recordings folder.
    #[serde(skip)]
    pub file: String,
    /// The broadcast's title when the recording started.
    pub title: String,
    /// When the recording started, Unix milliseconds.
    pub started_at: i64,
    /// Length; 0 when unknown (a recording interrupted by a crash).
    pub duration_ms: i64,
    /// Size of the file.
    pub bytes: i64,
    /// Marked «Keep»: never removed automatically.
    pub keep: bool,
}

/// The recordings folder.
#[must_use]
pub fn folder(app: &App) -> PathBuf {
    app.config.data_dir.join(FOLDER)
}

/// The owner's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<RecordingSettings, AppError> {
    Ok(app.load_setting(SETTING).await?.unwrap_or_default())
}

/// Stores the choice and applies it.
///
/// # Errors
/// Fails when the database fails or the recorder cannot start.
pub async fn save(app: &Arc<App>, value: &RecordingSettings) -> Result<(), AppError> {
    let before = settings(app).await?;
    app.save_setting(SETTING, value).await?;
    // The clip limits are read when a clip is kept: changing them during a broadcast never cuts
    // the recording or empties the buffer.
    if !before.records_like(value) {
        apply(app).await?;
    }
    cleanup(app).await
}

/// What the recorder is doing; `None` while recordings are off.
#[must_use]
pub fn state(app: &App) -> Option<RecordState> {
    app.recordings
        .recorder
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(Recorder::state)
}

/// What a viewer's player needs to go back in the broadcast being recorded (requirement В-733).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rewind {
    /// Why going back is not possible now: `off` (recordings are switched off), `waiting` (no
    /// recording yet: the broadcast has not started or has just started), `stopped` (the recorder
    /// stopped by itself: no FFmpeg, a codec it cannot take, a full disk). Empty when possible.
    pub reason: &'static str,
    /// The recording's start, Unix milliseconds; a new number means a new recording.
    pub recording: u64,
    /// The recorded picture height, for «Recording: 480p»; 0 while unknown.
    pub height: u32,
    /// Complete parts of the recording, on its timeline.
    pub parts: Vec<Part>,
    /// The last minutes, the part being written included; absent until FFmpeg writes them.
    pub window: Option<LiveWindow>,
    /// The last minutes at the broadcast's own quality, from memory (requirements В-119, В-122).
    pub buffer: Option<BufferWindow>,
}

/// The clip buffer on the timeline of going back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BufferWindow {
    /// The type a media source is asked for, codecs included.
    pub mime: String,
    /// Picture height: the broadcast's own.
    pub height: u32,
    /// Added to the pieces' own media times to place them on this timeline; a media source takes
    /// it as its timestamp offset.
    pub offset: f64,
    /// The pieces, by sequence number, on this timeline.
    pub pieces: Vec<BufferPiece>,
}

/// One piece of the clip buffer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BufferPiece {
    /// Asked for as `/api/v1/rewind/buffer/<seq>`.
    pub seq: u64,
    /// Where it begins on the timeline of going back.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
}

impl Rewind {
    fn unavailable(reason: &'static str) -> Self {
        Self {
            reason,
            recording: 0,
            height: 0,
            parts: Vec::new(),
            window: None,
            buffer: None,
        }
    }
}

/// What the clip buffer holds; `None` when it is off or holds nothing yet.
fn buffer_view(app: &App) -> Option<BufferView> {
    app.recordings
        .buffer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(ClipBuffer::view)
}

/// The newest keyframe of the broadcast; `None` when the clip buffer is off or still empty.
pub(crate) fn newest_picture(app: &App) -> Option<syrnyk_media::clip_buffer::KeyPicture> {
    app.recordings
        .buffer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(ClipBuffer::newest_picture)
}

/// Whether the buffer holds the same broadcast as the recording: the distance between their
/// first pictures by media time agrees with the distance by the wall clock. Then the buffer's
/// times plus the returned shift are the recording's times.
fn shift_onto_recording(view: &BufferView, started_ms: u64, start_media: f64) -> Option<f64> {
    let by_media = view.start_media - start_media;
    #[expect(
        clippy::cast_precision_loss,
        reason = "Unix milliseconds stay far below 2^52"
    )]
    let by_clock = (view.started_ms as f64 - started_ms as f64) / 1000.0;
    ((by_media - by_clock).abs() < 5.0).then_some(by_media)
}

/// The buffer placed on a timeline `shift` seconds after its own.
fn place_buffer(view: &BufferView, shift: f64) -> BufferWindow {
    BufferWindow {
        mime: view.mime.clone(),
        height: view.height,
        offset: shift - view.media_start,
        pieces: view
            .pieces
            .iter()
            .map(|&(seq, start, end)| BufferPiece {
                seq,
                start: start + shift,
                end: end + shift,
            })
            .filter(|piece| piece.start >= 0.0)
            .collect(),
    }
}

/// The timeline a live clip is cut on, and where the buffer lies on it: the recording's while one
/// is written (`None` when the buffer holds another broadcast), otherwise the buffer's own.
fn live_timeline(app: &App, view: Option<&BufferView>) -> (Option<PathBuf>, Option<f64>) {
    if let Some(RecordState::Recording {
        started_ms,
        start_media,
        ..
    }) = state(app)
        && let Some(writing) = writing_folder(app)
    {
        let shift = view.and_then(|view| shift_onto_recording(view, started_ms, start_media));
        return (Some(writing), shift);
    }
    (None, view.map(|_| 0.0))
}

/// Where the broadcast is now on the timeline live clips are cut on, so «!кліп» (В-126) can take
/// its last seconds; `None` while the clip buffer holds nothing of this broadcast.
pub(crate) fn live_edge(app: &App) -> Option<f64> {
    let view = buffer_view(app)?;
    let (_, shift) = live_timeline(app, Some(&view));
    let end = view.pieces.last()?.2;
    Some(end + shift?)
}

/// The bytes of a live clip from the buffer, when it holds the whole clip: chunks of one
/// fragmented MP4, where in it the clip starts, and the name's stem (the timeline's start).
pub(crate) fn buffer_clip(
    app: &App,
    start: f64,
    end: f64,
) -> Option<(syrnyk_media::clip_buffer::BufferedClip, String)> {
    let view = buffer_view(app)?;
    let (writing, shift) = live_timeline(app, Some(&view));
    let shift = shift?;
    let stem = writing
        .as_ref()
        .and_then(|folder| folder.file_name())
        .map_or_else(
            || view.started_ms.to_string(),
            |name| name.to_string_lossy().replace(WRITING_SUFFIX, ""),
        );
    let cut = app
        .recordings
        .buffer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()?
        .clip(start - shift, end - shift)
        .ok()?;
    Some((cut, stem))
}

/// The buffer's init piece or one of its pieces, for a viewer's media source.
#[must_use]
pub fn buffer_bytes(app: &App, piece: Option<u64>) -> Option<Arc<[u8]>> {
    let guard = app
        .recordings
        .buffer
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let buffer = guard.as_ref()?;
    match piece {
        None => buffer.init(),
        Some(seq) => buffer.piece(seq),
    }
}

/// Why the clip buffer holds nothing (FFmpeg missing, a codec it cannot take), for the panel.
#[must_use]
pub fn buffer_problem(app: &App) -> Option<String> {
    app.recordings
        .buffer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(ClipBuffer::problem)
}

/// The folder of the recording being written, when there is one.
#[must_use]
pub fn writing_folder(app: &App) -> Option<PathBuf> {
    let Some(RecordState::Recording { file, .. }) = state(app) else {
        return None;
    };
    // The recorder names the folder itself; the check keeps a wrong name inside the folder.
    let stem = file.strip_suffix(WRITING_SUFFIX)?;
    is_recording_name(stem).then(|| folder(app).join(&file))
}

/// The recorded height: the broadcast's own, or the owner's choice when it is lower.
fn recorded_height(source: u32, chosen: u32) -> u32 {
    match (source, chosen) {
        (0, chosen) => chosen,
        (source, 0) => source,
        (source, chosen) => source.min(chosen),
    }
}

/// The state of going back in the current broadcast.
///
/// # Errors
/// Fails when the database fails.
pub async fn rewind(app: &App) -> Result<Rewind, AppError> {
    let chosen = settings(app).await?;
    let view = buffer_view(app);
    // Without a recording, the buffer alone lets viewers go back a minute or a few.
    let buffer_only = |reason: &'static str| match &view {
        Some(view) => Rewind {
            reason: "",
            recording: view.started_ms,
            height: view.height,
            parts: Vec::new(),
            window: None,
            buffer: Some(place_buffer(view, 0.0)),
        },
        None => Rewind::unavailable(reason),
    };
    if !chosen.enabled {
        return Ok(buffer_only(if chosen.buffer_seconds > 0 {
            "waiting"
        } else {
            "off"
        }));
    }
    let (started_ms, height, start_media) = match state(app) {
        Some(RecordState::Recording {
            started_ms,
            height,
            start_media,
            ..
        }) => (started_ms, height, start_media),
        Some(RecordState::Stopped { .. }) => return Ok(buffer_only("stopped")),
        _ => return Ok(buffer_only("waiting")),
    };
    let Some(writing) = writing_folder(app) else {
        return Ok(buffer_only("waiting"));
    };
    let (parts, window) =
        tokio::task::spawn_blocking(move || (read_parts(&writing), read_window(&writing)))
            .await
            .unwrap_or_default();
    let buffer = view.as_ref().and_then(|view| {
        shift_onto_recording(view, started_ms, start_media).map(|shift| place_buffer(view, shift))
    });
    Ok(Rewind {
        reason: "",
        recording: started_ms,
        height: recorded_height(height, chosen.quality.height),
        parts,
        window,
        buffer,
    })
}

/// Starts the recorder when the owner switched recordings on, or stops it. Replacing the
/// recorder ends a recording in progress; the next broadcast starts a new one.
///
/// # Errors
/// Fails when the settings cannot be read or the recorder cannot start.
pub async fn apply(app: &Arc<App>) -> Result<(), AppError> {
    let mut chosen = settings(app).await?;
    // Nothing of a rehearsal is kept, not even for going back or clips.
    if app.rehearsal.is_on() {
        chosen.enabled = false;
        chosen.buffer_seconds = 0;
    }
    app.media.set_clip_buffer(None);
    let old = app
        .recordings
        .buffer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    drop(old);
    if chosen.buffer_seconds > 0 {
        let (buffer, link) = ClipBuffer::start(
            &app.config.media.ffmpeg,
            chosen.buffer_seconds,
            &folder(app),
        )?;
        app.media.set_clip_buffer(Some(link));
        *app.recordings
            .buffer
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(buffer);
    }
    app.media.set_recorder(None);
    let old = app
        .recordings
        .recorder
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    drop(old);
    if !chosen.enabled {
        return Ok(());
    }
    let dir = folder(app);
    let (finished_tx, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let writing = Arc::new(AtomicU64::new(0));
    let (recorder, link) = Recorder::start(
        &app.config.media.ffmpeg,
        &dir,
        chosen.part_seconds,
        chosen.quality.clone(),
        disk_guard(&dir, &chosen, Arc::clone(&writing)),
        finished_tx,
    )?;
    app.media.set_recorder(Some(link));
    *app.recordings
        .recorder
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(recorder);
    let app = Arc::clone(app);
    tokio::spawn(async move {
        let budget = u64::from(chosen.max_gb) * GB;
        let mut tick = tokio::time::interval(MAKE_ROOM_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                done = finished.recv() => {
                    let Some(done) = done else { return };
                    writing.store(0, Ordering::Relaxed);
                    if let Err(error) = add_finished(&app, &done).await {
                        tracing::warn!(%error, folder = %done.folder.display(), "a recording was not listed");
                    }
                }
                _ = tick.tick() => {
                    let written = writing.load(Ordering::Relaxed);
                    if written == 0 {
                        continue;
                    }
                    // A long broadcast makes its room as it grows, instead of stopping when the
                    // recordings together reach their space.
                    let ahead = written.saturating_add(MAKE_ROOM_AHEAD.min(budget / 10));
                    if let Err(error) = cleanup_for(&app, ahead).await {
                        tracing::warn!(%error, "old recordings could not make room for the new one");
                    }
                }
            }
        }
    });
    Ok(())
}

/// Why the disk has no room for more recording, as a key the panel explains.
pub const FREE_SPACE_LOW: &str = "free_space";
/// The recordings reached the space the owner gave them.
pub const SPACE_USED_UP: &str = "space_used";

/// How often a running recording makes room for itself by removing the oldest ones.
const MAKE_ROOM_EVERY: Duration = Duration::from_secs(15);
/// The room made ahead of a running recording, or a tenth of the chosen space when that is less.
const MAKE_ROOM_AHEAD: u64 = 512 * 1024 * 1024;
/// How long the measured space of the other recordings holds.
const MEASURED_FOR: Duration = Duration::from_secs(60);

/// The check the recorder asks before it starts and every ten seconds; it also notes in `writing`
/// how much the running recording takes. The space of the other recordings is measured every
/// minute, and again before the recording is stopped for it.
fn disk_guard(dir: &Path, chosen: &RecordingSettings, writing: Arc<AtomicU64>) -> DiskGuard {
    let dir = dir.to_owned();
    let floor = u64::from(chosen.min_free_gb) * GB;
    let budget = u64::from(chosen.max_gb) * GB;
    let measured = Mutex::new(None::<(Instant, u64)>);
    Arc::new(move |current| {
        writing.store(current, Ordering::Relaxed);
        let mut measured = measured.lock().unwrap_or_else(PoisonError::into_inner);
        let free = crate::disk::free_bytes(&dir);
        if let Some((at, others)) = *measured
            && at.elapsed() < MEASURED_FOR
            && let Ok(()) = room_left(free, floor, others + current, budget)
        {
            return Ok(());
        }
        let others = recordings_bytes(&dir);
        *measured = Some((Instant::now(), others));
        room_left(free, floor, others + current, budget)
    })
}

/// Whether recording may go on: the free space stays above the floor and the recordings within
/// their budget. Unknown free space does not stop a recording.
fn room_left(free: Option<u64>, floor: u64, used: u64, budget: u64) -> Result<(), String> {
    if free.is_some_and(|free| free < floor) {
        return Err(FREE_SPACE_LOW.to_owned());
    }
    if used >= budget {
        return Err(SPACE_USED_UP.to_owned());
    }
    Ok(())
}

/// Whether `name` is the folder of a finished recording (its start in Unix milliseconds), so a
/// name from the database can never lead outside the recordings folder.
fn is_recording_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 20 && name.bytes().all(|b| b.is_ascii_digit())
}

/// Bytes of the finished recordings.
fn recordings_bytes(dir: &Path) -> u64 {
    finished_folders(dir)
        .iter()
        .map(|folder| folder_bytes(folder))
        .sum()
}

/// The folders of the finished recordings, oldest first; none when `dir` cannot be read.
pub(crate) fn finished_folders(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| is_recording_name(&entry.file_name().to_string_lossy()))
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// Lists a recording that ended, under the title of the broadcast it belongs to, and removes
/// old ones if the new one outgrew the space.
async fn add_finished(app: &Arc<App>, done: &Finished) -> Result<(), AppError> {
    let Some(file) = done
        .folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
    else {
        return Ok(());
    };
    let started = i64::try_from(done.started_ms).unwrap_or(i64::MAX);
    let duration = i64::try_from(done.duration_ms).unwrap_or(i64::MAX);
    let bytes = i64::try_from(done.bytes).unwrap_or(i64::MAX);
    insert(app, file, started, duration, bytes).await?;
    cleanup(app).await
}

async fn insert(
    app: &App,
    file: String,
    started: i64,
    duration: i64,
    bytes: i64,
) -> Result<(), AppError> {
    let fallback = app.site().stream_title.clone();
    app.db
        .run(move |db| {
            // The broadcast that was on when the recording started; it began a little earlier.
            let title: String = db
                .query_row(
                    "SELECT title FROM streams WHERE started_at <= ?1
                     ORDER BY started_at DESC LIMIT 1",
                    [started + 60_000],
                    |row| row.get(0),
                )
                .unwrap_or(fallback);
            db.execute(
                "INSERT INTO recordings (file, title, started_at, duration_ms, bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(file) DO UPDATE SET duration_ms = excluded.duration_ms,
                   bytes = excluded.bytes",
                (file, title, started, duration, bytes),
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// All recordings, newest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn list(app: &App) -> Result<Vec<Recording>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT id, file, title, started_at, duration_ms, bytes, keep
                 FROM recordings ORDER BY started_at DESC",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(Recording {
                    id: row.get(0)?,
                    file: row.get(1)?,
                    title: row.get(2)?,
                    started_at: row.get(3)?,
                    duration_ms: row.get(4)?,
                    bytes: row.get(5)?,
                    keep: row.get(6)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()
        })
        .await?)
}

/// One recording and the path of its folder.
///
/// # Errors
/// Fails when the database fails.
pub async fn find(app: &App, id: i64) -> Result<Option<(Recording, PathBuf)>, AppError> {
    let dir = folder(app);
    Ok(list(app)
        .await?
        .into_iter()
        .find(|recording| recording.id == id && is_recording_name(&recording.file))
        .map(|recording| {
            let path = dir.join(&recording.file);
            (recording, path)
        }))
}

/// The complete parts of a recording, in order, and its folder.
///
/// # Errors
/// Fails when the database fails.
pub async fn parts(app: &App, id: i64) -> Result<Option<(PathBuf, Vec<Part>)>, AppError> {
    let Some((_, path)) = find(app, id).await? else {
        return Ok(None);
    };
    let list = path.clone();
    let parts = tokio::task::spawn_blocking(move || syrnyk_media::record::read_parts(&list))
        .await
        .unwrap_or_default();
    Ok(Some((path, parts)))
}

/// Where in a recording its cover is taken: past the waiting screen most broadcasts begin with, and
/// not deep into a long one.
fn cover_moment(duration: f64) -> f64 {
    (duration * 0.1).clamp(0.0, 600.0)
}

/// The recording's cover: a picture from it, made when somebody first asks and kept in its folder.
/// `None` when there is no such recording or no picture could be taken.
///
/// # Errors
/// Fails when the database fails.
pub async fn cover(app: &App, id: i64) -> Result<Option<PathBuf>, AppError> {
    let Some((folder, parts)) = parts(app, id).await? else {
        return Ok(None);
    };
    let file = folder.join(COVER);
    // An empty file remembers that no picture could be taken, so it is not tried for every visitor.
    let ready = || std::fs::metadata(&file).ok().map(|info| info.len() > 0);
    if let Some(good) = ready() {
        return Ok(good.then_some(file));
    }
    let _turn = app.recordings.covers.lock().await;
    if let Some(good) = ready() {
        return Ok(good.then_some(file));
    }
    let moment = cover_moment(parts.last().map_or(0.0, |part| part.end));
    let Some(part) = parts.iter().find(|part| part.end > moment) else {
        return Ok(None);
    };
    let input = folder.join(&part.file);
    let made = kept::still(app, &input, moment - part.start, COVER_HEIGHT, &file).await;
    if !made {
        // Nothing to clean up when the folder went away meanwhile.
        let _ = tokio::fs::write(&file, b"").await;
    }
    Ok(made.then_some(file))
}

/// Marks a recording «Keep» or takes the mark off. Returns whether it exists.
///
/// # Errors
/// Fails when the database fails.
pub async fn set_keep(app: &App, id: i64, keep: bool) -> Result<bool, AppError> {
    let changed = app
        .db
        .run(move |db| db.execute("UPDATE recordings SET keep = ?2 WHERE id = ?1", (id, keep)))
        .await?;
    Ok(changed > 0)
}

/// Removes a recording and its folder. Returns whether it existed.
///
/// # Errors
/// Fails when the database fails.
pub async fn remove(app: &App, id: i64) -> Result<bool, AppError> {
    let Some((_, path)) = find(app, id).await? else {
        return Ok(false);
    };
    whole::remove(app, id).await;
    remove_folder(&path).await;
    app.db
        .run(move |db| db.execute("DELETE FROM recordings WHERE id = ?1", [id]))
        .await?;
    Ok(true)
}

async fn remove_folder(path: &Path) {
    if let Err(error) = tokio::fs::remove_dir_all(path).await
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, file = %path.display(), "a recording could not be removed");
    }
}

/// Which recordings to remove: those older than the chosen days, then the oldest until all fit
/// in the space together with `writing` bytes of the recording that runs. `recordings` are newest
/// first; marked ones are never chosen, and the newest one is never removed for space: a single
/// long broadcast would otherwise be deleted the moment it ends.
#[must_use]
pub fn plan_removal(
    recordings: &[Recording],
    writing: u64,
    now_ms: i64,
    chosen: &RecordingSettings,
) -> Vec<i64> {
    let oldest_allowed =
        (chosen.keep_days > 0).then(|| now_ms.saturating_sub(i64::from(chosen.keep_days) * DAY_MS));
    let budget = i64::try_from(u64::from(chosen.max_gb) * GB).unwrap_or(i64::MAX);
    let writing = i64::try_from(writing).unwrap_or(i64::MAX);
    let mut used = recordings
        .iter()
        .fold(writing, |sum, r| sum.saturating_add(r.bytes.max(0)));
    // While one is being written, that one is the newest.
    let newest = recordings.first().filter(|_| writing == 0).map(|r| r.id);
    let mut removed = Vec::new();
    for recording in recordings.iter().rev().filter(|r| !r.keep) {
        let too_old = oldest_allowed.is_some_and(|limit| recording.started_at < limit);
        if too_old || (used > budget && newest != Some(recording.id)) {
            removed.push(recording.id);
            used -= recording.bytes.max(0);
        }
    }
    removed
}

/// Removes what [`plan_removal`] chooses.
///
/// # Errors
/// Fails when the database fails.
pub async fn cleanup(app: &App) -> Result<(), AppError> {
    whole::tidy(app);
    cleanup_for(app, 0).await
}

/// [`cleanup`] that also leaves room for `writing` bytes of the recording that runs.
async fn cleanup_for(app: &App, writing: u64) -> Result<(), AppError> {
    let chosen = settings(app).await?;
    let recordings = list(app).await?;
    let now = syrnyk_bridge::now_ms();
    for id in plan_removal(&recordings, writing, now, &chosen) {
        remove(app, id).await?;
    }
    Ok(())
}

/// After a start: a recording cut short by a crash or a power cut is put in order in the background
/// ([`finish_interrupted`]) and joins the list; folders that vanished leave it, unless the whole
/// recordings folder cannot be read now, like a disk that is not mounted. Then old recordings are
/// removed.
/// Clips that waited for their download are gone from the list, so their files go too.
///
/// # Errors
/// Fails when the database fails.
pub async fn resume(app: &Arc<App>) -> Result<(), AppError> {
    let dir = folder(app);
    let listed: std::collections::HashSet<String> =
        list(app).await?.into_iter().map(|r| r.file).collect();
    let app_clips = app.config.data_dir.clone();
    let found = tokio::task::spawn_blocking(move || {
        clips::remove_leftovers(&app_clips);
        recover(&dir)
    })
    .await
    .ok()
    .flatten();
    let Some((found, interrupted)) = found else {
        if !listed.is_empty() {
            tracing::warn!("the recordings folder could not be read; the list stays as it was");
        }
        return Ok(());
    };
    let on_disk: std::collections::HashSet<String> =
        found.iter().map(|(name, ..)| name.clone()).collect();
    for (file, duration, bytes) in found {
        if listed.contains(&file) {
            continue;
        }
        let started = file.parse::<i64>().unwrap_or_default();
        insert(app, file, started, duration, bytes).await?;
    }
    let gone: Vec<String> = listed.difference(&on_disk).cloned().collect();
    if !gone.is_empty() {
        app.db
            .run(move |db| {
                for file in &gone {
                    db.execute("DELETE FROM recordings WHERE file = ?1", [file])?;
                }
                Ok(())
            })
            .await?;
    }
    if !interrupted.is_empty() {
        // Minutes of a broadcast are read and written again, which a slow disk does not do at once;
        // the site opens without waiting for it.
        let app = Arc::clone(app);
        tokio::spawn(async move {
            for folder in interrupted {
                if let Err(error) = add_interrupted(&app, folder).await {
                    tracing::warn!(%error, "an interrupted recording did not join the list");
                }
            }
        });
    }
    cleanup(app).await
}

async fn add_interrupted(app: &App, folder: PathBuf) -> Result<(), AppError> {
    let ffmpeg = app.config.media.ffmpeg.clone();
    let finished = tokio::task::spawn_blocking(move || finish_interrupted(&ffmpeg, &folder));
    if let Some((file, duration, bytes)) = finished.await.ok().flatten() {
        let started = file.parse::<i64>().unwrap_or_default();
        insert(app, file, started, duration, bytes).await?;
    }
    Ok(())
}

/// A recording on the disk: folder name, length in milliseconds and size.
type OnDisk = (String, i64, i64);

/// Completes a folder that was being written when the server stopped: the last part is saved from
/// the live window, and the folder gets its final name. One that holds nothing to play is removed.
fn finish_interrupted(ffmpeg: &str, folder: &Path) -> Option<OnDisk> {
    syrnyk_media::record::save_last_part(ffmpeg, folder);
    if tidy(folder).is_empty() {
        let _ = std::fs::remove_dir_all(folder);
        return None;
    }
    let done = done_path(folder);
    std::fs::rename(folder, &done).ok()?;
    on_disk(&done)
}

fn on_disk(path: &Path) -> Option<OnDisk> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    if !is_recording_name(&name) {
        return None;
    }
    let parts = syrnyk_media::record::read_parts(path);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "milliseconds of a recording are far below i64::MAX"
    )]
    let duration = (parts.last()?.end.max(0.0) * 1000.0).round() as i64;
    let bytes = i64::try_from(folder_bytes(path)).unwrap_or(i64::MAX);
    Some((name, duration, bytes))
}

/// Every complete recording on the disk, and the folders that were being written when the server
/// stopped. `None` when the folder cannot be read.
fn recover(dir: &Path) -> Option<(Vec<OnDisk>, Vec<PathBuf>)> {
    let entries = std::fs::read_dir(dir).ok()?;
    let (mut found, mut interrupted) = (Vec::new(), Vec::new());
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if entry
            .file_name()
            .to_string_lossy()
            .ends_with(WRITING_SUFFIX)
        {
            interrupted.push(path);
        } else {
            found.extend(on_disk(&path));
        }
    }
    Some((found, interrupted))
}

/// Space one hour of recording takes at `kbps`, in bytes.
#[must_use]
pub fn bytes_per_hour(kbps: u32) -> u64 {
    // kbit/s × 1000 / 8 bytes/s × 3600 s; MP4 adds well under one percent.
    u64::from(kbps) * 1000 / 8 * 3600
}

/// What the owner's panel shows before and while recording.
#[derive(Debug, Serialize)]
pub struct RecordingsView {
    /// The owner's choice.
    pub settings: RecordingSettings,
    /// What the recorder is doing; absent while recordings are off.
    pub state: Option<RecordState>,
    /// FFmpeg can be started.
    pub ffmpeg: bool,
    /// The FFmpeg program the server runs, for «Вручну» (В-757).
    pub ffmpeg_path: String,
    /// The folder the recordings are written to, for «Вручну» (В-757).
    pub folder: String,
    /// The bitrate of the strongest picture plus the sound now; 0 without a broadcast.
    pub live_kbps: u32,
    /// The bitrate of the recording with the chosen quality: the chosen bitrates where the
    /// recording re-encodes, the broadcast's own where it copies; 0 when unknown.
    pub record_kbps: u32,
    /// Space one hour takes at `record_kbps`, in bytes.
    pub bytes_per_hour: u64,
    /// Encoders the installed FFmpeg knows, of those the recorder offers.
    pub encoders: Vec<String>,
    /// The broadcast's layers, height and bitrate in kbit/s: the recording offers the same steps
    /// (requirement В-733).
    pub ladder: Vec<(u32, u32)>,
    /// Free space on the disk of the recordings, when the system says.
    pub free_bytes: Option<u64>,
    /// Space all recordings take now.
    pub used_bytes: u64,
    /// Number of recordings.
    pub count: usize,
    /// Recordings joined into one file for the owner, ready or on their way.
    pub wholes: std::collections::BTreeMap<i64, whole::WholeState>,
    /// What the clip buffer holds now: seconds and bytes; absent while it holds nothing.
    pub buffer: Option<BufferHeld>,
    /// Why the clip buffer holds nothing, in FFmpeg's or the codec's own words.
    pub buffer_problem: Option<String>,
    /// Clips kept on the site: how many and the space they take.
    pub kept_clips: kept::KeptSpace,
}

/// The clip buffer's contents for the owner's panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BufferHeld {
    /// Seconds of the broadcast held.
    pub seconds: f64,
    /// Memory they take.
    pub bytes: usize,
    /// Picture height.
    pub height: u32,
}

/// Whether FFmpeg starts, and the encoders it has. Asking means starting FFmpeg twice, a large
/// part of a second on an old computer, so a found FFmpeg is asked once while the server runs; a
/// missing one is looked for again each time, so that installing it shows at once.
async fn ffmpeg_and_encoders(ffmpeg: String) -> (bool, Vec<String>) {
    static FOUND: std::sync::LazyLock<Mutex<HashMap<String, Vec<String>>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(encoders) = FOUND
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&ffmpeg)
    {
        return (true, encoders.clone());
    }
    let (started, encoders) = tokio::task::spawn_blocking({
        let ffmpeg = ffmpeg.clone();
        move || {
            let started = std::process::Command::new(&ffmpeg)
                .arg("-version")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success());
            let encoders = if started {
                syrnyk_media::record::available_encoders(&ffmpeg)
            } else {
                Vec::new()
            };
            (started, encoders)
        }
    })
    .await
    .unwrap_or_default();
    if started {
        FOUND
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(ffmpeg, encoders.clone());
    }
    (started, encoders)
}

/// The owner's panel.
///
/// # Errors
/// Fails when the database fails.
pub async fn view(app: &App) -> Result<RecordingsView, AppError> {
    let status = app.media.status().borrow().clone();
    let strongest = status.layers.iter().map(|layer| layer.kbps).max();
    let (picture, sound) = if status.live {
        (strongest.unwrap_or(0), status.audio_kbps)
    } else {
        (0, 0)
    };
    let chosen = settings(app).await?;
    let recordings = list(app).await?;
    let dir = folder(app);
    let ffmpeg = app.config.media.ffmpeg.clone();
    let (found, encoders) = ffmpeg_and_encoders(ffmpeg).await;
    let free_bytes = crate::disk::free_bytes(if dir.exists() {
        &dir
    } else {
        &app.config.data_dir
    });
    let record_kbps = record_kbps(&chosen.quality, picture, sound);
    let buffer = buffer_view(app).map(|view| BufferHeld {
        seconds: match (view.pieces.first(), view.pieces.last()) {
            (Some(first), Some(last)) => last.2 - first.1,
            _ => 0.0,
        },
        bytes: view.bytes,
        height: view.height,
    });
    Ok(RecordingsView {
        buffer,
        buffer_problem: buffer_problem(app),
        kept_clips: kept::space(app).await?,
        settings: chosen,
        state: state(app),
        ffmpeg: found,
        ffmpeg_path: app.config.media.ffmpeg.clone(),
        folder: dir.display().to_string(),
        live_kbps: picture + sound,
        record_kbps,
        bytes_per_hour: bytes_per_hour(record_kbps),
        encoders,
        ladder: syrnyk_media::transcode::LADDER.to_vec(),
        free_bytes,
        used_bytes: recordings
            .iter()
            .map(|r| u64::try_from(r.bytes).unwrap_or(0))
            .sum(),
        count: recordings.len(),
        wholes: whole::all(app, recordings.iter().map(|r| r.id)),
    })
}

/// The bitrate a recording takes with `quality` while the broadcast sends `picture` and `sound`
/// kbit/s. A copied part keeps the broadcast's bitrate and is unknown without a broadcast (0).
#[must_use]
pub fn record_kbps(quality: &RecordQuality, picture: u32, sound: u32) -> u32 {
    let picture = if quality.video_encoder.is_empty() {
        picture
    } else {
        quality.video_kbps
    };
    let sound = if quality.audio_encoder.is_empty() {
        sound
    } else {
        quality.audio_kbps
    };
    if picture == 0 { 0 } else { picture + sound }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recording_offers_the_steps_of_the_broadcast() {
        let ladder: Vec<u32> = syrnyk_media::transcode::LADDER
            .iter()
            .map(|(height, _)| *height)
            .collect();
        assert_eq!(syrnyk_media::record::HEIGHTS[1..], ladder[..]);
        assert_eq!(recorded_height(1080, 480), 480);
        assert_eq!(recorded_height(360, 480), 360, "never made bigger");
        assert_eq!(recorded_height(720, 0), 720);
        assert_eq!(recorded_height(0, 480), 480);
    }

    fn recording(id: i64, days_ago: i64, gb: i64, keep: bool) -> Recording {
        Recording {
            id,
            file: format!("{id}.mp4"),
            title: String::new(),
            started_at: 1_000 * DAY_MS - days_ago * DAY_MS,
            duration_ms: 3_600_000,
            bytes: gb * 1_000_000_000,
            keep,
        }
    }

    #[test]
    fn the_guard_sees_room_that_was_made_during_the_recording() {
        let dir = std::env::temp_dir().join(format!("syrnyk-guard-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("1000")).unwrap();
        let old = std::fs::File::create(dir.join("1000/0.mp4")).unwrap();
        old.set_len(GB).unwrap();
        let chosen = RecordingSettings {
            max_gb: 2,
            min_free_gb: 0,
            ..RecordingSettings::default()
        };
        let writing = Arc::new(AtomicU64::new(0));
        let guard = disk_guard(&dir, &chosen, Arc::clone(&writing));
        assert_eq!(guard(1000), Ok(()));
        assert_eq!(writing.load(Ordering::Relaxed), 1000);
        assert_eq!(guard(GB), Err(SPACE_USED_UP.to_owned()));
        std::fs::remove_dir_all(dir.join("1000")).unwrap();
        assert_eq!(guard(GB), Ok(()), "the old recording is gone");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(recover(&dir).is_none(), "an unreadable folder is no list");
    }

    #[test]
    fn a_recording_cut_short_keeps_its_complete_parts_without_a_live_window() {
        let dir = std::env::temp_dir().join(format!("syrnyk-recover-{}", std::process::id()));
        for (folder, list) in [
            ("1000", "part-00000.mp4,0.0,12.5\n"),
            ("2000.part", "part-00000.mp4,0.0,300.0\n"),
            ("3000.part", ""),
        ] {
            let folder = dir.join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("parts.csv"), list).unwrap();
            std::fs::write(folder.join("part-00000.mp4"), b"12345").unwrap();
        }
        let (found, mut interrupted) = recover(&dir).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].0.as_str(), found[0].1), ("1000", 12_500));
        interrupted.sort();
        assert_eq!(interrupted, [dir.join("2000.part"), dir.join("3000.part")]);
        let kept = finish_interrupted("ffmpeg", &interrupted[0]).unwrap();
        assert_eq!((kept.0.as_str(), kept.1), ("2000", 300_000));
        assert!(finish_interrupted("ffmpeg", &interrupted[1]).is_none());
        assert!(!dir.join("3000.part").exists() && !dir.join("3000").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_recordings_go_first_and_kept_ones_stay() {
        let chosen = RecordingSettings {
            keep_days: 30,
            max_gb: 100,
            ..RecordingSettings::default()
        };
        // Newest first, as the list comes.
        let all = [
            recording(4, 1, 10, false),
            recording(3, 20, 10, false),
            recording(2, 40, 10, true),
            recording(1, 60, 10, false),
        ];
        assert_eq!(plan_removal(&all, 0, 1_000 * DAY_MS, &chosen), vec![1]);
    }

    #[test]
    fn the_oldest_go_until_everything_fits_in_the_space() {
        let chosen = RecordingSettings {
            keep_days: 0,
            max_gb: 25,
            ..RecordingSettings::default()
        };
        let all = [
            recording(4, 1, 10, false),
            recording(3, 2, 10, true),
            recording(2, 3, 10, false),
            recording(1, 4, 10, false),
        ];
        // 40 GB in 25: the two oldest unmarked ones go, the marked one stays.
        assert_eq!(plan_removal(&all, 0, 1_000 * DAY_MS, &chosen), vec![1, 2]);
        // A recording that runs needs its room too.
        let running = 9_000_000_000;
        assert_eq!(
            plan_removal(&all, running, 1_000 * DAY_MS, &chosen),
            vec![1, 2, 4]
        );
        // The newest one stays even when it alone is bigger than the space.
        let long = [recording(2, 0, 40, false), recording(1, 4, 10, false)];
        assert_eq!(plan_removal(&long, 0, 1_000 * DAY_MS, &chosen), vec![1]);
        let fits = [recording(1, 4, 10, false)];
        assert!(plan_removal(&fits, 0, 1_000 * DAY_MS, &chosen).is_empty());
    }

    #[test]
    fn only_clip_limits_change_without_starting_the_recorder_again() {
        let chosen = RecordingSettings::default();
        let limits = RecordingSettings {
            clips_gb: 3,
            clips_per_day: 0,
            max_clip_seconds: 300,
            ..chosen.clone()
        };
        assert!(chosen.records_like(&limits));
        assert!(chosen.records_like(&chosen));
        for other in [
            RecordingSettings {
                min_free_gb: 1,
                ..limits.clone()
            },
            RecordingSettings {
                enabled: true,
                ..chosen.clone()
            },
            RecordingSettings {
                buffer_seconds: 0,
                ..chosen.clone()
            },
        ] {
            assert!(!chosen.records_like(&other));
        }
    }

    #[test]
    fn recording_stops_at_the_free_space_floor_or_the_budget() {
        assert_eq!(room_left(Some(60 * GB), 50 * GB, 10 * GB, 100 * GB), Ok(()));
        assert_eq!(
            room_left(Some(49 * GB), 50 * GB, 0, 100 * GB),
            Err(FREE_SPACE_LOW.to_owned())
        );
        assert_eq!(
            room_left(Some(500 * GB), 50 * GB, 100 * GB, 100 * GB),
            Err(SPACE_USED_UP.to_owned())
        );
        assert_eq!(
            room_left(None, 50 * GB, 0, 100 * GB),
            Ok(()),
            "unknown free space"
        );
    }

    #[test]
    fn an_hour_of_a_typical_1080p60_broadcast_takes_about_2_8_gb() {
        let bytes = bytes_per_hour(6000 + 160);
        assert!((2_700_000_000..2_900_000_000).contains(&bytes), "{bytes}");
    }

    #[test]
    fn the_estimate_follows_the_chosen_quality() {
        let copy = RecordQuality::default();
        assert_eq!(record_kbps(&copy, 6000, 160), 6160);
        assert_eq!(record_kbps(&copy, 0, 0), 0, "unknown without a broadcast");
        let small = RecordQuality {
            video_encoder: "libx264".into(),
            height: 360,
            video_kbps: 800,
            audio_encoder: "aac".into(),
            audio_kbps: 320,
            ..RecordQuality::default()
        };
        // Known before any broadcast: 360p with rich sound is about half a gigabyte an hour.
        assert_eq!(record_kbps(&small, 0, 0), 1120);
        assert_eq!(bytes_per_hour(1120), 504_000_000);
    }

    #[test]
    fn settings_start_off_and_numbers_are_checked() {
        let chosen = RecordingSettings::default();
        assert!(!chosen.enabled);
        assert!(chosen.is_valid());
        assert!(
            !RecordingSettings {
                max_gb: 0,
                ..chosen.clone()
            }
            .is_valid()
        );
        for max_clip_seconds in [59, 301] {
            assert!(
                !RecordingSettings {
                    max_clip_seconds,
                    ..chosen.clone()
                }
                .is_valid()
            );
        }
        assert!(
            !RecordingSettings {
                keep_days: 4000,
                ..chosen
            }
            .is_valid()
        );
        let old: RecordingSettings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(old.min_free_gb, 50, "missing numbers take their defaults");
        assert_eq!(
            old.max_clip_seconds, 60,
            "clips stay a minute until the owner chooses more"
        );
    }
}
