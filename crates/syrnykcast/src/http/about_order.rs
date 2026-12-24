//! The order of the cards under the stream (requirement В-575, `crate::about_order`).

use super::{ApiResult, require_owner};
use crate::about_order::{self, AboutOrder};
use crate::app::App;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, put};
use axum::{Json, Router};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/about-order", get(order))
        .route("/api/v1/admin/about-order", put(save))
}

pub(super) async fn order(State(app): State<Arc<App>>) -> ApiResult<Json<AboutOrder>> {
    Ok(Json(about_order::load(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AboutOrder>,
) -> ApiResult<Json<AboutOrder>> {
    let owner = require_owner(&app, &headers).await?;
    Ok(Json(
        about_order::save(&app, &owner.display_name, &body.order).await?,
    ))
}
