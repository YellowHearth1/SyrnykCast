//! Forwarding the broadcast to Twitch and YouTube by the server (requirement
//! В-483), the other way besides obs-multi-rtmp in OBS: OBS sends one broadcast to this site and
//! the server passes it on, so pressing «Stop streaming» in OBS ends it everywhere at once.
//!
//! Only the platforms' own ingest servers can be chosen, so the server never connects to an
//! address somebody typed. Stream keys are stored encrypted, never sent back to the browser in
//! full and never handed to FFmpeg (`syrnyk_media::restream`).

use crate::app::{App, AppError};
use crate::linked::load_account;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use syrnyk_bridge::AccountKind;
use syrnyk_core::Platform;
use syrnyk_media::QualityChoice;
use syrnyk_media::relay::LayerStatus;
use syrnyk_media::restream::{AUDIO_KBPS, DEFAULT_AUDIO_KBPS, RestreamState, Restreamer, Target};
use syrnyk_media::rtmp::ClientConfig;
use syrnyk_media::transcode::LADDER;

/// Settings key of [`Forwarding`].
const KEY: &str = "restream";

/// Twitch's ingest servers over RTMPS, from <https://ingest.twitch.tv/ingests> (checked
/// 22.11.2026). The global address lets Twitch pick the nearest one.
pub const TWITCH_SERVERS: [(&str, &str); 5] = [
    (
        "rtmps://ingest.global-contribute.live-video.net/app",
        "Найближчий (вибирає Twitch)",
    ),
    (
        "rtmps://euc10.contribute.live-video.net/app",
        "Європа, Франкфурт",
    ),
    (
        "rtmps://eun10.contribute.live-video.net/app",
        "Європа, Стокгольм",
    ),
    (
        "rtmps://euw30.contribute.live-video.net/app",
        "Європа, Париж",
    ),
    (
        "rtmps://euw10.contribute.live-video.net/app",
        "Європа, Ірландія",
    ),
];
/// YouTube's primary RTMPS ingest, as its liveStreams resource names it.
pub const YOUTUBE_SERVERS: [(&str, &str); 1] = [(
    "rtmps://a.rtmps.youtube.com/live2",
    "Основний сервер YouTube",
)];
/// The longest stream key accepted; Twitch's and YouTube's are far shorter.
const MAX_KEY: usize = 200;

/// A platform the broadcast can go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    /// twitch.tv.
    Twitch,
    /// youtube.com.
    YouTube,
}

impl Destination {
    /// Both, in the panel's order.
    pub const ALL: [Self; 2] = [Self::Twitch, Self::YouTube];

    fn name(self) -> &'static str {
        match self {
            Self::Twitch => "twitch",
            Self::YouTube => "youtube",
        }
    }

    /// The servers that may be chosen.
    #[must_use]
    pub fn servers(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Twitch => &TWITCH_SERVERS,
            Self::YouTube => &YOUTUBE_SERVERS,
        }
    }

    fn platform(self) -> Platform {
        match self {
            Self::Twitch => Platform::Twitch,
            Self::YouTube => Platform::YouTube,
        }
    }

    fn secret(self) -> String {
        format!("restream_key:{}", self.name())
    }
}

/// How the broadcast goes to one platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Route {
    /// Forward there.
    pub enabled: bool,
    /// One of the platform's [`Destination::servers`].
    pub server: String,
    /// Picture height sent; 0 sends the original as OBS made it.
    pub height: u32,
    /// AAC bitrate in kbit/s.
    pub audio_kbps: u32,
}

impl Route {
    fn new(destination: Destination) -> Self {
        Self {
            enabled: false,
            server: destination.servers()[0].0.to_owned(),
            height: 0,
            audio_kbps: DEFAULT_AUDIO_KBPS,
        }
    }

    fn is_valid(&self, destination: Destination) -> bool {
        destination
            .servers()
            .iter()
            .any(|(server, _)| *server == self.server)
            && (self.height == 0 || LADDER.iter().any(|(height, _)| *height == self.height))
            && AUDIO_KBPS.contains(&self.audio_kbps)
    }
}

impl Default for Route {
    fn default() -> Self {
        Self::new(Destination::Twitch)
    }
}

/// The streamer's choice for both platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forwarding {
    /// Twitch.
    pub twitch: Route,
    /// YouTube.
    pub youtube: Route,
}

impl Default for Forwarding {
    /// Nothing is forwarded until the streamer turns it on: OBS may already send to the
    /// platforms itself with obs-multi-rtmp.
    fn default() -> Self {
        Self {
            twitch: Route::new(Destination::Twitch),
            youtube: Route::new(Destination::YouTube),
        }
    }
}

