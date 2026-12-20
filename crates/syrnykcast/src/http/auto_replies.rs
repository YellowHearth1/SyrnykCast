//! Auto-replies and quotes of the bot in the creator's panel.

use super::{ApiError, ApiResult, require_permission};
use crate::app::App;
use crate::auto_replies::{self, AutoRepliesError};
use crate::quotes::{self, QuotesError};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::auto_replies::{
    AutoReply, MAX_COOLDOWN_SECONDS, MAX_NAME_CHARS, MAX_PHRASE_CHARS, MAX_PHRASES, MAX_REPLIES,
    MAX_RESPONSE_CHARS, MIN_PHRASE_CHARS, VARIABLES,
};
use syrnyk_core::roles::Permission;

/// What the bot says belongs to whoever runs the bot.
const MANAGE: Permission = Permission::ManageBot;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/auto-replies", get(list).put(save))
        .route("/api/v1/admin/quotes", get(quote_book).post(add_quote))
        .route("/api/v1/admin/quotes/{number}", delete(remove_quote))
}

impl From<AutoRepliesError> for ApiError {
    fn from(error: AutoRepliesError) -> Self {
        match error {
            AutoRepliesError::Internal(error) => error.into(),
            AutoRepliesError::Invalid(error) => Self::BadRequest(error.to_string()),
        }
    }
}

impl From<QuotesError> for ApiError {
    fn from(error: QuotesError) -> Self {
        match error {
            QuotesError::Internal(error) => error.into(),
            QuotesError::Unknown => Self::NotFound,
            refusal => Self::BadRequest(refusal.to_string()),
        }
    }
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    Ok(Json(json!({
        "auto_replies": auto_replies::list(&app).await?,
        "variables": VARIABLES,
        "limits": {
            "replies": MAX_REPLIES, "name": MAX_NAME_CHARS, "phrases": MAX_PHRASES,
            "phrase_min": MIN_PHRASE_CHARS, "phrase_max": MAX_PHRASE_CHARS,
            "response": MAX_RESPONSE_CHARS, "cooldown": MAX_COOLDOWN_SECONDS,
        },
    })))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Vec<AutoReply>>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let saved = auto_replies::save(&app, &actor.display_name, body).await?;
    Ok(Json(json!({ "auto_replies": saved })))
}

async fn quote_book(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    Ok(Json(json!({ "quotes": quotes::book(&app).await?.quotes })))
}

#[derive(Deserialize)]
struct NewQuote {
    text: String,
}

async fn add_quote(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<NewQuote>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let number = quotes::add(&app, &actor.display_name, &body.text).await?;
    Ok(Json(json!({ "number": number })))
}

async fn remove_quote(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(number): Path<u32>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    quotes::remove(&app, &actor.display_name, number).await?;
    Ok(Json(json!({ "removed": number })))
}
