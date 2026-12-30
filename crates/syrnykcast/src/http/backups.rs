//! The backups the site makes by itself, in the panel: the schedule, the copies in the folder, one
//! more now, a download and the way back; the room on the disk, and how the computer feels. Only the
//! owner: a copy opens every stored secret.

use super::{ApiError, ApiResult, moving, require_owner};
use crate::app::App;
use crate::backups::{self, BackupError, BackupSettings};
use crate::releases::{LookError, Status};
use crate::space::{CompactError, Space};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/backups", get(show).put(save).post(make))
        .route("/api/v1/admin/backups/{name}", get(download).delete(remove))
        .route("/api/v1/admin/backups/{name}/restore", post(restore))
        .route("/api/v1/admin/space", get(space).post(compact))
        .route("/api/v1/admin/health", get(health))
        .route(
            "/api/v1/admin/version",
            get(version).put(save_version).post(look_for_version),
        )
}

impl From<BackupError> for ApiError {
    fn from(error: BackupError) -> Self {
        match error {
            BackupError::Missing => Self::NotFound,
            BackupError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

impl From<CompactError> for ApiError {
    fn from(error: CompactError) -> Self {
        match error {
            CompactError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// How the server's computer feels. The log's words may name files and services, so only the owner.
async fn health(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<crate::server_health::State>> {
    require_owner(&app, &headers).await?;
    Ok(Json(crate::server_health::state(&app)))
}

/// The version that runs and the newer one, when there is one.
async fn version(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Status>> {
    require_owner(&app, &headers).await?;
    Ok(Json(crate::releases::status(&app).await?))
}

#[derive(Deserialize)]
struct VersionBody {
    enabled: bool,
}

async fn save_version(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<VersionBody>,
) -> ApiResult<Json<Status>> {
    require_owner(&app, &headers).await?;
    Ok(Json(
        crate::releases::set_enabled(&app, body.enabled).await?,
    ))
}

/// Asks for the newest version now.
async fn look_for_version(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Status>> {
    require_owner(&app, &headers).await?;
    match crate::releases::look(&app).await {
        Ok(status) => Ok(Json(status)),
        Err(LookError::Internal(error)) => Err(error.into()),
        Err(error) => Err(ApiError::BadRequest(error.to_string())),
    }
}

/// What takes the room on the disk.
async fn space(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Space>> {
    require_owner(&app, &headers).await?;
    Ok(Json(crate::space::look(&app).await?))
}

/// Makes the database file smaller.
async fn compact(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let worker = Arc::clone(&app);
    let freed = tokio::spawn(async move { crate::space::compact(&worker).await })
        .await
        .map_err(|_| ApiError::Internal)??;
    app.audit(
        &owner.display_name,
        "database.compacted",
        "",
        &freed.to_string(),
    )
    .await?;
    Ok(Json(
        json!({ "freed": freed, "space": crate::space::look(&app).await? }),
    ))
}

async fn view(app: &Arc<App>) -> ApiResult<Json<Value>> {
    let dir = backups::folder(&app.config);
    let data_dir = app.config.data_dir.clone();
    let folder = dir.display().to_string();
    let (copies, recordings, free) = tokio::task::spawn_blocking(move || {
        (
            backups::list(&dir),
            crate::moving::recordings_size(&data_dir),
            crate::disk::free_bytes(&dir).or_else(|| crate::disk::free_bytes(&data_dir)),
        )
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    Ok(Json(json!({
        "settings": backups::settings(app).await?,
        "copies": copies,
        "last": backups::last_result(app).await?,
        "running": app.backup_turn.try_lock().is_err(),
        "folder": folder,
        "own_folder": app.config.backup_dir.is_some(),
        "recordings_bytes": recordings,
        "free_bytes": free,
    })))
}

async fn show(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    view(&app).await
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(chosen): Json<BackupSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    backups::save_settings(&app, &owner.display_name, chosen).await?;
    view(&app).await
}

async fn make(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    // Goes on when the browser stops waiting for a long one.
    let worker = Arc::clone(&app);
    let made = tokio::spawn(async move { backups::make_now(&worker).await })
        .await
        .map_err(|_| ApiError::Internal)??;
    app.audit(&owner.display_name, "backup.made", &made.name, "")
        .await?;
    view(&app).await
}

async fn download(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let owner = require_owner(&app, &headers).await?;
    let path = backups::file(&app.config, &name).ok_or(ApiError::NotFound)?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| ApiError::NotFound)?;
    app.audit(&owner.display_name, "backup.downloaded", &name, "")
        .await?;
    moving::download(file, &name)
}

async fn remove(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let path = backups::file(&app.config, &name).ok_or(ApiError::NotFound)?;
    tokio::fs::remove_file(path)
        .await
        .map_err(|_| ApiError::Internal)?;
    app.audit(&owner.display_name, "backup.deleted", &name, "")
        .await?;
    view(&app).await
}

async fn restore(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let config = app.config.clone();
    let chosen = name.clone();
    tokio::task::spawn_blocking(move || backups::restore(&config, &chosen))
        .await
        .map_err(|_| ApiError::Internal)??;
    app.audit(&owner.display_name, "backup.restore", &name, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}
