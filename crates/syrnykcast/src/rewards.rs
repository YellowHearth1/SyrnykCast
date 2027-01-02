//! Channel points and rewards: the reward list, redemptions with their queue, refunds, and points
//! for watching and chatting. The rules themselves live in `syrnyk_core::rewards`; this module
//! stores them and tells connected clients (the chat, the studio, the RustTheater plugin).

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::people::Viewer;
use rusqlite::{OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::Platform;
use syrnyk_core::filter::WordAction;
use syrnyk_core::rewards::{
    DraftError, PointsError, PointsSettings, RedeemRefusal, RedeemRules, RedeemStats, RewardDraft,
    check_redeem, normalize, normalize_points, title_key,
};
use thiserror::Error;

/// Settings key of [`PointsSettings`].
const POINTS_KEY: &str = "points";
/// Longest list of redemptions returned at once.
const MAX_REDEMPTIONS_LISTED: u32 = 500;
/// How often the points loop wakes up to see whether an interval has passed.
const ACCRUAL_TICK: Duration = Duration::from_secs(30);

/// A reward as stored and shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reward {
    /// Identifier.
    pub id: String,
    /// Everything the streamer described.
    #[serde(flatten)]
    pub draft: RewardDraft,
    /// Order in the list.
    pub position: i64,
    /// Creation time, Unix milliseconds.
    pub created_at: i64,
    /// Last change, Unix milliseconds.
    pub updated_at: i64,
}

/// What happened to a redemption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedemptionStatus {
    /// Waiting in the queue.
    Unfulfilled,
    /// Done.
    Fulfilled,
    /// Refused; the points went back to the viewer.
    Canceled,
}

impl RedemptionStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Unfulfilled => "unfulfilled",
            Self::Fulfilled => "fulfilled",
            Self::Canceled => "canceled",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "fulfilled" => Self::Fulfilled,
            "canceled" => Self::Canceled,
            _ => Self::Unfulfilled,
        }
    }
}

/// One redemption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Redemption {
    /// Identifier.
    pub id: String,
    /// Reward it was made for.
    pub reward_id: String,
    /// Reward title at that moment.
    pub reward_title: String,
    /// Reward colour at that moment.
    pub color: String,
    /// Who redeemed it.
    pub person_id: String,
    /// Their name in chat.
    pub display_name: String,
    /// Text the viewer attached.
    pub input: String,
    /// Points paid.
    pub cost: i64,
    /// Current state.
    pub status: RedemptionStatus,
    /// Creation time, Unix milliseconds.
    pub created_at: i64,
    /// Last change, Unix milliseconds.
    pub updated_at: i64,
}

