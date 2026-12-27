//! The clip buffer (requirements В-119, В-122): the last minutes of the broadcast in the server's
//! memory, at the broadcast's own quality, as pieces of fragmented MP4 that a browser's media
//! source plays and a clip is cut from without re-encoding. FFmpeg only repacks the pictures and
//! sound OBS sent (`-c copy`): no encoding, no graphics card. A piece runs from one keyframe to
//! the next. Nothing is written to the disk.
//!
//! The buffer works with recordings switched off as well; when they are on, its timeline is
//! placed on the recording's by the first picture's media time ([`BufferView::start_media`]).

use crate::clip::ClipError;
use crate::h264::picture_size;
use crate::live_window::{Track, first_decode_time, read_tracks};
use crate::mpegts::TsWriter;
use crate::relay::QualityChoice;
use crate::restream::{RestreamFrame, RestreamLink, SourceFrame};
use crate::timeline::{Clock, Timing, clock_jumped, seconds};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Lengths the owner may choose, in seconds: the panel offers a minute and a half to five
/// minutes; tests use shorter ones.
pub const BUFFER_SECONDS: RangeInclusive<u32> = 30..=300;
/// The length a new site keeps.
pub const DEFAULT_SECONDS: u32 = 90;
/// Memory kept at most for each second of buffer: 3 MB, a broadcast of 24 Mbit/s. A stronger
/// broadcast keeps fewer seconds rather than more memory.
const BYTES_PER_SECOND: usize = 3_000_000;
/// A box this long in FFmpeg's output is broken: reading stops rather than take the memory.
const MAX_BOX: u64 = 256 * 1024 * 1024;
/// Frames waiting for FFmpeg; more means it cannot keep up, and the frames are dropped.
const QUEUE: usize = 550;
/// No frame for this long: the broadcast ended without saying so.
const SOURCE_GONE: Duration = Duration::from_secs(3);
/// Without sender reports, the clocks are tied after this long of the broadcast.
const WARM_UP: Duration = Duration::from_millis(800);
/// How long FFmpeg may take to end after its input ended.
const FINISH_TIMEOUT: Duration = Duration::from_secs(5);
const LOG: &str = "clip-buffer.log";

/// One piece of the buffer: the pictures from one keyframe to the next, with their sound.
#[derive(Debug, Clone)]
pub struct Piece {
    /// Counts the pieces of a broadcast from 0; the browser asks for a piece by it.
    pub seq: u64,
    /// Where it begins, in seconds since the buffer's first picture.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
    /// `moof` and `mdat` as FFmpeg wrote them.
    pub data: Arc<[u8]>,
}

/// What the buffer holds now, without the bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct BufferView {
    /// When the buffer of this broadcast began, Unix milliseconds; a new number is a new broadcast.
    pub started_ms: u64,
    /// The media time of the buffer's first picture, in seconds. The recording keeps its own, so
    /// the distance between the two timelines is known to the frame.
    pub start_media: f64,
    /// Picture height, once known.
    pub height: u32,
    /// The type a media source is asked for, codecs included.
    pub mime: String,
    /// The pieces' own media time of the buffer's first picture, in seconds: a browser that plays
    /// the pieces sees this time at the buffer's start.
    pub media_start: f64,
    /// Sequence number, start and end of every piece held.
    pub pieces: Vec<(u64, f64, f64)>,
    /// Bytes held.
    pub bytes: usize,
}

/// The buffer's contents, shared by the worker, the reader of FFmpeg's output and the server.
#[derive(Default)]
struct Ring {
    seconds: u32,
    started_ms: u64,
    start_media: f64,
    height: u32,
    init: Option<Arc<[u8]>>,
    /// The picture track: id and clock.
    video: Option<(u32, u32)>,
    mime: String,
    first_decode: Option<u64>,
    pieces: VecDeque<Piece>,
    /// The newest piece: complete, but its end is known when the next one begins.
    pending: Option<Piece>,
    next_seq: u64,
    bytes: usize,
    /// Why the buffer holds nothing: FFmpeg missing or failed, a codec it cannot take.
    problem: Option<String>,
}

