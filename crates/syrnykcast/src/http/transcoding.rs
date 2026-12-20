//! Routes of «who makes the qualities» (requirement В-482): the owner's choice and what the
//! server-made layers are doing.

use super::{ApiError, ApiResult, require_owner};
use crate::app::App;
use crate::transcoding::{self, VideoProcessing};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::Value;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/admin/video-processing", get(overview).put(save))
}

async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(transcoding::view(&app).await?)?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<VideoProcessing>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !body.is_valid() {
        return Err(ApiError::BadRequest(
            "Невідомий кодувальник, повтор висоти, більше чотирьох якостей або бітрейт поза межами 100–50000 кбіт/с.".into(),
        ));
    }
    transcoding::save(&app, &body).await?;
    app.audit(&owner.display_name, "video_processing", "", "")
        .await?;
    Ok(Json(serde_json::to_value(transcoding::view(&app).await?)?))
}
