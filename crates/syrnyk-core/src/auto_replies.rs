//! Auto-replies (В-03, В-15): the bot answers an ordinary message that contains a phrase the
//! streamer chose, such as «коли стрім», without anyone writing a command. A phrase matches as
//! whole words in any case, so «стрім» is not found inside «стрімер».

use crate::chat::Platform;
use crate::commands::{self, PREFIX};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

/// Most auto-replies one channel keeps.
pub const MAX_REPLIES: usize = 30;
/// Longest name.
pub const MAX_NAME_CHARS: usize = 40;
/// Most phrases of one auto-reply.
pub const MAX_PHRASES: usize = 10;
/// Shortest phrase: one letter would match half the chat.
pub const MIN_PHRASE_CHARS: usize = 2;
/// Longest phrase.
pub const MAX_PHRASE_CHARS: usize = 60;
/// Longest answer.
pub const MAX_RESPONSE_CHARS: usize = 400;
/// Longest pause between two answers of one auto-reply in one chat.
pub const MAX_COOLDOWN_SECONDS: u32 = 3_600;
/// Variables an answer may use.
pub const VARIABLES: &[&str] = &["user", "game", "title", "uptime", "site", "commands"];

/// One auto-reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoReply {
    /// Name the streamer knows it by.
    pub name: String,
    /// Phrases that start it, in lower case.
    pub phrases: Vec<String>,
    /// What the bot answers, with variables.
    pub response: String,
    /// Switched on.
    pub enabled: bool,
    /// Seconds before it answers again in the same chat.
    pub cooldown_seconds: u32,
    /// Chats where it works; empty means all of them.
    pub platforms: Vec<Platform>,
}

impl Default for AutoReply {
    fn default() -> Self {
        Self {
            name: String::new(),
            phrases: Vec::new(),
            response: String::new(),
            enabled: true,
            cooldown_seconds: 120,
            platforms: Vec::new(),
        }
    }
}

impl AutoReply {
    /// Whether it works in this chat.
    #[must_use]
    pub fn works_on(&self, platform: Platform) -> bool {
        self.platforms.is_empty() || self.platforms.contains(&platform)
    }
}

/// Why a list cannot be saved; the text is shown to the streamer.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AutoReplyError {
    /// Too many auto-replies.
    #[error("Можна мати щонайбільше {MAX_REPLIES} авто-відповідей.")]
    TooMany,
    /// A name is empty or too long.
    #[error("Назва авто-відповіді має бути від 1 до {MAX_NAME_CHARS} знаків.")]
    BadName,
    /// Two auto-replies share a name.
    #[error("Назва «{0}» уже є в іншої авто-відповіді.")]
    Taken(String),
    /// No phrase, too many, or one of the wrong length.
    #[error(
        "Авто-відповідь «{0}» потребує від 1 до {MAX_PHRASES} фраз по {MIN_PHRASE_CHARS}–{MAX_PHRASE_CHARS} знаків."
    )]
    BadPhrases(String),
    /// The answer is empty or too long.
    #[error("Відповідь «{0}» порожня або довша за {MAX_RESPONSE_CHARS} знаків.")]
    BadResponse(String),
    /// The answer uses a variable an auto-reply does not have.
    #[error("У відповіді «{0}» не можна вжити змінну {{{1}}}.")]
    UnknownVariable(String, String),
    /// The answer is a chat command, which the bot would then call itself.
    #[error("Відповідь «{0}» не може починатися з «{PREFIX}».")]
    Command(String),
}

