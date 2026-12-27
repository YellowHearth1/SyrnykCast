//! Chat read aloud for the streamer (requirement В-640, slice 1).
//!
//! The streamer opens `/tts-overlay` in a browser of their own computer (or as an OBS source set
//! to «monitor only»), and that page reads out the chat messages the streamer chose: all of them,
//! or only those that start with a sign (`%` unless they pick another; the sign is not read). The
//! text is the one the chat already shows after its word filter; links are read as «посилання»,
//! emoji codes are left out and a long message is cut. A moderator can skip what is being read.
//! The page speaks with the browser's own voices that work without the network, or with the
//! server's own voices (`crate::piper`) when the owner installed them.

use crate::app::{App, AppError, ServerEvent};
use serde::{Deserialize, Serialize};

/// Settings key.
const KEY: &str = "tts";
/// Shortest and longest message that is read, in characters.
const LENGTH_RANGE: std::ops::RangeInclusive<u32> = 20..=500;
/// Longest sign that marks a message to read.
const MAX_PREFIX_CHARS: usize = 3;
/// What a link is read as.
const LINK_WORD: &str = "посилання";

/// Which messages are read.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TtsMode {
    /// Only messages that start with the sign.
    #[default]
    Prefix,
    /// Every message.
    All,
}

/// Whether the viewers' own pages read aloud too (slice 2): each page speaks with its viewer's
/// voices, at the viewer's volume, and the viewer can always turn it off.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ForViewers {
    /// Only the streamer's reading page.
    #[default]
    Off,
    /// A viewer may turn reading on in the player.
    Choice,
    /// Viewers' pages read from the start; a viewer may turn it off.
    On,
}

/// What the streamer chose.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TtsSettings {
    /// Whether the chat is read at all.
    pub enabled: bool,
    /// Which messages.
    pub mode: TtsMode,
    /// The sign at the start of a message to read, in `Prefix` mode.
    pub prefix: String,
    /// The longest text read from one message, in characters.
    pub max_chars: u32,
    /// Whether the words of a donation are read too, whatever `mode` says.
    pub donations: bool,
    /// The reward for the channel's points whose text is read, whatever `mode` says; none reads
    /// no reward.
    pub reward_id: Option<String>,
    /// Whether viewers' pages read too.
    pub viewers: ForViewers,
    /// The server's voice viewers' pages read with (`crate::piper`); empty for each viewer's own
    /// device voice.
    pub viewer_voice: String,
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: TtsMode::Prefix,
            prefix: "%".into(),
            max_chars: 200,
            donations: true,
            reward_id: None,
            viewers: ForViewers::Off,
            viewer_voice: String::new(),
        }
    }
}

/// Why the settings were not saved; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// The sign is empty, too long or has a space.
    #[error("Знак на початку — від 1 до 3 символів без пробілів.")]
    Prefix,
    /// The length is out of range.
    #[error("Найдовший текст — від 20 до 500 символів.")]
    Length,
    /// No such server voice.
    #[error("Такого голосу на сервері немає.")]
    Voice,
}

/// The streamer's choice; reading is off until they turn it on.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<TtsSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Checks and saves the streamer's choice.
///
/// # Errors
/// `Ok(Err)` says what to fix; `Err` when the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    settings: &TtsSettings,
) -> Result<Result<(), SettingsError>, AppError> {
    let count = settings.prefix.chars().count();
    if count == 0 || count > MAX_PREFIX_CHARS || settings.prefix.chars().any(char::is_whitespace) {
        return Ok(Err(SettingsError::Prefix));
    }
    if !LENGTH_RANGE.contains(&settings.max_chars) {
        return Ok(Err(SettingsError::Length));
    }
    if !settings.viewer_voice.is_empty() {
        let data_dir = app.config.data_dir.clone();
        let wanted = settings.viewer_voice.clone();
        let known = tokio::task::spawn_blocking(move || {
            crate::piper::program(&data_dir).is_some()
                && crate::piper::voices(&data_dir)
                    .iter()
                    .any(|voice| voice.id == wanted)
        })
        .await
        .unwrap_or(false);
        if !known {
            return Ok(Err(SettingsError::Voice));
        }
    }
    app.save_setting(KEY, settings).await?;
    app.audit(actor, "tts_saved", "", "").await?;
    Ok(Ok(()))
}

/// The words to read from a message's text, or `None` when it is not to be read.
#[must_use]
pub fn spoken_text(settings: &TtsSettings, text: &str) -> Option<String> {
    if !settings.enabled {
        return None;
    }
    let text = text.trim_start();
    let body = match settings.mode {
        TtsMode::All => text,
        TtsMode::Prefix => text.strip_prefix(settings.prefix.as_str())?,
    };
    let mut words = Vec::new();
    for word in body.split_whitespace() {
        let lower = word.to_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("www.")
        {
            if words.last() != Some(&LINK_WORD.to_owned()) {
                words.push(LINK_WORD.to_owned());
            }
        } else if is_emote_code(word) {
            continue;
        } else {
            words.push(word.to_owned());
        }
    }
    let joined = words.join(" ");
    let limit = usize::try_from(settings.max_chars).unwrap_or(usize::MAX);
    let cut: String = if joined.chars().count() > limit {
        let mut short: String = joined.chars().take(limit).collect();
        if let Some(space) = short.rfind(' ') {
            short.truncate(space);
        }
        short
    } else {
        joined
    };
    let cut = cut.trim().to_owned();
    cut.chars().any(char::is_alphanumeric).then_some(cut)
}

