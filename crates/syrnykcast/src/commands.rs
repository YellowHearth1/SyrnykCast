//! Chat commands on every platform (`!гра`, `!етер`, the streamer's own). The list lives in the
//! settings; the bot answers in the chat where the command was written: on this site as a message
//! of the bot, on Twitch and YouTube through the bot's account. Neither the command nor the answer
//! is passed on to the other chats.

use crate::app::{App, AppError};
use rusqlite::params;
use std::sync::PoisonError;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::{AuthorBadge, ChatAuthor, ChatMessage, Platform};
use syrnyk_core::commands::{self, Audience, Command, CommandError, Context};
use syrnyk_core::pacing::SlidingWindow;
use syrnyk_core::relay::{
    FALLBACK_NAME, Outbound, clean_name, format_bot_answer, sanitize_for_relay,
};
use thiserror::Error;

/// Settings key of the list.
const KEY: &str = "commands";
/// Answers in all chats together per minute: a flood of commands cannot get the bot limited.
pub(crate) const ANSWERS_PER_MINUTE: usize = 20;

/// Why the list could not be saved.
#[derive(Debug, Error)]
pub enum CommandsError {
    /// Database failure.
    #[error(transparent)]
    Internal(#[from] AppError),
    /// The list itself is wrong; the text is for the streamer.
    #[error(transparent)]
    Invalid(#[from] CommandError),
}

/// The channel's commands; a new channel starts with [`commands::defaults`].
///
/// # Errors
/// Fails when the database fails or the stored list is unreadable.
pub async fn list(app: &App) -> Result<Vec<Command>, AppError> {
    Ok(app
        .load_setting::<Vec<Command>>(KEY)
        .await?
        .unwrap_or_else(commands::defaults))
}

/// Checks and stores a new list.
///
/// # Errors
/// Fails for a wrong list or a database error.
pub async fn save(
    app: &App,
    actor: &str,
    list: Vec<Command>,
) -> Result<Vec<Command>, CommandsError> {
    let list = commands::normalize(list)?;
    app.save_setting(KEY, &list).await?;
    app.audit(actor, "commands.saved", "", &list.len().to_string())
        .await?;
    Ok(list)
}

fn is_ours(message: &ChatMessage) -> bool {
    message.author.badges.contains(&AuthorBadge::Bot)
}

/// Whether a chat message calls one of the channel's commands in its chat.
///
/// # Errors
/// Fails when the list cannot be read.
pub async fn is_call(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    if is_ours(message) || commands::parse(&message.text).is_none() {
        return Ok(false);
    }
    // «!кліп» is built in (В-126) and means nothing in the other chats either.
    if crate::chat_clip::parse(&message.text).is_some()
        || crate::chat_link::offered_code(&message.text).is_some()
    {
        return Ok(true);
    }
    let list = list(app).await?;
    Ok(commands::find(&list, &message.text, message.platform).is_some())
}

/// Counts one event against the limit `window` describes; the limit is the one asked with now, so
/// a change in the panel counts at once.
pub(crate) fn allowed(app: &App, key: String, window: SlidingWindow) -> bool {
    let now = u64::try_from(now_ms()).unwrap_or(0);
    let mut limits = app
        .chat_limits
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let counted = limits.entry(key).or_insert_with(|| window.clone());
    counted.follow(&window);
    counted.try_acquire(now)
}

async fn count_use(app: &App, name: String) -> Result<u64, AppError> {
    let uses: i64 = app
        .db
        .run(move |db| {
            db.query_row(
                "INSERT INTO command_uses (name, uses) VALUES (?1, 1)
                 ON CONFLICT(name) DO UPDATE SET uses = uses + 1 RETURNING uses",
                params![name],
                |row| row.get(0),
            )
        })
        .await?;
    Ok(u64::try_from(uses).unwrap_or(0))
}

/// Largest value a streamer may give a counter.
pub const MAX_COUNT: u64 = 1_000_000_000;

/// How many times each command was used: the counters of the `{count}` variable.
///
/// # Errors
/// Fails when storage fails.
pub async fn counts(app: &App) -> Result<std::collections::BTreeMap<String, u64>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare("SELECT name, uses FROM command_uses ORDER BY name")?;
            statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                    ))
                })?
                .collect()
        })
        .await?)
}

/// Sets a command's counter, for example back to zero for a new run of a game. Answers false
/// when there is no such command.
///
/// # Errors
/// Fails when storage fails.
pub async fn set_count(app: &App, actor: &str, name: &str, value: u64) -> Result<bool, AppError> {
    let name = name.to_lowercase();
    if !list(app).await?.iter().any(|command| command.name == name) {
        return Ok(false);
    }
    let value = value.min(MAX_COUNT);
    let stored = i64::try_from(value).unwrap_or(i64::MAX);
    let key = name.clone();
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO command_uses (name, uses) VALUES (?1, ?2)
                 ON CONFLICT(name) DO UPDATE SET uses = excluded.uses",
                params![key, stored],
            )
        })
        .await?;
    app.audit(actor, "commands.counter", &name, &value.to_string())
        .await?;
    Ok(true)
}

