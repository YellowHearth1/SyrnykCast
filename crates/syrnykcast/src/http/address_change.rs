//! The panel's list of what still knows the site's old address (В-753, [`crate::address_change`]).

use super::{ApiResult, require_owner};
use crate::address_change;
use crate::app::App;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route(
            "/api/v1/admin/address-change",
            get(view).post(tick).delete(finish),
        )
        .route("/api/v1/admin/address-change/check", post(check))
}

async fn answer(app: &App) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "change": address_change::view(app).await? })))
}

async fn view(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    answer(&app).await
}

#[derive(Deserialize)]
struct Tick {
    id: String,
    done: bool,
}

async fn tick(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Tick>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    address_change::tick(&app, &body.id, body.done).await?;
    answer(&app).await
}

async fn check(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({ "reach": address_change::reach(&app).await? })))
}

async fn finish(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    address_change::finish(&app).await?;
    app.audit(&owner.display_name, "address_change", "finished", "")
        .await?;
    answer(&app).await
}
