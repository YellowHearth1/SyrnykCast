//! Forwarding the broadcast to Twitch and YouTube by the server itself
//! (requirement В-483): OBS sends one broadcast to SyrnykCast and needs no plugin for several
//! outputs, and the broadcast ends on every platform the moment OBS stops.
//!
//! The relay hands each forwarder the pictures of one quality and the sound. The forwarder puts
//! them into an MPEG transport stream with their original timing ([`crate::mpegts`]); FFmpeg only
//! turns the Opus sound into AAC, which RTMP platforms take, and copies the pictures untouched
//! into FLV; the FLV goes to the platform through this server's own RTMP client
//! ([`crate::rtmp`]), so the stream key never reaches FFmpeg.
//!
//! Sound and pictures travel as separate RTP streams with clocks of their own. When OBS sends
//! RTCP sender reports, both are placed on its wall clock; otherwise each stream's clock is tied
//! to the arrival time of its least delayed frames, which differs from the true moment by only
//! the network's smallest delay, the same for both.

use crate::flv;
use crate::h264::picture_size;
use crate::mpegts::TsWriter;
use crate::relay::QualityChoice;
use crate::rtmp::{AddressRule, Endpoint, Publisher, RtmpError, Stage};
use crate::timeline::{Clock, Timing, clock_jumped, seconds};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use str0m::media::MediaTime;
use tokio::io::AsyncReadExt;
use tokio::sync::watch;
use tokio_rustls::rustls::ClientConfig;

/// Bitrates of the AAC sound sent to the platforms, in kbit/s. Twitch and YouTube name 128 or
/// 160 for stereo; 320 is the most AAC needs.
pub const AUDIO_KBPS: std::ops::RangeInclusive<u32> = 96..=320;
/// The sound bitrate when nothing else is chosen.
pub const DEFAULT_AUDIO_KBPS: u32 = 160;
/// Frames waiting for the forwarder: about three seconds of 60 pictures and 50 sound packets a
/// second; more means the upload to the platform is too slow.
const QUEUE: usize = 330;
/// The broadcast is over when nothing came for this long.
const SOURCE_GONE: Duration = Duration::from_secs(3);
/// Forwarding stops when the pictures of its quality stop this long while the sound goes on (the
/// layer vanished, say after the server's encoder failed): the platform would show a frozen
/// picture. It starts again with the next keyframe.
const VIDEO_GONE: Duration = Duration::from_secs(5);
/// Waiting time before connecting again after a network failure, by how many came in a row. The
/// first tries follow at once: the platform's viewers sit before a stopped picture, and a platform
/// ends a broadcast that stays away.
const RETRY_AFTER: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];
/// After this long on air a failure is a new one, not the last one again.
const WENT_WELL: Duration = Duration::from_secs(60);
/// Waiting time after the platform refused the key: asking again at once would not help, and the
/// streamer may be fixing the key meanwhile. A key that has worked in this broadcast is right: after a
/// break the platform may still hold the connection before, so that refusal is one of the network.
const KEY_RETRY_AFTER: Duration = Duration::from_secs(60);
/// Without sender reports, the arrival times of this long tie the clocks before the first start.
const WARM_UP: Duration = Duration::from_millis(800);
/// How long the platform may take to receive the end of the broadcast.
const FINISH_TIMEOUT: Duration = Duration::from_secs(6);
const LOG: &str = "ffmpeg.log";

/// Where and how to forward.
#[derive(Clone)]
pub struct Target {
    /// `rtmps://host/app` without the key.
    pub url: String,
    /// The stream key; it stays in this process.
    pub key: String,
    /// The quality sent: the original by default, or a lighter layer.
    pub quality: QualityChoice,
    /// AAC bitrate, one of [`AUDIO_KBPS`].
    pub audio_kbps: u32,
    /// Which addresses the host may lead to; checked after its name is looked up.
    pub allowed: AddressRule,
}

impl std::fmt::Debug for Target {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Target")
            .field("url", &self.url)
            .field("key", &"•••")
            .field("quality", &self.quality)
            .field("audio_kbps", &self.audio_kbps)
            .finish()
    }
}

/// A known reason forwarding stopped, for a plain explanation in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// FFmpeg is not installed or does not start.
    NoFfmpeg,
    /// FFmpeg stopped with its own words.
    Ffmpeg,
    /// The pictures are not H.264, which RTMP platforms take.
    NotH264,
    /// The server address is not a plain RTMP link.
    BadUrl,
    /// The host name was not found: no internet or no DNS.
    NoAddress,
    /// The host leads into a private network, which the streamer did not allow for it.
    PrivateAddress,
    /// The platform's server could not be reached.
    NoConnection,
    /// The secure connection failed, usually a wrong system clock or certificates.
    Tls,
    /// The address answers, but not as an RTMP server.
    NotRtmp,
    /// The platform refused the stream key with words of its own.
    KeyRefused,
    /// The platform closed the connection when it got the key: usually a wrong or old key.
    ClosedAtKey,
    /// The platform refused something else.
    Refused,
    /// The platform did not answer in time.
    Timeout,
    /// The connection broke during the broadcast.
    Network,
    /// The pictures of the chosen quality stopped while the sound went on.
    NoVideo,
}

