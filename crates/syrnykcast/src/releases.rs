//! «Є нова версія»: once a day the server asks GitHub which version of SyrnykCast is the newest,
//! so a security fix does not wait until somebody thinks of looking. The request carries nothing
//! about the site or its people; the owner can switch it off.

use crate::app::{App, AppError};
use crate::webhooks::{Job, enqueue};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

/// The version of this program.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Where new versions are published.
const REPOSITORY: &str = "YellowHearth1/SyrnykCast";
const SETTING: &str = "releases";
/// The first look waits until the start is over.
const FIRST: Duration = Duration::from_secs(3 * 60);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// While the computer's clock is wrong it is compared this often, so the warning goes soon after
/// the owner has set it.
const WHILE_THE_CLOCK_IS_WRONG: Duration = Duration::from_secs(10 * 60);
/// GitHub's answer about one version with a long description stays well below this.
const MAX_ANSWER_BYTES: usize = 1024 * 1024;

/// What is stored between the looks.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    enabled: bool,
    checked_at: Option<i64>,
    latest: Option<String>,
    /// The version the webhooks were told about.
    told: Option<String>,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            enabled: true,
            checked_at: None,
            latest: None,
            told: None,
        }
    }
}

/// What the panel shows.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// The version that runs.
    pub current: &'static str,
    /// The newest published one, when it is newer than this.
    pub newer: Option<String>,
    /// Page of the newer version: what changed and how to update.
    pub page: Option<String>,
    /// Whether the server looks for new versions.
    pub enabled: bool,
    /// When it last got an answer.
    pub checked_at: Option<i64>,
}

/// The part of GitHub's answer that matters.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// `v1.2.3` or `1.2.3` as numbers; anything else, a trial version included, is not offered.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let mut next = || {
        let part = parts.next()?;
        let plain = !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| part.parse().ok())?
    };
    let found = [next()?, next()?, next()?];
    parts.next().is_none().then_some(found)
}

/// Whether `other` is a later version than `current`.
fn is_newer(current: &str, other: &str) -> bool {
    matches!((numbers(current), numbers(other)), (Some(current), Some(other)) if other > current)
}

fn status_of(stored: Stored) -> Status {
    let newer = stored
        .latest
        .filter(|latest| stored.enabled && is_newer(CURRENT, latest));
    Status {
        current: CURRENT,
        // The tag passed `numbers`, so it holds only digits, dots and maybe a leading «v».
        page: newer
            .as_ref()
            .map(|tag| format!("https://github.com/{REPOSITORY}/releases/tag/{tag}")),
        newer: newer.map(|tag| tag.trim_start_matches('v').to_owned()),
        enabled: stored.enabled,
        checked_at: stored.checked_at,
    }
}

async fn stored(app: &App) -> Result<Stored, AppError> {
    Ok(app.load_setting(SETTING).await?.unwrap_or_default())
}

/// What is known now; nothing is asked from outside.
///
/// # Errors
/// Fails when the database fails.
pub async fn status(app: &App) -> Result<Status, AppError> {
    Ok(status_of(stored(app).await?))
}

/// Switches the daily look on or off.
///
/// # Errors
/// Fails when the database fails.
pub async fn set_enabled(app: &App, enabled: bool) -> Result<Status, AppError> {
    let next = Stored {
        enabled,
        ..stored(app).await?
    };
    app.save_setting(SETTING, &next).await?;
    Ok(status_of(next))
}

/// Why the newest version is not known; the text is for the owner.
#[derive(Debug, thiserror::Error)]
pub enum LookError {
    /// GitHub did not answer or answered something else.
    #[error("GitHub не відповів. Спробуйте пізніше.")]
    NoAnswer,
    /// Internal failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

/// Asks GitHub for the newest version. `None` while no version is published.
async fn newest(app: &App) -> Result<Option<String>, LookError> {
    let url = format!(
        "{}/repos/{REPOSITORY}/releases/latest",
        app.endpoints.github_api
    );
    let response = app
        .http
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| {
            crate::clock::blame(app, &error);
            LookError::NoAnswer
        })?;
    crate::clock::compare(app, response.headers());
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(LookError::NoAnswer);
    }
    let body = crate::netguard::read_limited(response, MAX_ANSWER_BYTES)
        .await
        .map_err(|_| LookError::NoAnswer)?;
    let release: Release = serde_json::from_slice(&body).map_err(|_| LookError::NoAnswer)?;
    Ok(numbers(&release.tag_name).map(|_| release.tag_name))
}

/// Looks for a newer version now and tells the webhooks about each one once.
///
/// # Errors
/// [`LookError::NoAnswer`] when GitHub does not answer.
pub async fn look(app: &Arc<App>) -> Result<Status, LookError> {
    let latest = newest(app).await?;
    // Read after the request, so a switch flipped meanwhile is kept.
    let mut next = stored(app).await?;
    next.checked_at = Some(syrnyk_bridge::now_ms());
    next.latest = latest;
    let status = status_of(next.clone());
    if let (Some(newer), Some(page)) = (&status.newer, &status.page)
        && next.told != next.latest
    {
        enqueue(
            app,
            Job {
                event: "security_reminder",
                text: format!(
                    "Вийшла нова версія SyrnykCast {newer}, а на сервері {CURRENT}. Що змінилося: {page}"
                ),
                data: json!({ "current": CURRENT, "newer": newer, "page": page }),
            },
        );
        next.told.clone_from(&next.latest);
    }
    app.save_setting(SETTING, &next)
        .await
        .map_err(LookError::Internal)?;
    Ok(status)
}

/// Looks once a day while the owner allows it.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(FIRST).await;
        loop {
            if stored(&app).await.is_ok_and(|stored| stored.enabled)
                && let Err(error) = look(&app).await
            {
                tracing::debug!(%error, "the newest version is not known");
            }
            tokio::time::sleep(if crate::clock::is_wrong(&app) {
                WHILE_THE_CLOCK_IS_WRONG
            } else {
                EVERY
            })
            .await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_later_finished_version_is_offered() {
        assert!(is_newer("0.0.1", "v0.1.0"));
        assert!(is_newer("0.9.9", "0.10.0"));
        assert!(!is_newer("0.1.0", "v0.1.0"));
        assert!(!is_newer("0.2.0", "v0.1.9"));
        for odd in ["v0.2.0-rc1", "0.2", "1.2.3.4", "v", "1..2", "v1.2.x/../.."] {
            assert!(!is_newer("0.0.1", odd), "{odd}");
        }
    }

    #[test]
    fn a_switched_off_look_shows_nothing() {
        let stored = Stored {
            latest: Some("v99.0.0".into()),
            ..Stored::default()
        };
        assert_eq!(status_of(stored.clone()).newer.as_deref(), Some("99.0.0"));
        let off = status_of(Stored {
            enabled: false,
            ..stored
        });
        assert!(off.newer.is_none() && off.page.is_none());
    }
}
