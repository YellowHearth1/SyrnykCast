//! Watch streaks after Twitch (requirements В-501, В-502).
//!
//! A viewer who watches broadcasts one after another builds a streak and earns channel points for
//! each broadcast that continues it; every few broadcasts a milestone adds a larger reward. Missing
//! a broadcast that counts starts the streak over.
//!
//! The defaults are Twitch's, from its help for viewers (see `docs/RESEARCH.md`): +300 for the
//! second broadcast in a row, +50 more for each next one up to +450; a broadcast counts when it
//! lasts at least 10 minutes, and one that starts less than 30 minutes after the previous one ended
//! is the same broadcast. Twitch does not say how long a viewer must watch; ours is 5 minutes, the
//! time Twitch asks for when a streak is restored. The milestone is the owner's wish, Twitch has
//! none. Nothing here touches the database or the clock.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Largest reward of any kind; keeps a typo from flooding the economy, like the points settings.
pub const MAX_REWARD: i64 = 100_000;
/// Longest watching that may be asked for one broadcast: four hours.
pub const MAX_WATCH_MINUTES: i64 = 240;
/// Longest broadcast that may be required to count: ten hours.
pub const MAX_STREAM_MINUTES: i64 = 600;
/// Longest break that still joins two broadcasts into one: a day.
pub const MAX_GAP_MINUTES: i64 = 1440;
/// Largest milestone step: every hundredth broadcast.
pub const MAX_MILESTONE_EVERY: i64 = 100;
/// The first broadcast of a streak earns nothing; points start with the second, as on Twitch.
pub const FIRST_PAID_STREAK: i64 = 2;

/// What the streamer sets for watch streaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StreakSettings {
    /// Streaks are counted and rewarded.
    pub enabled: bool,
    /// Minutes a viewer must watch one broadcast for it to count in their streak.
    pub watch_minutes: i64,
    /// A broadcast shorter than this neither continues nor breaks streaks.
    pub min_stream_minutes: i64,
    /// A broadcast starting less than this many minutes after the previous one ended is the same
    /// broadcast: a restart of OBS does not make viewers watch «twice».
    pub gap_minutes: i64,
    /// Points for the second broadcast in a row.
    pub first_reward: i64,
    /// Points added for each next broadcast in a row.
    pub step: i64,
    /// Largest reward for one broadcast, before the milestone bonus.
    pub max_reward: i64,
    /// Every this many broadcasts in a row is a milestone; 0 turns milestones off.
    pub milestone_every: i64,
    /// Extra points on a milestone.
    pub milestone_bonus: i64,
}

impl Default for StreakSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            watch_minutes: 5,
            min_stream_minutes: 10,
            gap_minutes: 30,
            first_reward: 300,
            step: 50,
            max_reward: 450,
            milestone_every: 5,
            milestone_bonus: 500,
        }
    }
}

/// Settings that cannot be used. The messages are shown to the streamer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StreakSettingsError {
    /// A time is out of range.
    #[error(
        "Перегляд — від 1 до {MAX_WATCH_MINUTES} хв, найкоротший етер — від 1 до {MAX_STREAM_MINUTES} хв, перерва — від 0 до {MAX_GAP_MINUTES} хв."
    )]
    BadMinutes,
    /// A reward is negative or too large.
    #[error("Нагороди — від 0 до {MAX_REWARD} балів.")]
    BadAmount,
    /// The largest reward is smaller than the first one.
    #[error("Найбільша нагорода не може бути меншою за нагороду за другий етер поспіль.")]
    MaxBelowFirst,
    /// The milestone step is out of range.
    #[error("Віха — кожен 2…{MAX_MILESTONE_EVERY}-й етер поспіль, або 0, щоб вимкнути віхи.")]
    BadMilestone,
}

/// Checks the streamer's settings.
///
/// # Errors
/// Returns the first problem found.
pub fn normalize(settings: StreakSettings) -> Result<StreakSettings, StreakSettingsError> {
    if !(1..=MAX_WATCH_MINUTES).contains(&settings.watch_minutes)
        || !(1..=MAX_STREAM_MINUTES).contains(&settings.min_stream_minutes)
        || !(0..=MAX_GAP_MINUTES).contains(&settings.gap_minutes)
    {
        return Err(StreakSettingsError::BadMinutes);
    }
    let amounts = [
        settings.first_reward,
        settings.step,
        settings.max_reward,
        settings.milestone_bonus,
    ];
    if amounts
        .iter()
        .any(|amount| !(0..=MAX_REWARD).contains(amount))
    {
        return Err(StreakSettingsError::BadAmount);
    }
    if settings.max_reward < settings.first_reward {
        return Err(StreakSettingsError::MaxBelowFirst);
    }
    if settings.milestone_every != 0
        && !(FIRST_PAID_STREAK..=MAX_MILESTONE_EVERY).contains(&settings.milestone_every)
    {
        return Err(StreakSettingsError::BadMilestone);
    }
    Ok(settings)
}

