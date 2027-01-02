//! Server-made quality layers (requirement В-482).
//!
//! In the default mode the computer with OBS encodes every quality and the server only passes
//! packets on. In this mode OBS sends one quality and the server makes lighter ones with FFmpeg:
//! the frames go into FFmpeg through a named pipe, each lighter layer comes back through a pipe of
//! its own and joins the relay as one more simulcast layer. Every made picture keeps the timestamp
//! of the picture it came from, so sound stays in step.
//!
//! FFmpeg may run in the encoder helper (it alone can reach the graphics card), so both sides meet
//! in named pipes inside the data folder, which both processes may open.

use crate::h264::{AccessUnits, is_keyframe, picture_size};
use crate::probe::render_node;
use crate::relay::LONGEST_TURN;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use str0m::media::MediaTime;
use tokio::sync::watch;

/// Stream ids of the layers the server makes, strongest first.
pub const SERVER_RIDS: [&str; 4] = ["srv1", "srv2", "srv3", "srv4"];
/// Picture heights the server may make and their bitrates in kbit/s.
pub const LADDER: [(u32, u32); 9] = [
    // From a 4K or 8K original (В-493, В-494).
    (2160, 16_000),
    (1440, 8_000),
    (1080, 4500),
    (720, 2500),
    (540, 1600),
    (480, 1200),
    (360, 700),
    (240, 350),
    // For the weakest connections and devices (В-490…В-492).
    (144, 180),
];
/// Bitrates a made layer may have, in kbit/s: up to 4K's.
pub const LAYER_KBPS: std::ops::RangeInclusive<u32> = 100..=50_000;
/// Encoders that write H.264, the codec every browser plays; the lighter layers reuse the
/// payload type the viewer already agreed on for the original.
pub const H264_ENCODERS: [&str; 5] = [
    "h264_nvenc",
    "h264_qsv",
    "h264_vaapi",
    // Vulkan Video (requirement В-508): the open path on AMD, also on NVIDIA.
    "h264_vulkan",
    "libx264",
];
/// Makes run numbers unique within one start of the program.
static NEXT_RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Frames waiting for FFmpeg; more means FFmpeg cannot keep up.
const TAP_FRAMES: usize = 90;
/// Pictures FFmpeg may hold before it counts as stuck: two seconds at 60 a second, which leaves
/// room for an encoder on the graphics card to start. FFmpeg itself keeps one or two once running
/// (measured on 20.11.2026: the first made picture after 0.12 s, one behind).
const STUCK_PICTURES: usize = 120;
/// How many pictures may come before one that is shown earlier: H.264 allows 16.
const DEEPEST_REORDER: usize = 16;
/// The broadcast is over when no picture came for this long.
const SOURCE_GONE: Duration = Duration::from_secs(3);
/// Waiting time after FFmpeg failed before the next attempt.
const RETRY_AFTER: Duration = Duration::from_secs(20);
/// When the computer counts as too slow for the layers, and when more is asked of it again (В-706).
/// FFmpeg that falls behind twice in a row gets less work: the heaviest layer is left out, for a
/// steady lighter one is worth more to a viewer than a stronger one that keeps stopping.
#[derive(Debug, Clone, Copy)]
struct Pace {
    /// A picture is late when FFmpeg has not made it for this long.
    late: Duration,
    /// Late for this long without a break counts as falling behind.
    late_for: Duration,
    /// Late by this much counts at once: the layer is a row of stills by then.
    far_behind: Duration,
    /// Trouble this soon after the first is still the same fall, not a second one.
    same_fall: Duration,
    /// Falling behind again within this time leaves a layer out.
    twice_within: Duration,
    /// The first attempt to make a left out layer again; after each new failure the wait doubles.
    again_after: Duration,
    /// The longest such wait.
    longest_wait: Duration,
    /// Without a picture for this long the next one belongs to a new broadcast, which starts with
    /// every layer.
    forget_after: Duration,
}

const PACE: Pace = Pace {
    late: Duration::from_millis(700),
    late_for: Duration::from_secs(8),
    far_behind: Duration::from_secs(3),
    same_fall: Duration::from_secs(4),
    twice_within: Duration::from_secs(120),
    again_after: Duration::from_secs(10 * 60),
    longest_wait: Duration::from_secs(80 * 60),
    forget_after: Duration::from_secs(10 * 60),
};
/// A new FFmpeg may lose pictures for this long while its encoder starts; that is not falling behind.
const STARTING: Duration = Duration::from_secs(5);
/// How long FFmpeg may take to open its input.
const OPEN_TIMEOUT: Duration = Duration::from_secs(15);
/// The priority of an FFmpeg that encodes on the processor: about a third of what a program of
/// ordinary priority gets while the processor is busy, and as much as ever while it is not.
pub const GIVES_WAY: u8 = 5;
const INPUT: &str = "in.h264";
const LOG: &str = "ffmpeg.log";

/// One layer the server makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerLayer {
    /// Picture height; the width follows the original's shape.
    pub height: u32,
    /// Target bitrate in kbit/s.
    pub kbps: u32,
}

/// The layers to make from an original of this height. With the streamer's own choice
/// (`wanted`) those lower than the original, strongest first, at most
/// [`SERVER_RIDS`]; a bitrate of 0 takes the ladder's. Without one, about two thirds and one third
/// of the original, so a 1080p broadcast gets 720p and 360p.
#[must_use]
pub fn plan_layers_for(source_height: u32, wanted: &[ServerLayer]) -> Vec<ServerLayer> {
    if wanted.is_empty() {
        return plan_layers(source_height);
    }
    let mut layers: Vec<ServerLayer> = wanted
        .iter()
        .filter(|layer| layer.height < source_height)
        .filter_map(|layer| {
            let default = LADDER.iter().find(|(height, _)| *height == layer.height)?.1;
            Some(ServerLayer {
                height: layer.height,
                kbps: if layer.kbps == 0 { default } else { layer.kbps },
            })
        })
        .collect();
    layers.sort_by_key(|layer| std::cmp::Reverse(layer.height));
    layers.dedup_by_key(|layer| layer.height);
    layers.truncate(SERVER_RIDS.len());
    layers
}

/// The lighter layers worth making from an original of this height: about two thirds and one
/// third of it, so a 1080p broadcast gets 720p and 360p.
#[must_use]
pub fn plan_layers(source_height: u32) -> Vec<ServerLayer> {
    let pick = |limit: u32| {
        LADDER
            .iter()
            .find(|(height, _)| *height <= limit)
            .map(|&(height, kbps)| ServerLayer { height, kbps })
    };
    let mut layers = Vec::new();
    if let Some(medium) = pick(source_height * 7 / 10) {
        layers.push(medium);
    }
    if let Some(low) = pick(source_height * 4 / 10)
        && layers
            .first()
            .is_none_or(|medium| low.height < medium.height)
    {
        layers.push(low);
    }
    layers
}

/// What FFmpeg is asked to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscodeJob {
    /// One of [`H264_ENCODERS`].
    pub encoder: String,
    /// Layers to make, strongest first.
    pub layers: Vec<ServerLayer>,
    /// Picture size of the original, which gives each layer its width; `(0, 0)` lets FFmpeg
    /// work it out.
    #[serde(default)]
    pub size: (u32, u32),
    /// Number of this run; its pipes live in a folder of their own, so a run that is ending
    /// never touches the pipes of the next one.
    pub run: u64,
    /// Decode and scale on the NVIDIA card too (requirement В-515): the same speed as scaling on
    /// the processor, with the processor about 3 % busy instead of 60 % (4K60 into four layers on
    /// a newer NVIDIA card, driver 620, measured 21.11.2026). Only with `h264_nvenc`, and only
    /// after the encoder test showed that `scale_cuda` works: with driver 580 it fails with
    /// `CUDA_ERROR_UNSUPPORTED_PTX_VERSION`.
    #[serde(default)]
    pub gpu: bool,
}

impl TranscodeJob {
    /// Refuses anything that could turn into unexpected command-line arguments.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        H264_ENCODERS.contains(&self.encoder.as_str())
            && (1..=SERVER_RIDS.len()).contains(&self.layers.len())
            && self.layers.iter().all(|layer| {
                LADDER.iter().any(|(height, _)| *height == layer.height)
                    && LAYER_KBPS.contains(&layer.kbps)
            })
            && (!self.gpu || self.encoder == "h264_nvenc")
    }

    /// Whether FFmpeg encodes on the processor, which the relay, OBS and the game need first.
    #[must_use]
    pub fn gives_way(&self) -> bool {
        self.encoder == "libx264"
    }
}

