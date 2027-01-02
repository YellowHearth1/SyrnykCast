//! Recording the broadcast on the server's own disk for watching later (requirement В-708).
//!
//! The relay hands the recorder the pictures of the strongest layer and the sound, exactly as it
//! does for forwarding ([`crate::restream`]). The recorder puts them into an MPEG transport stream
//! with their original timing ([`crate::mpegts`], [`crate::timeline`]) and FFmpeg copies both,
//! untouched, into parts of a few minutes: ordinary MP4 files with their index at the start, cut
//! at keyframes, listed with their times in `parts.csv` as each one is complete. Browsers jump
//! anywhere inside such a part at once, and the recordings page plays the parts one after another
//! on one timeline. A crash or a power cut stops the part being written before it has an index, so
//! it is put together from the pieces of the live window ([`save_last_part`]) and only the last
//! seconds are lost. At the end the folder is renamed from `<start>.part` to `<start>` — nothing is
//! copied.
//!
//! One file for a whole broadcast did not work: a fragmented MP4 survives a crash, but Firefox
//! saw 234 s of a five-hour recording and Chromium read all of it before playing; an ordinary MP4
//! needs its index rewritten at the end and is lost by a crash.
//!
//! The recording never slows the broadcast down: it runs in a thread of its own, the relay only
//! offers it frames through a bounded queue and never waits, and frames that do not fit are
//! skipped until the next keyframe. The disk is checked before the start and every ten seconds;
//! when the owner's limits are reached the recording stops, says why, and the broadcast goes on.

use crate::h264::picture_size;
use crate::live_window::{
    LIVE_FOLDER, LIVE_INIT, LIVE_PLAYLIST, LIVE_SEGMENT_SECONDS, is_whole, read_window,
    window_pieces,
};
use crate::mpegts::TsWriter;
use crate::relay::QualityChoice;
use crate::restream::{RestreamFrame, RestreamLink, SourceFrame};
use crate::timeline::{Clock, Timing, clock_jumped, seconds};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// Frames waiting for the recorder: about five seconds of 60 pictures and 50 sound packets a
/// second, enough to ride out a short stall of the disk.
const QUEUE: usize = 550;
/// The broadcast is over when nothing came for this long.
const SOURCE_GONE: Duration = Duration::from_secs(3);
/// Without sender reports, the arrival times of this long tie the clocks before the start.
const WARM_UP: Duration = Duration::from_millis(800);
/// How often the disk is checked against the owner's limits; tests check often to stay short.
const DISK_CHECK: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(10)
};
/// How long FFmpeg may take to write the index of the fragments at the end; a five-hour
/// recording needs well under a second.
const FINISH_TIMEOUT: Duration = Duration::from_secs(30);
/// Ending of the folder of a recording that is still being written.
pub const WRITING_SUFFIX: &str = ".part";
/// The list of complete parts inside a recording's folder: `name,start,end` per line, seconds.
pub const PARTS_LIST: &str = "parts.csv";
/// Length of one part when nothing else is chosen: the page switches parts this often.
pub const PART_SECONDS: u32 = 300;
const LOG: &str = "ffmpeg.log";

/// Encoders of pictures the owner may choose (requirement В-711), with the codec each makes and
/// the hardware it needs. Only those the installed FFmpeg knows are offered.
pub const VIDEO_ENCODERS: &[(&str, &str, &str)] = &[
    ("libx264", "h264", "cpu"),
    ("h264_nvenc", "h264", "nvidia"),
    ("h264_qsv", "h264", "intel"),
    ("h264_vaapi", "h264", "vaapi"),
    ("libx265", "h265", "cpu"),
    ("hevc_nvenc", "h265", "nvidia"),
    ("hevc_qsv", "h265", "intel"),
    ("hevc_vaapi", "h265", "vaapi"),
    ("libsvtav1", "av1", "cpu"),
    ("av1_nvenc", "av1", "nvidia"),
    ("av1_qsv", "av1", "intel"),
    ("av1_vaapi", "av1", "vaapi"),
];
/// Encoders of sound the owner may choose; both play in every browser inside MP4.
pub const AUDIO_ENCODERS: &[&str] = &["libopus", "aac"];
/// Picture heights the owner may choose; 0 keeps the broadcast's own.
/// The same steps as the broadcast's layers (`transcode::LADDER`, requirement В-733).
pub const HEIGHTS: &[u32] = &[0, 2160, 1440, 1080, 720, 540, 480, 360, 240, 144];
/// Frame rates the owner may choose; 0 keeps the broadcast's own.
pub const FRAME_RATES: &[u32] = &[0, 24, 25, 30, 50, 60];
/// Bitrates of pictures, kbit/s.
pub const VIDEO_KBPS: std::ops::RangeInclusive<u32> = 100..=60_000;
/// Bitrates of sound, kbit/s: 320 is the most AAC uses.
pub const AUDIO_KBPS: std::ops::RangeInclusive<u32> = 32..=320;
/// Cores a software encoder may use, so a recording made smaller never takes the processor
/// from the rest of the server.
const ENCODER_THREADS: &str = "2";
/// The render node VA-API encoders use: the first graphics card.
const VAAPI_DEVICE: &str = "/dev/dri/renderD128";

/// How the recording is written (requirement В-711). The default keeps the broadcast as it is,
/// without re-encoding: the best quality at no cost to the processor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordQuality {
    /// One of [`VIDEO_ENCODERS`]; empty copies the broadcast's pictures untouched.
    pub video_encoder: String,
    /// Picture height when re-encoding, never above the broadcast's; 0 keeps it.
    pub height: u32,
    /// Frames a second when re-encoding; 0 keeps the broadcast's.
    pub fps: u32,
    /// Bitrate of the pictures when re-encoding.
    pub video_kbps: u32,
    /// One of [`AUDIO_ENCODERS`]; empty copies the broadcast's Opus sound untouched.
    pub audio_encoder: String,
    /// Bitrate of the sound when re-encoding.
    pub audio_kbps: u32,
}

impl Default for RecordQuality {
    fn default() -> Self {
        Self {
            video_encoder: String::new(),
            height: 0,
            fps: 0,
            video_kbps: 2500,
            audio_encoder: String::new(),
            audio_kbps: 160,
        }
    }
}