/// A request about rewards could not be carried out.
#[derive(Debug, Error)]
pub enum RewardError {
    /// The description is invalid.
    #[error(transparent)]
    Draft(#[from] DraftError),
    /// Points settings are invalid.
    #[error(transparent)]
    Points(#[from] PointsError),
    /// Another reward already has this title.
    #[error("Нагорода з такою назвою вже є.")]
    DuplicateTitle,
    /// No such reward or redemption.
    #[error("Не знайдено.")]
    NotFound,
    /// The redemption was already handled.
    #[error("Це погашення вже опрацьовано.")]
    AlreadyHandled,
    /// The viewer may not redeem it.
    #[error(transparent)]
    Refused(#[from] RedeemRefusal),
    /// The viewer is banned or muted.
    #[error("{0}")]
    Blocked(String),
    /// The text breaks the channel's word rules.
    #[error("Текст містить заборонені слова.")]
    Filtered,
    /// Server failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

impl From<crate::db::DbError> for RewardError {
    fn from(error: crate::db::DbError) -> Self {
        Self::Internal(error.into())
    }
}

impl From<crate::crypto::CryptoError> for RewardError {
    fn from(error: crate::crypto::CryptoError) -> Self {
        Self::Internal(error.into())
    }
}

const REWARD_COLUMNS: &str = "id, title, prompt, cost, enabled, paused, color, input_required, max_per_stream, \
     max_per_user_per_stream, cooldown_seconds, auto_fulfill, source_ref, position, created_at, updated_at";

fn reward_from_row(row: &Row<'_>) -> rusqlite::Result<Reward> {
    Ok(Reward {
        id: row.get(0)?,
        draft: RewardDraft {
            title: row.get(1)?,
            prompt: row.get(2)?,
            cost: row.get(3)?,
            enabled: row.get(4)?,
            paused: row.get(5)?,
            color: row.get(6)?,
            input_required: row.get(7)?,
            max_per_stream: row.get(8)?,
            max_per_user_per_stream: row.get(9)?,
            cooldown_seconds: row.get(10)?,
            auto_fulfill: row.get(11)?,
            source_ref: row.get(12)?,
        },
        position: row.get(13)?,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
    })
}

const REDEMPTION_COLUMNS: &str = "id, reward_id, reward_title, color, person_id, display_name, input, cost, status, created_at, updated_at";

fn redemption_from_row(row: &Row<'_>) -> rusqlite::Result<Redemption> {
    Ok(Redemption {
        id: row.get(0)?,
        reward_id: row.get(1)?,
        reward_title: row.get(2)?,
        color: row.get(3)?,
        person_id: row.get(4)?,
        display_name: row.get(5)?,
        input: row.get(6)?,
        cost: row.get(7)?,
        status: RedemptionStatus::parse(&row.get::<_, String>(8)?),
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

/// Every reward in list order. Viewers get only the enabled ones.
///
/// # Errors
/// Fails on database errors.
pub async fn list(app: &App, include_disabled: bool) -> Result<Vec<Reward>, RewardError> {
    let sql = format!(
        "SELECT {REWARD_COLUMNS} FROM rewards {} ORDER BY position, created_at",
        if include_disabled {
            ""
        } else {
            "WHERE enabled = 1"
        }
    );
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(&sql)?;
            statement.query_map([], reward_from_row)?.collect()
        })
        .await?)
}

fn find_reward(db: &rusqlite::Connection, id: &str) -> rusqlite::Result<Option<Reward>> {
    db.query_row(
        &format!("SELECT {REWARD_COLUMNS} FROM rewards WHERE id = ?1"),
        [id],
        reward_from_row,
    )
    .optional()
}

fn is_unique_violation(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if failure.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
    )
}

/// Adds a reward at the end of the list.
///
/// # Errors
/// Fails on an invalid description, a taken title or database errors.
pub async fn create(app: &App, draft: RewardDraft) -> Result<Reward, RewardError> {
    let draft = normalize(draft)?;
    let id = random_id()?;
    let now = now_ms();
    let stored = draft.clone();
    let reward_id = id.clone();
    let result = app
        .db
        .run(move |db| {
            let position: i64 =
                db.query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM rewards", [], |row| row.get(0))?;
            db.execute(
                "INSERT INTO rewards (id, title, title_key, prompt, cost, enabled, paused, color, input_required, \
                 max_per_stream, max_per_user_per_stream, cooldown_seconds, auto_fulfill, source_ref, position, \
                 created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16)",
                rusqlite::params![
                    reward_id,
                    stored.title,
                    title_key(&stored.title),
                    stored.prompt,
                    stored.cost,
                    stored.enabled,
                    stored.paused,
                    stored.color,
                    stored.input_required,
                    stored.max_per_stream,
                    stored.max_per_user_per_stream,
                    stored.cooldown_seconds,
                    stored.auto_fulfill,
                    stored.source_ref,
                    position,
                    now,
                ],
            )?;
            Ok(position)
        })
        .await;
    let position = match result {
        Ok(position) => position,
        Err(crate::db::DbError::Sqlite(error)) if is_unique_violation(&error) => {
            return Err(RewardError::DuplicateTitle);
        }
        Err(error) => return Err(error.into()),
    };
    app.publish(ServerEvent::RewardsChanged);
    Ok(Reward {
        id,
        draft,
        position,
        created_at: now,
        updated_at: now,
    })
}

/// Replaces a reward's description. Redemptions already made keep their title and price.
///
/// # Errors
/// Fails on an invalid description, a taken title, a missing reward or database errors.
pub async fn update(app: &App, id: String, draft: RewardDraft) -> Result<Reward, RewardError> {
    let draft = normalize(draft)?;
    let stored = draft.clone();
    let now = now_ms();
    let result = app
        .db
        .run(move |db| {
            let changed = db.execute(
                "UPDATE rewards SET title = ?2, title_key = ?3, prompt = ?4, cost = ?5, enabled = ?6, paused = ?7, \
                 color = ?8, input_required = ?9, max_per_stream = ?10, max_per_user_per_stream = ?11, \
                 cooldown_seconds = ?12, auto_fulfill = ?13, source_ref = ?14, updated_at = ?15 WHERE id = ?1",
                rusqlite::params![
                    id,
                    stored.title,
                    title_key(&stored.title),
                    stored.prompt,
                    stored.cost,
                    stored.enabled,
                    stored.paused,
                    stored.color,
                    stored.input_required,
                    stored.max_per_stream,
                    stored.max_per_user_per_stream,
                    stored.cooldown_seconds,
                    stored.auto_fulfill,
                    stored.source_ref,
                    now,
                ],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            find_reward(db, &id)
        })
        .await;
    match result {
        Ok(Some(reward)) => {
            app.publish(ServerEvent::RewardsChanged);
            Ok(reward)
        }
        Ok(None) => Err(RewardError::NotFound),
        Err(crate::db::DbError::Sqlite(error)) if is_unique_violation(&error) => {
            Err(RewardError::DuplicateTitle)
        }
        Err(error) => Err(error.into()),
    }
}

/// Removes a reward. Redemptions still waiting in the queue are canceled and refunded first.
///
/// # Errors
/// Fails on a missing reward or database errors.
pub async fn delete(app: &App, id: String, actor: &str) -> Result<(), RewardError> {
    let actor = actor.to_owned();
    let now = now_ms();
    let refunded = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let pending: Vec<String> = {
                let mut statement = transaction.prepare(
                    "SELECT id FROM redemptions WHERE reward_id = ?1 AND status = 'unfulfilled'",
                )?;
                statement
                    .query_map([&id], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?
            };
            for redemption in &pending {
                cancel_with_refund(&transaction, redemption, &actor, now)?;
            }
            let removed = transaction.execute("DELETE FROM rewards WHERE id = ?1", [&id])?;
            transaction.commit()?;
            Ok((removed > 0).then_some(pending))
        })
        .await?
        .ok_or(RewardError::NotFound)?;
    for id in refunded {
        app.publish(ServerEvent::RedemptionStatus {
            id,
            status: RedemptionStatus::Canceled,
        });
    }
    app.publish(ServerEvent::RewardsChanged);
    Ok(())
}

/// Marks an unfulfilled redemption canceled and returns its points. Must run inside a transaction.
fn cancel_with_refund(
    db: &Transaction<'_>,
    redemption_id: &str,
    actor: &str,
    now: i64,
) -> rusqlite::Result<bool> {
    let row: Option<(String, i64)> = db
        .query_row(
            "SELECT person_id, cost FROM redemptions WHERE id = ?1 AND status = 'unfulfilled'",
            [redemption_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((person_id, cost)) = row else {
        return Ok(false);
    };
    db.execute(
        "UPDATE redemptions SET status = 'canceled', handled_by = ?2, updated_at = ?3 WHERE id = ?1",
        (redemption_id, actor, now),
    )?;
    db.execute(
        "UPDATE people SET points = points + ?2 WHERE id = ?1",
        (&person_id, cost),
    )?;
    Ok(true)
}

/// Start of the stream that limits count against: the latest stream, live or finished.
fn current_stream_start(db: &rusqlite::Connection) -> rusqlite::Result<i64> {
    Ok(db
        .query_row("SELECT MAX(started_at) FROM streams", [], |row| {
            row.get::<_, Option<i64>>(0)
        })?
        .unwrap_or(0))
}

/// What a redemption attempt found in the database.
enum Attempt {
    Done(Redemption),
    Refused(RedeemRefusal),
    Missing,
}

/// A viewer spends points on a reward. Points are taken in the same transaction that records the
/// redemption, so two quick clicks cannot spend the same points twice.
///
/// # Errors
/// Fails when the viewer may not redeem it now, or on database errors.
pub async fn redeem(
    app: &App,
    viewer: &Viewer,
    reward_id: String,
    input: &str,
) -> Result<Redemption, RewardError> {
    // The redemption shows in chat with the viewer's words, so it takes the same leave as a message.
    let has_link = !syrnyk_core::link_safety::find_links(input).is_empty();
    let post = syrnyk_core::chat_shield::Post::Text { has_link };
    let allowed = match crate::chat::check_admitted(app, viewer).await {
        Ok(()) => crate::chat::check_shield(app, viewer, post).await,
        refused => refused,
    };
    match allowed {
        Ok(()) => {}
        Err(crate::chat::ChatRefusal::Internal(error)) => return Err(error.into()),
        Err(refusal) => return Err(RewardError::Blocked(refusal.to_string())),
    }
    let mut input = input.to_owned();
    if !viewer.filter_exempt && !viewer.can(syrnyk_core::roles::Permission::BypassWordFilter) {
        let verdict = app.word_rules().check(&input, Platform::SyrnykCast);
        match verdict.action {
            WordAction::Allow => {}
            // Masked words stay masked, as in chat.
            WordAction::MaskEdges | WordAction::MaskAll => input = verdict.text,
            _ => return Err(RewardError::Filtered),
        }
    }
    let id = random_id()?;
    let person_id = viewer.id.clone();
    let display_name = viewer.display_name.clone();
    let now = now_ms();
    let attempt = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let Some(reward) = find_reward(&transaction, &reward_id)? else {
                return Ok(Attempt::Missing);
            };
            let since = current_stream_start(&transaction)?;
            let stats = RedeemStats {
                this_stream: transaction.query_row(
                    "SELECT COUNT(*) FROM redemptions WHERE reward_id = ?1 AND created_at >= ?2 AND status != 'canceled'",
                    (&reward.id, since),
                    |row| row.get(0),
                )?,
                this_stream_by_viewer: transaction.query_row(
                    "SELECT COUNT(*) FROM redemptions WHERE reward_id = ?1 AND person_id = ?2 AND created_at >= ?3 \
                     AND status != 'canceled'",
                    (&reward.id, &person_id, since),
                    |row| row.get(0),
                )?,
                last_redeemed_ms: transaction.query_row(
                    "SELECT MAX(created_at) FROM redemptions WHERE reward_id = ?1 AND status != 'canceled'",
                    [&reward.id],
                    |row| row.get(0),
                )?,
            };
            let balance: i64 = transaction
                .query_row("SELECT points FROM people WHERE id = ?1", [&person_id], |row| row.get(0))
                .optional()?
                .unwrap_or(0);
            let input = match check_redeem(&RedeemRules::from(&reward.draft), stats, balance, now, &input) {
                Ok(input) => input,
                Err(refusal) => return Ok(Attempt::Refused(refusal)),
            };
            let status = if reward.draft.auto_fulfill {
                RedemptionStatus::Fulfilled
            } else {
                RedemptionStatus::Unfulfilled
            };
            // The balance check above and this update run in one immediate transaction.
            transaction.execute(
                "UPDATE people SET points = points - ?2 WHERE id = ?1",
                (&person_id, reward.draft.cost),
            )?;
            transaction.execute(
                "INSERT INTO redemptions (id, reward_id, reward_title, color, person_id, display_name, input, cost, \
                 status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                rusqlite::params![
                    id,
                    reward.id,
                    reward.draft.title,
                    reward.draft.color,
                    person_id,
                    display_name,
                    input,
                    reward.draft.cost,
                    status.as_str(),
                    now,
                ],
            )?;
            transaction.commit()?;
            Ok(Attempt::Done(Redemption {
                id,
                reward_id: reward.id,
                reward_title: reward.draft.title,
                color: reward.draft.color,
                person_id,
                display_name,
                input,
                cost: reward.draft.cost,
                status,
                created_at: now,
                updated_at: now,
            }))
        })
        .await?;
    match attempt {
        Attempt::Done(redemption) => {
            app.publish(ServerEvent::Redemption {
                redemption: redemption.clone(),
            });
            Ok(redemption)
        }
        Attempt::Refused(refusal) => Err(refusal.into()),
        Attempt::Missing => Err(RewardError::NotFound),
    }
}

/// Fulfils or cancels a redemption that is still in the queue. Canceling returns the points.
///
/// # Errors
/// Fails when the redemption is missing or already handled, or on database errors.
pub async fn set_status(
    app: &App,
    id: String,
    status: RedemptionStatus,
    actor: &str,
) -> Result<Redemption, RewardError> {
    let actor = actor.to_owned();
    let now = now_ms();
    let lookup = id.clone();
    let result = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let current: Option<String> = transaction
                .query_row("SELECT status FROM redemptions WHERE id = ?1", [&lookup], |row| row.get(0))
                .optional()?;
            let Some(current) = current else {
                return Ok(Err(RewardError::NotFound));
            };
            if RedemptionStatus::parse(&current) != RedemptionStatus::Unfulfilled {
                return Ok(Err(RewardError::AlreadyHandled));
            }
            match status {
                RedemptionStatus::Canceled => {
                    cancel_with_refund(&transaction, &lookup, &actor, now)?;
                }
                RedemptionStatus::Fulfilled => {
                    transaction.execute(
                        "UPDATE redemptions SET status = 'fulfilled', handled_by = ?2, updated_at = ?3 WHERE id = ?1",
                        (&lookup, &actor, now),
                    )?;
                }
                // Nothing to do: it is already waiting.
                RedemptionStatus::Unfulfilled => {}
            }
            let redemption = transaction.query_row(
                &format!("SELECT {REDEMPTION_COLUMNS} FROM redemptions WHERE id = ?1"),
                [&lookup],
                redemption_from_row,
            )?;
            transaction.commit()?;
            Ok(Ok(redemption))
        })
        .await?;
    let redemption = result?;
    app.publish(ServerEvent::RedemptionStatus {
        id,
        status: redemption.status,
    });
    Ok(redemption)
}