/// Folder of one run's pipes inside the transcoding folder.
#[must_use]
pub fn run_dir(base: &Path, run: u64) -> PathBuf {
    base.join(format!("run-{run}"))
}

/// Named pipe for one made layer.
#[must_use]
pub fn output_path(dir: &Path, layer: usize) -> PathBuf {
    dir.join(format!("out-{layer}.h264"))
}

/// FFmpeg arguments for a job: raw H.264 in, one raw H.264 stream per layer out, each picture
/// marked with an access unit delimiter so it can be told apart.
#[must_use]
pub fn ffmpeg_args(job: &TranscodeJob, dir: &Path, render_node: Option<&str>) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    let mut push = |items: &[&str]| args.extend(items.iter().map(OsString::from));
    push(&["-hide_banner", "-loglevel", "error", "-nostdin"]);
    if job.encoder == "h264_vulkan" {
        push(&["-init_hw_device", "vulkan=vk", "-filter_hw_device", "vk"]);
    }
    let vaapi = job.encoder == "h264_vaapi";
    if vaapi {
        push(&[
            "-vaapi_device",
            render_node.unwrap_or("/dev/dri/renderD128"),
        ]);
    }
    // Start at once and keep the real arrival time, which places keyframes a second apart.
    // `-fflags nobuffer` is left out on purpose: it throws away the pictures FFmpeg read while
    // recognising the stream, the whole first second, and every later picture would then get the
    // timestamp of an earlier one.
    if job.gpu {
        // Pictures stay in the card's memory from the decoder to the encoder.
        push(&["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"]);
    }
    push(&[
        "-flags",
        "low_delay",
        "-probesize",
        "32768",
        "-analyzeduration",
        "0",
        "-use_wallclock_as_timestamps",
        "1",
        "-f",
        "h264",
        "-i",
    ]);
    args.push(dir.join(INPUT).into_os_string());
    args.push("-filter_complex".into());
    args.push(filter_graph(job).into());
    for (index, layer) in job.layers.iter().enumerate() {
        let rate = format!("{}k", layer.kbps);
        let buffer = format!("{}k", layer.kbps / 2);
        let map = format!("[o{index}]");
        args.extend(
            ["-map", &map, "-c:v", &job.encoder, "-b:v", &rate]
                .iter()
                .map(OsString::from),
        );
        args.extend(
            ["-maxrate", &rate, "-bufsize", &buffer]
                .iter()
                .map(OsString::from),
        );
        let tuning: &[&str] = match job.encoder.as_str() {
            // Raw output carries the parameter sets once unless told otherwise; a viewer who
            // switches to this layer mid-stream needs them at every keyframe.
            "libx264" => &[
                "-preset",
                "veryfast",
                "-tune",
                "zerolatency",
                "-profile:v",
                "baseline",
                "-x264-params",
                "repeat-headers=1",
            ],
            // NVENC and QSV make the forced keyframes plain I pictures unless told to make them
            // IDR, where a viewer can start (checked with NVENC on an older card, 20.11.2026).
            "h264_nvenc" => &[
                "-preset",
                "p3",
                "-tune",
                "ll",
                "-zerolatency",
                "1",
                "-profile:v",
                "baseline",
                "-forced-idr",
                "1",
            ],
            "h264_vaapi" => &["-profile:v", "constrained_baseline"],
            // Asking Vulkan Video for Baseline or Main fails on NVIDIA's driver 580 («Unable to
            // get feedback for H.264 units»), only its default High works there
            // (checked 21.11.2026). Viewers whose browser plays only Baseline then get the original.
            "h264_vulkan" => &["-tune", "ll"],
            _ => &["-profile:v", "baseline", "-forced_idr", "1"],
        };
        args.extend(tuning.iter().map(OsString::from));
        args.extend(
            [
                "-bf",
                "0",
                "-force_key_frames",
                "expr:gte(t,n_forced*1)",
                "-fps_mode",
                "passthrough",
                "-an",
                // Other encoders get their parameter sets copied onto every keyframe; the
                // delimiter goes in last, so it stays the first unit of each picture.
                "-bsf:v",
                "dump_extra=freq=keyframe,h264_metadata=aud=insert",
                "-flush_packets",
                "1",
                "-f",
                "h264",
                "-y",
            ]
            .iter()
            .map(OsString::from),
        );
        args.push(output_path(dir, index).into_os_string());
    }
    args
}

/// The pictures of every layer. Each layer is scaled from the next stronger one, not from the
/// original: from 4K at 60 frames per second this took FFmpeg from 56 to 104 pictures a second on
/// an 8-core processor (measured 21.11.2026), and steps of at most 2.5 times
/// keep thin lines from shimmering at 144p. Bilinear scaling is exact enough for such steps.
fn filter_graph(job: &TranscodeJob) -> String {
    let upload = match job.encoder.as_str() {
        "h264_vaapi" | "h264_vulkan" => ",format=nv12,hwupload",
        "h264_qsv" => ",format=nv12",
        _ => "",
    };
    let last = job.layers.len().saturating_sub(1);
    // Widths come from the original's shape, the way FFmpeg's `-2` works it out, so a layer
    // scaled from another one keeps exactly the width it would have had from the original.
    let (width, height) = job.size;
    let width_for = |layer: u32| {
        if width == 0 || height == 0 {
            "-2".to_owned()
        } else {
            let doubled = 2 * u64::from(height);
            ((u64::from(layer) * u64::from(width) + u64::from(height)) / doubled * 2).to_string()
        }
    };
    let mut graph = String::new();
    for (index, layer) in job.layers.iter().enumerate() {
        let source = if index == 0 {
            "[0:v]".to_owned()
        } else {
            format!("[c{}]", index - 1)
        };
        if index > 0 {
            graph.push(';');
        }
        let scale = if job.gpu {
            format!(
                "{source}scale_cuda={}:{}:interp_algo=bilinear",
                width_for(layer.height),
                layer.height
            )
        } else {
            format!(
                "{source}scale={}:{}:flags=bilinear",
                width_for(layer.height),
                layer.height
            )
        };
        if index == last {
            graph.push_str(&format!("{scale}{upload}[o{index}]"));
        } else if upload.is_empty() {
            graph.push_str(&format!("{scale},split=2[o{index}][c{index}]"));
        } else {
            graph.push_str(&format!(
                "{scale},split=2[p{index}][c{index}];[p{index}]{}[o{index}]",
                &upload[1..]
            ));
        }
    }
    graph
}

/// A running FFmpeg, stopped when dropped.
pub struct FfmpegProcess(Child);

