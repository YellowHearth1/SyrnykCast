//! «Друзі каналу» (В-127…В-129): the first message a friend writes during a stream shows their
//! card in the site's chat, once per stream, even after they reconnect. The card stays on the
//! site; other platforms get only the message itself.

use crate::app::{App, AppError, ServerEvent};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, PoisonError};
use std::time::Duration;
use syrnyk_bridge::{ModerationCommand, now_ms};
use syrnyk_core::chat::{ChatMessage, Platform};
use syrnyk_core::friends::{self, Friend, FriendError, Kind};

const KEY: &str = "channel_friends";
/// Who got a card during which stream; kept in settings so a restart does not show it twice.
const SEEN_KEY: &str = "channel_friends_seen";

/// Twitch allows one shoutout every two minutes.
const SHOUTOUT_GAP_MS: u64 = 2 * 60 * 1_000;
/// And one to the same channel an hour.
const SAME_CHANNEL_MS: u64 = 60 * 60 * 1_000;
/// How often the queue is looked at.
const QUEUE_TICK: Duration = Duration::from_secs(15);
/// Shoutouts waiting; more than this many friends at once is a raid, not a visit.
const MAX_WAITING: usize = 20;

/// Twitch shoutouts waiting for Twitch's limits.
#[derive(Debug, Default)]
pub struct Shoutouts {
    waiting: VecDeque<String>,
    next_at_ms: u64,
    last_ms: HashMap<String, u64>,
}

/// One card at a time, so two quick messages of a friend cannot both show it.
static GREETING: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(tokio::sync::Mutex::default);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Seen {
    /// Start of the stream these keys belong to.
    since_ms: u64,
    /// Accounts that got their card.
    keys: Vec<String>,
}

/// Why a change was refused.
#[derive(Debug, thiserror::Error)]
pub enum FriendsError {
    /// The list is wrong; the text is for the streamer.
    #[error(transparent)]
    Invalid(#[from] FriendError),
    /// Storage failed.
    #[error(transparent)]
    App(#[from] AppError),
}

/// The channel's friends.
///
/// # Errors
/// Fails when the list cannot be read.
pub async fn list(app: &App) -> Result<Vec<Friend>, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Replaces the list after checking it.
///
/// # Errors
/// Refuses a wrong list; fails when storage fails.
pub async fn save(app: &App, actor: &str, list: Vec<Friend>) -> Result<Vec<Friend>, FriendsError> {
    let list = friends::normalize(list)?;
    app.save_setting(KEY, &list).await?;
    app.audit(actor, "channel_friends.saved", "", &list.len().to_string())
        .await?;
    Ok(list)
}

/// Adds the author of a chat message, by the account id the platform gave, so the card can never
/// go to somebody with the same name. Adding a friend already in the list changes nothing.
///
/// # Errors
/// Refuses past the limit; fails when storage fails.
pub async fn add(
    app: &App,
    actor: &str,
    platform: Platform,
    platform_user_id: String,
    name: String,
) -> Result<Vec<Friend>, FriendsError> {
    let mut current = list(app).await?;
    let key = friends::account_key(platform, platform_user_id.trim());
    if current.iter().any(|friend| friend.key() == key) {
        return Ok(current);
    }
    let name: String = name.trim().chars().take(friends::MAX_NAME_CHARS).collect();
    current.push(Friend {
        platform,
        platform_user_id,
        name,
        kind: Kind::Streamer,
        description: String::new(),
        links: Vec::new(),
        enabled: true,
        shoutout: true,
    });
    save(app, actor, current).await
}

/// Shows the card of a friend under their first message of this stream.
///
/// # Errors
/// Fails when storage fails.
pub async fn greet(app: &App, message: &ChatMessage) -> Result<(), AppError> {
    match crate::lifecycle::public_status(app).live_since_ms {
        Some(since_ms) => greet_during(app, message, since_ms).await.map(|_| ()),
        None => Ok(()),
    }
}

/// [`greet`] for the stream that started at `since_ms`; answers whether the card was shown.
///
/// # Errors
/// Fails when storage fails.
pub async fn greet_during(
    app: &App,
    message: &ChatMessage,
    since_ms: u64,
) -> Result<bool, AppError> {
    let list = list(app).await?;
    let Some(friend) = friends::find(&list, message.platform, &message.author.platform_user_id)
    else {
        return Ok(false);
    };
    let _one = GREETING.lock().await;
    let mut seen: Seen = app.load_setting(SEEN_KEY).await?.unwrap_or_default();
    if seen.since_ms != since_ms {
        seen = Seen {
            since_ms,
            keys: Vec::new(),
        };
    }
    let key = friend.key();
    if seen.keys.contains(&key) {
        return Ok(false);
    }
    seen.keys.push(key);
    app.save_setting(SEEN_KEY, &seen).await?;
    app.publish(ServerEvent::FriendCard {
        message_id: message.id.clone(),
        card: friend.card(),
    });
    if friend.shoutout && friend.platform == Platform::Twitch {
        let mut shoutouts = app
            .friend_shoutouts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if shoutouts.waiting.len() < MAX_WAITING {
            shoutouts.waiting.push_back(friend.platform_user_id.clone());
        }
    }
    Ok(true)
}

/// Gives the next waiting Twitch shoutout when Twitch's limits allow; answers whether one went.
/// A refused shoutout is dropped, never retried at once (Twitch answers 429 to that).
pub async fn send_next(app: &App) -> bool {
    let now = u64::try_from(now_ms()).unwrap_or(0);
    let channel = {
        let mut shoutouts = app
            .friend_shoutouts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if now < shoutouts.next_at_ms {
            return false;
        }
        let mut chosen = None;
        while let Some(channel) = shoutouts.waiting.pop_front() {
            let recent = shoutouts
                .last_ms
                .get(&channel)
                .is_some_and(|last| now.saturating_sub(*last) < SAME_CHANNEL_MS);
            if !recent {
                chosen = Some(channel);
                break;
            }
        }
        let Some(channel) = chosen else {
            return false;
        };
        shoutouts.next_at_ms = now + SHOUTOUT_GAP_MS;
        shoutouts.last_ms.insert(channel.clone(), now);
        channel
    };
    let Some(bridge) = app.current_bridge() else {
        return false;
    };
    let command = ModerationCommand::Shoutout {
        platform_user_id: channel,
    };
    match bridge.moderate(Platform::Twitch, command).await {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "Twitch refused a friend's shoutout");
            false
        }
    }
}

/// Sends waiting shoutouts while the stream is live.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(QUEUE_TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if crate::lifecycle::public_status(&app).live {
                send_next(&app).await;
            } else {
                app.friend_shoutouts
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .waiting
                    .clear();
            }
        }
    })
}
