//! Chat read aloud for the streamer (requirement В-640, `crate::tts`).

use super::{ApiError, ApiResult, require_owner, require_permission};
use crate::app::App;
use crate::tts::{self, TtsSettings};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/tts", get(public_settings))
        .route("/api/v1/admin/tts", get(admin_settings).put(save))
        .route("/api/v1/mod/tts/skip", post(skip))
}

/// What the reading page needs: whether reading is on, and whether viewers' pages read too. The
/// pages read only what the server sends.
async fn public_settings(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let settings = tts::settings(&app).await?;
    Ok(Json(
        json!({ "enabled": settings.enabled, "viewers": settings.viewers }),
    ))
}

async fn admin_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<TtsSettings>> {
    require_owner(&app, &headers).await?;
    Ok(Json(tts::settings(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(settings): Json<TtsSettings>,
) -> ApiResult<Json<TtsSettings>> {
    let owner = require_owner(&app, &headers).await?;
    tts::save_settings(&app, &owner.display_name, &settings)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(settings))
}

async fn skip(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    tts::skip(&app, &actor.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}
