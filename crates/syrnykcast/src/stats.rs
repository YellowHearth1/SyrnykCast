//! Channel statistics for the streamer and ratings for viewers (В-537, В-538).
//!
//! Everything is counted from what the site already keeps: the streams, the chat of every
//! platform, rewards, follows, subscriptions and gifts as chat notices. Nothing new is collected
//! about anybody. The streamer's statistics cover every platform; the public ratings list only the
//! site's own people, never the owner, and nobody who asked to stay out of them.

use crate::app::{App, AppError};
use rusqlite::{Connection, params};
use serde::Serialize;
use syrnyk_bridge::now_ms;

/// Places in each list.
pub const TOP: i64 = 10;
/// Streams listed one by one.
const RECENT_STREAMS: i64 = 10;
/// Settings key of whether viewers see the ratings.
const SHOWN_KEY: &str = "ratings_shown";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const WEEK_MS: i64 = 7 * DAY_MS;

/// Which stretch of time is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    /// The last 7 days.
    Week,
    /// The last 30 days.
    Month,
    /// Since the site started.
    All,
}

impl Period {
    /// Reads `week`, `month` or `all`; anything else means the last 30 days.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        match text {
            "week" => Self::Week,
            "all" => Self::All,
            _ => Self::Month,
        }
    }

    const fn since(self, now: i64) -> i64 {
        match self {
            Self::Week => now - WEEK_MS,
            Self::Month => now - 30 * DAY_MS,
            Self::All => 0,
        }
    }
}

/// One place in a list.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Entry {
    /// Name as people see it now.
    pub name: String,
    /// Where the name comes from: `syrnykcast`, `twitch`, `youtube`.
    pub platform: String,
    /// The site's person, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person_id: Option<String>,
    /// Messages, gifts, months, minutes or streams, depending on the list.
    pub value: i64,
}

/// One stream in the list.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StreamRow {
    /// Title.
    pub title: String,
    /// Game or category.
    pub game: String,
    /// Start, Unix milliseconds.
    pub started_at: i64,
    /// Length so far, minutes.
    pub minutes: i64,
    /// Most viewers at once.
    pub peak_viewers: i64,
}

/// How often and how long the streamer goes live.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Streams {
    /// Streams started in the period.
    pub count: i64,
    /// Minutes live in all.
    pub minutes: i64,
    /// Average length, minutes.
    pub average_minutes: i64,
    /// Longest stream, minutes.
    pub longest_minutes: i64,
    /// Streams a week on average.
    pub per_week: f64,
    /// Most viewers at once in the period.
    pub peak_viewers: i64,
    /// The latest streams.
    pub recent: Vec<StreamRow>,
}

/// A reward and how often it was taken.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct RewardUse {
    /// Title as it was last called.
    pub title: String,
    /// Times taken, without the ones given back.
    pub count: i64,
    /// Points spent on it.
    pub points: i64,
}

/// What the streamer's panel shows.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ChannelStats {
    /// The period counted.
    pub period: Period,
    /// Streams.
    pub streams: Streams,
    /// Chat messages from people, every platform, without notices and deleted ones.
    pub messages: i64,
    /// The same by platform, most first.
    pub messages_by_platform: Vec<(String, i64)>,
    /// Who wrote most, every platform.
    pub chatters: Vec<Entry>,
    /// Rewards taken most often.
    pub rewards: Vec<RewardUse>,
    /// Who gave most subscriptions, every platform.
    pub gifters: Vec<Entry>,
    /// Who kept most clips on the site.
    pub clippers: Vec<Entry>,
    /// New followers: on the site and as notices from the platforms.
    pub new_followers: i64,
    /// Subscription notices from every platform.
    pub new_subscriptions: i64,
}

