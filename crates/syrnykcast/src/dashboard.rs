//! Numbers for the home page of the creator's panel («Панель автора»): who came, what was
//! written, how the streams went and what waits for a decision. Everything is counted from the
//! server's own database; nothing is sent anywhere.

use crate::app::{App, AppError};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::collections::BTreeMap;
use syrnyk_bridge::now_ms;

const DAY_MS: i64 = 86_400_000;
/// The «this week» window.
const WEEK_MS: i64 = 7 * DAY_MS;
/// The «this month» window.
const MONTH_MS: i64 = 30 * DAY_MS;
/// Channel events listed on the home page.
const RECENT_EVENTS: u32 = 12;

/// The last stream, or the current one.
#[derive(Debug, Clone, Serialize)]
pub struct StreamSummary {
    /// Title.
    pub title: String,
    /// Game or category.
    pub game: String,
    /// Start.
    pub started_at: i64,
    /// End; none while live.
    pub ended_at: Option<i64>,
    /// Most viewers at once.
    pub peak_viewers: i64,
}

/// A follow, subscription, raid or similar event from any platform.
#[derive(Debug, Clone, Serialize)]
pub struct RecentEvent {
    /// Platform.
    pub platform: String,
    /// Who.
    pub author: String,
    /// When.
    pub at: i64,
    /// The event as the chat stores it: kind, count, amount, level.
    pub notice: serde_json::Value,
    /// The message that came with it.
    pub text: String,
}

/// Everything the home page shows.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    /// People who have signed in at least once.
    pub people_total: i64,
    /// Of them, new this week.
    pub people_new_week: i64,
    /// Visible chat messages this week, by platform.
    pub messages_week: BTreeMap<String, i64>,
    /// Streams in the last 30 days.
    pub streams_month: i64,
    /// Hours on air in the last 30 days.
    pub hours_month: f64,
    /// Most viewers at once in the last 30 days.
    pub peak_viewers_month: i64,
    /// The last stream.
    pub last_stream: Option<StreamSummary>,
    /// Channel events this week, by kind.
    pub events_week: BTreeMap<String, i64>,
    /// Newest channel events.
    pub recent_events: Vec<RecentEvent>,
    /// Messages the filters removed that wait for a decision.
    pub filter_open: i64,
    /// Accounts that signed in from a banned person's browser, waiting for a decision (В-703).
    pub ban_evasion_open: i64,
    /// Rewards waiting to be fulfilled.
    pub redemptions_waiting: i64,
    /// Achievements earned or given this week.
    pub achievements_week: i64,
}

/// Counts everything for the home page.
///
/// # Errors
/// Fails when the database fails.
pub async fn summary(app: &App) -> Result<Summary, AppError> {
    let now = now_ms();
    let week = now - WEEK_MS;
    let month = now - MONTH_MS;
    Ok(app
        .db
        .read(move |db| {
            let count = |sql: &str, since: i64| -> rusqlite::Result<i64> {
                db.query_row(sql, [since], |row| row.get(0))
            };
            let grouped = |sql: &str, since: i64| -> rusqlite::Result<BTreeMap<String, i64>> {
                let mut statement = db.prepare(sql)?;
                let rows = statement.query_map([since], |row| Ok((row.get(0)?, row.get(1)?)))?;
                rows.collect()
            };
            let people_total = count("SELECT COUNT(*) FROM people WHERE created_at >= ?1", 0)?;
            let people_new_week = count("SELECT COUNT(*) FROM people WHERE created_at >= ?1", week)?;
            // `+platform`: the week goes by the time of the messages, not through all of them.
            let messages_week = grouped(
                "SELECT platform, SUM(n) FROM (
                   SELECT platform, COUNT(*) AS n FROM messages WHERE sent_at >= ?1 AND notice IS NULL AND hidden = 0 AND deleted_at IS NULL GROUP BY +platform
                   UNION ALL SELECT platform, SUM(n) FROM chat_tallies WHERE day >= ?1 / 86400000 GROUP BY platform
                 ) GROUP BY platform",
                week,
            )?;
            let events_week = grouped(
                "SELECT json_extract(notice, '$.kind'), COUNT(*) FROM messages WHERE sent_at >= ?1 AND notice IS NOT NULL AND hidden = 0
                 AND json_extract(notice, '$.kind') IS NOT NULL GROUP BY 1",
                week,
            )?;
            let (streams_month, seconds_month, peak_viewers_month): (i64, i64, i64) = db.query_row(
                "SELECT COUNT(*), COALESCE(SUM((COALESCE(ended_at, ?2) - started_at) / 1000), 0), COALESCE(MAX(peak_viewers), 0)
                 FROM streams WHERE started_at >= ?1",
                params![month, now],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let last_stream = db
                .query_row(
                    "SELECT title, game, started_at, ended_at, peak_viewers FROM streams ORDER BY started_at DESC LIMIT 1",
                    [],
                    |row| {
                        Ok(StreamSummary {
                            title: row.get(0)?,
                            game: row.get(1)?,
                            started_at: row.get(2)?,
                            ended_at: row.get(3)?,
                            peak_viewers: row.get(4)?,
                        })
                    },
                )
                .optional()?;
            let mut statement = db.prepare(
                "SELECT platform, author_name, sent_at, notice, text FROM messages
                 WHERE notice IS NOT NULL AND hidden = 0 AND deleted_at IS NULL AND json_extract(notice, '$.kind') <> 'announcement'
                 ORDER BY sent_at DESC LIMIT ?1",
            )?;
            let recent_events = statement
                .query_map([RECENT_EVENTS], |row| {
                    let notice: String = row.get(3)?;
                    Ok(RecentEvent {
                        platform: row.get(0)?,
                        author: row.get(1)?,
                        at: row.get(2)?,
                        notice: serde_json::from_str(&notice).unwrap_or_default(),
                        text: row.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let filter_open = count(
                "SELECT COUNT(*) FROM filter_catches WHERE decided_at IS NULL AND caught_at >= ?1",
                now - crate::filter_queue::KEEP_MS,
            )?;
            let ban_evasion_open = count(
                "SELECT COUNT(*) FROM ban_evasion_notices WHERE decision IS NULL AND created_at >= ?1",
                0,
            )?;
            let redemptions_waiting = count(
                "SELECT COUNT(*) FROM redemptions WHERE status = 'unfulfilled' AND created_at >= ?1",
                0,
            )?;
            let achievements_week = count(
                "SELECT COUNT(*) FROM person_achievements WHERE earned_at >= ?1",
                week,
            )?;
            #[allow(clippy::cast_precision_loss)]
            let hours_month = (seconds_month as f64 / 360.0).round() / 10.0;
            Ok(Summary {
                people_total,
                people_new_week,
                messages_week,
                streams_month,
                hours_month,
                peak_viewers_month,
                last_stream,
                events_week,
                recent_events,
                filter_open,
                ban_evasion_open,
                redemptions_waiting,
                achievements_week,
            })
        })
        .await?)
}
