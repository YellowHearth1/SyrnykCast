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
    Router::new().route(
        "/api/v1/admin/privatbank",
        get(state).put(connect).delete(disconnect),
    )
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