impl Ring {
    fn new(seconds: u32) -> Self {
        Self {
            seconds,
            ..Self::default()
        }
    }

    /// A new broadcast: what the last one left is dropped.
    fn reset(&mut self, started_ms: u64, start_media: f64) {
        *self = Self {
            seconds: self.seconds,
            started_ms,
            start_media,
            ..Self::default()
        };
    }

    fn take_init(&mut self, init: Vec<u8>) {
        let Some(tracks) = read_tracks(&init) else {
            return;
        };
        let Some(video) = tracks.iter().find(|track| track.handler == *b"vide") else {
            return;
        };
        self.video = Some((video.id, video.timescale));
        let codecs: Vec<&str> = tracks
            .iter()
            .map(|track: &Track| track.codec.as_str())
            .collect();
        self.mime = format!("video/mp4; codecs=\"{}\"", codecs.join(","));
        self.init = Some(init.into());
    }

    fn take_piece(&mut self, data: Vec<u8>) {
        let Some((track, timescale)) = self.video else {
            return;
        };
        let Some(decode) = first_decode_time(&data, track) else {
            return;
        };
        let first = *self.first_decode.get_or_insert(decode);
        #[expect(
            clippy::cast_precision_loss,
            reason = "media times stay far below 2^52 ticks"
        )]
        let start = decode.saturating_sub(first) as f64 / f64::from(timescale);
        if let Some(mut done) = self.pending.take() {
            done.end = start.max(done.start);
            self.push(done);
        }
        self.pending = Some(Piece {
            seq: self.next_seq,
            start,
            end: start,
            data: data.into(),
        });
        self.next_seq += 1;
    }

    /// FFmpeg ended: the newest piece gets the length of the one before it.
    fn finish(&mut self) {
        let Some(mut last) = self.pending.take() else {
            return;
        };
        let Some(before) = self.pieces.back() else {
            return;
        };
        last.end = last.start + (before.end - before.start);
        self.push(last);
    }

    fn push(&mut self, piece: Piece) {
        self.bytes += piece.data.len();
        self.pieces.push_back(piece);
        let newest = self.pieces.back().map_or(0.0, |piece| piece.end);
        let limit = usize::try_from(self.seconds)
            .unwrap_or(usize::MAX)
            .saturating_mul(BYTES_PER_SECOND);
        // The oldest piece goes while the rest still cover the length, or the memory is used up.
        while self.pieces.len() > 1
            && (newest - self.pieces[1].start >= f64::from(self.seconds) || self.bytes > limit)
        {
            if let Some(old) = self.pieces.pop_front() {
                self.bytes -= old.data.len();
            }
        }
    }

    fn view(&self) -> Option<BufferView> {
        let (_, timescale) = self.video?;
        if self.init.is_none() || self.pieces.is_empty() {
            return None;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "media times stay far below 2^52 ticks"
        )]
        let media_start = self.first_decode? as f64 / f64::from(timescale);
        Some(BufferView {
            started_ms: self.started_ms,
            start_media: self.start_media,
            height: self.height,
            mime: self.mime.clone(),
            media_start,
            pieces: self
                .pieces
                .iter()
                .map(|piece| (piece.seq, piece.start, piece.end))
                .collect(),
            bytes: self.bytes,
        })
    }

    /// The init piece and the pieces holding `start`..`end` (buffer seconds), with the distance
    /// from the first piece's start to `start`.
    fn clip(&self, start: f64, end: f64) -> Result<BufferedClip, ClipError> {
        let init = self.init.clone().ok_or(ClipError::Outside)?;
        let used: Vec<&Piece> = self
            .pieces
            .iter()
            .filter(|piece| piece.end > start && piece.start < end)
            .collect();
        let (Some(first), Some(last)) = (used.first(), used.last()) else {
            return Err(ClipError::Outside);
        };
        if first.start > start + 0.05 || last.end < end - 0.05 {
            return Err(ClipError::Outside);
        }
        let offset = start - first.start;
        let chunks = std::iter::once(init)
            .chain(used.iter().map(|piece| Arc::clone(&piece.data)))
            .collect();
        Ok(BufferedClip { chunks, offset })
    }
}