impl RecordQuality {
    /// Whether every choice is one the recorder knows.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        (self.video_encoder.is_empty()
            || VIDEO_ENCODERS
                .iter()
                .any(|(name, ..)| *name == self.video_encoder))
            && (self.audio_encoder.is_empty()
                || AUDIO_ENCODERS.contains(&self.audio_encoder.as_str()))
            && HEIGHTS.contains(&self.height)
            && FRAME_RATES.contains(&self.fps)
            && VIDEO_KBPS.contains(&self.video_kbps)
            && AUDIO_KBPS.contains(&self.audio_kbps)
    }

    /// FFmpeg's arguments for the pictures.
    fn video_args(&self) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        let encoder = self.video_encoder.as_str();
        if encoder.is_empty() {
            // Access unit delimiters belong to the transport stream, not to MP4.
            for arg in ["-c:v", "copy", "-bsf:v", "filter_units=remove_types=9"] {
                args.push(arg.to_owned());
            }
            return args;
        }
        let mut filters = Vec::new();
        if self.fps > 0 {
            filters.push(format!("fps={}", self.fps));
        }
        if self.height > 0 {
            // Never larger than the broadcast; the width keeps the shape and stays even.
            filters.push(format!("scale=-2:'min(ih,{})'", self.height));
        }
        if encoder.ends_with("_vaapi") {
            filters.push("format=nv12,hwupload".to_owned());
        }
        if !filters.is_empty() {
            args.push("-vf".to_owned());
            args.push(filters.join(","));
        }
        args.push("-c:v".to_owned());
        args.push(encoder.to_owned());
        let kbps = self.video_kbps;
        for arg in [
            "-b:v".to_owned(),
            format!("{kbps}k"),
            "-maxrate".to_owned(),
            format!("{kbps}k"),
            "-bufsize".to_owned(),
            format!("{}k", kbps.saturating_mul(2)),
            // A keyframe every two seconds: parts are cut there and browsers jump there.
            "-force_key_frames".to_owned(),
            "expr:gte(t,n_forced*2)".to_owned(),
        ] {
            args.push(arg);
        }
        // A forced keyframe must be an IDR picture, or the parts cannot be cut there: x264 and
        // the others make a plain I picture unless asked (found by a test, whose parts ran long).
        let preset: &[&str] = match encoder {
            "libx264" | "libx265" => &[
                "-preset",
                "veryfast",
                "-threads",
                ENCODER_THREADS,
                "-forced-idr",
                "1",
            ],
            "libsvtav1" => &["-preset", "10"],
            name if name.ends_with("_nvenc") => &["-preset", "p4", "-forced-idr", "1"],
            name if name.ends_with("_qsv") => &["-forced_idr", "1"],
            _ => &[],
        };
        args.extend(preset.iter().map(|arg| (*arg).to_owned()));
        if encoder.starts_with("hevc") || encoder == "libx265" {
            // The tag browsers expect for H.265 inside MP4.
            args.push("-tag:v".to_owned());
            args.push("hvc1".to_owned());
        }
        args
    }

    /// FFmpeg's arguments for the sound.
    fn audio_args(&self) -> Vec<String> {
        if self.audio_encoder.is_empty() {
            return vec!["-c:a".to_owned(), "copy".to_owned()];
        }
        vec![
            "-c:a".to_owned(),
            self.audio_encoder.clone(),
            "-b:a".to_owned(),
            format!("{}k", self.audio_kbps),
            "-ar".to_owned(),
            "48000".to_owned(),
        ]
    }
}

/// Encoders of [`VIDEO_ENCODERS`] and [`AUDIO_ENCODERS`] that the FFmpeg at `ffmpeg` knows.
/// Empty when FFmpeg does not start.
#[must_use]
pub fn available_encoders(ffmpeg: &str) -> Vec<String> {
    let Ok(output) = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    let listed = String::from_utf8_lossy(&output.stdout);
    let known: Vec<&str> = listed
        .lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .collect();
    VIDEO_ENCODERS
        .iter()
        .map(|(name, ..)| *name)
        .chain(AUDIO_ENCODERS.iter().copied())
        .filter(|name| known.contains(name))
        .map(str::to_owned)
        .collect()
}

/// Why a recording stopped before the broadcast ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordProblem {
    /// The broadcast's pictures are not H.264; MP4 recordings without re-encoding need it.
    NotH264,
    /// FFmpeg is not installed or did not start.
    NoFfmpeg,
    /// The disk reached the owner's limit: free space or the space for recordings.
    DiskLimit,
    /// FFmpeg stopped by itself; its own words say why.
    Failed,
}

/// What the recorder is doing, for the owner's panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RecordState {
    /// Waiting for a broadcast.
    Waiting,
    /// Writing a recording.
    Recording {
        /// File name inside the recordings folder.
        file: String,
        /// When the first picture was recorded, Unix milliseconds.
        started_ms: u64,
        /// Picture width, once known.
        width: u32,
        /// Picture height, once known.
        height: u32,
        /// Times frames had to be skipped because the disk was too slow.
        skipped: u32,
        /// The media time of the first picture, in seconds: the clip buffer, which keeps its
        /// own, is placed on the recording's timeline by it.
        #[serde(skip)]
        start_media: f64,
    },
    /// Stopped until the next broadcast.
    Stopped {
        /// What stopped it.
        problem: RecordProblem,
        /// The limit reached or FFmpeg's own words.
        words: String,
    },
}

/// A recording that ended: the broadcast stopped, the disk reached a limit, or FFmpeg failed.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    /// The finished recording's folder.
    pub folder: PathBuf,
    /// When the first picture was recorded, Unix milliseconds.
    pub started_ms: u64,
    /// Time from the first to the last picture.
    pub duration_ms: u64,
    /// Size of the file.
    pub bytes: u64,
}

/// Asked before the start and every ten seconds with the size of the current recording; `Err`
/// with an explanation stops the recording (the owner's limits for the disk).
pub type DiskGuard = Arc<dyn Fn(u64) -> Result<(), String> + Send + Sync>;

/// Records every broadcast while it exists.
pub struct Recorder {
    stop: Arc<AtomicBool>,
    state: watch::Receiver<RecordState>,
}