/// Points for reaching `streak` broadcasts in a row, split so people see why it is larger.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct StreakReward {
    /// The reward for continuing the streak.
    pub base: i64,
    /// The extra reward of a milestone.
    pub milestone: i64,
}

impl StreakReward {
    /// Points in all.
    #[must_use]
    pub const fn total(self) -> i64 {
        self.base + self.milestone
    }
}

impl StreakSettings {
    /// Whether `streak` broadcasts in a row is a milestone.
    #[must_use]
    pub fn is_milestone(&self, streak: i64) -> bool {
        self.milestone_every > 0 && streak > 0 && streak % self.milestone_every == 0
    }

    /// The reward for reaching `streak` broadcasts in a row: nothing for the first one, then
    /// `first_reward`, growing by `step` up to `max_reward`, plus the milestone bonus.
    #[must_use]
    pub fn reward(&self, streak: i64) -> StreakReward {
        if streak < FIRST_PAID_STREAK {
            return StreakReward::default();
        }
        let steps = streak - FIRST_PAID_STREAK;
        let base = self
            .first_reward
            .saturating_add(self.step.saturating_mul(steps))
            .min(self.max_reward);
        let milestone = if self.is_milestone(streak) {
            self.milestone_bonus
        } else {
            0
        };
        StreakReward { base, milestone }
    }

    /// The next milestone after `streak`, if milestones are on.
    #[must_use]
    pub fn next_milestone(&self, streak: i64) -> Option<i64> {
        (self.milestone_every > 0)
            .then(|| (streak.max(0) / self.milestone_every + 1) * self.milestone_every)
    }

    /// Whether a broadcast starting at `start_ms` continues the one that ended at `previous_end_ms`
    /// (`None`: it never ended, which happens only after a crash) instead of being a new one.
    #[must_use]
    pub fn joins_previous(&self, previous_end_ms: Option<i64>, start_ms: i64) -> bool {
        previous_end_ms.is_none_or(|end| start_ms - end < self.gap_minutes * 60_000)
    }
}

/// What the points menu tells a viewer about their streak (В-502): how many broadcasts in a row
/// they have and when the next reward and the next milestone come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Outlook {
    /// Broadcasts in a row that still count; 0 when the streak was broken.
    pub count: i64,
    /// The streak the next counted broadcast makes.
    pub next_count: i64,
    /// What that broadcast brings.
    pub next_reward: StreakReward,
    /// The first broadcast ahead that brings points: the second in a row when a streak starts.
    pub next_paid_count: i64,
    /// What it brings.
    pub next_paid_reward: StreakReward,
    /// The next milestone, if milestones are on.
    pub next_milestone: Option<i64>,
}

impl StreakSettings {
    /// The outlook of a viewer with `stored` broadcasts in a row and the given standing.
    #[must_use]
    pub fn outlook(&self, stored: i64, standing: Standing) -> Outlook {
        let count = if standing == Standing::Broken {
            0
        } else {
            stored.max(0)
        };
        let next_count = count.saturating_add(1);
        let next_paid_count = next_count.max(FIRST_PAID_STREAK);
        Outlook {
            count,
            next_count,
            next_reward: self.reward(next_count),
            next_paid_count,
            next_paid_reward: self.reward(next_paid_count),
            next_milestone: self.next_milestone(count),
        }
    }
}

/// The streak count after a viewer is credited for a broadcast: one more when their last credited
/// broadcast is the one just before, otherwise a new streak of one.
#[must_use]
pub const fn next_count(stored: i64, continues: bool) -> i64 {
    if continues {
        stored.saturating_add(1)
    } else {
        1
    }
}

/// Where a viewer's streak stands against the broadcasts the server knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// The broadcast on now is already counted.
    Credited,
    /// The streak is alive: watching the broadcast on now (or the next one) continues it.
    Alive,
    /// A broadcast that counts was missed, or there is no streak yet.
    Broken,
}