/// The bot's line in this site's chat, threaded under the command.
fn site_answer(app: &App, command: &ChatMessage, text: String) -> ChatMessage {
    ChatMessage {
        id: format!(
            "sc-cmd-{}",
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
        reply_to: Some(command.id.clone()),
        reply_hint: None,
        notice: None,
        sent_at_ms: now_ms(),
        sticker: None,
        clip: None,
    }
}

/// The bot's answer to a message someone wrote: to a command if it is one, otherwise to one of
/// the auto-replies' phrases. True when the bot answered.
///
/// # Errors
/// Fails when the database fails.
pub async fn respond(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    if crate::chat_clip::on_twitch(app, message).await?
        || crate::chat_link::on_platform(app, message).await?
    {
        return Ok(true);
    }
    if commands::parse(&message.text).is_some() {
        answer(app, message).await
    } else {
        crate::auto_replies::answer(app, message).await
    }
}

/// Answers a command, if the message is one. True when the bot answered.
///
/// # Errors
/// Fails when the database fails.
pub async fn answer(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    if is_ours(message) || commands::parse(&message.text).is_none() {
        return Ok(false);
    }
    let list = list(app).await?;
    let Some((command, args)) = commands::find(&list, &message.text, message.platform) else {
        return Ok(false);
    };
    if command.audience == Audience::Moderators
        && !message.author.is_owner
        && !message.author.is_moderator
    {
        return Ok(false);
    }
    // The command rises in this person's menu of commands (В-638), answered or not.
    if let Some(person) = &message.author.person_id {
        crate::menu_usage::record(app, person, crate::menu_usage::Kind::Command, &command.name)
            .await;
    }
    // One answer per pause in each chat, and a ceiling for all chats together.
    let pause = u64::from(command.cooldown_seconds) * 1_000;
    let key = format!("command:{}:{}", message.platform.as_str(), command.name);
    if pause > 0 && !allowed(app, key, SlidingWindow::new(1, pause, 0)) {
        return Ok(false);
    }
    if !allowed(
        app,
        "command-answers".into(),
        SlidingWindow::new(ANSWERS_PER_MINUTE, 60_000, 0),
    ) {
        return Ok(false);
    }
    let user = clean_name(
        &message.author.display_name,
        message.platform,
        &app.word_rules(),
    )
    .unwrap_or_else(|| FALLBACK_NAME.to_owned());
    let mut context = context(app, &list, message.platform, sanitize_for_relay(&user)).await?;
    context.count = count_use(app, command.name.clone()).await?;
    // What people wrote after the command never brings a link or a mention into the answer.
    context.args = sanitize_for_relay(&args);
    let used = commands::variables(&command.response);
    if used.contains(&"quote") {
        let random = u64::from_le_bytes(crate::crypto::random_bytes().unwrap_or_default());
        context.quote =
            syrnyk_core::quotes::answer(&crate::quotes::book(app).await?.quotes, &args, random);
    }
    if used.contains(&"addquote") {
        match crate::quotes::add(app, &user, &context.args).await {
            Ok(number) => context.added_quote = number.to_string(),
            Err(crate::quotes::QuotesError::Internal(error)) => return Err(error),
            // The bot says what is wrong in place of the answer.
            Err(refusal) => {
                let key = format!("command:{}", command.name);
                return deliver(app, message, &refusal.to_string(), &key).await;
            }
        }
    }
    let text = commands::render(&command.response, &context);
    deliver(app, message, &text, &format!("command:{}", command.name)).await
}

/// What the variables stand for in an answer in this chat; the person's name is given, the rest
/// is read here. `count`, `args` and the quotes are left for the caller.
///
/// # Errors
/// Fails when the database fails.
pub(crate) async fn context(
    app: &App,
    list: &[Command],
    platform: Platform,
    user: String,
) -> Result<Context, AppError> {
    let site = app.site();
    let status = crate::lifecycle::public_status(app);
    let now = u64::try_from(now_ms()).unwrap_or(0);
    let everyone: Vec<String> = list
        .iter()
        .filter(|item| {
            item.enabled && item.audience == Audience::Everyone && item.works_on(platform)
        })
        .map(|item| format!("{}{}", commands::PREFIX, item.name))
        .collect();
    Ok(Context {
        user,
        game: site.game_title.clone(),
        title: site.stream_title.clone(),
        uptime_ms: status
            .live
            .then_some(status.live_since_ms)
            .flatten()
            .map(|since| now.saturating_sub(since)),
        site: app.config.origin(),
        commands: everyone.join(", "),
        ..Context::default()
    })
}

/// Writes the bot's answer to `message` in that message's own chat: here as a line threaded
/// under it, on Twitch and YouTube as a reply through the bot's account. The text passes that
/// chat's word filter first. True when it went.
///
/// # Errors
/// Fails when the database fails.
pub(crate) async fn deliver(
    app: &App,
    message: &ChatMessage,
    text: &str,
    key: &str,
) -> Result<bool, AppError> {
    let Some(line) = format_bot_answer(text, message.platform, &app.word_rules()) else {
        return Ok(false);
    };
    if message.platform == Platform::SyrnykCast {
        crate::chat::publish_bot_answer(app, site_answer(app, message, line)).await?;
        return Ok(true);
    }
    let Some(bridge) = app.current_bridge() else {
        return Ok(false);
    };
    bridge.relay(
        key.to_owned(),
        Outbound {
            destination: message.platform,
            text: line,
            source_id: message.id.clone(),
            reply_to_platform_id: message.platform_message_id.clone(),
            priority: true,
            // The asker's own platform: the answer goes at once.
            relayed: false,
        },
    );
    Ok(true)
}
