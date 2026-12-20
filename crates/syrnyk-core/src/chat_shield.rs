//! Protection of the site's chat from a raid of trolls (requirement В-772).
//!
//! Every tool is a switch the streamer turns on or leaves off (В-773), and all of them start off,
//! so a new site's chat works as before:
//! - a limit of stickers one person sends in a minute;
//! - «Лише текст і емоджі»: no stickers at all;
//! - the newcomer threshold: for a set time after joining the site, a person sends no stickers
//!   and no links;
//! - «Захист від навали»: one switch, and only people who joined the site at least a set time ago
//!   may write, while stickers and links are off for everybody. The same switch turns it back.
//!
//! Moderators and the streamer are never stopped by these switches: they have to be able to calm
//! the chat down. The server decides who they are; this module holds the rules that need no
//! database. GIFs follow the sticker rules once the chat has them.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Most stickers one person may be allowed in a minute; more is no limit at all.
pub const MAX_STICKERS_PER_MINUTE: u32 = 60;
/// Longest newcomer threshold and longest age the raid protection may ask for: 30 days.
pub const MAX_MINUTES: u32 = 30 * 24 * 60;
/// How long ago a person must have joined to write while the raid protection is on, unless the
/// streamer chooses otherwise: one day. Raiders usually make their accounts minutes before.
pub const DEFAULT_RAID_MINUTES: u32 = 24 * 60;

/// The chat's switches against a raid. Stored with the site's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatShield {
    /// Most stickers one person sends in a minute; zero means no limit.
    pub stickers_per_minute: u32,
    /// «Лише текст і емоджі»: stickers are refused.
    pub text_and_emoji_only: bool,
    /// Minutes after joining during which a person sends no stickers and no links; zero is off.
    pub newcomer_minutes: u32,
    /// «Захист від навали» is on.
    pub raid_guard: bool,
    /// Minutes since joining a person needs to write while the raid protection is on.
    pub raid_minutes: u32,
}

impl Default for ChatShield {
    fn default() -> Self {
        Self {
            stickers_per_minute: 0,
            text_and_emoji_only: false,
            newcomer_minutes: 0,
            raid_guard: false,
            raid_minutes: DEFAULT_RAID_MINUTES,
        }
    }
}

impl ChatShield {
    /// True when no switch is on, so the server need not look up when the person joined.
    #[must_use]
    pub fn is_off(&self) -> bool {
        !self.raid_guard
            && !self.text_and_emoji_only
            && self.newcomer_minutes == 0
            && self.stickers_per_minute == 0
    }

    /// Keeps the numbers within their limits before they are stored. The raid protection always
    /// asks for at least one minute, or turning it on would change nothing.
    pub fn sanitize(&mut self) {
        self.stickers_per_minute = self.stickers_per_minute.min(MAX_STICKERS_PER_MINUTE);
        self.newcomer_minutes = self.newcomer_minutes.min(MAX_MINUTES);
        self.raid_minutes = self.raid_minutes.clamp(1, MAX_MINUTES);
    }
}

/// What a person tries to post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Post {
    /// A text message; `has_link` when it carries a web address.
    Text {
        /// The text holds at least one link.
        has_link: bool,
    },
    /// A sticker.
    Sticker,
}

/// Why a post was refused, in words the person reads under the chat field.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Refusal {
    /// The raid protection is on and the person joined too recently to write.
    #[error(
        "Увімкнено захист від навали: зараз пишуть лише ті, хто на сайті щонайменше {0}. Спробуйте пізніше."
    )]
    RaidTooNew(String),
    /// The raid protection is on: no stickers for anybody.
    #[error("Увімкнено захист від навали: наліпки тимчасово вимкнено.")]
    RaidNoStickers,
    /// The raid protection is on: no links for anybody.
    #[error("Увімкнено захист від навали: посилання тимчасово вимкнено.")]
    RaidNoLinks,
    /// «Лише текст і емоджі».
    #[error("Зараз у чаті лише текст і емоджі: наліпки вимкнено.")]
    TextOnly,
    /// A newcomer's sticker; the time left in words.
    #[error("Новачки надсилають наліпки не одразу. Ще {0}.")]
    NewcomerSticker(String),
    /// A newcomer's link; the time left in words.
    #[error("Новачки надсилають посилання не одразу. Ще {0}.")]
    NewcomerLink(String),
}

/// Checks a post of a person who joined the site `member_minutes` ago. The sticker limit per
/// minute needs a clock and is kept by the server; everything else is decided here.
///
/// # Errors
/// Returns the switch that refuses the post.
pub fn check(shield: &ChatShield, member_minutes: u64, post: Post) -> Result<(), Refusal> {
    if shield.raid_guard {
        if member_minutes < u64::from(shield.raid_minutes) {
            return Err(Refusal::RaidTooNew(duration_text(
                shield.raid_minutes.into(),
            )));
        }
        match post {
            Post::Sticker => return Err(Refusal::RaidNoStickers),
            Post::Text { has_link: true } => return Err(Refusal::RaidNoLinks),
            Post::Text { has_link: false } => {}
        }
    }
    if shield.text_and_emoji_only && post == Post::Sticker {
        return Err(Refusal::TextOnly);
    }
    let threshold = u64::from(shield.newcomer_minutes);
    if member_minutes < threshold {
        let left = duration_text(threshold - member_minutes);
        match post {
            Post::Sticker => return Err(Refusal::NewcomerSticker(left)),
            Post::Text { has_link: true } => return Err(Refusal::NewcomerLink(left)),
            Post::Text { has_link: false } => {}
        }
    }
    Ok(())
}

