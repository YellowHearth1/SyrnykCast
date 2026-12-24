//! Everything the cards under the stream read when a page draws them first (В-486, fewer
//! requests): one answer in place of nine. Each part is exactly what its own address answers, so a
//! card that redraws later (a goal moved, a donation came) asks its own address as before.

use super::ApiResult;
use crate::app::App;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/about", get(about))
}

async fn about(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let state = || State(Arc::clone(&app));
    Ok(Json(json!({
        "order": super::about_order::order(state()).await?.0,
        "support_banner": super::cinema::support_banner(state()).await?.0,
        "own_site": super::cinema::own_site(state()).await?.0,
        "latest": super::latest::shown(state()).await?.0,
        "qr": super::pages::qr_codes(state()).await.0,
        "subscribers": super::subscriptions::subscribers(state()).await?.0,
        "board": super::admin::donatello_board(state()).await?.0,
        "channel_goals": super::channel_goals::goals(state()).await?.0,
        "goal": super::stickers::goal(state()).await?.0,
    })))
}
