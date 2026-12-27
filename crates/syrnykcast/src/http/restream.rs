//! Routes of «Forwarding to Twitch, YouTube and other services» (requirement В-483): the owner's choice, the
//! stream keys and what the forwarders are doing. Keys only go in; the panel sees their ends.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner};
use crate::app::App;
use crate::restreaming::{self, Destination, Forwarding, Other, is_plausible_key};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/restream", get(overview).put(save))
        .route("/api/v1/admin/restream/key", put(set_key))
        .route("/api/v1/admin/restream/fetch-key", post(fetch_key))
        .route("/api/v1/admin/restream/bandwidth-test", put(bandwidth_test))
        .route("/api/v1/admin/restream/others", post(save_other))
        .route(
            "/api/v1/admin/restream/others/{id}",
            axum::routing::delete(remove_other),
        )
}

async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(restreaming::view(&app).await?)?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Forwarding>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !body.is_valid() {
        return Err(ApiError::BadRequest(
            "Невідомий сервер платформи, висота поза списком або звук поза межами 96–320 кбіт/с."
                .into(),
        ));
    }
    restreaming::save(&app, &body).await?;
    app.audit(&owner.display_name, "restream_settings", "", "")
        .await?;
    Ok(Json(serde_json::to_value(restreaming::view(&app).await?)?))
}

#[derive(Deserialize)]
struct KeyBody {
    destination: Destination,
    /// Empty forgets the key.
    key: String,
}

async fn set_key(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<KeyBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let key = body.key.trim();
    if !key.is_empty() && !is_plausible_key(key) {
        return Err(ApiError::BadRequest(
            "Це не схоже на ключ етеру: ключ складається з латинських літер, цифр, «-» і «_». Скопіюйте його ще раз кнопкою «Копіювати» на платформі.".into(),
        ));
    }
    restreaming::set_key(&app, body.destination, key).await?;
    let action = if key.is_empty() {
        "restream_key_removed"
    } else {
        "restream_key_saved"
    };
    let target = serde_json::to_value(body.destination)?
        .as_str()
        .unwrap_or_default()
        .to_owned();
    app.audit(&owner.display_name, action, &target, "").await?;
    Ok(Json(serde_json::to_value(restreaming::view(&app).await?)?))
}

#[derive(Deserialize)]
struct TestBody {
    on: bool,
}

/// Twitch's connection test without going live (`?bandwidthtest=true` on the key).
async fn bandwidth_test(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<TestBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !restreaming::set_bandwidth_test(&app, body.on).await? {
        return Err(ApiError::BadRequest(
            "Спершу збережіть ключ етеру Twitch.".into(),
        ));
    }
    let action = if body.on {
        "restream_bandwidth_test_on"
    } else {
        "restream_bandwidth_test_off"
    };
    app.audit(&owner.display_name, action, "twitch", "").await?;
    Ok(Json(serde_json::to_value(restreaming::view(&app).await?)?))
}

#[derive(Deserialize)]
struct FetchBody {
    destination: Destination,
}

async fn fetch_key(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<FetchBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    // Each attempt asks the platform; YouTube counts it against the daily quota.
    limit(
        &app,
        "restream_key",
        client_ip(&app, &headers, peer.0),
        6,
        60_000,
    )?;
    match restreaming::fetch_key(&app, body.destination).await? {
        Ok(label) => {
            let target = serde_json::to_value(body.destination)?
                .as_str()
                .unwrap_or_default()
                .to_owned();
            app.audit(&owner.display_name, "restream_key_fetched", &target, "")
                .await?;
            let view = restreaming::view(&app).await?;
            Ok(Json(json!({ "label": label, "view": view })))
        }
        Err(refused) => Err(ApiError::BadRequest(refused.0)),
    }
}

#[derive(Deserialize)]
struct OtherBody {
    #[serde(flatten)]
    other: Other,
    /// A new key; empty keeps the stored one.
    #[serde(default)]
    key: String,
}

/// Adds another service or changes one.
async fn save_other(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<OtherBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let name = body.other.name.clone();
    restreaming::save_other(&app, body.other, &body.key)
        .await?
        .map_err(|refused| ApiError::BadRequest(refused.to_string()))?;
    app.audit(&owner.display_name, "restream_other_saved", &name, "")
        .await?;
    Ok(Json(serde_json::to_value(restreaming::view(&app).await?)?))
}

async fn remove_other(
    State(app): State<Arc<App>>,
    Path(id): Path<u32>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !restreaming::remove_other(&app, id).await? {
        return Err(ApiError::NotFound);
    }
    app.audit(
        &owner.display_name,
        "restream_other_removed",
        &id.to_string(),
        "",
    )
    .await?;
    Ok(Json(serde_json::to_value(restreaming::view(&app).await?)?))
}