impl Forwarding {
    /// Known servers, heights of the ladder (or the original) and sane sound bitrates.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.twitch.is_valid(Destination::Twitch) && self.youtube.is_valid(Destination::YouTube)
    }

    fn route(&self, destination: Destination) -> &Route {
        match destination {
            Destination::Twitch => &self.twitch,
            Destination::YouTube => &self.youtube,
        }
    }

    fn route_mut(&mut self, destination: Destination) -> &mut Route {
        match destination {
            Destination::Twitch => &mut self.twitch,
            Destination::YouTube => &mut self.youtube,
        }
    }
}

/// Whether a pasted stream key can be one: letters, digits, `-` and `_`, and Twitch's
/// `?bandwidthtest=true`, which tests the connection without going live.
#[must_use]
pub fn is_plausible_key(key: &str) -> bool {
    let core = key.strip_suffix(BANDWIDTH_TEST).unwrap_or(key);
    (8..=MAX_KEY).contains(&key.len())
        && core
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The end of a key, enough to recognise it and useless to anybody else.
fn hint(key: &str) -> String {
    let tail: String = key
        .trim_end_matches(BANDWIDTH_TEST)
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

/// The running forwarders.
#[derive(Default)]
pub struct RestreamControl {
    running: Mutex<Vec<(Destination, Restreamer)>>,
    tls: OnceLock<Arc<ClientConfig>>,
}

/// The streamer's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<Forwarding, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

async fn stored_key(app: &App, destination: Destination) -> Result<Option<String>, AppError> {
    app.load_secret(destination.secret()).await
}

/// Starts the forwarders the settings ask for and that have a key, stopping the old ones first:
/// a platform whose forwarder stops ends its broadcast.
///
/// # Errors
/// Fails when the settings cannot be read or a forwarder cannot start.
pub async fn apply(app: &Arc<App>) -> Result<(), AppError> {
    let forwarding = settings(app).await?;
    app.media.set_restreams(Vec::new());
    app.restreaming
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    let tls = match app.restreaming.tls.get() {
        Some(tls) => Arc::clone(tls),
        None => match syrnyk_media::rtmp::system_tls() {
            Ok(tls) => Arc::clone(app.restreaming.tls.get_or_init(|| tls)),
            Err(error) => {
                tracing::warn!(%error, "forwarding is off: the system's certificates did not load");
                return Ok(());
            }
        },
    };
    let mut links = Vec::new();
    let mut running = Vec::new();
    for destination in Destination::ALL {
        let route = forwarding.route(destination);
        if !route.enabled {
            continue;
        }
        let Some(key) = stored_key(app, destination).await? else {
            continue;
        };
        let target = Target {
            url: route.server.clone(),
            key,
            quality: if route.height == 0 {
                QualityChoice::High
            } else {
                QualityChoice::Height(route.height)
            },
            audio_kbps: route.audio_kbps,
        };
        let dir = app
            .config
            .data_dir
            .join("restream")
            .join(destination.name());
        let (restreamer, link) = Restreamer::start(
            &app.config.media.ffmpeg,
            target,
            Arc::clone(&tls),
            &dir,
            tokio::runtime::Handle::current(),
        )?;
        links.push(link);
        running.push((destination, restreamer));
    }
    app.media.set_restreams(links);
    *app.restreaming
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = running;
    Ok(())
}

/// Stores the choice and applies it.
///
/// # Errors
/// Fails when the database fails or a forwarder cannot start.
pub async fn save(app: &Arc<App>, value: &Forwarding) -> Result<(), AppError> {
    app.save_setting(KEY, value).await?;
    apply(app).await
}

/// Stores a stream key, or forgets it when empty, and applies the settings.
///
/// # Errors
/// Fails when the database fails or a forwarder cannot start.
pub async fn set_key(app: &Arc<App>, destination: Destination, key: &str) -> Result<(), AppError> {
    if key.is_empty() {
        app.delete_secret(destination.secret()).await?;
    } else {
        app.save_secret(destination.secret(), &key.to_owned())
            .await?;
    }
    apply(app).await
}

/// Twitch's suffix that tests the connection without going live: Twitch takes the stream and
/// shows nothing on the channel.
pub const BANDWIDTH_TEST: &str = "?bandwidthtest=true";

/// Turns Twitch's connection test without going live on or off for the stored key. Returns
/// false when there is no Twitch key yet.
///
/// # Errors
/// Fails when the database fails or a forwarder cannot start.
pub async fn set_bandwidth_test(app: &Arc<App>, on: bool) -> Result<bool, AppError> {
    let Some(key) = stored_key(app, Destination::Twitch).await? else {
        return Ok(false);
    };
    let plain = key.strip_suffix(BANDWIDTH_TEST).unwrap_or(&key);
    let wanted = if on {
        format!("{plain}{BANDWIDTH_TEST}")
    } else {
        plain.to_owned()
    };
    if wanted != key {
        app.save_secret(Destination::Twitch.secret(), &wanted)
            .await?;
        apply(app).await?;
    }
    Ok(true)
}

/// Why a key could not be read from the platform, in words for the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchRefused(pub String);

/// Reads the stream key from the linked account and stores it. For YouTube the account's own
/// RTMPS server is taken too, when it is one of the known ones.
///
/// # Errors
/// The outer error is the database's; the inner one says in plain words what the streamer can do.
pub async fn fetch_key(
    app: &Arc<App>,
    destination: Destination,
) -> Result<Result<String, FetchRefused>, AppError> {
    if let Some(refusal) = fetch_blocked(app, destination).await? {
        return Ok(Err(refusal));
    }
    let Some(bridge) = app.current_bridge() else {
        return Ok(Err(FetchRefused(not_linked(destination).into())));
    };
    let found = match bridge.stream_key(destination.platform()).await {
        Ok(found) => found,
        Err(error) => return Ok(Err(FetchRefused(explain_fetch(destination, &error)))),
    };
    if !is_plausible_key(&found.key) {
        return Ok(Err(FetchRefused(
            "Платформа дала ключ незвичного вигляду. Вставте ключ вручну.".into(),
        )));
    }
    let mut forwarding = settings(app).await?;
    if let Some(server) = found.server.as_deref()
        && destination
            .servers()
            .iter()
            .any(|(known, _)| *known == server)
    {
        forwarding.route_mut(destination).server = server.to_owned();
        app.save_setting(KEY, &forwarding).await?;
    }
    app.save_secret(destination.secret(), &found.key).await?;
    apply(app).await?;
    Ok(Ok(found.label))
}

fn not_linked(destination: Destination) -> &'static str {
    match destination {
        Destination::Twitch => {
            "Спершу підключіть бота й канал Twitch: Підключення → Бот і платформи. Або вставте ключ вручну."
        }
        Destination::YouTube => {
            "Спершу підключіть YouTube: Підключення → Бот і платформи. Або вставте ключ вручну."
        }
    }
}

/// Refusals known before asking the platform: no account, or a Twitch channel linked before the
/// permission to read the key was asked for.
async fn fetch_blocked(
    app: &App,
    destination: Destination,
) -> Result<Option<FetchRefused>, AppError> {
    let kind = match destination {
        Destination::Twitch => AccountKind::TwitchBroadcaster,
        Destination::YouTube => AccountKind::YouTubeBot,
    };
    let Some(account) = load_account(app, kind).await? else {
        return Ok(Some(FetchRefused(not_linked(destination).into())));
    };
    let scopes = &account.tokens.scopes;
    let lacks = destination == Destination::Twitch
        && !scopes.is_empty()
        && !scopes
            .iter()
            .any(|scope| scope == syrnyk_bridge::twitch::STREAM_KEY_SCOPE);
    Ok(lacks.then(|| {
        FetchRefused(
            "Канал Twitch підключено раніше, ніж сайт навчився читати ключ етеру. Відключіть і знову підключіть канал (Підключення → Бот і платформи → Канал) і дозвольте «Читати ключ трансляції». Або вставте ключ вручну."
                .into(),
        )
    }))
}

fn explain_fetch(destination: Destination, error: &syrnyk_bridge::BridgeError) -> String {
    use syrnyk_bridge::BridgeError;
    match (destination, error) {
        (Destination::Twitch, BridgeError::Reauthorize | BridgeError::Rejected { status: 401 | 403, .. }) => {
            "Twitch не дозволив читати ключ етеру. Відключіть і знову підключіть канал (Підключення → Бот і платформи → Канал) і погодьтеся на «Читати ключ трансляції». Або вставте ключ вручну.".into()
        }
        (Destination::YouTube, BridgeError::Reauthorize | BridgeError::Rejected { status: 401 | 403, .. }) => {
            "YouTube не дозволив прочитати ключі трансляцій цього акаунта. Перевірте, що на каналі ввімкнено трансляції (YouTube Studio → «Створити» → «Почати трансляцію»), або вставте ключ вручну.".into()
        }
        (_, BridgeError::Network(_)) => {
            "Немає зв'язку з платформою. Перевірте інтернет на сервері й спробуйте ще раз.".into()
        }
        (_, other) => format!("Не вдалося прочитати ключ: {other}. Вставте ключ вручну."),
    }
}

/// One platform as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DestinationView {
    /// Which platform.
    pub destination: Destination,
    /// The streamer's choice.
    pub route: Route,
    /// The end of the stored key, `None` without one.
    pub key_hint: Option<String>,
    /// Twitch's connection test without going live is on.
    pub bandwidth_test: bool,
    /// What the forwarder is doing.
    pub state: RestreamState,
    /// The servers that may be chosen, with their names.
    pub servers: Vec<(String, String)>,
    /// Why «take the key from the platform» cannot work right now, known without asking it: no
    /// linked account, or a Twitch channel linked before the permission was asked for.
    pub fetch_note: Option<String>,
}

