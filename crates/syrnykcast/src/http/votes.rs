//! Routes of polls and predictions (В-473 and В-474): the current ones for
//! everybody, voting and betting for signed-in viewers, starting and ending for the streamer's team.

use super::{ApiError, ApiResult, current_viewer, require_permission, require_viewer};
use crate::app::App;
use crate::votes::{self, VoteError};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;
use syrnyk_core::votes::{PollDraft, PredictionDraft};

/// Polls and predictions are run by whoever may manage the channel's rewards.
const MANAGE: Permission = Permission::ManageRewards;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/votes", get(current))
        .route("/api/v1/votes/poll", post(start_poll))
        .route("/api/v1/votes/poll/vote", post(vote))
        .route("/api/v1/votes/poll/end", post(end_poll))
        .route("/api/v1/votes/prediction", post(start_prediction))
        .route("/api/v1/votes/prediction/bet", post(bet))
        .route("/api/v1/votes/prediction/lock", post(lock))
        .route("/api/v1/votes/prediction/resolve", post(resolve))
        .route("/api/v1/votes/prediction/cancel", post(cancel))
        .route("/api/v1/admin/votes-place", get(place).put(save_place))
}

impl From<VoteError> for ApiError {
    fn from(error: VoteError) -> Self {
        match error {
            VoteError::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// The running or just finished poll and prediction, with the viewer's own vote and bet.
async fn current(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = current_viewer(&app, &headers).await?;
    let (poll, prediction) = votes::current(&app, viewer.map(|viewer| viewer.id)).await?;
    let place = votes::place(&app).await?;
    Ok(Json(
        json!({ "poll": poll, "prediction": prediction, "place": place }),
    ))
}

async fn place(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<votes::Place>> {
    require_permission(&app, &headers, MANAGE).await?;
    Ok(Json(votes::place(&app).await?))
}

/// Where pages show the running poll and prediction (В-636).
async fn save_place(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(place): Json<votes::Place>,
) -> ApiResult<Json<votes::Place>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    votes::save_place(&app, &actor.display_name, place).await?;
    Ok(Json(place))
}

async fn start_poll(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(draft): Json<PollDraft>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    votes::start_poll(&app, &actor.display_name, draft).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct VoteBody {
    option: usize,
    /// Votes at once; the first is the free one while it is unused.
    #[serde(default = "one")]
    count: u32,
}

const fn one() -> u32 {
    1
}

async fn vote(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<VoteBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    votes::vote(&app, viewer.id, body.option, body.count).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn end_poll(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    votes::end_poll(&app).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn start_prediction(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(draft): Json<PredictionDraft>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    votes::start_prediction(&app, &actor.display_name, draft).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct BetBody {
    outcome: usize,
    amount: i64,
}

async fn bet(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<BetBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    if let Some(reason) = crate::moderation::block_reason(&app, &viewer.id).await? {
        return Err(ApiError::BadRequest(reason.to_string()));
    }
    votes::bet(&app, viewer.id, body.outcome, body.amount).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn lock(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    votes::lock_prediction(&app).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ResolveBody {
    winner: usize,
}

async fn resolve(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<ResolveBody>,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    votes::resolve(&app, body.winner).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn cancel(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    votes::cancel(&app).await?;
    Ok(Json(json!({ "ok": true })))
}