/// What a forwarder is doing, for the panel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RestreamState {
    /// No broadcast.
    #[default]
    Waiting,
    /// Connecting to the platform.
    Connecting,
    /// Sending.
    Live {
        /// Start of the forwarding, Unix milliseconds.
        since_ms: u64,
        /// Picture size sent.
        width: u32,
        /// Picture height sent.
        height: u32,
        /// Bitrate sent to the platform, sound included.
        kbps: u32,
        /// Longest time between keyframes seen; Twitch and YouTube want at most 2 s.
        keyframe_ms: u32,
        /// Times the upload could not keep up and pictures were skipped.
        behind: u32,
    },
    /// Stopped; another attempt follows unless the cause needs the streamer.
    Failed {
        /// What went wrong.
        problem: Problem,
        /// The platform's or FFmpeg's own words, without the key.
        words: String,
    },
}

/// A frame for the forwarder.
pub(crate) enum RestreamFrame {
    Video(SourceFrame),
    Audio(SourceFrame),
    /// OBS stopped the broadcast.
    End,
}

/// A frame as it came from OBS.
pub(crate) struct SourceFrame {
    /// Counts every frame offered to this forwarder, so skipped ones are noticed.
    pub(crate) seq: u64,
    pub(crate) data: Arc<[u8]>,
    pub(crate) time: MediaTime,
    pub(crate) network_time: Instant,
    pub(crate) keyframe: bool,
    /// The last sender report: wall clock and the RTP time of that moment.
    pub(crate) sender: Option<(SystemTime, MediaTime)>,
    /// The codec as browsers name it, `h264` for the pictures RTMP takes.
    pub(crate) codec: &'static str,
    /// Sound channels.
    pub(crate) channels: u8,
}

/// The relay's end of a forwarder.
pub struct RestreamLink {
    pub(crate) frames: SyncSender<RestreamFrame>,
    pub(crate) quality: QualityChoice,
    /// The layer this broadcast is forwarded from, fixed at its first keyframe: switching would
    /// change the picture size in the middle of the platform's stream.
    pub(crate) locked: Option<Option<str0m::media::Rid>>,
    pub(crate) seq: u64,
}

/// Forwards the broadcast while it exists.
pub struct Restreamer {
    stop: Arc<AtomicBool>,
    state: watch::Receiver<RestreamState>,
}

impl Restreamer {
    /// Starts the forwarder's thread; connecting waits for the broadcast's first keyframe.
    /// `dir` is a folder for FFmpeg's log; `runtime` carries the network side.
    ///
    /// # Errors
    /// Fails when the thread cannot be started or the folder cannot be made.
    pub fn start(
        ffmpeg: &str,
        target: Target,
        tls: Arc<ClientConfig>,
        dir: &Path,
        runtime: tokio::runtime::Handle,
    ) -> std::io::Result<(Self, RestreamLink)> {
        std::fs::create_dir_all(dir)?;
        let (frames_tx, frames) = mpsc::sync_channel(QUEUE);
        let (state_tx, state) = watch::channel(RestreamState::Waiting);
        let stop = Arc::new(AtomicBool::new(false));
        let quality = target.quality;
        let worker = Worker {
            ffmpeg: ffmpeg.to_owned(),
            target,
            tls,
            log: dir.join(LOG),
            runtime,
            frames,
            state: Arc::new(state_tx),
            stop: Arc::clone(&stop),
            video: Clock::default(),
            audio: Clock::default(),
            job: None,
            retry_after: None,
            failures: 0,
            key_works: false,
            hold: false,
            last_seq: None,
            need_keyframe: true,
            behind: 0,
            last_frame: None,
            last_video: None,
        };
        thread::Builder::new()
            .name("restream".into())
            .spawn(move || worker.run())?;
        Ok((
            Self { stop, state },
            RestreamLink {
                frames: frames_tx,
                quality,
                locked: None,
                seq: 0,
            },
        ))
    }

    /// Current state.
    #[must_use]
    pub fn state(&self) -> RestreamState {
        self.state.borrow().clone()
    }
}

impl Drop for Restreamer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Shown while sending: filled by the frames' side, read by the network side.
#[derive(Clone, Copy, Default)]
struct Picture {
    width: u32,
    height: u32,
    keyframe_ms: u32,
    behind: u32,
}

/// One forwarding from a keyframe until the broadcast ends or fails.
struct Job {
    started: Instant,
    stdin: Option<ChildStdin>,
    child: Arc<Mutex<Child>>,
    task: tokio::task::JoinHandle<()>,
    failed: Arc<AtomicBool>,
    writer: TsWriter,
    timing: Timing,
    picture: Arc<Mutex<Picture>>,
    last_keyframe: Instant,
    /// [`Timing::elapsed`] of the last picture written.
    last_elapsed: f64,
    buffer: Vec<u8>,
}

struct Worker {
    ffmpeg: String,
    target: Target,
    tls: Arc<ClientConfig>,
    log: PathBuf,
    runtime: tokio::runtime::Handle,
    frames: Receiver<RestreamFrame>,
    state: Arc<watch::Sender<RestreamState>>,
    stop: Arc<AtomicBool>,
    video: Clock,
    audio: Clock,
    job: Option<Job>,
    retry_after: Option<Instant>,
    /// Network failures in a row.
    failures: usize,
    /// The platform has taken the key in this broadcast.
    key_works: bool,
    /// A refused key or a wrong codec waits for the next broadcast instead of retrying.
    hold: bool,
    last_seq: Option<u64>,
    need_keyframe: bool,
    behind: u32,
    last_frame: Option<Instant>,
    /// When the last picture came, to notice pictures stopping while the sound goes on.
    last_video: Option<Instant>,
}

