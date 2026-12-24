//! Routes of the «Кінозал»: the public board, search in open film
//! databases, posters from the site's own store, a viewer's order and the streamer's actions.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_viewer};
use crate::app::App;
use crate::cinema::{self, Action, CinemaSettings, Refusal};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/cinema", get(board))
        .route("/api/v1/cinema/search", get(search))
        .route("/api/v1/cinema/poster/{source}/{id}", get(poster))
        .route("/api/v1/me/cinema", post(order))
        .route("/api/v1/admin/cinema", get(settings).put(save_settings))
        .route("/api/v1/admin/cinema/{id}", post(manage))
        .route("/api/v1/admin/film-mode", post(film_mode))
        .route("/api/v1/support-banner", get(support_banner))
        .route(
            "/api/v1/admin/support-banner",
            axum::routing::put(save_support_banner),
        )
        .route("/api/v1/admin/support-banner/funds", get(support_funds))
        .route(
            "/api/v1/admin/minute-of-silence",
            get(minute_of_silence).put(save_minute_of_silence),
        )
        .route(
            "/api/v1/admin/site-language",
            get(site_language).put(save_site_language),
        )
        .route("/api/v1/own-site", get(own_site))
        .route("/api/v1/admin/own-site", axum::routing::put(save_own_site))
        .route("/api/v1/admin/own-site/discover", post(discover_own_site))
}

fn site_error(error: crate::own_site::SiteError) -> ApiError {
    match error {
        crate::own_site::SiteError::App(error) => error.into(),
        other => ApiError::BadRequest(other.to_string()),
    }
}

/// The streamer's own site under the stream (requirement В-421); `null` when it is off.
pub(super) async fn own_site(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let site = crate::own_site::load(&app).await?;
    Ok(Json(if site.enabled {
        serde_json::to_value(site)?
    } else {
        Value::Null
    }))
}

#[derive(Deserialize)]
struct SiteAddress {
    url: String,
}

/// Reads the site's title, picture and map for the streamer to check; nothing is saved.
async fn discover_own_site(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<SiteAddress>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    limit(
        &app,
        "own_site",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let site = crate::own_site::discover(&app, &body.url)
        .await
        .map_err(site_error)?;
    Ok(Json(serde_json::to_value(site)?))
}

async fn save_own_site(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<crate::own_site::OwnSite>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let site = crate::own_site::normalize(body).map_err(site_error)?;
    crate::own_site::save(&app, &site).await?;
    app.audit(&owner.display_name, "own_site", "", "").await?;
    Ok(Json(serde_json::to_value(site)?))
}

async fn minute_of_silence(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(
        crate::memorial::settings(&app).await?,
    )?))
}

async fn save_minute_of_silence(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<crate::memorial::MinuteOfSilence>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::memorial::save(&app, body).await?;
    app.audit(&owner.display_name, "minute_of_silence", "", "")
        .await?;
    Ok(Json(serde_json::to_value(body)?))
}

/// The site's main language and where it came from (В-743).
async fn site_language(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let (language, source) = crate::site_language::current(&app).await?;
    Ok(Json(json!({ "language": language, "source": source })))
}

#[derive(Deserialize)]
struct LanguageChoice {
    language: crate::site_language::SiteLanguage,
}

async fn save_site_language(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<LanguageChoice>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::site_language::save(&app, body.language).await?;
    app.audit(&owner.display_name, "site_language", "", "")
        .await?;
    Ok(Json(
        json!({ "language": body.language, "source": "owner" }),
    ))
}

/// «Підтримайте оборону України», the first card under the stream (requirement В-420).
pub(super) async fn support_banner(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(
        crate::support_banner::load(&app).await?,
    )?))
}

/// Funds the streamer adds to the card with one click (В-741).
async fn support_funds(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(crate::support_banner::funds())?))
}

async fn save_support_banner(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<crate::support_banner::SupportBanner>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let banner = crate::support_banner::normalize(body)
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    crate::support_banner::save(&app, &banner).await?;
    app.audit(&owner.display_name, "support_banner", "", "")
        .await?;
    Ok(Json(serde_json::to_value(banner)?))
}

impl From<Refusal> for ApiError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

async fn board(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(cinema::board(&app).await?)?))
}

#[derive(Deserialize)]
struct FilmMode {
    on: bool,
}

/// One button in the Studio: the film goes to SyrnykCast only (requirement В-586).
async fn film_mode(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<FilmMode>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    cinema::set_film_mode(&app, &owner.display_name, body.on).await?;
    Ok(Json(json!({ "film_mode": body.on })))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

async fn search(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    require_viewer(&app, &headers).await?;
    limit(
        &app,
        "cinema_search",
        client_ip(&app, &headers, peer.0),
        20,
        MINUTE_MS,
    )?;
    Ok(Json(
        json!({ "films": cinema::search(&app, &query.q).await? }),
    ))
}

/// The poster from the site's store; the first request fetches it from the database's own host.
async fn poster(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Path((source, id)): Path<(String, String)>,
) -> ApiResult<Response> {
    limit(
        &app,
        "cinema_poster",
        client_ip(&app, &headers, peer.0),
        120,
        MINUTE_MS,
    )?;
    match cinema::poster(&app, source, id).await? {
        Some(hash) => Ok(Redirect::to(&format!("/avatars/{hash}")).into_response()),
        None => Err(ApiError::NotFound),
    }
}

#[derive(Deserialize)]
struct OrderBody {
    source: String,
    id: String,
}

async fn order(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<OrderBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "cinema_order",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let order = cinema::order(&app, &viewer, &body.source, &body.id).await?;
    Ok(Json(serde_json::to_value(order)?))
}

async fn settings(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(cinema::settings(&app).await?)?))
}

async fn save_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<CinemaSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = cinema::save_settings(&app, body).await?;
    app.audit(&owner.display_name, "cinema.settings", "", "")
        .await?;
    Ok(Json(serde_json::to_value(saved)?))
}

async fn manage(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(action): Json<Action>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !cinema::manage(&app, id.clone(), action).await? {
        return Err(ApiError::NotFound);
    }
    app.audit(&owner.display_name, "cinema.order", &id, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}
