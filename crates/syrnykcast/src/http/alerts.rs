//! On-screen alerts and following the channel.
//!
//! The overlay page reads `/api/v1/alerts/settings` without signing in: the settings say how alerts
//! look and hold nothing private. The streamer's own CSS for that page comes from
//! `/api/v1/alerts/custom.css`, a style sheet of this site, so the strict CSP stays as it is.
//! Changing settings, uploading pictures, sounds and fonts and sending test alerts need the
//! `ManageSite` permission.

use super::obs_pages::open_now;
use super::{
    ApiError, ApiResult, Peer, client_ip, current_viewer, limit, require_permission, require_viewer,
};
use crate::alerts::{self, AlertsError};
use crate::app::App;
use crate::follows;
use crate::images::{ImageKind, MAX_UPLOAD_BYTES};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::alerts::{AlertKind, AlertSettings};
use syrnyk_core::roles::Permission;

/// Alerts belong to how the stream looks.
const MANAGE: Permission = Permission::ManageSite;
/// Test alerts per address per minute: plenty for setting up, not enough to annoy the stream.
const TESTS_PER_MINUTE: usize = 30;
/// Follow clicks per address per minute.
const FOLLOWS_PER_MINUTE: usize = 20;

/// Uploads are refused before their body is read, so a stranger cannot make the server hold
/// many large bodies in memory only to turn them away.
async fn require_manager(
    State(app): State<Arc<App>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    match require_permission(&app, request.headers(), MANAGE).await {
        Ok(_) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

pub(super) fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    let uploads = Router::new()
        .route("/api/v1/admin/alerts/image", post(upload_image))
        .route("/api/v1/admin/alerts/sound", post(upload_sound))
        .route("/api/v1/admin/alerts/font", post(upload_font))
        .layer(DefaultBodyLimit::max(
            MAX_UPLOAD_BYTES.max(alerts::MAX_FONT_BYTES),
        ))
        .route_layer(axum::middleware::from_fn_with_state(
            Arc::clone(app),
            require_manager,
        ));
    Router::new()
        .merge(uploads)
        .route("/api/v1/alerts/settings", get(settings))
        .route("/api/v1/alerts/custom.css", get(custom_css))
        .route("/api/v1/admin/alerts", put(save))
        .route("/api/v1/admin/alerts/test", post(test))
        .route("/api/v1/follow", get(follow_state).post(set_follow))
}

impl From<AlertsError> for ApiError {
    fn from(error: AlertsError) -> Self {
        match error {
            AlertsError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

async fn settings(State(app): State<Arc<App>>) -> ApiResult<Json<AlertSettings>> {
    Ok(Json(alerts::settings(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AlertSettings>,
) -> ApiResult<Json<AlertSettings>> {
    let viewer = require_permission(&app, &headers, MANAGE).await?;
    let saved = alerts::save(&app, body).await?;
    app.audit(&viewer.display_name, "alerts.settings", "", "")
        .await?;
    Ok(Json(saved))
}

/// The streamer's own CSS, as a style sheet of this site. Never cached: a change shows at once.
async fn custom_css(State(app): State<Arc<App>>) -> ApiResult<Response> {
    let css = alerts::custom_css(&app).await?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/css; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        css,
    )
        .into_response())
}

#[derive(Deserialize)]
struct TestBody {
    kind: AlertKind,
    #[serde(default)]
    variant: Option<usize>,
}

async fn test(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<TestBody>,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    limit(
        &app,
        "alert-test",
        client_ip(&app, &headers, peer.0),
        TESTS_PER_MINUTE,
        60_000,
    )?;
    alerts::test(&app, body.kind, body.variant);
    Ok(Json(
        json!({ "ok": true, "open": open_now(&app, &headers, peer) }),
    ))
}

#[derive(Deserialize)]
struct UploadQuery {
    #[serde(default)]
    mode: String,
    /// The owner adds a picture the nudity filter refused by mistake.
    #[serde(default)]
    force: bool,
}

async fn upload_image(
    State(app): State<Arc<App>>,
    Query(query): Query<UploadQuery>,
    peer: Peer,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    limit(
        &app,
        "upload",
        client_ip(&app, &headers, peer.0),
        30,
        60_000,
    )?;
    let (hash, info, size) = super::admin::store_checked_upload(
        &app,
        ImageKind::Alert,
        &query.mode,
        body.to_vec(),
        query.force && actor.is_owner(),
    )
    .await?;
    Ok(Json(
        json!({ "hash": hash, "animated": info.animated, "bytes": size }),
    ))
}

async fn upload_sound(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    limit(
        &app,
        "upload",
        client_ip(&app, &headers, peer.0),
        30,
        60_000,
    )?;
    let hash = alerts::store_sound(&app, body.to_vec()).await?;
    Ok(Json(json!({ "hash": hash })))
}

async fn upload_font(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    limit(
        &app,
        "upload",
        client_ip(&app, &headers, peer.0),
        30,
        60_000,
    )?;
    let hash = alerts::store_font(&app, body.to_vec()).await?;
    Ok(Json(json!({ "hash": hash })))
}

async fn follow_state(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<follows::FollowState>> {
    let viewer = current_viewer(&app, &headers).await?;
    Ok(Json(
        follows::state(&app, viewer.map(|viewer| viewer.id)).await?,
    ))
}

#[derive(Deserialize)]
struct FollowBody {
    follow: bool,
}

async fn set_follow(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<FollowBody>,
) -> ApiResult<Json<follows::FollowState>> {
    limit(
        &app,
        "follow",
        client_ip(&app, &headers, peer.0),
        FOLLOWS_PER_MINUTE,
        60_000,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    // Blocked people cannot use following to put their name on the stream.
    if body.follow
        && crate::moderation::block_reason(&app, &viewer.id)
            .await?
            .is_some()
    {
        return Err(ApiError::Forbidden);
    }
    Ok(Json(follows::set(&app, &viewer, body.follow).await?))
}