impl FfmpegProcess {
    /// Starts FFmpeg for a job, writing its complaints to a log next to the run's pipes.
    ///
    /// # Errors
    /// Fails for an invalid job or when FFmpeg cannot be started.
    pub fn start(ffmpeg: &str, base: &Path, job: &TranscodeJob) -> Result<Self, String> {
        if !job.is_valid() {
            return Err("invalid transcoding job".into());
        }
        let dir = run_dir(base, job.run);
        let dir = dir.as_path();
        let log = File::create(dir.join(LOG)).map_err(|error| error.to_string())?;
        let render = if job.encoder == "h264_vaapi" {
            render_node()
        } else {
            None
        };
        // The processor makes the pictures: the relay, OBS and the game on the same computer go
        // first (В-706), and a layer that then comes too late is left out.
        let mut command = if job.gives_way() {
            crate::gives_way::command(ffmpeg, GIVES_WAY)
        } else {
            Command::new(ffmpeg)
        };
        command
            .args(ffmpeg_args(job, dir, render.as_deref()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .map(Self)
            .map_err(|error| error.to_string())
    }

    /// The number of the process.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.0.id()
    }
}

impl Drop for FfmpegProcess {
    fn drop(&mut self) {
        // FFmpeg may already be gone; nothing else is left to clean up then.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts and stops FFmpeg, either right here or in the encoder helper.
pub trait Launcher: Send + Sync {
    /// Starts FFmpeg for the job; the pipes already exist. Called from a plain thread.
    ///
    /// # Errors
    /// Explains why FFmpeg did not start.
    fn start(&self, job: &TranscodeJob) -> Result<(), String>;
    /// Stops FFmpeg if it runs. Must not block: it may be called from async code.
    fn stop(&self);
}

/// Runs FFmpeg as a child of this process.
pub struct DirectLauncher {
    ffmpeg: String,
    base: PathBuf,
    process: Mutex<Option<FfmpegProcess>>,
}

impl DirectLauncher {
    /// A launcher for this FFmpeg program and transcoding folder.
    #[must_use]
    pub fn new(ffmpeg: &str, base: &Path) -> Self {
        Self {
            ffmpeg: ffmpeg.to_owned(),
            base: base.to_owned(),
            process: Mutex::new(None),
        }
    }
}

impl Launcher for DirectLauncher {
    fn start(&self, job: &TranscodeJob) -> Result<(), String> {
        let process = FfmpegProcess::start(&self.ffmpeg, &self.base, job)?;
        *self.process.lock().unwrap_or_else(PoisonError::into_inner) = Some(process);
        Ok(())
    }

    fn stop(&self) {
        self.process
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

/// What the server-made layers are doing, for the creator's panel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TranscodeState {
    /// No broadcast with H.264 video yet.
    #[default]
    Waiting,
    /// FFmpeg makes the layers.
    Running {
        /// Encoder in use.
        encoder: String,
        /// Size of the original.
        width: u32,
        /// Height of the original.
        height: u32,
        /// Made layers.
        layers: Vec<ServerLayer>,
        /// Times FFmpeg fell behind and pictures were skipped.
        behind: u32,
        /// Decoding and scaling run on the graphics card too.
        #[serde(default)]
        gpu: bool,
        /// Wanted layers that are not made for now, because this computer could not make them all.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        left_out: Vec<ServerLayer>,
        /// They are left out because the graphics card gives no more encoding sessions, not
        /// because the computer was too slow.
        #[serde(default)]
        few_sessions: bool,
    },
    /// This computer cannot make even the lightest layer in time: viewers get the original, and
    /// another attempt follows later.
    TooSlow {
        /// Height of the original.
        height: u32,
    },
    /// The original is already as light as the lightest layer.
    TooSmall {
        /// Height of the original.
        height: u32,
    },
    /// FFmpeg failed; another attempt follows.
    Failed {
        /// FFmpeg's own words, or what went wrong around it.
        problem: String,
        /// What usually causes these words, for a plain explanation in the panel.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cause: Option<FailureCause>,
    },
}

/// A known reason FFmpeg could not encode, read from its own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCause {
    /// The graphics card refuses another encoding session: GeForce drivers allow 8 at once with
    /// driver 580 and 12 with driver 620 (older ones 3 or 5), and OBS's own encoders count too.
    TooManySessions,
    /// The driver is older than this FFmpeg needs.
    OldDriver,
    /// The encoder's graphics card or its driver library cannot be reached.
    NoDevice,
}

/// Recognises the usual reasons in FFmpeg's log.
#[must_use]
pub fn failure_cause(log: &str) -> Option<FailureCause> {
    // The session limit is checked first: FFmpeg follows it with «No capable devices found».
    if log.contains("incompatible client key")
        || log.contains("OpenEncodeSessionEx failed: out of memory")
    {
        Some(FailureCause::TooManySessions)
    } else if log.contains("required nvenc API version")
        || log.contains("minimum required Nvidia driver")
    {
        Some(FailureCause::OldDriver)
    } else if [
        "No capable devices found",
        "No NVENC capable devices found",
        "Cannot load libnvidia-encode",
        "Cannot load libcuda",
        "Failed to initialise VAAPI connection",
        "No VA display found",
        "Error initializing an internal MFX session",
        "Error creating a MFX session",
        "Device creation failed",
    ]
    .iter()
    .any(|words| log.contains(words))
    {
        Some(FailureCause::NoDevice)
    } else {
        None
    }
}

/// A picture of the original on its way to FFmpeg.
pub struct TapFrame {
    /// Counts every picture of the original, so skipped ones are noticed.
    pub seq: u64,
    /// Annex B data.
    pub data: Arc<[u8]>,
    /// Media timestamp.
    pub time: MediaTime,
    /// When it arrived.
    pub network_time: Instant,
    /// Whether a decoder can start here.
    pub keyframe: bool,
}

/// A picture of a made layer.
pub struct MadeFrame {
    /// Index into [`SERVER_RIDS`].
    pub layer: usize,
    /// Annex B data.
    pub data: Arc<[u8]>,
    /// Timestamp of the original picture.
    pub time: MediaTime,
    /// Arrival time of the original picture.
    pub network_time: Instant,
    /// Whether a decoder can start here.
    pub keyframe: bool,
}

/// The relay's ends of a transcoder.
pub struct TranscodeLink {
    pub(crate) tap: SyncSender<TapFrame>,
    pub(crate) made: Receiver<MadeFrame>,
}

/// Makes lighter layers while it exists.
pub struct Transcoder {
    stop: Arc<AtomicBool>,
    launcher: Arc<dyn Launcher>,
    state: watch::Receiver<TranscodeState>,
}

impl Transcoder {
    /// Starts the worker thread; FFmpeg itself starts with the first keyframe of a broadcast.
    /// `base` is the transcoding folder, which the launcher must use too. `gpu` keeps decoding
    /// and scaling on the NVIDIA card ([`TranscodeJob::gpu`]); it is ignored for other encoders.
    ///
    /// # Errors
    /// Fails when the thread cannot be started.
    pub fn start(
        base: &Path,
        encoder: String,
        wanted: Vec<ServerLayer>,
        gpu: bool,
        launcher: Arc<dyn Launcher>,
    ) -> std::io::Result<(Self, TranscodeLink)> {
        Self::start_at_pace(base, encoder, wanted, gpu, launcher, PACE)
    }

    fn start_at_pace(
        base: &Path,
        encoder: String,
        wanted: Vec<ServerLayer>,
        gpu: bool,
        launcher: Arc<dyn Launcher>,
        pace: Pace,
    ) -> std::io::Result<(Self, TranscodeLink)> {
        let gpu = gpu && encoder == "h264_nvenc";
        let (tap, frames) = mpsc::sync_channel(TAP_FRAMES);
        let (made_tx, made) = mpsc::channel();
        let (state_tx, state) = watch::channel(TranscodeState::Waiting);
        let stop = Arc::new(AtomicBool::new(false));
        let run = NEXT_RUN.fetch_add(1, Ordering::Relaxed)
            + std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs() * 1_000);
        let feeder = Feeder {
            dir: run_dir(base, run),
            run,
            encoder,
            wanted,
            gpu,
            launcher: Arc::clone(&launcher),
            frames,
            made: made_tx,
            state: state_tx,
            stop: Arc::clone(&stop),
            job: None,
            retry_after: None,
            last_seq: None,
            need_keyframe: true,
            behind: 0,
            left_out: 0,
            few_sessions: false,
            asked: 0,
            ease: Ease::new(pace),
        };
        thread::Builder::new()
            .name("transcoder".into())
            .spawn(move || feeder.run())?;
        Ok((
            Self {
                stop,
                launcher,
                state,
            },
            TranscodeLink { tap, made },
        ))
    }

    /// Current state.
    #[must_use]
    pub fn state(&self) -> TranscodeState {
        self.state.borrow().clone()
    }
}

impl Drop for Transcoder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Stopping FFmpeg also frees the worker if it waits on a full pipe.
        self.launcher.stop();
    }
}

#[derive(Clone, Copy)]
struct Stamp {
    time: MediaTime,
    network_time: Instant,
}

type Stamps = Arc<Mutex<VecDeque<Stamp>>>;

struct Job {
    input: File,
    stamps: Vec<Stamps>,
    readers: Vec<JoinHandle<()>>,
    size: (u32, u32),
    layers: Vec<ServerLayer>,
    last_frame: Instant,
    started: Instant,
    gpu: bool,
}

struct Feeder {
    dir: PathBuf,
    run: u64,
    encoder: String,
    /// The streamer's heights and bitrates; empty picks them by the original's height.
    wanted: Vec<ServerLayer>,
    /// Decode and scale on the NVIDIA card; turned off after a failure.
    gpu: bool,
    launcher: Arc<dyn Launcher>,
    frames: Receiver<TapFrame>,
    made: Sender<MadeFrame>,
    state: watch::Sender<TranscodeState>,
    stop: Arc<AtomicBool>,
    job: Option<Job>,
    retry_after: Option<Instant>,
    last_seq: Option<u64>,
    need_keyframe: bool,
    behind: u32,
    /// How many of the heaviest layers are not made for now.
    left_out: usize,
    /// The last one was left out for want of encoding sessions on the graphics card.
    few_sessions: bool,
    /// How many layers the last FFmpeg was asked for.
    asked: usize,
    ease: Ease,
}

