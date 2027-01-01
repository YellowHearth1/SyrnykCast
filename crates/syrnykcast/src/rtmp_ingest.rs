//! Receiving the broadcast over RTMP, for OBS set up the old way, older OBS versions and other
//! programs that cannot send WHIP (ROADMAP «Прийом RTMP для старих налаштувань»).
//!
//! Off until the streamer turns it on, because it opens one more port. The address is
//! `rtmp://<site>:<port>/live` and the stream key is the same as for WHIP. One broadcaster at a
//! time, the newest with the key; wrong keys count towards the same limit as WHIP. The media goes to the relay through
//! `syrnyk_media::rtmp::bridge`, so viewers, recordings and restreams see an ordinary broadcast.
//!
//! RTMPS, the same over TLS, is a second door the streamer may open beside it or instead of it
//! (owner's decision of 25 December 2026): plain RTMP sends the stream key over the network in
//! the open. Its certificate is the site's own, as two PEM files in `<data_dir>/rtmps/`
//! (`fullchain.pem` and `privkey.pem`, the names Let's Encrypt gives them); a renewed file is read
//! again on the next connection.

use crate::app::{App, AppError};
use crate::crypto::{secrets_equal, sha256_hex};
use crate::server::STREAM_KEY;
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;
use syrnyk_bridge::now_ms;
use syrnyk_media::rtmp::TlsAcceptor;
use syrnyk_media::rtmp::bridge::{self, Sound};
use syrnyk_media::rtmp::ingest;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Where the streamer's choice is kept.
const KEY: &str = "rtmp_ingest";
/// The usual RTMP port, which OBS assumes when the address names none.
pub const DEFAULT_PORT: u16 = 1935;
/// The RTMPS port the panel suggests. RTMPS usually runs on 443, but the server does not have the
/// administrator's rights a port below 1024 needs, and 443 is the site's own.
pub const DEFAULT_TLS_PORT: u16 = 1936;
/// The certificate files of the RTMPS door, inside the data directory.
pub const CERTIFICATE_FOLDER: &str = "rtmps";
const CERTIFICATE_FILE: &str = "fullchain.pem";
const KEY_FILE: &str = "privkey.pem";
/// Opus bitrate for the sound; OBS's usual AAC is 160 kbit/s, and Opus at 128 sounds as good.
const SOUND_KBPS: u32 = 128;
/// Wrong keys from one address: as many as WHIP allows.
const TRIES: usize = 10;
const TRY_WINDOW_MS: u64 = 60_000;
/// Connections that may be showing their key at the same time.
const MAX_WAITING: usize = 8;
/// Time a connection has from its first byte to `publish` with the right key; OBS needs well
/// under a second.
const HANDSHAKE_TIME: std::time::Duration = std::time::Duration::from_secs(15);
/// Longest error text kept for the streamer.
const DETAIL_LIMIT: usize = 200;

/// The streamer's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IngestSettings {
    /// Whether the server listens for plain RTMP.
    pub enabled: bool,
    /// The TCP port of plain RTMP.
    pub port: u16,
    /// Whether the server listens for RTMPS.
    pub tls: bool,
    /// The TCP port of RTMPS.
    pub tls_port: u16,
}

impl Default for IngestSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
            tls: false,
            tls_port: DEFAULT_TLS_PORT,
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
    tls_status: Arc<Mutex<IngestStatus>>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    /// The RTMPS certificate as last read, with the times its files were changed.
    certificate: Mutex<Option<Certificate>>,
    /// Set by the bridge the moment the broadcast shows B-frames.
    b_frames: AtomicBool,
    /// Ends the broadcasts that came with the key before the last change.
    key_changed: tokio::sync::Notify,
}

impl IngestState {
    /// The stream key was changed: whoever came in with the old one is sent away.
    pub fn key_changed(&self) {
        self.key_changed.notify_waiters();
    }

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

    /// What the RTMPS door is doing now.
    #[must_use]
    pub fn tls_status(&self) -> IngestStatus {
        let mut status = self
            .tls_status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        status.b_frames = self.b_frames.load(Ordering::Relaxed);
        status
    }
}

/// When the certificate and key files were last changed.
type Stamp = (SystemTime, SystemTime);

/// The certificate as last read.
struct Certificate(Stamp, TlsAcceptor);

impl std::fmt::Debug for Certificate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Certificate")
    }
}

