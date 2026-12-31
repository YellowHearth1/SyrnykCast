//! Owner help for the first run: what is still to do, and connecting sign-in services.

use super::admin::known_provider;
use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner};
use crate::app::App;
use crate::first_steps::{self, Facts};
use crate::linked::load_account;
use crate::oauth;
use crate::provider_setup::{self, CreateError};
use crate::security;
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_bridge::AccountKind;
use syrnyk_core::look::DEFAULT_PRESET;

/// A key check makes one request to another service.
const KEY_CHECKS_PER_MINUTE: usize = 20;
/// Each attempt can leave an application behind on the other server.
const CREATIONS_PER_MINUTE: usize = 5;
const MINUTE_MS: u64 = 60_000;
/// Longer than any personal token of the supported services.
const MAX_TOKEN_BYTES: usize = 512;
/// Name a site has until the owner changes it.
const DEFAULT_SITE_NAME: &str = "SyrnykCast";

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/first-steps", get(first_steps_list))
        .route("/api/v1/admin/providers/{id}/check", post(check_provider))
        .route("/api/v1/admin/providers/{id}/create", post(create_provider))
}

/// True when this service has keys saved.
async fn has_keys(app: &App, id: &str) -> ApiResult<bool> {
    Ok(oauth::provider_keys(app, id)
        .await?
        .is_some_and(|keys| !keys.client_id.is_empty()))
}

async fn login_services(app: &App) -> ApiResult<usize> {
    let mut count = 0;
    for (id, _) in oauth::PROVIDERS {
        if *id != "youtube" && *id != "steam" && has_keys(app, id).await? {
            count += 1;
        }
    }
    Ok(count)
}

async fn is_linked(app: &App, kind: AccountKind) -> ApiResult<bool> {
    Ok(load_account(app, kind).await?.is_some())
}

async fn first_steps_list(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let (streams, emotes): (i64, i64) = app
        .db
        .run(|db| {
            let streams = db.query_row("SELECT COUNT(*) FROM streams", [], |row| row.get(0))?;
            let emotes = db.query_row("SELECT COUNT(*) FROM emotes", [], |row| row.get(0))?;
            Ok((streams, emotes))
        })
        .await?;
    let live = app.media.status().borrow().live;
    let site = app.site();
    let facts = Facts {
        two_factor: security::is_enabled(&app).await?,
        channel_named: site.site_name != DEFAULT_SITE_NAME,
        has_avatar: site.channel_avatar.is_some(),
        has_banner: site.channel_banner.is_some(),
        obs_seen: live || streams > 0 || app.rehearsal.saw_obs(),
        login_services: login_services(&app).await?,
        twitch_bot: is_linked(&app, AccountKind::TwitchBot).await?,
        twitch_channel: is_linked(&app, AccountKind::TwitchBroadcaster).await?,
        youtube_bot: is_linked(&app, AccountKind::YouTubeBot).await?,
        emotes: usize::try_from(emotes).unwrap_or(usize::MAX),
        look_chosen: site.theme != DEFAULT_PRESET
            || site.palette.is_some()
            || !site.custom_css.is_empty(),
    };
    let steps = first_steps::build(&facts);
    Ok(Json(json!({
        "required_left": first_steps::required_left(&steps),
        "steps": steps,
        "live": live,
    })))
}

async fn check_provider(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    known_provider(&id)?;
    limit(
        &app,
        "provider_check",
        client_ip(&app, &headers, peer.0),
        KEY_CHECKS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let check = provider_setup::check_keys(&app, &id)
        .await?
        .ok_or_else(|| ApiError::BadRequest("Спершу збережіть ключі.".into()))?;
    Ok(Json(json!(check)))
}

#[derive(Deserialize)]
struct CreateBody {
    /// Personal token of the owner on that server. Used once, never stored.
    token: String,
    #[serde(default)]
    base_url: String,
    /// The owner agreed to replace keys that are already saved.
    #[serde(default)]
    replace: bool,
}

async fn create_provider(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<CreateBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    known_provider(&id)?;
    limit(
        &app,
        "provider_create",
        client_ip(&app, &headers, peer.0),
        CREATIONS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let token = body.token.trim();
    if token.is_empty() || token.len() > MAX_TOKEN_BYTES {
        return Err(ApiError::BadRequest(
            "Вставте токен із цього сервера.".into(),
        ));
    }
    if !body.replace && has_keys(&app, &id).await? {
        return Err(ApiError::BadRequest(
            "Ключі вже збережено. Підтвердьте заміну.".into(),
        ));
    }
    provider_setup::create_application(&app, &id, body.base_url.trim(), token)
        .await
        .map_err(|error| match error {
            CreateError::App(error) => error.into(),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    app.audit(&owner.display_name, "provider_created", &id, "")
        .await?;
    let check = provider_setup::check_keys(&app, &id).await?;
    Ok(Json(json!({ "ok": true, "check": check })))
}