impl Recorder {
    /// Starts the recorder's thread. Recordings go into folders inside `dir`, cut into parts of
    /// about `part_seconds`; each recording that ends is sent to `finished`. Recording starts at
    /// the broadcast's first keyframe.
    ///
    /// # Errors
    /// Fails when the folder cannot be made or the thread cannot be started.
    pub fn start(
        ffmpeg: &str,
        dir: &Path,
        part_seconds: u32,
        quality: RecordQuality,
        guard: DiskGuard,
        finished: tokio::sync::mpsc::UnboundedSender<Finished>,
    ) -> std::io::Result<(Self, RestreamLink)> {
        std::fs::create_dir_all(dir)?;
        let (frames_tx, frames) = mpsc::sync_channel(QUEUE);
        let (state_tx, state) = watch::channel(RecordState::Waiting);
        let stop = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            ffmpeg: ffmpeg.to_owned(),
            dir: dir.to_owned(),
            part_seconds: part_seconds.max(1),
            quality,
            guard,
            finished,
            frames,
            state: state_tx,
            stop: Arc::clone(&stop),
            video: Clock::default(),
            audio: Clock::default(),
            job: None,
            hold: false,
            last_seq: None,
            need_keyframe: true,
            dropped: false,
            skipped: 0,
            last_frame: None,
        };
        thread::Builder::new()
            .name("record".into())
            .spawn(move || worker.run())?;
        Ok((
            Self { stop, state },
            RestreamLink {
                frames: frames_tx,
                quality: QualityChoice::High,
                locked: None,
                seq: 0,
            },
        ))
    }

    /// Current state.
    #[must_use]
    pub fn state(&self) -> RecordState {
        self.state.borrow().clone()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// One recording, from a keyframe until the broadcast ends or the recording stops.
struct Job {
    stdin: Option<ChildStdin>,
    child: Child,
    folder: PathBuf,
    started_ms: u64,
    writer: TsWriter,
    timing: Timing,
    /// [`Timing::elapsed`] of the last picture written.
    last_elapsed: f64,
    last_check: Instant,
    width: u32,
    height: u32,
    buffer: Vec<u8>,
}

struct Worker {
    ffmpeg: String,
    dir: PathBuf,
    part_seconds: u32,
    quality: RecordQuality,
    guard: DiskGuard,
    finished: tokio::sync::mpsc::UnboundedSender<Finished>,
    frames: Receiver<RestreamFrame>,
    state: watch::Sender<RecordState>,
    stop: Arc<AtomicBool>,
    video: Clock,
    audio: Clock,
    job: Option<Job>,
    /// A stop for a reason that needs the owner waits for the next broadcast.
    hold: bool,
    last_seq: Option<u64>,
    need_keyframe: bool,
    /// Frames were dropped here since the last picture written: a jump forward in media time is
    /// then the dropped frames, not a new clock of the broadcaster.
    dropped: bool,
    skipped: u32,
    last_frame: Option<Instant>,
}

impl Worker {
    fn run(mut self) {
        while !self.stop.load(Ordering::Relaxed) {
            match self.frames.recv_timeout(Duration::from_millis(250)) {
                Ok(RestreamFrame::End) => self.broadcast_ended(),
                Ok(RestreamFrame::Video(frame)) => self.on_video(&frame),
                Ok(RestreamFrame::Audio(frame)) => self.on_audio(&frame),
                Err(RecvTimeoutError::Timeout) => {
                    if self.last_frame.is_some_and(|at| at.elapsed() > SOURCE_GONE) {
                        self.broadcast_ended();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.check_disk();
        }
        self.finish_job();
    }

    fn broadcast_ended(&mut self) {
        // The state changes before the finished recording is announced, so whoever hears of it
        // already sees why it ended.
        if !self.hold {
            self.state.send_replace(RecordState::Waiting);
        }
        self.hold = false;
        self.finish_job();
        self.video = Clock::default();
        self.audio = Clock::default();
        self.last_frame = None;
        self.last_seq = None;
        self.need_keyframe = true;
        self.dropped = false;
        self.skipped = 0;
    }

    /// Stops the recording for a reason the owner has to see; the next broadcast tries again.
    /// The reason is set before the finished recording is announced.
    fn stop_for(&mut self, problem: RecordProblem, words: String) {
        self.hold = true;
        self.state
            .send_replace(RecordState::Stopped { problem, words });
        self.finish_job();
    }

    fn check_disk(&mut self) {
        let Some(job) = self.job.as_mut() else { return };
        if job.last_check.elapsed() < DISK_CHECK {
            return;
        }
        job.last_check = Instant::now();
        let bytes = folder_bytes(&job.folder);
        if let Err(words) = (self.guard)(bytes) {
            self.stop_for(RecordProblem::DiskLimit, words);
        }
    }

    fn count(&mut self, frame: &SourceFrame) {
        if self.last_seq.is_some_and(|last| frame.seq != last + 1) {
            // Frames were skipped: the disk is too slow. Pictures wait for a keyframe.
            self.need_keyframe = true;
            self.dropped = true;
            self.skipped = self.skipped.saturating_add(1);
        }
        self.last_seq = Some(frame.seq);
        self.last_frame = Some(Instant::now());
    }

    fn on_video(&mut self, frame: &SourceFrame) {
        self.count(frame);
        self.video.observe(frame);
        if self.hold {
            return;
        }
        if frame.codec != "h264" {
            self.stop_for(RecordProblem::NotH264, frame.codec.to_owned());
            return;
        }
        let dropped = self.dropped;
        let jumped = self.job.as_ref().is_some_and(|job| {
            let elapsed = job.timing.elapsed(frame.time);
            clock_jumped(job.last_elapsed, elapsed) && !(dropped && elapsed > job.last_elapsed)
        });
        if jumped {
            // A new session of OBS without a pause: the new clock starts a new recording.
            self.finish_job();
            self.video = Clock::default();
            self.audio = Clock::default();
            self.video.observe(frame);
        }
        if self.job.is_none() && !self.try_start(frame) {
            return;
        }
        if self.need_keyframe && !frame.keyframe {
            return;
        }
        self.need_keyframe = false;
        self.dropped = false;
        let skipped = self.skipped;
        let Some(job) = self.job.as_mut() else { return };
        if frame.keyframe
            && let Some((width, height)) = picture_size(&frame.data)
            && (width, height, skipped) != (job.width, job.height, 0)
        {
            job.width = width;
            job.height = height;
            self.state.send_modify(|state| {
                if let RecordState::Recording {
                    width: w,
                    height: h,
                    skipped: s,
                    ..
                } = state
                {
                    (*w, *h, *s) = (width, height, skipped);
                }
            });
        }
        job.last_elapsed = job.timing.elapsed(frame.time);
        let pts = job.timing.video_pts(frame.time);
        job.buffer.clear();
        job.writer
            .video(&mut job.buffer, &frame.data, pts, frame.keyframe);
        self.feed();
    }

    fn on_audio(&mut self, frame: &SourceFrame) {
        self.count(frame);
        self.audio.observe(frame);
        let Some(job) = self.job.as_mut() else { return };
        let Some(pts) = job.timing.audio_pts(frame.time, &self.audio) else {
            return;
        };
        job.buffer.clear();
        job.writer.audio(&mut job.buffer, &frame.data, pts);
        self.feed();
    }

    /// Writes the job's buffer to FFmpeg; a failed write means FFmpeg is gone.
    fn feed(&mut self) {
        let Some(job) = self.job.as_mut() else { return };
        let Some(stdin) = job.stdin.as_mut() else {
            return;
        };
        if stdin.write_all(&job.buffer).is_err() {
            job.stdin = None;
            let words = crate::restream::log_tail(&self.dir.join(LOG));
            self.stop_for(RecordProblem::Failed, words);
        }
    }

    /// Starts a recording at this picture when it is a keyframe, the clocks are known and the
    /// disk has room.
    fn try_start(&mut self, frame: &SourceFrame) -> bool {
        if !frame.keyframe {
            return false;
        }
        let reports = self.video.sender.is_some() && self.audio.sender.is_some();
        let warmed = self
            .video
            .first_seen
            .is_some_and(|first| frame.network_time.saturating_duration_since(first) >= WARM_UP);
        if !reports && !warmed {
            return false;
        }
        let Some(start_capture) = self.video.capture(frame.time, reports) else {
            return false;
        };
        if let Err(words) = (self.guard)(0) {
            self.stop_for(RecordProblem::DiskLimit, words);
            return false;
        }
        let timing = Timing {
            reports,
            start_capture,
            start_media: seconds(frame.time),
            audio: None,
        };
        let start_media = timing.start_media;
        match self.launch(timing, frame.channels) {
            Ok(job) => {
                self.state.send_replace(RecordState::Recording {
                    file: file_name(&job.folder),
                    started_ms: job.started_ms,
                    width: 0,
                    height: 0,
                    skipped: self.skipped,
                    start_media,
                });
                self.job = Some(job);
                true
            }
            Err(words) => {
                self.stop_for(RecordProblem::NoFfmpeg, words);
                false
            }
        }
    }

    fn launch(&self, timing: Timing, channels: u8) -> Result<Job, String> {
        let started_ms = unix_ms();
        let folder = self.dir.join(format!("{started_ms}{WRITING_SUFFIX}"));
        std::fs::create_dir_all(folder.join(LIVE_FOLDER)).map_err(|error| error.to_string())?;
        let log = std::fs::File::create(self.dir.join(LOG)).map_err(|error| error.to_string())?;
        // FFmpeg writes into the folder by names relative to it, so no path is ever parsed
        // inside its output options.
        let mut child = Command::new(&self.ffmpeg)
            .current_dir(&folder)
            .args(ffmpeg_args(self.part_seconds, &self.quality))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|error| format!("{}: {error}", self.ffmpeg))?;
        let stdin = child.stdin.take();
        Ok(Job {
            stdin,
            child,
            folder,
            started_ms,
            writer: TsWriter::new(channels),
            timing,
            last_elapsed: 0.0,
            last_check: Instant::now(),
            width: 0,
            height: 0,
            buffer: Vec::new(),
        })
    }

    /// Ends the recording: FFmpeg gets the end of its input and completes the last part, then
    /// the folder gets its final name and the server hears about it.
    fn finish_job(&mut self) {
        let Some(mut job) = self.job.take() else {
            return;
        };
        drop(job.stdin.take());
        let started = Instant::now();
        while matches!(job.child.try_wait(), Ok(None)) && started.elapsed() < FINISH_TIMEOUT {
            thread::sleep(Duration::from_millis(20));
        }
        // FFmpeg has usually ended by itself already; a part it could not complete is saved from
        // the live window.
        let _ = job.child.kill();
        let _ = job.child.wait();
        save_last_part(&self.ffmpeg, &job.folder);
        let parts = tidy(&job.folder);
        if parts.is_empty() {
            let _ = std::fs::remove_dir_all(&job.folder);
            return;
        }
        let done = done_path(&job.folder);
        if std::fs::rename(&job.folder, &done).is_err() {
            tracing::warn!(folder = %job.folder.display(), "a finished recording could not be renamed");
            return;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a non-negative number of milliseconds far below u64::MAX"
        )]
        let duration_ms = (job.last_elapsed.max(0.0) * 1000.0).round() as u64;
        // The server may be shutting down; the folder is found again at its next start.
        let _ = self.finished.send(Finished {
            bytes: folder_bytes(&done),
            folder: done,
            started_ms: job.started_ms,
            duration_ms,
        });
    }
}

/// One complete part of a recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    /// File name inside the recording's folder.
    pub file: String,
    /// Where the part begins on the recording's timeline, in seconds.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
}

/// The complete parts of a recording, in order, from its `parts.csv`.
#[must_use]
pub fn read_parts(folder: &Path) -> Vec<Part> {
    let Ok(list) = std::fs::read_to_string(folder.join(PARTS_LIST)) else {
        return Vec::new();
    };
    list.lines()
        .filter_map(|line| {
            let mut fields = line.trim().split(',');
            let file = fields.next()?.to_owned();
            let start = fields.next()?.parse().ok()?;
            let end = fields.next()?.parse().ok()?;
            is_part_name(&file).then_some(Part { file, start, end })
        })
        .collect()
}

/// Whether `name` is a part's file name as FFmpeg writes it, so a name read from a list can never
/// lead outside the folder.
#[must_use]
pub fn is_part_name(name: &str) -> bool {
    name.strip_prefix("part-")
        .and_then(|rest| rest.strip_suffix(".mp4"))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The file [`save_last_part`] writes; it gets a part's name once it is complete.
const SAVING: &str = "saving.mp4";
/// The list with the saved part, before it takes the place of the old one.
const FRESH_LIST: &str = "parts.new";
/// Less than this after the last complete part is not worth a part of its own.
const WORTH_SAVING_SECONDS: f64 = 1.0;

/// Puts together the part that was being written when FFmpeg, the server or the whole computer
/// stopped, and adds it to the list. The part itself has no index and does not play, but the
/// pieces of the live window hold all of it up to the last seconds. They go to FFmpeg one after
/// another, copied and not encoded again, so it takes seconds and no more room than the part.
/// Returns whether a part was added; doing it twice adds it once.
pub fn save_last_part(ffmpeg: &str, folder: &Path) -> bool {
    let Some(window) = read_window(folder) else {
        return false;
    };
    let parts = read_parts(folder);
    let done = parts.last().map_or(0.0, |part| part.end);
    let live = folder.join(LIVE_FOLDER);
    let pieces: Vec<_> = window
        .pieces
        .iter()
        // FFmpeg cuts both at keyframes, so the next piece begins where the part ended.
        .skip_while(|piece| piece.start < done - 0.25)
        .take_while(|piece| is_whole(&live.join(&piece.file)))
        .collect();
    let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else {
        return false;
    };
    let (start, end) = (first.start.max(done), last.end);
    if end - start < WORTH_SAVING_SECONDS {
        return false;
    }
    let next = parts.last().and_then(|part| part_number(&part.file));
    let name = format!("part-{:05}.mp4", next.map_or(0, |number| number + 1));
    // What FFmpeg left of this part does not play; its room is needed for the saved one.
    let _ = std::fs::remove_file(folder.join(&name));
    let joined = pieces.iter().map(|piece| live.join(&piece.file));
    let sources = std::iter::once(live.join(LIVE_INIT)).chain(joined);
    if let Err(error) = join_pieces(ffmpeg, folder, sources) {
        tracing::warn!(folder = %folder.display(), %error, "the last part of a recording could not be saved");
        let _ = std::fs::remove_file(folder.join(SAVING));
        return false;
    }
    let mut list = String::new();
    for part in &parts {
        list.push_str(&list_line(&part.file, part.start, part.end));
    }
    list.push_str(&list_line(&name, start, end));
    let fresh = folder.join(FRESH_LIST);
    let saved = std::fs::rename(folder.join(SAVING), folder.join(&name))
        .and_then(|()| std::fs::write(&fresh, list))
        .and_then(|()| std::fs::rename(&fresh, folder.join(PARTS_LIST)));
    if let Err(error) = saved {
        tracing::warn!(folder = %folder.display(), %error, "the last part of a recording could not be saved");
        return false;
    }
    tracing::info!(folder = %folder.display(), seconds = end - start, "the interrupted part of a recording was saved");
    true
}

fn list_line(file: &str, start: f64, end: f64) -> String {
    format!("{file},{start:.6},{end:.6}\n")
}

fn part_number(name: &str) -> Option<u32> {
    is_part_name(name)
        .then(|| name["part-".len()..name.len() - ".mp4".len()].parse().ok())
        .flatten()
}

/// Gives FFmpeg the pieces as one fragmented MP4 and has it write [`SAVING`], an ordinary one.
fn join_pieces(
    ffmpeg: &str,
    folder: &Path,
    sources: impl Iterator<Item = PathBuf>,
) -> std::io::Result<()> {
    let mut child = Command::new(ffmpeg)
        .current_dir(folder)
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "mp4", "-i", "pipe:0", "-map", "0", "-c", "copy"])
        .args(["-movflags", "+faststart", "-f", "mp4", SAVING])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut sent = Ok(());
    if let Some(mut stdin) = child.stdin.take() {
        for source in sources {
            sent = std::fs::File::open(source)
                .and_then(|mut file| std::io::copy(&mut file, &mut stdin))
                .map(|_| ());
            if sent.is_err() {
                break;
            }
        }
    }
    let status = child.wait()?;
    sent?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("FFmpeg ended with {status}")))
    }
}

