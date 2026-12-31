//! The panel's view of what comes with Donatello donations beside the money: their videos and the
//! page's subscribers (В-543, В-578). Both are for the owner only.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner};
use crate::app::App;
use crate::donatello::DonatelloError;
use crate::donatello_media::{self as videos, VideoSettings};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/api/v1/admin/donatello/video",
            get(video_settings).put(save_video_settings),
        )
        .route("/api/v1/admin/donatello/subscribers", get(subscribers))
}

/// Whether videos of donations are taken, what became of the last one, and whether the queue of
/// requests they join is open at all.
async fn video_settings(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let requests = crate::media_requests::settings(&app).await?;
    Ok(Json(json!({
        "settings": videos::settings(&app).await?,
        "last": videos::last(&app).await?,
        "requests_open": requests.enabled,
        "only_live": requests.only_live,
    })))
}

async fn save_video_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<VideoSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = videos::save_settings(&app, &owner.display_name, body)
        .await?
        .ok_or_else(|| {
            ApiError::BadRequest("Найдовше відео з донату — від 5 до 600 секунд.".into())
        })?;
    Ok(Json(serde_json::to_value(saved)?))
}

/// The subscribers of the Donatello page, read now; `null` while no key is saved.
async fn subscribers(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    limit(
        &app,
        "donatello_subscribers",
        client_ip(&app, &headers, peer.0),
        6,
        MINUTE_MS,
    )?;
    let list = crate::donatello_subscribers::read(&app)
        .await
        .map_err(|error| match error {
            DonatelloError::App(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    Ok(Json(serde_json::to_value(list)?))
}
