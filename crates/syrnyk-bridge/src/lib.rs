//! Connects Twitch and YouTube to SyrnykCast.
//!
//! Connectors turn platform traffic into [`BridgeEvent`] values and carry out sends and
//! moderation. [`engine::Bridge`] applies every anti-flood rule before anything leaves the server.

pub mod engine;
pub mod tokens;
pub mod twitch;
pub mod youtube;
mod youtube_proto;

use serde::{Deserialize, Serialize};
use syrnyk_core::{ChatMessage, Platform};
use thiserror::Error;
pub use tokens::OAuthTokens;

/// Something that happened on a connected platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeEvent {
    /// A chat message arrived.
    Chat {
        /// The message. Boxed because it is much larger than every other event.
        message: Box<ChatMessage>,
        /// Platform message id of the parent message.
        reply_to_platform_id: Option<String>,
    },
    /// A moderator removed a message on the platform.
    MessageDeleted {
        /// Source platform.
        platform: Platform,
        /// Platform message id.
        platform_message_id: String,
    },
    /// Someone was banned or timed out on the platform.
    UserBanned {
        /// Source platform.
        platform: Platform,
        /// Platform account id.
        platform_user_id: String,
        /// Name at that moment.
        display_name: String,
        /// Reason given by the moderator.
        reason: String,
        /// End of a timeout, Unix milliseconds; `None` for a permanent ban.
        until_ms: Option<i64>,
    },
    /// A ban was lifted on the platform.
    UserUnbanned {
        /// Source platform.
        platform: Platform,
        /// Platform account id.
        platform_user_id: String,
    },
    /// Every message on the platform was cleared.
    ChatCleared {
        /// Source platform.
        platform: Platform,
    },
    /// All messages of one account were cleared on the platform.
    UserMessagesCleared {
        /// Source platform.
        platform: Platform,
        /// Platform account id.
        platform_user_id: String,
    },
    /// The bot published a relayed copy of a message.
    RelaySent {
        /// Unified id of the original.
        source_id: String,
        /// Where the copy lives.
        platform: Platform,
        /// Id of the copy.
        platform_message_id: String,
    },
    /// New tokens must be saved. Twitch refresh tokens work only once.
    TokensRefreshed {
        /// Which account they belong to.
        account: AccountKind,
        /// The tokens they replace: an account linked anew meanwhile keeps its own.
        replaced: OAuthTokens,
        /// The new tokens.
        tokens: OAuthTokens,
    },
    /// Connection state for the status page.
    Connection {
        /// Platform concerned.
        platform: Platform,
        /// Connected right now.
        connected: bool,
        /// Short explanation without secrets.
        detail: String,
    },
}

/// Linked accounts the bridge uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    /// Twitch account that writes and moderates as the bot.
    TwitchBot,
    /// The streamer's Twitch account, needed to learn about bans.
    TwitchBroadcaster,
    /// YouTube account of the bot.
    YouTubeBot,
}

/// Where a platform takes a broadcast, read from the streamer's own account (requirement В-483).
#[derive(Clone, PartialEq, Eq)]
pub struct IngestKey {
    /// The platform's RTMPS address, when it names one (YouTube); Twitch leaves the choice of
    /// server to the streamer.
    pub server: Option<String>,
    /// The stream key. Secret: whoever has it can broadcast on the channel.
    pub key: String,
    /// The key's name on the platform, such as «Default stream key».
    pub label: String,
}

impl std::fmt::Debug for IngestKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IngestKey")
            .field("server", &self.server)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

/// One picture of a platform badge, for the server to keep and serve itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadgeImage {
    /// The badge set: `subscriber`, or a role such as `moderator` ([`twitch::ROLE_BADGE_SETS`]).
    pub set_id: String,
    /// Badge version, such as months of subscription.
    pub version: String,
    /// The platform's name for it, such as «3-Month Subscriber».
    pub title: String,
    /// Address of the picture on the platform.
    pub url: String,
}

/// A moderation order for a platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModerationCommand {
    /// Ban, or time out when `seconds` is set.
    Ban {
        /// Platform account id.
        platform_user_id: String,
        /// Timeout length.
        seconds: Option<u32>,
        /// Reason shown to moderators.
        reason: String,
    },
    /// Lift a ban.
    Unban {
        /// Platform account id.
        platform_user_id: String,
        /// Reference returned by the ban; YouTube needs it.
        external_id: Option<String>,
    },
    /// Delete one message.
    DeleteMessage {
        /// Platform message id.
        platform_message_id: String,
    },
    /// Give a formal warning the person must acknowledge.
    Warn {
        /// Platform account id.
        platform_user_id: String,
        /// Reason shown to the person.
        reason: String,
    },
    /// Make the person a channel moderator.
    AddModerator {
        /// Platform account id.
        platform_user_id: String,
    },
    /// Take moderator rights away.
    RemoveModerator {
        /// Platform account id.
        platform_user_id: String,
    },
    /// Make the person a VIP.
    AddVip {
        /// Platform account id.
        platform_user_id: String,
    },
    /// Take VIP status away.
    RemoveVip {
        /// Platform account id.
        platform_user_id: String,
    },
    /// Recommend another channel to the viewers.
    Shoutout {
        /// Platform account id of that channel.
        platform_user_id: String,
    },
    /// Publish an announcement. The text has already passed the relay filters.
    Announce {
        /// Final text.
        text: String,
    },
    /// Remove every message from the chat.
    ClearChat,
    /// Make a clip of the last seconds of the stream (Twitch only, «!кліп», В-126); answers the
    /// clip's id.
    CreateClip {
        /// Length, 5 to 60 seconds.
        seconds: u32,
    },
    /// Change who may write and how often.
    SetChatModes(ChatModes),
    /// Change the stream's title and category.
    UpdateStream {
        /// New title.
        title: String,
        /// Category or game name; empty leaves it unchanged.
        category: String,
    },
}

/// Chat restrictions. `None` leaves a setting as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatModes {
    /// Only emotes are allowed.
    pub emote_only: Option<bool>,
    /// Only followers may write.
    pub followers_only: Option<bool>,
    /// Only subscribers may write.
    pub subscribers_only: Option<bool>,
    /// Identical messages are refused.
    pub unique_messages: Option<bool>,
    /// Seconds between one person's messages; zero switches it off.
    pub slow_seconds: Option<u32>,
}

/// Failure talking to a platform. Never contains tokens.
#[derive(Debug, Error)]
pub enum BridgeError {
    /// Network trouble.
    #[error("network error: {0}")]
    Network(String),
    /// The platform refused the request.
    #[error("{platform} answered {status}: {detail}")]
    Rejected {
        /// Platform name.
        platform: &'static str,
        /// HTTP status.
        status: u16,
        /// Platform's explanation.
        detail: String,
    },
    /// The account must be linked again.
    #[error("the linked account needs to be connected again")]
    Reauthorize,
    /// The action cannot be done right now.
    #[error("{0}")]
    Unavailable(&'static str),
}

impl From<reqwest::Error> for BridgeError {
    fn from(error: reqwest::Error) -> Self {
        // `without_url` keeps query strings out of logs.
        Self::Network(error.without_url().to_string())
    }
}

/// Current time in Unix milliseconds.
#[must_use]
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// A relayed line written by the bot itself starts with a platform tag.
#[must_use]
pub fn is_relayed_line(text: &str) -> bool {
    Platform::ALL
        .iter()
        .any(|platform| text.starts_with(&format!("[{}] ", platform.tag())))
}
