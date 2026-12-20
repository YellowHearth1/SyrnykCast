//! The shared streamer list: the public key apps confirm notes with, and the owner's controls.

use super::{ApiResult, require_owner};
use crate::app::App;
use crate::directory;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::{Arc, PoisonError};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/directory", get(public_key))
        .route("/api/v1/admin/directory", get(status))
        .route("/api/v1/admin/directory/publish", post(publish_now))
}

/// Open to everyone: an app compares this key with the note it found on a relay.
async fn public_key(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let pubkey = directory::site_key(&app).await?;
    Ok(Json(
        json!({ "enabled": pubkey.is_some(), "pubkey": pubkey }),
    ))
}

async fn status(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let status = app
        .directory
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    Ok(Json(
        json!({ "settings": app.site().directory, "status": status }),
    ))
}

async fn publish_now(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!(directory::publish(&app, true).await?)))
}
