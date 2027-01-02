//! Builds the application and runs it.

use crate::app::{App, AppError, RateLimiter, event_channel};
use crate::config::Config;
use crate::crypto::{CryptoError, SecretBox, random_id, random_token};
use crate::db::{Db, DbError};
use crate::netguard::GuardedClient;
use crate::oauth::Endpoints;
use crate::owner_link::SETUP_FILE;
use crate::settings::SiteSettings;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use syrnyk_core::filter::{RuleSet, WordRule};
use syrnyk_media::{MediaRelay, RelayConfig, RelayError};
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

/// Secret key name of the stream key.
pub const STREAM_KEY: &str = "stream_key";
/// How often expired rate-limit entries are forgotten.
const CLEANUP_INTERVAL: Duration = Duration::from_secs(600);

/// The server could not start.
#[derive(Debug, Error)]
pub enum StartError {
    /// Filesystem problem.
    #[error("файлова помилка: {0}")]
    Io(#[from] std::io::Error),
    /// Database problem.
    #[error(transparent)]
    Db(#[from] DbError),
    /// Key problem.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    /// Application data problem.
    #[error(transparent)]
    App(#[from] AppError),
    /// Media port problem.
    #[error(transparent)]
    Media(#[from] RelayError),
    /// HTTP client problem.
    #[error("не вдалося запустити HTTP-клієнт: {0}")]
    Http(#[from] reqwest::Error),
    /// Video listens on the address of the tunnel to the owner's VPS, and the tunnel is down.
    #[error(
        "тунель до VPS не піднято, тож порт відео не відкрити: виконайте команду, яку показав майстер для цього комп'ютера (sudo sh …/install-home.sh), або sudo wg-quick up wg-syrnyk"
    )]
    VpsTunnelDown,
}

/// Finds the address other computers can reach, when the owner did not set one.
fn detect_announce(bind: SocketAddr) -> SocketAddr {
    if !bind.ip().is_unspecified() {
        return bind;
    }
    // Connecting a UDP socket sends nothing; it only asks the OS which interface would be used.
    let local = UdpSocket::bind(("0.0.0.0", 0))
        .and_then(|socket| socket.connect(("192.0.2.1", 9)).map(|()| socket))
        .and_then(|socket| socket.local_addr())
        .map_or(IpAddr::from([127, 0, 0, 1]), |address| address.ip());
    SocketAddr::new(local, bind.port())
}

/// Uses the configured address when it resolves, and the detected local one otherwise.
fn announce_address(config: &Config) -> SocketAddr {
    let configured = config.media.announce.as_deref().and_then(|host| {
        let mut addresses = host.to_socket_addrs().ok()?;
        addresses.find(SocketAddr::is_ipv4)
    });
    configured.unwrap_or_else(|| detect_announce(config.media.udp_bind))
}

fn write_private_file(path: &Path, content: &str) -> Result<(), std::io::Error> {
    let _ = std::fs::remove_file(path);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(content.as_bytes())
}

/// Parts that are started separately from the shared state.
pub struct Background {
    webhook_jobs: mpsc::Receiver<crate::webhooks::Job>,
    link_jobs: mpsc::Receiver<String>,
}

/// Creates the application state.
///
/// # Errors
/// Fails when storage, keys or the media port cannot be prepared.
pub async fn build(
    config: Config,
    endpoints: Endpoints,
) -> Result<(Arc<App>, Background), StartError> {
    std::fs::create_dir_all(&config.data_dir)?;
    std::fs::set_permissions(&config.data_dir, std::fs::Permissions::from_mode(0o700))?;
    let db = Db::open(&config.data_dir.join("syrnykcast.db"))?;
    db.run(|db| crate::people::seed_roles(db)).await?;
    let secrets = SecretBox::load_or_create(&config.data_dir.join("secret.key"))?;
    if crate::vps_relay::in_use(&config) && !crate::vps_relay::tunnel_is_up() {
        return Err(StartError::VpsTunnelDown);
    }
    let mut announce = announce_address(&config);
    // With dynamic DNS the name may still point at an address the provider took back while the
    // server was off; the current outside address is the one viewers can reach.
    if let Some(current) = crate::dyndns::startup_announce(&config).await {
        announce.set_ip(IpAddr::V4(current));
    }
    let media = MediaRelay::start(RelayConfig {
        bind: config.media.udp_bind,
        announce,
        announce_local: config.media.announce_local,
        max_viewers: config.media.max_viewers,
    })?;
    let http = reqwest::Client::builder().timeout(Duration::from_secs(15));
    // A connection from before a break of the line, or one that lost its other end, gives way to
    // a new one while the request still has time. `reqwest` offers this only on these systems.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let http = http.tcp_user_timeout(Duration::from_secs(10));
    let http = http
        // Shared among the addresses of a service, so one that is down leaves time for the next.
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("SyrnykCast/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let (webhook_queue, webhook_jobs) = mpsc::channel(crate::webhooks::QUEUE_SIZE);
    let (link_queue, link_jobs) = mpsc::channel(crate::link_previews::QUEUE_SIZE);
    let app = Arc::new(App {
        config,
        db,
        secrets,
        events: event_channel(),
        rights_changed: crate::sessions::change_channel(),
        settings: RwLock::new(Arc::new(SiteSettings::default())),
        rules: RwLock::new(Arc::new(RuleSet::default_rules().map_err(AppError::from)?)),
        media,
        bridge: RwLock::new(None),
        bridge_task: Mutex::new(None),
        bridge_turn: tokio::sync::Mutex::new(()),
        limiter: RateLimiter::new()?,
        http,
        guarded: GuardedClient::new()?,
        media_sessions: Mutex::new(HashMap::new()),
        directory: Mutex::new(crate::directory::DirectoryStatus::default()),
        chat_limits: Mutex::new(HashMap::new()),
        backup_turn: tokio::sync::Mutex::new(()),
        started_at: syrnyk_bridge::now_ms(),
        health: crate::server_health::Health::default(),
        live_frame: crate::live_frame::FrameCache::default(),
        broadcast: crate::lifecycle::BroadcastState::default(),
        rehearsal: crate::rehearsal::Rehearsal::default(),
        obs_door: crate::obs_door::ObsDoor::default(),
        obs_pages: crate::obs_pages::ObsPages::default(),
        uploaded_today: Mutex::new(HashMap::new()),
        chat_sockets: Mutex::new((0, HashMap::new())),
        ratings_cache: tokio::sync::Mutex::new(HashMap::new()),
        friend_shoutouts: Mutex::default(),
        link_codes: Mutex::default(),
        webhook_queue,
        link_queue,
        connections: Mutex::new(HashMap::new()),
        endpoints,
        probe: std::sync::OnceLock::new(),
        second_factor: tokio::sync::Mutex::new(crate::security::AttemptGuard::default()),
        setup_code: Mutex::new(None),
        games: crate::games::GameState::default(),
        watchers: Mutex::new(HashMap::new()),
        chat_activity: Mutex::new(std::collections::HashSet::new()),
        own_bots: Mutex::new(HashMap::new()),
        pairings: crate::app_pairing::Pairings::default(),
        device_links: crate::twitch_device::DeviceLinks::default(),
        donatello: crate::donatello::DonatelloState::default(),
        monobank: crate::monobank::MonobankState::default(),
        fluxer: crate::fluxer_community::FluxerState::default(),
        privatbank: crate::privatbank::PrivatState::default(),
        nudity: crate::nudity::NudityState::default(),
        transcoding: crate::transcoding::TranscodeControl::default(),
        restreaming: crate::restreaming::RestreamControl::default(),
        recordings: crate::recordings::RecordingControl::default(),
        request_player_seen: std::sync::atomic::AtomicI64::new(0),
        geo: crate::geo::GeoState::default(),
        follow_thanks: crate::follow_thanks::FollowThanksState::default(),
        tunnel: crate::tunnel::TunnelState::default(),
        rtmp_ingest: crate::rtmp_ingest::IngestState::default(),
        dyndns: crate::dyndns::DyndnsState::default(),
    });
    load_stored_state(&app).await?;
    prepare_first_run(&app).await?;
    Ok((
        app,
        Background {
            webhook_jobs,
            link_jobs,
        },
    ))
}

async fn load_stored_state(app: &Arc<App>) -> Result<(), AppError> {
    if let Some(mut site) = app.load_setting::<SiteSettings>("site").await? {
        // Saving already cleans the settings; cleaning again on start keeps a value written by an
        // older version or by hand out of the style sheets and pages built from them.
        site.adopt_new_defaults();
        site.sanitize();
        *app.settings
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(site);
    } else if crate::chat_keeping::has_old_chat(app).await? {
        // A site that never saved its settings but already has a chat keeps it until its
        // streamer chooses, the same as one whose settings predate the choice.
        let site = SiteSettings {
            chat_keep_days: None,
            ..SiteSettings::default()
        };
        *app.settings
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(site);
    }
    if let Some(rules) = app.load_setting::<Vec<WordRule>>("rules").await? {
        let compiled = RuleSet::new(rules)?;
        *app.rules
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::new(compiled);
    }
    crate::games::load_stored(app).await?;
    if app
        .load_secret::<String>(STREAM_KEY.to_owned())
        .await?
        .is_none()
    {
        app.save_secret(STREAM_KEY.to_owned(), &random_token()?)
            .await?;
    }
    crate::rehearsal::load(app).await?;
    crate::lifecycle::close_stale_records(app).await
}

async fn prepare_first_run(app: &Arc<App>) -> Result<(), StartError> {
    let path = app.config.data_dir.join(SETUP_FILE);
    if crate::people::owner_exists(app).await? {
        let _ = std::fs::remove_file(path);
        return Ok(());
    }
    let code = random_id()?;
    // The line break matters: without it shells such as zsh print a `%` after the code, and people
    // copy that sign along with it.
    write_private_file(&path, &format!("{code}\n"))?;
    tracing::info!(file = %path.display(), url = ?app.config.local_url(), "first start: open /setup on this computer and enter the code stored in this file");
    *app.setup_code
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(code);
    Ok(())
}

/// Starts workers that live as long as the server.
pub async fn start_background(app: &Arc<App>, background: Background) -> Result<(), AppError> {
    // Before the services start: a change of the address is only told, never a reason not to start.
    if let Err(error) = crate::address_change::note(app).await {
        tracing::warn!(%error, "could not compare the site's address with the last one");
    }
    tokio::spawn(crate::webhooks::run_worker(
        Arc::clone(app),
        background.webhook_jobs,
    ));
    tokio::spawn(crate::link_previews::run_worker(
        Arc::clone(app),
        background.link_jobs,
    ));
    tokio::spawn(crate::lifecycle::run(Arc::clone(app)));
    tokio::spawn(crate::rehearsal::run(Arc::clone(app)));
    tokio::spawn(crate::obs_door::run(Arc::clone(app)));
    tokio::spawn(crate::chat_keeping::run(Arc::clone(app)));
    tokio::spawn(crate::security::run_reminders(Arc::clone(app)));
    tokio::spawn(crate::games::run_refresh(Arc::clone(app)));
    tokio::spawn(crate::directory::run(Arc::clone(app)));
    tokio::spawn(crate::latest::run(Arc::clone(app)));
    tokio::spawn(crate::geo::run(Arc::clone(app)));
    tokio::spawn(crate::tunnel::run(Arc::clone(app)));
    tokio::spawn(crate::dyndns::run(
        Arc::clone(app),
        crate::dyndns::Endpoints::default(),
    ));
    tokio::spawn(crate::follow_thanks::run_waves(Arc::clone(app)));
    crate::rewards::spawn_accrual(Arc::clone(app));
    crate::streaks::spawn(Arc::clone(app));
    crate::msg_relay::spawn(Arc::clone(app));
    crate::packs::spawn_cleanup(Arc::clone(app));
    crate::avatars::spawn_cleanup(Arc::clone(app));
    crate::subscriptions::spawn_later(Arc::clone(app));
    crate::link_previews::spawn_cleanup(Arc::clone(app));
    crate::backups::spawn(Arc::clone(app));
    crate::space::spawn(Arc::clone(app));
    crate::releases::spawn(Arc::clone(app));
    crate::server_health::spawn(Arc::clone(app));
    crate::timers::spawn(Arc::clone(app));
    crate::channel_friends::spawn(Arc::clone(app));
    crate::media_requests::resume(app).await?;
    crate::donatello::resume(app).await?;
    crate::monobank::resume(app).await?;
    crate::fluxer_community::resume(app).await?;
    crate::privatbank::resume(app).await?;
    crate::votes::resume(app).await?;
    tokio::spawn(crate::memorial::run(Arc::clone(app)));
    // Finding a working encoder may take seconds, so it does not hold up the start.
    let transcoding = Arc::clone(app);
    tokio::spawn(async move {
        if let Err(error) = crate::transcoding::apply(&transcoding).await {
            tracing::warn!(%error, "server-made quality layers did not start");
        }
    });
    crate::rtmp_ingest::apply(app).await?;
    if let Err(error) = crate::restreaming::apply(app).await {
        tracing::warn!(%error, "forwarding to other platforms did not start");
    }
    crate::recordings::resume(app).await?;
    if let Err(error) = crate::recordings::apply(app).await {
        tracing::warn!(%error, "recording of broadcasts did not start");
    }
    let recordings = Arc::clone(app);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(crate::recordings::CLEANUP_INTERVAL);
        tick.tick().await;
        loop {
            tick.tick().await;
            if let Err(error) = crate::recordings::cleanup(&recordings).await {
                tracing::warn!(%error, "old recordings were not removed");
            }
        }
    });
    let cleaner = Arc::clone(app);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(CLEANUP_INTERVAL);
        loop {
            tick.tick().await;
            // Only counters with nothing left in their window go: a daily limit or a long slow
            // mode must not start anew every few minutes.
            let now = u64::try_from(syrnyk_bridge::now_ms()).unwrap_or(0);
            cleaner
                .chat_limits
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .retain(|_, window| !window.is_idle(now));
        }
    });
    crate::linked::restart_bridge(app).await
}