/// What the panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ForwardingView {
    /// Both platforms.
    pub destinations: Vec<DestinationView>,
    /// Heights that may be chosen besides the original.
    pub heights: Vec<u32>,
    /// The qualities the broadcast has right now, for the choice and the warnings.
    pub layers: Vec<LayerStatus>,
    /// Bitrate of the sound now.
    pub audio_kbps: u32,
    /// The FFmpeg the server runs to turn the sound into AAC, for «Вручну» (В-757).
    pub ffmpeg: String,
}

/// The choice, the keys' ends and what the forwarders are doing.
///
/// # Errors
/// Fails when the database fails.
pub async fn view(app: &App) -> Result<ForwardingView, AppError> {
    let forwarding = settings(app).await?;
    let mut destinations = Vec::new();
    for destination in Destination::ALL {
        let key = stored_key(app, destination).await?;
        let state = app
            .restreaming
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(running, _)| *running == destination)
            .map_or(RestreamState::Waiting, |(_, restreamer)| restreamer.state());
        let fetch_note = fetch_blocked(app, destination)
            .await?
            .map(|refusal| refusal.0);
        destinations.push(DestinationView {
            fetch_note,
            destination,
            route: forwarding.route(destination).clone(),
            key_hint: key.as_deref().map(hint),
            bandwidth_test: key
                .as_deref()
                .is_some_and(|key| key.ends_with(BANDWIDTH_TEST)),
            state,
            servers: destination
                .servers()
                .iter()
                .map(|(server, name)| ((*server).to_owned(), (*name).to_owned()))
                .collect(),
        });
    }
    let status = app.media.status().borrow().clone();
    Ok(ForwardingView {
        destinations,
        heights: LADDER.iter().map(|(height, _)| *height).collect(),
        layers: status.layers,
        audio_kbps: status.audio_kbps,
        ffmpeg: app.config.media.ffmpeg.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_platforms_own_servers_can_be_chosen() {
        let mut forwarding = Forwarding::default();
        assert!(forwarding.is_valid());
        assert!(
            !forwarding.twitch.enabled,
            "off until the streamer turns it on"
        );
        forwarding.twitch.server = "rtmps://euc10.contribute.live-video.net/app".into();
        assert!(forwarding.is_valid());
        for wrong in [
            "rtmp://192.168.1.10/app",
            "rtmps://evil.example/app",
            "rtmps://a.rtmps.youtube.com/live2",
        ] {
            forwarding.twitch.server = wrong.into();
            assert!(!forwarding.is_valid(), "{wrong}");
        }
        forwarding.twitch.server = TWITCH_SERVERS[0].0.into();
        forwarding.youtube.height = 720;
        assert!(forwarding.is_valid());
        forwarding.youtube.height = 721;
        assert!(!forwarding.is_valid());
        forwarding.youtube.height = 0;
        forwarding.youtube.audio_kbps = 32;
        assert!(!forwarding.is_valid());
    }

    #[test]
    fn keys_are_checked_and_shown_only_by_their_end() {
        assert!(is_plausible_key(
            "live_123456789_AbCdEfGhIjKlMnOpQrStUvWxYz"
        ));
        assert!(is_plausible_key("abcd-efgh-ijkl-mnop-qrst"));
        assert!(is_plausible_key("live_123456789_AbCdEf?bandwidthtest=true"));
        for wrong in [
            "",
            "short",
            "key with spaces",
            "live_1?x=1&y=2",
            "ключ_етеру_123",
        ] {
            assert!(!is_plausible_key(wrong), "{wrong}");
        }
        assert!(!is_plausible_key(&"a".repeat(MAX_KEY + 1)));
        assert_eq!(hint("live_123456789_AbCdWXYZ"), "…WXYZ");
        assert_eq!(hint("live_123456789_AbCdWXYZ?bandwidthtest=true"), "…WXYZ");
    }

    #[test]
    fn settings_written_by_an_older_version_still_read() {
        let old: Forwarding = serde_json::from_str(r#"{"twitch": {"enabled": true}}"#).unwrap();
        assert!(old.twitch.enabled);
        assert_eq!(old.twitch.audio_kbps, DEFAULT_AUDIO_KBPS);
        assert_eq!(old.youtube.server, YOUTUBE_SERVERS[0].0);
    }
}
