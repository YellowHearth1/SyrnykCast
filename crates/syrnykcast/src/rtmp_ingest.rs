//! Receiving the broadcast over RTMP, for OBS set up the old way, older OBS versions and other
//! programs that cannot send WHIP (ROADMAP «Прийом RTMP для старих налаштувань»).
//!
//! Off until the streamer turns it on, because it opens one more port. The address is
//! `rtmp://<site>:<port>/live` and the stream key is the same as for WHIP. One broadcaster at a
//! time; wrong keys count towards the same limit as WHIP. The media goes to the relay through
//! `syrnyk_media::rtmp::bridge`, so viewers, recordings and restreams see an ordinary broadcast.

use crate::app::{App, AppError};
use crate::crypto::{secrets_equal, sha256_hex};
use crate::server::STREAM_KEY;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use syrnyk_bridge::now_ms;
use syrnyk_media::rtmp::bridge::{self, Sound};
use syrnyk_media::rtmp::ingest;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Where the streamer's choice is kept.
const KEY: &str = "rtmp_ingest";
/// The usual RTMP port, which OBS assumes when the address names none.
pub const DEFAULT_PORT: u16 = 1935;
/// Opus bitrate for the sound; OBS's usual AAC is 160 kbit/s, and Opus at 128 sounds as good.
const SOUND_KBPS: u32 = 128;
/// Wrong keys from one address: as many as WHIP allows.
const TRIES: usize = 10;
const TRY_WINDOW_MS: u64 = 60_000;
/// Longest error text kept for the streamer.
const DETAIL_LIMIT: usize = 200;

/// The streamer's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IngestSettings {
    /// Whether the server listens for RTMP.
    pub enabled: bool,
    /// The TCP port.
    pub port: u16,
}

impl Default for IngestSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
        }
    }
}

/// What the RTMP door is doing, for the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Turned off.
    Off,
    /// Waiting for a broadcaster.
    Listening,
    /// A broadcaster is sending.
    Receiving,
    /// The port could not be opened.
    Failed,
}

/// The door's state and what the last broadcast showed.
#[derive(Debug, Clone, Serialize)]
pub struct IngestStatus {
    /// Current phase.
    pub phase: Phase,
    /// Why the port did not open, or how the last broadcast ended.
    pub detail: String,
    /// When the phase began.
    pub since_ms: i64,
    /// The current or last broadcast uses B-frames, which browsers play badly; OBS should turn
    /// them off.
    pub b_frames: bool,
}

impl Default for IngestStatus {
    fn default() -> Self {
        Self {
            phase: Phase::Off,
            detail: String::new(),
            since_ms: now_ms(),
            b_frames: false,
        }
    }
}

/// The running door, kept with the site.
#[derive(Debug, Default)]
pub struct IngestState {
    status: Arc<Mutex<IngestStatus>>,
    task: Mutex<Option<JoinHandle<()>>>,
    /// Set by the bridge the moment the broadcast shows B-frames.
    b_frames: AtomicBool,
}

impl IngestState {
    /// What the door is doing now.
    #[must_use]
    pub fn status(&self) -> IngestStatus {
        let mut status = self
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        status.b_frames = self.b_frames.load(Ordering::Relaxed);
        status
    }
}

fn set(status: &Mutex<IngestStatus>, phase: Phase, detail: &str) {
    let mut status = status.lock().unwrap_or_else(PoisonError::into_inner);
    status.phase = phase;
    status.detail = detail.chars().take(DETAIL_LIMIT).collect();
    status.since_ms = now_ms();
}

/// Why the settings were not saved; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// Ports below 1024 need the administrator's rights, which the server does not have.
    #[error("Порт — від 1024 до 65535; звичний для RTMP — 1935.")]
    Port,
}

