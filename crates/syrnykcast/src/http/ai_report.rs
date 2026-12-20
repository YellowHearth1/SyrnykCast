//! «Скопіювати опис для ШІ» (В-758) for the creator's panel: the owner's page sends a description
//! of a problem, and the answer has secrets and addresses removed (`crate::ai_report`).

use super::{ApiResult, require_owner};
use crate::ai_report::{Request, answer};
use crate::app::App;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::Value;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/admin/ai-report", post(report))
}

async fn report(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(request): Json<Request>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let domain = app.config.base_url.host_str().map(str::to_owned);
    Ok(Json(answer(request, domain.as_slice())))
}
