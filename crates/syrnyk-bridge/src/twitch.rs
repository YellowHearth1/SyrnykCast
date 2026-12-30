//! Twitch connector: EventSub over WebSocket for reading, Helix for writing and moderating.

use crate::tokens::TokenCell;
use crate::{BridgeError, BridgeEvent, ChatModes, ModerationCommand, is_relayed_line, now_ms};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use syrnyk_core::chat::{AuthorBadge, ChatNotice, NoticeKind, ReplyHint};
use syrnyk_core::relay::leading_mention;
use syrnyk_core::{ChatAuthor, ChatMessage, Platform};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message as WsMessage;

/// Production Helix address.
pub const HELIX_URL: &str = "https://api.twitch.tv/helix";
/// Production EventSub address.
pub const EVENTSUB_URL: &str = "wss://eventsub.wss.twitch.tv/ws";
/// The largest EventSub frame taken.
const EVENTSUB_FRAME_BYTES: usize = 1024 * 1024;

/// True when `next` has the scheme, host and port of `configured`.
fn same_service(next: &str, configured: &str) -> bool {
    match (url::Url::parse(next), url::Url::parse(configured)) {
        (Ok(next), Ok(configured)) => {
            next.scheme() == configured.scheme()
                && next.host_str() == configured.host_str()
                && next.port_or_known_default() == configured.port_or_known_default()
        }
        _ => false,
    }
}
/// Production token endpoint.
pub const TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
/// Scopes the bot account must grant.
pub const BOT_SCOPES: &str = "user:read:chat user:write:chat user:bot moderator:manage:banned_users moderator:manage:chat_messages moderator:manage:announcements moderator:manage:shoutouts moderator:manage:warnings moderator:manage:chat_settings clips:edit";
/// Scopes the streamer's account must grant.
pub const BROADCASTER_SCOPES: &str = "channel:bot channel:moderate channel:manage:moderators channel:manage:vips channel:manage:broadcast moderator:read:followers channel:read:stream_key";
/// The permission to read the channel's stream key, for forwarding the broadcast (В-483).
pub const STREAM_KEY_SCOPE: &str = "channel:read:stream_key";

/// Used when Twitch does not announce a keepalive interval.
const DEFAULT_KEEPALIVE_SECONDS: u64 = 10;
/// How long Twitch has to take a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Extra time allowed on top of the announced keepalive.
const KEEPALIVE_GRACE_SECONDS: u64 = 5;
/// Number of EventSub message ids remembered for deduplication.
const SEEN_MESSAGES: usize = 512;
/// Longest pause between reconnection attempts.
const MAX_BACKOFF_SECONDS: u64 = 60;
/// Characters of the answered message kept for the reply line.
const REPLY_EXCERPT_CHARS: usize = 80;
/// Twitch accepts slow mode only between these values, in seconds.
const SLOW_MODE_SECONDS: (u32, u32) = (3, 120);
/// Shown for gifts and subscriptions made anonymously.
const ANONYMOUS_NAME: &str = "Анонім";
const CHAT_CONNECTED: &str = "чат підключено";
/// Everything the bot reads with its own `user:read:chat` permission.
const BOT_EVENTS: [&str; 5] = [
    "channel.chat.message",
    "channel.chat.message_delete",
    "channel.chat.notification",
    "channel.chat.clear",
    "channel.chat.clear_user_messages",
];

/// Everything the connector needs to know.
#[derive(Clone)]
pub struct TwitchConfig {
    /// Application id.
    pub client_id: String,
    /// Channel id of the streamer.
    pub broadcaster_id: String,
    /// Account id of the bot.
    pub bot_user_id: String,
    /// Helix address.
    pub helix_url: String,
    /// EventSub address.
    pub eventsub_url: String,
}

/// Most followers read back after a pause: one page of Twitch's list.
const FOLLOWS_CATCH_UP: &str = "100";

/// Twitch client.
#[derive(Clone)]
pub struct TwitchClient {
    config: TwitchConfig,
    http: reqwest::Client,
    bot: TokenCell,
    broadcaster: Option<TokenCell>,
    /// Whether the chat itself is being read, for [`Self::connection`].
    chat_up: Arc<AtomicBool>,
}

/// Result of publishing a chat line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentMessage {
    /// Id given by the platform.
    pub platform_message_id: String,
}

