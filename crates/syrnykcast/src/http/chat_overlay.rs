//! The chat on the stream screen.
//!
//! The OBS page reads `/api/v1/chat-overlay/settings` without signing in: the settings say how the
//! chat looks and hold nothing private. The streamer's own CSS comes from
//! `/api/v1/chat-overlay/custom.css`, a style sheet of this site, so the strict CSP stays as it is.
//! Pictures and fonts are uploaded through the alert uploads, which store any checked media.
//! Changing settings and sending sample messages need the `ManageSite` permission.

use super::obs_pages::open_now;
use super::{ApiError, ApiResult, Peer, client_ip, limit, require_permission};
use crate::app::App;
use crate::chat_overlay::{self, ChatOverlayError};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::chat_overlay::OverlaySettings;
use syrnyk_core::roles::Permission;

/// The chat overlay belongs to how the stream looks.
const MANAGE: Permission = Permission::ManageSite;
/// Sample messages per address per minute: plenty for setting up, not enough to flood the stream.
const TESTS_PER_MINUTE: usize = 30;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/chat-overlay/settings", get(settings))
        .route("/api/v1/chat-overlay/custom.css", get(custom_css))
        .route("/api/v1/admin/chat-overlay", put(save))
        .route("/api/v1/admin/chat-overlay/test", post(test))
}

impl From<ChatOverlayError> for ApiError {
    fn from(error: ChatOverlayError) -> Self {
        match error {
            ChatOverlayError::Internal(error) => error.into(),
            ChatOverlayError::Invalid(error) => Self::BadRequest(error.to_string()),
        }
    }
}

#[derive(Deserialize)]
struct SettingsQuery {
    /// `1` asks for the built-in settings, for «Повернути початкові» in the panel.
    #[serde(default)]
    defaults: Option<u8>,
}

async fn settings(
    State(app): State<Arc<App>>,
    Query(query): Query<SettingsQuery>,
) -> ApiResult<Json<OverlaySettings>> {
    if query.defaults == Some(1) {
        return Ok(Json(OverlaySettings::default()));
    }
    Ok(Json(chat_overlay::settings(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<OverlaySettings>,
) -> ApiResult<Json<OverlaySettings>> {
    let viewer = require_permission(&app, &headers, MANAGE).await?;
    let saved = chat_overlay::save(&app, body).await?;
    app.audit(&viewer.display_name, "chat_overlay.settings", "", "")
        .await?;
    Ok(Json(saved))
}

/// The streamer's own CSS, as a style sheet of this site. Never cached: a change shows at once.
async fn custom_css(State(app): State<Arc<App>>) -> ApiResult<Response> {
    let css = chat_overlay::custom_css(&app).await?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/css; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        css,
    )
        .into_response())
}

async fn test(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    limit(
        &app,
        "chat-overlay-test",
        client_ip(&app, &headers, peer.0),
        TESTS_PER_MINUTE,
        60_000,
    )?;
    chat_overlay::test(&app);
    Ok(Json(
        json!({ "ok": true, "open": open_now(&app, &headers, peer) }),
    ))
}
