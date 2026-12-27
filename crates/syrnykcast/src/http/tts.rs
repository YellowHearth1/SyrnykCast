//! Chat read aloud for the streamer (requirement В-640, `crate::tts`).

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_permission};
use crate::app::App;
use crate::tts::{self, TtsSettings};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

const MINUTE_MS: u64 = 60_000;
use syrnyk_core::roles::Permission;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/tts", get(public_settings))
        .route("/api/v1/admin/tts", get(admin_settings).put(save))
        .route("/api/v1/mod/tts/skip", post(skip))
        .route("/api/v1/tts/voices", get(server_voices))
        .route("/api/v1/tts/speech/{id}", get(speech))
}

/// The server's own voices (Piper), when the owner installed the program and some voices.
async fn server_voices(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let data_dir = app.config.data_dir.clone();
    let voices = tokio::task::spawn_blocking(move || {
        if crate::piper::program(&data_dir).is_some() {
            crate::piper::voices(&data_dir)
        } else {
            Vec::new()
        }
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    Ok(Json(json!({ "voices": voices })))
}

#[derive(serde::Deserialize)]
struct SpeechQuery {
    voice: String,
}

/// A message the reading pages got lately, read by a server voice, as a WAV file.
async fn speech(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<SpeechQuery>,
) -> ApiResult<Response> {
    limit(
        &app,
        "tts_speech",
        client_ip(&app, &headers, peer.0),
        120,
        MINUTE_MS,
    )?;
    if !tts::settings(&app).await?.enabled {
        return Err(ApiError::NotFound);
    }
    let wav = crate::piper::speak(&app, &id, &query.voice)
        .await
        .map_err(|error| match error {
            crate::piper::PiperError::Unknown => ApiError::NotFound,
            crate::piper::PiperError::Busy => ApiError::TooMany,
            other => ApiError::BadRequest(other.to_string()),
        })?;
    Ok((
        [
            (header::CONTENT_TYPE, "audio/wav"),
            (header::CACHE_CONTROL, "private, max-age=600"),
        ],
        axum::body::Body::from(wav),
    )
        .into_response())
}

/// What the reading page needs: whether reading is on, and whether viewers' pages read too. The
/// pages read only what the server sends.
async fn public_settings(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let settings = tts::settings(&app).await?;
    Ok(Json(
        json!({ "enabled": settings.enabled, "viewers": settings.viewers }),
    ))
}

async fn admin_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<TtsSettings>> {
    require_owner(&app, &headers).await?;
    Ok(Json(tts::settings(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(settings): Json<TtsSettings>,
) -> ApiResult<Json<TtsSettings>> {
    let owner = require_owner(&app, &headers).await?;
    tts::save_settings(&app, &owner.display_name, &settings)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(settings))
}

async fn skip(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    tts::skip(&app, &actor.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}