impl Worker {
    fn run(mut self) {
        loop {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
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
            if self.job.is_some() && self.last_video.is_some_and(|at| at.elapsed() > VIDEO_GONE) {
                self.end_job();
                self.state.send_replace(RestreamState::Failed {
                    problem: Problem::NoVideo,
                    words: String::new(),
                });
            }
            if matches!(*self.state.borrow(), RestreamState::Live { .. }) {
                self.key_works = true;
            }
            if let Some(job) = self
                .job
                .as_ref()
                .filter(|job| job.failed.load(Ordering::Relaxed))
            {
                if job.started.elapsed() >= WENT_WELL {
                    self.failures = 0;
                }
                // The network side failed and said why; start again at a later keyframe.
                self.end_job();
                let refused = matches!(
                    &*self.state.borrow(),
                    RestreamState::Failed {
                        problem: Problem::KeyRefused | Problem::ClosedAtKey | Problem::Refused,
                        ..
                    }
                );
                let wait = if refused && !self.key_works {
                    KEY_RETRY_AFTER
                } else {
                    self.pause()
                };
                self.retry_after = Some(Instant::now() + wait);
            }
        }
        self.end_job();
    }

    /// How long to wait after one more network failure.
    fn pause(&mut self) -> Duration {
        let wait = RETRY_AFTER[self.failures.min(RETRY_AFTER.len() - 1)];
        self.failures += 1;
        wait
    }

    fn broadcast_ended(&mut self) {
        let had_job = self.job.is_some();
        self.end_job();
        self.video = Clock::default();
        self.audio = Clock::default();
        self.last_frame = None;
        self.last_video = None;
        self.last_seq = None;
        self.retry_after = None;
        self.failures = 0;
        self.key_works = false;
        self.hold = false;
        self.behind = 0;
        if had_job || !matches!(*self.state.borrow(), RestreamState::Failed { .. }) {
            self.state.send_replace(RestreamState::Waiting);
        }
    }

    fn count(&mut self, frame: &SourceFrame) {
        if self.last_seq.is_some_and(|last| frame.seq != last + 1) {
            // Frames were skipped: the upload is too slow. Pictures wait for a keyframe.
            self.need_keyframe = true;
            self.behind += 1;
            if let Some(job) = &self.job {
                job.picture
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .behind = self.behind;
            }
        }
        self.last_seq = Some(frame.seq);
        self.last_frame = Some(Instant::now());
    }

    fn on_video(&mut self, frame: &SourceFrame) {
        self.count(frame);
        self.last_video = Some(Instant::now());
        self.video.observe(frame);
        if frame.codec != "h264" {
            if !self.hold {
                self.hold = true;
                self.end_job();
                self.state.send_replace(RestreamState::Failed {
                    problem: Problem::NotH264,
                    words: frame.codec.to_owned(),
                });
            }
            return;
        }
        let jumped = self
            .job
            .as_ref()
            .is_some_and(|job| clock_jumped(job.last_elapsed, job.timing.elapsed(frame.time)));
        if jumped {
            self.end_job();
            self.video = Clock::default();
            self.audio = Clock::default();
            self.video.observe(frame);
            self.state.send_replace(RestreamState::Waiting);
        }
        if self.job.is_none() && !self.try_start(frame) {
            return;
        }
        if self.need_keyframe && !frame.keyframe {
            return;
        }
        self.need_keyframe = false;
        let Some(job) = self.job.as_mut() else { return };
        if frame.keyframe {
            let gap = job.last_keyframe.elapsed();
            job.last_keyframe = Instant::now();
            let mut picture = job.picture.lock().unwrap_or_else(PoisonError::into_inner);
            picture.keyframe_ms = picture
                .keyframe_ms
                .max(u32::try_from(gap.as_millis()).unwrap_or(u32::MAX));
            if let Some((width, height)) = picture_size(&frame.data) {
                picture.width = width;
                picture.height = height;
            }
        }
        job.last_elapsed = job.timing.elapsed(frame.time);
        let pts = job.timing.video_pts(frame.time);
        job.buffer.clear();
        job.writer
            .video(&mut job.buffer, &frame.data, pts, frame.keyframe);
        Self::feed(job);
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
        Self::feed(job);
    }

    /// Writes the job's buffer to FFmpeg; a failed write means FFmpeg is gone.
    fn feed(job: &mut Job) {
        let Some(stdin) = job.stdin.as_mut() else {
            return;
        };
        if stdin.write_all(&job.buffer).is_err() {
            job.stdin = None;
            job.failed.store(true, Ordering::Relaxed);
        }
    }

