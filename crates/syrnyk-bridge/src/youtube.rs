//! YouTube connector: gRPC stream for reading, Data API for writing and moderating.

use crate::tokens::TokenCell;
use crate::twitch::{SentMessage, timestamp_ms};
use crate::youtube_proto as proto;
use crate::{BridgeError, BridgeEvent, ModerationCommand, is_relayed_line, now_ms};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use syrnyk_core::chat::{AuthorBadge, ChatNotice, NoticeKind};
use syrnyk_core::pacing::{
    QuotaBudget, QuotaUse, YOUTUBE_BAN_COST, YOUTUBE_BROADCAST_COST, YOUTUBE_DAILY_QUOTA,
    YOUTUBE_INSERT_COST, YOUTUBE_STREAM_COST,
};
use syrnyk_core::{ChatAuthor, ChatMessage, Platform};
use tokio::sync::{Mutex, mpsc};
use tokio::time::{MissedTickBehavior, sleep};
use tonic::codegen::http::uri::PathAndQuery;
use tonic::metadata::MetadataValue;
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tonic_prost::ProstCodec;

/// Production Data API address.
pub const DATA_API_URL: &str = "https://www.googleapis.com/youtube/v3";
/// Production gRPC address.
pub const GRPC_URL: &str = "https://youtube.googleapis.com";
/// Production token endpoint.
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Scope the linked account must grant.
pub const SCOPE: &str = "https://www.googleapis.com/auth/youtube.force-ssl";

/// How long YouTube has to take a connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// The system's own questions whether the other side is there: after this much silence, then this
/// often, and after this many without an answer the connection is over.
const PROBE_AFTER: Duration = Duration::from_secs(30);
const PROBE_EVERY: Duration = Duration::from_secs(10);
const PROBES: u32 = 3;

const STREAM_METHOD: &str = "/youtube.api.v3.V3DataLiveChatMessageService/StreamList";
/// How often the connector looks for a running broadcast; 720 units a day at most.
const BROADCAST_POLL: Duration = Duration::from_secs(120);
/// Pause before opening the chat stream again after it ended.
const STREAM_RETRY: Duration = Duration::from_secs(15);
/// The chat is asked for again no sooner than this after the last time: an answer that ends at once,
/// over and over, would otherwise burn the day's quota in a minute.
const SHORTEST_ANSWER: Duration = Duration::from_secs(5);
/// Quota units kept for moderation: ten bans.
const MODERATION_RESERVE: u32 = 2_000;
/// Cost of listing or changing moderators and of updating a broadcast.
const YOUTUBE_MANAGE_COST: u32 = 50;
/// Moderators read per page.
const MODERATORS_PAGE: &str = "50";

/// Connector settings.
#[derive(Clone)]
pub struct YouTubeConfig {
    /// Data API address.
    pub data_api_url: String,
    /// gRPC address.
    pub grpc_url: String,
    /// How long the chat may say nothing before YouTube is asked whether it is still there.
    pub ask_after: Duration,
    /// How long YouTube has to answer that before the connection counts as dead.
    pub answer_within: Duration,
    /// Pause before the chat is read again after a break.
    pub retry_after: Duration,
}

impl Default for YouTubeConfig {
    fn default() -> Self {
        Self {
            data_api_url: DATA_API_URL.into(),
            grpc_url: GRPC_URL.into(),
            // A gRPC server may close a connection asked more often than every five minutes.
            ask_after: Duration::from_secs(310),
            answer_within: Duration::from_secs(20),
            retry_after: STREAM_RETRY,
        }
    }
}

/// YouTube client.
#[derive(Clone)]
pub struct YouTubeClient {
    config: YouTubeConfig,
    http: reqwest::Client,
    token: TokenCell,
    quota: Arc<Mutex<QuotaBudget>>,
    live_chat_id: Arc<Mutex<Option<String>>>,
    /// Maps (channel id) to the id of its active ban, needed to lift it.
    bans: Arc<Mutex<HashMap<String, String>>>,
}

/// The error behind the end of a chat stream. A place that YouTube does not take is forgotten, so the
/// next try reads the newest messages; after a break in the network it still holds.
fn broken_off(status: &tonic::Status, page_token: &mut Option<String>) -> BridgeError {
    use tonic::Code;
    if matches!(
        status.code(),
        Code::InvalidArgument | Code::NotFound | Code::FailedPrecondition | Code::OutOfRange
    ) {
        *page_token = None;
    }
    BridgeError::Network(status.code().to_string())
}