/// `:name:` of the channel's emoji, which is a picture, not words.
fn is_emote_code(word: &str) -> bool {
    let Some(inner) = word
        .strip_prefix(':')
        .and_then(|rest| rest.strip_suffix(':'))
    else {
        return false;
    };
    inner.chars().count() >= 2 && inner.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Tells the reading page about a new chat message (shown, not a notice) when the streamer
/// wants it read.
///
/// # Errors
/// Fails when the database fails.
pub async fn offer(app: &App, id: String, author: String, text: &str) -> Result<(), AppError> {
    let settings = settings(app).await?;
    if let Some(text) = spoken_text(&settings, text) {
        say(app, id, author, text, &settings);
    }
    Ok(())
}

/// Tells the reading page about a donation with words, when the streamer wants those read: the
/// sign is not needed, and the amount is read before the words.
///
/// # Errors
/// Fails when the database fails.
pub async fn offer_support(
    app: &App,
    id: String,
    author: String,
    amount: &str,
    text: &str,
) -> Result<(), AppError> {
    let settings = settings(app).await?;
    if let Some(text) = support_text(&settings, amount, text) {
        say(app, id, author, text, &settings);
    }
    Ok(())
}

/// The words to read for a donation, or `None` when they are not to be read.
#[must_use]
pub fn support_text(settings: &TtsSettings, amount: &str, text: &str) -> Option<String> {
    if !settings.donations {
        return None;
    }
    let all = TtsSettings {
        mode: TtsMode::All,
        ..settings.clone()
    };
    let words = spoken_text(&all, text)?;
    let amount = amount.trim();
    Some(if amount.is_empty() {
        words
    } else {
        format!("{amount}. {words}")
    })
}

/// Tells the reading page about the text a person sent with the reward the streamer picked for
/// reading. The text already passed the word filter when the reward was taken.
///
/// # Errors
/// Fails when the database fails.
pub async fn offer_reward(
    app: &App,
    reward_id: &str,
    id: String,
    author: String,
    text: &str,
) -> Result<(), AppError> {
    let settings = settings(app).await?;
    if settings.reward_id.as_deref() != Some(reward_id) {
        return Ok(());
    }
    let all = TtsSettings {
        mode: TtsMode::All,
        ..settings.clone()
    };
    if let Some(text) = spoken_text(&all, text) {
        say(app, id, author, text, &settings);
    }
    Ok(())
}

/// Sends the words to the reading pages and remembers them for the server's own voices.
fn say(app: &App, id: String, author: String, text: String, settings: &TtsSettings) {
    crate::piper::remember(&id, format!("{author}: {text}"));
    let voice = (settings.viewers != ForViewers::Off && !settings.viewer_voice.is_empty())
        .then(|| settings.viewer_voice.clone());
    app.publish(ServerEvent::Speak {
        id,
        author,
        text,
        viewers: settings.viewers,
        voice,
    });
}

/// Stops what the reading page is reading now.
///
/// # Errors
/// Fails when the database fails.
pub async fn skip(app: &App, actor: &str) -> Result<(), AppError> {
    app.publish(ServerEvent::SpeakSkip);
    app.audit(actor, "tts_skipped", "", "").await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(mode: TtsMode) -> TtsSettings {
        TtsSettings {
            enabled: true,
            mode,
            ..TtsSettings::default()
        }
    }

    #[test]
    fn nothing_is_read_while_reading_is_off() {
        assert_eq!(spoken_text(&TtsSettings::default(), "%привіт"), None);
    }

    #[test]
    fn the_sign_picks_the_message_and_is_not_read() {
        let settings = on(TtsMode::Prefix);
        assert_eq!(
            spoken_text(&settings, "%  привіт, чате"),
            Some("привіт, чате".into())
        );
        assert_eq!(spoken_text(&settings, "привіт"), None);
        assert_eq!(spoken_text(&settings, "%"), None);
        let all = on(TtsMode::All);
        assert_eq!(spoken_text(&all, "привіт"), Some("привіт".into()));
    }

    #[test]
    fn links_are_read_as_a_word_and_emoji_codes_are_left_out() {
        let settings = on(TtsMode::All);
        assert_eq!(
            spoken_text(
                &settings,
                "дивись https://example.com/a?b=1 www.example.org :kotyk: класно"
            ),
            Some("дивись посилання класно".into())
        );
        assert_eq!(spoken_text(&settings, ":kotyk: :mur:"), None);
        assert_eq!(spoken_text(&settings, "о 12:30:"), Some("о 12:30:".into()));
    }

    #[test]
    fn a_donation_is_read_without_the_sign_when_the_streamer_wants_it() {
        let settings = on(TtsMode::Prefix);
        assert_eq!(
            support_text(&settings, "100 грн", "дякую за етер"),
            Some("100 грн. дякую за етер".into())
        );
        assert_eq!(support_text(&settings, "100 грн", ""), None);
        let quiet = TtsSettings {
            donations: false,
            ..settings
        };
        assert_eq!(support_text(&quiet, "100 грн", "дякую"), None);
        assert_eq!(
            support_text(&TtsSettings::default(), "100 грн", "дякую"),
            None
        );
    }

    #[test]
    fn a_long_message_is_cut_at_a_word() {
        let settings = TtsSettings {
            max_chars: 20,
            ..on(TtsMode::All)
        };
        assert_eq!(
            spoken_text(&settings, "один два три чотирнадцять"),
            Some("один два три".into())
        );
    }
}
