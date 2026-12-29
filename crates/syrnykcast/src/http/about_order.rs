//! The order of the cards under the stream (requirement В-575, `crate::about_order`).

use super::{ApiResult, require_owner};
use crate::about_order::{self, AboutOrder, Tile};
use crate::app::App;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/about-order", get(order))
        .route("/api/v1/admin/about-order", put(save))
}

pub(super) async fn order(State(app): State<Arc<App>>) -> ApiResult<Json<AboutOrder>> {
    Ok(Json(about_order::load(&app).await?))
}

/// The plain list sends only the order; the free grid sends the tiles too.
#[derive(Deserialize)]
struct Placed {
    order: Vec<String>,
    #[serde(default)]
    tiles: Option<BTreeMap<String, Tile>>,
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Placed>,
) -> ApiResult<Json<AboutOrder>> {
    let owner = require_owner(&app, &headers).await?;
    Ok(Json(
        about_order::save(&app, &owner.display_name, &body.order, body.tiles).await?,
    ))
}