fn author_from(details: proto::LiveChatMessageAuthorDetails) -> Option<ChatAuthor> {
    let display_name = details.display_name?;
    let mut badges = Vec::new();
    if details.is_chat_sponsor.unwrap_or(false) {
        badges.push(AuthorBadge::Member);
    }
    if details.is_verified.unwrap_or(false) {
        badges.push(AuthorBadge::Verified);
    }
    Some(ChatAuthor {
        sub_badge: None,
        color: None,
        platform_user_id: details.channel_id?,
        // YouTube shows channels by their @handle, which is also how people mention them.
        handle: if display_name.starts_with('@') {
            display_name.clone()
        } else {
            String::new()
        },
        display_name,
        person_id: None,
        is_owner: details.is_chat_owner.unwrap_or(false),
        is_moderator: details.is_chat_moderator.unwrap_or(false),
        badges,
    })
}

fn notice(kind: NoticeKind) -> ChatNotice {
    ChatNotice {
        kind,
        count: 0,
        amount: String::new(),
        level: String::new(),
        detail: String::new(),
        recipient: String::new(),
        choice: None,
    }
}

/// The event an item describes and the person's own comment.
fn notice_of(snippet: &mut proto::LiveChatMessageSnippet) -> Option<(ChatNotice, String)> {
    let kind = snippet.r#type?;
    let (event, comment) = match kind {
        proto::TYPE_SUPER_CHAT => {
            let details = snippet.super_chat_details.take()?;
            let event = ChatNotice {
                amount: details.amount_display_string.unwrap_or_default(),
                ..notice(NoticeKind::Support)
            };
            (event, details.user_comment.unwrap_or_default())
        }
        proto::TYPE_SUPER_STICKER => {
            let details = snippet.super_sticker_details.take()?;
            let event = ChatNotice {
                amount: details.amount_display_string.unwrap_or_default(),
                ..notice(NoticeKind::Support)
            };
            (event, String::new())
        }
        proto::TYPE_NEW_SPONSOR => {
            let details = snippet.new_sponsor_details.take()?;
            let event = ChatNotice {
                level: details.member_level_name.unwrap_or_default(),
                ..notice(NoticeKind::Membership)
            };
            (event, String::new())
        }
        proto::TYPE_MEMBER_MILESTONE => {
            let details = snippet.member_milestone_chat_details.take()?;
            let event = ChatNotice {
                count: details.member_month.unwrap_or(0),
                level: details.member_level_name.unwrap_or_default(),
                ..notice(NoticeKind::Milestone)
            };
            (event, details.user_comment.unwrap_or_default())
        }
        proto::TYPE_MEMBERSHIP_GIFTING => {
            let details = snippet.membership_gifting_details.take()?;
            let event = ChatNotice {
                count: details
                    .gift_memberships_count
                    .and_then(|count| u32::try_from(count).ok())
                    .unwrap_or(0),
                level: details.gift_memberships_level_name.unwrap_or_default(),
                ..notice(NoticeKind::Gift)
            };
            (event, String::new())
        }
        proto::TYPE_GIFT => (
            ChatNotice {
                detail: snippet.display_message.clone().unwrap_or_default(),
                ..notice(NoticeKind::Support)
            },
            String::new(),
        ),
        _ => return None,
    };
    Some((event, comment))
}

fn sent_at(snippet: &proto::LiveChatMessageSnippet) -> i64 {
    snippet
        .published_at
        .as_deref()
        .and_then(timestamp_ms)
        .unwrap_or_else(now_ms)
}

fn chat_event(
    id: String,
    author: ChatAuthor,
    text: String,
    event: Option<ChatNotice>,
    sent_at_ms: i64,
) -> BridgeEvent {
    BridgeEvent::Chat {
        message: Box::new(ChatMessage {
            id: format!("yt-{id}"),
            platform: Platform::YouTube,
            platform_message_id: Some(id),
            author,
            text,
            reply_to: None,
            reply_hint: None,
            notice: event,
            sent_at_ms,
            sticker: None,
            clip: None,
        }),
        reply_to_platform_id: None,
    }
}