/// What viewers see.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Ratings {
    /// The streamer shows ratings.
    pub enabled: bool,
    /// The period counted.
    pub period: Period,
    /// Who wrote most.
    pub chatters: Vec<Entry>,
    /// Who gave most subscriptions.
    pub gifters: Vec<Entry>,
    /// Longest running subscriptions, months.
    pub subscribers: Vec<Entry>,
    /// Most hours watching, all time, minutes.
    pub watchers: Vec<Entry>,
    /// Longest watch streaks, streams in a row.
    pub streaks: Vec<Entry>,
    /// Who kept most clips on the site.
    pub clippers: Vec<Entry>,
}

/// Messages of people: no channel notices, no deleted or held lines, no bot, not the streamer.
/// Counts left by messages the chat no longer keeps (`chat_keeping`), joined to the live ones.
/// A count covers a whole day, so a week reaches back to the start of its first day.
const TALLIED_BY_PLATFORM: &str = "SELECT platform, SUM(n) FROM chat_tallies
    WHERE kind = 'people' AND day >= ?1 / 86400000 GROUP BY platform";
const TALLIED_AUTHORS: &str = "SELECT platform, author_id, person_id, author_name, n, last_at
    FROM chat_tallies WHERE kind = 'people' AND day >= ?1 / 86400000";
const TALLIED_PEOPLE: &str = "SELECT person_id, SUM(n) FROM chat_tallies
    WHERE kind = 'people' AND day >= ?1 / 86400000 AND person_id IS NOT NULL GROUP BY person_id";

/// Counts for a period group by `+platform` or `+person_id`: the plus keeps SQLite from walking an
/// index of all messages for the sake of the grouping, when the period is a small part of them.
const PEOPLE_MESSAGES: &str =
    "notice IS NULL AND deleted_at IS NULL AND hidden = 0 AND is_owner = 0
    AND author_badges NOT LIKE '%\"bot\"%'";

/// One gift counts one on the site; a platform notice counts what it says (a community gift its
/// total, each of its parts nothing, `syrnyk_bridge::twitch`).
const GIFTS: &str = "SUM(CASE WHEN platform = 'syrnykcast' THEN 1
    ELSE CAST(COALESCE(json_extract(notice, '$.count'), 0) AS INTEGER) END)";

fn entries(db: &Connection, sql: &str, since: i64) -> rusqlite::Result<Vec<Entry>> {
    let mut statement = db.prepare(sql)?;
    statement
        .query_map(params![since, TOP], |row| {
            Ok(Entry {
                name: row.get(0)?,
                platform: row.get(1)?,
                person_id: row.get(2)?,
                value: row.get(3)?,
            })
        })?
        .collect()
}

/// Who gave most subscriptions since `since`, every platform; anonymous gifts are left out.
fn channel_gifters(db: &Connection, since: i64) -> rusqlite::Result<Vec<Entry>> {
    entries(
        db,
        &format!(
            "SELECT COALESCE((SELECT display_name FROM people WHERE id = m.person_id), m.author_name),
               m.platform, m.person_id, {GIFTS} AS n, MAX(m.sent_at)
             FROM messages m WHERE m.notice IS NOT NULL AND json_extract(m.notice, '$.kind') = 'gift'
               AND m.deleted_at IS NULL AND m.author_id != '' AND m.sent_at >= ?1
             GROUP BY m.platform, m.author_id HAVING n > 0 ORDER BY n DESC LIMIT ?2"
        ),
        since,
    )
}