/// Checks a list and tidies it: phrases trimmed, in lower case and without repeats.
///
/// # Errors
/// The first thing that is wrong, for the streamer to fix.
pub fn normalize(list: Vec<AutoReply>) -> Result<Vec<AutoReply>, AutoReplyError> {
    if list.len() > MAX_REPLIES {
        return Err(AutoReplyError::TooMany);
    }
    let mut names = HashSet::new();
    let mut tidy = Vec::with_capacity(list.len());
    for mut reply in list {
        reply.name = reply.name.trim().to_owned();
        if !(1..=MAX_NAME_CHARS).contains(&reply.name.chars().count()) {
            return Err(AutoReplyError::BadName);
        }
        if !names.insert(reply.name.to_lowercase()) {
            return Err(AutoReplyError::Taken(reply.name));
        }
        let mut phrases: Vec<String> = Vec::new();
        for phrase in &reply.phrases {
            let phrase = phrase
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            if !phrase.is_empty() && !phrases.contains(&phrase) {
                phrases.push(phrase);
            }
        }
        let fits = |phrase: &String| {
            (MIN_PHRASE_CHARS..=MAX_PHRASE_CHARS).contains(&phrase.chars().count())
        };
        if phrases.is_empty() || phrases.len() > MAX_PHRASES || !phrases.iter().all(fits) {
            return Err(AutoReplyError::BadPhrases(reply.name));
        }
        reply.phrases = phrases;
        reply.response = reply.response.trim().to_owned();
        if reply.response.is_empty() || reply.response.chars().count() > MAX_RESPONSE_CHARS {
            return Err(AutoReplyError::BadResponse(reply.name));
        }
        if reply.response.starts_with(PREFIX) {
            return Err(AutoReplyError::Command(reply.name));
        }
        if let Some(unknown) = commands::variables(&reply.response)
            .into_iter()
            .find(|name| !VARIABLES.contains(name))
        {
            let unknown = unknown.to_owned();
            return Err(AutoReplyError::UnknownVariable(reply.name, unknown));
        }
        reply.cooldown_seconds = reply.cooldown_seconds.min(MAX_COOLDOWN_SECONDS);
        reply.platforms.dedup();
        tidy.push(reply);
    }
    Ok(tidy)
}

/// Whether `phrase` stands in `text` as whole words. Both are already in lower case.
fn contains_words(text: &str, phrase: &str) -> bool {
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '\'' || c == '’');
    text.match_indices(phrase).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + phrase.len()..].chars().next();
        !is_word(before) && !is_word(after)
    })
}

/// The first switched-on auto-reply in this chat whose phrase the message contains.
#[must_use]
pub fn find<'a>(list: &'a [AutoReply], text: &str, platform: Platform) -> Option<&'a AutoReply> {
    let text = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    list.iter().find(|reply| {
        reply.enabled
            && reply.works_on(platform)
            && reply
                .phrases
                .iter()
                .any(|phrase| contains_words(&text, phrase))
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn reply(name: &str, phrases: &[&str], response: &str) -> AutoReply {
        AutoReply {
            name: name.into(),
            phrases: phrases.iter().map(|phrase| (*phrase).to_owned()).collect(),
            response: response.into(),
            ..AutoReply::default()
        }
    }

    #[test]
    fn phrases_match_as_whole_words_in_any_case() {
        let list = normalize(vec![
            reply(
                "Розклад",
                &["Коли   стрім", "розклад"],
                "Етери щовечора о 19:00.",
            ),
            reply("Тихо", &["привіт"], "Привіт, {user}!"),
        ])
        .unwrap();
        assert_eq!(list[0].phrases, ["коли стрім", "розклад"]);
        let found = |text| find(&list, text, Platform::Twitch).map(|item| item.name.clone());
        assert_eq!(found("А КОЛИ  стрім завтра?"), Some("Розклад".into()));
        assert_eq!(found("де розклад?"), Some("Розклад".into()));
        assert_eq!(found("розкладка клавіатури"), None);
        assert_eq!(found("Привіт усім"), Some("Тихо".into()));
        assert_eq!(found("Привітання"), None);
        let mut off = list.clone();
        off[0].enabled = false;
        off[1].platforms = vec![Platform::YouTube];
        assert_eq!(find(&off, "коли стрім", Platform::Twitch), None);
        assert!(find(&off, "привіт", Platform::YouTube).is_some());
    }

    #[test]
    fn the_list_is_checked_before_it_is_kept() {
        assert_eq!(
            normalize(vec![reply("Один", &["а"], "текст")]),
            Err(AutoReplyError::BadPhrases("Один".into()))
        );
        assert_eq!(
            normalize(vec![reply("Один", &[], "текст")]),
            Err(AutoReplyError::BadPhrases("Один".into()))
        );
        assert_eq!(
            normalize(vec![reply("Гра", &["гра"], "!гра")]),
            Err(AutoReplyError::Command("Гра".into()))
        );
        assert_eq!(
            normalize(vec![reply("Гра", &["гра"], "{args}")]),
            Err(AutoReplyError::UnknownVariable("Гра".into(), "args".into()))
        );
        assert_eq!(
            normalize(vec![
                reply("Гра", &["гра"], "раз"),
                reply("гра", &["гра"], "два")
            ]),
            Err(AutoReplyError::Taken("гра".into()))
        );
        let long = AutoReply {
            cooldown_seconds: 99_999,
            ..reply("Гра", &["гра"], "Граємо в {game}")
        };
        assert_eq!(
            normalize(vec![long]).unwrap()[0].cooldown_seconds,
            MAX_COOLDOWN_SECONDS
        );
    }
}