/// What one more sign of trouble means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fall {
    /// Part of the fall already counted.
    Same,
    /// FFmpeg fell behind; it may have been a passing moment.
    First,
    /// The second time in a row: FFmpeg needs less work.
    Again,
}

/// Remembers how FFmpeg keeps up and says when to give it less work, and when more again.
struct Ease {
    pace: Pace,
    /// Since when every look found the oldest waiting picture late.
    late_since: Option<Instant>,
    /// The last time FFmpeg fell behind.
    fell: Option<Instant>,
    /// When to try a left out layer again.
    again_at: Option<Instant>,
    /// How long the next left out layer waits.
    wait: Duration,
    /// When the last picture of the original came.
    last_picture: Option<Instant>,
}

impl Ease {
    fn new(pace: Pace) -> Self {
        Self {
            pace,
            late_since: None,
            fell: None,
            again_at: None,
            wait: pace.again_after,
            last_picture: None,
        }
    }

    /// Notes a picture of the original; true when it starts a new broadcast.
    fn new_broadcast(&mut self, now: Instant) -> bool {
        let gone = self
            .last_picture
            .is_some_and(|last| now.saturating_duration_since(last) > self.pace.forget_after);
        self.last_picture = Some(now);
        if gone {
            *self = Self {
                last_picture: Some(now),
                ..Self::new(self.pace)
            };
        }
        gone
    }

    /// Looks at how long the oldest picture has waited for FFmpeg; true when it has been late
    /// for so long, or is so late, that FFmpeg counts as falling behind.
    fn late(&mut self, waited: Duration, now: Instant) -> bool {
        if waited < self.pace.late {
            self.late_since = None;
            return false;
        }
        let since = *self.late_since.get_or_insert(now);
        let late = waited >= self.pace.far_behind
            || now.saturating_duration_since(since) >= self.pace.late_for;
        if late {
            self.late_since = None;
        }
        late
    }

    /// FFmpeg fell behind: pictures were skipped, or it has been late for long.
    fn fell_behind(&mut self, now: Instant) -> Fall {
        let ago = self.fell.map(|at| now.saturating_duration_since(at));
        if ago.is_some_and(|ago| ago < self.pace.same_fall) {
            return Fall::Same;
        }
        self.late_since = None;
        if ago.is_some_and(|ago| ago < self.pace.twice_within) {
            self.fell = None;
            self.leave_out(now);
            Fall::Again
        } else {
            self.fell = Some(now);
            Fall::First
        }
    }

    /// A layer is left out: it is tried again after a wait, each time a longer one.
    fn leave_out(&mut self, now: Instant) {
        self.again_at = Some(now + self.wait);
        self.wait = (self.wait * 2).min(self.pace.longest_wait);
    }

    /// True once when a left out layer may be tried again; the next one waits its turn.
    fn may_try_again(&mut self, now: Instant) -> bool {
        // Not while FFmpeg is late with what it already makes.
        if self.late_since.is_some() || self.again_at.is_none_or(|at| now < at) {
            return false;
        }
        self.again_at = Some(now + self.wait);
        self.fell = None;
        true
    }
}