/// The bytes of a clip taken from the buffer.
#[derive(Debug)]
pub struct BufferedClip {
    /// The init piece and the pieces holding the clip: together one fragmented MP4.
    pub chunks: Vec<Arc<[u8]>>,
    /// Seconds from the first piece's start to the clip's start.
    pub offset: f64,
}

/// The newest keyframe of the broadcast, as a fragmented MP4 that begins with it.
#[derive(Debug)]
pub struct KeyPicture {
    /// The init piece and the piece the keyframe opens.
    pub chunks: [Arc<[u8]>; 2],
    /// When the broadcast's buffer began, which tells one broadcast from another.
    pub broadcast: u64,
}

/// The last minutes of the broadcast in memory.
pub struct ClipBuffer {
    stop: Arc<AtomicBool>,
    ring: Arc<Mutex<Ring>>,
}

impl ClipBuffer {
    /// Starts the buffer's thread, keeping `seconds` of every broadcast; FFmpeg's log goes into
    /// `log_dir`.
    ///
    /// # Errors
    /// Fails when the folder cannot be made or the thread cannot be started.
    pub fn start(
        ffmpeg: &str,
        seconds: u32,
        log_dir: &Path,
    ) -> std::io::Result<(Self, RestreamLink)> {
        std::fs::create_dir_all(log_dir)?;
        let (frames_tx, frames) = mpsc::sync_channel(QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        let ring = Arc::new(Mutex::new(Ring::new(seconds)));
        let worker = Worker {
            ffmpeg: ffmpeg.to_owned(),
            log: log_dir.join(LOG),
            frames,
            ring: Arc::clone(&ring),
            stop: Arc::clone(&stop),
            video: Clock::default(),
            audio: Clock::default(),
            job: None,
            hold: false,
            last_seq: None,
            need_keyframe: true,
            dropped: false,
            last_frame: None,
        };
        thread::Builder::new()
            .name("clip-buffer".into())
            .spawn(move || worker.run())?;
        Ok((
            Self { stop, ring },
            RestreamLink {
                frames: frames_tx,
                quality: QualityChoice::High,
                locked: None,
                seq: 0,
            },
        ))
    }

    fn ring(&self) -> std::sync::MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the buffer holds now; `None` before its first complete piece.
    #[must_use]
    pub fn view(&self) -> Option<BufferView> {
        self.ring().view()
    }

    /// Why the buffer holds nothing, in FFmpeg's or the codec's own words.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        self.ring().problem.clone()
    }

    /// The newest keyframe; `None` before the first complete piece.
    #[must_use]
    pub fn newest_picture(&self) -> Option<KeyPicture> {
        let ring = self.ring();
        let piece = ring.pieces.back()?;
        Some(KeyPicture {
            chunks: [ring.init.clone()?, Arc::clone(&piece.data)],
            broadcast: ring.started_ms,
        })
    }

    /// The init piece a media source takes first.
    #[must_use]
    pub fn init(&self) -> Option<Arc<[u8]>> {
        self.ring().init.clone()
    }

    /// A piece by its sequence number, while the buffer holds it.
    #[must_use]
    pub fn piece(&self, seq: u64) -> Option<Arc<[u8]>> {
        self.ring()
            .pieces
            .iter()
            .find(|piece| piece.seq == seq)
            .map(|piece| Arc::clone(&piece.data))
    }

    /// The bytes of a clip from `start` to `end` (seconds on the buffer's timeline): the init
    /// piece and the pieces that hold the moments, which together are one fragmented MP4, and how
    /// far into it `start` is. The pieces are shared, not copied, so the buffer may move on.
    ///
    /// # Errors
    /// [`ClipError::Outside`] when the buffer does not hold the whole clip.
    pub fn clip(&self, start: f64, end: f64) -> Result<BufferedClip, ClipError> {
        self.ring().clip(start, end)
    }
}

