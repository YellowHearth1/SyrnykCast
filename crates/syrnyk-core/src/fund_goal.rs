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
        self.donatello_goal.is_empty()
            || name
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
                == self.donatello_goal.to_lowercase()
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
