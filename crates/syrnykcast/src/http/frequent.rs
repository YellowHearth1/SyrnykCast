//! The items a person uses most in each menu of the chat (В-638). Commands, rewards and stickers
//! are counted where they are used; emoji are counted when the person picks them in the emoji menu,
//! because a message's text does not say which of its characters came from the menu.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_viewer};
use crate::app::App;
use crate::menu_usage::{self, Kind};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::sync::Arc;

const MINUTE_MS: u64 = 60_000;
/// Emoji picks counted per address per minute: more than anybody clicks.
const PICKS_PER_MINUTE: usize = 120;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/me/frequent", get(list).post(pick))
}

/// `{ "command": [...], "reward": [...], "emote": [...], "sticker": [...] }`, most used first.
async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let mut answer = Map::new();
    for kind in Kind::ALL {
        answer.insert(
            kind.as_str().to_owned(),
            json!(menu_usage::frequent(&app, &viewer.id, kind).await?),
        );
    }
    Ok(Json(Value::Object(answer)))
}

#[derive(Deserialize)]
struct PickBody {
    kind: String,
    item: String,
}

async fn pick(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<PickBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "menu_pick",
        client_ip(&app, &headers, peer.0),
        PICKS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    if body.kind != Kind::Emote.as_str() {
        return Err(ApiError::BadRequest(
            "Так рахуються лише емоджі; решту сайт рахує сам.".into(),
        ));
    }
    if body.item.is_empty() || body.item.chars().count() > menu_usage::MAX_ITEM_CHARS {
        return Err(ApiError::BadRequest("Задовга назва емоджі.".into()));
    }
    menu_usage::try_record(
        &app,
        &viewer.id,
        Kind::Emote,
        &body.item,
        syrnyk_bridge::now_ms(),
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}
