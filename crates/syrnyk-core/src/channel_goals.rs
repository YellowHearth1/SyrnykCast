//! Channel goals, as on Twitch (requirement В-571): «100 followers», «20 subscribers», with a
//! title, a progress bar and «N left». Viewers who come from Twitch see a familiar thing.
//!
//! A goal counts what the site already knows: active followers, or active paid subscribers
//! (a free trial is not counted, so a goal cannot be reached with trials alone). Money goals are
//! the fundraising goal of [`crate::fund_goal`], kept apart because reaching it opens the
//! streamer's sets. The streamer runs at most one goal of each kind. The rules are here; the
//! server stores the goals, counts and shows them.

use serde::{Deserialize, Serialize};

/// Longest title of a goal.
pub const MAX_TITLE_CHARS: usize = 60;
/// Highest target; past this it is surely a typo with extra zeros.
pub const MAX_TARGET: u32 = 1_000_000;

/// What a goal counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    /// People who follow the channel now.
    Followers,
    /// People with a paid subscription now.
    Subscribers,
}

impl GoalKind {
    /// Every kind, in the order the page shows them.
    pub const ALL: [Self; 2] = [Self::Followers, Self::Subscribers];

    /// The name the API and the journal use.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Followers => "followers",
            Self::Subscribers => "subscribers",
        }
    }
}

/// One goal as the streamer sets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelGoal {
    /// What it counts.
    pub kind: GoalKind,
    /// The streamer's own words; may be empty, and the page then names the kind.
    #[serde(default)]
    pub title: String,
    /// How many to reach.
    pub target: u32,
}

/// A mistake in the goals the streamer sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GoalsError {
    /// Zero or a typo.
    #[error("Ціль — від 1 до {MAX_TARGET}.")]
    Target,
    /// Too long a title.
    #[error("Назва цілі — до {MAX_TITLE_CHARS} знаків.")]
    Title,
    /// Two goals of one kind.
    #[error("Можна мати одну ціль кожного виду.")]
    Twice,
}

/// Checks the goals the streamer sent and returns them cleaned: titles trimmed, in the order of
/// [`GoalKind::ALL`].
///
/// # Errors
/// Names the first mistake.
pub fn validate(goals: Vec<ChannelGoal>) -> Result<Vec<ChannelGoal>, GoalsError> {
    let mut clean: Vec<ChannelGoal> = Vec::with_capacity(goals.len());
    for goal in goals {
        if goal.target == 0 || goal.target > MAX_TARGET {
            return Err(GoalsError::Target);
        }
        let title = goal.title.trim().to_owned();
        if title.chars().count() > MAX_TITLE_CHARS {
            return Err(GoalsError::Title);
        }
        if clean.iter().any(|other| other.kind == goal.kind) {
            return Err(GoalsError::Twice);
        }
        clean.push(ChannelGoal { title, ..goal });
    }
    clean.sort_by_key(|goal| GoalKind::ALL.iter().position(|kind| *kind == goal.kind));
    Ok(clean)
}

/// How far a goal is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    /// Counted now.
    pub current: u64,
    /// Still to go; zero once reached.
    pub left: u64,
    /// 0–100, rounded down so 100 means reached.
    pub percent: u8,
    /// The target is met.
    pub reached: bool,
}

/// Progress of `goal` when `current` are counted.
#[must_use]
pub fn progress(goal: &ChannelGoal, current: u64) -> Progress {
    let target = u64::from(goal.target.max(1));
    let shown = current.min(target);
    let percent = u8::try_from(shown * 100 / target).unwrap_or(100);
    Progress {
        current,
        left: target.saturating_sub(current),
        percent,
        reached: current >= target,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal(kind: GoalKind, title: &str, target: u32) -> ChannelGoal {
        ChannelGoal {
            kind,
            title: title.into(),
            target,
        }
    }

    #[test]
    fn goals_are_trimmed_and_ordered() {
        let goals = validate(vec![
            goal(GoalKind::Subscribers, "  20 передплатників ", 20),
            goal(GoalKind::Followers, "", 100),
        ])
        .unwrap();
        assert_eq!(goals[0].kind, GoalKind::Followers);
        assert_eq!(goals[1].title, "20 передплатників");
    }

    #[test]
    fn mistakes_are_named() {
        assert_eq!(
            validate(vec![goal(GoalKind::Followers, "", 0)]),
            Err(GoalsError::Target)
        );
        assert_eq!(
            validate(vec![goal(GoalKind::Followers, "", MAX_TARGET + 1)]),
            Err(GoalsError::Target)
        );
        assert_eq!(
            validate(vec![goal(GoalKind::Followers, &"я".repeat(61), 5)]),
            Err(GoalsError::Title)
        );
        assert_eq!(
            validate(vec![
                goal(GoalKind::Followers, "", 5),
                goal(GoalKind::Followers, "", 6)
            ]),
            Err(GoalsError::Twice)
        );
        assert_eq!(validate(Vec::new()), Ok(Vec::new()));
    }

    #[test]
    fn progress_counts_what_is_left() {
        let target = goal(GoalKind::Followers, "", 100);
        assert_eq!(
            progress(&target, 37),
            Progress {
                current: 37,
                left: 63,
                percent: 37,
                reached: false
            }
        );
        let over = progress(&target, 140);
        assert_eq!((over.left, over.percent, over.reached), (0, 100, true));
        // 99.9 % is not reached, so the bar does not say 100.
        assert_eq!(
            progress(&goal(GoalKind::Followers, "", 1000), 999).percent,
            99
        );
    }
}
