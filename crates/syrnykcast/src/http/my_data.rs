//! `GET /api/v1/me/data`: the signed-in person's own data as a file (see `crate::my_data`), and
//! `DELETE /api/v1/me/account`: the account gone with all of it (see `crate::account_deletion`).

use super::auth::with_cookie;
use super::{
    ApiError, ApiResult, Peer, client_ip, cookie_header, limit, require_owner, require_viewer,
    session_cookie,
};
use crate::account_deletion::{self, DeletionError};
use crate::app::App;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// Exports per network and hour; a file is heavy to build and nobody needs more.
const EXPORTS_PER_HOUR: usize = 5;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/me/data", get(export))
        .route("/api/v1/me/account", delete(delete_own))
        .route("/api/v1/admin/people/{id}/account", delete(delete_person))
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

impl From<DeletionError> for ApiError {
    fn from(error: DeletionError) -> Self {
        match error {
            DeletionError::Missing => Self::NotFound,
            DeletionError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

#[derive(Deserialize)]
struct Confirmation {
    /// The person's name on the site, typed to confirm.
    name: String,
}

async fn delete_own(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Confirmation>,
) -> ApiResult<Response> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "delete-account",
        client_ip(&app, &headers, peer.0),
        10,
        60 * 60_000,
    )?;
    account_deletion::delete_own(&app, &viewer.id, &body.name).await?;
    // Without the name: the log must not keep what the person asked to forget.
    app.audit("", "account_deleted", "", "").await?;
    let cookie = cookie_header(&app, session_cookie(&app), "", 0)?;
    Ok(with_cookie(
        Json(json!({ "ok": true })).into_response(),
        cookie,
    ))
}

async fn delete_person(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    account_deletion::delete(&app, &id).await?;
    app.audit(&owner.display_name, "account_deleted", "", "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}
