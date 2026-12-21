//! The channel's fundraising goal (requirement В-746): stored, counted and shown.
//!
//! The rules are in `syrnyk_core::fund_goal`. Every Donatello donation that arrives while a goal
//! runs counts towards it, turned into the site's currency at the site's rate, whether or not it
//! carried a wallet code; the streamer adds money that came another way by hand. The goal lives
//! in one setting and is changed inside one database call, so the regular check and Donatello's
//! callback never overwrite each other's sums. A completely free site (В-588) has nothing to open,
//! so it shows no goal.
//!
//! A goal that ends, or is replaced by a new one, goes into the archive (requirement В-629): the
//! viewers see the earlier goals and how much each raised, and the streamer may take one away.

use crate::app::{App, AppError};
use serde::Serialize;
use syrnyk_bridge::now_ms;
use syrnyk_core::fund_goal::{Counted, FundGoal, GoalError};

/// Settings key of the goal.
const KEY: &str = "fund_goal";
/// Settings key of the earlier goals, newest first.
const ARCHIVE_KEY: &str = "fund_goal_archive";
/// Earlier goals kept.
const ARCHIVE_LIMIT: usize = 30;

/// An earlier goal, as the archive keeps it.
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ArchivedGoal {
    /// The streamer's own words; may be empty.
    pub title: String,
    /// The sum it aimed for, in the site's currency.
    pub target: u32,
    /// What it raised.
    pub raised: i64,
    /// When it started, Unix milliseconds; also its id in the archive.
    pub started_at: i64,
    /// When it was reached, if it was.
    pub reached_at: Option<i64>,
    /// When it ended.
    pub ended_at: i64,
}

/// The goal as viewers and the streamer see it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GoalView {
    /// The streamer's own words; may be empty.
    pub title: String,
    /// The sum to raise, in the site's currency.
    pub target: u32,
    /// What has been raised so far.
    pub raised: i64,
    /// How far along, 0–100.
    pub percent: u8,
    /// The goal is reached: the streamer's stickers and emoji are free for everybody.
    pub reached: bool,
    /// When the goal started, Unix milliseconds.
    pub started_at: i64,
    /// When it was reached, Unix milliseconds.
    pub reached_at: Option<i64>,
    /// The Donatello collection whose donations count; empty counts every donation.
    pub donatello_goal: String,
}

impl From<&FundGoal> for GoalView {
    fn from(goal: &FundGoal) -> Self {
        Self {
            title: goal.title.clone(),
            target: goal.target,
            raised: goal.raised,
            percent: goal.percent(),
            reached: goal.is_reached(),
            started_at: goal.started_at,
            reached_at: goal.reached_at,
            donatello_goal: goal.donatello_goal.clone(),
        }
    }
}

/// The stored goal; the default when there has never been one.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<FundGoal, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// The goal viewers see: none when there is no goal or the site is free.
///
/// # Errors
/// Fails when the database fails.
pub async fn public(app: &App) -> Result<Option<GoalView>, AppError> {
    if app.site().free_site {
        return Ok(None);
    }
    let goal = load(app).await?;
    Ok(goal.active.then(|| GoalView::from(&goal)))
}

/// Whether the goal is reached, so the streamer's sets are open to everybody.
///
/// # Errors
/// Fails when the database fails.
pub async fn reached(app: &App) -> Result<bool, AppError> {
    Ok(load(app).await?.is_reached())
}

/// Reads the goal, changes it with `change` and stores it, all inside one database call, then
/// tells open pages (the stream-screen bar among them) to read it again.
async fn update<T: Send + 'static>(
    app: &App,
    change: impl FnOnce(&mut FundGoal) -> T + Send + 'static,
) -> Result<(T, FundGoal), AppError> {
    let stored = stored_update(app, change).await?;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    Ok(stored)
}

async fn stored_update<T: Send + 'static>(
    app: &App,
    change: impl FnOnce(&mut FundGoal) -> T + Send + 'static,
) -> Result<(T, FundGoal), AppError> {
    Ok(app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let stored: Option<String> = match transaction.query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [KEY],
                |row| row.get(0),
            ) {
                Ok(value) => Some(value),
                Err(rusqlite::Error::QueryReturnedNoRows) => None,
                Err(error) => return Err(error),
            };
            // A setting that no longer reads back is treated as no goal rather than stopping
            // donations from being announced.
            let mut goal: FundGoal = stored
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            let outcome = change(&mut goal);
            let text = serde_json::to_string(&goal)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            transaction.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                (KEY, &text),
            )?;
            transaction.commit()?;
            Ok((outcome, goal))
        })
        .await?)
}

