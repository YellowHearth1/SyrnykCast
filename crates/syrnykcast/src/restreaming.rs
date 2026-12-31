//! Forwarding the broadcast to Twitch and YouTube by the server (requirement
//! В-483), the other way besides obs-multi-rtmp in OBS: OBS sends one broadcast to this site and
//! the server passes it on, so pressing «Stop streaming» in OBS ends it everywhere at once.
//!
//! For Twitch and YouTube only their own ingest servers can be chosen. Other services ([`Other`])
//! are named by an address the streamer types; the server connects there only when it is on the
//! public internet, unless the streamer says it is in the local network. Stream keys are stored encrypted, never sent back to the browser in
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
use syrnyk_media::rtmp::{ClientConfig, Endpoint};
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

/// Settings key of the other services.
const OTHERS_KEY: &str = "restream_others";
/// Most other services the broadcast can go to at once: each costs another copy of the upload.
pub const MAX_OTHERS: usize = 5;
/// The longest name of one.
const MAX_NAME_CHARS: usize = 40;

/// Another service that takes RTMP or RTMPS, such as Kick or a second own server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Other {
    /// Number of the service; its key is stored under it.
    #[serde(default)]
    pub id: u32,
    /// How the streamer calls it.
    pub name: String,
    /// `rtmps://host/app` without the key.
    pub url: String,
    /// Forward there.
    pub enabled: bool,
    /// Picture height sent; 0 sends the original as OBS made it.
    pub height: u32,
    /// AAC bitrate in kbit/s.
    pub audio_kbps: u32,
    /// The service runs in the local network, so a private address is right for it.
    #[serde(default)]
    pub local: bool,
}

/// Why another service cannot be saved; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OtherRefused {
    /// No name, or a very long one.
    #[error("Назвіть сервіс, до 40 символів.")]
    Name,
    /// Not an RTMP address with an application name.
    #[error(
        "Адреса має вигляд rtmps://сервер/застосунок або rtmp://сервер/застосунок, без ключа. Її показує сам сервіс як «Stream URL» чи «Server»."
    )]
    Address,
    /// The project keeps away from this host.
    #[error("На цю адресу SyrnykCast етер не пересилає.")]
    Host,
    /// Too many of them.
    #[error("Можна додати до 5 сервісів.")]
    TooMany,
    /// A height or a bitrate out of the lists.
    #[error("Висота поза списком або звук поза межами 96–320 кбіт/с.")]
    Quality,
    /// Not a stream key.
    #[error("Ключ етеру — один рядок без пробілів, до 500 символів.")]
    Key,
    /// Switched on without a key.
    #[error("Без ключа етеру сервіс не прийме трансляцію. Вставте ключ.")]
    NoKey,
}

impl Other {
    /// Checks what the streamer typed and tidies the address up.
    ///
    /// # Errors
    /// Says which part is wrong.
    pub fn checked(mut self) -> Result<Self, OtherRefused> {
        self.name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.name.is_empty() || self.name.chars().count() > MAX_NAME_CHARS {
            return Err(OtherRefused::Name);
        }
        let mut url = self.url.trim().trim_end_matches('/').to_owned();
        // Kick and others on Amazon IVS show the server alone; the application there is `app`.
        if url.to_ascii_lowercase().ends_with(".live-video.net") {
            url.push_str("/app");
        }
        let endpoint = Endpoint::parse(&url).map_err(|_| OtherRefused::Address)?;
        if crate::games::card::is_refused_host(&endpoint.host) {
            return Err(OtherRefused::Host);
        }
        self.url = url;
        if !(self.height == 0 || LADDER.iter().any(|(height, _)| *height == self.height))
            || !AUDIO_KBPS.contains(&self.audio_kbps)
        {
            return Err(OtherRefused::Quality);
        }
        Ok(self)
    }

    fn slot(&self) -> String {
        format!("other-{}", self.id)
    }
}

/// Whether text can be the key of another service: some have `?`, `&` and `%` in it.
fn is_other_key(key: &str) -> bool {
    (1..=500).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_graphic())
}

fn other_secret(id: u32) -> String {
    format!("restream_key:other-{id}")
}

/// The other services, in the order they were added.
///
/// # Errors
/// Fails when the database fails.
pub async fn others(app: &App) -> Result<Vec<Other>, AppError> {
    Ok(app.load_setting(OTHERS_KEY).await?.unwrap_or_default())
}

/// Adds a service (number 0) or changes one, with a new key when `key` is not empty.
///
/// # Errors
/// The outer error is the database's; the inner one says what the streamer should change.
pub async fn save_other(
    app: &Arc<App>,
    other: Other,
    key: &str,
) -> Result<Result<(), OtherRefused>, AppError> {
    let mut other = match other.checked() {
        Ok(other) => other,
        Err(refused) => return Ok(Err(refused)),
    };
    let key = key.trim();
    if !key.is_empty() && !is_other_key(key) {
        return Ok(Err(OtherRefused::Key));
    }
    let mut all = others(app).await?;
    let known = all.iter().position(|known| known.id == other.id);
    if known.is_none() {
        if all.len() >= MAX_OTHERS {
            return Ok(Err(OtherRefused::TooMany));
        }
        // Never the number of a removed one: its key is gone, but its forwarder may still stop.
        other.id = all.iter().map(|known| known.id).max().unwrap_or(0) + 1;
    }
    let has_key = !key.is_empty()
        || (known.is_some()
            && app
                .load_secret::<String>(other_secret(other.id))
                .await?
                .is_some());
    if other.enabled && !has_key {
        return Ok(Err(OtherRefused::NoKey));
    }
    if !key.is_empty() {
        app.save_secret(other_secret(other.id), &key.to_owned())
            .await?;
    }
    match known {
        Some(index) => all[index] = other,
        None => all.push(other),
    }
    app.save_setting(OTHERS_KEY, &all).await?;
    apply(app).await?;
    Ok(Ok(()))
}

