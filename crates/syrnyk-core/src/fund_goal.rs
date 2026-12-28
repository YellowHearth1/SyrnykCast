//! A fundraising goal of the channel (requirement В-746): «when we raise 1000, my stickers and
//! emoji become free for everybody».
//!
//! The streamer sets the target in the site's own currency, like every price of the site. Money
//! that reaches the streamer counts towards it: every donation after the goal starts, turned into
//! the currency at the site's rate, and sums the streamer adds by hand for money that came another
//! way. Spending from a viewer's wallet never counts, because the donation that filled the wallet
//! already did. When the sum reaches the target, the streamer's sets open to everybody
//! (see [`crate::sticker_access`]) and stay open until the streamer starts a new goal or ends this
//! one.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Longest title of a goal.
pub const MAX_TITLE_CHARS: usize = 80;
/// Highest target, in the site's currency; past this it is surely a typo with extra zeros.
pub const MAX_TARGET: u32 = 10_000_000;
/// Donation ids remembered, so a donation seen both by the regular check and by Donatello's
/// callback counts once. A few hundred covers far more than one check ever reads.
const COUNTED_MEMORY: usize = 500;
/// Words up to this long between the numbers of a collection's title, such as «з» or «грн», are no
/// part of its name.
const LONGEST_LINK_WORD: usize = 3;

/// The goal as the site stores it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FundGoal {
    /// The goal is running or reached; off means there is no goal.
    pub active: bool,
    /// The streamer's own words, shown above the progress; may be empty.
    pub title: String,
    /// The sum to raise, in the site's currency.
    pub target: u32,
    /// What has been raised so far, in the site's currency.
    pub raised: i64,
    /// When the goal started, Unix milliseconds.
    pub started_at: i64,
    /// When the goal was reached, Unix milliseconds.
    pub reached_at: Option<i64>,
    /// Ids of donations already counted, newest last.
    pub counted: VecDeque<String>,
    /// The name of a collection made on Donatello (requirement В-579). When set, only donations
    /// made to that collection count; empty counts every donation.
    pub donatello_goal: String,
}

/// Why a goal cannot start; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GoalError {
    /// The target is zero or a typo.
    #[error("Сума цілі — від 1 до {MAX_TARGET}.")]
    Target,
    /// A sum added by hand is zero or a typo.
    #[error("Вкажіть суму від 1 до {MAX_TARGET}, зі знаком мінус, щоб відняти.")]
    Amount,
    /// The goal is reached or off, so nothing can be added.
    #[error("Ціль уже досягнуто або вимкнено: почніть нову, щоб рахувати знову.")]
    Closed,
}

/// What counting a sum did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    /// Nothing changed: no running goal, nothing to add, or the donation was counted before.
    Ignored,
    /// The sum was added; the goal is still ahead.
    Added,
    /// The sum was added and reached the goal just now.
    Reached,
}

impl FundGoal {
    /// A new running goal.
    ///
    /// # Errors
    /// Fails when the target is out of range.
    pub fn start(title: &str, target: u32, now: i64) -> Result<Self, GoalError> {
        if !(1..=MAX_TARGET).contains(&target) {
            return Err(GoalError::Target);
        }
        Ok(Self {
            active: true,
            title: title.trim().chars().take(MAX_TITLE_CHARS).collect(),
            target,
            raised: 0,
            started_at: now,
            reached_at: None,
            counted: VecDeque::new(),
            donatello_goal: String::new(),
        })
    }

    /// Counts only donations made to the named Donatello collection; empty counts every donation.
    #[must_use]
    pub fn for_donatello_goal(mut self, name: &str) -> Self {
        self.donatello_goal = name.split_whitespace().collect::<Vec<_>>().join(" ");
        self.donatello_goal = self.donatello_goal.chars().take(MAX_TITLE_CHARS).collect();
        self
    }

    /// Whether a donation made to the Donatello collection `name` (empty: none) counts here.
    #[must_use]
    pub fn takes_donatello_goal(&self, name: &str) -> bool {
        self.donatello_goal.is_empty() || same_collection(&self.donatello_goal, name)
    }

    /// The goal is reached, so the streamer's sets are open to everybody.
    #[must_use]
    pub const fn is_reached(&self) -> bool {
        self.active && self.reached_at.is_some()
    }

