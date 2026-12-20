//! Who makes the qualities viewers choose from (requirement В-482).
//!
//! By default the computer with OBS encodes every quality (simulcast) and the server only passes
//! them on: a weak server without a graphics card (a cheap VPS) spends almost
//! nothing on video. When the streamer's own computer is the weak one, the server can do it instead: OBS
//! sends one quality and the server makes two lighter ones with FFmpeg
//! (`syrnyk_media::transcode`). FFmpeg runs in the encoder helper, which alone may reach the
//! graphics card; without the helper it runs here, with the processor's `libx264`.

use crate::app::{App, AppError};
use crate::probe_helper::ProbeRequest;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use syrnyk_media::relay::{WANTED_SOCKET_BUFFER, needed_buffer};
use syrnyk_media::transcode::{
    DirectLauncher, H264_ENCODERS, LADDER, LAYER_KBPS, Launcher, SERVER_RIDS, ServerLayer,
    TranscodeJob, TranscodeState, Transcoder,
};

/// Settings key of [`VideoProcessing`].
const KEY: &str = "video_processing";
/// The encoder that needs no graphics card.
const PROCESSOR_ENCODER: &str = "libx264";

/// The streamer's choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoProcessing {
    /// The server makes the lighter qualities; off means OBS sends them all.
    pub server_layers: bool,
    /// `auto` or one of [`H264_ENCODERS`].
    pub encoder: String,
    /// The qualities the server makes, with bitrates in kbit/s (0 picks one by the height): the
    /// streamer's own set (requirements В-488 and В-490). Empty
    /// lets the server pick two by the original's height.
    pub layers: Vec<ServerLayer>,
}

impl Default for VideoProcessing {
    /// OBS makes the qualities: the server's own load stays near zero (В-482…В-485).
    fn default() -> Self {
        Self {
            server_layers: false,
            encoder: "auto".into(),
            layers: Vec::new(),
        }
    }
}

impl VideoProcessing {
    /// True for `auto` or a known H.264 encoder, and at most four distinct heights of the
    /// ladder with sane bitrates.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let mut heights: Vec<u32> = self.layers.iter().map(|layer| layer.height).collect();
        heights.sort_unstable();
        heights.dedup();
        (self.encoder == "auto" || H264_ENCODERS.contains(&self.encoder.as_str()))
            && self.layers.len() <= SERVER_RIDS.len()
            && heights.len() == self.layers.len()
            && self.layers.iter().all(|layer| {
                LADDER.iter().any(|(height, _)| *height == layer.height)
                    && (layer.kbps == 0 || LAYER_KBPS.contains(&layer.kbps))
            })
    }
}

/// What the panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProcessingView {
    /// The streamer's choice.
    pub settings: VideoProcessing,
    /// The encoder in use, when the server makes layers.
    pub encoder: Option<String>,
    /// What the transcoder is doing.
    pub state: TranscodeState,
    /// Heights the server can make, with their default bitrates, strongest first.
    pub ladder: Vec<ServerLayer>,
    /// The media socket's buffers and what the broadcast needs (В-493, В-494).
    pub network: NetworkView,
    /// The FFmpeg the server runs, for «Вручну» (В-757).
    pub ffmpeg: String,
}

/// Whether the system's network buffers suit the broadcast's bitrate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkView {
    /// Usable receive buffer the system granted, in bytes.
    pub receive: usize,
    /// What the relay asks for, in bytes.
    pub wanted: usize,
    /// Bitrate of the strongest quality now, 0 when not live.
    pub strongest_kbps: u32,
    /// Receive buffer that bitrate needs, in bytes.
    pub needed: usize,
    /// The highest bitrate the granted buffer takes, in kbit/s.
    pub fits_kbps: u32,
}

/// The running transcoder, if the server makes layers.
#[derive(Default)]
pub struct TranscodeControl {
    running: Mutex<Option<(Transcoder, String)>>,
}

/// Folder of the transcoder's pipes inside the data folder.
#[must_use]
pub fn transcode_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("transcode")
}

/// The streamer's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<VideoProcessing, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Starts FFmpeg in the encoder helper; it may run while this process is isolated from the
/// graphics card.
struct HelperLauncher {
    app: Weak<App>,
    runtime: tokio::runtime::Handle,
    /// Run of the FFmpeg this launcher started, so a late stop never ends a newer one.
    run: Mutex<Option<u64>>,
}

impl Launcher for HelperLauncher {
    fn start(&self, job: &TranscodeJob) -> Result<(), String> {
        let app = self.app.upgrade().ok_or("the server is stopping")?;
        *self.run.lock().unwrap_or_else(PoisonError::into_inner) = Some(job.run);
        let request = ProbeRequest::TranscodeStart { job: job.clone() };
        // Called from the transcoder's own thread, never from the async runtime.
        let answer = self.runtime.block_on(async {
            match app.probe.get() {
                Some(helper) => helper.request(&request).await,
                None => None,
            }
        });
        match answer {
            Some(value) if value["ok"] == true => Ok(()),
            Some(value) => Err(value["error"]
                .as_str()
                .unwrap_or("FFmpeg did not start")
                .to_owned()),
            None => Err("the encoder helper did not answer".to_owned()),
        }
    }