/// Counts a Donatello donation of `hryvnias`, made to the Donatello collection `collection`
/// (empty: none), towards a running goal, once per donation id. Returns whether this donation
/// reached the goal.
///
/// # Errors
/// Fails when the database fails.
pub async fn count_donation(
    app: &App,
    reference: String,
    hryvnias: u32,
    collection: &str,
) -> Result<bool, AppError> {
    let goal = load(app).await?;
    if app.site().free_site || !goal.is_running() || !goal.takes_donatello_goal(collection) {
        return Ok(false);
    }
    let amount = crate::wallet::settings(app).await?.credit_for(hryvnias);
    let now = now_ms();
    let (counted, _) = update(app, move |goal| {
        goal.count_donation(&reference, amount, now)
    })
    .await?;
    if counted == Counted::Reached {
        app.audit("system", "goal.reached", "", &amount.to_string())
            .await?;
    }
    Ok(counted == Counted::Reached)
}

/// The earlier goals, newest first; none on a free site.
///
/// # Errors
/// Fails when the database fails.
pub async fn archive(app: &App) -> Result<Vec<ArchivedGoal>, AppError> {
    if app.site().free_site {
        return Ok(Vec::new());
    }
    Ok(app.load_setting(ARCHIVE_KEY).await?.unwrap_or_default())
}

/// Takes the earlier goal that started at `started_at` out of the archive; false when there is
/// none.
///
/// # Errors
/// Fails when the database fails.
pub async fn forget(app: &App, actor: &str, started_at: i64) -> Result<bool, AppError> {
    let mut list: Vec<ArchivedGoal> = app.load_setting(ARCHIVE_KEY).await?.unwrap_or_default();
    let before = list.len();
    list.retain(|goal| goal.started_at != started_at);
    if list.len() == before {
        return Ok(false);
    }
    app.save_setting(ARCHIVE_KEY, &list).await?;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    app.audit(actor, "goal.forgotten", "", &started_at.to_string())
        .await?;
    Ok(true)
}

/// Puts a goal that ends into the archive; a goal that never ran is not kept.
async fn keep(app: &App, old: &FundGoal) -> Result<(), AppError> {
    if !old.active {
        return Ok(());
    }
    let mut list: Vec<ArchivedGoal> = app.load_setting(ARCHIVE_KEY).await?.unwrap_or_default();
    list.retain(|goal| goal.started_at != old.started_at);
    list.insert(
        0,
        ArchivedGoal {
            title: old.title.clone(),
            target: old.target,
            raised: old.raised,
            started_at: old.started_at,
            reached_at: old.reached_at,
            ended_at: now_ms(),
        },
    );
    list.truncate(ARCHIVE_LIMIT);
    app.save_setting(ARCHIVE_KEY, &list).await
}

/// Starts a new goal, replacing the old one, which goes into the archive: what was raised before
/// starts again from zero.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn start(
    app: &App,
    actor: &str,
    title: &str,
    target: u32,
    donatello_goal: &str,
) -> Result<Result<GoalView, GoalError>, AppError> {
    let goal = match FundGoal::start(title, target, now_ms()) {
        Ok(goal) => goal.for_donatello_goal(donatello_goal),
        Err(error) => return Ok(Err(error)),
    };
    let fresh = goal.clone();
    let (old, _) = update(app, move |stored| std::mem::replace(stored, fresh)).await?;
    keep(app, &old).await?;
    // Open pages read the archive again too.
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    app.audit(actor, "goal.started", "", &target.to_string())
        .await?;
    Ok(Ok(GoalView::from(&goal)))
}

/// Ends the goal, which goes into the archive. A reached goal stops opening the streamer's sets.
///
/// # Errors
/// Fails when the database fails.
pub async fn end(app: &App, actor: &str) -> Result<(), AppError> {
    let (old, _) = update(app, std::mem::take).await?;
    keep(app, &old).await?;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    app.audit(actor, "goal.ended", "", "").await
}

/// Adds a sum the streamer typed, or takes one away to fix a mistake.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn adjust(
    app: &App,
    actor: &str,
    amount: i64,
) -> Result<Result<GoalView, GoalError>, AppError> {
    let now = now_ms();
    let (outcome, goal) = update(app, move |goal| goal.adjust(amount, now)).await?;
    if outcome.is_ok() {
        app.audit(actor, "goal.adjusted", "", &amount.to_string())
            .await?;
    }
    Ok(outcome.map(|_| GoalView::from(&goal)))
}
