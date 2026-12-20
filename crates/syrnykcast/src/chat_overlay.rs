//! Settings of the chat on the stream screen. The rules live in `syrnyk_core::chat_overlay`; the
//! OBS page reads the settings from `/api/v1/chat-overlay/settings` and the messages from the
//! same socket as the site's chat, so hidden and deleted messages behave exactly as there.

use crate::app::{App, AppError, ServerEvent};
use syrnyk_core::chat_overlay::{OverlayError, OverlaySettings, normalize};

/// Settings key of [`OverlaySettings`].
const KEY: &str = "chat_overlay";

/// A request about the chat overlay could not be carried out.
#[derive(Debug, thiserror::Error)]
pub enum ChatOverlayError {
    /// The settings are invalid.
    #[error(transparent)]
    Invalid(#[from] OverlayError),
    /// Server failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

impl From<crate::db::DbError> for ChatOverlayError {
    fn from(error: crate::db::DbError) -> Self {
        Self::Internal(error.into())
    }
}

/// Current settings, complete.
///
/// # Errors
/// Fails on database errors.
pub async fn settings(app: &App) -> Result<OverlaySettings, ChatOverlayError> {
    let stored: Option<OverlaySettings> = app.load_setting(KEY).await?;
    // Stored settings were checked when saved; normalising again fills in what was added since.
    Ok(normalize(stored.unwrap_or_default()).unwrap_or_default())
}

/// Checks and stores settings, then tells open overlays to redraw with them.
///
/// # Errors
/// Fails on invalid settings or database errors.
pub async fn save(
    app: &App,
    settings: OverlaySettings,
) -> Result<OverlaySettings, ChatOverlayError> {
    let settings = normalize(settings)?;
    app.save_setting(KEY, &settings).await?;
    app.publish(ServerEvent::ChatOverlayChanged);
    Ok(settings)
}

/// Shows sample messages from every platform in open overlays. Nothing is stored and no real
/// name is used, so anybody watching the stream sees only the samples.
pub fn test(app: &App) {
    app.publish(ServerEvent::ChatOverlayTest);
}

/// The streamer's own CSS for the overlay page.
///
/// # Errors
/// Fails on database errors.
pub async fn custom_css(app: &App) -> Result<String, ChatOverlayError> {
    Ok(settings(app).await?.custom_css)
}
