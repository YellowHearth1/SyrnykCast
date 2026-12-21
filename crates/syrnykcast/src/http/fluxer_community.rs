//! Routes of the subscribers' Fluxer community (requirement В-632, `crate::fluxer_community`):
//! the owner's setup and a subscriber's invite.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_viewer};
use crate::app::App;
use crate::fluxer_community::{self, FluxerError};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// Invites per network and hour: one is enough, a few allow for a mistake.
const INVITES_PER_HOUR: usize = 5;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/api/v1/admin/fluxer-community",
            get(state).put(connect).delete(disconnect),
        )
        .route("/api/v1/fluxer-community", get(offered))
        .route("/api/v1/me/fluxer-invite", post(invite))
        .route("/api/v1/me/fluxer-role", post(joined))
}

fn refusal(error: FluxerError) -> ApiError {
    match error {
        FluxerError::App(error) => ApiError::from(error),
        FluxerError::NotConnected => ApiError::NotFound,
        other => ApiError::BadRequest(other.to_string()),
    }
}

async fn state(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(fluxer_community::status(&app))?))
}

#[derive(Deserialize)]
struct Setup {
    /// Empty keeps the saved token.
    #[serde(default)]
    token: String,
    guild_id: String,
    channel_id: String,
    role_id: String,
}

async fn connect(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Setup>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    limit(
        &app,
        "fluxer_community",
        client_ip(&app, &headers, peer.0),
        20,
        10 * 60_000,
    )?;
    let status = fluxer_community::connect(
        &app,
        Some(body.token.as_str()),
        &body.guild_id,
        &body.channel_id,
        &body.role_id,
        &owner.display_name,
    )
    .await
    .map_err(refusal)?;
    Ok(Json(serde_json::to_value(status)?))
}

async fn disconnect(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    fluxer_community::disconnect(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Whether the «Get an invite» button is shown.
async fn offered(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({ "offered": fluxer_community::offered(&app) }))
}

async fn invite(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "fluxer_invite",
        client_ip(&app, &headers, peer.0),
        INVITES_PER_HOUR,
        60 * 60_000,
    )?;
    Ok(Json(
        fluxer_community::invite(&app, &viewer.id)
            .await
            .map_err(refusal)?,
    ))
}

/// «I joined»: the role keeper looks now instead of in a few minutes.
async fn joined(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_viewer(&app, &headers).await?;
    fluxer_community::sync_soon(&app);
    Ok(Json(json!({ "ok": true })))
}