impl Drop for ClipBuffer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Job {
    stdin: Option<ChildStdin>,
    child: Child,
    reader: Option<thread::JoinHandle<()>>,
    writer: TsWriter,
    timing: Timing,
    last_elapsed: f64,
    buffer: Vec<u8>,
}

struct Worker {
    ffmpeg: String,
    log: PathBuf,
    frames: Receiver<RestreamFrame>,
    ring: Arc<Mutex<Ring>>,
    stop: Arc<AtomicBool>,
    video: Clock,
    audio: Clock,
    job: Option<Job>,
    /// A failure waits for the next broadcast rather than start FFmpeg again for every frame.
    hold: bool,
    last_seq: Option<u64>,
    need_keyframe: bool,
    /// Frames were dropped here since the last picture written: a jump forward in media time is
    /// then the dropped frames, not a new clock of the broadcaster.
    dropped: bool,
    last_frame: Option<Instant>,
}

impl Worker {
    fn run(mut self) {
        while !self.stop.load(Ordering::Relaxed) {
            // Between broadcasts the thread only waits to be stopped, so it wakes rarely (В-689).
            let wait = if self.last_frame.is_some() {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(2)
            };
            match self.frames.recv_timeout(wait) {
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
        }
        self.finish_job();
    }

    fn ring(&self) -> std::sync::MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn broadcast_ended(&mut self) {
        self.finish_job();
        // Clips are made during the broadcast (requirement В-123); the next one starts empty.
        self.ring().reset(0, 0.0);
        self.video = Clock::default();
        self.audio = Clock::default();
        self.last_frame = None;
        self.last_seq = None;
        self.need_keyframe = true;
        self.dropped = false;
        self.hold = false;
    }

    fn fail(&mut self, words: String) {
        self.finish_job();
        self.hold = true;
        self.ring().problem = Some(words);
    }

    fn count(&mut self, frame: &SourceFrame) {
        if self.last_seq.is_some_and(|last| frame.seq != last + 1) {
            // Frames were dropped: FFmpeg could not keep up. Pictures wait for a keyframe.
            self.need_keyframe = true;
            self.dropped = true;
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
            self.fail(frame.codec.to_owned());
            return;
        }
        let dropped = self.dropped;
        let jumped = self.job.as_ref().is_some_and(|job| {
            let elapsed = job.timing.elapsed(frame.time);
            clock_jumped(job.last_elapsed, elapsed) && !(dropped && elapsed > job.last_elapsed)
        });
        if jumped {
            // A new session of OBS without a pause: a new buffer.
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
        if frame.keyframe
            && let Some((_, height)) = picture_size(&frame.data)
        {
            self.ring().height = height;
        }
        let Some(job) = self.job.as_mut() else { return };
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

    /// Writes the job's bytes to FFmpeg; a failed write means FFmpeg is gone.
    fn feed(&mut self) {
        let Some(job) = self.job.as_mut() else { return };
        let Some(stdin) = job.stdin.as_mut() else {
            return;
        };
        if stdin.write_all(&job.buffer).is_err() {
            job.stdin = None;
            let words = crate::restream::log_tail(&self.log);
            self.fail(words);
        }
    }

    /// Starts FFmpeg at this picture when it is a keyframe and the clocks are known.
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
        let timing = Timing {
            reports,
            start_capture,
            start_media: seconds(frame.time),
            audio: None,
        };
        self.ring().reset(unix_ms(), timing.start_media);
        match self.launch(timing, frame.channels) {
            Ok(job) => {
                self.job = Some(job);
                true
            }
            Err(words) => {
                self.fail(words);
                false
            }
        }
    }

    fn launch(&self, timing: Timing, channels: u8) -> Result<Job, String> {
        let log = std::fs::File::create(&self.log).map_err(|error| error.to_string())?;
        let mut child = Command::new(&self.ffmpeg)
            .args(ffmpeg_args())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|error| format!("{}: {error}", self.ffmpeg))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or("FFmpeg gave no output")?;
        let ring = Arc::clone(&self.ring);
        let reader = thread::Builder::new()
            .name("clip-buffer-read".into())
            .spawn(move || read_output(stdout, &ring))
            .map_err(|error| error.to_string())?;
        Ok(Job {
            stdin,
            child,
            reader: Some(reader),
            writer: TsWriter::new(channels),
            timing,
            last_elapsed: 0.0,
            buffer: Vec::new(),
        })
    }

    fn finish_job(&mut self) {
        let Some(mut job) = self.job.take() else {
            return;
        };
        drop(job.stdin.take());
        let started = Instant::now();
        while matches!(job.child.try_wait(), Ok(None)) && started.elapsed() < FINISH_TIMEOUT {
            thread::sleep(Duration::from_millis(20));
        }
        let _ = job.child.kill();
        let _ = job.child.wait();
        if let Some(reader) = job.reader.take() {
            let _ = reader.join();
        }
    }
}

/// FFmpeg repacks the MPEG-TS it reads into fragmented MP4 on its output, a fragment at every
/// keyframe, without encoding anything.
#[must_use]
pub fn ffmpeg_args() -> Vec<String> {
    [
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        // The MPEG-TS is this program's own and its times are true (see `record`): FFmpeg must
        // not «correct» a gap of frames the buffer could not take.
        "-dts_delta_threshold",
        "86400",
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
        "-c",
        "copy",
        "-f",
        "mp4",
        "-movflags",
        "+frag_keyframe+empty_moov+default_base_moof",
        "-flush_packets",
        "1",
        "pipe:1",
    ]
    .iter()
    .map(|arg| (*arg).to_owned())
    .collect()
}

/// Reads FFmpeg's fragmented MP4 box by box: `ftyp` and `moov` make the init piece, each `moof`
/// with its `mdat` a piece of the buffer.
fn read_output(output: ChildStdout, ring: &Mutex<Ring>) {
    read_boxes(output, ring);
    ring.lock().unwrap_or_else(PoisonError::into_inner).finish();
}

fn read_boxes(mut output: impl Read, ring: &Mutex<Ring>) {
    let mut init = Vec::new();
    let mut piece = Vec::new();
    loop {
        let mut header = [0_u8; 8];
        if output.read_exact(&mut header).is_err() {
            return;
        }
        let kind: [u8; 4] = [header[4], header[5], header[6], header[7]];
        let mut whole = header.to_vec();
        let size = match u32::from_be_bytes([header[0], header[1], header[2], header[3]]) {
            1 => {
                let mut large = [0_u8; 8];
                if output.read_exact(&mut large).is_err() {
                    return;
                }
                whole.extend_from_slice(&large);
                u64::from_be_bytes(large)
            }
            // A box to the end of the stream is not something this output has.
            0 => return,
            size => u64::from(size),
        };
        let header_len = whole.len() as u64;
        if size < header_len || size > MAX_BOX {
            return;
        }
        let body = size - header_len;
        if output.by_ref().take(body).read_to_end(&mut whole).is_err() || whole.len() as u64 != size
        {
            return;
        }
        let lock = || ring.lock().unwrap_or_else(PoisonError::into_inner);
        match &kind {
            b"ftyp" => init = whole,
            b"moov" => {
                init.extend_from_slice(&whole);
                lock().take_init(std::mem::take(&mut init));
            }
            b"moof" => piece = whole,
            b"mdat" if !piece.is_empty() => {
                piece.extend_from_slice(&whole);
                lock().take_piece(std::mem::take(&mut piece));
            }
            _ => {}
        }
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| {
            u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fragmented MP4 as the buffer's FFmpeg writes it, from a test picture with a keyframe every
    /// second and sound; `None` without FFmpeg.
    fn fragmented(seconds: u32) -> Option<Vec<u8>> {
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("testsrc2=size=320x240:rate=30:duration={seconds}"))
            .args(["-f", "lavfi", "-i"])
            .arg(format!("sine=frequency=440:duration={seconds}"))
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "30",
                "-c:a",
                "libopus",
                "-f",
                "mp4",
                "-movflags",
                "+frag_keyframe+empty_moov+default_base_moof",
                "pipe:1",
            ])
            .output()
            .ok()?;
        output.status.success().then_some(output.stdout)
    }