fn parse_time_ms(text: &str) -> Option<i64> {
    // RFC 3339 in UTC, as Twitch and YouTube send it: 2026-11-18T10:07:13.123Z.
    let (date, time) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    let time = time.trim_end_matches('Z');
    let time = time.split(['+']).next()?;
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut clock_parts = clock.split(':');
    let hour: i64 = clock_parts.next()?.parse().ok()?;
    let minute: i64 = clock_parts.next()?.parse().ok()?;
    let second: i64 = clock_parts.next()?.parse().ok()?;
    let millis: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    if !(0..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year.rem_euclid(400);
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some((days * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000 + millis)
}

/// Parses an RFC 3339 UTC timestamp into Unix milliseconds.
#[must_use]
pub fn timestamp_ms(text: &str) -> Option<i64> {
    parse_time_ms(text)
}

fn text_field(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}

fn has_badge(event: &Value, wanted: &str) -> bool {
    event["badges"]
        .as_array()
        .is_some_and(|badges| badges.iter().any(|badge| badge["set_id"] == wanted))
}

/// The version of a badge the chatter shows, such as months of subscription.
fn badge_of(event: &Value, wanted: &str) -> Option<String> {
    event["badges"]
        .as_array()?
        .iter()
        .find(|badge| badge["set_id"] == wanted)
        .and_then(|badge| badge["id"].as_str())
        .and_then(syrnyk_core::chat::badge_version)
}

/// The role badges whose Twitch pictures the site keeps and shows to people from Twitch
/// (В-693): the streamer, moderators and VIPs. Each has one version, `1`, in Twitch's global list.
pub const ROLE_BADGE_SETS: [&str; 3] = ["broadcaster", "moderator", "vip"];

/// The versions of one badge set in a Helix badge list.
fn set_versions(answer: &Value, set_id: &str) -> Vec<crate::BadgeImage> {
    let Some(set) = answer["data"]
        .as_array()
        .and_then(|sets| sets.iter().find(|set| set["set_id"] == set_id))
    else {
        return Vec::new();
    };
    set["versions"]
        .as_array()
        .map(|versions| {
            versions
                .iter()
                .filter_map(|version| {
                    Some(crate::BadgeImage {
                        set_id: set_id.to_owned(),
                        version: syrnyk_core::chat::badge_version(version["id"].as_str()?)?,
                        title: version["title"]
                            .as_str()
                            .unwrap_or_default()
                            .chars()
                            .take(100)
                            .collect(),
                        url: version["image_url_2x"].as_str()?.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The pictures to keep from Twitch's two badge lists: the channel's subscriber badge, or the
/// global one when the channel has none, and the global role badges at version `1`.
fn badge_pictures_from(channel: &Value, global: &Value) -> Vec<crate::BadgeImage> {
    let mut pictures = set_versions(channel, "subscriber");
    if pictures.is_empty() {
        pictures = set_versions(global, "subscriber");
    }
    for set in ROLE_BADGE_SETS {
        pictures.extend(
            set_versions(global, set)
                .into_iter()
                .filter(|picture| picture.version == "1"),
        );
    }
    pictures
}

/// Converts one EventSub notification into a bridge event.
#[must_use]
pub fn parse_notification(kind: &str, event: &Value, bot_user_id: &str) -> Option<BridgeEvent> {
    match kind {
        "channel.chat.message" => parse_chat(event, bot_user_id),
        "channel.chat.notification" => parse_channel_notice(event, bot_user_id),
        "channel.chat.clear" => Some(BridgeEvent::ChatCleared {
            platform: Platform::Twitch,
        }),
        "channel.chat.clear_user_messages" => Some(BridgeEvent::UserMessagesCleared {
            platform: Platform::Twitch,
            platform_user_id: text_field(event, "target_user_id")?,
        }),
        "channel.chat.message_delete" => Some(BridgeEvent::MessageDeleted {
            platform: Platform::Twitch,
            platform_message_id: text_field(event, "message_id")?,
        }),
        "channel.ban" => Some(BridgeEvent::UserBanned {
            platform: Platform::Twitch,
            platform_user_id: text_field(event, "user_id")?,
            display_name: text_field(event, "user_name").unwrap_or_default(),
            reason: text_field(event, "reason").unwrap_or_default(),
            until_ms: event["ends_at"].as_str().and_then(timestamp_ms),
        }),
        "channel.follow" => parse_follow(event),
        "channel.unban" => Some(BridgeEvent::UserUnbanned {
            platform: Platform::Twitch,
            platform_user_id: text_field(event, "user_id")?,
        }),
        _ => None,
    }
}

/// True for messages that a shared chat session brought from another channel.
fn from_other_channel(event: &Value) -> bool {
    event["source_broadcaster_user_id"]
        .as_str()
        .is_some_and(|source| Some(source) != event["broadcaster_user_id"].as_str())
}

fn author_badges(event: &Value) -> Vec<AuthorBadge> {
    let mut badges = Vec::new();
    if has_badge(event, "subscriber") || has_badge(event, "founder") {
        badges.push(AuthorBadge::Subscriber);
    }
    if has_badge(event, "vip") {
        badges.push(AuthorBadge::Vip);
    }
    badges
}

fn author_of(event: &Value, platform_user_id: String, display_name: String) -> ChatAuthor {
    ChatAuthor {
        sub_badge: badge_of(event, "subscriber"),
        // Empty for people who never chose a colour on Twitch.
        color: event["color"]
            .as_str()
            .and_then(syrnyk_core::chat::platform_color),
        platform_user_id,
        display_name,
        person_id: None,
        is_owner: has_badge(event, "broadcaster"),
        is_moderator: has_badge(event, "moderator"),
        handle: text_field(event, "chatter_user_login").unwrap_or_default(),
        badges: author_badges(event),
    }
}

/// Twitch puts `@parent` in front of a reply. The reply line already says who is answered.
fn without_reply_mention(text: &str, reply: &Value) -> String {
    let matches_parent = |mentioned: &str| {
        ["parent_user_login", "parent_user_name"]
            .iter()
            .any(|field| {
                reply[*field]
                    .as_str()
                    .is_some_and(|name| name.to_lowercase() == mentioned.to_lowercase())
            })
    };
    match leading_mention(text) {
        Some((mentioned, rest)) if !rest.is_empty() && matches_parent(mentioned) => rest.to_owned(),
        _ => text.to_owned(),
    }
}

fn reply_hint(reply: &Value) -> Option<ReplyHint> {
    Some(ReplyHint {
        author: reply["parent_user_name"].as_str()?.to_owned(),
        handle: reply["parent_user_login"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        excerpt: reply["parent_message_body"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(REPLY_EXCERPT_CHARS)
            .collect(),
    })
}

fn parse_chat(event: &Value, bot_user_id: &str) -> Option<BridgeEvent> {
    if from_other_channel(event) {
        return None;
    }
    let platform_user_id = text_field(event, "chatter_user_id")?;
    let reply = &event["reply"];
    let text = without_reply_mention(event["message"]["text"].as_str()?, reply);
    // The bot hears its own relayed lines; repeating them would create an endless loop.
    if platform_user_id == bot_user_id && is_relayed_line(&text) {
        return None;
    }
    let platform_message_id = text_field(event, "message_id")?;
    let display_name = text_field(event, "chatter_user_name")?;
    Some(BridgeEvent::Chat {
        message: Box::new(ChatMessage {
            id: format!("tw-{platform_message_id}"),
            platform: Platform::Twitch,
            platform_message_id: Some(platform_message_id),
            author: author_of(event, platform_user_id, display_name),
            text,
            reply_to: None,
            reply_hint: reply_hint(reply),
            notice: None,
            sent_at_ms: now_ms(),
            sticker: None,
            clip: None,
        }),
        reply_to_platform_id: reply["parent_message_id"].as_str().map(str::to_owned),
    })
}

fn number(value: &Value) -> u32 {
    value
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .unwrap_or(0)
}

fn sub_level(details: &Value) -> String {
    if details["is_prime"] == true {
        return "Prime".into();
    }
    match details["sub_tier"].as_str() {
        Some("2000") => "рівень 2".into(),
        Some("3000") => "рівень 3".into(),
        Some("1000") => "рівень 1".into(),
        _ => String::new(),
    }
}

/// Formats Twitch's `{value, decimal_place, currency}` amount.
fn money(amount: &Value) -> String {
    let (Some(value), Some(places), Some(currency)) = (
        amount["value"].as_u64(),
        amount["decimal_place"].as_u64(),
        amount["currency"].as_str(),
    ) else {
        return String::new();
    };
    let Some(divisor) = u32::try_from(places)
        .ok()
        .and_then(|p| 10_u64.checked_pow(p))
    else {
        return String::new();
    };
    let width = usize::try_from(places).unwrap_or(0);
    if width == 0 {
        return format!("{value} {currency}");
    }
    format!("{},{:0width$} {currency}", value / divisor, value % divisor)
}

fn notice_from(event: &Value) -> Option<ChatNotice> {
    let kind = event["notice_type"].as_str()?;
    // The same event also arrives for the channels it really belongs to.
    if kind.starts_with("shared_chat_") {
        return None;
    }
    let details = &event[kind];
    let (notice, count, amount, level) = match kind {
        "sub" => (
            NoticeKind::Subscription,
            0,
            String::new(),
            sub_level(details),
        ),
        "resub" => (
            NoticeKind::Subscription,
            number(&details["cumulative_months"]),
            String::new(),
            sub_level(details),
        ),
        "gift_paid_upgrade" | "prime_paid_upgrade" => (
            NoticeKind::Subscription,
            0,
            String::new(),
            sub_level(details),
        ),
        // One gift of a community gift repeats what the community notice already counted, so it
        // counts nothing itself; a gift on its own counts one in the gift ratings.
        "sub_gift" => (
            NoticeKind::Gift,
            u32::from(
                details["community_gift_id"]
                    .as_str()
                    .is_none_or(str::is_empty),
            ),
            String::new(),
            sub_level(details),
        ),
        "community_sub_gift" => (
            NoticeKind::Gift,
            number(&details["total"]),
            String::new(),
            sub_level(details),
        ),
        "pay_it_forward" => (NoticeKind::Gift, 1, String::new(), String::new()),
        "raid" => (
            NoticeKind::Raid,
            number(&details["viewer_count"]),
            String::new(),
            String::new(),
        ),
        "announcement" => (NoticeKind::Announcement, 0, String::new(), String::new()),
        "bits_badge_tier" => (
            NoticeKind::Support,
            0,
            format!("{} bits", number(&details["tier"])),
            String::new(),
        ),
        "charity_donation" => (
            NoticeKind::Support,
            0,
            money(&details["amount"]),
            String::new(),
        ),
        "watch_streak" | "modiversary" => (NoticeKind::Milestone, 0, String::new(), String::new()),
        _ => (NoticeKind::Other, 0, String::new(), String::new()),
    };
    let recipient = if kind == "sub_gift" {
        details["recipient_user_name"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    } else {
        String::new()
    };
    Some(ChatNotice {
        kind: notice,
        count,
        amount,
        level,
        detail: text_field(event, "system_message").unwrap_or_default(),
        recipient,
        choice: None,
    })
}

/// A new follower becomes a notice; the bot then thanks them in every chat, Twitch included.
fn parse_follow(event: &Value) -> Option<BridgeEvent> {
    let platform_user_id = text_field(event, "user_id")?;
    let display_name = text_field(event, "user_name")
        .or_else(|| text_field(event, "user_login"))
        .unwrap_or_default();
    let followed_at = event["followed_at"].as_str().and_then(timestamp_ms);
    Some(BridgeEvent::Chat {
        message: Box::new(ChatMessage {
            // One follow per person and moment, so a repeated delivery is stored once.
            id: format!(
                "tw-follow-{platform_user_id}-{}",
                followed_at.unwrap_or_default()
            ),
            platform: Platform::Twitch,
            platform_message_id: None,
            author: ChatAuthor {
                sub_badge: None,
                color: None,
                platform_user_id,
                display_name,
                person_id: None,
                is_owner: false,
                is_moderator: false,
                handle: text_field(event, "user_login").unwrap_or_default(),
                badges: Vec::new(),
            },
            text: String::new(),
            reply_to: None,
            reply_hint: None,
            notice: Some(ChatNotice {
                kind: NoticeKind::Follow,
                count: 0,
                amount: String::new(),
                level: String::new(),
                detail: String::new(),
                recipient: String::new(),
                choice: None,
            }),
            sent_at_ms: followed_at.unwrap_or_else(now_ms),
            sticker: None,
            clip: None,
        }),
        reply_to_platform_id: None,
    })
}

fn parse_channel_notice(event: &Value, bot_user_id: &str) -> Option<BridgeEvent> {
    let anonymous = event["chatter_is_anonymous"] == true;
    let platform_user_id = text_field(event, "chatter_user_id").unwrap_or_default();
    // The bot's own announcements are already on every platform.
    if from_other_channel(event) || (!anonymous && platform_user_id == bot_user_id) {
        return None;
    }
    let notice = notice_from(event)?;
    let platform_message_id = text_field(event, "message_id")?;
    let (platform_user_id, display_name) = if anonymous {
        ("anonymous".to_owned(), ANONYMOUS_NAME.to_owned())
    } else {
        (platform_user_id, text_field(event, "chatter_user_name")?)
    };
    Some(BridgeEvent::Chat {
        message: Box::new(ChatMessage {
            id: format!("tw-{platform_message_id}"),
            platform: Platform::Twitch,
            platform_message_id: Some(platform_message_id),
            author: author_of(event, platform_user_id, display_name),
            text: event["message"]["text"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            reply_to: None,
            reply_hint: None,
            notice: Some(notice),
            sent_at_ms: now_ms(),
            sticker: None,
            clip: None,
        }),
        reply_to_platform_id: None,
    })
}

fn chat_settings_body(modes: &ChatModes) -> Value {
    let mut body = json!({});
    if let Some(on) = modes.emote_only {
        body["emote_mode"] = json!(on);
    }
    if let Some(on) = modes.followers_only {
        body["follower_mode"] = json!(on);
    }
    if let Some(on) = modes.subscribers_only {
        body["subscriber_mode"] = json!(on);
    }
    if let Some(on) = modes.unique_messages {
        body["unique_chat_mode"] = json!(on);
    }
    if let Some(seconds) = modes.slow_seconds {
        body["slow_mode"] = json!(seconds > 0);
        if seconds > 0 {
            body["slow_mode_wait_time"] =
                json!(seconds.clamp(SLOW_MODE_SECONDS.0, SLOW_MODE_SECONDS.1));
        }
    }
    body
}

#[derive(Deserialize)]
struct Envelope {
    metadata: Metadata,
    #[serde(default)]
    payload: Value,
}

#[derive(Deserialize)]
struct Metadata {
    message_id: String,
    message_type: String,
    subscription_type: Option<String>,
}

/// Remembers delivered ids; EventSub may deliver a notification more than once.
#[derive(Default)]
struct SeenMessages {
    order: VecDeque<String>,
    ids: HashSet<String>,
}

impl SeenMessages {
    fn is_new(&mut self, id: &str) -> bool {
        if !self.ids.insert(id.to_owned()) {
            return false;
        }
        self.order.push_back(id.to_owned());
        if self.order.len() > SEEN_MESSAGES
            && let Some(old) = self.order.pop_front()
        {
            self.ids.remove(&old);
        }
        true
    }
}

enum SessionEnd {
    Reconnect(String),
    Lost(String),
}

impl TwitchClient {
    /// Creates a client. `broadcaster` enables ban synchronisation from Twitch.
    #[must_use]
    pub fn new(
        config: TwitchConfig,
        http: reqwest::Client,
        bot: TokenCell,
        broadcaster: Option<TokenCell>,
    ) -> Self {
        Self {
            config,
            http,
            bot,
            broadcaster,
            chat_up: Arc::default(),
        }
    }

    /// The accounts this client speaks for.
    pub(crate) fn tokens(&self) -> Vec<TokenCell> {
        let mut accounts = vec![self.bot.clone()];
        accounts.extend(self.broadcaster.clone());
        accounts
    }

    /// What the panel hears about a connection that came up or was lost. The chat decides whether
    /// Twitch is connected. The streamer's own events (bans, follows) come over a second connection:
    /// its trouble is named, and does not make a working chat look broken.
    fn connection(&self, streamers: bool, up: bool, detail: &str) -> Option<BridgeEvent> {
        if !streamers {
            self.chat_up.store(up, Ordering::Relaxed);
        }
        let detail = match (streamers, up) {
            (true, _) if !self.chat_up.load(Ordering::Relaxed) => return None,
            (true, false) => {
                format!("{CHAT_CONNECTED}, але бани й фоловери з Twitch не надходять: {detail}")
            }
            (_, true) => CHAT_CONNECTED.to_owned(),
            (false, false) => detail.to_owned(),
        };
        Some(BridgeEvent::Connection {
            platform: Platform::Twitch,
            connected: streamers || up,
            detail,
        })
    }

    async fn helix(
        &self,
        cell: &TokenCell,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<reqwest::Response, BridgeError> {
        let mut token = cell.access_token().await?;
        for attempt in 0..2 {
            let mut request = self
                .http
                .request(method.clone(), format!("{}{path}", self.config.helix_url))
                .query(query)
                .bearer_auth(&token)
                .header("Client-Id", &self.config.client_id);
            if let Some(body) = body {
                request = request.json(body);
            }
            let response = request.send().await?;
            if response.status().as_u16() == 401 && attempt == 0 {
                token = cell.renew_after_rejection(&token).await?;
                continue;
            }
            return Self::check(response).await;
        }
        Err(BridgeError::Reauthorize)
    }

    async fn check(response: reqwest::Response) -> Result<reqwest::Response, BridgeError> {
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status().as_u16();
        let body: Value = response.json().await.unwrap_or_default();
        let detail = body["message"]
            .as_str()
            .unwrap_or("request refused")
            .to_owned();
        Err(BridgeError::Rejected {
            platform: "Twitch",
            status,
            detail,
        })
    }

    /// Follows that came while nobody listened (requirement В-481): the channel's newest followers
    /// after `since_ms`, oldest first, as the same events EventSub sends. Twitch does not repeat
    /// events missed while the site was off, but its follower list keeps them. Needs the
    /// streamer's account; without it there is nothing to read.
    ///
    /// # Errors
    /// Fails when Twitch refuses, for example when the account lacks the follower scope.
    pub async fn follows_since(&self, since_ms: i64) -> Result<Vec<BridgeEvent>, BridgeError> {
        let Some(cell) = &self.broadcaster else {
            return Ok(Vec::new());
        };
        let response = self
            .helix(
                cell,
                reqwest::Method::GET,
                "/channels/followers",
                &[
                    ("broadcaster_id", self.config.broadcaster_id.as_str()),
                    ("first", FOLLOWS_CATCH_UP),
                ],
                None,
            )
            .await?;
        let body: Value = response.json().await?;
        let mut events: Vec<BridgeEvent> = body["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|follower| {
                follower["followed_at"]
                    .as_str()
                    .and_then(timestamp_ms)
                    .is_some_and(|at| at > since_ms)
            })
            .filter_map(parse_follow)
            .collect();
        // Twitch lists the newest first; the chat shows them in the order they happened.
        events.reverse();
        Ok(events)
    }

    /// Publishes a chat line as the bot.
    ///
    /// # Errors
    /// Fails when Twitch refuses or silently drops the message.
    pub async fn send_message(
        &self,
        text: &str,
        reply_to: Option<&str>,
    ) -> Result<SentMessage, BridgeError> {
        let mut body = json!({
            "broadcaster_id": self.config.broadcaster_id,
            "sender_id": self.config.bot_user_id,
            "message": text,
        });
        if let Some(parent) = reply_to {
            body["reply_parent_message_id"] = json!(parent);
        }
        let response = self
            .helix(
                &self.bot,
                reqwest::Method::POST,
                "/chat/messages",
                &[],
                Some(&body),
            )
            .await?;
        let value: Value = response.json().await?;
        let entry = &value["data"][0];
        if entry["is_sent"].as_bool() != Some(true) {
            let detail = entry["drop_reason"]["message"]
                .as_str()
                .unwrap_or("message dropped")
                .to_owned();
            return Err(BridgeError::Rejected {
                platform: "Twitch",
                status: 200,
                detail,
            });
        }
        let platform_message_id = entry["message_id"].as_str().unwrap_or_default().to_owned();
        Ok(SentMessage {
            platform_message_id,
        })
    }

    fn streamer(&self) -> Result<&TokenCell, BridgeError> {
        self.broadcaster
            .as_ref()
            .ok_or(BridgeError::Unavailable("акаунт каналу не підключено"))
    }

    /// Runs a request that only the channel's own account may make.
    async fn as_streamer(
        &self,
        method: reqwest::Method,
        path: &str,
        user_id: &str,
    ) -> Result<(), BridgeError> {
        let query = [
            ("broadcaster_id", self.config.broadcaster_id.as_str()),
            ("user_id", user_id),
        ];
        self.helix(self.streamer()?, method, path, &query, None)
            .await
            .map(|_| ())
    }

    /// The pictures of the channel's subscriber badge (Twitch's own when the channel has none)
    /// and of the role badges in [`ROLE_BADGE_SETS`], version `1`.
    ///
    /// # Errors
    /// Fails when Twitch refuses or cannot be reached.
    pub async fn badge_pictures(&self) -> Result<Vec<crate::BadgeImage>, BridgeError> {
        let query = [("broadcaster_id", self.config.broadcaster_id.as_str())];
        let channel: Value = self
            .helix(
                &self.bot,
                reqwest::Method::GET,
                "/chat/badges",
                &query,
                None,
            )
            .await?
            .json()
            .await?;
        let global: Value = self
            .helix(
                &self.bot,
                reqwest::Method::GET,
                "/chat/badges/global",
                &[],
                None,
            )
            .await?
            .json()
            .await?;
        Ok(badge_pictures_from(&channel, &global))
    }

    /// The channel's stream key, read with the streamer's account.
    ///
    /// # Errors
    /// Fails without the channel's account, without the permission or when Twitch refuses.
    pub async fn stream_key(&self) -> Result<crate::IngestKey, BridgeError> {
        let query = [("broadcaster_id", self.config.broadcaster_id.as_str())];
        let answer: Value = self
            .helix(
                self.streamer()?,
                reqwest::Method::GET,
                "/streams/key",
                &query,
                None,
            )
            .await?
            .json()
            .await?;
        let key = answer["data"][0]["stream_key"]
            .as_str()
            .filter(|key| !key.is_empty())
            .ok_or(BridgeError::Unavailable("Twitch не дав ключ етеру"))?;
        Ok(crate::IngestKey {
            server: None,
            key: key.to_owned(),
            label: "Twitch".to_owned(),
        })
    }

    /// Changes the title and, when Twitch knows the name, the category.
    async fn update_stream(
        &self,
        title: &str,
        category: &str,
    ) -> Result<Option<String>, BridgeError> {
        let cell = self.streamer()?;
        let mut body = json!({ "title": title });
        let mut note = None;
        if !category.is_empty() {
            let found: Value = self
                .helix(
                    cell,
                    reqwest::Method::GET,
                    "/games",
                    &[("name", category)],
                    None,
                )
                .await?
                .json()
                .await?;
            match found["data"][0]["id"].as_str() {
                Some(id) => body["game_id"] = json!(id),
                None => note = Some("Twitch не знає такої категорії, її не змінено".to_owned()),
            }
        }
        let query = [("broadcaster_id", self.config.broadcaster_id.as_str())];
        self.helix(
            cell,
            reqwest::Method::PATCH,
            "/channels",
            &query,
            Some(&body),
        )
        .await?;
        Ok(note)
    }

    /// Carries out a moderation order as the bot.
    ///
    /// # Errors
    /// Fails when the bot lacks rights or the target cannot be moderated.
    pub async fn moderate(
        &self,
        command: &ModerationCommand,
    ) -> Result<Option<String>, BridgeError> {
        let channel = [
            ("broadcaster_id", self.config.broadcaster_id.as_str()),
            ("moderator_id", self.config.bot_user_id.as_str()),
        ];
        match command {
            ModerationCommand::Ban {
                platform_user_id,
                seconds,
                reason,
            } => {
                let reason: String = reason.chars().take(500).collect();
                let mut data = json!({ "user_id": platform_user_id, "reason": reason });
                if let Some(seconds) = seconds {
                    data["duration"] = json!((*seconds).clamp(1, 1_209_600));
                }
                let body = json!({ "data": data });
                self.helix(
                    &self.bot,
                    reqwest::Method::POST,
                    "/moderation/bans",
                    &channel,
                    Some(&body),
                )
                .await?;
            }
            ModerationCommand::Unban {
                platform_user_id, ..
            } => {
                let query = [
                    channel[0],
                    channel[1],
                    ("user_id", platform_user_id.as_str()),
                ];
                self.helix(
                    &self.bot,
                    reqwest::Method::DELETE,
                    "/moderation/bans",
                    &query,
                    None,
                )
                .await?;
            }
            ModerationCommand::DeleteMessage {
                platform_message_id,
            } => {
                let query = [
                    channel[0],
                    channel[1],
                    ("message_id", platform_message_id.as_str()),
                ];
                self.helix(
                    &self.bot,
                    reqwest::Method::DELETE,
                    "/moderation/chat",
                    &query,
                    None,
                )
                .await?;
            }
            ModerationCommand::Warn {
                platform_user_id,
                reason,
            } => {
                let reason: String = reason.chars().take(500).collect();
                let body = json!({ "data": { "user_id": platform_user_id, "reason": reason } });
                self.helix(
                    &self.bot,
                    reqwest::Method::POST,
                    "/moderation/warnings",
                    &channel,
                    Some(&body),
                )
                .await?;
            }
            ModerationCommand::AddModerator { platform_user_id } => {
                self.as_streamer(
                    reqwest::Method::POST,
                    "/moderation/moderators",
                    platform_user_id,
                )
                .await?;
            }
            ModerationCommand::RemoveModerator { platform_user_id } => {
                self.as_streamer(
                    reqwest::Method::DELETE,
                    "/moderation/moderators",
                    platform_user_id,
                )
                .await?;
            }
            ModerationCommand::AddVip { platform_user_id } => {
                self.as_streamer(reqwest::Method::POST, "/channels/vips", platform_user_id)
                    .await?;
            }
            ModerationCommand::RemoveVip { platform_user_id } => {
                self.as_streamer(reqwest::Method::DELETE, "/channels/vips", platform_user_id)
                    .await?;
            }
            ModerationCommand::Shoutout { platform_user_id } => {
                let query = [
                    ("from_broadcaster_id", self.config.broadcaster_id.as_str()),
                    ("to_broadcaster_id", platform_user_id.as_str()),
                    ("moderator_id", self.config.bot_user_id.as_str()),
                ];
                self.helix(
                    &self.bot,
                    reqwest::Method::POST,
                    "/chat/shoutouts",
                    &query,
                    None,
                )
                .await?;
            }
            ModerationCommand::Announce { text } => {
                let body = json!({ "message": text });
                self.helix(
                    &self.bot,
                    reqwest::Method::POST,
                    "/chat/announcements",
                    &channel,
                    Some(&body),
                )
                .await?;
            }
            ModerationCommand::ClearChat => {
                self.helix(
                    &self.bot,
                    reqwest::Method::DELETE,
                    "/moderation/chat",
                    &channel,
                    None,
                )
                .await?;
            }
            ModerationCommand::SetChatModes(modes) => {
                let body = chat_settings_body(modes);
                self.helix(
                    &self.bot,
                    reqwest::Method::PATCH,
                    "/chat/settings",
                    &channel,
                    Some(&body),
                )
                .await?;
            }
            ModerationCommand::UpdateStream { title, category } => {
                return self.update_stream(title, category).await;
            }
            ModerationCommand::CreateClip { seconds } => {
                let duration = seconds.to_string();
                let query = [
                    ("broadcaster_id", self.config.broadcaster_id.as_str()),
                    ("duration", duration.as_str()),
                ];
                let answer: Value = self
                    .helix(&self.bot, reqwest::Method::POST, "/clips", &query, None)
                    .await?
                    .json()
                    .await?;
                let id = answer["data"][0]["id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .ok_or(BridgeError::Unavailable("Twitch не назвав кліп"))?;
                return Ok(Some(id.to_owned()));
            }
        }
        Ok(None)
    }

    async fn subscribe(
        &self,
        cell: &TokenCell,
        session_id: &str,
        kind: &str,
        condition: Value,
    ) -> Result<(), BridgeError> {
        // `channel.follow` exists only in version 2; every other event used here is version 1.
        let version = if kind == "channel.follow" { "2" } else { "1" };
        let body = json!({
            "type": kind,
            "version": version,
            "condition": condition,
            "transport": { "method": "websocket", "session_id": session_id },
        });
        self.helix(
            cell,
            reqwest::Method::POST,
            "/eventsub/subscriptions",
            &[],
            Some(&body),
        )
        .await
        .map(|_| ())
    }

    async fn subscribe_bot(&self, session_id: &str) -> Result<(), BridgeError> {
        let condition = json!({
            "broadcaster_user_id": self.config.broadcaster_id,
            "user_id": self.config.bot_user_id,
        });
        for kind in BOT_EVENTS {
            self.subscribe(&self.bot, session_id, kind, condition.clone())
                .await?;
        }
        Ok(())
    }

    async fn subscribe_broadcaster(
        &self,
        cell: &TokenCell,
        session_id: &str,
    ) -> Result<(), BridgeError> {
        let condition = json!({ "broadcaster_user_id": self.config.broadcaster_id });
        for kind in ["channel.ban", "channel.unban"] {
            self.subscribe(cell, session_id, kind, condition.clone())
                .await?;
        }
        // Follows need a scope that accounts linked before November 2026 do not have. Without it
        // everything else keeps working and the admin page asks to link the channel again.
        let follows = json!({
            "broadcaster_user_id": self.config.broadcaster_id,
            "moderator_user_id": self.config.broadcaster_id,
        });
        if let Err(error) = self
            .subscribe(cell, session_id, "channel.follow", follows)
            .await
        {
            tracing::warn!(%error, "Twitch follows are not available; link the channel again");
        }
        Ok(())
    }

    /// Reads chat until the event channel closes, reconnecting as needed.
    pub async fn run(self, events: mpsc::Sender<BridgeEvent>) {
        let chat = self.clone().run_stream(None, events.clone());
        match self.broadcaster.clone() {
            Some(cell) => {
                tokio::join!(chat, self.run_stream(Some(cell), events));
            }
            None => chat.await,
        }
    }

    async fn run_stream(self, broadcaster: Option<TokenCell>, events: mpsc::Sender<BridgeEvent>) {
        let mut url = self.config.eventsub_url.clone();
        let mut needs_subscribe = true;
        let mut seen = SeenMessages::default();
        let mut failures: u32 = 0;
        while !events.is_closed() {
            let outcome = self
                .session(
                    &url,
                    needs_subscribe,
                    broadcaster.as_ref(),
                    &events,
                    &mut seen,
                    &mut failures,
                )
                .await;
            match outcome {
                SessionEnd::Reconnect(next) => {
                    // Subscriptions move with Twitch's reconnect URL.
                    url = next;
                    needs_subscribe = false;
                }
                SessionEnd::Lost(detail) => {
                    url = self.config.eventsub_url.clone();
                    needs_subscribe = true;
                    failures += 1;
                    if let Some(lost) = self.connection(broadcaster.is_some(), false, &detail)
                        && events.send(lost).await.is_err()
                    {
                        return;
                    }
                    sleep(Duration::from_secs(
                        (1_u64 << failures.min(6)).min(MAX_BACKOFF_SECONDS),
                    ))
                    .await;
                }
            }
        }
    }

    async fn session(
        &self,
        url: &str,
        needs_subscribe: bool,
        broadcaster: Option<&TokenCell>,
        events: &mpsc::Sender<BridgeEvent>,
        seen: &mut SeenMessages,
        failures: &mut u32,
    ) -> SessionEnd {
        // EventSub frames are small; the library would otherwise take 64 MiB.
        let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(EVENTSUB_FRAME_BYTES))
            .max_frame_size(Some(EVENTSUB_FRAME_BYTES));
        let connecting = tokio_tungstenite::connect_async_with_config(url, Some(config), false);
        let Ok(Ok((mut socket, _))) = timeout(CONNECT_TIMEOUT, connecting).await else {
            return SessionEnd::Lost("не вдалося з'єднатися з EventSub".into());
        };
        let mut keepalive =
            Duration::from_secs(DEFAULT_KEEPALIVE_SECONDS + KEEPALIVE_GRACE_SECONDS);
        loop {
            let frame = match timeout(keepalive, socket.next()).await {
                Ok(Some(Ok(frame))) => frame,
                Ok(Some(Err(_))) | Ok(None) => {
                    return SessionEnd::Lost("EventSub закрив з'єднання".into());
                }
                Err(_) => return SessionEnd::Lost("EventSub перестав відповідати".into()),
            };
            let text = match frame {
                WsMessage::Text(text) => text,
                WsMessage::Ping(payload) => {
                    if socket.send(WsMessage::Pong(payload)).await.is_err() {
                        return SessionEnd::Lost("не вдалося відповісти на ping".into());
                    }
                    continue;
                }
                WsMessage::Close(_) => return SessionEnd::Lost("EventSub закрив з'єднання".into()),
                _ => continue,
            };
            let Ok(envelope) = serde_json::from_str::<Envelope>(text.as_str()) else {
                continue;
            };
            match envelope.metadata.message_type.as_str() {
                "session_welcome" => {
                    let session = &envelope.payload["session"];
                    if let Some(seconds) = session["keepalive_timeout_seconds"].as_u64() {
                        keepalive = Duration::from_secs(seconds + KEEPALIVE_GRACE_SECONDS);
                    }
                    let Some(session_id) = session["id"].as_str() else {
                        return SessionEnd::Lost("EventSub не надав сеанс".into());
                    };
                    if needs_subscribe {
                        let result = match broadcaster {
                            Some(cell) => self.subscribe_broadcaster(cell, session_id).await,
                            None => self.subscribe_bot(session_id).await,
                        };
                        if let Err(error) = result {
                            return SessionEnd::Lost(error.to_string());
                        }
                    }
                    *failures = 0;
                    if let Some(connected) = self.connection(broadcaster.is_some(), true, "")
                        && events.send(connected).await.is_err()
                    {
                        return SessionEnd::Lost("зупинка".into());
                    }
                }
                "session_reconnect" => {
                    // Only an address of the same service is followed: a reconnect elsewhere
                    // would take the subscriptions and the chat with it.
                    if let Some(next) = envelope.payload["session"]["reconnect_url"].as_str()
                        && same_service(next, &self.config.eventsub_url)
                    {
                        return SessionEnd::Reconnect(next.to_owned());
                    }
                }
                "notification" => {
                    if !seen.is_new(&envelope.metadata.message_id) {
                        continue;
                    }
                    let kind = envelope
                        .metadata
                        .subscription_type
                        .as_deref()
                        .unwrap_or_default();
                    if let Some(event) = parse_notification(
                        kind,
                        &envelope.payload["event"],
                        &self.config.bot_user_id,
                    ) && events.send(event).await.is_err()
                    {
                        return SessionEnd::Lost("зупинка".into());
                    }
                }
                "revocation" => {
                    return SessionEnd::Lost(
                        "Twitch відкликав підписку, перевірте права бота".into(),
                    );
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The streamer's second connection fails when, for example, the account was linked long ago and
    /// lacks a permission. The chat works all the same.
    #[test]
    fn trouble_with_bans_and_follows_does_not_make_the_chat_look_broken() {
        let (events, _received) = mpsc::channel(1);
        let app = crate::tokens::OAuthApp {
            client_id: String::new(),
            client_secret: String::new(),
            token_url: String::new(),
        };
        let tokens = crate::OAuthTokens {
            access_token: String::new(),
            refresh_token: None,
            expires_at_ms: 0,
            scopes: Vec::new(),
        };
        let http = reqwest::Client::new();
        let cell = TokenCell::new(
            crate::AccountKind::TwitchBot,
            app,
            http.clone(),
            tokens,
            events,
        );
        let config = TwitchConfig {
            client_id: String::new(),
            broadcaster_id: String::new(),
            bot_user_id: String::new(),
            helix_url: String::new(),
            eventsub_url: String::new(),
        };
        let client = TwitchClient::new(config, http, cell, None);
        let hear = |streamers, up, detail| match client.connection(streamers, up, detail) {
            Some(BridgeEvent::Connection {
                connected, detail, ..
            }) => Some((connected, detail)),
            _ => None,
        };
        // Before the chat is there, only the chat speaks.
        assert_eq!(hear(true, false, "403"), None);
        assert_eq!(hear(false, true, ""), Some((true, CHAT_CONNECTED.into())));
        let (connected, detail) = hear(true, false, "403").unwrap();
        assert!(connected && detail.contains("фоловери") && detail.ends_with("403"));
        assert_eq!(hear(true, true, ""), Some((true, CHAT_CONNECTED.into())));
        assert_eq!(hear(false, false, "зник"), Some((false, "зник".into())));
        assert_eq!(hear(true, true, ""), None);
    }

    #[test]
    fn eventsub_reconnects_only_to_the_same_service() {
        assert!(same_service(
            "wss://eventsub.wss.twitch.tv/ws?id=abc",
            EVENTSUB_URL
        ));
        assert!(!same_service("wss://example.org/ws", EVENTSUB_URL));
        assert!(!same_service(
            "ws://eventsub.wss.twitch.tv/ws",
            EVENTSUB_URL
        ));
        assert!(!same_service(
            "wss://eventsub.wss.twitch.tv:8443/ws",
            EVENTSUB_URL
        ));
        assert!(!same_service("not a url", EVENTSUB_URL));
    }

    fn version(id: &str, url: &str) -> Value {
        json!({"id": id, "title": format!("v{id}"), "image_url_2x": url})
    }

    #[test]
    fn role_badges_come_from_the_global_list_at_version_1() {
        let global = json!({"data": [
            {"set_id": "subscriber", "versions": [version("0", "g/sub0")]},
            {"set_id": "moderator", "versions": [version("1", "g/mod1")]},
            {"set_id": "vip", "versions": [version("1", "g/vip1"), version("2", "g/vip2")]},
            {"set_id": "broadcaster", "versions": [version("1", "g/b1")]},
            {"set_id": "staff", "versions": [version("1", "g/staff")]},
        ]});
        let channel =
            json!({"data": [{"set_id": "subscriber", "versions": [version("3", "c/sub3")]}]});
        let kept: Vec<(String, String, String)> = badge_pictures_from(&channel, &global)
            .into_iter()
            .map(|picture| (picture.set_id, picture.version, picture.url))
            .collect();
        let owned = |set: &str, version: &str, url: &str| {
            (set.to_owned(), version.to_owned(), url.to_owned())
        };
        assert_eq!(
            kept,
            vec![
                owned("subscriber", "3", "c/sub3"),
                owned("broadcaster", "1", "g/b1"),
                owned("moderator", "1", "g/mod1"),
                owned("vip", "1", "g/vip1"),
            ]
        );
        // A channel without its own subscriber badge shows Twitch's.
        let kept = badge_pictures_from(&json!({"data": []}), &global);
        assert_eq!(kept[0].url, "g/sub0");
        assert_eq!(kept.len(), 4);
    }

    #[test]
    fn a_follow_becomes_a_notice_with_the_name() {
        let event = json!({
            "user_id": "1234", "user_login": "smertxaxlam", "user_name": "SmertXaxlam",
            "broadcaster_user_id": "99", "followed_at": "2026-11-19T12:00:00.000000000Z",
        });
        let Some(BridgeEvent::Chat { message, .. }) =
            parse_notification("channel.follow", &event, "bot")
        else {
            panic!("a follow must become a chat notice");
        };
        assert_eq!(
            message.notice.as_ref().map(|notice| notice.kind),
            Some(NoticeKind::Follow)
        );
        assert_eq!(message.author.display_name, "SmertXaxlam");
        assert_eq!(message.id, "tw-follow-1234-1795089600000");
        assert!(BROADCASTER_SCOPES.contains("moderator:read:followers"));
    }

    fn chat(user: &str, text: &str) -> Value {
        json!({
            "chatter_user_id": user,
            "chatter_user_name": "Олена",
            "message_id": "abc",
            "message": { "text": text },
            "badges": [{ "set_id": "moderator", "id": "1", "info": "" }],
            "reply": { "parent_message_id": "parent" },
        })
    }

    #[test]
    fn chat_notification_becomes_a_message() {
        let event = parse_notification("channel.chat.message", &chat("7", "привіт"), "99");
        let Some(BridgeEvent::Chat {
            message,
            reply_to_platform_id,
        }) = event
        else {
            panic!("no chat event")
        };
        assert_eq!(message.text, "привіт");
        assert!(message.author.is_moderator);
        assert!(!message.author.is_owner);
        assert_eq!(reply_to_platform_id.as_deref(), Some("parent"));
    }

    #[test]
    fn a_native_reply_loses_its_mention_and_keeps_who_was_answered() {
        let mut event = chat("7", "@Taras_K дякую");
        event["chatter_user_login"] = json!("olena");
        event["reply"] = json!({
            "parent_message_id": "parent", "parent_user_name": "Taras_K",
            "parent_user_login": "taras_k", "parent_message_body": "привіт усім",
        });
        let Some(BridgeEvent::Chat { message, .. }) =
            parse_notification("channel.chat.message", &event, "99")
        else {
            panic!("no chat event")
        };
        assert_eq!(message.text, "дякую");
        assert_eq!(message.author.handle, "olena");
        let hint = message.reply_hint.unwrap();
        assert_eq!(
            (hint.handle.as_str(), hint.excerpt.as_str()),
            ("taras_k", "привіт усім")
        );
    }

    #[test]
    fn a_mention_of_someone_else_stays_in_the_reply() {
        let mut event = chat("7", "@Oksana глянь");
        event["reply"] =
            json!({"parent_message_id": "p", "parent_user_name": "T", "parent_user_login": "t"});
        let Some(BridgeEvent::Chat { message, .. }) =
            parse_notification("channel.chat.message", &event, "99")
        else {
            panic!("no chat event")
        };
        assert_eq!(message.text, "@Oksana глянь");
    }

    fn notice(kind: &str, details: Value) -> Value {
        let mut event = json!({
            "broadcaster_user_id": "1", "chatter_user_id": "7", "chatter_user_name": "Олена",
            "chatter_user_login": "olena", "chatter_is_anonymous": false, "message_id": "n1",
            "notice_type": kind, "system_message": "Олена did it", "message": {"text": "ура"}, "badges": [],
        });
        event[kind] = details;
        event
    }

    fn parsed_notice(event: &Value) -> ChatNotice {
        let Some(BridgeEvent::Chat { message, .. }) =
            parse_notification("channel.chat.notification", event, "99")
        else {
            panic!("no notice")
        };
        message.notice.unwrap()
    }

    #[test]
    fn channel_events_become_notices() {
        let resub = parsed_notice(&notice(
            "resub",
            json!({"cumulative_months": 12, "sub_tier": "2000"}),
        ));
        assert_eq!(
            (resub.kind, resub.count, resub.level.as_str()),
            (NoticeKind::Subscription, 12, "рівень 2")
        );
        let raid = parsed_notice(&notice("raid", json!({"viewer_count": 150})));
        assert_eq!((raid.kind, raid.count), (NoticeKind::Raid, 150));
        let gift = parsed_notice(&notice(
            "community_sub_gift",
            json!({"total": 5, "sub_tier": "1000"}),
        ));
        assert_eq!((gift.kind, gift.count), (NoticeKind::Gift, 5));
        // Each gift of that community gift names its recipient and counts nothing again.
        let part = parsed_notice(&notice(
            "sub_gift",
            json!({"sub_tier": "1000", "recipient_user_name": "Оксана", "community_gift_id": "123"}),
        ));
        assert_eq!((part.count, part.recipient.as_str()), (0, "Оксана"));
        let single = parsed_notice(&notice(
            "sub_gift",
            json!({"sub_tier": "1000", "recipient_user_name": "Тарас", "community_gift_id": null}),
        ));
        assert_eq!((single.count, single.recipient.as_str()), (1, "Тарас"));
        let charity = parsed_notice(&notice(
            "charity_donation",
            json!({"amount": {"value": 1250, "decimal_place": 2, "currency": "EUR"}}),
        ));
        assert_eq!(charity.amount, "12,50 EUR");
    }

    #[test]
    fn foreign_and_own_events_are_skipped() {
        let shared = notice("shared_chat_raid", json!({}));
        assert_eq!(
            parse_notification("channel.chat.notification", &shared, "99"),
            None
        );
        let mut foreign = notice("sub", json!({}));
        foreign["source_broadcaster_user_id"] = json!("2");
        assert_eq!(
            parse_notification("channel.chat.notification", &foreign, "99"),
            None
        );
        let own = notice("announcement", json!({"color": "PRIMARY"}));
        assert_eq!(
            parse_notification("channel.chat.notification", &own, "7"),
            None
        );
        let mut message = chat("7", "з іншого каналу");
        message["broadcaster_user_id"] = json!("1");
        message["source_broadcaster_user_id"] = json!("2");
        assert_eq!(
            parse_notification("channel.chat.message", &message, "99"),
            None
        );
    }

    #[test]
    fn anonymous_gifts_have_no_account() {
        let mut event = notice("community_sub_gift", json!({"total": 1}));
        event["chatter_is_anonymous"] = json!(true);
        event["chatter_user_id"] = Value::Null;
        event["chatter_user_name"] = Value::Null;
        let Some(BridgeEvent::Chat { message, .. }) =
            parse_notification("channel.chat.notification", &event, "99")
        else {
            panic!("no notice")
        };
        assert_eq!(message.author.display_name, ANONYMOUS_NAME);
    }

    #[test]
    fn chat_modes_map_to_twitch_fields() {
        let modes = ChatModes {
            emote_only: Some(true),
            slow_seconds: Some(1),
            ..ChatModes::default()
        };
        assert_eq!(
            chat_settings_body(&modes),
            json!({"emote_mode": true, "slow_mode": true, "slow_mode_wait_time": 3})
        );
        let off = ChatModes {
            slow_seconds: Some(0),
            ..ChatModes::default()
        };
        assert_eq!(chat_settings_body(&off), json!({"slow_mode": false}));
    }

    #[test]
    fn the_bots_relayed_lines_do_not_come_back() {
        assert_eq!(
            parse_notification("channel.chat.message", &chat("99", "[YT] Тарас: так"), "99"),
            None
        );
        assert!(
            parse_notification("channel.chat.message", &chat("99", "звичайне"), "99").is_some()
        );
    }

    #[test]
    fn timeout_end_is_converted_to_milliseconds() {
        // Value computed independently: date -u -d 2026-11-18T10:07:13Z +%s gives 1794996433.
        assert_eq!(
            timestamp_ms("2026-11-18T10:07:13Z"),
            Some(1_794_996_433_000)
        );
        assert_eq!(
            timestamp_ms("2026-11-18T10:07:13.5Z"),
            Some(1_794_996_433_500)
        );
        for odd in [
            "9223372036854775807-01-01T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-11-18T9223372036854775807:00:00Z",
            "2026-11-18T10:07:-9223372036854775808Z",
        ] {
            assert_eq!(timestamp_ms(odd), None, "{odd}");
        }
        let event = json!({"user_id": "5", "user_name": "x", "reason": "", "ends_at": "2026-11-18T10:07:13Z"});
        let Some(BridgeEvent::UserBanned { until_ms, .. }) =
            parse_notification("channel.ban", &event, "1")
        else {
            panic!("no ban event")
        };
        assert_eq!(until_ms, Some(1_794_996_433_000));
    }

    #[test]
    fn repeated_deliveries_are_recognised() {
        let mut seen = SeenMessages::default();
        assert!(seen.is_new("a"));
        assert!(!seen.is_new("a"));
    }
}
