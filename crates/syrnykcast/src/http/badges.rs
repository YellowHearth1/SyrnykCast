//! Pictures of platform badges the server keeps (`platform_badges`), served from the site itself.

use super::{ApiError, ApiResult};
use crate::app::App;
use crate::platform_badges;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/badges/twitch/{set}/{version}", get(twitch_badge))
}

/// A Twitch badge picture: the subscriber badge by version, or a role badge (В-693).
async fn twitch_badge(
    State(app): State<Arc<App>>,
    Path((set, version)): Path<(String, String)>,
) -> ApiResult<Response> {
    let set = platform_badges::kept_set(&set).ok_or(ApiError::NotFound)?;
    let version = syrnyk_core::chat::badge_version(&version).ok_or(ApiError::NotFound)?;
    let picture = platform_badges::picture(&app, set, version)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, picture.content_type),
            // Badges change rarely; a day of caching keeps chat light.
            (header::CACHE_CONTROL, "public, max-age=86400".to_owned()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        ],
        picture.image,
    )
        .into_response())
}