    /// The goal is still being raised.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.active && self.reached_at.is_none()
    }

    /// How far along, 0–100.
    #[must_use]
    pub fn percent(&self) -> u8 {
        if self.target == 0 {
            return 0;
        }
        let share = self.raised.clamp(0, i64::from(self.target)) * 100 / i64::from(self.target);
        u8::try_from(share).unwrap_or(100)
    }

    /// Counts a donation once: `reference` is the donation's id, `amount` its value in the site's
    /// currency.
    pub fn count_donation(&mut self, reference: &str, amount: i64, now: i64) -> Counted {
        if !self.is_running() || amount <= 0 || self.counted.iter().any(|id| id == reference) {
            return Counted::Ignored;
        }
        self.counted.push_back(reference.to_owned());
        while self.counted.len() > COUNTED_MEMORY {
            self.counted.pop_front();
        }
        self.add(amount, now)
    }

    /// Adds a sum the streamer typed, or takes one away to fix a mistake; never below zero.
    ///
    /// # Errors
    /// Fails when the goal is not running or the sum is zero or a typo.
    pub fn adjust(&mut self, amount: i64, now: i64) -> Result<Counted, GoalError> {
        if amount == 0 || amount.unsigned_abs() > u64::from(MAX_TARGET) {
            return Err(GoalError::Amount);
        }
        if !self.is_running() {
            return Err(GoalError::Closed);
        }
        if amount < 0 {
            self.raised = self.raised.saturating_add(amount).max(0);
            return Ok(Counted::Added);
        }
        Ok(self.add(amount, now))
    }

    fn add(&mut self, amount: i64, now: i64) -> Counted {
        self.raised = self.raised.saturating_add(amount);
        if self.raised >= i64::from(self.target) {
            self.reached_at = Some(now);
            return Counted::Reached;
        }
        Counted::Added
    }
}

/// Whether the streamer's `typed` name and the `given` one are the same Donatello collection, whatever
/// the case and the spaces.
///
/// Donatello lets a streamer put templates in braces into the title, such as «На мікрофон: {сума}»,
/// and gives donations the title with the braces, while the page shows numbers in their place. So
/// the streamer may have typed the title as in the settings, as the page shows it, or without its
/// changing part; all three are the same collection.
fn same_collection(typed: &str, given: &str) -> bool {
    let (typed, given) = (tidy(typed), tidy(given));
    // The typed name was cut at its longest, perhaps at a space, so a longer title only has to
    // begin the same way.
    let cut = typed.chars().count() + 1 >= MAX_TITLE_CHARS && given.starts_with(&typed);
    if typed == given || cut {
        return true;
    }
    if typed.is_empty() || given.is_empty() {
        return false;
    }
    let (typed_parts, given_parts) = (fixed_parts(&typed), fixed_parts(&given));
    if typed_parts.len() == 1 && given_parts.len() == 1 {
        return false;
    }
    let (typed_words, given_words) = (words(&typed_parts), words(&given_parts));
    // A title of templates alone says nothing about which collection it is.
    if typed_words.is_empty() || given_words.is_empty() {
        return false;
    }
    typed_words == given_words
        || name_alone(&typed_parts) == name_alone(&given_parts)
        || (typed_parts.len() == 1 && fits(&typed, &given_parts))
        || (given_parts.len() == 1 && fits(&given, &typed_parts))
}

/// The fixed text as one line, without the punctuation at its ends.
fn words(parts: &[&str]) -> String {
    tidy(&parts.join(" "))
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_owned()
}

/// The name in a title such as «На мікрофон: {сума} з {ціль} грн»: the text before the first
/// template, when after it come only short words such as «з» or «грн». Otherwise the whole text.
fn name_alone(parts: &[&str]) -> String {
    let only_short = |part: &&str| {
        part.split(|c: char| !c.is_alphanumeric())
            .all(|word| word.chars().count() <= LONGEST_LINK_WORD)
    };
    match parts {
        [name, rest @ ..] if rest.iter().all(only_short) && !words(&[name]).is_empty() => {
            words(&[name])
        }
        _ => words(parts),
    }
}

/// In lower case, with single spaces.
fn tidy(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The text around the templates in braces: one part when there are none. A brace without a pair is
/// ordinary text.
fn fixed_parts(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((_, after)) = after.split_once('}') else {
            break;
        };
        parts.push(before);
        rest = after;
    }
    parts.push(rest);
    parts
}

