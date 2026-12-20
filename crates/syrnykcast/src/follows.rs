//! Following the channel on this site. The first follow of a person is announced like a Twitch
//! follow (chat, alerts, thanks on the other platforms); following again later is not, so nobody can
//! flood the screen by clicking the button on and off.

use crate::app::{App, AppError};
use crate::people::Viewer;
use rusqlite::OptionalExtension;
use serde::Serialize;
use syrnyk_bridge::now_ms;

/// Whether a person follows, and how many people do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FollowState {
    /// The person follows the channel.
    pub following: bool,
    /// People following the channel on this site.
    pub followers: i64,
}

/// Counts followers; `person` adds whether they follow.
///
/// # Errors
/// Fails when the database fails.
pub async fn state(app: &App, person: Option<String>) -> Result<FollowState, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let followers: i64 =
                db.query_row("SELECT COUNT(*) FROM follows WHERE active = 1", [], |row| {
                    row.get(0)
                })?;
            let following = match person {
                Some(person) => db
                    .query_row(
                        "SELECT active FROM follows WHERE person_id = ?1",
                        [person],
                        |row| row.get::<_, bool>(0),
                    )
                    .optional()?
                    .unwrap_or(false),
                None => false,
            };
            Ok(FollowState {
                following,
                followers,
            })
        })
        .await?)
}

/// Starts or stops following. Returns the new state; announces only a person's very first follow.
///
/// # Errors
/// Fails when the database fails.
pub async fn set(app: &App, viewer: &Viewer, follow: bool) -> Result<FollowState, AppError> {
    let person = viewer.id.clone();
    let now = now_ms();
    // The first follow brings points once, like on Twitch; unfollowing and
    // following again brings nothing, as the row stays.
    let points = crate::rewards::points_settings_plain(app).await?;
    let bonus = if points.enabled {
        points.follow_bonus
    } else {
        0
    };
    let first = app
        .db
        .run(move |db| {
            let known: bool = db
                .query_row("SELECT 1 FROM follows WHERE person_id = ?1", [&person], |_| Ok(true))
                .optional()?
                .unwrap_or(false);
            if known {
                db.execute(
                    "UPDATE follows SET active = ?2, updated_at = ?3 WHERE person_id = ?1",
                    (&person, follow, now),
                )?;
                Ok(false)
            } else if follow {
                let transaction = db.transaction()?;
                transaction.execute(
                    "INSERT INTO follows (person_id, active, first_at, updated_at) VALUES (?1, 1, ?2, ?2)",
                    (&person, now),
                )?;
                if bonus > 0 {
                    transaction.execute(
                        "UPDATE people SET points = points + ?2 WHERE id = ?1",
                        (&person, bonus),
                    )?;
                }
                transaction.commit()?;
                Ok(true)
            } else {
                Ok(false)
            }
        })
        .await?;
    if first {
        crate::chat::announce_site_follow(app, viewer).await?;
    }
    app.publish(crate::app::ServerEvent::ChannelGoalsChanged);
    // Notifications are for followers only.
    if !follow {
        crate::push::forget_person(app, &viewer.id).await?;
    }
    state(app, Some(viewer.id.clone())).await
}
