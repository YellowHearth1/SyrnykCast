//! What each person uses most from the chat's menus (requirement В-638): bot commands, rewards for
//! points, emoji and stickers rise to the top for that person, not the same for everybody.
//!
//! The order is frequency with recency, as in Firefox's address bar: every use adds one to a score
//! that halves every [`HALF_LIFE_MS`], so a favourite of long ago sinks slowly under what the person
//! uses now. The score is kept as `rank` = log₂(score) + time of the last use in half-lives:
//! between two rows the difference of ranks is the difference of log₂ of their scores today, so
//! the database orders by it without recomputing anything. Kept in the account, so the order is
//! the same on a phone and a computer; deleted with the person (`ON DELETE CASCADE`).

use crate::app::{App, AppError};
use rusqlite::OptionalExtension;
use syrnyk_bridge::now_ms;

/// The score halves in two weeks.
pub const HALF_LIFE_MS: f64 = 14.0 * 24.0 * 60.0 * 60.0 * 1000.0;
/// The most items shown as frequently used in one menu.
pub const SHOWN: i64 = 8;
/// Items kept per person and menu; the lowest ranks go first.
pub const KEPT: i64 = 100;
/// The longest name of an item, so a person cannot fill the database with one long string.
pub const MAX_ITEM_CHARS: usize = 120;

/// A menu of the chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Bot commands, by name without the prefix.
    Command,
    /// Rewards for channel points, by id.
    Reward,
    /// Emoji, by the key the emoji menu uses.
    Emote,
    /// Stickers: `c:name` of the channel, `p:pack:name` of a pack, `s:hash` of a saved one.
    Sticker,
}

impl Kind {
    /// Every menu, in the order of the answer of the API.
    pub const ALL: [Self; 4] = [Self::Command, Self::Reward, Self::Emote, Self::Sticker];

    /// The name stored and used by the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Reward => "reward",
            Self::Emote => "emote",
            Self::Sticker => "sticker",
        }
    }
}

/// The rank after a use at `now_ms`, from the rank before (none for the first use).
#[must_use]
pub fn ranked_use(before: Option<f64>, now_ms: i64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let now = now_ms as f64 / HALF_LIFE_MS;
    // The score today: 2^(rank − now); far below one for a use of long ago.
    let score = before.map_or(0.0, |rank| (rank - now).exp2()) + 1.0;
    score.log2() + now
}

/// Counts one use of `item` in the menu `kind` by `person`. Failures only leave the order as it
/// was, so they are logged and not passed on.
pub async fn record(app: &App, person: &str, kind: Kind, item: &str) {
    if let Err(error) = try_record(app, person, kind, item, now_ms()).await {
        tracing::warn!(%error, kind = kind.as_str(), "menu use was not counted");
    }
}

/// [`record`] at a given time, for tests.
///
/// # Errors
/// Fails when the database fails.
pub async fn try_record(
    app: &App,
    person: &str,
    kind: Kind,
    item: &str,
    at_ms: i64,
) -> Result<(), AppError> {
    if item.is_empty() || item.chars().count() > MAX_ITEM_CHARS {
        return Ok(());
    }
    let (person, item) = (person.to_owned(), item.to_owned());
    app.db
        .run(move |db| {
            let work = db.transaction()?;
            let before: Option<f64> = work
                .query_row(
                    "SELECT rank FROM menu_usage WHERE person_id = ?1 AND kind = ?2 AND item = ?3",
                    rusqlite::params![person, kind.as_str(), item],
                    |row| row.get(0),
                )
                .optional()?;
            work.execute(
                "INSERT INTO menu_usage (person_id, kind, item, rank, uses, last_used_ms)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5)
                 ON CONFLICT(person_id, kind, item) DO UPDATE SET rank = excluded.rank,
                 uses = uses + 1, last_used_ms = excluded.last_used_ms",
                rusqlite::params![person, kind.as_str(), item, ranked_use(before, at_ms), at_ms],
            )?;
            work.execute(
                "DELETE FROM menu_usage WHERE person_id = ?1 AND kind = ?2 AND item NOT IN
                 (SELECT item FROM menu_usage WHERE person_id = ?1 AND kind = ?2 ORDER BY rank DESC LIMIT ?3)",
                rusqlite::params![person, kind.as_str(), KEPT],
            )?;
            work.commit()
        })
        .await?;
    Ok(())
}

/// The items `person` uses most in the menu `kind`, most used first, at most [`SHOWN`].
///
/// # Errors
/// Fails when the database fails.
pub async fn frequent(app: &App, person: &str, kind: Kind) -> Result<Vec<String>, AppError> {
    let person = person.to_owned();
    Ok(app
        .db
        .run(move |db| {
            let mut query = db.prepare_cached(
                "SELECT item FROM menu_usage WHERE person_id = ?1 AND kind = ?2
                 ORDER BY rank DESC, item LIMIT ?3",
            )?;
            query
                .query_map(rusqlite::params![person, kind.as_str(), SHOWN], |row| {
                    row.get(0)
                })?
                .collect()
        })
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY_MS: i64 = 24 * 60 * 60 * 1000;

    /// The score today of a rank, as the database would compare it.
    fn score(rank: f64, now_ms: i64) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let now = now_ms as f64 / HALF_LIFE_MS;
        (rank - now).exp2()
    }

    #[test]
    fn uses_add_up_and_halve_in_two_weeks() {
        let start = 1_800_000_000_000;
        let once = ranked_use(None, start);
        assert!((score(once, start) - 1.0).abs() < 1e-9);
        let twice = ranked_use(Some(once), start);
        assert!((score(twice, start) - 2.0).abs() < 1e-9);
        assert!((score(twice, start + 14 * DAY_MS) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn an_old_favourite_sinks_under_what_is_used_now() {
        let start = 1_800_000_000_000;
        // Twenty uses two months ago against three this week.
        let mut old = None;
        for _ in 0..20 {
            old = Some(ranked_use(old, start));
        }
        let now = start + 60 * DAY_MS;
        let mut new = None;
        for day in 0..3 {
            new = Some(ranked_use(new, now - day * DAY_MS));
        }
        let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
        assert!(new > old, "recent use should rank higher");
        // A month earlier the old favourite was still on top.
        assert!(score(old, start + 30 * DAY_MS) > 3.0);
    }

    #[test]
    fn far_dates_keep_their_precision() {
        // A hundred years of half-lives stays far from the limits of f64.
        let far = 1_800_000_000_000 + 36_500 * DAY_MS;
        let rank = ranked_use(Some(ranked_use(None, far)), far);
        assert!((score(rank, far) - 2.0).abs() < 1e-6);
    }
}
