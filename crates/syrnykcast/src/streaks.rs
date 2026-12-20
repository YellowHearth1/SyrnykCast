//! Watch streaks (requirements В-501, В-502): channel points for watching
//! broadcasts one after another, larger ones on milestones, a congratulation on the viewer's own
//! page and the streak in the points menu. The rules live in `syrnyk_core::streaks`.
//!
//! Once a minute during a live broadcast every signed-in viewer with the site open gets a minute
//! of watching. A viewer who reached the streamer's minutes on a broadcast that already lasts long
//! enough is credited once: the streak grows when their last credited broadcast is the one that
//! counted just before, otherwise it starts over. Everything is in the database, so a site that
//! runs only during broadcasts loses nothing between them, and a restart in the middle of a
//! broadcast keeps the minutes: the broadcast after a short break is the same broadcast.

use crate::app::{App, AppError, ServerEvent};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::rewards::PointsSettings;
use syrnyk_core::streaks::{
    FIRST_PAID_STREAK, Outlook, Standing, StreakSettings, StreakSettingsError, next_count,
    normalize, standing,
};
use thiserror::Error;

/// Settings key of [`StreakSettings`].
const KEY: &str = "watch_streaks";
/// Watching is counted in whole minutes.
const TICK: Duration = Duration::from_secs(60);
const MINUTE_MS: i64 = 60_000;

