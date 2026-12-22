//! The owner's routes of the ПриватБанк sole-trader account (requirement В-628, `crate::privatbank`).

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner};
use crate::app::App;
use crate::privatbank::{self, PrivatError};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/api/v1/admin/privatbank",
            get(state).put(connect).delete(disconnect),
        )
        .route(
            "/api/v1/admin/privat-envelope",
            get(envelope).put(save_envelope).delete(remove_envelope),
        )
}

async fn envelope(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(
        crate::privat_envelope::load(&app).await?,
    )?))
}

#[derive(Deserialize)]
struct EnvelopeBody {
    #[serde(default)]
    title: String,
    url: String,
    #[serde(default)]
    raised: Option<i64>,
    #[serde(default)]
    goal: Option<i64>,
}

/// Saves the envelope: its title, link and, if the streamer wishes, the sums they update by hand.
async fn save_envelope(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<EnvelopeBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let envelope =
        crate::privat_envelope::Envelope::new(&body.title, &body.url, body.raised, body.goal)
            .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    crate::privat_envelope::save(&app, &owner.display_name, &envelope).await?;
    Ok(Json(serde_json::to_value(envelope)?))
}

async fn remove_envelope(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::privat_envelope::remove(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn state(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(privatbank::status(&app))?))
}

#[derive(Deserialize)]
struct Setup {
    /// Empty keeps the saved token.
    #[serde(default)]
    token: String,
    account: String,
    #[serde(default)]
    every_transfer: bool,
    #[serde(default)]
    show_purpose: bool,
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
        "privatbank",
        client_ip(&app, &headers, peer.0),
        20,
        10 * 60_000,
    )?;
    let status = privatbank::connect(
        &app,
        &body.token,
        &body.account,
        body.every_transfer,
        body.show_purpose,
        &owner.display_name,
    )
    .await
    .map_err(|error| match error {
        PrivatError::App(error) => ApiError::from(error),
        other => ApiError::BadRequest(other.to_string()),
    })?;
    Ok(Json(serde_json::to_value(status)?))
}

async fn disconnect(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    privatbank::disconnect(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}
