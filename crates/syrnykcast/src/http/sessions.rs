//! Where a person is signed in: anyone sees their own sign-ins and ends the others, and the owner
//! ends every sign-in of someone whose account was stolen.

use super::{
    ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_viewer, session_hash,
};
use crate::app::App;
use crate::people;
use crate::sessions;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::sync::Arc;

/// Times a person may end their other sign-ins in an hour.
const ENDS_PER_HOUR: usize = 30;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/me/sessions", get(mine).delete(end_others))
        .route("/api/v1/admin/people/{id}/sessions", delete(end_all))
}

async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let open = sessions::open(&app, &viewer.id, &session_hash(&app, &headers)).await?;
    Ok(Json(json!({ "sessions": open })))
}

/// «Вийти на всіх інших пристроях». Works from any address, the owner's too: closing a stolen
/// session must not wait.
async fn end_others(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "end-sessions",
        client_ip(&app, &headers, peer.0),
        ENDS_PER_HOUR,
        60 * 60_000,
    )?;
    let ended = sessions::end_others(&app, &viewer.id, &session_hash(&app, &headers)).await?;
    if viewer.is_owner() {
        app.audit(&viewer.display_name, "owner_session_ended", "", "")
            .await?;
    }
    Ok(Json(json!({ "ended": ended })))
}

/// Ends every sign-in of one person. Their account and roles stay; they sign in again the usual way.
async fn end_all(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let person = people::viewer_by_id(&app, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if person.id == owner.id {
        return Err(ApiError::BadRequest(
            "Свої сеанси завершуйте в картці «Сеанси й входи власника».".into(),
        ));
    }
    let ended = sessions::end_all(&app, &person.id).await?;
    app.audit(&owner.display_name, "person_signed_out", &person.id, "")
        .await?;
    Ok(Json(json!({ "ended": ended })))
}
