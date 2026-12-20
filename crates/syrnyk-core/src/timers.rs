//! Bot timers (В-03, В-15): a line the bot writes in the chats every so many minutes while the
//! stream is live, such as «Підпишіться на канал: {site}». A timer waits for both its interval and
//! a few messages of people since its last line, so a quiet chat is not filled with the bot.
//!
//! The rules here are pure; the server runs the clock (`syrnykcast::timers`).

use crate::chat::Platform;
use crate::commands::{self, PREFIX};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

/// Most timers one channel keeps.
pub const MAX_TIMERS: usize = 20;
/// Longest timer name.
pub const MAX_NAME_CHARS: usize = 40;
/// Longest text.
pub const MAX_TEXT_CHARS: usize = 400;
/// Shortest pause between two lines of one timer, in minutes.
pub const MIN_INTERVAL_MINUTES: u32 = 5;
/// Longest pause, in minutes.
pub const MAX_INTERVAL_MINUTES: u32 = 240;
/// Most messages of people a timer may wait for.
pub const MAX_MIN_MESSAGES: u32 = 1_000;
/// Variables a timer text may use. A timer answers nobody, so there is no `{user}`, `{args}`
/// or `{count}`.
pub const VARIABLES: &[&str] = &["game", "title", "uptime", "site", "commands"];

/// One timer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    /// Name the streamer knows it by: «Підписка».
    pub name: String,
    /// What the bot writes, with variables.
    pub text: String,
    /// Switched on.
    pub enabled: bool,
    /// Minutes between two lines.
    pub interval_minutes: u32,
    /// Messages of people since the last line before the next one goes out.
    pub min_messages: u32,
    /// Chats it writes to; empty means all of them.
    pub platforms: Vec<Platform>,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            name: String::new(),
            text: String::new(),
            enabled: true,
            interval_minutes: 15,
            min_messages: 5,
            platforms: Vec::new(),
        }
    }
}

impl Timer {
    /// Whether it writes to this chat.
    #[must_use]
    pub fn works_on(&self, platform: Platform) -> bool {
        self.platforms.is_empty() || self.platforms.contains(&platform)
    }

    /// Whether the timer may write now: switched on, its interval has passed since `since_ms`
    /// (its last line, or the start of the stream) and people wrote enough since then.
    #[must_use]
    pub fn due(&self, since_ms: u64, now_ms: u64, messages: u64) -> bool {
        self.enabled
            && now_ms.saturating_sub(since_ms) >= u64::from(self.interval_minutes) * 60_000
            && messages >= u64::from(self.min_messages)
    }
}

/// Why a timer list cannot be saved; the text is shown to the streamer.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TimerError {
    /// Too many timers.
    #[error("Можна мати щонайбільше {MAX_TIMERS} таймерів.")]
    TooMany,
    /// A name is empty or too long.
    #[error("Назва таймера має бути від 1 до {MAX_NAME_CHARS} знаків.")]
    BadName,
    /// Two timers share a name.
    #[error("Назва «{0}» уже є в іншого таймера.")]
    Taken(String),
    /// The text is empty or too long.
    #[error("Текст таймера «{0}» порожній або довший за {MAX_TEXT_CHARS} знаків.")]
    BadText(String),
    /// The text uses a variable a timer does not have.
    #[error("У таймері «{0}» не можна вжити змінну {{{1}}}.")]
    UnknownVariable(String, String),
    /// The text is a chat command, which the bot would then call itself.
    #[error("Текст таймера «{0}» не може починатися з «{PREFIX}».")]
    Command(String),
    /// The interval is out of range.
    #[error(
        "Таймер «{0}» має писати не частіше ніж раз на {MIN_INTERVAL_MINUTES} хв і не рідше ніж раз на {MAX_INTERVAL_MINUTES} хв."
    )]
    BadInterval(String),
}