/// Redemptions, newest first; `status` narrows the list (the queue is `Unfulfilled`).
///
/// # Errors
/// Fails on database errors.
pub async fn redemptions(
    app: &App,
    status: Option<RedemptionStatus>,
    limit: u32,
) -> Result<Vec<Redemption>, RewardError> {
    let limit = limit.clamp(1, MAX_REDEMPTIONS_LISTED);
    Ok(app
        .db
        .run(move |db| {
            // Two statements and not one with «or any»: SQLite chooses the index before it knows
            // which was asked for.
            let only = if status.is_some() {
                "WHERE status = ?1"
            } else {
                "WHERE ?1 IS NULL"
            };
            let mut statement = db.prepare(&format!(
                "SELECT {REDEMPTION_COLUMNS} FROM redemptions {only} ORDER BY created_at DESC LIMIT ?2"
            ))?;
            statement
                .query_map(
                    (status.map(RedemptionStatus::as_str), limit),
                    redemption_from_row,
                )?
                .collect()
        })
        .await?)
}

/// A person's points.
///
/// # Errors
/// Fails on database errors.
pub async fn balance(app: &App, person_id: &str) -> Result<i64, RewardError> {
    let person_id = person_id.to_owned();
    Ok(app
        .db
        .run(move |db| {
            Ok(db
                .query_row(
                    "SELECT points FROM people WHERE id = ?1",
                    [person_id],
                    |row| row.get(0),
                )
                .optional()?
                .unwrap_or(0))
        })
        .await?)
}

