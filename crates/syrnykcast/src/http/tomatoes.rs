//! Tomatoes thrown at the stream for the channel's currency (requirement В-581, `crate::tomatoes`).

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_viewer};
use crate::app::App;
use crate::tomatoes::{self, TomatoSettings};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// Throws one address may try in a minute; the per-person pause is the real limit.
const THROWS_PER_MINUTE: usize = 30;
const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/tomatoes", get(offer).post(throw))
        .route("/api/v1/admin/tomatoes", get(admin_settings).put(save))
}

/// What the viewer's page needs: whether tomatoes are on, what one costs and whether a stream is
/// live, so the button shows only when a throw can land.
async fn offer(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let settings = tomatoes::settings(&app).await?;
    Ok(Json(json!({
        "enabled": settings.enabled,
        "price": tomatoes::price(&app, settings),
        "pause_seconds": settings.pause_seconds,
        "currency": crate::wallet::settings(&app).await?,
        "live": crate::lifecycle::public_status(&app).live,
    })))
}

#[derive(Deserialize)]
struct ThrowBody {
    x: u16,
    y: u16,
}

async fn throw(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<ThrowBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "tomato",
        client_ip(&app, &headers, peer.0),
        THROWS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    let live = crate::lifecycle::public_status(&app).live;
    let thrown = tomatoes::throw(&app, &viewer.id, &viewer.display_name, body.x, body.y, live)
        .await?
        .map_err(|refusal| ApiError::BadRequest(refusal.to_string()))?;
    Ok(Json(serde_json::to_value(thrown)?))
}

async fn admin_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<TomatoSettings>> {
    require_owner(&app, &headers).await?;
    Ok(Json(tomatoes::settings(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(settings): Json<TomatoSettings>,
) -> ApiResult<Json<TomatoSettings>> {
    let owner = require_owner(&app, &headers).await?;
    tomatoes::save_settings(&app, &owner.display_name, settings)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(settings))
}