/// The RTMPS certificate, read again whenever one of its files changed (a renewal).
fn certificate(app: &App) -> Result<TlsAcceptor, String> {
    let folder: PathBuf = app.config.data_dir.join(CERTIFICATE_FOLDER);
    let (chain_path, key_path) = (folder.join(CERTIFICATE_FILE), folder.join(KEY_FILE));
    let changed = |path: &PathBuf| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .map_err(|_| {
                format!(
                    "немає файлів сертифіката: покладіть {CERTIFICATE_FILE} і {KEY_FILE} у теку {}",
                    folder.display()
                )
            })
    };
    let stamp = (changed(&chain_path)?, changed(&key_path)?);
    let mut cached = app
        .rtmp_ingest
        .certificate
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(Certificate(known, acceptor)) = cached.as_ref()
        && *known == stamp
    {
        return Ok(acceptor.clone());
    }
    let read = |path: &PathBuf| std::fs::read(path).map_err(|error| error.to_string());
    let acceptor = syrnyk_media::rtmp::tls_acceptor(&read(&chain_path)?, &read(&key_path)?)
        .map_err(|error| format!("сертифікат не підходить: {error}"))?;
    *cached = Some(Certificate(stamp, acceptor.clone()));
    Ok(acceptor)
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
    /// Both doors cannot share one port.
    #[error("RTMP і RTMPS мають бути на різних портах.")]
    SamePort,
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
    if settings.port < 1024 || settings.tls_port < 1024 {
        return Ok(Err(SettingsError::Port));
    }
    if settings.enabled && settings.tls && settings.port == settings.tls_port {
        return Ok(Err(SettingsError::SamePort));
    }
    app.save_setting(KEY, &settings).await?;
    app.audit(
        actor,
        "rtmp_ingest_saved",
        match (settings.enabled, settings.tls) {
            (true, true) => "rtmp+rtmps",
            (true, false) => "rtmp",
            (false, true) => "rtmps",
            (false, false) => "off",
        },
        &format!("{} {}", settings.port, settings.tls_port),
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
    for task in state
        .tasks
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .drain(..)
    {
        task.abort();
    }
    // One broadcast at a time, whichever door it came through.
    let latest = Arc::new(tokio::sync::watch::channel(0_u64).0);
    for (open, port, door, status) in [
        (settings.enabled, settings.port, Door::Plain, &state.status),
        (
            settings.tls,
            settings.tls_port,
            Door::Tls,
            &state.tls_status,
        ),
    ] {
        if !open {
            set(status, Phase::Off, "");
            continue;
        }
        if door == Door::Tls
            && let Err(error) = certificate(app)
        {
            tracing::warn!(%error, "the RTMPS certificate could not be read");
            set(status, Phase::Failed, &error);
            continue;
        }
        // One socket takes IPv6 and IPv4 alike; a system without IPv6 gets IPv4 alone.
        let everywhere = SocketAddr::from((Ipv6Addr::UNSPECIFIED, port));
        let listener = match TcpListener::bind(everywhere).await {
            Ok(listener) => Ok(listener),
            Err(_) => TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port))).await,
        };
        let listener = match listener {
            Ok(listener) => listener,
            Err(error) => {
                tracing::warn!(%error, port, "the RTMP port did not open");
                set(status, Phase::Failed, &error.to_string());
                continue;
            }
        };
        set(status, Phase::Listening, "");
        let task = tokio::spawn(listen(Arc::clone(app), listener, door, Arc::clone(&latest)));
        state
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(task);
    }
    Ok(())
}

/// Which door a connection came through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Door {
    Plain,
    Tls,
}

/// The pause after a connection that could not be taken.
const ACCEPT_PAUSE: std::time::Duration = std::time::Duration::from_millis(200);

/// The next connection that `accept` gives. Out of file descriptors, `accept` fails at once and
/// again: without a pause the loop would take a whole processor core.
async fn next_connection<T, F>(mut accept: impl FnMut() -> F) -> T
where
    F: Future<Output = std::io::Result<T>>,
{
    loop {
        match accept().await {
            Ok(accepted) => return accepted,
            Err(error) => {
                tracing::warn!(%error, "a broadcaster's connection could not be taken");
                tokio::time::sleep(ACCEPT_PAUSE).await;
            }
        }
    }
}

/// Takes the broadcaster. Connections that have not shown the key yet get a few places and a
/// short time, so nobody without the key can hold the door shut; a connection with the right key
/// replaces the broadcast that runs, as WHIP does, so OBS reconnecting after a dropped network
/// does not wait for the old connection to time out. Stopping this task (the streamer closed the
/// door) also stops the broadcast.
async fn listen(
    app: Arc<App>,
    listener: TcpListener,
    door: Door,
    latest: Arc<tokio::sync::watch::Sender<u64>>,
) {
    let waiting = Arc::new(tokio::sync::Semaphore::new(MAX_WAITING));
    let mut running = tokio::task::JoinSet::new();
    loop {
        while running.try_join_next().is_some() {}
        let (socket, peer) = next_connection(|| listener.accept()).await;
        let Ok(place) = Arc::clone(&waiting).try_acquire_owned() else {
            drop(socket);
            continue;
        };
        let app = Arc::clone(&app);
        let latest = Arc::clone(&latest);
        running.spawn(async move {
            let ip = peer.ip().to_canonical();
            // Counted before any work, a TLS handshake included.
            if !app.limiter.allow("whip", ip, TRIES, TRY_WINDOW_MS) {
                return;
            }
            let _ = socket.set_nodelay(true);
            match door {
                Door::Plain => receive(&app, socket, place, &latest, door).await,
                Door::Tls => {
                    let acceptor = match certificate(&app) {
                        Ok(acceptor) => acceptor,
                        Err(error) => {
                            set(&app.rtmp_ingest.tls_status, Phase::Failed, &error);
                            return;
                        }
                    };
                    match tokio::time::timeout(HANDSHAKE_TIME, acceptor.accept(socket)).await {
                        Ok(Ok(stream)) => receive(&app, stream, place, &latest, door).await,
                        Ok(Err(error)) => {
                            tracing::info!(%error, "an RTMPS connection failed its TLS handshake");
                        }
                        Err(_) => tracing::info!("an RTMPS connection did not finish TLS in time"),
                    }
                }
            }
        });
    }
}