    /// Starts forwarding at this picture when it is a keyframe and the clocks are known.
    fn try_start(&mut self, frame: &SourceFrame) -> bool {
        if !frame.keyframe || self.hold {
            return false;
        }
        if self.retry_after.is_some_and(|at| Instant::now() < at) {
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
        let timing = Timing {
            reports,
            start_capture,
            start_media: seconds(frame.time),
            audio: None,
        };
        match self.launch(timing, frame) {
            Ok(job) => {
                self.job = Some(job);
                self.need_keyframe = false;
                true
            }
            Err(words) => {
                self.retry_after = Some(Instant::now() + self.pause());
                self.state.send_replace(RestreamState::Failed {
                    problem: Problem::NoFfmpeg,
                    words,
                });
                false
            }
        }
    }

    fn launch(&self, timing: Timing, frame: &SourceFrame) -> Result<Job, String> {
        let endpoint = match Endpoint::parse(&self.target.url) {
            Ok(endpoint) => endpoint,
            Err(_) => {
                // Not FFmpeg's fault, but nothing can start either.
                return Err(format!("{}: not an RTMP link", self.target.url));
            }
        };
        let log = std::fs::File::create(&self.log).map_err(|error| error.to_string())?;
        let mut child = Command::new(&self.ffmpeg)
            .args(ffmpeg_args(self.target.audio_kbps))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|error| format!("{}: {error}", self.ffmpeg))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or("FFmpeg gave no output")?;
        let child = Arc::new(Mutex::new(child));
        let failed = Arc::new(AtomicBool::new(false));
        let picture = Arc::new(Mutex::new(Picture {
            behind: self.behind,
            ..Picture::default()
        }));
        self.state.send_replace(RestreamState::Connecting);
        let task = self.runtime.spawn(send(Sending {
            endpoint,
            key: self.target.key.clone(),
            tls: Arc::clone(&self.tls),
            allowed: self.target.allowed,
            stdout: Mutex::new(Some(stdout)),
            child: Arc::clone(&child),
            failed: Arc::clone(&failed),
            state: Arc::clone(&self.state),
            picture: Arc::clone(&picture),
            log: self.log.clone(),
        }));
        Ok(Job {
            started: Instant::now(),
            stdin,
            child,
            task,
            failed,
            writer: TsWriter::new(frame.channels),
            timing,
            picture,
            last_keyframe: Instant::now(),
            last_elapsed: 0.0,
            buffer: Vec::new(),
        })
    }

    /// Ends the forwarding: FFmpeg gets the end of its input, sends what is left, and the
    /// platform hears that the broadcast is over.
    fn end_job(&mut self) {
        let Some(mut job) = self.job.take() else {
            return;
        };
        drop(job.stdin.take());
        let started = Instant::now();
        while !job.task.is_finished() && started.elapsed() < FINISH_TIMEOUT {
            thread::sleep(Duration::from_millis(20));
        }
        let mut child = job.child.lock().unwrap_or_else(PoisonError::into_inner);
        // FFmpeg has usually ended by itself already.
        let _ = child.kill();
        let _ = child.wait();
        job.task.abort();
        self.need_keyframe = true;
    }
}

/// FFmpeg's arguments: the transport stream on standard input, FLV on standard output, the
/// pictures copied and the sound made AAC. Nothing secret is among them.
fn ffmpeg_args(audio_kbps: u32) -> Vec<String> {
    let audio_kbps = audio_kbps.clamp(*AUDIO_KBPS.start(), *AUDIO_KBPS.end());
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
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
        "-c:v",
        "copy",
        // Access unit delimiters belong to the transport stream, not to FLV.
        "-bsf:v",
        "filter_units=remove_types=9",
        "-c:a",
        "aac",
        "-b:a",
        &format!("{audio_kbps}k"),
        "-ar",
        "48000",
        "-ac",
        "2",
        // Never hold pictures back for more than a second while waiting for sound.
        "-max_interleave_delta",
        "1000000",
        "-flush_packets",
        "1",
        "-f",
        "flv",
        "-flvflags",
        "no_duration_filesize",
        "pipe:1",
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect()
}

/// The network side of one forwarding.
struct Sending {
    endpoint: Endpoint,
    key: String,
    tls: Arc<ClientConfig>,
    allowed: AddressRule,
    /// Taken once inside the runtime, where it can be turned into an asynchronous pipe.
    stdout: Mutex<Option<std::process::ChildStdout>>,
    child: Arc<Mutex<Child>>,
    failed: Arc<AtomicBool>,
    state: Arc<watch::Sender<RestreamState>>,
    picture: Arc<Mutex<Picture>>,
    log: PathBuf,
}

impl Sending {
    fn fail(&self, problem: Problem, words: String) {
        // A platform may repeat the stream name, which is the key, in its refusal.
        let words = without_key(&words, &self.key);
        tracing::warn!(?problem, %words, server = %self.endpoint.host, "forwarding stopped");
        self.failed.store(true, Ordering::Relaxed);
        let _ = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .kill();
        self.state
            .send_replace(RestreamState::Failed { problem, words });
    }

    fn live(&self, since_ms: u64, kbps: u32) {
        let picture = *self.picture.lock().unwrap_or_else(PoisonError::into_inner);
        self.state.send_replace(RestreamState::Live {
            since_ms,
            width: picture.width,
            height: picture.height,
            kbps,
            keyframe_ms: picture.keyframe_ms,
            behind: picture.behind,
        });
    }
}

