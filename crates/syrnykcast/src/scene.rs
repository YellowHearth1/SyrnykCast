//! Settings of the page for OBS that holds the whole scene (`/scene`): the chat, the goals, the poll
//! and the alerts in one browser source. The rules live in `syrnyk_core::scene`; the page reads the
//! settings from `/api/v1/scene/settings` and everything else from the same addresses and the same
//! socket as the separate pages.

use crate::app::{App, AppError, ServerEvent};
use syrnyk_core::scene::{SceneSettings, normalize};

/// Settings key of [`SceneSettings`].
const KEY: &str = "scene";

/// Current settings, complete.
///
/// # Errors
/// Fails on database errors.
pub async fn settings(app: &App) -> Result<SceneSettings, AppError> {
    let stored: Option<SceneSettings> = app.load_setting(KEY).await?;
    Ok(normalize(stored.unwrap_or_default()))
}

/// Stores the settings with every number in range, then tells open pages to follow them.
///
/// # Errors
/// Fails on database errors.
pub async fn save(app: &App, settings: SceneSettings) -> Result<SceneSettings, AppError> {
    let settings = normalize(settings);
    app.save_setting(KEY, &settings).await?;
    app.publish(ServerEvent::SceneChanged);
    Ok(settings)
}