/// Current points settings.
///
/// # Errors
/// Fails on database errors or invalid stored JSON.
pub async fn points_settings(app: &App) -> Result<PointsSettings, RewardError> {
    Ok(app.load_setting(POINTS_KEY).await?.unwrap_or_default())
}

/// The points settings where a plain application error is expected.
///
/// # Errors
/// Fails on database errors.
pub async fn points_settings_plain(app: &App) -> Result<PointsSettings, AppError> {
    Ok(app.load_setting(POINTS_KEY).await?.unwrap_or_default())
}

/// Stores points settings after checking them.
///
/// # Errors
/// Fails on invalid settings or database errors.
pub async fn save_points_settings(
    app: &App,
    settings: PointsSettings,
) -> Result<PointsSettings, RewardError> {
    let settings = normalize_points(settings)?;
    app.save_setting(POINTS_KEY, &settings).await?;
    Ok(settings)
}

/// Adds points to several people at once; a negative amount takes them, never below nothing.
///
/// # Errors
/// Fails on database errors.
pub async fn grant(app: &App, people: Vec<(String, i64)>) -> Result<(), RewardError> {
    if people.is_empty() {
        return Ok(());
    }
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            {
                let mut statement = transaction
                    .prepare("UPDATE people SET points = MAX(points + ?2, 0) WHERE id = ?1")?;
                for (person, amount) in &people {
                    statement.execute((person, amount))?;
                }
            }
            transaction.commit()
        })
        .await?;
    Ok(())
}