/// Runs the server until it is stopped.
///
/// # Errors
/// Fails when startup or the listener fails.
pub async fn serve(
    config: Config,
    helper: Option<crate::probe_helper::HelperPipes>,
) -> Result<(), StartError> {
    let bind = config.bind;
    let (app, background) = build(config, Endpoints::default()).await?;
    if let Some(helper) = helper {
        let helper = Arc::new(crate::probe_helper::ProbeClient::connect(helper)?);
        // The start does not wait for the helper's answer.
        let asked = Arc::clone(&helper);
        tokio::spawn(async move { crate::aside::lower_sessions_through(&asked).await });
        // `set` can only fail if a helper was already connected, which cannot happen here.
        let _ = app.probe.set(helper);
    }
    start_background(&app, background).await?;
    let listener = TcpListener::bind(bind).await?;
    tracing::info!(%bind, site = %app.config.origin(), "SyrnykCast is running");
    open_local_door(&app).await;
    open_tunnel_door(&app).await;
    let closing = Arc::clone(&app);
    let service = crate::http::router(app).into_make_service_with_connect_info::<SocketAddr>();
    // `tap_io` only lends the door the connect-info that axum gives its own listeners.
    let door = axum::serve::ListenerExt::tap_io(crate::door::Door::new(listener), |_| {});
    axum::serve(door, service)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            crate::linked::stop_bridge(&closing).await;
        })
        .await?;
    Ok(())
}

