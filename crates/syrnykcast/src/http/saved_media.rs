//! «Медіа»: links a person keeps to send again, free for everybody (В-460).

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_viewer};
use crate::app::App;
use crate::link_previews::{self, MediaError};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const MINUTE_MS: u64 = 60_000;
/// Links kept per address per minute: each may make the server read a page.
const SAVES_PER_MINUTE: usize = 20;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/me/media", get(list).post(save).delete(forget))
        .route("/api/v1/media/safe-sites", get(safe_sites))
}

impl From<MediaError> for ApiError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// The registry of safe sites whose links become pictures, for the page to
/// warn before a link is sent. The server enforces it either way.
async fn safe_sites() -> Json<Value> {
    Json(serde_json::json!({
        "names": crate::link_previews::safe_site_names(),
        "sites": syrnyk_core::links::SAFE_SITES,
    }))
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    Ok(Json(json!({
        "media": link_previews::saved(&app, viewer.id).await?,
        "limit": link_previews::MAX_MEDIA,
    })))
}

#[derive(Deserialize)]
struct LinkBody {
    url: String,
}

async fn save(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<LinkBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "media_save",
        client_ip(&app, &headers, peer.0),
        SAVES_PER_MINUTE,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    link_previews::save(&app, viewer.id, &body.url).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn forget(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<LinkBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    if !link_previews::forget(&app, viewer.id, body.url).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}
