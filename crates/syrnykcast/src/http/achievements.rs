//! Achievements, public profiles and what a person shows next to their name.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_permission, require_viewer};
use crate::achievements::{self, AchievementError, BADGE_ICONS, CustomInput, MAX_SHOWN};
use crate::app::App;
use crate::images::ImageKind;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;

/// Achievements are part of the channel's community, like rewards.
const MANAGE: Permission = Permission::ManageRewards;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/achievements", get(catalog))
        .route("/api/v1/people/{id}/profile", get(profile))
        .route("/api/v1/me/look", put(save_look))
        .route("/api/v1/me/name-style", put(save_style))
        .route("/api/v1/me/name-font", put(save_font))
        .route("/api/v1/me/name-texture", post(upload_texture))
        .route("/api/v1/me/name-plate", put(save_plate))
        .route("/api/v1/name-plates", get(plate_presets))
        .route("/api/v1/admin/achievements", post(create))
        .route("/api/v1/admin/achievements/image", post(upload_image))
        .route(
            "/api/v1/admin/achievements/{id}",
            put(update).delete(remove),
        )
        .route("/api/v1/admin/achievements/{id}/holders", get(holders))
        .route("/api/v1/admin/achievements/{id}/grant", post(grant))
        .route("/api/v1/admin/achievements/{id}/revoke", post(revoke))
}

impl From<AchievementError> for ApiError {
    fn from(error: AchievementError) -> Self {
        match error {
            AchievementError::Invalid(text) => Self::BadRequest(text),
            AchievementError::NotFound => Self::NotFound,
            AchievementError::Internal(error) => error.into(),
        }
    }
}

async fn catalog(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({
        "achievements": achievements::catalog(&app).await?,
        "icons": BADGE_ICONS,
        "max_shown": MAX_SHOWN,
    })))
}

async fn profile(State(app): State<Arc<App>>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let profile = achievements::profile(&app, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(serde_json::to_value(profile)?))
}

#[derive(Deserialize)]
struct LookBody {
    #[serde(default)]
    shown: Vec<String>,
    #[serde(default)]
    name_color: String,
}

async fn save_look(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<LookBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let color = achievements::parse_color(&body.name_color)?;
    crate::name_plates::fits(&app, &viewer.id, color.iter().cloned().collect()).await?;
    achievements::set_look(&app, viewer.id, body.shown, color).await?;
    Ok(Json(json!({ "ok": true })))
}

impl From<crate::name_styles::StyleError> for ApiError {
    fn from(error: crate::name_styles::StyleError) -> Self {
        match error {
            crate::name_styles::StyleError::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

#[derive(serde::Deserialize)]
struct FontBody {
    font: String,
}

/// A paid subscriber's name font (В-587); an empty id removes it.
async fn save_font(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<FontBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    crate::name_styles::save_font(&app, viewer.id, body.font).await?;
    Ok(Json(json!({ "ok": true })))
}

/// A paid subscriber's gradient and texture (В-525); an empty style removes it.
async fn save_style(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<syrnyk_core::name_style::NameStyle>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    crate::name_plates::fits(&app, &viewer.id, body.zones.clone()).await?;
    crate::name_styles::save(&app, viewer.id, body).await?;
    Ok(Json(json!({ "ok": true })))
}

impl From<crate::name_plates::PlateSaveError> for ApiError {
    fn from(error: crate::name_plates::PlateSaveError) -> Self {
        match error {
            crate::name_plates::PlateSaveError::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

#[derive(Deserialize)]
struct PlateBody {
    #[serde(flatten)]
    plate: syrnyk_core::name_plate::NamePlate,
    #[serde(default)]
    name: Option<crate::name_plates::NameChoice>,
}

/// The plate under the name (В-531…В-534); `name` sets the name's
/// colours in the same step, as a ready-made look does. An empty plate removes it.
async fn save_plate(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<PlateBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    crate::name_plates::save(&app, viewer.id, body.plate, body.name).await?;
    Ok(Json(json!({ "ok": true })))
}

/// The ready-made looks, grouped by the page: «Світлі кольори», «Темні кольори», «Різнокольорові».
async fn plate_presets() -> Json<Value> {
    let presets: Vec<Value> = syrnyk_core::name_plate::PRESETS
        .iter()
        .map(|preset| {
            json!({
                "id": preset.id,
                "category": preset.category,
                "shape": preset.shape,
                "name": preset.name,
                "plate": preset.plate,
                "subscribers": preset.for_subscribers(),
            })
        })
        .collect();
    Json(json!({ "presets": presets }))
}

/// A texture for the name: subscribers only, through the nudity filter, kept at emoji size.
async fn upload_texture(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "upload",
        client_ip(&app, &headers, peer.0),
        30,
        60_000,
    )?;
    if !crate::name_styles::subscribed(&app, &viewer.id).await? {
        return Err(crate::name_styles::StyleError::NotSubscriber.into());
    }
    let (hash, _, _) =
        super::admin::store_checked_upload(&app, ImageKind::Emote, "manual", body.to_vec(), false)
            .await?;
    Ok(Json(json!({ "hash": hash })))
}

async fn create(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<CustomInput>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let created = achievements::create(&app, &actor.display_name, body).await?;
    Ok(Json(serde_json::to_value(created)?))
}

async fn update(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<CustomInput>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    achievements::update(&app, &actor.display_name, id, body).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    achievements::remove(&app, &actor.display_name, id).await?;
    Ok(Json(json!({ "ok": true })))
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
    // A badge is drawn at emoji size, so it follows the emoji limits.
    let (hash, _, _) = super::admin::store_checked_upload(
        &app,
        ImageKind::Emote,
        &query.mode,
        body.to_vec(),
        query.force && actor.is_owner(),
    )
    .await?;
    Ok(Json(json!({ "hash": hash })))
}

async fn holders(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, MANAGE).await?;
    let list: Vec<Value> = achievements::holders(&app, id)
        .await?
        .into_iter()
        .map(|(id, name, at)| json!({ "id": id, "display_name": name, "earned_at": at }))
        .collect();
    Ok(Json(Value::Array(list)))
}

#[derive(Deserialize)]
struct PersonBody {
    person_id: String,
}

async fn grant(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<PersonBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let added = achievements::grant(&app, &actor.display_name, body.person_id, id).await?;
    Ok(Json(json!({ "added": added })))
}

async fn revoke(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<PersonBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, MANAGE).await?;
    let removed = achievements::revoke(&app, &actor.display_name, body.person_id, id).await?;
    if !removed {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}
