//! Subscribers' own packs of stickers and emoji (requirements
//! В-450…В-452, В-464, В-466): who may hold how much, so one person cannot fill the streamer's disk.
//!
//! The person who hosts the site sets the limits. The defaults
//! are 50 stickers (still or animated, 512×512) and 150 small
//! emoji per subscriber — and our space limit: a sticker after the site's careful compression
//! usually takes 30–200 KiB still and up to 2 MiB animated, an emoji 5–50 KiB, so 25 MiB holds
//! the full 150 emoji and 50 stickers with a dozen animated ones. The number of packs is not
//! limited on its own: a person may keep a hundred packs of one sticker each, as long as the
//! pictures fit. Every pack needs a picture to make sense, so the pack count
//! never exceeds stickers plus emoji, which keeps empty packs from piling up.

use crate::rewards::ukrainian_plural;
use serde::{Deserialize, Serialize};

/// Longest pack name.
const MAX_PACK_NAME_CHARS: usize = 40;
/// Highest limit of pictures the streamer may set; past this the menu itself gets unusable.
const MOST_PICTURES: usize = 5_000;
/// Highest space per person the streamer may set, MiB: 10 GiB.
const MOST_MEGABYTES: u64 = 10 * 1024;
/// Highest number of other people's packs in one menu.
const MOST_LIBRARY: usize = 500;
/// Highest number of favourites.
const MOST_SAVED: usize = 5_000;
/// Bytes in a MiB.
const MIB: u64 = 1024 * 1024;

/// How much one subscriber may hold; the streamer's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackLimits {
    /// Stickers in all one's packs.
    pub stickers: usize,
    /// Emoji in all one's packs.
    pub emoji: usize,
    /// Space all one's pictures may take, MiB.
    pub megabytes: u64,
    /// Other people's packs in one's menu.
    pub library: usize,
    /// Stickers in one's favourites (В-453). A favourite only points at a picture already in the
    /// site's store, so it takes no extra space.
    pub saved: usize,
}

impl Default for PackLimits {
    fn default() -> Self {
        Self {
            stickers: 50,
            emoji: 150,
            megabytes: 25,
            library: 20,
            saved: 200,
        }
    }
}

impl PackLimits {
    /// Space in bytes.
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.megabytes.saturating_mul(MIB)
    }

    /// Packs one person may make: one picture each at most.
    #[must_use]
    pub const fn packs(self) -> usize {
        self.stickers.saturating_add(self.emoji)
    }
}

/// Why limits cannot be saved; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LimitsError {
    /// A count out of range.
    #[error("Наліпок і емоджі на людину — від 1 до {MOST_PICTURES}.")]
    Pictures,
    /// Space out of range.
    #[error("Місце на людину — від 1 до {MOST_MEGABYTES} МБ.")]
    Space,
    /// Library or favourites out of range.
    #[error(
        "Чужих пакунків у меню — від 0 до {MOST_LIBRARY}, обраних наліпок — від 0 до {MOST_SAVED}."
    )]
    Lists,
}

/// Checks the streamer's limits.
///
/// # Errors
/// Fails when a limit is out of its range.
pub fn check_limits(limits: PackLimits) -> Result<PackLimits, LimitsError> {
    if !(1..=MOST_PICTURES).contains(&limits.stickers)
        || !(1..=MOST_PICTURES).contains(&limits.emoji)
    {
        return Err(LimitsError::Pictures);
    }
    if !(1..=MOST_MEGABYTES).contains(&limits.megabytes) {
        return Err(LimitsError::Space);
    }
    if limits.library > MOST_LIBRARY || limits.saved > MOST_SAVED {
        return Err(LimitsError::Lists);
    }
    Ok(limits)
}

/// What a pack holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackKind {
    /// Big pictures sent on their own.
    Stickers,
    /// Small pictures used inside a message as `:name:`.
    Emoji,
}

impl PackKind {
    /// The stored name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stickers => "stickers",
            Self::Emoji => "emoji",
        }
    }

    /// The kind from its stored name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "stickers" => Some(Self::Stickers),
            "emoji" => Some(Self::Emoji),
            _ => None,
        }
    }
}

