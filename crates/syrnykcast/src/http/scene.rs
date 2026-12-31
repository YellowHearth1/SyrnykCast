//! The scene for OBS (`/scene`, В-705): where the chat, the goals, the poll and the alerts stand.
//!
//! The page reads `/api/v1/scene/settings` without signing in, like the other pages for OBS: the
//! settings are places and switches and hold nothing private. Changing them needs the `ManageSite`
//! permission.

use super::{ApiResult, require_permission};
use crate::app::App;
use crate::scene;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;
use std::sync::Arc;
use syrnyk_core::roles::Permission;
use syrnyk_core::scene::SceneSettings;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/scene/settings", get(settings))
        .route("/api/v1/admin/scene", put(save))
}

#[derive(Deserialize)]
struct SettingsQuery {
    /// `1` asks for the built-in places, for «Скинути все» in the constructor.
    #[serde(default)]
    defaults: Option<u8>,
}

async fn settings(
    State(app): State<Arc<App>>,
    Query(query): Query<SettingsQuery>,
) -> ApiResult<Json<SceneSettings>> {
    if query.defaults == Some(1) {
        return Ok(Json(SceneSettings::default()));
    }
    Ok(Json(scene::settings(&app).await?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<SceneSettings>,
) -> ApiResult<Json<SceneSettings>> {
    let viewer = require_permission(&app, &headers, Permission::ManageSite).await?;
    let saved = scene::save(&app, body).await?;
    app.audit(&viewer.display_name, "scene.settings", "", "")
        .await?;
    Ok(Json(saved))
}