    fn stop(&self) {
        let Some(run) = self
            .run
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let stop = async move {
            if let Some(helper) = app.probe.get() {
                helper.request(&ProbeRequest::TranscodeStop { run }).await;
            }
        };
        if tokio::runtime::Handle::try_current().is_ok() {
            // From async code (new settings): the next transcoder has a run number of its own,
            // so this stop can arrive late without harm.
            self.runtime.spawn(stop);
        } else {
            // From the transcoder's own thread, which may start FFmpeg again with the same run
            // number right after: the stop must be done first.
            self.runtime.block_on(stop);
        }
    }
}

/// The encoder to use: the chosen one, or for `auto` the first H.264 encoder that worked in the
/// helper's test, graphics cards first. The flag says whether NVENC may also decode and scale on
/// the card, which the helper's test of `scale_cuda` decides (requirement В-515).
async fn pick_encoder(app: &App, choice: &str) -> (String, bool) {
    // Only NVENC has a path that stays on the card; other choices need no test.
    if choice != "auto" && choice != "h264_nvenc" {
        return (choice.to_owned(), false);
    }
    let Some(helper) = app.probe.get() else {
        let fallback = if choice == "auto" {
            PROCESSOR_ENCODER
        } else {
            choice
        };
        return (fallback.to_owned(), false);
    };
    let report = helper.request(&ProbeRequest::Detect).await;
    let gpu_scaling = report
        .as_ref()
        .is_some_and(|report| report["gpu_scaling"] == true);
    if choice != "auto" {
        return (choice.to_owned(), gpu_scaling);
    }
    let working: Vec<String> = report
        .as_ref()
        .and_then(|report| report["encoders"].as_array())
        .map(|encoders| {
            encoders
                .iter()
                .filter(|encoder| encoder["works"] == true)
                .filter_map(|encoder| encoder["name"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let encoder = H264_ENCODERS
        .iter()
        .find(|name| working.iter().any(|found| found == *name))
        .map_or_else(|| PROCESSOR_ENCODER.to_owned(), |name| (*name).to_owned());
    let gpu = gpu_scaling && encoder == "h264_nvenc";
    (encoder, gpu)
}

/// Starts or stops the server-made layers according to the settings.
///
/// # Errors
/// Fails when the settings cannot be read or the transcoder thread cannot start.
pub async fn apply(app: &Arc<App>) -> Result<(), AppError> {
    let settings = settings(app).await?;
    // Stop first: the relay forgets the old layers before new ones come.
    app.media.set_transcoder(None);
    app.transcoding
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if !settings.server_layers {
        return Ok(());
    }
    let (encoder, gpu) = pick_encoder(app, &settings.encoder).await;
    let base = transcode_dir(&app.config.data_dir);
    let launcher: Arc<dyn Launcher> = if app.probe.get().is_some() {
        Arc::new(HelperLauncher {
            app: Arc::downgrade(app),
            runtime: tokio::runtime::Handle::current(),
            run: Mutex::new(None),
        })
    } else {
        Arc::new(DirectLauncher::new(&app.config.media.ffmpeg, &base))
    };
    let (transcoder, link) = Transcoder::start(
        &base,
        encoder.clone(),
        settings.layers.clone(),
        gpu,
        launcher,
    )?;
    app.media.set_transcoder(Some(link));
    *app.transcoding
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some((transcoder, encoder));
    Ok(())
}

/// Stores the streamer's choice and applies it.
///
/// # Errors
/// Fails when the database fails or the transcoder cannot start.
pub async fn save(app: &Arc<App>, value: &VideoProcessing) -> Result<(), AppError> {
    app.save_setting(KEY, value).await?;
    apply(app).await
}

/// The choice, the encoder in use and what the transcoder is doing.
///
/// # Errors
/// Fails when the database fails.
pub async fn view(app: &App) -> Result<ProcessingView, AppError> {
    let settings = settings(app).await?;
    let running = app
        .transcoding
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let (state, encoder) = match running.as_ref() {
        Some((transcoder, encoder)) => (transcoder.state(), Some(encoder.clone())),
        None => (TranscodeState::Waiting, None),
    };
    let buffers = app.media.socket_buffers();
    let strongest_kbps = app
        .media
        .status()
        .borrow()
        .layers
        .iter()
        .map(|layer| layer.kbps)
        .max()
        .unwrap_or(0);
    let network = NetworkView {
        receive: buffers.receive,
        wanted: WANTED_SOCKET_BUFFER,
        strongest_kbps,
        needed: needed_buffer(strongest_kbps),
        fits_kbps: u32::try_from(buffers.receive * 4 * 8 / 1000).unwrap_or(u32::MAX),
    };
    Ok(ProcessingView {
        settings,
        encoder,
        state,
        network,
        ffmpeg: app.config.media.ffmpeg.clone(),
        ladder: LADDER
            .iter()
            .map(|&(height, kbps)| ServerLayer { height, kbps })
            .collect(),
    })
}
