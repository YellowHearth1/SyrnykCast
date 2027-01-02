//! Shared application state.

use crate::config::Config;
use crate::crypto::{CryptoError, SecretBox};
use crate::db::{Db, DbError};
use crate::netguard::GuardedClient;
use crate::privacy::{Fingerprint, FingerprintKey, KEY_LIFETIME_MS};
use crate::settings::SiteSettings;
use axum::extract::ws::Utf8Bytes;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use syrnyk_bridge::engine::Bridge;
use syrnyk_core::Platform;
use syrnyk_core::filter::RuleSet;
use syrnyk_core::pacing::SlidingWindow;
use syrnyk_media::MediaRelay;
use thiserror::Error;
use tokio::sync::broadcast;

/// Events buffered for slow WebSocket clients before they skip ahead.
const EVENT_BUFFER: usize = 512;
/// Rate-limit entries are purged above this many tracked keys.
const MAX_LIMITER_KEYS: usize = 50_000;

/// Internal failure of a server operation.
#[derive(Debug, Error)]
pub enum AppError {
    /// Database failure.
    #[error(transparent)]
    Db(#[from] DbError),
    /// Cryptography failure.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    /// Stored JSON could not be read.
    #[error("stored data is invalid: {0}")]
    Data(#[from] serde_json::Error),
    /// Word rules are invalid.
    #[error(transparent)]
    Rules(#[from] syrnyk_core::filter::RuleError),
    /// A thread or file of the system failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Something every connected chat client should learn.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerEvent {
    /// A new message.
    Message {
        /// Message data. Boxed because it is much larger than the other events.
        message: Box<crate::chat::ChatView>,
    },
    /// Moderators banned these pictures (В-771): stickers with them show «Наліпку заборонено».
    StickersBanned {
        /// Content hashes of the banned pictures.
        hashes: Vec<String>,
    },
    /// A message was removed.
    Deleted {
        /// Unified id.
        id: String,
    },
    /// All messages of a person or account disappear from view.
    UserCleared {
        /// Person, when known.
        person_id: Option<String>,
        /// Platform account id, when known.
        author_id: Option<String>,
    },
    /// Every message from one platform disappears from view.
    PlatformCleared {
        /// Platform.
        platform: Platform,
    },
    /// Stream state changed.
    Status {
        /// Public status.
        status: crate::lifecycle::PublicStatus,
    },
    /// A platform connection changed. Only staff see it.
    Connection {
        /// Platform.
        platform: Platform,
        /// Connected now.
        connected: bool,
        /// Explanation.
        detail: String,
    },
    /// A viewer spent points on a reward. Everyone sees it in chat; programs such as RustTheater
    /// play it on stream.
    Redemption {
        /// What was redeemed and by whom.
        redemption: crate::rewards::Redemption,
    },
    /// A redemption was fulfilled or canceled. Only staff and programs see it.
    RedemptionStatus {
        /// Redemption id.
        id: String,
        /// New state.
        status: crate::rewards::RedemptionStatus,
    },
    /// The reward list changed; open reward menus reload it.
    RewardsChanged,
    /// A viewer threw a tomato at the stream (В-581); every page draws the splat.
    Tomato {
        /// Who threw it and where it lands.
        throw: crate::tomatoes::Throw,
    },
    /// The streamer changed the tomatoes' settings; pages ask for the offer again.
    TomatoesChanged,
    /// A chat message the streamer wants read aloud (В-640); the reading page speaks it.
    Speak {
        /// The message's id, so a deleted message leaves the queue.
        id: String,
        /// Who wrote it.
        author: String,
        /// The words to read.
        text: String,
        /// Whether viewers' pages read it too.
        viewers: crate::tts::ForViewers,
        /// The server's voice viewers' pages read it with (`crate::piper`); their device's voice
        /// when there is none.
        #[serde(skip_serializing_if = "Option::is_none")]
        voice: Option<String>,
    },
    /// A moderator stopped what the reading page reads now.
    SpeakSkip,
    /// A channel goal (В-571) changed or the number it counts did; open pages reload the goals.
    ChannelGoalsChanged,
    /// The fundraising goal (В-746) started, ended or moved; open pages reload it.
    FundGoalChanged,
    /// The streamer changed the on-screen alerts; overlays reload their settings.
    AlertsChanged,
    /// The streamer changed the chat on the stream screen; overlays redraw with the new settings.
    ChatOverlayChanged,
    /// The streamer changed the scene for OBS; its open pages move what stands on them.
    SceneChanged,
    /// OBS tried to come on air and could not (`obs_door`), or this passed; for the team only.
    ObsDoor {
        /// What stopped it.
        trouble: Option<crate::obs_door::Trouble>,
    },
    /// The streamer pressed «Показати зразок»: chat overlays show sample messages.
    ChatOverlayTest,
    /// The streamer pressed «Перевірити»: overlays show a sample alert of this kind.
    AlertTest {
        /// Kind of the sample.
        kind: syrnyk_core::alerts::AlertKind,
        /// Which variation of the kind, by its place in the list; none shows the kind itself.
        variant: Option<usize>,
    },
    /// Somebody earned an achievement; their own page congratulates them.
    AchievementEarned {
        /// Person.
        person_id: String,
        /// Achievement id.
        achievement_id: String,
    },
    /// The streamer's own achievements changed; pages reload the list.
    AchievementsChanged,
    /// A filter removed a message or the streamer decided about one. Only staff see it.
    FilterQueue {
        /// Entries nobody has decided on yet.
        open: u32,
    },
    /// Someone asked to be let into the chat, or a moderator decided. Only staff see it.
    AdmissionQueue {
        /// Requests waiting for a decision.
        open: u32,
    },
    /// An account signed in from a banned person's browser, or the staff decided about one
    /// (В-703). Only staff see it.
    BanEvasion {
        /// Notices nobody has decided on yet.
        open: u32,
    },
    /// A moderator decided about one person's request; only that person sees it.
    AdmissionDecided {
        /// Person.
        person_id: String,
    },
    /// A program asks to connect or a request was answered. Only staff see it.
    AppPairs {
        /// Requests waiting for the owner.
        open: u32,
    },
    /// The video and music request queue changed; pages and the player reload it.
    RequestsChanged,
    /// The «Кінозал» changed: an order, a plan, the film on now.
    CinemaChanged,
    /// A poll or a prediction started, changed or ended; pages reload them (В-473, В-474).
    VotesChanged,
    /// The owner made the site free or paid again (В-588); open pages show or hide the paid
    /// features without a reload.
    FreeSiteChanged {
        /// The site is free now.
        free_site: bool,
    },
    /// A link's preview is ready; pages put it under the messages with that link (В-461).
    LinkPreview {
        /// The link.
        url: String,
        /// What to show.
        preview: crate::link_previews::Preview,
    },
    /// A friend of the channel wrote their first message of the stream (В-129); pages show the
    /// card under that message.
    FriendCard {
        /// The message.
        message_id: String,
        /// What to show.
        card: syrnyk_core::friends::Card,
    },
    /// The bot thanked a follower without the name (В-692). Only staff see it.
    FollowNameHidden {
        /// Where, when and why; never the name.
        entry: crate::follow_thanks::HiddenFollow,
    },
    /// A viewer's watch streak grew (В-501, В-502). Only that viewer's own pages get it.
    WatchStreak {
        /// Who, how far and for how many points.
        notice: crate::streaks::StreakNotice,
    },
}

struct LimiterState {
    key: FingerprintKey,
    key_born_ms: u64,
    entries: HashMap<(&'static str, Fingerprint), SlidingWindow>,
}

/// Fixed-window request limiter. It counts per keyed fingerprint and never holds an address.
pub struct RateLimiter {
    state: Mutex<LimiterState>,
}

impl RateLimiter {
    /// Creates a limiter with a fresh key.
    ///
    /// # Errors
    /// Fails when the system random source is unavailable.
    pub fn new() -> Result<Self, CryptoError> {
        Ok(Self {
            state: Mutex::new(LimiterState {
                key: FingerprintKey::generate()?,
                key_born_ms: u64::try_from(syrnyk_bridge::now_ms()).unwrap_or(0),
                entries: HashMap::new(),
            }),
        })
    }

    /// True when the request may proceed.
    pub fn allow(&self, bucket: &'static str, ip: IpAddr, limit: usize, window_ms: u64) -> bool {
        let now = u64::try_from(syrnyk_bridge::now_ms()).unwrap_or(0);
        self.allow_at(bucket, ip, limit, window_ms, now)
    }

    fn allow_at(
        &self,
        bucket: &'static str,
        ip: IpAddr,
        limit: usize,
        window_ms: u64,
        now: u64,
    ) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if now.saturating_sub(state.key_born_ms) >= KEY_LIFETIME_MS
            && let Ok(key) = FingerprintKey::generate()
        {
            // Old fingerprints become meaningless together with the counters behind them.
            state.key = key;
            state.key_born_ms = now;
            state.entries.clear();
        }
        if state.entries.len() > MAX_LIMITER_KEYS {
            // Counters with nothing left in their window are dropped first, so a flood of new
            // addresses cannot wipe out the counters of the addresses being limited right now.
            state.entries.retain(|_, window| !window.is_idle(now));
            if state.entries.len() > MAX_LIMITER_KEYS {
                state.entries.clear();
            }
        }
        // A whole IPv6 /64 is one visitor: one home or one server can pick any address in it.
        let fingerprint = state.key.fingerprint(syrnyk_media::address_group(ip));
        state
            .entries
            .entry((bucket, fingerprint))
            .or_insert_with(|| SlidingWindow::new(limit, window_ms, 0))
            .try_acquire(now)
    }
}

/// Everything request handlers need.
pub struct App {
    /// Configuration file values.
    pub config: Config,
    /// Database.
    pub db: Db,
    /// Encrypts stored secrets.
    pub secrets: SecretBox,
    /// Chat event fan-out.
    pub events: broadcast::Sender<Published>,
    /// Ids of people whose sign-ins or roles changed and of programs whose token was taken back:
    /// their open connections look again (`sessions`).
    pub rights_changed: broadcast::Sender<String>,
    /// Current settings.
    pub settings: RwLock<Arc<SiteSettings>>,
    /// Current word rules.
    pub rules: RwLock<Arc<RuleSet>>,
    /// Media relay.
    pub media: MediaRelay,
    /// Running platform bridge.
    pub bridge: RwLock<Option<Bridge>>,
    /// Task consuming bridge events.
    pub bridge_task: Mutex<Option<crate::linked::BridgeTask>>,
    /// One restart of the bridge at a time: two at once would leave two bridges running.
    pub bridge_turn: tokio::sync::Mutex<()>,
    /// Request limiter.
    pub limiter: RateLimiter,
    /// Client for fixed, trusted services.
    pub http: reqwest::Client,
    /// Client for addresses supplied by people.
    pub guarded: GuardedClient,
    /// WebRTC resource tokens mapped to relay session ids.
    pub media_sessions: Mutex<HashMap<String, u64>>,
    /// How the last publication to the shared streamer list went.
    pub directory: Mutex<crate::directory::DirectoryStatus>,
    /// Last message time of each person, for slow mode and flood control.
    pub chat_limits: Mutex<HashMap<String, SlidingWindow>>,
    /// Held while a backup is made, so two never run at once.
    pub backup_turn: tokio::sync::Mutex<()>,
    /// When the server started, Unix milliseconds.
    pub started_at: i64,
    /// The computer's processor, memory and network over the last hour.
    pub health: crate::server_health::Health,
    /// The last picture of the broadcast (`/frame.jpg`).
    pub live_frame: crate::live_frame::FrameCache,
    /// The broadcast on now, also while OBS is reconnecting.
    pub broadcast: crate::lifecycle::BroadcastState,
    /// «Пробний етер»: a broadcast only the streamer and the editors see.
    pub rehearsal: crate::rehearsal::Rehearsal,
    /// Why the last broadcaster did not come on air.
    pub obs_door: crate::obs_door::ObsDoor,
    /// Which pages for OBS are open now.
    pub obs_pages: crate::obs_pages::ObsPages,
    /// What each person uploaded into their packs today (`packs::check_today`).
    pub uploaded_today: crate::packs::UploadedToday,
    /// Open chat connections from each address, so that one address cannot keep thousands open.
    /// The first number is all of them together.
    pub chat_sockets: Mutex<crate::http::OpenSockets>,
    /// The ratings viewers see, counted at most once a minute for each period.
    pub ratings_cache:
        tokio::sync::Mutex<HashMap<crate::stats::Period, (i64, crate::stats::Ratings)>>,
    /// Webhook delivery queue.
    pub webhook_queue: tokio::sync::mpsc::Sender<crate::webhooks::Job>,
    /// Links whose previews the background worker fetches (`link_previews`).
    pub link_queue: tokio::sync::mpsc::Sender<String>,
    /// Current connection state per platform.
    pub connections: Mutex<HashMap<Platform, (bool, String)>>,
    /// External service addresses; tests point them at local imitations.
    pub endpoints: crate::oauth::Endpoints,
    /// Isolated helper that tests encoders.
    pub probe: std::sync::OnceLock<Arc<crate::probe_helper::ProbeClient>>,
    /// Serialises second-factor checks and counts wrong codes.
    pub second_factor: tokio::sync::Mutex<crate::security::AttemptGuard>,
    /// One-time code that authorises creating the owner account.
    pub setup_code: Mutex<Option<String>>,
    /// The current game and the downloaded catalog.
    pub games: crate::games::GameState,
    /// Signed-in people with the site open, and how many pages each has open. They earn points.
    pub watchers: Mutex<HashMap<String, u32>>,
    /// People who wrote in chat since points were last given out.
    pub chat_activity: Mutex<std::collections::HashSet<String>>,
    /// Platform account ids of the channel's own bot, learned when the bridge starts. Their lines
    /// appear under the bot's name from the settings.
    pub own_bots: Mutex<HashMap<Platform, String>>,
    /// Twitch shoutouts for friends of the channel, waiting for Twitch's limits.
    pub friend_shoutouts: Mutex<crate::channel_friends::Shoutouts>,
    /// Codes that tie a Twitch or YouTube chat account to a profile (`chat_link`).
    pub link_codes: Mutex<crate::chat_link::Codes>,
    /// Programs asking to connect by the site's address (`app_pairing`), until the owner answers.
    pub pairings: crate::app_pairing::Pairings,
    /// Twitch accounts being linked with a code through the shared application (`twitch_device`).
    pub device_links: crate::twitch_device::DeviceLinks,
    /// Watching Donatello for donations (`donatello`).
    pub donatello: crate::donatello::DonatelloState,
    /// Reading the streamer's monobank jar (`monobank`).
    pub monobank: crate::monobank::MonobankState,
    /// The subscribers' Fluxer community (`fluxer_community`).
    pub fluxer: crate::fluxer_community::FluxerState,
    /// Reading the streamer's ПриватБанк sole-trader account (`privatbank`).
    pub privatbank: crate::privatbank::PrivatState,
    /// The nudity filter's model, once loaded (`nudity`).
    pub nudity: crate::nudity::NudityState,
    /// Server-made quality layers, when the server makes them (`transcoding`).
    pub transcoding: crate::transcoding::TranscodeControl,
    /// Forwarders of the broadcast to Twitch and YouTube (`restreaming`).
    pub restreaming: crate::restreaming::RestreamControl,
    /// The recorder of broadcasts (`recordings`, requirement В-708).
    pub recordings: crate::recordings::RecordingControl,
    /// When the request player in OBS last asked the server for work, Unix milliseconds; instant
    /// playback is refused while it is silent (`media_requests`).
    pub request_player_seen: std::sync::atomic::AtomicI64,
    /// Refused countries' address ranges from the local country database (`geo`).
    pub geo: crate::geo::GeoState,
    /// Waves of follows and the follows thanked without the name (`follow_thanks`).
    pub follow_thanks: crate::follow_thanks::FollowThanksState,
    /// Cloudflare Tunnel's connector and what it last said (`tunnel`, В-738).
    pub tunnel: crate::tunnel::TunnelState,
    /// The RTMP door for older OBS set-ups.
    pub rtmp_ingest: crate::rtmp_ingest::IngestState,
    /// Dynamic DNS state (В-738).
    pub dyndns: crate::dyndns::DyndnsState,
}

/// Creates the event channel.
#[must_use]
pub fn event_channel() -> broadcast::Sender<Published> {
    broadcast::channel(EVENT_BUFFER).0
}

/// One event as every connection receives it (В-710). The channel hands each connection the same
/// shared event, not a copy, and the JSON frame is made by the first connection that needs it and
/// then reused by all the others, so a message in a chat with many viewers is serialized once.
#[derive(Clone)]
pub struct Published(Arc<PublishedInner>);

struct PublishedInner {
    event: ServerEvent,
    frame: OnceLock<Option<Utf8Bytes>>,
}

impl Published {
    /// Wraps an event for the channel.
    #[must_use]
    pub fn new(event: ServerEvent) -> Self {
        Self(Arc::new(PublishedInner {
            event,
            frame: OnceLock::new(),
        }))
    }

    /// The event itself.
    #[must_use]
    pub fn event(&self) -> &ServerEvent {
        &self.0.event
    }

    /// The event as a JSON text frame, shared by every connection; `None` if it cannot be written,
    /// which the types here do not allow.
    #[must_use]
    pub fn frame(&self) -> Option<Utf8Bytes> {
        self.0
            .frame
            .get_or_init(|| {
                serde_json::to_string(&self.0.event)
                    .ok()
                    .map(Utf8Bytes::from)
            })
            .clone()
    }
}

impl std::fmt::Debug for Published {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.event.fmt(formatter)
    }
}

impl App {
    /// Current settings.
    #[must_use]
    pub fn site(&self) -> Arc<SiteSettings> {
        Arc::clone(&self.settings.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Current word rules.
    #[must_use]
    pub fn word_rules(&self) -> Arc<RuleSet> {
        Arc::clone(&self.rules.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Current bridge, if platforms are linked.
    #[must_use]
    pub fn current_bridge(&self) -> Option<Bridge> {
        self.bridge
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Sends an event to connected clients. No listeners is a normal state.
    pub fn publish(&self, event: ServerEvent) {
        let _ = self.events.send(Published::new(event));
    }

    /// Reads a JSON setting.
    ///
    /// # Errors
    /// Fails on database errors or invalid stored JSON.
    pub async fn load_setting<T: DeserializeOwned + Send + 'static>(
        &self,
        key: &'static str,
    ) -> Result<Option<T>, AppError> {
        let text: Option<String> = self
            .db
            .run(move |db| {
                // Every page and message reads several settings: the statement stays compiled.
                match db
                    .prepare_cached("SELECT value FROM settings WHERE key = ?1")?
                    .query_row([key], |row| row.get(0))
                {
                    Ok(value) => Ok(Some(value)),
                    Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                    Err(error) => Err(error),
                }
            })
            .await?;
        text.map(|text| serde_json::from_str(&text).map_err(AppError::from))
            .transpose()
    }

    /// Stores a JSON setting.
    ///
    /// # Errors
    /// Fails on database errors.
    pub async fn save_setting<T: Serialize>(
        &self,
        key: &'static str,
        value: &T,
    ) -> Result<(), AppError> {
        let text = serde_json::to_string(value)?;
        self.db
            .run(move |db| {
                db.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    (key, text),
                )
                .map(|_| ())
            })
            .await?;
        Ok(())
    }

    /// Reads and decrypts a secret value.
    ///
    /// # Errors
    /// Fails on database, decryption or JSON errors.
    pub async fn load_secret<T: DeserializeOwned + Send + 'static>(
        &self,
        key: String,
    ) -> Result<Option<T>, AppError> {
        let lookup = key.clone();
        let stored: Option<Vec<u8>> = self
            .db
            .run(move |db| {
                match db
                    .prepare_cached("SELECT value FROM secrets WHERE key = ?1")?
                    .query_row([lookup], |row| row.get(0))
                {
                    Ok(value) => Ok(Some(value)),
                    Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                    Err(error) => Err(error),
                }
            })
            .await?;
        let Some(stored) = stored else {
            return Ok(None);
        };
        let plain = self.secrets.open(&key, &stored)?;
        Ok(Some(serde_json::from_slice(&plain)?))
    }

    /// Encrypts and stores a secret value.
    ///
    /// # Errors
    /// Fails on database or encryption errors.
    pub async fn save_secret<T: Serialize>(&self, key: String, value: &T) -> Result<(), AppError> {
        let sealed = self.secrets.seal(&key, &serde_json::to_vec(value)?)?;
        self.db
            .run(move |db| {
                db.execute(
                    "INSERT INTO secrets (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    (key, sealed),
                )
                .map(|_| ())
            })
            .await?;
        Ok(())
    }

    /// Removes a secret value.
    ///
    /// # Errors
    /// Fails on database errors.
    pub async fn delete_secret(&self, key: String) -> Result<(), AppError> {
        self.db
            .run(move |db| {
                db.execute("DELETE FROM secrets WHERE key = ?1", [key])
                    .map(|_| ())
            })
            .await?;
        Ok(())
    }

    /// Records a staff action.
    ///
    /// # Errors
    /// Fails on database errors.
    pub async fn audit(
        &self,
        actor: &str,
        action: &str,
        target: &str,
        detail: &str,
    ) -> Result<(), AppError> {
        let row = (
            actor.to_owned(),
            action.to_owned(),
            target.to_owned(),
            detail.to_owned(),
            syrnyk_bridge::now_ms(),
        );
        self.db
            .run(move |db| {
                db.execute("INSERT INTO audit (actor, action, target, detail, at) VALUES (?1, ?2, ?3, ?4, ?5)", row)
                    .map(|_| ())
            })
            .await?;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const HOUR_MS: u64 = 3_600_000;

    #[test]
    fn every_connection_gets_the_same_frame_made_once() {
        let sender = event_channel();
        let mut first = sender.subscribe();
        let mut second = sender.subscribe();
        sender
            .send(Published::new(ServerEvent::RewardsChanged))
            .unwrap();
        let (one, two) = (first.try_recv().unwrap(), second.try_recv().unwrap());
        assert!(Arc::ptr_eq(&one.0, &two.0));
        let (a, b) = (one.frame().unwrap(), two.frame().unwrap());
        assert_eq!(a.as_str(), r#"{"t":"rewards_changed"}"#);
        assert_eq!(a.as_str().as_ptr(), b.as_str().as_ptr());
    }

    #[test]
    fn the_limiter_counts_a_visitor_without_keeping_the_address() {
        let limiter = RateLimiter::new().unwrap();
        let start = limiter.state.lock().unwrap().key_born_ms;
        let visitor: IpAddr = "203.0.113.7".parse().unwrap();
        let other: IpAddr = "203.0.113.8".parse().unwrap();
        assert!(limiter.allow_at("t", visitor, 1, HOUR_MS * 4, start));
        assert!(!limiter.allow_at("t", visitor, 1, HOUR_MS * 4, start + 1));
        assert!(limiter.allow_at("t", other, 1, HOUR_MS * 4, start + 1));
        let fingerprints = limiter.state.lock().unwrap().entries.len();
        assert_eq!(fingerprints, 2);
    }

    #[test]
    fn one_ipv6_network_is_one_visitor_and_new_addresses_do_not_reset_the_count() {
        let limiter = RateLimiter::new().unwrap();
        let start = limiter.state.lock().unwrap().key_born_ms;
        let first: IpAddr = "2001:db8:1:2::1".parse().unwrap();
        let next: IpAddr = "2001:db8:1:2:ffff::9".parse().unwrap();
        assert!(limiter.allow_at("t", first, 1, HOUR_MS, start));
        assert!(!limiter.allow_at("t", next, 1, HOUR_MS, start + 1));
        // A flood of other addresses fills the table; the counter in use survives it.
        let busy: IpAddr = "203.0.113.7".parse().unwrap();
        assert!(limiter.allow_at("busy", busy, 1, HOUR_MS, start + 2));
        for n in 0..(MAX_LIMITER_KEYS - 1) as u32 {
            let stranger = IpAddr::V4(std::net::Ipv4Addr::from(0x0A00_0000 + n));
            limiter.allow_at("flood", stranger, 5, 1, start + 3);
        }
        assert!(!limiter.allow_at("busy", busy, 1, HOUR_MS, start + 10));
        assert!(limiter.state.lock().unwrap().entries.len() < MAX_LIMITER_KEYS);
    }

    #[test]
    fn fingerprints_and_counters_vanish_when_the_key_changes() {
        let limiter = RateLimiter::new().unwrap();
        let start = limiter.state.lock().unwrap().key_born_ms;
        let visitor: IpAddr = "203.0.113.7".parse().unwrap();
        assert!(limiter.allow_at("t", visitor, 1, HOUR_MS * 4, start));
        let before = limiter.state.lock().unwrap().key.fingerprint(visitor);
        assert!(limiter.allow_at("t", visitor, 1, HOUR_MS * 4, start + KEY_LIFETIME_MS));
        let state = limiter.state.lock().unwrap();
        assert_ne!(state.key.fingerprint(visitor), before);
        assert_eq!(state.entries.len(), 1);
    }
}
