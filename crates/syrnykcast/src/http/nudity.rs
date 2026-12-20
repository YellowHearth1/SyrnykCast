//! Routes of the nudity filter (requirement В-454): its state and settings, and downloading its
//! model from the official NudeNet release. All of it is the owner's.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner};
use crate::app::App;
use crate::nudity::{self, NudityFilter};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

/// Model downloads per address per hour: each is 12 MB from GitHub.
const DOWNLOADS_PER_HOUR: usize = 3;
const HOUR_MS: u64 = 3_600_000;
/// Lowest and highest certainty the owner may set, in percent.
const THRESHOLDS: std::ops::RangeInclusive<u8> = 20..=90;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/nudity", get(overview).put(save))
        .route("/api/v1/admin/nudity/model", post(install))
}

async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({
        "settings": nudity::settings(&app).await?,
        "installed": nudity::installed(&app),
    })))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<NudityFilter>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !THRESHOLDS.contains(&body.threshold_percent) {
        return Err(ApiError::BadRequest(
            "Поріг певності — від 20 до 90 %.".into(),
        ));
    }
    nudity::save_settings(&app, body).await?;
    app.audit(&owner.display_name, "nudity_filter", "", "")
        .await?;
    Ok(Json(serde_json::to_value(body)?))
}

async fn install(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "nudity_model",
        client_ip(&app, &headers, peer.0),
        DOWNLOADS_PER_HOUR,
        HOUR_MS,
    )?;
    let owner = require_owner(&app, &headers).await?;
    nudity::install(&app)
        .await
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    app.audit(&owner.display_name, "nudity_model", "", "")
        .await?;
    Ok(Json(json!({ "installed": true })))
}