async fn receive<S>(
    app: &Arc<App>,
    socket: S,
    place: tokio::sync::OwnedSemaphorePermit,
    latest: &tokio::sync::watch::Sender<u64>,
    door: Door,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let status = match door {
        Door::Plain => &app.rtmp_ingest.status,
        Door::Tls => &app.rtmp_ingest.tls_status,
    };
    // Listened to before the key is read, so a change right after it is not missed.
    let mut key_changed = std::pin::pin!(app.rtmp_ingest.key_changed.notified());
    key_changed.as_mut().enable();
    let expected = match app.load_secret::<String>(STREAM_KEY.to_owned()).await {
        Ok(Some(key)) => sha256_hex(key.as_bytes()),
        _ => return,
    };
    let accepted = tokio::time::timeout(
        HANDSHAKE_TIME,
        ingest::accept(socket, |key| {
            secrets_equal(&sha256_hex(key.as_bytes()), &expected)
        }),
    )
    .await;
    drop(place);
    let session = match accepted {
        Ok(Ok(session)) => session,
        Ok(Err(error)) => {
            tracing::info!(%error, "an RTMP connection was refused");
            return;
        }
        Err(_) => {
            tracing::info!("an RTMP connection did not show the key in time");
            return;
        }
    };
    // This broadcast's turn; any earlier one ends.
    let mut turn = 0;
    latest.send_modify(|latest| {
        *latest += 1;
        turn = *latest;
    });
    let mut replaced = latest.subscribe();
    set(status, Phase::Receiving, "");
    // A broadcast that came through the other door has just been replaced.
    let other = match door {
        Door::Plain => &app.rtmp_ingest.tls_status,
        Door::Tls => &app.rtmp_ingest.status,
    };
    {
        let mut other = other.lock().unwrap_or_else(PoisonError::into_inner);
        if other.phase == Phase::Receiving {
            other.phase = Phase::Listening;
            other.since_ms = now_ms();
        }
    }
    tracing::info!(tls = door == Door::Tls, "a broadcast arrived over RTMP");
    let sound = Sound {
        ffmpeg: app.config.media.ffmpeg.clone(),
        kbps: SOUND_KBPS,
    };
    // B-frames show as soon as they arrive and stay noted until the next broadcast.
    let b_frames = &app.rtmp_ingest.b_frames;
    b_frames.store(false, Ordering::Relaxed);
    let ended = tokio::select! {
        ended = bridge::forward(session, &app.media, Some(&sound), Some(b_frames)) => ended,
        _ = replaced.wait_for(|latest| *latest != turn) => {
            tracing::info!("a new RTMP connection with the key took over the broadcast");
            return;
        }
        () = key_changed => {
            tracing::info!("the stream key was changed, so this RTMP broadcast ended");
            if *latest.borrow() == turn {
                set(status, Phase::Listening, "");
            }
            return;
        }
    };
    if ended.as_ref().is_ok_and(|ended| ended.finished) {
        app.broadcast.stopped_by_streamer();
    }
    let detail = match &ended {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    };
    tracing::info!(?ended, "the RTMP broadcast ended");
    if *latest.borrow() == turn {
        set(status, Phase::Listening, &detail);
    }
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

    #[tokio::test(start_paused = true)]
    async fn a_door_that_cannot_open_waits_instead_of_spinning() {
        let tries = std::cell::Cell::new(0_u32);
        let started = tokio::time::Instant::now();
        let taken = next_connection(|| {
            tries.set(tries.get() + 1);
            let open = tries.get() > 50;
            async move {
                if open {
                    Ok("OBS")
                } else {
                    Err(std::io::Error::other("too many open files"))
                }
            }
        })
        .await;
        assert_eq!(taken, "OBS");
        assert_eq!(started.elapsed(), ACCEPT_PAUSE * 50);
    }
}