/// Removes parts missing from the list (the one being written when FFmpeg stopped, which has no
/// index and does not play) and the live window, and returns the complete parts.
#[must_use]
pub fn tidy(folder: &Path) -> Vec<Part> {
    let _ = std::fs::remove_dir_all(folder.join(LIVE_FOLDER));
    for unfinished in [SAVING, FRESH_LIST] {
        let _ = std::fs::remove_file(folder.join(unfinished));
    }
    let parts = read_parts(folder);
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_part_name(&name) && !parts.iter().any(|part| part.file == name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    parts
}

/// Bytes of the files in a recording's folder, the live window included.
#[must_use]
pub fn folder_bytes(folder: &Path) -> u64 {
    let files = |dir: &Path| -> u64 {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter_map(|entry| entry.metadata().ok())
                    .filter(std::fs::Metadata::is_file)
                    .map(|meta| meta.len())
                    .sum()
            })
            .unwrap_or(0)
    };
    files(folder) + files(&folder.join(LIVE_FOLDER))
}

/// The finished name of a folder being written: `<start>.part` becomes `<start>`.
#[must_use]
pub fn done_path(writing: &Path) -> PathBuf {
    let name = file_name(writing);
    let stem = name.strip_suffix(WRITING_SUFFIX).unwrap_or(&name);
    writing.with_file_name(stem)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| {
            u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
        })
}

