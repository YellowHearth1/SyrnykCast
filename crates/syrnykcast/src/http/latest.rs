//! The newest video and post under the stream (requirement В-117, `crate::latest`).

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner};
use crate::app::App;
use crate::latest::{self, LatestError, LatestSettings};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

/// At most ten saves a minute from one address: each save reads other sites.
const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/latest", get(shown))
        .route("/api/v1/admin/latest", get(admin).put(save))
}

fn latest_error(error: LatestError) -> ApiError {
    match error {
        LatestError::App(error) => error.into(),
        other => ApiError::BadRequest(other.to_string()),
    }
}

/// What the card shows; `null` while it is off or has nothing yet.
pub(super) async fn shown(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(latest::shown(&app).await?)?))
}

async fn admin(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({
        "settings": latest::settings(&app).await?,
        "found": latest::shown(&app).await?,
    })))
}

/// Checks the addresses and reads both feeds once, so the streamer sees at once what viewers
/// will see or why it failed.
async fn save(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(settings): Json<LatestSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    limit(
        &app,
        "latest",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let found = latest::save(&app, &owner.display_name, settings)
        .await
        .map_err(latest_error)?;
    Ok(Json(json!({ "found": found })))
}