/// Converts one stream item into a bridge event.
fn parse_item(item: proto::LiveChatMessage) -> Option<BridgeEvent> {
    let mut snippet = item.snippet?;
    match snippet.r#type? {
        proto::TYPE_TEXT_MESSAGE => {
            let sent_at_ms = sent_at(&snippet);
            let text = snippet
                .text_message_details
                .and_then(|details| details.message_text)
                .or(snippet.display_message)?;
            // A bot account often is the channel owner, so only tagged lines are ignored.
            if is_relayed_line(&text) {
                return None;
            }
            let author = author_from(item.author_details?)?;
            Some(chat_event(item.id?, author, text, None, sent_at_ms))
        }
        proto::TYPE_TOMBSTONE => Some(BridgeEvent::MessageDeleted {
            platform: Platform::YouTube,
            platform_message_id: item.id?,
        }),
        proto::TYPE_USER_BANNED => {
            let details = snippet.user_banned_details?;
            let user = details.banned_user_details?;
            let until_ms = details
                .ban_duration_seconds
                .and_then(|seconds| i64::try_from(seconds).ok())
                .filter(|seconds| *seconds > 0)
                .map(|seconds| now_ms() + seconds * 1_000);
            Some(BridgeEvent::UserBanned {
                platform: Platform::YouTube,
                platform_user_id: user.channel_id?,
                display_name: user.display_name.unwrap_or_default(),
                reason: String::new(),
                until_ms,
            })
        }
        _ => {
            let sent_at_ms = sent_at(&snippet);
            let (event, comment) = notice_of(&mut snippet)?;
            let author = author_from(item.author_details?)?;
            Some(chat_event(
                item.id?,
                author,
                comment,
                Some(event),
                sent_at_ms,
            ))
        }
    }
}

