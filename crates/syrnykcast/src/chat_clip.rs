//! «!кліп» in the site's chat (requirement В-126): a signed-in viewer types `!кліп` (or `!clip`),
//! optionally with a length in seconds, and gets the last moments of the broadcast as a clip of
//! their own, cut the same way as from the rewind panel (`recordings::clips`, docs/CLIPS.md). The
//! command is not posted in the chat: only the person who asked sees that the clip is being made,
//! and then its download link.
//!
//! On Twitch the same command asks Twitch to make its own clip (`POST /helix/clips` through the
//! bot's account, permission `clips:edit`), and the bot answers in Twitch's chat with the link.
//! Twitch keeps the clip; nothing lands on this site's disk.

use crate::app::{App, AppError};
use crate::recordings::clips::{self, Refusal, Source};
use std::sync::Arc;
use syrnyk_bridge::ModerationCommand;
use syrnyk_core::chat::{ChatMessage, Platform};
use syrnyk_core::pacing::SlidingWindow;

/// One Twitch clip per this many milliseconds for the whole channel, so a crowd typing
/// «!кліп» together makes one clip and Twitch does not limit the bot.
const TWITCH_CLIP_GAP_MS: u64 = 30_000;

/// Length of a clip when the command names none, seconds.
pub const DEFAULT_SECONDS: u32 = 30;
/// The longest clip the command makes, seconds; the rewind panel's limit too.
pub const MAX_SECONDS: u32 = 60;
/// The shortest one worth making, seconds.
pub const MIN_SECONDS: u32 = 5;

/// What the command came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The clip job is started.
    Started {
        /// The job, for `/api/v1/clips/{id}`.
        id: u64,
        /// How long the clip is.
        seconds: u32,
    },
    /// Why not, in plain words.
    Refused(String),
}

/// The length the text asks for when it is the clip command, or `Err` with the usage when the
/// length is wrong; `None` for any other text.
#[must_use]
pub fn parse(text: &str) -> Option<Result<u32, String>> {
    let mut words = text.split_whitespace();
    let name = words.next()?.to_lowercase();
    if !matches!(name.as_str(), "!кліп" | "!clip") {
        return None;
    }
    let usage = || {
        format!(
            "Напишіть !кліп або !кліп і кількість секунд від {MIN_SECONDS} до {MAX_SECONDS}, наприклад «!кліп 45»."
        )
    };
    let seconds = match (words.next(), words.next()) {
        (None, _) => DEFAULT_SECONDS,
        (Some(number), None) => match number.parse::<u32>() {
            Ok(seconds) if (MIN_SECONDS..=MAX_SECONDS).contains(&seconds) => seconds,
            _ => return Some(Err(usage())),
        },
        _ => return Some(Err(usage())),
    };
    Some(Ok(seconds))
}

/// Starts a clip of the last `seconds` of the broadcast for `person`.
pub async fn run(app: &Arc<App>, person: &str, seconds: u32) -> Answer {
    let Some(end) = crate::recordings::live_edge(app) else {
        return Answer::Refused(
            "Кліп зараз зробити не можна: етер не йде або ще не записується для перемотування."
                .into(),
        );
    };
    let start = (end - f64::from(seconds)).max(0.0);
    if end - start < f64::from(MIN_SECONDS) {
        return Answer::Refused(
            "Етер щойно почався: зачекайте кілька секунд і спробуйте ще раз.".into(),
        );
    }
    match clips::start(app, person, Source::Writing, start, end, None).await {
        Ok(id) => Answer::Started { id, seconds },
        Err(Refusal::Busy) => Answer::Refused(
            "Попередній кліп ще готується, або сервер зараз робить багато кліпів. Спробуйте за хвилину.".into(),
        ),
        Err(Refusal::NoSpace) => Answer::Refused(
            "На сервері замало вільного місця, тож кліпи зараз недоступні.".into(),
        ),
        Err(Refusal::NoRecording | Refusal::Choice | Refusal::TooLong(_)) => Answer::Refused(
            "Кліп зараз зробити не можна: етер не записується для перемотування.".into(),
        ),
    }
}

/// Answers «!кліп» written in Twitch's chat; true when the bot answered. Other chats are left to
/// the ordinary commands.
///
/// # Errors
/// Fails when the database fails.
pub async fn on_twitch(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    if message.platform != Platform::Twitch {
        return Ok(false);
    }
    let Some(asked) = parse(&message.text) else {
        return Ok(false);
    };
    let key = "command:twitch:кліп";
    let seconds = match asked {
        Ok(seconds) => seconds,
        Err(usage) => return crate::commands::deliver(app, message, &usage, key).await,
    };
    if !crate::lifecycle::public_status(app).live {
        let words = "Кліп можна зробити лише під час етеру.";
        return crate::commands::deliver(app, message, words, key).await;
    }
    if !crate::commands::allowed(
        app,
        "twitch-clip".into(),
        SlidingWindow::new(1, TWITCH_CLIP_GAP_MS, 0),
    ) {
        return Ok(false);
    }
    let Some(bridge) = app.current_bridge() else {
        return Ok(false);
    };
    let text = match bridge
        .moderate(Platform::Twitch, ModerationCommand::CreateClip { seconds })
        .await
    {
        Ok(Some(id)) => twitch_clip_answer(&id),
        Ok(None) | Err(_) => "Twitch не зробив кліп. Якщо бота підключено давно, власник може \
            перепідключити його в панелі: для кліпів потрібен новий дозвіл."
            .to_owned(),
    };
    crate::commands::deliver(app, message, &text, key).await
}

/// The bot's answer with the clip's address; Twitch needs a few seconds before the page opens.
fn twitch_clip_answer(id: &str) -> String {
    let id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    format!("Кліп буде за кілька секунд: https://clips.twitch.tv/{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_takes_an_optional_length() {
        assert_eq!(parse("!кліп"), Some(Ok(30)));
        assert_eq!(parse("!КЛІП 45"), Some(Ok(45)));
        assert_eq!(parse("!clip 60"), Some(Ok(60)));
        assert_eq!(parse("  !кліп   5 "), Some(Ok(5)));
        assert!(matches!(parse("!кліп 61"), Some(Err(_))));
        assert!(matches!(parse("!кліп 4"), Some(Err(_))));
        assert!(matches!(parse("!кліп півхвилини"), Some(Err(_))));
        assert!(matches!(parse("!кліп 30 будь ласка"), Some(Err(_))));
    }

    #[test]
    fn a_twitch_clip_link_keeps_only_the_clips_own_letters() {
        assert_eq!(
            twitch_clip_answer("AwkwardHelplessSalamander-x8"),
            "Кліп буде за кілька секунд: https://clips.twitch.tv/AwkwardHelplessSalamander-x8"
        );
        assert!(twitch_clip_answer("a b/../c?d").ends_with("/abcd"));
    }

    #[test]
    fn other_text_is_not_the_command() {
        assert_eq!(parse("кліп"), None);
        assert_eq!(parse("!кліпи"), None);
        assert_eq!(parse("дивіться !кліп"), None);
        assert_eq!(parse(""), None);
    }
}
