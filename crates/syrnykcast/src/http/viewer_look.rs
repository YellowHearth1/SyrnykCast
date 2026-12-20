//! The viewer's look in their account (В-164): `GET` and `PUT /api/v1/me/appearance`.

use super::{ApiResult, client_ip, limit, require_viewer};
use crate::app::App;
use crate::viewer_look::{self, KeptLook};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/me/appearance", get(mine).put(save))
}

async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<KeptLook>> {
    let viewer = require_viewer(&app, &headers).await?;
    Ok(Json(viewer_look::get(&app, viewer.id).await?))
}

#[derive(Deserialize)]
struct Body {
    prefs: Value,
}

async fn save(
    State(app): State<Arc<App>>,
    peer: super::Peer,
    headers: HeaderMap,
    Json(body): Json<Body>,
) -> ApiResult<Json<KeptLook>> {
    let viewer = require_viewer(&app, &headers).await?;
    // The page saves a moment after the last change, so this is far above normal use.
    limit(
        &app,
        "appearance",
        client_ip(&app, &headers, peer.0),
        60,
        60_000,
    )?;
    Ok(Json(viewer_look::save(&app, viewer.id, &body.prefs).await?))
}
