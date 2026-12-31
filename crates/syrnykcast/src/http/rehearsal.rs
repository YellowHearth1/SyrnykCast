//! «Пробний етер» in the Studio: what OBS sends while only the streamer and the editors see it, and
//! the switch that opens the broadcast to everyone.

use super::{ApiError, ApiResult, require_permission};
use crate::app::App;
use crate::rehearsal::{self, RehearsalError};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/admin/rehearsal", get(show).put(switch))
}

impl From<RehearsalError> for ApiError {
    fn from(error: RehearsalError) -> Self {
        match error {
            RehearsalError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

fn view(app: &App) -> Value {
    let on = app.rehearsal.is_on();
    let relay = app.media.status().borrow().clone();
    json!({
        "on": on,
        // OBS sends now; outside a rehearsal that is the broadcast everyone sees.
        "status": relay,
        "off_at_ms": (on && !relay.live).then(|| app.rehearsal.off_at_ms()),
    })
}

async fn show(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageStream).await?;
    Ok(Json(view(&app)))
}

#[derive(Deserialize)]
struct Switch {
    on: bool,
}

async fn switch(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Switch>,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageStream).await?;
    rehearsal::switch(&app, body.on).await?;
    Ok(Json(view(&app)))
}