/// A signed-in viewer opened the site: they earn points while the page stays open.
pub fn watcher_joined(app: &App, person_id: &str) {
    *app.watchers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(person_id.to_owned())
        .or_insert(0) += 1;
}

/// A page of that viewer closed.
pub fn watcher_left(app: &App, person_id: &str) {
    let mut watchers = app.watchers.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(count) = watchers.get_mut(person_id) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            watchers.remove(person_id);
        }
    }
}

/// The viewer wrote in chat during the current interval.
pub fn chatted(app: &App, person_id: &str) {
    app.chat_activity
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(person_id.to_owned());
}

/// Who earns how much for the interval that just ended: every watcher, plus a bonus for those who
/// also wrote in chat. A person with several open pages is counted once.
#[must_use]
pub fn interval_awards(
    settings: &PointsSettings,
    watchers: &HashSet<String>,
    chatters: &HashSet<String>,
) -> Vec<(String, i64)> {
    let mut awards: Vec<(String, i64)> = watchers
        .iter()
        .map(|person| {
            let bonus = if chatters.contains(person) {
                settings.chat_bonus
            } else {
                0
            };
            (person.clone(), settings.per_interval + bonus)
        })
        .filter(|(_, amount)| *amount > 0)
        .collect();
    awards.sort();
    awards
}