    fn filled(seconds: u32, keep: u32) -> Option<Ring> {
        let bytes = fragmented(seconds)?;
        let ring = Mutex::new(Ring::new(keep));
        read_output_from(&bytes, &ring);
        Some(ring.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    fn read_output_from(bytes: &[u8], ring: &Mutex<Ring>) {
        read_boxes(bytes, ring);
        ring.lock().unwrap_or_else(PoisonError::into_inner).finish();
    }

    #[test]
    fn pieces_follow_the_keyframes_and_old_ones_go() {
        let Some(ring) = filled(40, 30) else {
            eprintln!("FFmpeg with libx264 and libopus is missing; the buffer was not checked");
            return;
        };
        let view = ring.view().expect("the buffer holds pieces");
        assert!(
            view.mime.contains("avc1.") && view.mime.ends_with(",opus\""),
            "{}",
            view.mime
        );
        // A keyframe every second: pieces of a second, the oldest gone after 30 s.
        let (_, first, _) = view.pieces[0];
        let (last_seq, _, last_end) = *view.pieces.last().expect("pieces");
        assert!((last_end - 40.0).abs() < 0.1, "the end: {last_end}");
        assert!(
            (last_end - first - 30.0).abs() <= 1.01,
            "kept {first}..{last_end}"
        );
        assert_eq!(last_seq, 39);
        for pair in view.pieces.windows(2) {
            assert!(
                (pair[0].2 - pair[1].1).abs() < 1e-9,
                "pieces join: {pair:?}"
            );
            assert!(
                (pair[0].2 - pair[0].1 - 1.0).abs() < 0.05,
                "a second each: {pair:?}"
            );
        }
        assert_eq!(
            view.bytes,
            ring.pieces
                .iter()
                .map(|piece| piece.data.len())
                .sum::<usize>()
        );
    }

    #[test]
    fn a_clip_takes_the_pieces_that_hold_it_and_only_from_the_buffer() {
        let Some(ring) = filled(12, 30) else {
            return;
        };
        let BufferedClip { chunks, offset } = ring.clip(3.5, 6.0).expect("the buffer holds it");
        // The init piece, then the pieces of seconds 3, 4 and 5.
        assert_eq!(chunks.len(), 4);
        assert!((offset - 0.5).abs() < 0.05, "{offset}");
        assert_eq!(ring.clip(10.0, 14.0).unwrap_err(), ClipError::Outside);
        // The joined bytes are one fragmented MP4: FFmpeg cuts the clip from it as the server does.
        let dir = std::env::temp_dir().join(format!("syrnyk-buffer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let input = crate::clip::from_chunks(&chunks, offset, 2.5, &dir).expect("the input");
        let output = dir.join("clip.mp4");
        let made = Command::new("ffmpeg")
            .args(crate::clip::ffmpeg_args(&input, None, &output))
            .status()
            .expect("ffmpeg");
        assert!(made.success());
        let probe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
            ])
            .arg(&output)
            .output()
            .expect("ffprobe");
        let duration: f64 = String::from_utf8_lossy(&probe.stdout)
            .trim()
            .parse()
            .expect("a duration");
        // Copied pictures start at the keyframe before the moment: up to a second more.
        assert!((2.4..3.1).contains(&duration), "{duration}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_broadcast_drops_the_old_pieces_and_broken_output_stops_reading() {
        let ring = Mutex::new(Ring::new(30));
        // A box that claims more than it has, then one too long to take.
        read_boxes(&[0, 0, 0, 20, b'm', b'o', b'o', b'f', 1, 2][..], &ring);
        read_boxes(&[0xff, 0xff, 0xff, 0xff, b'm', b'd', b'a', b't'][..], &ring);
        assert!(ring.lock().expect("lock").view().is_none());
        let Some(mut filled) = filled(4, 30) else {
            return;
        };
        assert!(filled.view().is_some());
        filled.reset(1, 2.0);
        assert!(filled.view().is_none() && filled.init.is_none() && filled.bytes == 0);
        assert_eq!((filled.seconds, filled.started_ms), (30, 1));
    }
}
