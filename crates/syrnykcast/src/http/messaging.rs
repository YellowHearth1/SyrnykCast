//! Lystuvalka relay on the site, slice 3: the owner's switch and limits, mailboxes of devices,
//! and sealed envelopes in and out. While the owner keeps messaging off, every route but the
//! owner's settings answers «not found», as if the relay were not there.

use super::{ApiError, ApiResult, require_owner, require_viewer};
use crate::app::App;
use crate::msg_relay::{self, Refusal};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::mailbox::{self, Settings};

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/api/v1/admin/messaging",
            get(read_settings).put(write_settings),
        )
        .route("/api/v1/msg/mailboxes", get(list).post(create))
        .route("/api/v1/msg/mailboxes/{id}", axum::routing::delete(remove))
        .route(
            "/api/v1/msg/mailboxes/{id}/envelopes",
            get(fetch).post(deposit),
        )
        .route("/api/v1/msg/mailboxes/{id}/ack", post(confirm))
}

impl From<Refusal> for ApiError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NoMailbox => Self::NotFound,
            Refusal::TooMany => Self::TooMany,
            Refusal::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

fn limits() -> Value {
    json!({
        "retention_days": [mailbox::MIN_RETENTION_DAYS, mailbox::MAX_RETENTION_DAYS],
        "quota_mib": [1, mailbox::MAX_QUOTA_MIB],
        "quota_envelopes": [1, mailbox::MAX_QUOTA_ENVELOPES],
    })
}

async fn read_settings(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let settings = msg_relay::settings(&app).await?;
    Ok(Json(json!({ "settings": settings, "limits": limits() })))
}

async fn write_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(settings): Json<Settings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let settings = msg_relay::save_settings(&app, &owner.id, settings).await?;
    Ok(Json(json!({ "settings": settings, "limits": limits() })))
}

/// The signed-in person, when the owner has switched messaging on.
async fn member(app: &App, headers: &HeaderMap) -> ApiResult<String> {
    let viewer = require_viewer(app, headers).await?;
    if msg_relay::settings(app).await?.enabled {
        Ok(viewer.id)
    } else {
        Err(ApiError::NotFound)
    }
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let person = member(&app, &headers).await?;
    let settings = msg_relay::settings(&app).await?;
    Ok(Json(json!({
        "mailboxes": msg_relay::list(&app, person).await?,
        "limit": mailbox::MAX_MAILBOXES_PER_PERSON,
        "retention_days": settings.retention_days,
    })))
}

async fn create(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let person = member(&app, &headers).await?;
    let id = msg_relay::create(&app, person).await?;
    Ok(Json(json!({ "id": id })))
}

async fn remove(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let person = member(&app, &headers).await?;
    if msg_relay::remove(&app, person, id).await? {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError::NotFound)
    }
}

/// The body is the envelope's own bytes: base64 in JSON would not fit the largest envelope into
/// the site's request limit.
async fn deposit(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let sender = member(&app, &headers).await?;
    msg_relay::deposit(&app, &sender, id, body.to_vec()).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn fetch(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let person = member(&app, &headers).await?;
    let envelopes: Vec<Value> = msg_relay::fetch(&app, person, id)
        .await?
        .into_iter()
        .map(|stored| {
            json!({
                "id": stored.id,
                "envelope": STANDARD.encode(&stored.data),
                "received_at": stored.received_at,
            })
        })
        .collect();
    Ok(Json(json!({ "envelopes": envelopes })))
}

#[derive(Deserialize)]
struct Confirmed {
    ids: Vec<i64>,
}

async fn confirm(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<Confirmed>,
) -> ApiResult<Json<Value>> {
    let person = member(&app, &headers).await?;
    let deleted = msg_relay::confirm(&app, person, id, body.ids).await?;
    Ok(Json(json!({ "deleted": deleted })))
}