/// Whether `shown` is the title whose fixed text is `parts`, with something in place of each template.
fn fits(shown: &str, parts: &[&str]) -> bool {
    let [first, middle @ .., last] = parts else {
        return false;
    };
    let Some(mut rest) = shown.strip_prefix(first) else {
        return false;
    };
    for part in middle {
        let Some((_, after)) = rest.split_once(part) else {
            return false;
        };
        rest = after;
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_needs_a_sensible_target_and_keeps_a_short_title() {
        assert_eq!(FundGoal::start("x", 0, 1), Err(GoalError::Target));
        assert_eq!(
            FundGoal::start("x", MAX_TARGET + 1, 1),
            Err(GoalError::Target)
        );
        let goal = FundGoal::start(&format!("  {}  ", "ц".repeat(200)), 1000, 7).unwrap();
        assert_eq!(goal.title.chars().count(), MAX_TITLE_CHARS);
        assert!(goal.is_running());
        assert!(!goal.is_reached());
        assert_eq!((goal.raised, goal.started_at, goal.percent()), (0, 7, 0));
    }

    #[test]
    fn a_goal_tied_to_a_donatello_collection_takes_only_its_donations() {
        let any = FundGoal::start("", 100, 0).unwrap();
        assert!(any.takes_donatello_goal(""));
        assert!(any.takes_donatello_goal("Інший збір"));
        let tied = FundGoal::start("", 100, 0)
            .unwrap()
            .for_donatello_goal("  На   мікрофон ");
        assert_eq!(tied.donatello_goal, "На мікрофон");
        assert!(tied.takes_donatello_goal("на мікрофон"));
        assert!(tied.takes_donatello_goal(" На  мікрофон"));
        assert!(!tied.takes_donatello_goal(""));
        assert!(!tied.takes_donatello_goal("На дрон"));
    }

    #[test]
    fn a_collection_with_templates_in_its_title_is_still_the_same_collection() {
        let takes = |typed: &str, given: &str| {
            FundGoal::start("", 100, 0)
                .unwrap()
                .for_donatello_goal(typed)
                .takes_donatello_goal(given)
        };
        let title = "На мікрофон: {collected} з {goal} ₴";
        for typed in [
            title,
            "на мікрофон: {collected}  з {goal} ₴",
            "На мікрофон: 150 з 1000 ₴",
            "На мікрофон: 1 500 з 10 000 ₴",
        ] {
            assert!(takes(typed, title), "{typed}");
            assert!(takes(title, typed), "{typed}");
        }
        // Typed without the part that changes.
        assert!(takes("На мікрофон", title));
        assert!(takes(
            "На мікрофон",
            "На мікрофон ({collected} із {goal} грн)"
        ));
        assert!(takes("На мікрофон", "На мікрофон {collected}"));
        assert!(takes("На мікрофон", "{percent} На мікрофон ({collected})"));
        assert!(takes("Новий мікрофон", "Новий {percent} мікрофон"));
        for (typed, given) in [
            ("На дрон", title),
            ("На мікрофон", "На мікрофон другий {collected}"),
            ("На мікрофон другий", "На мікрофон {collected} перший"),
            ("На мікрофон", "На мікрофон {collected} перший"),
            ("На дрон {collected} перший", "На дрон {collected} другий"),
            ("На мікрофон", ""),
            ("На мікрофон", "{collected}"),
            ("{collected}", "На мікрофон"),
            ("{collected}", "{goal}"),
            ("На {мікрофон", "На дрон"),
            ("На мікрофон", "На мікрофон 2"),
        ] {
            assert!(!takes(typed, given), "{typed} — {given}");
        }
        assert!(takes("Збір {", "збір {"));
        let long = format!("Збір {}", "на мікрофон ".repeat(12));
        assert!(takes(&long, &long));
    }

    #[test]
    fn donations_count_once_and_reach_the_goal() {
        let mut goal = FundGoal::start("", 1000, 0).unwrap();
        assert_eq!(goal.count_donation("dn-1", 400, 10), Counted::Added);
        // The same donation seen again by the callback is not counted twice.
        assert_eq!(goal.count_donation("dn-1", 400, 11), Counted::Ignored);
        assert_eq!(goal.count_donation("dn-0", 0, 11), Counted::Ignored);
        assert_eq!(goal.percent(), 40);
        assert_eq!(goal.count_donation("dn-2", 600, 12), Counted::Reached);
        assert!(goal.is_reached());
        assert_eq!((goal.reached_at, goal.percent()), (Some(12), 100));
        // After the goal nothing more is counted; the sets stay open.
        assert_eq!(goal.count_donation("dn-3", 50, 13), Counted::Ignored);
        assert_eq!(goal.raised, 1000);
        assert_eq!(goal.adjust(5, 14), Err(GoalError::Closed));
    }

    #[test]
    fn sums_by_hand_add_and_fix_mistakes_without_going_below_zero() {
        let mut goal = FundGoal::start("", 100, 0).unwrap();
        assert_eq!(goal.adjust(0, 1), Err(GoalError::Amount));
        assert_eq!(
            goal.adjust(i64::from(MAX_TARGET) + 1, 1),
            Err(GoalError::Amount)
        );
        assert_eq!(goal.adjust(30, 1), Ok(Counted::Added));
        assert_eq!(goal.adjust(-50, 2), Ok(Counted::Added));
        assert_eq!(goal.raised, 0);
        assert_eq!(goal.adjust(150, 3), Ok(Counted::Reached));
        assert_eq!(goal.percent(), 100);
    }

    #[test]
    fn no_goal_counts_nothing_and_old_ids_are_forgotten_in_order() {
        let mut off = FundGoal::default();
        assert_eq!(off.count_donation("dn-1", 10, 1), Counted::Ignored);
        assert_eq!(off.adjust(10, 1), Err(GoalError::Closed));
        assert!(!off.is_reached());

        let mut goal = FundGoal::start("", MAX_TARGET, 0).unwrap();
        for index in 0..=COUNTED_MEMORY {
            assert_eq!(
                goal.count_donation(&format!("dn-{index}"), 1, 1),
                Counted::Added
            );
        }
        assert_eq!(goal.counted.len(), COUNTED_MEMORY);
        assert_eq!(goal.counted.front().map(String::as_str), Some("dn-1"));
    }
}