/// What one person already holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Their packs.
    pub packs: usize,
    /// Stickers in all their packs.
    pub stickers: usize,
    /// Emoji in all their packs.
    pub emoji: usize,
    /// Space their pictures take.
    pub bytes: u64,
}

/// «1 наліпка», «3 наліпки», «5 наліпок».
fn counted(count: usize, one: &str, few: &str, many: &str) -> String {
    let number = i64::try_from(count).unwrap_or(i64::MAX);
    format!("{count} {}", ukrainian_plural(number, one, few, many))
}

/// Why something cannot be added; the text is for the subscriber. Each carries the limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LimitError {
    /// Too many packs: more than one per picture allowed.
    #[error(
        "У вас уже {}. Додайте картинки в наявні або приберіть порожній пакунок.",
        counted(*.0, "пакунок", "пакунки", "пакунків")
    )]
    Packs(usize),
    /// Too many stickers.
    #[error(
        "У ваших пакунках уже {}, більше на цьому каналі не можна. Приберіть якусь, щоб додати нову.",
        counted(*.0, "наліпка", "наліпки", "наліпок")
    )]
    Stickers(usize),
    /// Too many emoji.
    #[error(
        "У ваших пакунках уже {0} емоджі, більше на цьому каналі не можна. Приберіть якесь, щоб додати нове."
    )]
    Emoji(usize),
    /// Too much space, MiB.
    #[error(
        "Ваші картинки вже займають {0} МБ, більше на цьому каналі не можна. Приберіть кілька великих анімованих, щоб додати нову."
    )]
    Bytes(u64),
    /// Too many packs of other people.
    #[error(
        "Ви вже додали собі {}. Приберіть якийсь, щоб додати новий.",
        counted(*.0, "чужий пакунок", "чужі пакунки", "чужих пакунків")
    )]
    Library(usize),
    /// Too many favourites.
    #[error(
        "В обраному вже {}. Приберіть якусь у «Мої пакунки», щоб додати нову.",
        counted(*.0, "наліпка", "наліпки", "наліпок")
    )]
    Saved(usize),
}

/// Whether one more pack fits.
///
/// # Errors
/// Returns which limit it would break.
pub const fn check_new_pack(usage: Usage, limits: PackLimits) -> Result<(), LimitError> {
    if usage.packs >= limits.packs() {
        Err(LimitError::Packs(limits.packs()))
    } else {
        Ok(())
    }
}

/// Whether a picture of `bytes` fits; `replacing` is the size of the picture with the same name it
/// replaces, which frees its place.
///
/// # Errors
/// Returns which limit it would break.
pub fn check_new_item(
    usage: Usage,
    limits: PackLimits,
    kind: PackKind,
    bytes: u64,
    replacing: Option<u64>,
) -> Result<(), LimitError> {
    if replacing.is_none() {
        match kind {
            PackKind::Stickers if usage.stickers >= limits.stickers => {
                return Err(LimitError::Stickers(limits.stickers));
            }
            PackKind::Emoji if usage.emoji >= limits.emoji => {
                return Err(LimitError::Emoji(limits.emoji));
            }
            _ => {}
        }
    }
    let after = usage
        .bytes
        .saturating_sub(replacing.unwrap_or(0))
        .saturating_add(bytes);
    if after > limits.bytes() {
        return Err(LimitError::Bytes(limits.megabytes));
    }
    Ok(())
}

/// A pack name tidied for storage, or `None` when nothing is left of it.
#[must_use]
pub fn tidy_pack_name(name: &str) -> Option<String> {
    // Control characters go first, so none of them leaves a space behind.
    let visible: String = name.chars().filter(|c| !c.is_control()).collect();
    let tidy: String = visible
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_PACK_NAME_CHARS)
        .collect();
    // Cutting at the limit may stop right after a space.
    let tidy = tidy.trim_end();
    (!tidy.is_empty()).then(|| tidy.to_owned())
}