/// Starts the owner's listener. The public site keeps working if the port is taken.
async fn open_local_door(app: &Arc<App>) {
    let Some(address) = app.config.local_address() else {
        return;
    };
    let listener = match TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            tracing::error!(%address, %error, "the local owner address could not be opened");
            return;
        }
    };
    tracing::info!(%address, "local owner address is open");
    let service = crate::http::local::router(Arc::clone(app))
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, service).await {
            tracing::error!(%error, "the local owner address stopped");
        }
    });
}

/// Starts the listener only the site's own `cloudflared` uses (В-738). Cloudflare's visitor headers
/// are believed on this listener alone.
async fn open_tunnel_door(app: &Arc<App>) {
    let Some(address) = app.config.tunnel_address() else {
        return;
    };
    let listener = match TcpListener::bind(address).await {
        Ok(listener) => listener,
        Err(error) => {
            tracing::error!(%address, %error, "the tunnel address could not be opened");
            return;
        }
    };
    tracing::info!(%address, "tunnel address is open");
    let service = crate::http::tunnel::router(Arc::clone(app))
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, service).await {
            tracing::error!(%error, "the tunnel address stopped");
        }
    });
}

async fn shutdown_signal() {
    let mut terminate =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = async {
            match terminate.as_mut() {
                Some(signal) => { signal.recv().await; }
                None => std::future::pending().await,
            }
        } => {}
    }
}
