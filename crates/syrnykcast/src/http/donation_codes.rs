//! Routes of what a viewer chooses for a jar top-up (В-578, В-629): the window of choices for
//! everybody, a video's code for signed-in viewers, the settings and the list of sounds for the
//! owner.

use super::{
    ApiError, ApiResult, Peer, client_ip, current_viewer, limit, require_owner, require_viewer,
};
use crate::app::App;
use crate::donation_codes::{self as codes, ChoiceError};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::alerts::{AlertKind, Sound};
use syrnyk_core::donation_codes::{COMMENT_CHARS, ChoiceSettings, MAX_SOUNDS};

const MINUTE_MS: u64 = 60_000;
/// Longest comment the check in the panel reads.
const MAX_TRIED_CHARS: usize = 1_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/jar/choices", get(offer))
        .route("/api/v1/jar/video", post(choose_video))
        .route(
            "/api/v1/admin/jar/choices",
            get(settings).put(save_settings),
        )
        .route("/api/v1/admin/jar/sounds", post(add_sound))
        .route("/api/v1/admin/jar/sounds/{code}", delete(remove_sound))
        .route("/api/v1/admin/jar/check", post(try_comment))
}

impl From<ChoiceError> for ApiError {
    fn from(error: ChoiceError) -> Self {
        match error {
            ChoiceError::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// What can be chosen now, with the codes. Open to everybody: the codes of GIFs, sounds and answers
/// are the same for all, and a video's code is given to its own viewer only.
async fn offer(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "jar_choices",
        client_ip(&app, &headers, peer.0),
        60,
        MINUTE_MS,
    )?;
    let offer = codes::offer(&app).await?.ok_or(ApiError::NotFound)?;
    let mut answer = serde_json::to_value(offer)?;
    if let Some(object) = answer.as_object_mut() {
        let viewer = current_viewer(&app, &headers).await?;
        object.insert("signed_in".into(), json!(viewer.is_some()));
    }
    Ok(Json(answer))
}

#[derive(Deserialize)]
struct Piece {
    url: String,
    start_s: i64,
    end_s: i64,
}

/// A code for a piece of a YouTube video.
async fn choose_video(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Piece>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "jar_video",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let code = codes::choose_video(&app, &viewer, &body.url, body.start_s, body.end_s).await?;
    Ok(Json(serde_json::to_value(code)?))
}

/// The settings with everything the panel needs to say what is missing.
async fn settings(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    panel(&app).await
}

async fn panel(app: &App) -> ApiResult<Json<Value>> {
    let settings = codes::settings(app).await?;
    let (gifs, sounds) = codes::library(app).await?;
    let page = crate::monobank::jar_page(app);
    let requests = crate::media_requests::settings(app).await?;
    // A GIF and a sound show in the «Підтримка» alert, so it has to be on.
    let alert = crate::alerts::settings(app)
        .await?
        .kinds
        .remove(&AlertKind::Support)
        .map(|style| json!({ "on": style.enabled, "least": style.min_count, "volume": style.volume }));
    Ok(Json(json!({
        "settings": settings,
        "gifs": gifs,
        "sounds": sounds,
        "max_sounds": MAX_SOUNDS,
        "comment_chars": COMMENT_CHARS,
        "last": codes::last(app).await?,
        "jar": {
            "connected": crate::monobank::status(app).is_some(),
            "hryvnias": page.is_some(),
            // The address monobank gave; without it the streamer pastes one.
            "url": page.and_then(|page| page.url),
        },
        "alert": alert,
        "requests_enabled": requests.enabled,
        "free_site": app.site().free_site,
        "open": codes::jar(app).await?.is_some(),
    })))
}

async fn save_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<ChoiceSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    codes::save_settings(&app, &owner.display_name, body).await?;
    panel(&app).await
}

#[derive(Deserialize)]
struct NewSound {
    title: String,
    sound: Sound,
}

async fn add_sound(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<NewSound>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let added = codes::add_sound(&app, &owner.display_name, &body.title, body.sound).await?;
    Ok(Json(serde_json::to_value(added)?))
}

async fn remove_sound(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if codes::remove_sound(&app, &owner.display_name, code).await? {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError::NotFound)
    }
}

#[derive(Deserialize)]
struct Tried {
    comment: String,
    sum: u32,
}

/// What a comment with this sum would start; nothing is started.
async fn try_comment(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Tried>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    if body.comment.chars().count() > MAX_TRIED_CHARS {
        return Err(ApiError::BadRequest("Коментар задовгий.".into()));
    }
    let (text, outcomes) = codes::try_comment(&app, &body.comment, body.sum).await?;
    Ok(Json(json!({ "text": text, "outcomes": outcomes })))
}