impl Feeder {
    fn run(mut self) {
        loop {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            match self.frames.recv_timeout(Duration::from_millis(500)) {
                Ok(frame) => self.on_frame(&frame),
                Err(RecvTimeoutError::Timeout) => {
                    let gone = self
                        .job
                        .as_ref()
                        .is_some_and(|job| job.last_frame.elapsed() > SOURCE_GONE);
                    if gone {
                        self.end_job();
                        self.state.send_replace(TranscodeState::Waiting);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.end_job();
        let _ = std::fs::remove_dir_all(&self.dir);
    }

    fn on_frame(&mut self, frame: &TapFrame) {
        let now = Instant::now();
        if self.ease.new_broadcast(now) {
            self.left_out = 0;
        }
        if self.last_seq.is_some_and(|last| frame.seq != last + 1) {
            // Pictures were skipped because FFmpeg was slow: wait for a fresh start.
            self.need_keyframe = true;
            let starting = self
                .job
                .as_ref()
                .is_some_and(|job| job.started.elapsed() < STARTING);
            if !starting && self.fell_behind(now) {
                return;
            }
        }
        self.last_seq = Some(frame.seq);
        if self.need_keyframe && !frame.keyframe {
            return;
        }
        let size = frame.keyframe.then(|| picture_size(&frame.data)).flatten();
        if let (Some(job), Some(size)) = (&self.job, size)
            && job.size != size
        {
            // The broadcast changed its resolution: start over with every fitting layer.
            self.left_out = 0;
            self.end_job();
        }
        if frame.keyframe && self.left_out > 0 && self.ease.may_try_again(now) {
            self.left_out -= 1;
            tracing::info!("server-made layers: trying one more again");
            self.end_job();
        }
        if self.job.is_none() && !self.begin(size) {
            return;
        }
        self.need_keyframe = false;
        let Some(job) = self.job.as_mut() else { return };
        job.last_frame = Instant::now();
        let stamp = Stamp {
            time: frame.time,
            network_time: frame.network_time,
        };
        let mut stuck = false;
        let mut waited = Duration::ZERO;
        for stamps in &job.stamps {
            let mut queue = stamps.lock().unwrap_or_else(PoisonError::into_inner);
            queue.push_back(stamp);
            stuck |= queue.len() > STUCK_PICTURES;
            if let Some(oldest) = queue.front() {
                waited = waited.max(now.saturating_duration_since(oldest.network_time));
            }
        }
        if stuck {
            // FFmpeg cannot keep up: start it again from the next keyframe rather than let the
            // made layers fall further behind.
            self.end_job();
            self.fell_behind(now);
            return;
        }
        if self.ease.late(waited, now) && self.fell_behind(now) {
            return;
        }
        let Some(job) = self.job.as_mut() else { return };
        if job.input.write_all(&frame.data).is_err() {
            let problem = self.log_tail();
            self.end_job();
            self.fail(problem);
        }
    }

    /// FFmpeg fell behind; the second time in a row the heaviest layer is left out and FFmpeg
    /// starts again from the next keyframe that arrives. True when that happened.
    fn fell_behind(&mut self, now: Instant) -> bool {
        let fall = self.ease.fell_behind(now);
        if fall != Fall::Same {
            self.behind += 1;
        }
        if fall != Fall::Again {
            self.refresh_running();
            return false;
        }
        self.left_out += 1;
        self.few_sessions = false;
        tracing::warn!(
            left_out = self.left_out,
            "this computer cannot make every layer in time; the heaviest one is left out"
        );
        self.end_job();
        // The pictures still waiting are old: beginning with them would start late.
        while self.frames.try_recv().is_ok() {}
        true
    }

    /// Starts FFmpeg for an original of this size; false when nothing runs afterwards.
    fn begin(&mut self, size: Option<(u32, u32)>) -> bool {
        if self.retry_after.is_some_and(|at| Instant::now() < at) {
            return false;
        }
        // Without a parameter set the size is unknown; the next keyframe brings one.
        let Some((width, height)) = size else {
            return false;
        };
        let layers = plan_layers_for(height, &self.wanted);
        if layers.is_empty() {
            self.state.send_replace(TranscodeState::TooSmall { height });
            return false;
        }
        let layers = layers.get(self.left_out..).unwrap_or_default().to_vec();
        self.asked = layers.len();
        if layers.is_empty() {
            self.state.send_replace(TranscodeState::TooSlow { height });
            return false;
        }
        let job = TranscodeJob {
            encoder: self.encoder.clone(),
            layers: layers.clone(),
            size: (width, height),
            run: self.run,
            gpu: self.gpu,
        };
        match self.launch(&job, (width, height)) {
            Ok(job) => {
                self.job = Some(job);
                self.refresh_running();
                true
            }
            Err(problem) => {
                self.fail(problem);
                false
            }
        }
    }

    fn launch(&self, job: &TranscodeJob, size: (u32, u32)) -> Result<Job, String> {
        std::fs::create_dir_all(&self.dir).map_err(|error| error.to_string())?;
        let input = self.dir.join(INPUT);
        let outputs: Vec<PathBuf> = (0..job.layers.len())
            .map(|index| output_path(&self.dir, index))
            .collect();
        for path in std::iter::once(&input).chain(&outputs) {
            // A pipe left by an earlier run is replaced.
            let _ = std::fs::remove_file(path);
            rustix::fs::mkfifoat(
                rustix::fs::CWD,
                path,
                rustix::fs::Mode::from_raw_mode(0o600),
            )
            .map_err(|error| format!("named pipe: {error}"))?;
        }
        self.launcher.start(job)?;
        let mut stamps = Vec::new();
        let mut readers = Vec::new();
        for (index, path) in outputs.iter().enumerate() {
            let queue: Stamps = Arc::default();
            stamps.push(Arc::clone(&queue));
            let made = self.made.clone();
            let path = path.clone();
            let reader = thread::Builder::new()
                .name(format!("transcoder-out-{index}"))
                .spawn(move || read_layer(&path, index, &queue, &made))
                .map_err(|error| error.to_string())?;
            readers.push(reader);
        }
        let opened = open_input(&input, &self.stop);
        let Some(input) = opened else {
            let problem = self.log_tail();
            self.launcher.stop();
            release_readers(&outputs);
            for reader in readers {
                let _ = reader.join();
            }
            return Err(problem);
        };
        Ok(Job {
            input,
            stamps,
            readers,
            size,
            layers: job.layers.clone(),
            last_frame: Instant::now(),
            started: Instant::now(),
            gpu: job.gpu,
        })
    }

    fn end_job(&mut self) {
        let Some(job) = self.job.take() else { return };
        // Closing the input lets FFmpeg finish; stopping it covers a stuck one.
        drop(job.input);
        self.launcher.stop();
        let outputs: Vec<PathBuf> = (0..job.layers.len())
            .map(|index| output_path(&self.dir, index))
            .collect();
        release_readers(&outputs);
        for reader in job.readers {
            let _ = reader.join();
        }
        for path in std::iter::once(self.dir.join(INPUT)).chain(outputs) {
            let _ = std::fs::remove_file(path);
        }
        self.need_keyframe = true;
        self.last_seq = None;
    }

    fn fail(&mut self, problem: String) {
        tracing::warn!(%problem, "server-made layers stopped");
        let log = crate::restream::read_log(&self.dir.join(LOG));
        let cause = failure_cause(&log).or_else(|| failure_cause(&problem));
        if cause == Some(FailureCause::TooManySessions) && self.asked > 1 {
            // The graphics card encodes only so many videos at once: fewer layers may still fit.
            self.left_out += 1;
            self.few_sessions = true;
            self.ease.leave_out(Instant::now());
            self.need_keyframe = true;
            return;
        }
        if self.gpu {
            // The next attempt scales on the processor, which works wherever the encoder does.
            tracing::warn!("server-made layers fall back to scaling on the processor");
            self.gpu = false;
        }
        self.retry_after = Some(Instant::now() + RETRY_AFTER);
        self.state
            .send_replace(TranscodeState::Failed { problem, cause });
    }

    fn refresh_running(&self) {
        if let Some(job) = &self.job {
            self.state.send_replace(TranscodeState::Running {
                encoder: self.encoder.clone(),
                width: job.size.0,
                height: job.size.1,
                layers: job.layers.clone(),
                behind: self.behind,
                gpu: job.gpu,
                left_out: plan_layers_for(job.size.1, &self.wanted)
                    .into_iter()
                    .take(self.left_out)
                    .collect(),
                few_sessions: self.left_out > 0 && self.few_sessions,
            });
        }
    }

    /// The last lines FFmpeg wrote, which usually say what went wrong.
    fn log_tail(&self) -> String {
        let text = crate::restream::read_log(&self.dir.join(LOG));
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
}

/// Opens FFmpeg's input pipe once FFmpeg reads it; `None` when it never does.
fn open_input(path: &Path, stop: &AtomicBool) -> Option<File> {
    let started = Instant::now();
    loop {
        // Non-blocking, so a FFmpeg that died early cannot leave this waiting forever.
        match std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(path)
        {
            Ok(file) => {
                let flags = rustix::fs::fcntl_getfl(&file).ok()?;
                rustix::fs::fcntl_setfl(&file, flags - rustix::fs::OFlags::NONBLOCK).ok()?;
                return Some(file);
            }
            Err(error) if error.raw_os_error() == Some(rustix::io::Errno::NXIO.raw_os_error()) => {}
            Err(_) => return None,
        }
        if stop.load(Ordering::Relaxed) || started.elapsed() > OPEN_TIMEOUT {
            return None;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Frees layer readers still waiting for FFmpeg to open their pipes: a writer that appears and
/// leaves at once makes them see the end.
fn release_readers(outputs: &[PathBuf]) {
    for path in outputs {
        // Fails harmlessly when the reader is already gone.
        let _ = std::fs::OpenOptions::new()
            .write(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
            .open(path);
    }
}

/// Reads one made layer and hands its pictures to the relay with the original timestamps.
fn read_layer(path: &Path, layer: usize, stamps: &Stamps, made: &Sender<MadeFrame>) {
    let Ok(mut pipe) = File::open(path) else {
        return;
    };
    let mut splitter = AccessUnits::default();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = match pipe.read(&mut buffer) {
            Ok(0) => return,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        for unit in splitter.push(&buffer[..read]) {
            let Some(stamp) = next_stamp(stamps) else {
                continue;
            };
            let frame = MadeFrame {
                layer,
                keyframe: is_keyframe(&unit),
                data: unit.into(),
                time: stamp.time,
                network_time: stamp.network_time,
            };
            if made.send(frame).is_err() {
                return;
            }
        }
    }
}

/// The timestamp of the next made picture: FFmpeg makes exactly one picture per original picture, so
/// dropping any stamp would give later pictures the times of earlier ones and part sound from picture.
/// It makes them in the order they are shown, which is not the order they came in when the original has
/// B-frames: the next one is the earliest of those close to the front.
fn next_stamp(stamps: &Stamps) -> Option<Stamp> {
    let mut queue = stamps.lock().unwrap_or_else(PoisonError::into_inner);
    let front = queue.front()?.time.numer();
    let next = queue
        .iter()
        .take(DEEPEST_REORDER)
        .enumerate()
        .filter(|(_, stamp)| front.saturating_sub(stamp.time.numer()) < LONGEST_TURN)
        .min_by_key(|(_, stamp)| stamp.time.numer())
        .map_or(0, |(index, _)| index);
    queue.remove(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_ffmpeg_failures_get_a_plain_cause() {
        // FFmpeg's words when a ninth NVENC session was opened on an older card with driver
        // 580 (checked 20.11.2026).
        let ninth = "[h264_nvenc @ 0x5618] OpenEncodeSessionEx failed: incompatible client key (21): (no details)\n\
                     [h264_nvenc @ 0x5618] No capable devices found\n\
                     [enc:h264_nvenc @ 0x5618] Error while opening encoder - maybe incorrect parameters";
        assert_eq!(failure_cause(ninth), Some(FailureCause::TooManySessions));
        assert_eq!(
            failure_cause("OpenEncodeSessionEx failed: out of memory (10): (no details)"),
            Some(FailureCause::TooManySessions)
        );
        assert_eq!(
            failure_cause(
                "Driver does not support the required nvenc API version. Required: 13.0 Found: 12.1"
            ),
            Some(FailureCause::OldDriver)
        );
        assert_eq!(
            failure_cause("[h264_vaapi] No VA display found for device /dev/dri/renderD128."),
            Some(FailureCause::NoDevice)
        );
        assert_eq!(failure_cause("Conversion failed!"), None);
    }

    #[test]
    fn layers_follow_the_original() {
        let heights = |source| {
            plan_layers(source)
                .iter()
                .map(|layer| layer.height)
                .collect::<Vec<_>>()
        };
        assert_eq!(heights(1080), vec![720, 360]);
        assert_eq!(heights(720), vec![480, 240]);
        assert_eq!(heights(4320), vec![2160, 1440]);
        assert_eq!(heights(2160), vec![1440, 720]);
        assert_eq!(heights(1440), vec![720, 540]);
        // Even a light original gets a lighter version for the weakest connections.
        assert_eq!(heights(480), vec![240, 144]);
        assert_eq!(heights(240), vec![144]);
        assert!(heights(144).is_empty());
    }

    #[test]
    fn the_streamers_heights_are_made_below_the_original_strongest_first() {
        let wanted = |heights: &[(u32, u32)]| {
            heights
                .iter()
                .map(|&(height, kbps)| ServerLayer { height, kbps })
                .collect::<Vec<_>>()
        };
        // A typical choice: 1080p from OBS, then 720p, 480p, 360p and 144p.
        let made = plan_layers_for(1080, &wanted(&[(144, 0), (480, 900), (720, 0), (360, 0)]));
        assert_eq!(
            made,
            wanted(&[(720, 2500), (480, 900), (360, 700), (144, 180)])
        );
        // Heights at or above the original are skipped, unknown ones too, at most four.
        let made = plan_layers_for(720, &wanted(&[(1080, 0), (720, 0), (333, 0), (480, 0)]));
        assert_eq!(made, wanted(&[(480, 1200)]));
        let five = wanted(&[(720, 0), (540, 0), (480, 0), (360, 0), (240, 0)]);
        assert_eq!(plan_layers_for(1080, &five).len(), SERVER_RIDS.len());
        // Without a choice, the automatic two.
        assert_eq!(plan_layers_for(1080, &[]), plan_layers(1080));
    }

    #[test]
    fn only_known_encoders_and_ladder_sizes_are_accepted() {
        let good = TranscodeJob {
            encoder: "libx264".into(),
            layers: plan_layers(1080),
            size: (1920, 1080),
            run: 7,
            gpu: false,
        };
        assert!(good.is_valid());
        let hostile = TranscodeJob {
            encoder: "-i /home/x".into(),
            ..good.clone()
        };
        assert!(!hostile.is_valid());
        let odd = TranscodeJob {
            layers: vec![ServerLayer {
                height: 333,
                kbps: 500,
            }],
            ..good.clone()
        };
        assert!(!odd.is_valid());
        let empty = TranscodeJob {
            layers: Vec::new(),
            ..good.clone()
        };
        assert!(!empty.is_valid());
        // The path on the graphics card exists only for NVENC.
        assert!(
            !TranscodeJob {
                gpu: true,
                ..good.clone()
            }
            .is_valid()
        );
        assert!(
            TranscodeJob {
                gpu: true,
                encoder: "h264_nvenc".into(),
                ..good
            }
            .is_valid()
        );
    }

    #[test]
    fn arguments_build_one_graph_and_one_output_per_layer() {
        let job = TranscodeJob {
            encoder: "h264_vaapi".into(),
            layers: plan_layers(1080),
            size: (1920, 1080),
            run: 7,
            gpu: false,
        };
        let args: Vec<String> = ffmpeg_args(
            &job,
            Path::new("/data/transcode"),
            Some("/dev/dri/renderD129"),
        )
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
        let graph = args
            .iter()
            .position(|arg| arg == "-filter_complex")
            .and_then(|index| args.get(index + 1));
        assert_eq!(
            graph.map(String::as_str),
            Some(
                "[0:v]scale=1280:720:flags=bilinear,split=2[p0][c0];[p0]format=nv12,hwupload[o0];[c0]scale=640:360:flags=bilinear,format=nv12,hwupload[o1]"
            )
        );
        assert!(args.contains(&"/dev/dri/renderD129".to_owned()));
        assert!(args.contains(&"/data/transcode/in.h264".to_owned()));
        assert!(args.contains(&"/data/transcode/out-0.h264".to_owned()));
        assert!(args.contains(&"/data/transcode/out-1.h264".to_owned()));
        assert!(args.contains(&"2500k".to_owned()) && args.contains(&"700k".to_owned()));
        // Without uploading, each layer is scaled from the one before it.
        let job = TranscodeJob {
            encoder: "h264_nvenc".into(),
            layers: plan_layers_for(
                1080,
                &[720, 480, 144].map(|height| ServerLayer { height, kbps: 0 }),
            ),
            ..job
        };
        assert_eq!(
            filter_graph(&job),
            "[0:v]scale=1280:720:flags=bilinear,split=2[o0][c0];\
             [c0]scale=854:480:flags=bilinear,split=2[o1][c1];\
             [c1]scale=256:144:flags=bilinear[o2]"
        );
        // On the card the same cascade uses `scale_cuda`, and the decoder keeps frames there.
        let job = TranscodeJob { gpu: true, ..job };
        assert_eq!(
            filter_graph(&job),
            "[0:v]scale_cuda=1280:720:interp_algo=bilinear,split=2[o0][c0];\
             [c0]scale_cuda=854:480:interp_algo=bilinear,split=2[o1][c1];\
             [c1]scale_cuda=256:144:interp_algo=bilinear[o2]"
        );
        let args: Vec<String> = ffmpeg_args(&job, Path::new("/data/transcode"), None)
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let input = args.iter().position(|arg| arg == "-i");
        let hwaccel = args.iter().position(|arg| arg == "-hwaccel");
        assert!(hwaccel.is_some() && hwaccel < input, "{args:?}");
        assert!(args.contains(&"cuda".to_owned()));
    }

    /// The whole path with the real FFmpeg: a 720p original fed picture by picture at its own pace
    /// comes back as 480p and 240p layers, one made picture per original, each keyframe with its
    /// parameter sets so a viewer can switch to it at any keyframe. Skipped without FFmpeg.
    #[test]
    fn real_ffmpeg_makes_layers_a_viewer_can_join_at_any_keyframe() {
        let Ok(ffmpeg) = which_ffmpeg() else { return };
        let base = std::env::temp_dir().join(format!("syrnyk-transcode-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let pictures = original(&ffmpeg, &base);
        assert_eq!(pictures.len(), 90);

        let launcher = Arc::new(DirectLauncher::new(&ffmpeg, &base));
        // Another encoder of this computer can be tried: SYRNYK_TEST_ENCODER=h264_nvenc.
        let encoder = std::env::var("SYRNYK_TEST_ENCODER").unwrap_or_else(|_| "libx264".into());
        // And the path on the NVIDIA card with SYRNYK_TEST_GPU=1 (requirement В-515).
        let gpu = std::env::var("SYRNYK_TEST_GPU").is_ok_and(|value| value == "1");
        let (transcoder, link) =
            Transcoder::start(&base, encoder.clone(), Vec::new(), gpu, launcher.clone()).unwrap();
        let start = Instant::now();
        for (seq, picture) in pictures.iter().enumerate() {
            let frame = TapFrame {
                seq: seq as u64,
                keyframe: is_keyframe(picture),
                data: picture.clone().into(),
                time: MediaTime::from_90khz(seq as u64 * 3_000),
                network_time: Instant::now(),
            };
            link.tap.send(frame).unwrap();
            thread::sleep(Duration::from_millis(33));
        }
        assert!(
            matches!(
                transcoder.state(),
                TranscodeState::Running {
                    width: 1280,
                    height: 720,
                    ..
                }
            ),
            "{:?}",
            transcoder.state()
        );
        if encoder == "libx264" && crate::gives_way::available() {
            let process = launcher.process.lock().unwrap();
            let id = process.as_ref().unwrap().0.id();
            assert_eq!(
                priority_of(&id.to_string()),
                (priority_of("self") + 5).min(19)
            );
        }
        let mut layers: [Vec<MadeFrame>; 2] = [Vec::new(), Vec::new()];
        while let Ok(frame) = link.made.recv_timeout(Duration::from_secs(3)) {
            layers[frame.layer].push(frame);
            if start.elapsed() > Duration::from_secs(20) {
                break;
            }
        }
        drop(transcoder);
        let _ = std::fs::remove_dir_all(&base);
        for (layer, (frames, size)) in layers.iter().zip([(854, 480), (426, 240)]).enumerate() {
            // FFmpeg may still hold the last few pictures when the input stops.
            assert!(
                frames.len() >= 80,
                "layer {layer}: {} pictures",
                frames.len()
            );
            assert!(frames[0].keyframe, "layer {layer} starts with a keyframe");
            let keyframes: Vec<&MadeFrame> = frames.iter().filter(|frame| frame.keyframe).collect();
            assert!(
                keyframes.len() >= 2,
                "layer {layer}: a keyframe every second"
            );
            for keyframe in keyframes {
                assert_eq!(picture_size(&keyframe.data), Some(size), "layer {layer}");
            }
            // Picture n carries the timestamp of original picture n: nothing was dropped or shifted.
            for (index, frame) in frames.iter().enumerate() {
                assert_eq!(
                    frame.time,
                    MediaTime::from_90khz(index as u64 * 3_000),
                    "layer {layer}"
                );
            }
        }
    }

    /// Pretends to be FFmpeg: every picture takes `cost` for each layer, and the graphics card gives
    /// at most `sessions` encoders at once.
    struct SlowEncoder {
        base: PathBuf,
        cost: Mutex<Duration>,
        sessions: usize,
        asked: Mutex<Vec<usize>>,
        stop: Mutex<Arc<AtomicBool>>,
    }

    impl SlowEncoder {
        fn new(base: &Path, cost: Duration, sessions: usize) -> Arc<Self> {
            Arc::new(Self {
                base: base.to_owned(),
                cost: Mutex::new(cost),
                sessions,
                asked: Mutex::default(),
                stop: Mutex::default(),
            })
        }

        /// How many layers each start was asked for.
        fn asked(&self) -> Vec<usize> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Launcher for SlowEncoder {
        fn start(&self, job: &TranscodeJob) -> Result<(), String> {
            self.asked.lock().unwrap().push(job.layers.len());
            let dir = run_dir(&self.base, job.run);
            std::fs::write(dir.join(LOG), "").map_err(|error| error.to_string())?;
            if job.layers.len() > self.sessions {
                let words = "OpenEncodeSessionEx failed: incompatible client key (21)";
                std::fs::write(dir.join(LOG), words).map_err(|error| error.to_string())?;
                return Err(words.into());
            }
            let stop = Arc::new(AtomicBool::new(false));
            *self.stop.lock().unwrap() = Arc::clone(&stop);
            let cost = *self.cost.lock().unwrap() * u32::try_from(job.layers.len()).unwrap();
            let outputs: Vec<PathBuf> = (0..job.layers.len())
                .map(|index| output_path(&dir, index))
                .collect();
            thread::spawn(move || {
                let mut input = File::open(dir.join(INPUT)).unwrap();
                let mut pipes: Vec<File> = outputs
                    .iter()
                    .map(|path| std::fs::OpenOptions::new().write(true).open(path).unwrap())
                    .collect();
                let mut splitter = AccessUnits::default();
                let mut buffer = vec![0_u8; 4096];
                while let Ok(read @ 1..) = input.read(&mut buffer) {
                    for unit in splitter.push(&buffer[..read]) {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(cost);
                        let made = [&[0, 0, 0, 1, 0x09, 0xf0][..], &unit].concat();
                        for pipe in &mut pipes {
                            if pipe.write_all(&made).is_err() {
                                return;
                            }
                        }
                    }
                }
            });
            Ok(())
        }

        fn stop(&self) {
            self.stop.lock().unwrap().store(true, Ordering::Relaxed);
        }
    }

    /// The start of a real 1280×720 keyframe is all the feeder reads.
    fn picture(seq: u64) -> Vec<u8> {
        let mut data = vec![0, 0, 0, 1, 0x09, 0xf0];
        if seq.is_multiple_of(10) {
            // The parameter set of a 1280x720 picture.
            data.extend([
                0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0xda, 0x01, 0x40, 0x16, 0xec, 0x04, 0x40, 0, 0,
                3, 0, 0x40, 0, 0, 0x0c, 0x03, 0xc6, 0x0c, 0xa8,
            ]);
            data.extend([0, 0, 0, 1, 0x65, 1, 2, 3]);
        } else {
            data.extend([0, 0, 0, 1, 0x41, 1, 2, 3]);
        }
        data
    }

    fn quick_pace() -> Pace {
        Pace {
            late: Duration::from_millis(100),
            late_for: Duration::from_millis(400),
            far_behind: Duration::from_secs(5),
            same_fall: Duration::from_millis(100),
            twice_within: Duration::from_secs(3),
            again_after: Duration::from_millis(1500),
            longest_wait: Duration::from_secs(60),
            forget_after: Duration::from_secs(60),
        }
    }

    /// Feeds pictures every 10 ms until the state is as wanted, for at most 20 seconds.
    fn feed_until(
        transcoder: &Transcoder,
        link: &TranscodeLink,
        seq: &mut u64,
        what: &str,
        wanted: impl Fn(&TranscodeState) -> bool,
    ) {
        let start = Instant::now();
        while !wanted(&transcoder.state()) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "{what}: {:?}",
                transcoder.state()
            );
            let data = picture(*seq);
            let _ = link.tap.try_send(TapFrame {
                seq: *seq,
                keyframe: is_keyframe(&data),
                data: data.into(),
                time: MediaTime::from_90khz(*seq * 900),
                network_time: Instant::now(),
            });
            *seq += 1;
            while link.made.try_recv().is_ok() {}
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn heights(layers: &[ServerLayer]) -> Vec<u32> {
        layers.iter().map(|layer| layer.height).collect()
    }

    fn scratch(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("syrnyk-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        base
    }

    /// В-706: a computer that cannot make every quality makes the lighter ones well, says which it
    /// left out, and tries again when it may have become free.
    #[test]
    fn a_slow_computer_leaves_the_heaviest_layer_out_and_tries_it_again_later() {
        let base = scratch("ease");
        // Ten milliseconds a picture are there; two layers take twelve.
        let encoder = SlowEncoder::new(&base, Duration::from_millis(6), 8);
        let launcher: Arc<dyn Launcher> = encoder.clone();
        let (transcoder, link) = Transcoder::start_at_pace(
            &base,
            "libx264".into(),
            Vec::new(),
            false,
            launcher,
            quick_pace(),
        )
        .unwrap();
        let mut seq = 0;
        let made = |state: &TranscodeState, wanted: &[u32], left: &[u32]| match state {
            TranscodeState::Running {
                layers,
                left_out,
                few_sessions,
                ..
            } => heights(layers) == wanted && heights(left_out) == left && !few_sessions,
            _ => false,
        };
        feed_until(&transcoder, &link, &mut seq, "both layers", |state| {
            made(state, &[480, 240], &[])
        });
        feed_until(&transcoder, &link, &mut seq, "the lighter one", |state| {
            made(state, &[240], &[480])
        });
        // The computer has time again: the left out layer comes back.
        *encoder.cost.lock().unwrap() = Duration::from_millis(1);
        feed_until(&transcoder, &link, &mut seq, "both again", |state| {
            made(state, &[480, 240], &[])
        });
        let asked = encoder.asked();
        assert!(
            asked.starts_with(&[2, 1]) && asked.ends_with(&[2]),
            "{asked:?}"
        );
        drop(transcoder);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_computer_too_slow_for_any_layer_gives_them_all_up_and_says_so() {
        let base = scratch("too-slow");
        let encoder = SlowEncoder::new(&base, Duration::from_millis(25), 8);
        let launcher: Arc<dyn Launcher> = encoder.clone();
        let mut pace = quick_pace();
        pace.again_after = Duration::from_secs(30);
        let (transcoder, link) =
            Transcoder::start_at_pace(&base, "libx264".into(), Vec::new(), false, launcher, pace)
                .unwrap();
        feed_until(&transcoder, &link, &mut 0, "nothing is made", |state| {
            *state == TranscodeState::TooSlow { height: 720 }
        });
        assert_eq!(encoder.asked(), [2, 1]);
        drop(transcoder);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_card_with_few_encoding_sessions_makes_as_many_layers_as_it_can() {
        let base = scratch("sessions");
        let encoder = SlowEncoder::new(&base, Duration::from_millis(1), 1);
        let launcher: Arc<dyn Launcher> = encoder.clone();
        let (transcoder, link) = Transcoder::start(
            &base,
            "h264_nvenc".into(),
            [480, 360, 240]
                .map(|height| ServerLayer { height, kbps: 0 })
                .to_vec(),
            false,
            launcher,
        )
        .unwrap();
        feed_until(&transcoder, &link, &mut 0, "one layer", |state| {
            matches!(state, TranscodeState::Running { layers, left_out, few_sessions: true, .. }
                if heights(layers) == [240] && heights(left_out) == [480, 360])
        });
        assert_eq!(encoder.asked(), [3, 2, 1]);
        drop(transcoder);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn passing_trouble_leaves_every_layer_and_a_new_broadcast_starts_afresh() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut ease = Ease::new(PACE);
        assert!(!ease.new_broadcast(at(0)));
        // Late, but not for long enough, then in time again.
        assert!(!ease.late(Duration::from_secs(1), at(1)));
        assert!(!ease.late(Duration::from_secs(1), at(8)));
        assert!(!ease.late(Duration::from_millis(100), at(9)));
        assert!(!ease.late(Duration::from_secs(1), at(10)));
        assert!(!ease.late(Duration::from_secs(1), at(17)));
        assert!(ease.late(Duration::from_secs(1), at(18)));
        assert!(
            ease.late(Duration::from_secs(3), at(18)),
            "far behind counts at once"
        );
        // One burst of skipped pictures is one fall; the next one much later is a first one again.
        assert_eq!(ease.fell_behind(at(18)), Fall::First);
        assert_eq!(ease.fell_behind(at(20)), Fall::Same);
        assert_eq!(ease.fell_behind(at(200)), Fall::First);
        assert_eq!(ease.fell_behind(at(210)), Fall::Again);
        // The left out layer waits ten minutes, the next one twenty.
        assert!(!ease.may_try_again(at(210 + 599)));
        assert!(ease.may_try_again(at(210 + 600)));
        assert!(!ease.may_try_again(at(210 + 601)));
        assert_eq!(ease.wait, Duration::from_secs(20 * 60));
        // Not while FFmpeg is late with what it makes.
        assert!(!ease.late(Duration::from_secs(1), at(5_000)));
        assert!(!ease.may_try_again(at(5_001)));
        // The same broadcast after a short break, and a new one after a long break.
        assert!(!ease.new_broadcast(at(300)));
        assert!(ease.new_broadcast(at(300 + 601)));
        assert_eq!(ease.wait, PACE.again_after);
    }

    /// How late the made pictures come when the computer is too slow for every layer. Not a check but
    /// a measurement: `SYRNYK_SLOW_FFMPEG` names a script that runs FFmpeg on a part of the processor,
    /// `SYRNYK_SLOW_SOURCE` an H.264 file with delimiters (30 pictures a second).
    #[test]
    #[ignore = "a measurement; see its description"]
    fn how_late_layers_come_on_a_slow_computer() {
        let ffmpeg = std::env::var("SYRNYK_SLOW_FFMPEG").unwrap();
        let source = std::env::var("SYRNYK_SLOW_SOURCE").unwrap();
        let base = std::env::temp_dir().join(format!("syrnyk-slow-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let pictures = AccessUnits::default().push(&std::fs::read(source).unwrap());
        let wanted: Vec<ServerLayer> = [720, 480, 360, 240]
            .map(|height| ServerLayer { height, kbps: 0 })
            .to_vec();
        let launcher = Arc::new(DirectLauncher::new(&ffmpeg, &base));
        // SYRNYK_SLOW_ALL=1 never leaves a layer out, to compare.
        let mut pace = PACE;
        if std::env::var("SYRNYK_SLOW_ALL").is_ok() {
            pace.twice_within = Duration::ZERO;
        }
        let (transcoder, link) =
            Transcoder::start_at_pace(&base, "libx264".into(), wanted, false, launcher, pace)
                .unwrap();
        let start = Instant::now();
        let mut lost = 0;
        let (mut second, mut latest, mut count) = (0, Duration::ZERO, 0);
        for seq in 0..30 * 60_u64 {
            let picture = &pictures[usize::try_from(seq).unwrap() % pictures.len()];
            let frame = TapFrame {
                seq,
                keyframe: is_keyframe(picture),
                data: picture.clone().into(),
                time: MediaTime::from_90khz(seq * 3_000),
                network_time: Instant::now(),
            };
            lost += u32::from(link.tap.try_send(frame).is_err());
            let next = start + Duration::from_millis((seq + 1) * 1000 / 30);
            while let Ok(made) = link
                .made
                .recv_timeout(next.saturating_duration_since(Instant::now()))
            {
                latest = latest.max(made.network_time.elapsed());
                count += 1;
            }
            if start.elapsed().as_secs() > second {
                second = start.elapsed().as_secs();
                println!(
                    "{second:2} s: {count:3} pictures, the latest by {:4} ms, lost {lost}, {}",
                    latest.as_millis(),
                    serde_json::to_string(&transcoder.state()).unwrap_or_default()
                );
                (latest, count) = (Duration::ZERO, 0);
            }
        }
        drop(transcoder);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The priority the system gives a process: field 19 of its `stat`, counted after its name.
    fn priority_of(process: &str) -> i32 {
        let stat = std::fs::read_to_string(format!("/proc/{process}/stat")).unwrap();
        let after_name = stat.rsplit_once(") ").unwrap().1;
        after_name.split(' ').nth(16).unwrap().parse().unwrap()
    }

    /// Three seconds of a 720p original, picture by picture, with a keyframe every second.
    fn original(ffmpeg: &str, base: &Path) -> Vec<Vec<u8>> {
        let source = base.join("source.h264");
        let made = Command::new(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg("testsrc2=size=1280x720:rate=30:duration=3")
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-profile:v",
                "baseline",
            ])
            .args([
                "-g",
                "30",
                "-bsf:v",
                "h264_metadata=aud=insert",
                "-f",
                "h264",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(made.success());
        let mut splitter = AccessUnits::default();
        let mut pictures = splitter.push(&std::fs::read(&source).unwrap());
        // The last picture has no delimiter after it.
        pictures.extend(splitter.push(&[0, 0, 0, 1, 0x09, 0xf0]));
        pictures
    }

    /// The relay keeps back what refers to a lost picture, so FFmpeg sees a hole closed by a
    /// keyframe: it still makes one picture for each, and the times stay right after the hole. With
    /// the pictures from 48 on it would make none of them until the keyframe at 60.
    #[test]
    fn a_hole_closed_by_a_keyframe_shifts_no_times() {
        let Ok(ffmpeg) = which_ffmpeg() else { return };
        let base = std::env::temp_dir().join(format!("syrnyk-hole-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let mut pictures: Vec<(u64, Vec<u8>)> = (0_u64..).zip(original(&ffmpeg, &base)).collect();
        pictures.retain(|(number, _)| !(45..60).contains(number));
        let launcher = Arc::new(DirectLauncher::new(&ffmpeg, &base));
        let layer = ServerLayer {
            height: 240,
            kbps: 350,
        };
        let (transcoder, link) =
            Transcoder::start(&base, "libx264".into(), vec![layer], false, launcher).unwrap();
        for (seq, (number, picture)) in (0_u64..).zip(&pictures) {
            link.tap
                .send(TapFrame {
                    seq,
                    keyframe: is_keyframe(picture),
                    data: picture.clone().into(),
                    time: MediaTime::from_90khz(number * 3_000),
                    network_time: Instant::now(),
                })
                .unwrap();
            thread::sleep(Duration::from_millis(33));
        }
        let mut times = Vec::new();
        while let Ok(frame) = link.made.recv_timeout(Duration::from_secs(2)) {
            times.push(frame.time);
        }
        drop(transcoder);
        let _ = std::fs::remove_dir_all(&base);
        let fed = pictures
            .iter()
            .map(|(number, _)| MediaTime::from_90khz(number * 3_000));
        // FFmpeg may still hold the last picture or two when the input stops.
        assert!(times.len() + 3 >= pictures.len(), "{} made", times.len());
        assert!(fed.take(times.len()).eq(times));
    }

    fn which_ffmpeg() -> Result<String, ()> {
        let found = Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .status();
        if found.is_ok_and(|status| status.success()) {
            Ok("ffmpeg".into())
        } else {
            Err(())
        }
    }

    #[test]
    fn pictures_shown_in_another_order_get_their_own_times() {
        let take = |fed: &[u64]| {
            let stamps: Stamps = Arc::default();
            for time in fed {
                let mut queue = stamps.lock().unwrap_or_else(PoisonError::into_inner);
                queue.push_back(Stamp {
                    time: MediaTime::from_90khz(*time),
                    network_time: Instant::now(),
                });
            }
            std::iter::from_fn(move || next_stamp(&stamps))
                .map(|stamp| stamp.time.numer())
                .collect::<Vec<_>>()
        };
        // I P B B P B B, as x264 sends them.
        assert_eq!(
            take(&[0, 9_000, 3_000, 6_000, 18_000, 12_000, 15_000]),
            [0, 3_000, 6_000, 9_000, 12_000, 15_000, 18_000]
        );
        // A new broadcast begins its time anew: that is no other order.
        assert_eq!(
            take(&[900_000, 903_000, 0, 3_000]),
            [900_000, 903_000, 0, 3_000]
        );
    }

    #[test]
    fn stamps_are_taken_strictly_in_turn_however_old() {
        let stamps: Stamps = Arc::default();
        let now = Instant::now();
        let stamp = |value: u64, age: Duration| Stamp {
            time: MediaTime::from_90khz(value),
            network_time: now.checked_sub(age).unwrap_or(now),
        };
        {
            let mut queue = stamps.lock().unwrap_or_else(PoisonError::into_inner);
            queue.push_back(stamp(1, Duration::from_secs(5)));
            queue.push_back(stamp(2, Duration::ZERO));
        }
        assert_eq!(
            next_stamp(&stamps).map(|s| s.time),
            Some(MediaTime::from_90khz(1))
        );
        assert_eq!(
            next_stamp(&stamps).map(|s| s.time),
            Some(MediaTime::from_90khz(2))
        );
        assert!(next_stamp(&stamps).is_none());
    }
}
