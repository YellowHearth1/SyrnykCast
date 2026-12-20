//! Designs viewers offer for the gallery (В-173): `POST /api/v1/me/design-suggestions` for a
//! viewer, `GET /api/v1/admin/design-suggestions` and `POST …/{id}` for people who may change the
//! site.

use super::admin::store_settings;
use super::{ApiError, ApiResult, Peer, client_ip, limit, require_permission, require_viewer};
use crate::app::App;
use crate::design_suggestions;
use crate::settings::GalleryDesign;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/me/design-suggestions", post(offer))
        .route("/api/v1/admin/design-suggestions", get(waiting))
        .route("/api/v1/admin/design-suggestions/{id}", post(decide))
}

async fn offer(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(design): Json<GalleryDesign>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "design-suggestions",
        client_ip(&app, &headers, peer.0),
        10,
        60 * 60_000,
    )?;
    // Someone who may not write in the chat may not offer designs to everyone either.
    if crate::moderation::block_reason(&app, &viewer.id)
        .await?
        .is_some()
    {
        return Err(ApiError::Forbidden);
    }
    let outcome = design_suggestions::offer(&app, viewer.id, &design).await?;
    Ok(Json(json!({ "outcome": outcome })))
}

async fn waiting(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageSite).await?;
    Ok(Json(json!({
        "waiting": design_suggestions::waiting(&app).await?,
        "gallery_full": !design_suggestions::gallery_has_room(&app),
    })))
}

#[derive(Deserialize)]
struct Decision {
    add: bool,
}

async fn decide(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(decision): Json<Decision>,
) -> ApiResult<Json<Value>> {
    let person = require_permission(&app, &headers, Permission::ManageSite).await?;
    if decision.add && !design_suggestions::gallery_has_room(&app) {
        return Err(ApiError::BadRequest(
            "У галереї вже 24 дизайни. Приберіть один у «Вигляді», щоб додати цей.".into(),
        ));
    }
    let design = design_suggestions::take(&app, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if decision.add {
        let mut settings = (*app.site()).clone();
        if !settings
            .design_gallery
            .iter()
            .any(|kept| kept.code == design.code)
        {
            settings.design_gallery.push(design.clone());
        }
        app.save_setting("site", &settings).await?;
        store_settings(&app, settings);
    }
    let action = if decision.add {
        "design_added"
    } else {
        "design_turned_down"
    };
    app.audit(&person.display_name, action, &design.name, "")
        .await?;
    Ok(Json(json!({ "gallery": app.site().design_gallery })))
}
