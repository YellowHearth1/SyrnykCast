//! The RTMP door for older OBS set-ups (`crate::rtmp_ingest`).

use super::{ApiError, ApiResult, require_owner};
use crate::app::App;
use crate::rtmp_ingest::{self, IngestSettings};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/admin/rtmp-ingest", get(show).put(save))
}

async fn show(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({
        "settings": rtmp_ingest::settings(&app).await?,
        "status": app.rtmp_ingest.status(),
        "tls_status": app.rtmp_ingest.tls_status(),
        "certificate_folder": app.config.data_dir.join(rtmp_ingest::CERTIFICATE_FOLDER),
        "container": super::local::in_container(),
    })))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(settings): Json<IngestSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    rtmp_ingest::save_settings(&app, &owner.display_name, settings)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(json!({
        "settings": settings,
        "status": app.rtmp_ingest.status(),
        "tls_status": app.rtmp_ingest.tls_status(),
        "certificate_folder": app.config.data_dir.join(rtmp_ingest::CERTIFICATE_FOLDER),
        "container": super::local::in_container(),
    })))
}