/// «5 хв», «2 год 30 хв», «3 дн»: a span of minutes, rounded to what a person cares about.
#[must_use]
pub fn duration_text(minutes: u64) -> String {
    let minutes = minutes.max(1);
    let (days, hours, rest) = (minutes / 1_440, minutes % 1_440 / 60, minutes % 60);
    match (days, hours, rest) {
        (0, 0, rest) => format!("{rest}\u{a0}хв"),
        (0, hours, 0) => format!("{hours}\u{a0}год"),
        (0, hours, rest) => format!("{hours}\u{a0}год {rest}\u{a0}хв"),
        (days, 0, _) => format!("{days}\u{a0}дн"),
        (days, hours, _) => format!("{days}\u{a0}дн {hours}\u{a0}год"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: Post = Post::Text { has_link: false };
    const LINK: Post = Post::Text { has_link: true };

    #[test]
    fn a_new_site_lets_everything_through() {
        let shield = ChatShield::default();
        assert!(shield.is_off());
        for post in [TEXT, LINK, Post::Sticker] {
            assert_eq!(check(&shield, 0, post), Ok(()));
        }
    }

    #[test]
    fn text_and_emoji_only_refuses_stickers_alone() {
        let shield = ChatShield {
            text_and_emoji_only: true,
            ..ChatShield::default()
        };
        assert_eq!(check(&shield, 0, Post::Sticker), Err(Refusal::TextOnly));
        assert_eq!(check(&shield, 0, TEXT), Ok(()));
        assert_eq!(check(&shield, 0, LINK), Ok(()));
    }

    #[test]
    fn a_newcomer_waits_for_stickers_and_links_but_may_talk() {
        let shield = ChatShield {
            newcomer_minutes: 60,
            ..ChatShield::default()
        };
        assert_eq!(check(&shield, 15, TEXT), Ok(()));
        assert_eq!(
            check(&shield, 15, Post::Sticker),
            Err(Refusal::NewcomerSticker("45\u{a0}хв".into()))
        );
        assert_eq!(
            check(&shield, 15, LINK),
            Err(Refusal::NewcomerLink("45\u{a0}хв".into()))
        );
        assert_eq!(check(&shield, 60, Post::Sticker), Ok(()));
        assert_eq!(check(&shield, 60, LINK), Ok(()));
    }

    #[test]
    fn the_raid_protection_keeps_out_new_people_and_all_stickers_and_links() {
        let shield = ChatShield {
            raid_guard: true,
            raid_minutes: 24 * 60,
            ..ChatShield::default()
        };
        let refused = check(&shield, 10, TEXT).unwrap_err();
        assert_eq!(refused, Refusal::RaidTooNew("1\u{a0}дн".into()));
        assert!(refused.to_string().contains("щонайменше 1\u{a0}дн"));
        let old = 10 * 24 * 60;
        assert_eq!(check(&shield, old, TEXT), Ok(()));
        assert_eq!(
            check(&shield, old, Post::Sticker),
            Err(Refusal::RaidNoStickers)
        );
        assert_eq!(check(&shield, old, LINK), Err(Refusal::RaidNoLinks));
    }

    #[test]
    fn turning_the_raid_protection_off_restores_the_chat() {
        let mut shield = ChatShield {
            raid_guard: true,
            ..ChatShield::default()
        };
        assert!(check(&shield, 0, TEXT).is_err());
        shield.raid_guard = false;
        assert_eq!(check(&shield, 0, Post::Sticker), Ok(()));
    }

    #[test]
    fn stored_numbers_stay_within_their_limits() {
        let mut shield = ChatShield {
            stickers_per_minute: 1_000,
            newcomer_minutes: u32::MAX,
            raid_minutes: 0,
            ..ChatShield::default()
        };
        shield.sanitize();
        assert_eq!(shield.stickers_per_minute, MAX_STICKERS_PER_MINUTE);
        assert_eq!(shield.newcomer_minutes, MAX_MINUTES);
        assert_eq!(shield.raid_minutes, 1);
    }

    #[test]
    fn settings_saved_before_the_shield_existed_read_as_all_off() {
        let shield: ChatShield = serde_json::from_str("{}").unwrap();
        assert_eq!(shield, ChatShield::default());
        let partial: ChatShield = serde_json::from_str(r#"{"raid_guard": true}"#).unwrap();
        assert_eq!(partial.raid_minutes, DEFAULT_RAID_MINUTES);
    }

    #[test]
    fn durations_read_as_a_person_says_them() {
        assert_eq!(duration_text(0), "1\u{a0}хв");
        assert_eq!(duration_text(45), "45\u{a0}хв");
        assert_eq!(duration_text(120), "2\u{a0}год");
        assert_eq!(duration_text(150), "2\u{a0}год 30\u{a0}хв");
        assert_eq!(duration_text(3 * 1_440), "3\u{a0}дн");
        assert_eq!(duration_text(1_440 + 300), "1\u{a0}дн 5\u{a0}год");
    }
}
