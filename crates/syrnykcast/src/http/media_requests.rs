//! Routes of video and music requests: the public queue, a
//! viewer's minutes and orders, the staff's skip and remove, the streamer's settings, and the
//! request player in OBS, which proves itself with its own secret key.

use super::{
    ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_permission, require_viewer,
};
use crate::app::App;
use crate::media_requests::{self as requests, Ending, Refusal};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::media_requests::RequestSettings;
use syrnyk_core::roles::Permission;

const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/requests", get(public_queue))
        .route("/api/v1/requests/preview", post(preview))
        .route("/api/v1/me/requests", get(mine).post(order))
        .route("/api/v1/me/requests/time", post(buy_time))
        .route("/api/v1/me/requests/instant", post(order_instant))
        .route("/api/v1/mod/requests/{id}/skip", post(skip))
        .route("/api/v1/mod/requests/{id}/remove", post(remove))
        .route("/api/v1/admin/requests", get(settings).put(save_settings))
        .route("/api/v1/admin/requests/player-key", post(rotate_key))
        .route("/api/v1/requests/player/next", post(player_next))
        .route("/api/v1/requests/player/report", post(player_report))
}

impl From<Refusal> for ApiError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// What everybody sees: whether requests are open and the queue.
async fn public_queue(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let settings = requests::settings(&app).await?;
    Ok(Json(json!({
        "enabled": settings.enabled,
        "queue": requests::queue(&app).await?,
    })))
}

/// A signed-in viewer's minutes and the prices.
async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let settings = requests::settings(&app).await?;
    let currency = crate::wallet::settings(&app).await?;
    let time = requests::time_left(&app, viewer.id.clone()).await?;
    Ok(Json(json!({
        "enabled": settings.enabled,
        // A free site counts no minutes and sells none (requirement В-588).
        "free": app.site().free_site,
        "only_live": settings.only_live,
        "live": crate::lifecycle::public_status(&app).live,
        "time": time,
        "block_minutes": settings.block_minutes,
        "block_price": currency.amount(settings.block_price),
        "balance": currency.amount(crate::wallet::balance(&app, viewer.id).await?),
        "max_blocks": requests::MAX_BLOCKS,
    })))
}

#[derive(Deserialize)]
struct Link {
    url: String,
}

/// What YouTube says about a link, before the viewer chooses the fragment.
async fn preview(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Link>,
) -> ApiResult<Json<Value>> {
    require_viewer(&app, &headers).await?;
    limit(
        &app,
        "request_preview",
        client_ip(&app, &headers, peer.0),
        30,
        MINUTE_MS,
    )?;
    Ok(Json(serde_json::to_value(
        requests::preview(&app, &body.url).await?,
    )?))
}

#[derive(Deserialize)]
struct Order {
    url: String,
    start_s: i64,
    end_s: i64,
}

async fn order(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Order>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "request_order",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let item = requests::order(&app, &viewer, &body.url, body.start_s, body.end_s).await?;
    Ok(Json(serde_json::to_value(item)?))
}

/// Instant playback paid with points (В-503).
async fn order_instant(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Order>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "request_instant",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let item = requests::order_instant(&app, &viewer, &body.url, body.start_s, body.end_s).await?;
    let points = crate::rewards::points_settings_plain(&app).await?;
    let balance = crate::rewards::balance(&app, &viewer.id).await?;
    Ok(Json(json!({
        "item": item,
        "points": { "balance": balance, "text": points.amount(balance) },
    })))
}

#[derive(Deserialize)]
struct Blocks {
    blocks: u32,
}

async fn buy_time(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Blocks>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let time = requests::buy_time(&app, viewer.id, body.blocks).await?;
    Ok(Json(json!({ "time": time })))
}

async fn moderate(
    app: &App,
    headers: &HeaderMap,
    id: String,
    ending: Ending,
) -> ApiResult<Json<Value>> {
    let staff = require_permission(app, headers, Permission::DeleteMessages).await?;
    let action = if ending == Ending::Removed {
        "request_removed"
    } else {
        "request_skipped"
    };
    if !requests::end(app, id.clone(), ending, 0).await? {
        return Err(ApiError::NotFound);
    }
    app.audit(&staff.display_name, action, &id, "").await?;
    Ok(Json(json!({ "ok": true })))
}

async fn skip(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    moderate(&app, &headers, id, Ending::Skipped).await
}

async fn remove(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    moderate(&app, &headers, id, Ending::Removed).await
}

/// The streamer's settings and the player's address for OBS.
async fn settings(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let key = requests::player_key(&app).await?;
    Ok(Json(json!({
        "settings": requests::settings(&app).await?,
        "player_url": app.config.absolute(&format!("/requests/player?key={key}")),
        // Safeguards for instant playback: it needs the player and the points.
        "player_online": requests::player_online(&app, syrnyk_bridge::now_ms()).await?,
        "points_enabled": crate::rewards::points_settings_plain(&app).await?.enabled,
    })))
}

async fn save_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<RequestSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = requests::save_settings(&app, body).await?;
    app.audit(&owner.display_name, "requests.settings", "", "")
        .await?;
    Ok(Json(serde_json::to_value(saved)?))
}

/// A new address for the player; the old one stops working.
async fn rotate_key(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let key = requests::rotate_player_key(&app).await?;
    app.audit(&owner.display_name, "requests.player_key", "", "")
        .await?;
    Ok(Json(json!({
        "player_url": app.config.absolute(&format!("/requests/player?key={key}")),
    })))
}

#[derive(Deserialize)]
struct PlayerKey {
    key: String,
}

async fn check_player(app: &App, key: &str) -> ApiResult<()> {
    if requests::player_allowed(app, key).await? {
        Ok(())
    } else {
        Err(ApiError::Forbidden)
    }
}

/// The request to play now, for the player in OBS.
async fn player_next(
    State(app): State<Arc<App>>,
    Json(body): Json<PlayerKey>,
) -> ApiResult<Json<Value>> {
    check_player(&app, &body.key).await?;
    requests::player_heard(&app);
    Ok(Json(
        json!({ "item": requests::next_for_player(&app).await? }),
    ))
}

#[derive(Deserialize)]
struct Report {
    key: String,
    id: String,
    ending: Ending,
    #[serde(default)]
    played_s: i64,
}

/// The player says how a request ended; only `ended` and `failed` are its to say.
async fn player_report(
    State(app): State<Arc<App>>,
    Json(body): Json<Report>,
) -> ApiResult<Json<Value>> {
    check_player(&app, &body.key).await?;
    if !matches!(body.ending, Ending::Ended | Ending::Failed) {
        return Err(ApiError::Forbidden);
    }
    requests::player_heard(&app);
    requests::end(&app, body.id, body.ending, body.played_s).await?;
    Ok(Json(
        json!({ "item": requests::next_for_player(&app).await? }),
    ))
}
