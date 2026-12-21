//! A Twitch or YouTube chat account tied to the signed-in person with a code (`chat_link`):
//! `POST /api/v1/me/chat-link` gives the code, `GET` says which chats are tied, and `DELETE` with
//! `{"platform": "youtube"}` unties them.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_viewer};
use crate::app::App;
use crate::chat_link;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::chat::Platform;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route(
        "/api/v1/me/chat-link",
        get(linked).post(issue).delete(unlink),
    )
}

async fn linked(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let linked: Vec<Value> = chat_link::linked(&app, &viewer.id)
        .await?
        .into_iter()
        .map(|(platform, count)| json!({ "platform": platform, "accounts": count }))
        .collect();
    Ok(Json(json!({ "linked": linked })))
}

async fn issue(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "chat-link",
        client_ip(&app, &headers, peer.0),
        10,
        60 * 60_000,
    )?;
    let code = chat_link::issue(&app, &viewer.id)?;
    Ok(Json(json!({
        "code": code,
        "command": format!("!код {code}"),
        "minutes": chat_link::LIFETIME_MS / 60_000,
    })))
}

#[derive(Deserialize)]
struct UnlinkBody {
    platform: String,
}

async fn unlink(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<UnlinkBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let platform = match body.platform.as_str() {
        "twitch" => Platform::Twitch,
        "youtube" => Platform::YouTube,
        _ => {
            return Err(ApiError::BadRequest(
                "Відв'язати можна Twitch або YouTube.".into(),
            ));
        }
    };
    chat_link::unlink(&app, &viewer.id, platform).await?;
    Ok(Json(json!({ "ok": true })))
}
