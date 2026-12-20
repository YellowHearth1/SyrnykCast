//! «Друзі каналу» (В-127…В-129): the list in the panel, and adding a person straight from chat by
//! the account id the platform gave.

use super::{ApiError, ApiResult, require_permission};
use crate::app::App;
use crate::channel_friends::{self, FriendsError};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::chat::Platform;
use syrnyk_core::friends::{self, Friend};
use syrnyk_core::roles::Permission;

/// The card is something the channel says, so it belongs to whoever runs the bot.
const MANAGE: Permission = Permission::ManageBot;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/channel-friends", get(list).put(save))
        .route("/api/v1/mod/channel-friends", post(add))
}

impl From<FriendsError> for ApiError {
    fn from(error: FriendsError) -> Self {
        match error {
            FriendsError::App(error) => error.into(),
            FriendsError::Invalid(error) => Self::BadRequest(error.to_string()),
        }
    }
}

fn answer(list: Vec<Friend>) -> Json<Value> {
    Json(json!({
        "friends": list,
        "limits": {
            "friends": friends::MAX_FRIENDS, "name": friends::MAX_NAME_CHARS,
            "description": friends::MAX_DESCRIPTION_CHARS, "links": friends::MAX_LINKS,
        },
    }))
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    Ok(answer(channel_friends::list(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Vec<Friend>>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    Ok(answer(
        channel_friends::save(&app, &actor.display_name, body).await?,
    ))
}

#[derive(Deserialize)]
struct FromChat {
    platform: Platform,
    platform_user_id: String,
    display_name: String,
}

async fn add(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<FromChat>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let list = channel_friends::add(
        &app,
        &actor.display_name,
        body.platform,
        body.platform_user_id,
        body.display_name,
    )
    .await?;
    Ok(answer(list))
}