fn streams(db: &Connection, since: i64, now: i64) -> rusqlite::Result<Streams> {
    let mut statement = db.prepare(
        "SELECT title, game, started_at, COALESCE(ended_at, ?2), peak_viewers FROM streams
         WHERE started_at >= ?1 ORDER BY started_at DESC",
    )?;
    let rows: Vec<StreamRow> = statement
        .query_map(params![since, now], |row| {
            let started_at: i64 = row.get(2)?;
            let ended_at: i64 = row.get(3)?;
            Ok(StreamRow {
                title: row.get(0)?,
                game: row.get(1)?,
                started_at,
                minutes: (ended_at - started_at).max(0) / 60_000,
                peak_viewers: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let minutes: i64 = rows.iter().map(|row| row.minutes).sum();
    // Weeks counted: the period itself, or since the first stream for «all time».
    let first = rows.last().map_or(now, |row| row.started_at);
    let span = now - if since == 0 { first } else { since };
    #[allow(clippy::cast_precision_loss)]
    let per_week = if count == 0 {
        0.0
    } else {
        (count as f64 / (span.max(WEEK_MS) as f64 / WEEK_MS as f64) * 10.0).round() / 10.0
    };
    Ok(Streams {
        count,
        minutes,
        average_minutes: if count == 0 { 0 } else { minutes / count },
        longest_minutes: rows.iter().map(|row| row.minutes).max().unwrap_or(0),
        per_week,
        peak_viewers: rows.iter().map(|row| row.peak_viewers).max().unwrap_or(0),
        recent: rows
            .into_iter()
            .take(usize::try_from(RECENT_STREAMS).unwrap_or(0))
            .collect(),
    })
}

/// The streamer's statistics for a period.
///
/// # Errors
/// Fails when the database fails.
pub async fn channel(app: &App, period: Period) -> Result<ChannelStats, AppError> {
    let now = now_ms();
    let since = period.since(now);
    Ok(app
        .db
        .read(move |db| {
            let streams = streams(db, since, now)?;
            let mut statement = db.prepare(&format!(
                "SELECT platform, SUM(n) AS n FROM (
                   SELECT platform, COUNT(*) AS n FROM messages WHERE {PEOPLE_MESSAGES} AND sent_at >= ?1
                   GROUP BY +platform
                   UNION ALL {TALLIED_BY_PLATFORM}
                 ) GROUP BY platform ORDER BY n DESC"
            ))?;
            let messages_by_platform: Vec<(String, i64)> = statement
                .query_map([since], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            // The name from the latest message: SQLite takes bare columns from the MAX() row.
            let chatters = entries(
                db,
                &format!(
                    "SELECT COALESCE((SELECT display_name FROM people WHERE id = c.person_id), c.author_name),
                       c.platform, c.person_id, SUM(c.n) AS n, MAX(c.last_at)
                     FROM (
                       SELECT platform, author_id, person_id, author_name, COUNT(*) AS n, MAX(sent_at) AS last_at
                       FROM messages WHERE {PEOPLE_MESSAGES} AND sent_at >= ?1
                       GROUP BY +platform, +author_id
                       UNION ALL {TALLIED_AUTHORS}
                     ) c
                     GROUP BY c.platform, c.author_id ORDER BY n DESC, MAX(c.last_at) DESC LIMIT ?2"
                ),
                since,
            )?;
            let gifters = channel_gifters(db, since)?;
            let clippers = entries(
                db,
                "SELECT p.display_name, 'syrnykcast', p.id, COUNT(*) AS n FROM kept_clips k
                 JOIN people p ON p.id = k.person_id WHERE k.created_at >= ?1
                 GROUP BY p.id ORDER BY n DESC, p.display_name LIMIT ?2",
                since,
            )?;
            let mut statement = db.prepare(
                "SELECT reward_title, COUNT(*) AS n, SUM(cost), MAX(created_at) FROM redemptions
                 WHERE created_at >= ?1 AND status != 'canceled'
                 GROUP BY reward_id ORDER BY n DESC, MAX(created_at) DESC LIMIT ?2",
            )?;
            let rewards: Vec<RewardUse> = statement
                .query_map(params![since, TOP], |row| {
                    Ok(RewardUse {
                        title: row.get(0)?,
                        count: row.get(1)?,
                        points: row.get(2)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
            // Site follows are counted from their own table; their chat notices would count twice.
            let notices = |kind: &str, platforms: &str| -> rusqlite::Result<i64> {
                db.query_row(
                    &format!(
                        "SELECT COUNT(*) FROM messages WHERE notice IS NOT NULL AND deleted_at IS NULL
                           AND json_extract(notice, '$.kind') = ?1 AND sent_at >= ?2 AND {platforms}"
                    ),
                    params![kind, since],
                    |row| row.get(0),
                )
            };
            let site_follows: i64 = db.query_row(
                "SELECT COUNT(*) FROM follows WHERE first_at >= ?1",
                [since],
                |row| row.get(0),
            )?;
            let new_followers = site_follows + notices("follow", "platform != 'syrnykcast'")?;
            let new_subscriptions = notices("subscription", "1")?;
            Ok(ChannelStats {
                period,
                streams,
                messages: messages_by_platform.iter().map(|(_, n)| n).sum(),
                messages_by_platform,
                chatters,
                rewards,
                gifters,
                clippers,
                new_followers,
                new_subscriptions,
            })
        })
        .await?)
}

/// Site people who may appear in ratings: not the owner, not hidden by their own choice.
const RATED: &str =
    "NOT EXISTS (SELECT 1 FROM person_roles r WHERE r.person_id = p.id AND r.role_id = 'owner')
    AND p.hide_from_ratings = 0";

/// The ratings viewers see; empty lists while the streamer keeps them off.
///
/// # Errors
/// Fails when the database fails.
pub async fn ratings(app: &App, period: Period) -> Result<Ratings, AppError> {
    // Counting a month of chat reads every message of the month: on a large site that is a large
    // part of a second, and the list is open to everyone. One count serves everybody for a
    // minute; people asking meanwhile wait for it instead of counting again.
    let mut cache = app.ratings_cache.lock().await;
    let now = now_ms();
    if let Some((counted, ratings)) = cache.get(&period)
        && now.saturating_sub(*counted) < RATINGS_FRESH_MS
        && now >= *counted
    {
        return Ok(ratings.clone());
    }
    let ratings = count_ratings(app, period).await?;
    cache.insert(period, (now, ratings.clone()));
    Ok(ratings)
}

/// How long one count of the ratings is shown.
const RATINGS_FRESH_MS: i64 = 60_000;

/// Forgets the counted ratings, so that a change shows at once.
async fn forget_ratings(app: &App) {
    app.ratings_cache.lock().await.clear();
}

async fn count_ratings(app: &App, period: Period) -> Result<Ratings, AppError> {
    let enabled = shown(app).await?;
    if !enabled {
        return Ok(Ratings {
            enabled,
            period,
            chatters: Vec::new(),
            gifters: Vec::new(),
            subscribers: Vec::new(),
            watchers: Vec::new(),
            streaks: Vec::new(),
            clippers: Vec::new(),
        });
    }
    let now = now_ms();
    let since = period.since(now);
    // A free site has no subscriptions, even ones bought before it became free (В-588).
    let free_site = app.site().free_site;
    Ok(app
        .db
        .read(move |db| {
            let chatters = entries(
                db,
                &format!(
                    // Counting first and joining each person once is twice as fast as joining
                    // every message: 0.54 s instead of 1.19 s for a month of a million messages.
                    "SELECT p.display_name, 'syrnykcast', p.id, c.n FROM
                       (SELECT person_id, SUM(n) AS n FROM (
                          SELECT person_id, COUNT(*) AS n FROM messages
                          WHERE {PEOPLE_MESSAGES} AND sent_at >= ?1 AND person_id IS NOT NULL
                          GROUP BY +person_id
                          UNION ALL {TALLIED_PEOPLE}
                        ) GROUP BY person_id) c
                     JOIN people p ON p.id = c.person_id
                     WHERE {RATED}
                     ORDER BY c.n DESC, p.display_name LIMIT ?2"
                ),
                since,
            )?;
            let gifters = entries(
                db,
                &format!(
                    "SELECT p.display_name, 'syrnykcast', p.id, {GIFTS} AS n FROM messages m
                     JOIN people p ON p.id = m.person_id
                     WHERE m.notice IS NOT NULL AND json_extract(m.notice, '$.kind') = 'gift'
                       AND m.deleted_at IS NULL AND m.sent_at >= ?1 AND {RATED}
                     GROUP BY p.id HAVING n > 0 ORDER BY n DESC, p.display_name LIMIT ?2"
                ),
                since,
            )?;
            // Months and hours are totals, not counted by period.
            let subscribers = if free_site {
                Vec::new()
            } else {
                entries(
                    db,
                    &format!(
                        "SELECT p.display_name, 'syrnykcast', p.id, s.months FROM subscriptions s
                         JOIN people p ON p.id = s.person_id
                         WHERE s.expires_at > ?1 AND s.months > 0 AND {RATED}
                         ORDER BY s.months DESC, p.display_name LIMIT ?2"
                    ),
                    now,
                )?
            };
            let watchers = entries(
                db,
                &format!(
                    "SELECT p.display_name, 'syrnykcast', p.id, p.watch_minutes FROM people p
                     WHERE p.watch_minutes > ?1 AND {RATED}
                     ORDER BY p.watch_minutes DESC, p.display_name LIMIT ?2"
                ),
                0,
            )?;
            let streaks = entries(
                db,
                &format!(
                    "SELECT p.display_name, 'syrnykcast', p.id, w.streak FROM watch_streaks w
                     JOIN people p ON p.id = w.person_id
                     WHERE w.streak > ?1 AND {RATED}
                     ORDER BY w.streak DESC, p.display_name LIMIT ?2"
                ),
                1,
            )?;
            let clippers = entries(
                db,
                &format!(
                    "SELECT p.display_name, 'syrnykcast', p.id, COUNT(*) AS n FROM kept_clips k
                     JOIN people p ON p.id = k.person_id WHERE k.created_at >= ?1 AND {RATED}
                     GROUP BY p.id ORDER BY n DESC, p.display_name LIMIT ?2"
                ),
                since,
            )?;
            Ok(Ratings {
                enabled,
                period,
                chatters,
                gifters,
                subscribers,
                watchers,
                streaks,
                clippers,
            })
        })
        .await?)
}

/// Whether viewers see the ratings; on until the streamer turns them off.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn shown(app: &App) -> Result<bool, AppError> {
    Ok(app.load_setting::<bool>(SHOWN_KEY).await?.unwrap_or(true))
}

/// Shows or hides the ratings for viewers.
///
/// # Errors
/// Fails when the settings cannot be written.
pub async fn show(app: &App, shown: bool) -> Result<(), AppError> {
    app.save_setting(SHOWN_KEY, &shown).await?;
    forget_ratings(app).await;
    Ok(())
}

/// A person's own choice to stay out of the ratings.
///
/// # Errors
/// Fails when the database fails.
pub async fn hide_person(app: &App, person_id: String, hidden: bool) -> Result<(), AppError> {
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE people SET hide_from_ratings = ?2 WHERE id = ?1",
                params![person_id, hidden],
            )
            .map(|_| ())
        })
        .await?;
    // Someone who asked to stay out leaves the lists now, not a minute later.
    forget_ratings(app).await;
    Ok(())
}

/// Whether the person asked to stay out of the ratings.
///
/// # Errors
/// Fails when the database fails.
pub async fn person_hidden(app: &App, person_id: String) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT hide_from_ratings FROM people WHERE id = ?1",
                [person_id],
                |row| row.get(0),
            )
        })
        .await?)
}