impl YouTubeClient {
    /// Creates a client.
    #[must_use]
    pub fn new(config: YouTubeConfig, http: reqwest::Client, token: TokenCell) -> Self {
        Self {
            config,
            http,
            token,
            quota: Arc::new(Mutex::new(QuotaBudget::new(
                YOUTUBE_DAILY_QUOTA,
                MODERATION_RESERVE,
            ))),
            live_chat_id: Arc::new(Mutex::new(None)),
            bans: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// The account this client speaks for.
    pub(crate) fn tokens(&self) -> TokenCell {
        self.token.clone()
    }

    async fn spend(&self, cost: u32, purpose: QuotaUse) -> Result<(), BridgeError> {
        let now = u64::try_from(now_ms()).unwrap_or(0);
        if self.quota.lock().await.try_spend(cost, purpose, now) {
            Ok(())
        } else {
            Err(BridgeError::Unavailable("добову квоту YouTube вичерпано"))
        }
    }

    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<reqwest::Response, BridgeError> {
        let mut token = self.token.access_token().await?;
        for attempt in 0..2 {
            let mut request = self
                .http
                .request(
                    method.clone(),
                    format!("{}{path}", self.config.data_api_url),
                )
                .query(query)
                .bearer_auth(&token);
            if let Some(body) = body {
                request = request.json(body);
            }
            let response = request.send().await?;
            if response.status().as_u16() == 401 && attempt == 0 {
                token = self.token.renew_after_rejection(&token).await?;
                continue;
            }
            if response.status().is_success() {
                return Ok(response);
            }
            let status = response.status().as_u16();
            let value: Value = response.json().await.unwrap_or_default();
            let detail = value["error"]["errors"][0]["reason"]
                .as_str()
                .or_else(|| value["error"]["message"].as_str())
                .unwrap_or("request refused")
                .to_owned();
            return Err(BridgeError::Rejected {
                platform: "YouTube",
                status,
                detail,
            });
        }
        Err(BridgeError::Reauthorize)
    }

    async fn current_chat(&self) -> Result<String, BridgeError> {
        self.live_chat_id
            .lock()
            .await
            .clone()
            .ok_or(BridgeError::Unavailable(
                "на YouTube зараз немає трансляції",
            ))
    }

    /// Publishes a chat line as the bot. Spends 20 quota units.
    ///
    /// # Errors
    /// Fails without a running broadcast, when the quota is used up or YouTube refuses.
    pub async fn send_message(&self, text: &str) -> Result<SentMessage, BridgeError> {
        self.spend(YOUTUBE_INSERT_COST, QuotaUse::Relay).await?;
        self.insert_message(text).await
    }

    async fn insert_message(&self, text: &str) -> Result<SentMessage, BridgeError> {
        let live_chat_id = self.current_chat().await?;
        let body = json!({ "snippet": {
            "liveChatId": live_chat_id,
            "type": "textMessageEvent",
            "textMessageDetails": { "messageText": text },
        }});
        let response = self
            .request(
                reqwest::Method::POST,
                "/liveChat/messages",
                &[("part", "snippet")],
                Some(&body),
            )
            .await?;
        let value: Value = response.json().await?;
        Ok(SentMessage {
            platform_message_id: value["id"].as_str().unwrap_or_default().to_owned(),
        })
    }

    async fn moderator_entry(
        &self,
        live_chat_id: &str,
        channel_id: &str,
    ) -> Result<String, BridgeError> {
        self.spend(YOUTUBE_MANAGE_COST, QuotaUse::Essential).await?;
        let query = [
            ("part", "snippet"),
            ("liveChatId", live_chat_id),
            ("maxResults", MODERATORS_PAGE),
        ];
        let value: Value = self
            .request(reqwest::Method::GET, "/liveChat/moderators", &query, None)
            .await?
            .json()
            .await?;
        value["items"]
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item["snippet"]["moderatorDetails"]["channelId"] == channel_id)
            })
            .and_then(|item| item["id"].as_str())
            .map(str::to_owned)
            .ok_or(BridgeError::Unavailable("ця людина не є модератором"))
    }

    /// Changes the title of the running broadcast.
    async fn update_title(&self, title: &str) -> Result<(), BridgeError> {
        self.spend(YOUTUBE_BROADCAST_COST, QuotaUse::Essential)
            .await?;
        let query = [
            ("part", "snippet"),
            ("broadcastStatus", "active"),
            ("broadcastType", "all"),
        ];
        let value: Value = self
            .request(reqwest::Method::GET, "/liveBroadcasts", &query, None)
            .await?
            .json()
            .await?;
        let broadcast = &value["items"][0];
        let id = broadcast["id"].as_str().ok_or(BridgeError::Unavailable(
            "на YouTube зараз немає трансляції",
        ))?;
        let mut snippet = broadcast["snippet"].clone();
        snippet["title"] = json!(title);
        self.spend(YOUTUBE_MANAGE_COST, QuotaUse::Essential).await?;
        let body = json!({ "id": id, "snippet": snippet });
        self.request(
            reqwest::Method::PUT,
            "/liveBroadcasts",
            &[("part", "snippet")],
            Some(&body),
        )
        .await
        .map(|_| ())
    }

    /// Carries out a moderation order. Bans cost 200 quota units.
    ///
    /// # Errors
    /// Fails without a running broadcast, without quota or when YouTube refuses.
    pub async fn moderate(
        &self,
        command: &ModerationCommand,
    ) -> Result<Option<String>, BridgeError> {
        match command {
            ModerationCommand::Ban {
                platform_user_id,
                seconds,
                ..
            } => {
                let live_chat_id = self.current_chat().await?;
                self.spend(YOUTUBE_BAN_COST, QuotaUse::Essential).await?;
                let mut snippet = json!({
                    "liveChatId": live_chat_id,
                    "type": if seconds.is_some() { "temporary" } else { "permanent" },
                    "bannedUserDetails": { "channelId": platform_user_id },
                });
                if let Some(seconds) = seconds {
                    snippet["banDurationSeconds"] = json!(seconds);
                }
                let body = json!({ "snippet": snippet });
                let response = self
                    .request(
                        reqwest::Method::POST,
                        "/liveChat/bans",
                        &[("part", "snippet")],
                        Some(&body),
                    )
                    .await?;
                let value: Value = response.json().await?;
                let ban_id = value["id"].as_str().map(str::to_owned);
                if let Some(ban_id) = &ban_id {
                    self.bans
                        .lock()
                        .await
                        .insert(platform_user_id.clone(), ban_id.clone());
                }
                Ok(ban_id)
            }
            ModerationCommand::Unban {
                platform_user_id,
                external_id,
            } => {
                let known = self.bans.lock().await.remove(platform_user_id);
                let ban_id = external_id
                    .clone()
                    .or(known)
                    .ok_or(BridgeError::Unavailable("невідомий номер бану на YouTube"))?;
                self.spend(YOUTUBE_BAN_COST, QuotaUse::Essential).await?;
                self.request(
                    reqwest::Method::DELETE,
                    "/liveChat/bans",
                    &[("id", ban_id.as_str())],
                    None,
                )
                .await?;
                Ok(None)
            }
            ModerationCommand::DeleteMessage {
                platform_message_id,
            } => {
                self.spend(YOUTUBE_INSERT_COST, QuotaUse::Essential).await?;
                self.request(
                    reqwest::Method::DELETE,
                    "/liveChat/messages",
                    &[("id", platform_message_id.as_str())],
                    None,
                )
                .await?;
                Ok(None)
            }
            ModerationCommand::AddModerator { platform_user_id } => {
                let live_chat_id = self.current_chat().await?;
                self.spend(YOUTUBE_MANAGE_COST, QuotaUse::Essential).await?;
                let body = json!({ "snippet": {
                    "liveChatId": live_chat_id,
                    "moderatorDetails": { "channelId": platform_user_id },
                }});
                self.request(
                    reqwest::Method::POST,
                    "/liveChat/moderators",
                    &[("part", "snippet")],
                    Some(&body),
                )
                .await?;
                Ok(None)
            }
            ModerationCommand::RemoveModerator { platform_user_id } => {
                let live_chat_id = self.current_chat().await?;
                let id = self
                    .moderator_entry(&live_chat_id, platform_user_id)
                    .await?;
                self.spend(YOUTUBE_MANAGE_COST, QuotaUse::Essential).await?;
                self.request(
                    reqwest::Method::DELETE,
                    "/liveChat/moderators",
                    &[("id", id.as_str())],
                    None,
                )
                .await?;
                Ok(None)
            }
            ModerationCommand::Announce { text } => {
                self.spend(YOUTUBE_INSERT_COST, QuotaUse::Essential).await?;
                self.insert_message(text).await?;
                Ok(None)
            }
            ModerationCommand::UpdateStream { title, .. } => {
                self.update_title(title).await?;
                Ok(None)
            }
            ModerationCommand::Warn { .. }
            | ModerationCommand::AddVip { .. }
            | ModerationCommand::RemoveVip { .. }
            | ModerationCommand::Shoutout { .. }
            | ModerationCommand::ClearChat
            | ModerationCommand::CreateClip { .. }
            | ModerationCommand::SetChatModes(_) => {
                Err(BridgeError::Unavailable("YouTube цього не підтримує"))
            }
        }
    }

    /// The first RTMP stream key of the linked account and its RTMPS address. Costs 1 quota
    /// unit.
    ///
    /// # Errors
    /// Fails without quota, when YouTube refuses or the account has no stream key yet.
    pub async fn stream_key(&self) -> Result<crate::IngestKey, BridgeError> {
        self.spend(YOUTUBE_BROADCAST_COST, QuotaUse::Essential)
            .await?;
        let query = [
            ("part", "cdn,snippet"),
            ("mine", "true"),
            ("maxResults", "50"),
        ];
        let value: Value = self
            .request(reqwest::Method::GET, "/liveStreams", &query, None)
            .await?
            .json()
            .await?;
        pick_stream_key(&value).ok_or(BridgeError::Unavailable(
            "на YouTube ще немає ключа трансляції: відкрийте YouTube Studio → «Створити» → «Почати трансляцію»",
        ))
    }

    async fn find_live_chat(&self) -> Result<Option<String>, BridgeError> {
        self.spend(YOUTUBE_BROADCAST_COST, QuotaUse::Essential)
            .await?;
        let query = [
            ("part", "snippet"),
            ("broadcastStatus", "active"),
            ("broadcastType", "all"),
        ];
        let response = self
            .request(reqwest::Method::GET, "/liveBroadcasts", &query, None)
            .await?;
        let value: Value = response.json().await?;
        Ok(value["items"][0]["snippet"]["liveChatId"]
            .as_str()
            .map(str::to_owned))
    }

    async fn channel(&self) -> Result<Channel, BridgeError> {
        // YouTube speaks only when somebody writes, so a connection that died without a word, as when
        // the router reconnects, looks like a quiet chat. The system asks the other side after half a
        // minute of silence and finds that out within a minute; the question over HTTP/2 finds the
        // rest, such as an answer that never left.
        let mut endpoint = Endpoint::from_shared(self.config.grpc_url.clone())
            .map_err(|_| BridgeError::Unavailable("хибна адреса gRPC"))?
            .connect_timeout(CONNECT_TIMEOUT)
            .tcp_keepalive(Some(PROBE_AFTER))
            .tcp_keepalive_interval(Some(PROBE_EVERY))
            .tcp_keepalive_retries(Some(PROBES))
            .http2_keep_alive_interval(self.config.ask_after)
            .keep_alive_timeout(self.config.answer_within);
        if self.config.grpc_url.starts_with("https://") {
            endpoint = endpoint
                .tls_config(ClientTlsConfig::new().with_webpki_roots())
                .map_err(|error| BridgeError::Network(error.to_string()))?;
        }
        endpoint
            .connect()
            .await
            .map_err(|error| BridgeError::Network(error.to_string()))
    }

    /// Streams one live chat until it ends or the connection drops. `page_token` is where to go on
    /// from, so that nothing written during a break is missed.
    async fn stream_chat(
        &self,
        live_chat_id: &str,
        page_token: &mut Option<String>,
        events: &mpsc::Sender<BridgeEvent>,
    ) -> Result<(), BridgeError> {
        let mut turns = tokio::time::interval(SHORTEST_ANSWER);
        turns.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let channel = self.channel().await?;
        let mut grpc = tonic::client::Grpc::new(channel);
        loop {
            turns.tick().await;
            self.spend(YOUTUBE_STREAM_COST, QuotaUse::Essential).await?;
            grpc.ready()
                .await
                .map_err(|error| BridgeError::Network(error.to_string()))?;
            let mut request = tonic::Request::new(proto::LiveChatMessageListRequest {
                live_chat_id: Some(live_chat_id.to_owned()),
                page_token: page_token.clone(),
                part: vec!["id".into(), "snippet".into(), "authorDetails".into()],
            });
            let token = self.token.access_token().await?;
            let header = MetadataValue::try_from(format!("Bearer {token}"))
                .map_err(|_| BridgeError::Unavailable("хибний токен YouTube"))?;
            request.metadata_mut().insert("authorization", header);
            let codec = ProstCodec::<
                proto::LiveChatMessageListRequest,
                proto::LiveChatMessageListResponse,
            >::default();
            let path = PathAndQuery::from_static(STREAM_METHOD);
            let mut stream = match grpc.server_streaming(request, path, codec).await {
                Ok(answer) => answer.into_inner(),
                Err(status) => return Err(broken_off(&status, page_token)),
            };
            loop {
                match stream.message().await {
                    Ok(Some(response)) => {
                        if response.next_page_token.is_some() {
                            *page_token = response.next_page_token;
                        }
                        for item in response.items {
                            if let Some(event) = parse_item(item)
                                && events.send(event).await.is_err()
                            {
                                return Ok(());
                            }
                        }
                        if response.offline_at.is_some() {
                            return Ok(());
                        }
                    }
                    Ok(None) => break,
                    Err(status) => return Err(broken_off(&status, page_token)),
                }
            }
        }
    }

    /// Follows the channel's broadcasts until the event channel closes.
    pub async fn run(self, events: mpsc::Sender<BridgeEvent>) {
        // The chat followed last and the place in it.
        let mut place: (String, Option<String>) = (String::new(), None);
        while !events.is_closed() {
            let found = self.find_live_chat().await;
            let (connected, detail, wait) = match found {
                Ok(Some(live_chat_id)) => {
                    *self.live_chat_id.lock().await = Some(live_chat_id.clone());
                    let connected = BridgeEvent::Connection {
                        platform: Platform::YouTube,
                        connected: true,
                        detail: "чат підключено".into(),
                    };
                    if events.send(connected).await.is_err() {
                        return;
                    }
                    if place.0 != live_chat_id {
                        place = (live_chat_id.clone(), None);
                    }
                    let result = self.stream_chat(&live_chat_id, &mut place.1, &events).await;
                    *self.live_chat_id.lock().await = None;
                    let detail = result.err().map_or_else(
                        || "трансляцію завершено".to_owned(),
                        |error| error.to_string(),
                    );
                    (false, detail, self.config.retry_after)
                }
                Ok(None) => (
                    false,
                    "немає активної трансляції".to_owned(),
                    BROADCAST_POLL,
                ),
                Err(error) => (false, error.to_string(), BROADCAST_POLL),
            };
            if events
                .send(BridgeEvent::Connection {
                    platform: Platform::YouTube,
                    connected,
                    detail,
                })
                .await
                .is_err()
            {
                return;
            }
            sleep(wait).await;
        }
    }
}