async fn send(sending: Sending) {
    let Some(stdout) = sending
        .stdout
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    else {
        sending.fail(Problem::Ffmpeg, "FFmpeg gave no output".into());
        return;
    };
    let mut stdout = match tokio::process::ChildStdout::from_std(stdout) {
        Ok(stdout) => stdout,
        Err(error) => {
            sending.fail(Problem::Ffmpeg, error.to_string());
            return;
        }
    };
    let mut publisher = match Publisher::connect(
        &sending.endpoint,
        &sending.key,
        Arc::clone(&sending.tls),
        sending.allowed,
    )
    .await
    {
        Ok(publisher) => publisher,
        Err(error) => {
            let (problem, words) = explain(&error);
            sending.fail(problem, words);
            return;
        }
    };
    let since_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        });
    sending.live(since_ms, 0);
    let mut reader = flv::Reader::default();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut shown = Instant::now();
    loop {
        let count = match stdout.read(&mut buffer).await {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) => {
                sending.fail(Problem::Ffmpeg, error.to_string());
                return;
            }
        };
        let tags = match reader.push(&buffer[..count]) {
            Ok(tags) => tags,
            Err(error) => {
                sending.fail(Problem::Ffmpeg, error.to_string());
                return;
            }
        };
        for tag in &tags {
            if let Err(error) = publisher.send(tag).await {
                let (problem, words) = explain(&error);
                sending.fail(problem, words);
                return;
            }
        }
        if shown.elapsed() >= Duration::from_secs(1) {
            shown = Instant::now();
            sending.live(since_ms, publisher.kbps());
        }
    }
    // FFmpeg ended: by the end of the broadcast, or by an error it wrote down.
    publisher.finish().await;
    let status = sending
        .child
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .try_wait();
    let failed_by_itself = matches!(status, Ok(Some(status)) if !status.success());
    if failed_by_itself && !sending.failed.load(Ordering::Relaxed) {
        let words = log_tail(&sending.log);
        sending.fail(Problem::Ffmpeg, words);
    }
}

/// Words with every appearance of the stream key, and of its part before `?`, replaced by dots.
fn without_key(words: &str, key: &str) -> String {
    let core = key.split('?').next().unwrap_or(key);
    let mut out = words.to_owned();
    for secret in [key, core] {
        // A short or empty key would blank out ordinary words.
        if secret.len() >= 8 {
            out = out.replace(secret, "•••");
        }
    }
    out
}

/// The last lines FFmpeg wrote, which usually say what went wrong.
pub(crate) fn log_tail(path: &Path) -> String {
    let text = read_log(path);
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let tail = lines[lines.len().saturating_sub(3)..].join(" ");
    if tail.is_empty() {
        "FFmpeg stopped without an explanation".into()
    } else {
        tail.chars().take(400).collect()
    }
}

/// The most of an FFmpeg log that is read: its start, where FFmpeg says what it could not open,
/// and its end, where it says why it stopped. A log that grew through a long broadcast is not
/// read whole into memory.
const LOG_READ_BYTES: u64 = 64 * 1024;

