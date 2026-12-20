//! Routes of notifications about the stream: the public key browsers and apps subscribe with, a
//! follower's browsers (requirement В-422), apps through UnifiedPush (В-456), and the streamer's
//! switches and test notice.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_viewer};
use crate::app::App;
use crate::push::{self, NewSubscription, PushError, PushSettings};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const MINUTE_MS: u64 = 60_000;
/// Turning notifications on and off per address per minute: a few devices, a few retries.
const CHANGES_PER_MINUTE: usize = 20;
/// Test notices per address per minute.
const TESTS_PER_MINUTE: usize = 5;
/// App subscriptions per address per hour: each sends a confirmation to an address the app gave,
/// so a stranger cannot make the site post to many addresses.
const APP_SUBSCRIPTIONS_PER_HOUR: usize = 10;
const HOUR_MS: u64 = 3_600_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/push", get(public_key))
        .route("/api/v1/me/push", post(subscribe).delete(unsubscribe))
        .route(
            "/api/v1/push/app",
            post(subscribe_app).delete(unsubscribe_app),
        )
        .route("/api/v1/push/app/confirm", post(confirm_app))
        .route("/api/v1/admin/push", get(overview).put(save))
        .route("/api/v1/admin/push/test", post(test))
}

impl From<PushError> for ApiError {
    fn from(error: PushError) -> Self {
        match error {
            PushError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// Whether notifications are on for browsers and apps, and the key to subscribe with.
async fn public_key(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let settings = push::settings(&app).await?;
    if !settings.enabled {
        return Ok(Json(json!({ "enabled": false, "apps": false })));
    }
    Ok(Json(json!({
        "enabled": true,
        "apps": settings.apps,
        "key": push::public_key(&app).await?,
    })))
}

/// An app's UnifiedPush address: no sign-in, a confirmation code goes to the address.
async fn subscribe_app(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<NewSubscription>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "push_app",
        client_ip(&app, &headers, peer.0),
        APP_SUBSCRIPTIONS_PER_HOUR,
        HOUR_MS,
    )?;
    push::app::subscribe(&app, body).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Confirmation {
    endpoint: String,
    code: String,
}

async fn confirm_app(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Confirmation>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "push_app_confirm",
        client_ip(&app, &headers, peer.0),
        CHANGES_PER_MINUTE,
        MINUTE_MS,
    )?;
    push::app::confirm(&app, &body.endpoint, &body.code).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn unsubscribe_app(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Endpoint>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "push_app_confirm",
        client_ip(&app, &headers, peer.0),
        CHANGES_PER_MINUTE,
        MINUTE_MS,
    )?;
    push::app::unsubscribe(&app, &body.endpoint).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn subscribe(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<NewSubscription>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "push",
        client_ip(&app, &headers, peer.0),
        CHANGES_PER_MINUTE,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    push::subscribe(&app, &viewer.id, body).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Endpoint {
    endpoint: String,
}

async fn unsubscribe(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Endpoint>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "push",
        client_ip(&app, &headers, peer.0),
        CHANGES_PER_MINUTE,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    push::unsubscribe(&app, &viewer.id, &body.endpoint).await?;
    Ok(Json(json!({ "ok": true })))
}

/// The switch, how many browsers wait for the next stream, and how the last sending went.
async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({
        "settings": push::settings(&app).await?,
        "browsers": push::browsers(&app).await?,
        "apps": push::app::count(&app).await?,
        "report": push::last_report(&app).await?,
    })))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<PushSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    push::save_settings(&app, body).await?;
    app.audit(&owner.display_name, "push_settings", "", "")
        .await?;
    Ok(Json(serde_json::to_value(body)?))
}

/// Sends a test notice to the streamer's own browsers.
async fn test(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "push_test",
        client_ip(&app, &headers, peer.0),
        TESTS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let owner = require_owner(&app, &headers).await?;
    let report = push::send_test(&app, &owner.id).await?;
    if report.sent + report.failed + report.removed == 0 {
        return Err(ApiError::BadRequest(
            "У вашому браузері сповіщення не ввімкнено: відкрийте сторінку етеру, натисніть «Стежити», потім дзвоник.".into(),
        ));
    }
    Ok(Json(serde_json::to_value(report)?))
}