/// The stream key to forward to: an RTMP stream of the account, the one YouTube Studio calls
/// «Default stream key» when there is one.
fn pick_stream_key(answer: &Value) -> Option<crate::IngestKey> {
    let items = answer["items"].as_array()?;
    let rtmp: Vec<&Value> = items
        .iter()
        .filter(|item| item["cdn"]["ingestionType"] == "rtmp")
        .filter(|item| {
            item["cdn"]["ingestionInfo"]["streamName"]
                .as_str()
                .is_some_and(|key| !key.is_empty())
        })
        .collect();
    let chosen = rtmp
        .iter()
        .find(|item| {
            item["snippet"]["title"]
                .as_str()
                .is_some_and(|title| title.to_lowercase().contains("default"))
        })
        .or_else(|| rtmp.first())?;
    let info = &chosen["cdn"]["ingestionInfo"];
    Some(crate::IngestKey {
        server: info["rtmpsIngestionAddress"]
            .as_str()
            .filter(|address| address.starts_with("rtmps://"))
            .map(str::to_owned),
        key: info["streamName"].as_str()?.to_owned(),
        label: chosen["snippet"]["title"]
            .as_str()
            .unwrap_or("YouTube")
            .to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    fn text_item(text: &str) -> proto::LiveChatMessage {
        proto::LiveChatMessage {
            id: Some("m1".into()),
            snippet: Some(proto::LiveChatMessageSnippet {
                r#type: Some(proto::TYPE_TEXT_MESSAGE),
                published_at: Some("2026-11-18T10:07:13Z".into()),
                display_message: None,
                text_message_details: Some(proto::LiveChatTextMessageDetails {
                    message_text: Some(text.into()),
                }),
                ..proto::LiveChatMessageSnippet::default()
            }),
            author_details: Some(proto::LiveChatMessageAuthorDetails {
                channel_id: Some("UC1".into()),
                display_name: Some("@taras".into()),
                is_verified: Some(false),
                is_chat_owner: Some(false),
                is_chat_sponsor: Some(true),
                is_chat_moderator: Some(true),
            }),
        }
    }

    fn event_item(snippet: proto::LiveChatMessageSnippet) -> proto::LiveChatMessage {
        proto::LiveChatMessage {
            snippet: Some(snippet),
            ..text_item("")
        }
    }

    #[test]
    fn super_chats_keep_the_amount_and_the_comment() {
        let item = event_item(proto::LiveChatMessageSnippet {
            r#type: Some(proto::TYPE_SUPER_CHAT),
            super_chat_details: Some(proto::LiveChatSuperChatDetails {
                amount_display_string: Some("5,00 €".into()),
                user_comment: Some("дякую".into()),
            }),
            ..proto::LiveChatMessageSnippet::default()
        });
        let Some(BridgeEvent::Chat { message, .. }) = parse_item(item) else {
            panic!("no event")
        };
        let event = message.notice.unwrap();
        assert_eq!(
            (event.kind, event.amount.as_str()),
            (NoticeKind::Support, "5,00 €")
        );
        assert_eq!(message.text, "дякую");
    }

    #[test]
    fn memberships_and_milestones_become_notices() {
        let item = event_item(proto::LiveChatMessageSnippet {
            r#type: Some(proto::TYPE_MEMBER_MILESTONE),
            member_milestone_chat_details: Some(proto::LiveChatMemberMilestoneChatDetails {
                member_level_name: Some("Сирники".into()),
                member_month: Some(6),
                user_comment: None,
            }),
            ..proto::LiveChatMessageSnippet::default()
        });
        let Some(BridgeEvent::Chat { message, .. }) = parse_item(item) else {
            panic!("no event")
        };
        let event = message.notice.unwrap();
        assert_eq!((event.kind, event.count), (NoticeKind::Milestone, 6));
        assert_eq!(message.author.badges, [AuthorBadge::Member]);
        assert_eq!(message.author.handle, "@taras");
    }

    #[test]
    fn tombstones_delete_the_message_here_too() {
        let item = event_item(proto::LiveChatMessageSnippet {
            r#type: Some(proto::TYPE_TOMBSTONE),
            ..proto::LiveChatMessageSnippet::default()
        });
        assert_eq!(
            parse_item(item),
            Some(BridgeEvent::MessageDeleted {
                platform: Platform::YouTube,
                platform_message_id: "m1".into(),
            })
        );
    }

    #[test]
    fn detail_messages_use_the_official_field_numbers() {
        // Field 27, wire type 2 is the varint 218 (0xDA 0x01). Inside it field 3 holds "1 €"
        // (tag 0x1A) and field 4 holds "ok" (tag 0x22), written by hand from the .proto.
        let mut bytes = vec![0xDA, 0x01, 11, 0x1A, 5];
        bytes.extend_from_slice("1 €".as_bytes());
        bytes.extend_from_slice(&[0x22, 2, b'o', b'k']);
        let snippet = proto::LiveChatMessageSnippet::decode(bytes.as_slice()).unwrap();
        let details = snippet.super_chat_details.unwrap();
        assert_eq!(details.amount_display_string.as_deref(), Some("1 €"));
        assert_eq!(details.user_comment.as_deref(), Some("ok"));
    }

    #[test]
    fn text_items_become_chat_messages() {
        let Some(BridgeEvent::Chat { message, .. }) = parse_item(text_item("привіт")) else {
            panic!("no message")
        };
        assert_eq!(message.author.platform_user_id, "UC1");
        assert_eq!(message.sent_at_ms, 1_794_996_433_000);
        assert!(message.author.is_moderator);
    }

    #[test]
    fn relayed_lines_are_ignored() {
        assert_eq!(parse_item(text_item("[TW] Олена: привіт")), None);
    }

    #[test]
    fn wire_format_uses_the_official_field_numbers() {
        // Bytes written by hand from the .proto: field 1 is tag 0x0A, field 100 is tag 0xA2 0x06.
        let request = proto::LiveChatMessageListRequest {
            live_chat_id: Some("c".into()),
            page_token: None,
            part: vec!["id".into()],
        };
        assert_eq!(
            request.encode_to_vec(),
            [0x0A, 1, b'c', 0xA2, 0x06, 2, b'i', b'd']
        );
        // Field 100602, wire type 2, encodes as the varint of 804_818.
        let response = proto::LiveChatMessageListResponse::decode(&[0xD2, 0x8F, 0x31, 1, b't'][..]);
        assert_eq!(
            response.ok().and_then(|r| r.next_page_token).as_deref(),
            Some("t")
        );
    }
    #[test]
    fn the_default_rtmp_key_is_picked_with_its_secure_address() {
        let answer = json!({"items": [
            {"snippet": {"title": "HLS for tests"}, "cdn": {"ingestionType": "hls", "ingestionInfo": {"streamName": "hls-key"}}},
            {"snippet": {"title": "Second"}, "cdn": {"ingestionType": "rtmp", "ingestionInfo": {"streamName": "second-key", "rtmpsIngestionAddress": "rtmps://a.rtmps.youtube.com/live2"}}},
            {"snippet": {"title": "Default stream key"}, "cdn": {"ingestionType": "rtmp", "ingestionInfo": {"streamName": "abcd-efgh", "rtmpsIngestionAddress": "rtmps://a.rtmps.youtube.com/live2"}}}
        ]});
        let key = pick_stream_key(&answer).unwrap();
        assert_eq!(key.key, "abcd-efgh");
        assert_eq!(
            key.server.as_deref(),
            Some("rtmps://a.rtmps.youtube.com/live2")
        );
        assert!(
            !format!("{key:?}").contains("abcd"),
            "the key stays out of logs"
        );
        let only_hls = json!({"items": [answer["items"][0].clone()]});
        assert!(pick_stream_key(&only_hls).is_none());
        assert!(pick_stream_key(&json!({})).is_none());
    }
}
