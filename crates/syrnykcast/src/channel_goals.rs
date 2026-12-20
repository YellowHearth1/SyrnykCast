//! Channel goals, as on Twitch (requirement В-571): stored, counted and shown.
//!
//! The rules are in `syrnyk_core::channel_goals`. The goals live in one setting; what they count
//! is read fresh each time, so a goal is never out of step with the follower list or the
//! subscriptions. Every change that moves a count publishes `channel_goals_changed`, and open pages
//! read the goals again.

use crate::app::{App, AppError, ServerEvent};
use serde::Serialize;
use syrnyk_bridge::now_ms;
use syrnyk_core::channel_goals::{self, ChannelGoal, GoalKind, GoalsError, Progress};

/// Settings key of the goals.
const KEY: &str = "channel_goals";

/// A goal as viewers and the streamer see it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GoalView {
    /// What it counts.
    pub kind: GoalKind,
    /// The streamer's own words; may be empty.
    pub title: String,
    /// How many to reach.
    pub target: u32,
    /// How far it is.
    #[serde(flatten)]
    pub progress: Progress,
}

/// Why the goals were not saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// A mistake in the goals.
    #[error(transparent)]
    Goals(#[from] GoalsError),
    /// A title the site's word filter does not let through.
    #[error("Назва цілі містить слова, які фільтр слів цього сайту не пропускає.")]
    Words,
}

/// The goals as the streamer set them.
///
/// # Errors
/// Fails when the database fails.
pub async fn stored(app: &App) -> Result<Vec<ChannelGoal>, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// The goals with their progress, as the page shows them.
///
/// # Errors
/// Fails when the database fails.
pub async fn views(app: &App) -> Result<Vec<GoalView>, AppError> {
    let goals = stored(app).await?;
    if goals.is_empty() {
        return Ok(Vec::new());
    }
    let now = now_ms();
    let (followers, subscribers): (i64, i64) = app
        .db
        .run(move |db| {
            let followers =
                db.query_row("SELECT COUNT(*) FROM follows WHERE active = 1", [], |row| {
                    row.get(0)
                })?;
            // A free trial is not a subscription anyone paid for, so a goal does not count it.
            let subscribers = db.query_row(
                "SELECT COUNT(*) FROM subscriptions WHERE expires_at > ?1 AND trial = 0",
                [now],
                |row| row.get(0),
            )?;
            Ok((followers, subscribers))
        })
        .await?;
    Ok(goals
        .into_iter()
        .map(|goal| {
            let counted = match goal.kind {
                GoalKind::Followers => followers,
                GoalKind::Subscribers => subscribers,
            };
            let progress = channel_goals::progress(&goal, u64::try_from(counted).unwrap_or(0));
            GoalView {
                kind: goal.kind,
                title: goal.title,
                target: goal.target,
                progress,
            }
        })
        .collect())
}

/// Replaces the goals; an empty list ends them all.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn save(
    app: &App,
    actor: &str,
    goals: Vec<ChannelGoal>,
) -> Result<Result<Vec<GoalView>, SaveError>, AppError> {
    let goals = match channel_goals::validate(goals) {
        Ok(goals) => goals,
        Err(error) => return Ok(Err(error.into())),
    };
    let rules = app.word_rules();
    if goals.iter().any(|goal| {
        rules
            .check(&goal.title, syrnyk_core::chat::Platform::SyrnykCast)
            .action
            != syrnyk_core::filter::WordAction::Allow
    }) {
        return Ok(Err(SaveError::Words));
    }
    let detail = goals
        .iter()
        .map(|goal| format!("{}:{}", goal.kind.as_str(), goal.target))
        .collect::<Vec<_>>()
        .join(",");
    app.save_setting(KEY, &goals).await?;
    app.audit(actor, "channel_goals.saved", "", &detail).await?;
    app.publish(ServerEvent::ChannelGoalsChanged);
    Ok(Ok(views(app).await?))
}
