//! `GET /api/v1/me/data`: the signed-in person's own data as a file (see `crate::my_data`).

use super::{ApiResult, Peer, client_ip, limit, require_viewer};
use crate::app::App;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use std::sync::Arc;

/// Exports per network and hour; a file is heavy to build and nobody needs more.
const EXPORTS_PER_HOUR: usize = 5;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/me/data", get(export))
}

async fn export(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "my-data",
        client_ip(&app, &headers, peer.0),
        EXPORTS_PER_HOUR,
        60 * 60_000,
    )?;
    let data = crate::my_data::export(&app, viewer.id).await?;
    let mut response = Json(data).into_response();
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"syrnykcast-my-data.json\""),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}