/// Gives the points of one finished interval, if the stream is live and points are enabled.
///
/// # Errors
/// Fails on database errors.
pub async fn accrue_interval(app: &App) -> Result<usize, RewardError> {
    let chatters: HashSet<String> = std::mem::take(
        &mut *app
            .chat_activity
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
    );
    let settings = points_settings(app).await?;
    if !crate::lifecycle::public_status(app).live {
        return Ok(0);
    }
    let watchers: HashSet<String> = app
        .watchers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .keys()
        .cloned()
        .collect();
    // Time on the stream counts for achievements even when points are switched off.
    crate::achievements::record_watching(
        app,
        watchers.iter().cloned().collect(),
        settings.interval_minutes.max(1),
    )
    .await?;
    if !settings.enabled {
        return Ok(0);
    }
    let mut awards = interval_awards(&settings, &watchers, &chatters);
    // Subscribers earn points faster, by their tier, as on Twitch.
    let boosts = crate::subscriptions::multipliers(app).await?;
    for (person, amount) in &mut awards {
        if let Some(percent) = boosts.get(person) {
            *amount = syrnyk_core::subscriptions::boosted(*amount, *percent);
        }
    }
    let count = awards.len();
    grant(app, awards).await?;
    Ok(count)
}

/// Runs for the life of the server and hands out points once per interval.
pub fn spawn_accrual(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last = now_ms();
        let mut tick = tokio::time::interval(ACCRUAL_TICK);
        loop {
            tick.tick().await;
            let minutes = match points_settings(&app).await {
                Ok(settings) => settings.interval_minutes.max(1),
                Err(error) => {
                    tracing::error!(%error, "could not read points settings");
                    continue;
                }
            };
            let now = now_ms();
            if now - last < minutes * 60_000 {
                continue;
            }
            last = now;
            if let Err(error) = accrue_interval(&app).await {
                tracing::error!(%error, "could not give out points");
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn watchers_earn_and_chatters_get_a_bonus() {
        let settings = PointsSettings::default();
        let awards = interval_awards(&settings, &set(&["a", "b"]), &set(&["b", "gone"]));
        assert_eq!(awards, vec![("a".into(), 10), ("b".into(), 15)]);
        let silent = PointsSettings {
            per_interval: 0,
            ..PointsSettings::default()
        };
        // Nobody gets zero-point rows; those who chatted still get their bonus.
        assert_eq!(
            interval_awards(&silent, &set(&["a", "b"]), &set(&["b"])),
            vec![("b".into(), 5)]
        );
    }

    #[test]
    fn statuses_round_trip() {
        for status in [
            RedemptionStatus::Unfulfilled,
            RedemptionStatus::Fulfilled,
            RedemptionStatus::Canceled,
        ] {
            assert_eq!(RedemptionStatus::parse(status.as_str()), status);
        }
    }
}