/// Checks a list and tidies it: names and texts trimmed, the message count capped, repeated
/// chats removed.
///
/// # Errors
/// The first thing that is wrong, for the streamer to fix.
pub fn normalize(list: Vec<Timer>) -> Result<Vec<Timer>, TimerError> {
    if list.len() > MAX_TIMERS {
        return Err(TimerError::TooMany);
    }
    let mut names = HashSet::new();
    let mut tidy = Vec::with_capacity(list.len());
    for mut timer in list {
        timer.name = timer.name.trim().to_owned();
        if !(1..=MAX_NAME_CHARS).contains(&timer.name.chars().count()) {
            return Err(TimerError::BadName);
        }
        if !names.insert(timer.name.to_lowercase()) {
            return Err(TimerError::Taken(timer.name));
        }
        timer.text = timer.text.trim().to_owned();
        if timer.text.is_empty() || timer.text.chars().count() > MAX_TEXT_CHARS {
            return Err(TimerError::BadText(timer.name));
        }
        if timer.text.starts_with(PREFIX) {
            return Err(TimerError::Command(timer.name));
        }
        if let Some(unknown) = commands::variables(&timer.text)
            .into_iter()
            .find(|name| !VARIABLES.contains(name))
        {
            let unknown = unknown.to_owned();
            return Err(TimerError::UnknownVariable(timer.name, unknown));
        }
        if !(MIN_INTERVAL_MINUTES..=MAX_INTERVAL_MINUTES).contains(&timer.interval_minutes) {
            return Err(TimerError::BadInterval(timer.name));
        }
        timer.min_messages = timer.min_messages.min(MAX_MIN_MESSAGES);
        let mut platforms = Vec::new();
        for platform in timer.platforms {
            if !platforms.contains(&platform) {
                platforms.push(platform);
            }
        }
        timer.platforms = platforms;
        tidy.push(timer);
    }
    Ok(tidy)
}

/// A timer that may write now, with when it last wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waiting {
    /// Its place in the list.
    pub index: usize,
    /// Its last line, or the start of the stream.
    pub since_ms: u64,
}

/// Of the timers that may write, the one that has waited longest; the earlier one in the list
/// on a tie. One line per round keeps the bot from writing several at once.
#[must_use]
pub fn pick(waiting: &[Waiting]) -> Option<usize> {
    waiting
        .iter()
        .min_by_key(|item| (item.since_ms, item.index))
        .map(|item| item.index)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn timer(name: &str, text: &str) -> Timer {
        Timer {
            name: name.into(),
            text: text.into(),
            ..Timer::default()
        }
    }

    #[test]
    fn a_timer_waits_for_its_interval_and_for_people() {
        let timer = Timer {
            interval_minutes: 10,
            min_messages: 3,
            ..timer("Сайт", "Сайт каналу: {site}")
        };
        let start = 1_000_000;
        let ten_minutes = 10 * 60_000;
        assert!(!timer.due(start, start + ten_minutes - 1, 3));
        assert!(!timer.due(start, start + ten_minutes, 2));
        assert!(timer.due(start, start + ten_minutes, 3));
        let off = Timer {
            enabled: false,
            ..timer.clone()
        };
        assert!(!off.due(start, start + ten_minutes, 3));
    }

    #[test]
    fn the_list_is_checked_before_it_is_kept() {
        let ok = normalize(vec![Timer {
            min_messages: 5_000,
            platforms: vec![Platform::Twitch, Platform::Twitch],
            ..timer("  Сайт ", "  Сайт каналу: {site} ")
        }])
        .unwrap();
        assert_eq!(ok[0].name, "Сайт");
        assert_eq!(ok[0].text, "Сайт каналу: {site}");
        assert_eq!(ok[0].min_messages, MAX_MIN_MESSAGES);
        assert_eq!(ok[0].platforms, vec![Platform::Twitch]);

        let twice = vec![timer("Сайт", "раз"), timer("сайт", "два")];
        assert_eq!(normalize(twice), Err(TimerError::Taken("сайт".into())));
        assert_eq!(
            normalize(vec![timer("Привіт", "Привіт, {user}!")]),
            Err(TimerError::UnknownVariable("Привіт".into(), "user".into()))
        );
        assert_eq!(
            normalize(vec![timer("Гра", "!гра")]),
            Err(TimerError::Command("Гра".into()))
        );
        assert_eq!(
            normalize(vec![Timer {
                interval_minutes: 1,
                ..timer("Часто", "текст")
            }]),
            Err(TimerError::BadInterval("Часто".into()))
        );
        assert_eq!(
            normalize(vec![timer("", "текст")]),
            Err(TimerError::BadName)
        );
        assert_eq!(
            normalize(vec![timer("Порожній", " ")]),
            Err(TimerError::BadText("Порожній".into()))
        );
        let many = (0..=MAX_TIMERS)
            .map(|n| timer(&n.to_string(), "текст"))
            .collect();
        assert_eq!(normalize(many), Err(TimerError::TooMany));
    }

    #[test]
    fn the_longest_waiting_timer_goes_first() {
        assert_eq!(pick(&[]), None);
        let waiting = [
            Waiting {
                index: 0,
                since_ms: 500,
            },
            Waiting {
                index: 2,
                since_ms: 100,
            },
            Waiting {
                index: 1,
                since_ms: 100,
            },
        ];
        assert_eq!(pick(&waiting), Some(1));
    }
}