/// The streams of the period as CSV for the streamer's own site or a spreadsheet (В-57): one
/// line a stream, newest first, times in UTC. Only numbers about the channel, no viewer's name.
///
/// # Errors
/// Fails when the database fails.
pub async fn streams_csv(app: &App, period: Period) -> Result<String, AppError> {
    let now = now_ms();
    let since = period.since(now);
    let rows: Vec<[String; 7]> = app
        .db
        .read(move |db| {
            let mut statement = db.prepare(&format!(
                "SELECT datetime(s.started_at / 1000, 'unixepoch'),
                        COALESCE(datetime(s.ended_at / 1000, 'unixepoch'), ''),
                        (COALESCE(s.ended_at, ?2) - s.started_at) / 60000,
                        s.title, s.game, s.peak_viewers,
                        COALESCE(s.chat_messages, (SELECT COUNT(*) FROM messages WHERE {PEOPLE_MESSAGES}
                           AND sent_at >= s.started_at AND sent_at <= COALESCE(s.ended_at, ?2)))
                 FROM streams s WHERE s.started_at >= ?1 ORDER BY s.started_at DESC"
            ))?;
            let rows = statement
                .query_map(params![since, now], |row| {
                    Ok([
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?.to_string(),
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?.to_string(),
                        row.get::<_, i64>(6)?.to_string(),
                    ])
                })?
                .collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        })
        .await?;
    // The byte order mark lets spreadsheets read the Ukrainian titles as UTF-8.
    let mut csv = String::from(
        "\u{feff}started_utc,ended_utc,minutes,title,game,peak_viewers,chat_messages\r\n",
    );
    for row in rows {
        let line: Vec<String> = row.iter().map(|cell| csv_cell(cell)).collect();
        csv.push_str(&line.join(","));
        csv.push_str("\r\n");
    }
    Ok(csv)
}

