//! Auto-replies (В-03, В-15): the bot answers an ordinary message that has one of the streamer's
//! phrases, in that message's chat, threaded under it, exactly like a command's answer.

use crate::app::{App, AppError};
use crate::commands::{ANSWERS_PER_MINUTE, allowed, deliver};
use syrnyk_core::auto_replies::{self, AutoReply, AutoReplyError};
use syrnyk_core::chat::{AuthorBadge, ChatMessage, Platform};
use syrnyk_core::pacing::SlidingWindow;
use syrnyk_core::relay::{FALLBACK_NAME, clean_name, format_bot_answer, sanitize_for_relay};
use thiserror::Error;

/// Settings key of the list.
const KEY: &str = "auto_replies";

/// Why the list could not be saved.
#[derive(Debug, Error)]
pub enum AutoRepliesError {
    /// Database failure.
    #[error(transparent)]
    Internal(#[from] AppError),
    /// The list itself is wrong; the text is for the streamer.
    #[error(transparent)]
    Invalid(#[from] AutoReplyError),
}

/// The channel's auto-replies; a new channel has none.
///
/// # Errors
/// Fails when the database fails or the stored list is unreadable.
pub async fn list(app: &App) -> Result<Vec<AutoReply>, AppError> {
    Ok(app
        .load_setting::<Vec<AutoReply>>(KEY)
        .await?
        .unwrap_or_default())
}

/// Checks and stores a new list. An answer the site's own word filter refuses is not kept.
///
/// # Errors
/// Fails for a wrong list or a database error.
pub async fn save(
    app: &App,
    actor: &str,
    list: Vec<AutoReply>,
) -> Result<Vec<AutoReply>, AutoRepliesError> {
    let list = auto_replies::normalize(list)?;
    let rules = app.word_rules();
    if let Some(reply) = list
        .iter()
        .find(|reply| format_bot_answer(&reply.response, Platform::SyrnykCast, &rules).is_none())
    {
        return Err(AutoReplyError::BadResponse(reply.name.clone()).into());
    }
    app.save_setting(KEY, &list).await?;
    app.audit(actor, "auto_replies.saved", "", &list.len().to_string())
        .await?;
    Ok(list)
}

/// Answers a message that has one of the phrases. Commands and the bot's own lines are left
/// alone. True when the bot answered.
///
/// # Errors
/// Fails when the database fails.
pub async fn answer(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    if message.author.badges.contains(&AuthorBadge::Bot)
        || syrnyk_core::commands::parse(&message.text).is_some()
    {
        return Ok(false);
    }
    let list = list(app).await?;
    let Some(reply) = auto_replies::find(&list, &message.text, message.platform) else {
        return Ok(false);
    };
    let pause = u64::from(reply.cooldown_seconds) * 1_000;
    let key = format!("auto:{}:{}", message.platform.as_str(), reply.name);
    if pause > 0 && !allowed(app, key, SlidingWindow::new(1, pause, 0)) {
        return Ok(false);
    }
    // Commands and auto-replies share one ceiling, so together they cannot get the bot limited.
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
    let menu = crate::commands::list(app).await?;
    let context =
        crate::commands::context(app, &menu, message.platform, sanitize_for_relay(&user)).await?;
    let text = syrnyk_core::commands::render(&reply.response, &context);
    deliver(app, message, &text, &format!("auto:{}", reply.name)).await
}
