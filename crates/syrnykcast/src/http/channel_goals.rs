//! Channel goals (requirement В-571): viewers read them, the owner sets them.

use super::{ApiError, ApiResult, require_owner};
use crate::app::App;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::channel_goals::ChannelGoal;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/channel-goals", get(goals))
        .route("/api/v1/admin/channel-goals", put(save))
}

/// The goals with their progress, an empty list when there are none, and whether the streamer
/// shows them above the chat too (`chat`, В-539).
pub(super) async fn goals(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({
        "goals": crate::channel_goals::views(&app).await?,
        "chat": app.site().chat_goals,
    })))
}

#[derive(Deserialize)]
struct GoalsBody {
    goals: Vec<ChannelGoal>,
}

/// Replaces the goals; an empty list ends them.
async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<GoalsBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let goals = crate::channel_goals::save(&app, &owner.display_name, body.goals)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(json!({ "goals": goals })))
}
