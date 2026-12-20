//! Chat commands in the creator's panel.

use super::{ApiError, ApiResult, require_permission};
use crate::app::App;
use crate::commands::{self, CommandsError};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::commands::{
    Command, MAX_ALIASES, MAX_COMMANDS, MAX_COOLDOWN_SECONDS, MAX_NAME_CHARS, MAX_RESPONSE_CHARS,
    VARIABLES,
};
use syrnyk_core::roles::Permission;

/// Commands are what the bot says, so they belong to whoever runs the bot.
const MANAGE: Permission = Permission::ManageBot;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/commands", get(list).put(save))
        .route("/api/v1/admin/commands/{name}/count", put(set_count))
}

impl From<CommandsError> for ApiError {
    fn from(error: CommandsError) -> Self {
        match error {
            CommandsError::Internal(error) => error.into(),
            CommandsError::Invalid(error) => Self::BadRequest(error.to_string()),
        }
    }
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    Ok(Json(json!({
        "commands": commands::list(&app).await?,
        "defaults": syrnyk_core::commands::defaults(),
        "counts": commands::counts(&app).await?,
        "variables": VARIABLES,
        "limits": {
            "commands": MAX_COMMANDS, "name": MAX_NAME_CHARS, "response": MAX_RESPONSE_CHARS,
            "aliases": MAX_ALIASES, "cooldown": MAX_COOLDOWN_SECONDS, "count": commands::MAX_COUNT,
        },
    })))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Vec<Command>>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let saved = commands::save(&app, &actor.display_name, body).await?;
    Ok(Json(json!({ "commands": saved })))
}

#[derive(Deserialize)]
struct Count {
    value: u64,
}

/// Sets the counter of one command, the number its `{count}` shows.
async fn set_count(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(body): Json<Count>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    if commands::set_count(&app, &actor.display_name, &name, body.value).await? {
        Ok(Json(json!({ "counts": commands::counts(&app).await? })))
    } else {
        Err(ApiError::NotFound)
    }
}