/// A picture name: 2–32 letters, digits or `_`, as for the channel's emoji and stickers.
#[must_use]
pub fn valid_item_name(name: &str) -> bool {
    (2..=32).contains(&name.chars().count())
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limits_hold_and_packs_are_limited_only_by_pictures() {
        let limits = PackLimits::default();
        let empty = Usage::default();
        assert_eq!(check_new_pack(empty, limits), Ok(()));
        // A hundred packs of one sticker each fit.
        let hundred = Usage {
            packs: 100,
            stickers: 100,
            ..empty
        };
        assert_eq!(check_new_pack(hundred, limits), Ok(()));
        let full_packs = Usage {
            packs: limits.packs(),
            ..empty
        };
        assert_eq!(
            check_new_pack(full_packs, limits),
            Err(LimitError::Packs(200))
        );

        let stickers = Usage {
            stickers: limits.stickers,
            ..empty
        };
        assert_eq!(
            check_new_item(stickers, limits, PackKind::Stickers, 1_000, None),
            Err(LimitError::Stickers(50))
        );
        assert_eq!(
            check_new_item(stickers, limits, PackKind::Stickers, 1_000, Some(900)),
            Ok(()),
            "replacing a picture keeps the count"
        );
        assert_eq!(
            check_new_item(stickers, limits, PackKind::Emoji, 1_000, None),
            Ok(()),
            "stickers and emoji count apart"
        );
        let emoji = Usage {
            emoji: limits.emoji,
            ..empty
        };
        assert_eq!(
            check_new_item(emoji, limits, PackKind::Emoji, 10, None),
            Err(LimitError::Emoji(150))
        );

        let nearly_full = Usage {
            bytes: limits.bytes() - 100,
            ..empty
        };
        assert_eq!(
            check_new_item(nearly_full, limits, PackKind::Stickers, 100, None),
            Ok(())
        );
        assert_eq!(
            check_new_item(nearly_full, limits, PackKind::Stickers, 101, None),
            Err(LimitError::Bytes(25))
        );
        assert_eq!(
            check_new_item(nearly_full, limits, PackKind::Stickers, 2_000, Some(1_900)),
            Ok(()),
            "a replaced picture frees its space"
        );

        // The streamer's own numbers are used, and the messages name them.
        let bigger = PackLimits {
            stickers: 500,
            megabytes: 1_024,
            ..limits
        };
        assert_eq!(
            check_new_item(stickers, bigger, PackKind::Stickers, 1_000, None),
            Ok(())
        );
        assert!(
            LimitError::Stickers(500)
                .to_string()
                .contains("500 наліпок")
        );
        assert!(LimitError::Stickers(1).to_string().contains("1 наліпка,"));
        assert!(
            LimitError::Library(3)
                .to_string()
                .contains("3 чужі пакунки")
        );
    }

    #[test]
    fn the_streamer_cannot_set_limits_that_break_the_site() {
        assert!(check_limits(PackLimits::default()).is_ok());
        let none = PackLimits {
            stickers: 0,
            ..PackLimits::default()
        };
        assert_eq!(check_limits(none), Err(LimitsError::Pictures));
        let huge = PackLimits {
            megabytes: 1_000_000,
            ..PackLimits::default()
        };
        assert_eq!(check_limits(huge), Err(LimitsError::Space));
        let no_library = PackLimits {
            library: 0,
            saved: 0,
            ..PackLimits::default()
        };
        assert!(
            check_limits(no_library).is_ok(),
            "the streamer may switch these off"
        );
    }

    #[test]
    fn names_are_tidied_and_checked() {
        assert_eq!(
            tidy_pack_name("  Мої   котики \u{7} "),
            Some("Мої котики".into())
        );
        assert_eq!(tidy_pack_name("   "), None);
        let long = format!("{} кінець", "а".repeat(MAX_PACK_NAME_CHARS - 1));
        assert!(!tidy_pack_name(&long).unwrap().ends_with(' '));
        assert!(valid_item_name("kotyk_2"));
        assert!(valid_item_name("сирник"));
        assert!(!valid_item_name("a"));
        assert!(!valid_item_name("з пробілом"));
        assert_eq!(PackKind::parse("emoji"), Some(PackKind::Emoji));
        assert_eq!(PackKind::parse("gifs"), None);
    }
}