/// Forgets a service and its key.
///
/// # Errors
/// Fails when the database fails or a forwarder cannot start.
pub async fn remove_other(app: &Arc<App>, id: u32) -> Result<bool, AppError> {
    let mut all = others(app).await?;
    let before = all.len();
    all.retain(|known| known.id != id);
    if all.len() == before {
        return Ok(false);
    }
    app.save_setting(OTHERS_KEY, &all).await?;
    app.delete_secret(other_secret(id)).await?;
    apply(app).await?;
    Ok(true)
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
    /// By [`Destination::name`] or the slot of another service.
    running: Mutex<Vec<(String, Restreamer)>>,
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

fn quality(height: u32) -> QualityChoice {
    if height == 0 {
        QualityChoice::High
    } else {
        QualityChoice::Height(height)
    }
}

/// What the forwarder of this slot is doing.
fn state_of(app: &App, slot: &str) -> RestreamState {
    app.restreaming
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(running, _)| running == slot)
        .map_or(RestreamState::Waiting, |(_, restreamer)| restreamer.state())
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
    // A rehearsal stays on this site.
    if app.rehearsal.is_on() {
        return Ok(());
    }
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
    let mut targets = Vec::new();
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
            quality: quality(route.height),
            audio_kbps: route.audio_kbps,
            allowed: |_| true,
        };
        targets.push((destination.name().to_owned(), target));
    }
    for other in others(app).await?.into_iter().filter(|other| other.enabled) {
        let Some(key) = app.load_secret(other_secret(other.id)).await? else {
            continue;
        };
        let slot = other.slot();
        let target = Target {
            url: other.url,
            key,
            quality: quality(other.height),
            audio_kbps: other.audio_kbps,
            allowed: if other.local {
                |_| true
            } else {
                crate::netguard::is_public_ip
            },
        };
        targets.push((slot, target));
    }
    let mut links = Vec::new();
    let mut running = Vec::new();
    for (slot, target) in targets {
        let dir = app.config.data_dir.join("restream").join(&slot);
        let (restreamer, link) = Restreamer::start(
            &app.config.media.ffmpeg,
            target,
            Arc::clone(&tls),
            &dir,
            tokio::runtime::Handle::current(),
        )?;
        links.push(link);
        running.push((slot, restreamer));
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

/// Another service as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OtherView {
    /// The streamer's choice.
    #[serde(flatten)]
    pub other: Other,
    /// The end of the stored key, `None` without one.
    pub key_hint: Option<String>,
    /// What the forwarder is doing.
    pub state: RestreamState,
}

/// What the panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ForwardingView {
    /// Both platforms.
    pub destinations: Vec<DestinationView>,
    /// The other services.
    pub others: Vec<OtherView>,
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
        let state = state_of(app, destination.name());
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
    let mut other_views = Vec::new();
    for other in others(app).await? {
        let key: Option<String> = app.load_secret(other_secret(other.id)).await?;
        other_views.push(OtherView {
            key_hint: key.as_deref().map(hint),
            state: state_of(app, &other.slot()),
            other,
        });
    }
    let status = app.media.status().borrow().clone();
    Ok(ForwardingView {
        destinations,
        others: other_views,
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
    fn another_service_needs_a_plain_rtmp_address() {
        let other = |url: &str| {
            Other {
                name: "  Kick ".into(),
                url: url.into(),
                audio_kbps: 160,
                ..Other::default()
            }
            .checked()
        };
        let kick = other("rtmps://fa723fc1b171.global-contribute.live-video.net/").unwrap();
        assert_eq!(kick.name, "Kick");
        assert_eq!(
            kick.url,
            "rtmps://fa723fc1b171.global-contribute.live-video.net/app"
        );
        assert!(other("rtmp://192.0.2.10:1935/live").is_ok());
        for wrong in [
            "",
            "https://example.ua/app",
            "rtmps://example.ua",
            "rtmps://user:pass@example.ua/app",
            "rtmps://example.ua/app?key=1",
        ] {
            assert_eq!(other(wrong), Err(OtherRefused::Address), "{wrong}");
        }
        assert_eq!(
            other("rtmps://live.example.ru/app"),
            Err(OtherRefused::Host)
        );
        assert!(is_other_key("FB-123-0-Abc?s_bl=1&s_oil=2"));
        assert!(!is_other_key("ключ") && !is_other_key("a b") && !is_other_key(""));
    }

    #[test]
    fn settings_written_by_an_older_version_still_read() {
        let old: Forwarding = serde_json::from_str(r#"{"twitch": {"enabled": true}}"#).unwrap();
        assert!(old.twitch.enabled);
        assert_eq!(old.twitch.audio_kbps, DEFAULT_AUDIO_KBPS);
        assert_eq!(old.youtube.server, YOUTUBE_SERVERS[0].0);
    }
}
