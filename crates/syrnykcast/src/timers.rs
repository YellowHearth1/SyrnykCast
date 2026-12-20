//! Bot timers (В-03, В-15): the list lives in the settings, and a clock looks once a minute
//! while the stream is live. Each line goes to the timer's chats like a command's answer: here as
//! a message of the bot, on Twitch and YouTube through the bot's account, and through the word
//! filter of each chat first.

use crate::app::{App, AppError};
use rusqlite::params;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::{AuthorBadge, ChatAuthor, ChatMessage, Platform};
use syrnyk_core::commands;
use syrnyk_core::relay::{Outbound, format_bot_answer};
use syrnyk_core::timers::{self, Timer, TimerError, Waiting};
use thiserror::Error;

/// Settings key of the list.
const KEY: &str = "timers";
/// How often the clock looks.
const TICK: Duration = Duration::from_secs(60);

/// Why the list could not be saved or a timer sent.
#[derive(Debug, Error)]
pub enum TimersError {
    /// Database failure.
    #[error(transparent)]
    Internal(#[from] AppError),
    /// The list itself is wrong; the text is for the streamer.
    #[error(transparent)]
    Invalid(#[from] TimerError),
    /// No timer has that name.
    #[error("Немає таймера з такою назвою.")]
    Unknown,
}

/// The channel's timers; a new channel has none.
///
/// # Errors
/// Fails when the database fails or the stored list is unreadable.
pub async fn list(app: &App) -> Result<Vec<Timer>, AppError> {
    Ok(app
        .load_setting::<Vec<Timer>>(KEY)
        .await?
        .unwrap_or_default())
}

/// Checks and stores a new list. A text the site's own word filter refuses is not kept, so the
/// bot never writes what a viewer could not.
///
/// # Errors
/// Fails for a wrong list or a database error.
pub async fn save(app: &App, actor: &str, list: Vec<Timer>) -> Result<Vec<Timer>, TimersError> {
    let list = timers::normalize(list)?;
    let rules = app.word_rules();
    if let Some(timer) = list
        .iter()
        .find(|timer| format_bot_answer(&timer.text, Platform::SyrnykCast, &rules).is_none())
    {
        return Err(TimerError::BadText(timer.name.clone()).into());
    }
    app.save_setting(KEY, &list).await?;
    app.audit(actor, "timers.saved", "", &list.len().to_string())
        .await?;
    Ok(list)
}

/// Messages of people in all chats after `since_ms`: no notices, no deleted or held lines, no bot.
async fn messages_since(app: &App, since_ms: u64) -> Result<u64, AppError> {
    let since = i64::try_from(since_ms).unwrap_or(i64::MAX);
    let count: i64 = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT COUNT(*) FROM messages WHERE sent_at > ?1 AND notice IS NULL
                 AND deleted_at IS NULL AND hidden = 0 AND author_badges NOT LIKE '%\"bot\"%'",
                params![since],
                |row| row.get(0),
            )
        })
        .await?;
    Ok(u64::try_from(count).unwrap_or(0))
}

fn site_line(app: &App, text: String) -> ChatMessage {
    ChatMessage {
        id: format!(
            "sc-timer-{}",
            crate::crypto::random_id().unwrap_or_else(|_| now_ms().to_string())
        ),
        platform: Platform::SyrnykCast,
        platform_message_id: None,
        author: ChatAuthor {
            sub_badge: None,
            color: None,
            platform_user_id: "bot".into(),
            display_name: app.site().bot_name.clone(),
            person_id: None,
            is_owner: false,
            is_moderator: true,
            handle: String::new(),
            badges: vec![AuthorBadge::Bot],
        },
        text,
        reply_to: None,
        reply_hint: None,
        notice: None,
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    }
}

/// Writes one timer's line to its chats now. Returns the chats it went to; a chat whose filter
/// refuses the line, or a platform with no bot connected, is left out.
///
/// # Errors
/// Fails when the database fails.
pub async fn send(app: &App, timer: &Timer) -> Result<Vec<Platform>, AppError> {
    let rules = app.word_rules();
    let now = u64::try_from(now_ms()).unwrap_or(0);
    let menu = crate::commands::list(app).await?;
    let bridge = app.current_bridge();
    let linked = app
        .own_bots
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let mut sent = Vec::new();
    for platform in Platform::ALL {
        let reachable = platform == Platform::SyrnykCast
            || (bridge.is_some() && linked.contains_key(&platform));
        if !timer.works_on(platform) || !reachable {
            continue;
        }
        let context = crate::commands::context(app, &menu, platform, String::new()).await?;
        let text = commands::render(&timer.text, &context);
        let Some(line) = format_bot_answer(&text, platform, &rules) else {
            continue;
        };
        if platform == Platform::SyrnykCast {
            crate::chat::publish_bot_answer(app, site_line(app, line)).await?;
        } else if let Some(bridge) = &bridge {
            bridge.relay(
                format!("timer:{}", timer.name),
                Outbound {
                    destination: platform,
                    text: line,
                    source_id: format!("timer:{}:{now}", timer.name),
                    reply_to_platform_id: None,
                    priority: false,
                    relayed: false,
                },
            );
        }
        sent.push(platform);
    }
    Ok(sent)
}

/// Sends the named timer at once, live or not: the streamer's «Надіслати зараз».
///
/// # Errors
/// Fails for an unknown name or a database error.
pub async fn send_now(app: &App, actor: &str, name: &str) -> Result<Vec<Platform>, TimersError> {
    let list = list(app).await?;
    let timer = list
        .iter()
        .find(|timer| timer.name == name)
        .ok_or(TimersError::Unknown)?;
    let sent = send(app, timer).await?;
    app.audit(actor, "timers.sent", &timer.name, "").await?;
    Ok(sent)
}

/// One look of the clock: sends the timer that has waited longest, if any may write.
async fn tick(app: &App, last: &mut HashMap<String, u64>, started_ms: u64) -> Result<(), AppError> {
    let list = list(app).await?;
    let now = u64::try_from(now_ms()).unwrap_or(0);
    let mut waiting = Vec::new();
    for (index, timer) in list.iter().enumerate() {
        let since_ms = last.get(&timer.name).copied().unwrap_or(started_ms);
        // The message count is read only for timers whose interval has passed.
        if timer.due(since_ms, now, u64::MAX)
            && timer.due(since_ms, now, messages_since(app, since_ms).await?)
        {
            waiting.push(Waiting { index, since_ms });
        }
    }
    let Some(index) = timers::pick(&waiting) else {
        return Ok(());
    };
    let timer = &list[index];
    send(app, timer).await?;
    last.insert(timer.name.clone(), now);
    Ok(())
}

/// Starts the clock. It counts from the start of each stream and forgets everything when the
/// stream ends.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut clock = tokio::time::interval(TICK);
        clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        clock.tick().await;
        let mut last = HashMap::new();
        loop {
            clock.tick().await;
            let status = crate::lifecycle::public_status(&app);
            if !status.live {
                last.clear();
                continue;
            }
            let started = status
                .live_since_ms
                .unwrap_or_else(|| u64::try_from(now_ms()).unwrap_or(0));
            if let Err(error) = tick(&app, &mut last, started).await {
                tracing::error!(%error, "could not run the bot timers");
            }
        }
    })
}
