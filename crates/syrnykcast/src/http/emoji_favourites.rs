//! The viewer's favourite emoji in their account (В-196): `GET` and `PUT /api/v1/me/emoji-favourites`.

use super::{ApiResult, client_ip, limit, require_viewer};
use crate::app::App;
use crate::emoji_favourites::{self, KeptFavourites};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/me/emoji-favourites", get(mine).put(save))
}

async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<KeptFavourites>> {
    let viewer = require_viewer(&app, &headers).await?;
    Ok(Json(emoji_favourites::get(&app, viewer.id).await?))
}

#[derive(Deserialize)]
struct Body {
    favourites: Value,
}

async fn save(
    State(app): State<Arc<App>>,
    peer: super::Peer,
    headers: HeaderMap,
    Json(body): Json<Body>,
) -> ApiResult<Json<KeptFavourites>> {
    let viewer = require_viewer(&app, &headers).await?;
    // The page saves a moment after the last star, so this is far above normal use.
    limit(
        &app,
        "emoji-favourites",
        client_ip(&app, &headers, peer.0),
        60,
        60_000,
    )?;
    Ok(Json(
        emoji_favourites::save(&app, viewer.id, &body.favourites).await?,
    ))
}