/// Decides the standing from the viewer's last credited broadcast, the broadcast on now and the
/// latest broadcast that counted before it.
#[must_use]
pub fn standing(last: Option<&str>, current: Option<&str>, previous: Option<&str>) -> Standing {
    match last {
        Some(last) if Some(last) == current => Standing::Credited,
        Some(last) if Some(last) == previous => Standing::Alive,
        _ => Standing::Broken,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_twitch() {
        let settings = StreakSettings::default();
        assert_eq!(normalize(settings.clone()), Ok(settings.clone()));
        let base: Vec<i64> = (1..=7).map(|n| settings.reward(n).base).collect();
        assert_eq!(base, [0, 300, 350, 400, 450, 450, 450]);
        assert_eq!(settings.reward(5).milestone, 500);
        assert_eq!(settings.reward(5).total(), 950);
        assert_eq!(settings.reward(10).total(), 950);
        assert_eq!(settings.reward(6).milestone, 0);
    }

    #[test]
    fn milestones_come_every_few_broadcasts() {
        let settings = StreakSettings::default();
        assert_eq!(settings.next_milestone(0), Some(5));
        assert_eq!(settings.next_milestone(4), Some(5));
        assert_eq!(settings.next_milestone(5), Some(10));
        assert_eq!(settings.next_milestone(12), Some(15));
        let off = StreakSettings {
            milestone_every: 0,
            ..settings
        };
        assert_eq!(off.next_milestone(3), None);
        assert!(!off.is_milestone(5));
        assert_eq!(off.reward(5).milestone, 0);
        assert!(!StreakSettings::default().is_milestone(0));
    }

    #[test]
    fn rewards_never_pass_the_largest_one() {
        let settings = StreakSettings {
            first_reward: 100,
            step: MAX_REWARD,
            max_reward: 200,
            ..StreakSettings::default()
        };
        assert_eq!(settings.reward(2).base, 100);
        assert_eq!(settings.reward(i64::MAX).base, 200);
        let flat = StreakSettings {
            step: 0,
            ..StreakSettings::default()
        };
        assert_eq!(flat.reward(9).base, 300);
    }

    #[test]
    fn settings_are_checked() {
        let base = StreakSettings::default();
        for broken in [
            StreakSettings {
                watch_minutes: 0,
                ..base.clone()
            },
            StreakSettings {
                min_stream_minutes: MAX_STREAM_MINUTES + 1,
                ..base.clone()
            },
            StreakSettings {
                gap_minutes: -1,
                ..base.clone()
            },
        ] {
            assert_eq!(normalize(broken), Err(StreakSettingsError::BadMinutes));
        }
        assert_eq!(
            normalize(StreakSettings {
                milestone_bonus: MAX_REWARD + 1,
                ..base.clone()
            }),
            Err(StreakSettingsError::BadAmount)
        );
        assert_eq!(
            normalize(StreakSettings {
                max_reward: 299,
                ..base.clone()
            }),
            Err(StreakSettingsError::MaxBelowFirst)
        );
        for every in [1, -5, MAX_MILESTONE_EVERY + 1] {
            assert_eq!(
                normalize(StreakSettings {
                    milestone_every: every,
                    ..base.clone()
                }),
                Err(StreakSettingsError::BadMilestone),
                "{every}"
            );
        }
        assert!(
            normalize(StreakSettings {
                milestone_every: 0,
                gap_minutes: 0,
                ..base
            })
            .is_ok()
        );
    }

    #[test]
    fn a_quick_restart_is_the_same_broadcast() {
        let settings = StreakSettings::default();
        let minute = 60_000;
        assert!(settings.joins_previous(Some(0), 29 * minute));
        assert!(!settings.joins_previous(Some(0), 30 * minute));
        assert!(settings.joins_previous(None, 5 * 60 * minute));
        let never = StreakSettings {
            gap_minutes: 0,
            ..settings
        };
        assert!(!never.joins_previous(Some(0), 0));
    }

    #[test]
    fn streaks_continue_or_start_over() {
        assert_eq!(next_count(3, true), 4);
        assert_eq!(next_count(3, false), 1);
        assert_eq!(next_count(i64::MAX, true), i64::MAX);
        assert_eq!(
            standing(Some("b"), Some("b"), Some("a")),
            Standing::Credited
        );
        assert_eq!(standing(Some("a"), Some("b"), Some("a")), Standing::Alive);
        assert_eq!(standing(Some("a"), None, Some("a")), Standing::Alive);
        assert_eq!(standing(Some("z"), Some("b"), Some("a")), Standing::Broken);
        assert_eq!(standing(None, Some("b"), Some("a")), Standing::Broken);
        assert_eq!(standing(None, None, None), Standing::Broken);
    }

    #[test]
    fn the_menu_says_when_the_next_reward_comes() {
        let settings = StreakSettings::default();
        let alive = settings.outlook(3, Standing::Alive);
        assert_eq!((alive.count, alive.next_count), (3, 4));
        assert_eq!(alive.next_reward.total(), 400);
        assert_eq!(alive.next_milestone, Some(5));
        let broken = settings.outlook(7, Standing::Broken);
        assert_eq!((broken.count, broken.next_count), (0, 1));
        assert_eq!(broken.next_reward.total(), 0);
        assert_eq!(broken.next_paid_count, 2);
        assert_eq!(broken.next_paid_reward.total(), 300);
        let before_milestone = settings.outlook(4, Standing::Credited);
        assert_eq!(before_milestone.next_reward.total(), 950);
        assert_eq!(before_milestone.next_paid_count, 5);
    }
}