/// An FFmpeg log, or its start and end when it is longer than [`LOG_READ_BYTES`].
pub(crate) fn read_log(path: &Path) -> String {
    use std::io::{Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let size = file.metadata().map_or(0, |meta| meta.len());
    let mut bytes = Vec::new();
    if size <= LOG_READ_BYTES {
        let _ = file.read_to_end(&mut bytes);
    } else {
        let half = LOG_READ_BYTES / 2;
        let _ = (&mut file).take(half).read_to_end(&mut bytes);
        bytes.push(b'\n');
        if file.seek(SeekFrom::Start(size - half)).is_ok() {
            let _ = file.take(half).read_to_end(&mut bytes);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The problem behind a publishing error, and the words to show with it.
#[must_use]
pub fn explain(error: &RtmpError) -> (Problem, String) {
    let problem = match error {
        RtmpError::BadUrl => Problem::BadUrl,
        RtmpError::Resolve(_) => Problem::NoAddress,
        RtmpError::Forbidden => Problem::PrivateAddress,
        RtmpError::Connect(_) => Problem::NoConnection,
        RtmpError::Tls(_) => Problem::Tls,
        RtmpError::Handshake => Problem::NotRtmp,
        RtmpError::Refused {
            stage: Stage::Publish,
            ..
        } => Problem::KeyRefused,
        RtmpError::Refused { .. } => Problem::Refused,
        RtmpError::Closed(Stage::Publish) => Problem::ClosedAtKey,
        RtmpError::Timeout(_) => Problem::Timeout,
        RtmpError::Closed(_) | RtmpError::Io(_) => Problem::Network,
    };
    let words = match error {
        RtmpError::Refused {
            code, description, ..
        } => format!("{code} {description}").trim().to_owned(),
        other => other.to_string(),
    };
    (problem, words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_log_is_read_by_its_start_and_end() {
        let dir = std::env::temp_dir().join(format!("syrnyk-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ffmpeg.log");
        let mut text = String::from("Unknown encoder 'h264_nvenc'\n");
        while text.len() < 1024 * 1024 {
            text.push_str("Non-monotonic DTS in output stream\n");
        }
        text.push_str("Conversion failed!\n");
        std::fs::write(&path, &text).unwrap();
        let read = read_log(&path);
        assert!(read.len() <= LOG_READ_BYTES as usize + 1);
        assert!(read.starts_with("Unknown encoder"));
        assert!(log_tail(&path).ends_with("Conversion failed!"));
        std::fs::write(&path, "short\n").unwrap();
        assert_eq!(read_log(&path), "short\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    use crate::h264::{AccessUnits, is_keyframe};
    use crate::timeline::{START, epoch};
    use std::time::Duration;
    use str0m::media::Frequency;

    fn frame(time: MediaTime, network_time: Instant) -> SourceFrame {
        SourceFrame {
            seq: 0,
            data: Arc::from(&[0u8][..]),
            time,
            network_time,
            keyframe: false,
            sender: None,
            codec: "h264",
            channels: 2,
        }
    }

    #[test]
    fn without_reports_the_least_delayed_frames_tie_the_clocks() {
        let base = epoch() + Duration::from_secs(10);
        let mut video = Clock::default();
        let mut audio = Clock::default();
        // Both made at the same moments; the video's first picture is large and arrives 80 ms
        // late, later ones 5 ms; sound always 5 ms. RTP clocks start at unrelated values.
        for step in 0..30u64 {
            let made = base + Duration::from_millis(step * 33);
            let delay = if step == 0 { 80 } else { 5 };
            video.observe(&frame(
                MediaTime::from_90khz(1_000_000 + step * 2_970),
                made + Duration::from_millis(delay),
            ));
            audio.observe(&frame(
                MediaTime::new(7_000_000 + step * 1_584, Frequency::FORTY_EIGHT_KHZ),
                made + Duration::from_millis(5),
            ));
        }
        let video_start = MediaTime::from_90khz(1_000_000 + 10 * 2_970);
        let audio_same = MediaTime::new(7_000_000 + 10 * 1_584, Frequency::FORTY_EIGHT_KHZ);
        let mut timing = Timing {
            reports: false,
            start_capture: video.capture(video_start, false).unwrap(),
            start_media: seconds(video_start),
            audio: None,
        };
        assert_eq!(timing.video_pts(video_start), START);
        let pts = timing.audio_pts(audio_same, &audio).unwrap();
        assert!(pts.abs_diff(START) <= 9, "{pts}: within 0.1 ms");
        // Later sound follows its own clock, so the timestamps never jump.
        let later = MediaTime::new(7_000_000 + 10 * 1_584 + 48_000, Frequency::FORTY_EIGHT_KHZ);
        assert_eq!(timing.audio_pts(later, &audio).unwrap(), pts + 90_000);
    }

    #[test]
    fn sender_reports_place_both_streams_on_the_senders_clock() {
        let wall = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let mut video = Clock::default();
        let mut audio = Clock::default();
        let now = Instant::now();
        let mut picture = frame(MediaTime::from_90khz(500_000), now);
        picture.sender = Some((wall, MediaTime::from_90khz(410_000)));
        video.observe(&picture);
        // The report says sound time 2 000 000 was made at the same wall moment, and it wraps
        // around 32 bits in between.
        let mut sound = frame(
            MediaTime::new(u64::from(u32::MAX) - 1_000, Frequency::FORTY_EIGHT_KHZ),
            now,
        );
        sound.sender = Some((
            wall,
            MediaTime::new(u64::from(u32::MAX) - 49_000, Frequency::FORTY_EIGHT_KHZ),
        ));
        audio.observe(&sound);
        // Video 500 000 is 1 s after its report; sound «MAX − 1000» is 1 s after its report.
        let mut timing = Timing {
            reports: true,
            start_capture: video.capture(MediaTime::from_90khz(500_000), true).unwrap(),
            start_media: seconds(MediaTime::from_90khz(500_000)),
            audio: None,
        };
        let pts = timing.audio_pts(sound.time, &audio).unwrap();
        assert_eq!(pts, START);
        // Sound from long before the first picture is left out.
        let mut early = Timing {
            audio: None,
            ..timing
        };
        let old = MediaTime::new(
            u64::from(u32::MAX) - 1_000 - 96_000,
            Frequency::FORTY_EIGHT_KHZ,
        );
        assert_eq!(early.audio_pts(old, &audio), None);
    }

    #[test]
    fn a_jump_of_the_broadcasters_clock_is_noticed() {
        assert!(!clock_jumped(10.0, 10.033));
        assert!(
            !clock_jumped(10.0, 9.5),
            "pictures may come a little out of order"
        );
        assert!(!clock_jumped(10.0, 14.0), "a short stall is the same clock");
        assert!(
            clock_jumped(10.0, 2.0),
            "a new OBS session starts near zero"
        );
        assert!(clock_jumped(10.0, 40_000.0), "or anywhere else");
    }

    #[test]
    fn errors_get_the_problem_the_panel_explains() {
        let refused = RtmpError::Refused {
            stage: Stage::Publish,
            code: "NetStream.Publish.BadName".into(),
            description: "bad key".into(),
        };
        assert_eq!(
            explain(&refused),
            (
                Problem::KeyRefused,
                "NetStream.Publish.BadName bad key".into()
            )
        );
        assert_eq!(
            explain(&RtmpError::Closed(Stage::Publish)).0,
            Problem::ClosedAtKey
        );
        assert_eq!(
            explain(&RtmpError::Closed(Stage::Streaming)).0,
            Problem::Network
        );
        assert_eq!(
            explain(&RtmpError::Resolve("x".into())).0,
            Problem::NoAddress
        );
        assert_eq!(explain(&RtmpError::Handshake).0, Problem::NotRtmp);
    }

    #[test]
    fn a_refusal_that_repeats_the_key_loses_it() {
        let key = "live_123456789_AbCdEfGhIj?bandwidthtest=true";
        let words = "NetStream.Publish.BadName live_123456789_AbCdEfGhIj is not allowed";
        assert_eq!(
            without_key(words, key),
            "NetStream.Publish.BadName ••• is not allowed"
        );
        assert_eq!(without_key("no key here", "short"), "no key here");
    }

    #[test]
    fn the_key_never_shows_in_logs_or_arguments() {
        let target = Target {
            url: "rtmps://a.rtmps.youtube.com/live2".into(),
            key: "abcd-efgh-ijkl".into(),
            quality: QualityChoice::High,
            audio_kbps: 160,
            allowed: |_| true,
        };
        assert!(!format!("{target:?}").contains("abcd"));
        assert!(!ffmpeg_args(160).iter().any(|arg| arg.contains("abcd")));
        assert!(ffmpeg_args(5).contains(&"96k".to_owned()));
    }

    /// The whole path with real FFmpeg on both ends: two seconds of pictures and sound go in
    /// at their own pace, FFmpeg as the platform receives H.264 and AAC that start together,
    /// and the end of the broadcast ends the platform's stream within a second or two.
    /// Skipped without FFmpeg.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_ffmpeg_platform_gets_the_broadcast_in_step_and_its_end() {
        let found = Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .status();
        if !found.is_ok_and(|status| status.success()) {
            return;
        }
        let dir = std::env::temp_dir().join(format!("syrnyk-restream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.h264");
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc2=size=640x360:rate=30:duration=3"])
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "15",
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
        assert_eq!(pictures.len(), 90);

        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let received = dir.join("received.flv");
        let mut platform = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-listen",
                "1",
                "-timeout",
                "20",
            ])
            .arg("-i")
            .arg(format!("rtmp://127.0.0.1:{port}/live/test_key"))
            .args(["-c", "copy", "-f", "flv", "-y"])
            .arg(&received)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;

        let target = Target {
            url: format!("rtmp://127.0.0.1:{port}/live"),
            key: "test_key".into(),
            quality: QualityChoice::High,
            audio_kbps: 128,
            allowed: |_| true,
        };
        let (restreamer, link) = Restreamer::start(
            "ffmpeg",
            target,
            crate::rtmp::system_tls().unwrap(),
            &dir,
            tokio::runtime::Handle::current(),
        )
        .unwrap();
        let started = Instant::now();
        let mut seq = 0;
        let mut audio_sent = 0u64;
        for (index, picture) in pictures.iter().enumerate() {
            let due = started + Duration::from_millis(index as u64 * 1000 / 30);
            tokio::time::sleep_until(due.into()).await;
            // Sound packets of 20 ms up to this picture's time; RTP clocks start apart.
            while audio_sent * 20 <= index as u64 * 1000 / 30 {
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
                        sender: None,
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
                    time: MediaTime::from_90khz(9_000_000 + index as u64 * 3_000),
                    network_time: Instant::now(),
                    keyframe: is_keyframe(picture),
                    sender: None,
                    codec: "h264",
                    channels: 2,
                }))
                .unwrap();
        }
        assert!(
            matches!(
                restreamer.state(),
                RestreamState::Live {
                    width: 640,
                    height: 360,
                    ..
                }
            ),
            "{:?}",
            restreamer.state()
        );
        let ended = Instant::now();
        link.frames.send(RestreamFrame::End).unwrap();
        while platform.try_wait().unwrap().is_none() {
            assert!(
                ended.elapsed() < Duration::from_secs(5),
                "the platform kept waiting"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let took = ended.elapsed();
        assert!(took < Duration::from_secs(3), "the end took {took:?}");
        let probe = Command::new("ffprobe")
            .args(["-v", "error", "-count_frames", "-show_entries"])
            .args([
                "stream=codec_name,nb_read_frames,start_time,width",
                "-of",
                "json",
            ])
            .arg(&received)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(probe.status.success());
        let report: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
        let streams = report["streams"].as_array().unwrap();
        let video = streams.iter().find(|s| s["codec_name"] == "h264").unwrap();
        let audio = streams.iter().find(|s| s["codec_name"] == "aac").unwrap();
        assert_eq!(video["width"], 640);
        let pictures_received: u32 = video["nb_read_frames"].as_str().unwrap().parse().unwrap();
        // Forwarding starts at the first keyframe after the clocks are tied (under a second).
        assert!(
            (55..=90).contains(&pictures_received),
            "{pictures_received} pictures"
        );
        let start = |stream: &serde_json::Value| -> f64 {
            stream["start_time"].as_str().unwrap().parse().unwrap()
        };
        let gap = (start(video) - start(audio)).abs();
        assert!(gap < 0.1, "sound and pictures start {gap} s apart");
        drop(restreamer);
    }

    /// A connection that broke is made again within seconds, while the platform still waits for the
    /// broadcast. Skipped without FFmpeg.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_ffmpeg_broadcast_is_back_soon_after_a_broken_connection() {
        let found = Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .status();
        if !found.is_ok_and(|status| status.success()) {
            return;
        }
        let dir = std::env::temp_dir().join(format!("syrnyk-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.h264");
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc2=size=320x240:rate=30:duration=1"])
            .args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "30"])
            .args(["-bf", "0", "-bsf:v", "h264_metadata=aud=insert"])
            .args(["-f", "h264"])
            .arg(&source)
            .status()
            .unwrap();
        assert!(made.success());
        let mut splitter = AccessUnits::default();
        let mut pictures = splitter.push(&std::fs::read(&source).unwrap());
        pictures.extend(splitter.push(&[0, 0, 0, 1, 0x09, 0xf0]));
        // The platform: the first broadcaster is cut off after some pictures, the second is refused, as
        // if the first were still there, and the next ones stay.
        let platform = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = platform.local_addr().unwrap().port();
        let (told, mut events) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            for visit in 0..10 {
                let (socket, _) = platform.accept().await.unwrap();
                let accepted = crate::rtmp::ingest::accept(socket, |_| visit != 1).await;
                let Ok(mut session) = accepted else {
                    continue;
                };
                let mut got = 0;
                while let Ok(Some(_)) = session.next().await {
                    got += 1;
                    if got == 40 {
                        told.send(Instant::now()).unwrap();
                        if visit == 0 {
                            break;
                        }
                    }
                }
            }
        });
        let target = Target {
            url: format!("rtmp://127.0.0.1:{port}/live"),
            key: "broken_key".into(),
            quality: QualityChoice::High,
            audio_kbps: 128,
            allowed: |_| true,
        };
        let (restreamer, link) = Restreamer::start(
            "ffmpeg",
            target,
            crate::rtmp::system_tls().unwrap(),
            &dir,
            tokio::runtime::Handle::current(),
        )
        .unwrap();
        let started = Instant::now();
        let feeder = tokio::spawn(async move {
            let mut seq = 0;
            // Sound every 20 ms and thirty pictures a second.
            for step in 0..u64::MAX {
                tokio::time::sleep_until((started + Duration::from_millis(step * 20)).into()).await;
                seq += 1;
                let sound = SourceFrame {
                    seq,
                    data: Arc::from(&[0xfc, 0xff, 0xfe][..]),
                    time: MediaTime::new(500 + step * 960, Frequency::FORTY_EIGHT_KHZ),
                    network_time: Instant::now(),
                    keyframe: false,
                    sender: None,
                    codec: "opus",
                    channels: 2,
                };
                if link.frames.send(RestreamFrame::Audio(sound)).is_err() {
                    return;
                }
                for index in (step * 3).div_ceil(5)..((step + 1) * 3).div_ceil(5) {
                    seq += 1;
                    let picture = &pictures[usize::try_from(index).unwrap() % pictures.len()];
                    let frame = SourceFrame {
                        seq,
                        data: Arc::from(picture.as_slice()),
                        time: MediaTime::from_90khz(index * 3_000),
                        network_time: Instant::now(),
                        keyframe: is_keyframe(picture),
                        sender: None,
                        codec: "h264",
                        channels: 2,
                    };
                    let _ = link.frames.send(RestreamFrame::Video(frame));
                }
            }
        });
        let on_air = tokio::time::timeout(Duration::from_secs(20), events.recv());
        let cut = on_air.await.expect("the broadcast begins").unwrap();
        let again = tokio::time::timeout(Duration::from_secs(20), events.recv());
        let back = again.await.expect("the broadcast comes back").unwrap();
        feeder.abort();
        drop(restreamer);
        let _ = std::fs::remove_dir_all(&dir);
        let away = back - cut;
        assert!(away < Duration::from_secs(8), "it was away for {away:?}");
    }

    /// Pictures that stop while the sound goes on end the platform's stream instead of leaving a
    /// frozen picture there. Skipped without FFmpeg.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_ffmpeg_platform_is_not_left_with_a_frozen_picture() {
        let found = Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .status();
        if !found.is_ok_and(|status| status.success()) {
            return;
        }
        let dir = std::env::temp_dir().join(format!("syrnyk-frozen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.h264");
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc2=size=320x240:rate=30:duration=2"])
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "15",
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
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut platform = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-listen",
                "1",
                "-timeout",
                "30",
            ])
            .arg("-i")
            .arg(format!("rtmp://127.0.0.1:{port}/live/frozen_key"))
            .args(["-c", "copy", "-f", "null", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        let target = Target {
            url: format!("rtmp://127.0.0.1:{port}/live"),
            key: "frozen_key".into(),
            quality: QualityChoice::High,
            audio_kbps: 128,
            allowed: |_| true,
        };
        let (restreamer, link) = Restreamer::start(
            "ffmpeg",
            target,
            crate::rtmp::system_tls().unwrap(),
            &dir,
            tokio::runtime::Handle::current(),
        )
        .unwrap();
        let started = Instant::now();
        let mut seq = 0;
        let sound = |seq: u64, count: u64| {
            RestreamFrame::Audio(SourceFrame {
                seq,
                data: Arc::from(&[0xfc, 0xff, 0xfe][..]),
                time: MediaTime::new(500 + count * 960, Frequency::FORTY_EIGHT_KHZ),
                network_time: Instant::now(),
                keyframe: false,
                sender: None,
                codec: "opus",
                channels: 2,
            })
        };
        // Two seconds of pictures and sound, then eight of sound alone.
        for step in 0..500u64 {
            tokio::time::sleep_until((started + Duration::from_millis(step * 20)).into()).await;
            seq += 1;
            link.frames.send(sound(seq, step)).unwrap();
            let index = (step * 20 * 30 / 1000) as usize;
            if step % 2 == 0 && index < pictures.len() && step * 20 < 2_000 {
                seq += 1;
                let picture = &pictures[index];
                link.frames
                    .send(RestreamFrame::Video(SourceFrame {
                        seq,
                        data: Arc::from(picture.as_slice()),
                        time: MediaTime::from_90khz(index as u64 * 3_000),
                        network_time: Instant::now(),
                        keyframe: is_keyframe(picture),
                        sender: None,
                        codec: "h264",
                        channels: 2,
                    }))
                    .unwrap();
            }
            if platform.try_wait().unwrap().is_some() {
                break;
            }
        }
        let ended_by_itself = platform.try_wait().unwrap().is_some();
        // The platform hears the end before the forwarder has finished closing and says why.
        let waited = Instant::now();
        while !matches!(restreamer.state(), RestreamState::Failed { .. })
            && waited.elapsed() < Duration::from_secs(3)
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let state = restreamer.state();
        let _ = platform.kill();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            ended_by_itself,
            "the platform still waits on a frozen picture"
        );
        assert!(
            matches!(
                state,
                RestreamState::Failed {
                    problem: Problem::NoVideo,
                    ..
                }
            ),
            "{state:?}"
        );
    }
}