/// The streamer's choice; off until they turn it on.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<IngestSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Checks and saves the choice, then opens or closes the port.
///
/// # Errors
/// `Ok(Err)` says what to fix; `Err` when the database fails.
pub async fn save_settings(
    app: &Arc<App>,
    actor: &str,
    settings: IngestSettings,
) -> Result<Result<(), SettingsError>, AppError> {
    if settings.port < 1024 {
        return Ok(Err(SettingsError::Port));
    }
    app.save_setting(KEY, &settings).await?;
    app.audit(
        actor,
        "rtmp_ingest_saved",
        if settings.enabled { "on" } else { "off" },
        &settings.port.to_string(),
    )
    .await?;
    apply(app).await?;
    Ok(Ok(()))
}

/// Opens the port as the settings say, closing what ran before.
///
/// # Errors
/// Fails when the database fails; a port that does not open shows in the status instead.
pub async fn apply(app: &Arc<App>) -> Result<(), AppError> {
    let settings = settings(app).await?;
    let state = &app.rtmp_ingest;
    if let Some(task) = state
        .task
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        task.abort();
    }
    if !settings.enabled {
        set(&state.status, Phase::Off, "");
        return Ok(());
    }
    let address = SocketAddr::from(([0, 0, 0, 0], settings.port));
    let listener = match TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            tracing::warn!(%error, port = settings.port, "the RTMP port did not open");
            set(&state.status, Phase::Failed, &error.to_string());
            return Ok(());
        }
    };
    set(&state.status, Phase::Listening, "");
    let task = tokio::spawn(listen(Arc::clone(app), listener));
    *state.task.lock().unwrap_or_else(PoisonError::into_inner) = Some(task);
    Ok(())
}

/// Takes one broadcaster at a time; anyone else who connects meanwhile is closed at once.
/// Stopping this task (the streamer closed the door) also stops the broadcast it received.
async fn listen(app: Arc<App>, listener: TcpListener) {
    let busy = Arc::new(tokio::sync::Mutex::new(()));
    let mut running = tokio::task::JoinSet::new();
    loop {
        while running.try_join_next().is_some() {}
        let Ok((socket, peer)) = listener.accept().await else {
            continue;
        };
        let Ok(guard) = Arc::clone(&busy).try_lock_owned() else {
            drop(socket);
            continue;
        };
        let app = Arc::clone(&app);
        running.spawn(async move {
            let _one_at_a_time = guard;
            receive(&app, socket, peer.ip()).await;
        });
    }
}

async fn receive(app: &Arc<App>, socket: tokio::net::TcpStream, ip: IpAddr) {
    let status = &app.rtmp_ingest.status;
    if !app.limiter.allow("whip", ip, TRIES, TRY_WINDOW_MS) {
        return;
    }
    let _ = socket.set_nodelay(true);
    let expected = match app.load_secret::<String>(STREAM_KEY.to_owned()).await {
        Ok(Some(key)) => sha256_hex(key.as_bytes()),
        _ => return,
    };
    let accepted = ingest::accept(socket, |key| {
        secrets_equal(&sha256_hex(key.as_bytes()), &expected)
    })
    .await;
    let session = match accepted {
        Ok(session) => session,
        Err(error) => {
            tracing::info!(%error, %ip, "an RTMP connection was refused");
            return;
        }
    };
    set(status, Phase::Receiving, "");
    tracing::info!(%ip, "a broadcast arrived over RTMP");
    let sound = Sound {
        ffmpeg: app.config.media.ffmpeg.clone(),
        kbps: SOUND_KBPS,
    };
    // B-frames show as soon as they arrive and stay noted until the next broadcast.
    let b_frames = &app.rtmp_ingest.b_frames;
    b_frames.store(false, Ordering::Relaxed);
    let ended = bridge::forward(session, &app.media, Some(&sound), Some(b_frames)).await;
    let detail = match &ended {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    };
    tracing::info!(%ip, ?ended, "the RTMP broadcast ended");
    set(status, Phase::Listening, &detail);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_is_closed_until_the_streamer_opens_it() {
        let settings = IngestSettings::default();
        assert!(!settings.enabled);
        assert_eq!(settings.port, 1935);
        let read: IngestSettings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(read.port, 1935);
    }
}