/// FFmpeg's arguments: the transport stream on standard input; the pictures and the sound copied
/// untouched or re-encoded as `quality` asks, once, for two outputs (the `tee` muxer). The first is
/// the recording: ordinary MP4 parts of about `part_seconds`, cut at keyframes, each with its index
/// at the start, listed in `parts.csv` once complete. The second is the live window (requirement
/// В-733): pieces of fragmented MP4 of about two seconds with an HLS playlist, so a viewer can play
/// the part still being written; FFmpeg deletes pieces as the window moves on, and a failure there
/// never stops the recording (`onfail=ignore`). Names are relative to the recording's folder,
/// FFmpeg's working folder.
#[must_use]
pub fn ffmpeg_args(part_seconds: u32, quality: &RecordQuality) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin"]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
    if quality.video_encoder.ends_with("_vaapi") {
        args.extend(["-vaapi_device".to_owned(), VAAPI_DEVICE.to_owned()]);
    }
    args.extend(
        [
            // The MPEG-TS is this program's own and its times are true: a gap is frames the
            // recorder could not take. FFmpeg's «correction» of gaps over ten seconds would move
            // the sound, which comes back before the pictures' next keyframe, behind the pictures
            // already written, and the recording would fail.
            "-dts_delta_threshold",
            "86400",
            // Enough to find both streams' parameters, which come with the first keyframe.
            "-probesize",
            "5000000",
            "-analyzeduration",
            "1000000",
            "-f",
            "mpegts",
            "-i",
            "pipe:0",
            "-map",
            "0:v:0",
            "-map",
            "0:a:0?",
        ]
        .iter()
        .map(|arg| (*arg).to_owned()),
    );
    args.extend(quality.video_args());
    args.extend(quality.audio_args());
    // The index goes to the start of each part when it is complete; the part is rewritten in
    // place, so no copy is made. A re-encoded keyframe lands a hair before the cut by FFmpeg's own
    // reckoning and the part would run to the next one; half a second of slack cuts at the
    // keyframe meant.
    let parts = format!(
        "[f=segment:reset_timestamps=1:segment_format=mp4:segment_format_options=movflags=+faststart\
         :segment_list_type=csv:segment_list_flags=+live:segment_time_delta=0.5\
         :segment_time={part_seconds}:segment_list={PARTS_LIST}]part-%05d.mp4"
    );
    let window = format!(
        "[onfail=ignore:f=hls:hls_time={LIVE_SEGMENT_SECONDS}:hls_list_size={pieces}\
         :hls_segment_type=fmp4:hls_flags=delete_segments+independent_segments\
         :hls_fmp4_init_filename={LIVE_INIT}:hls_segment_filename={LIVE_FOLDER}/seg-%05d.m4s]\
         {LIVE_FOLDER}/{LIVE_PLAYLIST}",
        pieces = window_pieces(part_seconds),
    );
    args.extend([
        "-f".to_owned(),
        "tee".to_owned(),
        format!("{parts}|{window}"),
    ]);
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::h264::{AccessUnits, is_keyframe};
    use std::sync::atomic::AtomicU64;
    use str0m::media::{Frequency, MediaTime};

    fn ffmpeg_found() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("syrnyk-record-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Two seconds of 30 pictures a second that start with a keyframe, so they can be repeated.
    fn pictures(dir: &Path, size: &str) -> Vec<Vec<u8>> {
        let source = dir.join("source.h264");
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", &format!("testsrc2=size={size}:rate=30:duration=2")])
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "60",
                "-bf",
                "0",
            ])
            .args(["-bsf:v", "h264_metadata=aud=insert", "-f", "h264"])
            .arg(&source)
            .status()
            .unwrap();
        assert!(made.success());
        let mut splitter = AccessUnits::default();
        let mut pictures = splitter.push(&std::fs::read(&source).unwrap());
        pictures.extend(splitter.push(&[0, 0, 0, 1, 0x09, 0xf0]));
        assert_eq!(pictures.len(), 60);
        assert!(is_keyframe(&pictures[0]));
        pictures
    }

    /// Sends `seconds` of a broadcast as fast as the recorder takes it, with sender reports that
    /// place both streams on one wall clock, as OBS does.
    fn broadcast(link: &RestreamLink, pictures: &[Vec<u8>], seconds: u64) {
        send(link, pictures, seconds);
        link.frames.send(RestreamFrame::End).unwrap();
    }

    fn send(link: &RestreamLink, pictures: &[Vec<u8>], seconds: u64) {
        let wall = SystemTime::now();
        let video_at = MediaTime::from_90khz(9_000_000);
        let audio_at = MediaTime::new(123_456, Frequency::FORTY_EIGHT_KHZ);
        let mut seq = 0;
        let mut audio_sent = 0u64;
        for index in 0..seconds * 30 {
            let picture = &pictures[(index % 60) as usize];
            while audio_sent * 20 <= index * 1000 / 30 {
                seq += 1;
                link.frames
                    .send(RestreamFrame::Audio(SourceFrame {
                        seq,
                        data: Arc::from(&[0xfc, 0xff, 0xfe][..]),
                        time: MediaTime::new(
                            123_456 + audio_sent * 960,
                            Frequency::FORTY_EIGHT_KHZ,
                        ),
                        network_time: Instant::now(),
                        keyframe: false,
                        sender: Some((wall, audio_at)),
                        codec: "opus",
                        channels: 2,
                    }))
                    .unwrap();
                audio_sent += 1;
            }
            seq += 1;
            link.frames
                .send(RestreamFrame::Video(SourceFrame {
                    seq,
                    data: Arc::from(picture.as_slice()),
                    time: MediaTime::from_90khz(9_000_000 + index * 3_000),
                    network_time: Instant::now(),
                    keyframe: is_keyframe(picture),
                    sender: Some((wall, video_at)),
                    codec: "h264",
                    channels: 2,
                }))
                .unwrap();
        }
    }

    fn copy_folder(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let path = entry.unwrap().path();
            let target = to.join(path.file_name().unwrap());
            if path.is_dir() {
                copy_folder(&path, &target);
            } else {
                std::fs::copy(&path, &target).unwrap();
            }
        }
    }

    /// What a power cut leaves on the disk is a copy of the folder made while FFmpeg writes.
    #[test]
    fn a_power_cut_loses_seconds_and_not_the_part_being_written() {
        if !ffmpeg_found() {
            return;
        }
        let dir = scratch("power-cut");
        let pictures = pictures(&dir, "320x180");
        let (finished, _hears) = tokio::sync::mpsc::unbounded_channel();
        let (_recorder, link) = Recorder::start(
            "ffmpeg",
            &dir.join("rec"),
            8,
            RecordQuality::default(),
            Arc::new(|_| Ok(())),
            finished,
        )
        .unwrap();
        send(&link, &pictures, 21);
        let started = Instant::now();
        let folder = loop {
            let found = std::fs::read_dir(dir.join("rec"))
                .ok()
                .and_then(|entries| entries.flatten().map(|e| e.path()).find(|p| p.is_dir()));
            if let Some(folder) = found
                && read_window(&folder).is_some_and(|w| w.pieces.last().unwrap().end > 19.5)
            {
                break folder;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "no window");
            thread::sleep(Duration::from_millis(50));
        };
        let cut = dir.join("cut");
        copy_folder(&folder, &cut);
        assert_eq!(read_parts(&cut).len(), 2, "the third part is being written");

        // The newest piece did not reach the disk whole.
        let torn = dir.join("torn");
        copy_folder(&cut, &torn);
        let newest = &read_window(&cut).unwrap().pieces.pop().unwrap().file;
        let newest = torn.join(LIVE_FOLDER).join(newest);
        let half = std::fs::metadata(&newest).unwrap().len() / 2;
        let file = std::fs::File::options().write(true).open(&newest).unwrap();
        file.set_len(half).unwrap();

        // And a cut before the first part was complete.
        let early = dir.join("early");
        copy_folder(&cut, &early);
        std::fs::remove_file(early.join(PARTS_LIST)).unwrap();

        for (folder, count, ends) in [(&cut, 3, 20.0), (&torn, 3, 18.0), (&early, 1, 20.0)] {
            assert!(save_last_part("ffmpeg", folder));
            assert!(!save_last_part("ffmpeg", folder), "nothing is left to save");
            let parts = tidy(folder);
            assert_eq!(parts.len(), count, "{parts:?}");
            let last = parts.last().unwrap();
            assert!((last.end - ends).abs() < 0.2, "{parts:?}");
            let about = probe(&folder.join(&last.file));
            let streams = about["streams"].as_array().unwrap();
            let codecs: Vec<_> = streams.iter().map(|s| s["codec_name"].as_str()).collect();
            assert_eq!(codecs, [Some("h264"), Some("opus")]);
            let seconds: f64 = about["format"]["duration"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            assert!(
                (seconds - (last.end - last.start)).abs() < 0.2,
                "{seconds} {last:?}"
            );
            assert!(!folder.join(LIVE_FOLDER).exists());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn probe(file: &Path) -> serde_json::Value {
        let output = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries"])
            .args([
                "format=duration:stream=codec_name,start_time,width",
                "-of",
                "json",
            ])
            .arg(file)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn number(value: &serde_json::Value) -> f64 {
        value.as_str().unwrap().parse().unwrap()
    }

    async fn wait_finished(
        finished: &mut tokio::sync::mpsc::UnboundedReceiver<Finished>,
        limit: Duration,
    ) -> Finished {
        tokio::time::timeout(limit, finished.recv())
            .await
            .expect("the recording did not end in time")
            .expect("the recorder stopped without a recording")
    }

    /// The parts follow each other without gaps, each plays with sound and pictures in step, and
    /// together they last `seconds`.
    fn assert_plays_in_step(done: &Finished, seconds: f64) -> Vec<Part> {
        let parts = read_parts(&done.folder);
        assert!(!parts.is_empty(), "no complete part");
        for pair in parts.windows(2) {
            assert!((pair[1].start - pair[0].end).abs() < 0.001, "{pair:?}");
        }
        for part in [&parts[0], &parts[parts.len() - 1]] {
            let report = probe(&done.folder.join(&part.file));
            let streams = report["streams"].as_array().unwrap();
            let video = streams.iter().find(|s| s["codec_name"] == "h264").unwrap();
            let audio = streams.iter().find(|s| s["codec_name"] == "opus").unwrap();
            let length = number(&report["format"]["duration"]);
            assert!(
                (length - (part.end - part.start)).abs() < 0.1,
                "{} lasts {length} s, the list says {part:?}",
                part.file
            );
            let gap = (number(&video["start_time"]) - number(&audio["start_time"])).abs();
            assert!(
                gap < 0.05,
                "sound and pictures start {gap} s apart in {}",
                part.file
            );
        }
        let length = parts[parts.len() - 1].end;
        assert!(
            (length - seconds).abs() < 0.2,
            "{length} s instead of {seconds}"
        );
        #[expect(clippy::cast_precision_loss, reason = "milliseconds of a few hours")]
        let reported = done.duration_ms as f64 / 1000.0;
        assert!((reported - seconds).abs() < 0.1, "reported {reported} s");
        parts
    }

    #[tokio::test]
    async fn a_broadcast_becomes_parts_that_play_in_step() {
        if !ffmpeg_found() {
            return;
        }
        let dir = scratch("plain");
        let pictures = pictures(&dir, "320x180");
        let (tx, mut finished) = tokio::sync::mpsc::unbounded_channel();
        let recordings = dir.join("recordings");
        let (recorder, link) = Recorder::start(
            "ffmpeg",
            &recordings,
            10,
            RecordQuality::default(),
            Arc::new(|_| Ok(())),
            tx,
        )
        .unwrap();
        let started = Instant::now();
        let sender = std::thread::spawn(move || {
            broadcast(&link, &pictures, 30);
            link
        });
        let done = wait_finished(&mut finished, Duration::from_secs(60)).await;
        drop(sender.join().unwrap());
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "faster than real time"
        );
        assert!(!done.folder.to_string_lossy().contains(".part"));
        assert_eq!(done.bytes, folder_bytes(&done.folder));
        let parts = assert_plays_in_step(&done, 29.97);
        assert_eq!(parts.len(), 3, "parts of ten seconds: {parts:?}");
        let names: Vec<_> = std::fs::read_dir(&recordings)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name != LOG)
            .collect();
        assert_eq!(
            names.len(),
            1,
            "one folder, nothing left half-written: {names:?}"
        );
        assert_eq!(recorder.state(), RecordState::Waiting);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_part_being_written_plays_from_the_live_window() {
        if !ffmpeg_found() {
            return;
        }
        let dir = scratch("window");
        let pictures = pictures(&dir, "320x180");
        let (tx, mut finished) = tokio::sync::mpsc::unbounded_channel();
        let recordings = dir.join("recordings");
        // The disk check runs every 200 ms in tests: it looks at the window while it is written.
        let seen: Arc<std::sync::Mutex<Vec<crate::live_window::LiveWindow>>> = Arc::default();
        let looked = Arc::clone(&seen);
        let watched = recordings.clone();
        let guard: DiskGuard = Arc::new(move |_| {
            let writing = std::fs::read_dir(&watched)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .find(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .ends_with(WRITING_SUFFIX)
                });
            if let Some(window) =
                writing.and_then(|entry| crate::live_window::read_window(&entry.path()))
            {
                looked.lock().unwrap().push(window);
            }
            Ok(())
        });
        let (_recorder, link) = Recorder::start(
            "ffmpeg",
            &recordings,
            10,
            RecordQuality::default(),
            guard,
            tx,
        )
        .unwrap();
        let sender = std::thread::spawn(move || {
            let seq = AtomicU64::new(0);
            for second in 0..30 {
                broadcast_slice(&link, &pictures, second, &seq);
                std::thread::sleep(Duration::from_millis(60));
            }
            link
        });
        let done = wait_finished(&mut finished, Duration::from_secs(60)).await;
        drop(sender.join().unwrap());
        assert!(
            !done.folder.join(LIVE_FOLDER).exists(),
            "the window goes with the broadcast"
        );
        let parts = read_parts(&done.folder);
        let windows = seen.lock().unwrap();
        let last = windows
            .last()
            .expect("the window was readable while recording");
        assert!(
            last.mime.starts_with("video/mp4; codecs=\"avc1.") && last.mime.ends_with(",opus\""),
            "{}",
            last.mime
        );
        // The window's pieces follow each other and sit on the parts' timeline.
        for pair in last.pieces.windows(2) {
            assert!((pair[0].end - pair[1].start).abs() < 0.001, "{pair:?}");
        }
        let newest = last.pieces.last().unwrap();
        let total = parts.last().unwrap().end;
        assert!(newest.end <= total + 0.1, "{newest:?} within {total}");
        assert!(
            windows
                .iter()
                .any(|window| window.pieces.iter().any(|piece| piece.end > 21.0)
                    && window.pieces.first().is_some_and(|piece| piece.start < 1.0)),
            "the window held the whole part being written"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_full_disk_stops_the_recording_and_keeps_what_was_written() {
        if !ffmpeg_found() {
            return;
        }
        let dir = scratch("limit");
        let pictures = pictures(&dir, "320x180");
        let (tx, mut finished) = tokio::sync::mpsc::unbounded_channel();
        // The disk "fills up" once the file passes 100 KB.
        let seen = Arc::new(AtomicU64::new(0));
        let watched = Arc::clone(&seen);
        let full = Arc::new(AtomicBool::new(false));
        let filled = Arc::clone(&full);
        let guard: DiskGuard = Arc::new(move |bytes| {
            watched.fetch_max(bytes, Ordering::Relaxed);
            if bytes > 100_000 {
                filled.store(true, Ordering::Relaxed);
                Err("free space fell below 50 GB".to_owned())
            } else {
                Ok(())
            }
        });
        let (recorder, link) = Recorder::start(
            "ffmpeg",
            &dir.join("rec"),
            2,
            RecordQuality::default(),
            guard,
            tx,
        )
        .unwrap();
        // The broadcast goes on at its own pace, at least 40 s and until the disk is full, as a real
        // one would; the recorder may never hold it up. Frames it cannot take are dropped.
        let wall = Instant::now();
        let sender = std::thread::spawn(move || {
            let pictures: Vec<Vec<u8>> = pictures;
            let seq = AtomicU64::new(0);
            for second in 0..400u64 {
                if second >= 40 && full.load(Ordering::Relaxed) {
                    break;
                }
                broadcast_slice(&link, &pictures, second, &seq);
                std::thread::sleep(Duration::from_millis(20));
            }
            link
        });
        let done = wait_finished(&mut finished, Duration::from_secs(30)).await;
        let link = sender.join().unwrap();
        assert!(wall.elapsed() < Duration::from_secs(20));
        assert!(done.bytes > 100_000 && done.duration_ms > 0, "{done:?}");
        assert!(
            matches!(
                recorder.state(),
                RecordState::Stopped {
                    problem: RecordProblem::DiskLimit,
                    ..
                }
            ),
            "{:?}",
            recorder.state()
        );
        let parts = read_parts(&done.folder);
        assert!(!parts.is_empty());
        probe(&done.folder.join(&parts[0].file));
        drop(link);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn frames_lost_for_long_leave_one_recording_that_goes_on() {
        if !ffmpeg_found() {
            return;
        }
        let dir = scratch("lost");
        let pictures = pictures(&dir, "320x180");
        let (tx, mut finished) = tokio::sync::mpsc::unbounded_channel();
        let (recorder, link) = Recorder::start(
            "ffmpeg",
            &dir.join("rec"),
            10,
            RecordQuality::default(),
            Arc::new(|_| Ok(())),
            tx,
        )
        .unwrap();
        // Five seconds, then just under ten the recorder could not take (a stalled disk), then six
        // more. The sound comes back in the middle of a group of pictures; the pictures wait for
        // the next keyframe, so their gap is eleven seconds and the sound's just under ten. FFmpeg
        // must keep both as they are rather than «correct» one of them.
        let sender = std::thread::spawn(move || {
            let seq = AtomicU64::new(0);
            broadcast_frames(&link, &pictures, 0..150, &seq, true);
            seq.fetch_add(frames_in(150..449), Ordering::Relaxed);
            broadcast_frames(&link, &pictures, 449..629, &seq, true);
            link
        });
        let done = wait_finished(&mut finished, Duration::from_secs(60)).await;
        drop(sender.join().unwrap());
        assert_eq!(recorder.state(), RecordState::Waiting, "{done:?}");
        // One recording through the gap, not a new one after it.
        assert!((20_000..21_800).contains(&done.duration_ms), "{done:?}");
        let parts = read_parts(&done.folder);
        assert!(!parts.is_empty());
        for part in &parts {
            probe(&done.folder.join(&part.file));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One second of the broadcast starting at `second`, with consecutive frame numbers.
    /// Sends one second of the broadcast; `seq` belongs to one test, so tests running at the same
    /// time never see each other's numbers as skipped frames.
    fn broadcast_slice(link: &RestreamLink, pictures: &[Vec<u8>], second: u64, seq: &AtomicU64) {
        broadcast_frames(link, pictures, second * 30..(second + 1) * 30, seq, false);
    }

    /// Sends the pictures numbered `indexes` (30 a second) with their sound; `wait` waits for the
    /// recorder instead of dropping what it cannot take.
    fn broadcast_frames(
        link: &RestreamLink,
        pictures: &[Vec<u8>],
        indexes: std::ops::Range<u64>,
        seq: &AtomicU64,
        wait: bool,
    ) {
        let wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let send = |message| {
            if wait {
                link.frames.send(message).unwrap();
            } else {
                // Like the relay: never wait for the recorder.
                let _ = link.frames.try_send(message);
            }
        };
        for index in indexes {
            for audio in index * 1000 / 30 / 20..(index + 1) * 1000 / 30 / 20 {
                let message = RestreamFrame::Audio(SourceFrame {
                    seq: seq.fetch_add(1, Ordering::Relaxed) + 1,
                    data: Arc::from(&[0xfc, 0xff, 0xfe][..]),
                    time: MediaTime::new(audio * 960, Frequency::FORTY_EIGHT_KHZ),
                    network_time: Instant::now(),
                    keyframe: false,
                    sender: Some((wall, MediaTime::new(0, Frequency::FORTY_EIGHT_KHZ))),
                    codec: "opus",
                    channels: 2,
                });
                send(message);
            }
            let picture = &pictures[(index % 60) as usize];
            let message = RestreamFrame::Video(SourceFrame {
                seq: seq.fetch_add(1, Ordering::Relaxed) + 1,
                data: Arc::from(picture.as_slice()),
                time: MediaTime::from_90khz(index * 3_000),
                network_time: Instant::now(),
                keyframe: is_keyframe(picture),
                sender: Some((wall, MediaTime::from_90khz(0))),
                codec: "h264",
                channels: 2,
            });
            send(message);
        }
    }

    /// How many frames, pictures and sound, [`broadcast_frames`] sends for `indexes`.
    fn frames_in(indexes: std::ops::Range<u64>) -> u64 {
        let audio = |index: u64| index * 1000 / 30 / 20;
        indexes.end - indexes.start + audio(indexes.end) - audio(indexes.start)
    }

    #[tokio::test]
    async fn pictures_that_are_not_h264_are_explained_and_nothing_is_written() {
        let dir = scratch("vp8");
        let (tx, _finished) = tokio::sync::mpsc::unbounded_channel();
        let (recorder, link) = Recorder::start(
            "ffmpeg",
            &dir,
            10,
            RecordQuality::default(),
            Arc::new(|_| Ok(())),
            tx,
        )
        .unwrap();
        link.frames
            .send(RestreamFrame::Video(SourceFrame {
                seq: 1,
                data: Arc::from(&[0u8][..]),
                time: MediaTime::from_90khz(0),
                network_time: Instant::now(),
                keyframe: true,
                sender: None,
                codec: "vp8",
                channels: 2,
            }))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while recorder.state() == RecordState::Waiting && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            recorder.state(),
            RecordState::Stopped {
                problem: RecordProblem::NotH264,
                words: "vp8".into()
            }
        );
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_gets_its_final_name_and_parts_are_read_safely() {
        assert_eq!(
            done_path(Path::new("/data/recordings/1700000000000.part")),
            Path::new("/data/recordings/1700000000000")
        );
        let args = ffmpeg_args(300, &RecordQuality::default());
        assert!(
            args.windows(2).any(|pair| pair == ["-c:v", "copy"]),
            "never re-encoded"
        );
        assert!(args.windows(2).any(|pair| pair == ["-f", "tee"]));
        let outputs = args.last().unwrap();
        assert!(outputs.contains(":segment_time=300:segment_list=parts.csv]part-%05d.mp4|"));
        assert!(outputs.contains("hls_list_size=210:"));
        assert!(outputs.ends_with("]live/live.m3u8"), "{outputs}");
        assert!(!outputs.contains(' '), "one option string: {outputs}");
        assert!(is_part_name("part-00012.mp4"));
        for bad in [
            "../part-1.mp4",
            "part-.mp4",
            "part-1.mp4.bak",
            "part-a.mp4",
            "parts.csv",
        ] {
            assert!(!is_part_name(bad), "{bad}");
        }
        let dir = scratch("list");
        std::fs::write(
            dir.join(PARTS_LIST),
            "part-00000.mp4,0.000000,300.0\n../../etc/passwd,0,1\npart-00001.mp4,300.0,412.5\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("part-00002.mp4"),
            b"written when the power went out",
        )
        .unwrap();
        let parts = tidy(&dir);
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[1],
            Part {
                file: "part-00001.mp4".into(),
                start: 300.0,
                end: 412.5
            }
        );
        assert!(
            !dir.join("part-00002.mp4").exists(),
            "the unfinished part is gone"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quality_choices_become_ffmpeg_arguments_and_unknown_ones_are_refused() {
        let copy = RecordQuality::default();
        assert!(copy.is_valid());
        let args = ffmpeg_args(300, &copy);
        assert!(args.windows(2).any(|pair| pair == ["-c:v", "copy"]));
        assert!(args.windows(2).any(|pair| pair == ["-c:a", "copy"]));
        let small = RecordQuality {
            video_encoder: "libx265".into(),
            height: 360,
            fps: 30,
            video_kbps: 700,
            audio_encoder: "aac".into(),
            audio_kbps: 320,
        };
        assert!(small.is_valid());
        let args = ffmpeg_args(300, &small);
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-vf", "fps=30,scale=-2:'min(ih,360)'"])
        );
        assert!(args.windows(2).any(|pair| pair == ["-b:v", "700k"]));
        assert!(args.windows(2).any(|pair| pair == ["-b:a", "320k"]));
        assert!(args.windows(2).any(|pair| pair == ["-tag:v", "hvc1"]));
        assert!(
            !args.iter().any(|arg| arg.contains("filter_units")),
            "only for copied H.264"
        );
        let card = RecordQuality {
            video_encoder: "h264_vaapi".into(),
            ..small.clone()
        };
        let args = ffmpeg_args(300, &card);
        assert_eq!(args[4..6], ["-vaapi_device", VAAPI_DEVICE]);
        assert!(args.iter().any(|arg| arg.ends_with("format=nv12,hwupload")));
        for wrong in [
            RecordQuality {
                video_encoder: "libx264 -y".into(),
                ..small.clone()
            },
            RecordQuality {
                audio_encoder: "mp3".into(),
                ..small.clone()
            },
            RecordQuality {
                height: 361,
                ..small.clone()
            },
            RecordQuality {
                audio_kbps: 512,
                ..small.clone()
            },
            RecordQuality {
                video_kbps: 10,
                ..small
            },
        ] {
            assert!(!wrong.is_valid(), "{wrong:?}");
        }
    }

    #[tokio::test]
    async fn a_recording_can_be_made_smaller_with_rich_sound() {
        if !ffmpeg_found() || !available_encoders("ffmpeg").contains(&"libx264".to_owned()) {
            return;
        }
        let dir = scratch("smaller");
        let pictures = pictures(&dir, "640x360");
        let (tx, mut finished) = tokio::sync::mpsc::unbounded_channel();
        let quality = RecordQuality {
            video_encoder: "libx264".into(),
            height: 240,
            fps: 0,
            video_kbps: 300,
            audio_encoder: "aac".into(),
            audio_kbps: 320,
        };
        let (_recorder, link) = Recorder::start(
            "ffmpeg",
            &dir.join("rec"),
            10,
            quality,
            Arc::new(|_| Ok(())),
            tx,
        )
        .unwrap();
        let sender = std::thread::spawn(move || {
            broadcast(&link, &pictures, 12);
            link
        });
        let done = wait_finished(&mut finished, Duration::from_secs(60)).await;
        drop(sender.join().unwrap());
        let parts = read_parts(&done.folder);
        assert_eq!(parts.len(), 2, "{parts:?}");
        let output = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries"])
            .args(["stream=codec_name,height,sample_rate", "-of", "json"])
            .arg(done.folder.join(&parts[0].file))
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let streams = report["streams"].as_array().unwrap();
        assert!(
            streams
                .iter()
                .any(|s| s["codec_name"] == "h264" && s["height"] == 240),
            "{report}"
        );
        assert!(
            streams
                .iter()
                .any(|s| s["codec_name"] == "aac" && s["sample_rate"] == "48000"),
            "{report}"
        );
        let end = parts[1].end;
        assert!((end - 12.0).abs() < 0.2, "{end} s");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A five-hour broadcast squeezed in time (requirement В-708): small pictures, sound packets
    /// and sender reports as OBS sends them, as fast as FFmpeg takes them. Run by hand:
    /// `SYRNYK_RECORD_DIR=<folder on a disk> cargo test -p syrnyk-media --release -- --ignored
    /// five_hour --nocapture`. The folder must be on a disk, not in `/tmp`, which may live in
    /// memory: the recording takes about 800 MB.
    #[tokio::test]
    #[ignore = "writes about 800 MB to SYRNYK_RECORD_DIR"]
    async fn a_five_hour_broadcast_is_recorded_whole_and_seeks_fast() {
        assert!(ffmpeg_found(), "FFmpeg is needed");
        let dir = PathBuf::from(std::env::var_os("SYRNYK_RECORD_DIR").expect("SYRNYK_RECORD_DIR"))
            .join(format!("syrnyk-record-five-hours-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pictures = pictures(&dir, "160x90");
        let (tx, mut finished) = tokio::sync::mpsc::unbounded_channel();
        let (_recorder, link) = Recorder::start(
            "ffmpeg",
            &dir.join("rec"),
            PART_SECONDS,
            RecordQuality::default(),
            Arc::new(|_| Ok(())),
            tx,
        )
        .unwrap();
        let started = Instant::now();
        let sender = std::thread::spawn(move || {
            broadcast(&link, &pictures, 5 * 3600);
            link
        });
        let done = wait_finished(&mut finished, Duration::from_secs(3600)).await;
        drop(sender.join().unwrap());
        println!(
            "five hours recorded in {:?}: {} bytes, {} ms; file {}",
            started.elapsed(),
            done.bytes,
            done.duration_ms,
            done.folder.display()
        );
        let parts = assert_plays_in_step(&done, 5.0 * 3600.0 - 1.0 / 30.0);
        println!("{} parts", parts.len());
        let last = parts.iter().find(|part| part.end > 17_940.0).unwrap();
        // Jumping to the last minute opens only the last part.
        let seek = Instant::now();
        let status = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-ss"])
            .arg(format!("{:.3}", 17_940.0 - last.start))
            .arg("-i")
            .arg(done.folder.join(&last.file))
            .args(["-frames:v", "1", "-f", "null", "-"])
            .status()
            .unwrap();
        assert!(status.success());
        println!("seeking to 4:59:00 took {:?}", seek.elapsed());
        assert!(seek.elapsed() < Duration::from_secs(5));
        if std::env::var_os("SYRNYK_KEEP_RECORDING").is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