/// Streak settings could not be saved.
#[derive(Debug, Error)]
pub enum StreakError {
    /// The settings are invalid.
    #[error(transparent)]
    Settings(#[from] StreakSettingsError),
    /// Server failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

/// A viewer's streak grew; only their own pages are told (`http::chat`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StreakNotice {
    /// Who.
    pub person_id: String,
    /// Broadcasts in a row now.
    pub streak: i64,
    /// Points for continuing the streak.
    pub points: i64,
    /// Extra points of a milestone, or 0.
    pub milestone: i64,
    /// Both together, written out: «950 балів».
    pub total_text: String,
}

/// The streamer's settings.
///
/// # Errors
/// Fails on database errors or invalid stored JSON.
pub async fn settings(app: &App) -> Result<StreakSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Checks and stores the streamer's settings; open points menus reload.
///
/// # Errors
/// Fails on invalid settings or database errors.
pub async fn save_settings(
    app: &App,
    settings: StreakSettings,
) -> Result<StreakSettings, StreakError> {
    let settings = normalize(settings)?;
    app.save_setting(KEY, &settings).await?;
    app.publish(ServerEvent::RewardsChanged);
    Ok(settings)
}

/// The broadcast on now as `(group, start of its first part)`, when a stream record is open.
/// A part not yet given a group joins the previous broadcast if it started within the streamer's
/// break. The choice is written down at once, so a later change of the break keeps history.
fn current_group(
    db: &Connection,
    settings: &StreakSettings,
) -> rusqlite::Result<Option<(String, i64)>> {
    let open: Option<(String, i64, Option<String>)> = db
        .query_row(
            "SELECT id, started_at, streak_group FROM streams WHERE ended_at IS NULL \
             ORDER BY started_at DESC, id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((id, started_at, group)) = open else {
        return Ok(None);
    };
    let group = if let Some(group) = group {
        group
    } else {
        let previous: Option<(String, Option<i64>)> = db
            .query_row(
                "SELECT COALESCE(streak_group, id), ended_at FROM streams \
                 WHERE id != ?1 AND started_at <= ?2 ORDER BY started_at DESC, id DESC LIMIT 1",
                params![id, started_at],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let group = match previous {
            Some((group, ended)) if settings.joins_previous(ended, started_at) => group,
            _ => id.clone(),
        };
        db.execute(
            "UPDATE streams SET streak_group = ?2 WHERE id = ?1",
            params![id, group],
        )?;
        group
    };
    let start: i64 = db.query_row(
        "SELECT MIN(started_at) FROM streams WHERE COALESCE(streak_group, id) = ?1",
        [&group],
        |row| row.get(0),
    )?;
    Ok(Some((group, start)))
}

/// The latest broadcast other than `current` that lasted long enough to count.
fn previous_counted(
    db: &Connection,
    current: Option<&str>,
    min_ms: i64,
    now: i64,
) -> rusqlite::Result<Option<String>> {
    db.query_row(
        "SELECT grp FROM (SELECT COALESCE(streak_group, id) AS grp, MIN(started_at) AS first, \
         MAX(COALESCE(ended_at, ?2)) AS last FROM streams GROUP BY grp) \
         WHERE grp IS NOT ?1 AND last - first >= ?3 ORDER BY first DESC LIMIT 1",
        params![current, now, min_ms],
        |row| row.get(0),
    )
    .optional()
}

/// A person's stored streak: `(broadcasts in a row, best, last credited broadcast)`.
type Stored = (i64, i64, String);

fn stored_streak(db: &Connection, person_id: &str) -> rusqlite::Result<Option<Stored>> {
    db.query_row(
        "SELECT streak, best, last_group FROM watch_streaks WHERE person_id = ?1",
        [person_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )
    .optional()
}

/// Credits one viewer for the broadcast `group` and gives the points. Runs inside the minute's
/// transaction, so the streak and the points change together.
fn credit(
    db: &Transaction<'_>,
    settings: &StreakSettings,
    person_id: &str,
    group: &str,
    previous: Option<&str>,
    now: i64,
) -> rusqlite::Result<(i64, syrnyk_core::streaks::StreakReward)> {
    let stored = stored_streak(db, person_id)?;
    let continues = stored
        .as_ref()
        .is_some_and(|(_, _, last)| Some(last.as_str()) == previous);
    let streak = next_count(stored.as_ref().map_or(0, |(count, _, _)| *count), continues);
    let best = stored.as_ref().map_or(0, |(_, best, _)| *best).max(streak);
    let reward = settings.reward(streak);
    db.execute(
        "INSERT INTO watch_streaks (person_id, streak, best, last_group, points_total, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(person_id) DO UPDATE SET streak = ?2, best = ?3, \
         last_group = ?4, points_total = points_total + ?5, updated_at = ?6",
        params![person_id, streak, best, group, reward.total(), now],
    )?;
    if reward.total() > 0 {
        db.execute(
            "UPDATE people SET points = points + ?2 WHERE id = ?1",
            params![person_id, reward.total()],
        )?;
    }
    Ok((streak, reward))
}

/// Counts one minute of watching for `people` on the broadcast on now and credits everyone who
/// reached the streamer's minutes. `now` is passed in so tests can play whole broadcasts.
///
/// # Errors
/// Fails on database errors.
pub async fn record_minute(
    app: &App,
    people: Vec<String>,
    now: i64,
) -> Result<Vec<StreakNotice>, AppError> {
    let settings = settings(app).await?;
    let points = crate::rewards::points_settings_plain(app).await?;
    let counting = settings.enabled && points.enabled;
    let rules = settings.clone();
    let credited = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            // Broadcasts are grouped even while streaks are off, so turning them on later
            // finds the history right.
            let Some((group, start)) = current_group(&transaction, &rules)? else {
                transaction.commit()?;
                return Ok(Vec::new());
            };
            if !counting {
                transaction.commit()?;
                return Ok(Vec::new());
            }
            transaction.execute("DELETE FROM streak_watch WHERE group_id != ?1", [&group])?;
            {
                // People deleted while their page stayed open are skipped by the join.
                let mut add = transaction.prepare(
                    "INSERT INTO streak_watch (group_id, person_id, minutes) \
                     SELECT ?1, id, 1 FROM people WHERE id = ?2 \
                     ON CONFLICT(group_id, person_id) DO UPDATE SET minutes = minutes + 1",
                )?;
                for person in &people {
                    add.execute(params![group, person])?;
                }
            }
            let min_ms = rules.min_stream_minutes * MINUTE_MS;
            let mut credited = Vec::new();
            if now - start >= min_ms {
                let previous = previous_counted(&transaction, Some(&group), min_ms, now)?;
                let due: Vec<String> = {
                    let mut statement = transaction.prepare(
                        "SELECT w.person_id FROM streak_watch w \
                         LEFT JOIN watch_streaks s ON s.person_id = w.person_id \
                         WHERE w.group_id = ?1 AND w.minutes >= ?2 \
                         AND (s.last_group IS NULL OR s.last_group != ?1) ORDER BY w.person_id",
                    )?;
                    statement
                        .query_map(params![group, rules.watch_minutes], |row| row.get(0))?
                        .collect::<rusqlite::Result<_>>()?
                };
                for person in due {
                    let (streak, reward) = credit(
                        &transaction,
                        &rules,
                        &person,
                        &group,
                        previous.as_deref(),
                        now,
                    )?;
                    credited.push((person, streak, reward));
                }
            }
            transaction.commit()?;
            Ok(credited)
        })
        .await?;
    let notices: Vec<StreakNotice> = credited
        .into_iter()
        .filter(|(_, streak, _)| *streak >= FIRST_PAID_STREAK)
        .map(|(person_id, streak, reward)| StreakNotice {
            person_id,
            streak,
            points: reward.base,
            milestone: reward.milestone,
            total_text: points.amount(reward.total()),
        })
        .collect();
    for notice in &notices {
        app.publish(ServerEvent::WatchStreak {
            notice: notice.clone(),
        });
    }
    Ok(notices)
}

/// What the points menu shows about the streak.
#[derive(Debug, Clone, Serialize)]
pub struct StreakStatus {
    /// Streaks are on (and points too).
    pub enabled: bool,
    /// A broadcast is on now.
    pub live: bool,
    /// Where the viewer's streak stands; `broken` for people who are not signed in.
    pub standing: Standing,
    /// Counts, rewards and milestones ahead.
    pub outlook: Outlook,
    /// Best streak ever.
    pub best: i64,
    /// Minutes watched of the broadcast on now.
    pub watched_minutes: i64,
    /// Minutes a broadcast needs.
    pub watch_minutes: i64,
    /// Shortest broadcast that counts, minutes.
    pub min_stream_minutes: i64,
    /// Every this many broadcasts is a milestone; 0 when off.
    pub milestone_every: i64,
    /// Rewards written out with the channel's names for points.
    pub next_text: String,
    /// The first reward ahead written out.
    pub next_paid_text: String,
    /// The milestone bonus written out.
    pub milestone_text: String,
}

/// A viewer's streak for the points menu; `person_id` is `None` for people not signed in.
///
/// # Errors
/// Fails on database errors.
pub async fn status(
    app: &App,
    points: &PointsSettings,
    person_id: Option<String>,
) -> Result<StreakStatus, AppError> {
    let settings = settings(app).await?;
    let rules = settings.clone();
    let now = now_ms();
    let (current, previous, stored, watched) = app
        .db
        .run(move |db| {
            let current = current_group(db, &rules)?.map(|(group, _)| group);
            let previous = previous_counted(
                db,
                current.as_deref(),
                rules.min_stream_minutes * MINUTE_MS,
                now,
            )?;
            let Some(person_id) = person_id else {
                return Ok((current, previous, None, 0));
            };
            let stored = stored_streak(db, &person_id)?;
            let watched: i64 = match &current {
                Some(group) => db
                    .query_row(
                        "SELECT minutes FROM streak_watch WHERE group_id = ?1 AND person_id = ?2",
                        params![group, person_id],
                        |row| row.get(0),
                    )
                    .optional()?
                    .unwrap_or(0),
                None => 0,
            };
            Ok((current, previous, stored, watched))
        })
        .await?;
    let place = standing(
        stored.as_ref().map(|(_, _, last)| last.as_str()),
        current.as_deref(),
        previous.as_deref(),
    );
    let outlook = settings.outlook(stored.as_ref().map_or(0, |(count, _, _)| *count), place);
    Ok(StreakStatus {
        enabled: settings.enabled && points.enabled,
        live: current.is_some(),
        standing: place,
        best: stored.as_ref().map_or(0, |(_, best, _)| *best),
        watched_minutes: watched,
        watch_minutes: settings.watch_minutes,
        min_stream_minutes: settings.min_stream_minutes,
        milestone_every: settings.milestone_every,
        next_text: points.amount(outlook.next_reward.total()),
        next_paid_text: points.amount(outlook.next_paid_reward.total()),
        milestone_text: points.amount(settings.milestone_bonus),
        outlook,
    })
}

/// Counts a minute of watching every minute of a live broadcast, for the life of the server.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // The first tick fires at once; skipping it makes every counted minute a whole one.
        tick.tick().await;
        loop {
            tick.tick().await;
            if !crate::lifecycle::public_status(&app).live {
                continue;
            }
            let people: Vec<String> = app
                .watchers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .keys()
                .cloned()
                .collect();
            if let Err(error) = record_minute(&app, people, now_ms()).await {
                tracing::error!(%error, "could not count watch streaks");
            }
        }
    })
}
