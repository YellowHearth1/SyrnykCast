//! Bot timers in the creator's panel.

use super::{ApiError, ApiResult, require_permission};
use crate::app::App;
use crate::timers::{self, TimersError};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;
use syrnyk_core::timers::{
    MAX_INTERVAL_MINUTES, MAX_MIN_MESSAGES, MAX_NAME_CHARS, MAX_TEXT_CHARS, MAX_TIMERS,
    MIN_INTERVAL_MINUTES, Timer, VARIABLES,
};

/// Timers are what the bot says, so they belong to whoever runs the bot.
const MANAGE: Permission = Permission::ManageBot;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/timers", get(list).put(save))
        .route("/api/v1/admin/timers/send", post(send))
}

impl From<TimersError> for ApiError {
    fn from(error: TimersError) -> Self {
        match error {
            TimersError::Internal(error) => error.into(),
            TimersError::Invalid(error) => Self::BadRequest(error.to_string()),
            TimersError::Unknown => Self::NotFound,
        }
    }
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    Ok(Json(json!({
        "timers": timers::list(&app).await?,
        "variables": VARIABLES,
        "limits": {
            "timers": MAX_TIMERS, "name": MAX_NAME_CHARS, "text": MAX_TEXT_CHARS,
            "min_interval": MIN_INTERVAL_MINUTES, "max_interval": MAX_INTERVAL_MINUTES,
            "messages": MAX_MIN_MESSAGES,
        },
    })))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Vec<Timer>>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let saved = timers::save(&app, &actor.display_name, body).await?;
    Ok(Json(json!({ "timers": saved })))
}

#[derive(Deserialize)]
struct SendBody {
    name: String,
}

async fn send(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<SendBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let sent = timers::send_now(&app, &actor.display_name, &body.name).await?;
    Ok(Json(json!({ "sent": sent })))
}