/// One CSV cell (RFC 4180). A cell that a spreadsheet would read as a formula (`=`, `+`, `-`,
/// `@`, a tab or a carriage return first) gets an apostrophe before it, since a stream title is
/// the streamer's free text and the file is opened in spreadsheets.
fn csv_cell(text: &str) -> String {
    let guarded = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_cells_are_quoted_and_never_read_as_formulas() {
        assert_eq!(csv_cell("Тихий вечір"), "Тихий вечір");
        assert_eq!(csv_cell("Hitman, частина 2"), "\"Hitman, частина 2\"");
        assert_eq!(
            csv_cell("Він сказав \"привіт\""),
            "\"Він сказав \"\"привіт\"\"\""
        );
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(csv_cell("-5"), "'-5");
        assert_eq!(csv_cell("два\nрядки"), "\"два\nрядки\"");
    }

    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        for migration in crate::db::MIGRATIONS {
            db.execute_batch(migration).unwrap();
        }
        db
    }

    fn gift(db: &Connection, id: &str, platform: &str, author: &str, count: u32, recipient: &str) {
        let notice = serde_json::json!({"kind": "gift", "count": count, "amount": "", "level": "",
            "detail": "", "recipient": recipient});
        db.execute(
            "INSERT INTO messages (id, platform, author_id, author_name, text, sent_at, notice)
             VALUES (?1, ?2, ?3, ?3, '', 1000, ?4)",
            params![id, platform, author, notice.to_string()],
        )
        .unwrap();
    }

    #[test]
    fn gifts_count_once_whatever_the_platform_sends() {
        let db = database();
        // A site gift names its recipient and counts one.
        gift(&db, "s1", "syrnykcast", "olena", 0, "Тарас");
        gift(&db, "s2", "syrnykcast", "olena", 0, "Оксана");
        // Twitch: a community gift of five and its five parts, which count nothing again.
        gift(&db, "t0", "twitch", "taras", 5, "");
        for part in 1..=5 {
            gift(&db, &format!("t{part}"), "twitch", "taras", 0, "хтось");
        }
        // A single Twitch gift counts one; an anonymous one is left out.
        gift(&db, "t9", "twitch", "ivan", 1, "Олена");
        gift(&db, "a1", "twitch", "", 3, "");
        let top = channel_gifters(&db, 0).unwrap();
        let counted: Vec<(&str, i64)> = top
            .iter()
            .map(|entry| (entry.name.as_str(), entry.value))
            .collect();
        assert_eq!(counted, vec![("taras", 5), ("olena", 2), ("ivan", 1)]);
    }

    #[test]
    fn periods_read_as_expected() {
        assert_eq!(Period::parse("week"), Period::Week);
        assert_eq!(Period::parse("all"), Period::All);
        assert_eq!(Period::parse("що завгодно"), Period::Month);
        assert_eq!(Period::All.since(5), 0);
        assert_eq!(Period::Week.since(WEEK_MS * 2), WEEK_MS);
    }
}
