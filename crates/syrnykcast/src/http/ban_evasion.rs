//! The staff queue «Схоже на обхід бана» (requirement В-703): accounts that signed in from a
//! banned person's browser, with «Залишити бан» and «Це інша людина — розблокувати».

use super::{ApiError, ApiResult, require_permission};
use crate::app::App;
use crate::ban_evasion::{self, Decision};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/mod/ban-evasion", get(queue))
        .route("/api/v1/mod/ban-evasion/{id}/keep", post(keep))
        .route("/api/v1/mod/ban-evasion/{id}/release", post(release))
}

#[derive(Deserialize)]
struct QueueQuery {
    #[serde(default)]
    all: bool,
}

async fn queue(
    State(app): State<Arc<App>>,
    Query(query): Query<QueueQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let items = ban_evasion::list(&app, query.all).await?;
    let open = ban_evasion::open_count(&app).await?;
    Ok(Json(json!({ "open": open, "items": items })))
}

/// «Залишити бан»: whoever may ban decides that the ban stays.
async fn keep(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::Ban).await?;
    decide(&app, &actor.display_name, id, Decision::Keep).await
}

/// «Це інша людина — розблокувати»: lifting a ban needs the right to lift sanctions.
async fn release(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::LiftSanctions).await?;
    decide(&app, &actor.display_name, id, Decision::Release).await
}

async fn decide(app: &App, actor: &str, id: String, decision: Decision) -> ApiResult<Json<Value>> {
    if ban_evasion::decide(app, actor, id, decision).await? {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError::NotFound)
    }
}
