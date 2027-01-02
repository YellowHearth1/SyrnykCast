//! Rewards over HTTP: the viewer's menu and points, the staff's reward editor and queue, the owner's
//! program tokens, and the `/api/v1/app/…` routes used by the RustTheater OBS plugin.
//!
//! The `/api/v1/app/…` routes accept only `Authorization: Bearer sca_…` and never the session cookie,
//! so other websites cannot use a visitor's browser against them; that is why the `Origin` check
//! skips them (see `is_token_path` in the parent module).

use super::{
    ApiError, ApiResult, Peer, client_ip, current_viewer, limit, require_owner, require_permission,
    require_viewer,
};
use crate::app::{App, ServerEvent};
use crate::app_tokens::{self, AppToken};
use crate::chat::ChatView;
use crate::rewards::{self, Redemption, RedemptionStatus, Reward, RewardError};
use axum::extract::ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use syrnyk_core::chat::{NoticeKind, Platform};
use syrnyk_core::rewards::{PointsSettings, RewardDraft};
use syrnyk_core::roles::Permission;
use syrnyk_core::streaks::StreakSettings;
use tokio::sync::broadcast::error::RecvError;

/// Keeps program connections alive through proxies.
const PING_INTERVAL: Duration = Duration::from_secs(25);
/// Redemption attempts per address per minute: enough for a person, not for a script.
const REDEEM_PER_MINUTE: usize = 20;
/// Wrong program tokens per address per minute before the address is refused for a while.
const BAD_TOKENS_PER_MINUTE: usize = 10;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/rewards", get(viewer_rewards))
        .route("/api/v1/rewards/{id}/redeem", post(redeem))
        .route("/api/v1/points", get(my_points))
        .route(
            "/api/v1/admin/rewards",
            get(staff_rewards).post(staff_create),
        )
        .route(
            "/api/v1/admin/rewards/{id}",
            put(staff_update).delete(staff_delete),
        )
        .route("/api/v1/admin/redemptions", get(staff_redemptions))
        .route("/api/v1/admin/redemptions/{id}", put(staff_set_status))
        .route("/api/v1/admin/points", get(get_points).put(save_points))
        .route("/api/v1/admin/points/grant", post(grant_points))
        .route("/api/v1/admin/streaks", get(get_streaks).put(save_streaks))
        .route(
            "/api/v1/admin/app-tokens",
            get(list_tokens).post(create_token),
        )
        .route("/api/v1/admin/app-tokens/{id}", delete(revoke_token))
        .route("/api/v1/app/pair", post(pair_request))
        .route("/api/v1/app/pair/collect", post(pair_collect))
        .route("/api/v1/admin/app-pairs", get(pair_list))
        .route("/api/v1/admin/app-pairs/open", post(pair_open))
        .route("/api/v1/admin/app-pairs/close", post(pair_close))
        .route("/api/v1/admin/app-pairs/{code}/approve", post(pair_approve))
        .route("/api/v1/admin/app-pairs/{code}/deny", post(pair_deny))
        .route("/api/v1/app/whoami", get(app_whoami))
        .route("/api/v1/app/rewards", get(app_rewards).post(app_create))
        .route(
            "/api/v1/app/rewards/{id}",
            put(app_update).delete(app_delete),
        )
        .route("/api/v1/app/redemptions", get(app_redemptions))
        .route("/api/v1/app/redemptions/{id}", put(app_set_status))
        .route("/api/v1/app/events", get(app_events))
        .route("/api/v1/app/stream", get(app_stream))
}

impl From<RewardError> for ApiError {
    fn from(error: RewardError) -> Self {
        match error {
            RewardError::NotFound => Self::NotFound,
            RewardError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// A reward as viewers see it: without the link to other platforms.
#[derive(Serialize)]
struct PublicReward {
    id: String,
    title: String,
    prompt: String,
    cost: i64,
    paused: bool,
    color: String,
    input_required: bool,
    cooldown_seconds: Option<i64>,
}

impl From<Reward> for PublicReward {
    fn from(reward: Reward) -> Self {
        Self {
            id: reward.id,
            title: reward.draft.title,
            prompt: reward.draft.prompt,
            cost: reward.draft.cost,
            paused: reward.draft.paused,
            color: reward.draft.color,
            input_required: reward.draft.input_required,
            cooldown_seconds: reward.draft.cooldown_seconds,
        }
    }
}

/// Points of a viewer, with the number already written out («125 балів»).
fn points_view(settings: &PointsSettings, balance: Option<i64>) -> Value {
    json!({
        "enabled": settings.enabled,
        "balance": balance,
        "text": balance.map(|balance| settings.amount(balance)),
        "names": [settings.name_one, settings.name_few, settings.name_many],
        "icon": settings.icon,
        "image": settings.image,
        // What one hour on a live stream brings, so people know what a price means.
        "per_hour": settings.per_hour(false),
        "per_hour_text": settings.amount(settings.per_hour(false)),
        "per_hour_chatting_text": settings.amount(settings.per_hour(true)),
    })
}

async fn viewer_rewards(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = current_viewer(&app, &headers).await?;
    let settings = rewards::points_settings(&app).await?;
    let balance = match &viewer {
        Some(viewer) => Some(rewards::balance(&app, &viewer.id).await?),
        None => None,
    };
    let list: Vec<PublicReward> = rewards::list(&app, false)
        .await?
        .into_iter()
        .map(PublicReward::from)
        .collect();
    // The bot's commands sit next to the rewards in the same menu (В-480).
    let team = viewer.as_ref().is_some_and(|viewer| {
        viewer.is_owner() || viewer.can(syrnyk_core::roles::Permission::DeleteMessages)
    });
    let commands = syrnyk_core::commands::menu(&crate::commands::list(&app).await?, team);
    // The subscriber's multiplier, shown the way Twitch does: «×1,4».
    let subscriptions = crate::subscriptions::settings(&app).await?;
    let mine = match &viewer {
        Some(viewer) => crate::subscriptions::multipliers(&app)
            .await?
            .get(&viewer.id)
            .copied(),
        None => None,
    };
    let best = subscriptions
        .enabled
        .then(|| {
            subscriptions
                .tiers
                .iter()
                .map(|tier| tier.points_percent)
                .max()
        })
        .flatten()
        .filter(|percent| *percent > 100);
    let boost = json!({
        "mine": mine.map(syrnyk_core::rewards::multiplier_text),
        "mine_per_hour_text": mine.map(|percent| settings.amount(syrnyk_core::subscriptions::boosted(settings.per_hour(false), percent))),
        "best": best.map(syrnyk_core::rewards::multiplier_text),
    });
    // Watch streaks and instant playback sit in the same menu (В-501…В-503).
    let streak = crate::streaks::status(
        &app,
        &settings,
        viewer.as_ref().map(|viewer| viewer.id.clone()),
    )
    .await?;
    let requests = crate::media_requests::settings(&app).await?;
    let instant = (settings.enabled && requests.instant_price > 0).then(|| {
        json!({
            "price": requests.instant_price,
            "price_text": settings.amount(requests.instant_price),
            "max_s": requests.instant_max_s,
            "only_live": requests.only_live,
            "live": crate::lifecycle::public_status(&app).live,
        })
    });
    Ok(Json(json!({
        "rewards": list,
        "points": points_view(&settings, balance),
        "signed_in": viewer.is_some(),
        "commands": commands,
        "boost": boost,
        "streak": streak,
        "instant": instant,
    })))
}

async fn my_points(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let settings = rewards::points_settings(&app).await?;
    let balance = rewards::balance(&app, &viewer.id).await?;
    Ok(Json(points_view(&settings, Some(balance))))
}

#[derive(Deserialize)]
struct RedeemBody {
    #[serde(default)]
    input: String,
}

async fn redeem(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<RedeemBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "redeem",
        client_ip(&app, &headers, peer.0),
        REDEEM_PER_MINUTE,
        60_000,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    let redemption = rewards::redeem(&app, &viewer, id, &body.input).await?;
    crate::tts::offer_reward(
        &app,
        &redemption.reward_id,
        format!("reward-{}", redemption.id),
        redemption.display_name.clone(),
        &redemption.input,
    )
    .await?;
    crate::menu_usage::record(
        &app,
        &viewer.id,
        crate::menu_usage::Kind::Reward,
        &redemption.reward_id,
    )
    .await;
    let settings = rewards::points_settings(&app).await?;
    let balance = rewards::balance(&app, &viewer.id).await?;
    Ok(Json(json!({
        "redemption": redemption,
        "points": points_view(&settings, Some(balance)),
    })))
}

async fn staff_rewards(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Reward>>> {
    require_permission(&app, &headers, Permission::ManageRewards).await?;
    Ok(Json(rewards::list(&app, true).await?))
}

async fn staff_create(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(draft): Json<RewardDraft>,
) -> ApiResult<Json<Reward>> {
    let viewer = require_permission(&app, &headers, Permission::ManageRewards).await?;
    let reward = rewards::create(&app, draft).await?;
    app.audit(
        &viewer.display_name,
        "reward.create",
        &reward.id,
        &reward.draft.title,
    )
    .await?;
    Ok(Json(reward))
}

async fn staff_update(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(draft): Json<RewardDraft>,
) -> ApiResult<Json<Reward>> {
    let viewer = require_permission(&app, &headers, Permission::ManageRewards).await?;
    let reward = rewards::update(&app, id, draft).await?;
    app.audit(
        &viewer.display_name,
        "reward.update",
        &reward.id,
        &reward.draft.title,
    )
    .await?;
    Ok(Json(reward))
}

async fn staff_delete(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let viewer = require_permission(&app, &headers, Permission::ManageRewards).await?;
    rewards::delete(&app, id.clone(), &viewer.display_name).await?;
    app.audit(&viewer.display_name, "reward.delete", &id, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RedemptionQuery {
    status: Option<RedemptionStatus>,
    limit: Option<u32>,
}

/// Default number of redemptions in a list.
const DEFAULT_REDEMPTIONS: u32 = 100;

async fn staff_redemptions(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(query): Query<RedemptionQuery>,
) -> ApiResult<Json<Vec<Redemption>>> {
    require_permission(&app, &headers, Permission::ManageRewards).await?;
    Ok(Json(
        rewards::redemptions(
            &app,
            query.status,
            query.limit.unwrap_or(DEFAULT_REDEMPTIONS),
        )
        .await?,
    ))
}

#[derive(Deserialize)]
struct StatusBody {
    status: RedemptionStatus,
}

async fn staff_set_status(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<StatusBody>,
) -> ApiResult<Json<Redemption>> {
    let viewer = require_permission(&app, &headers, Permission::ManageRewards).await?;
    Ok(Json(
        rewards::set_status(&app, id, body.status, &viewer.display_name).await?,
    ))
}

async fn get_points(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<PointsSettings>> {
    require_permission(&app, &headers, Permission::ManageRewards).await?;
    Ok(Json(rewards::points_settings(&app).await?))
}

async fn save_points(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(settings): Json<PointsSettings>,
) -> ApiResult<Json<PointsSettings>> {
    let viewer = require_permission(&app, &headers, Permission::ManageRewards).await?;
    let saved = rewards::save_points_settings(&app, settings).await?;
    app.audit(&viewer.display_name, "points.settings", "", "")
        .await?;
    Ok(Json(saved))
}

async fn get_streaks(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<StreakSettings>> {
    require_permission(&app, &headers, Permission::ManageRewards).await?;
    Ok(Json(crate::streaks::settings(&app).await?))
}

async fn save_streaks(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(settings): Json<StreakSettings>,
) -> ApiResult<Json<StreakSettings>> {
    let viewer = require_permission(&app, &headers, Permission::ManageRewards).await?;
    let saved = crate::streaks::save_settings(&app, settings)
        .await
        .map_err(|error| match error {
            crate::streaks::StreakError::Internal(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    app.audit(&viewer.display_name, "streaks.settings", "", "")
        .await?;
    Ok(Json(saved))
}

/// Most points staff may give one person at once; keeps a typo from flooding the economy.
const MAX_GRANT: i64 = 1_000_000;

#[derive(Deserialize)]
struct GrantBody {
    person_id: String,
    amount: i64,
}

/// Staff give points by hand, for example to make up for a reward that failed, or take them back
/// with a negative amount, down to nothing.
async fn grant_points(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<GrantBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_permission(&app, &headers, Permission::ManageRewards).await?;
    if body.amount == 0 || !(-MAX_GRANT..=MAX_GRANT).contains(&body.amount) {
        return Err(ApiError::BadRequest(format!(
            "Можна нарахувати чи забрати від 1 до {MAX_GRANT} балів."
        )));
    }
    if crate::people::viewer_by_id(&app, body.person_id.clone())
        .await?
        .is_none()
    {
        return Err(ApiError::NotFound);
    }
    rewards::grant(&app, vec![(body.person_id.clone(), body.amount)]).await?;
    app.audit(
        &viewer.display_name,
        "points.grant",
        &body.person_id,
        &body.amount.to_string(),
    )
    .await?;
    let balance = rewards::balance(&app, &body.person_id).await?;
    Ok(Json(json!({ "balance": balance })))
}

async fn list_tokens(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<AppToken>>> {
    require_owner(&app, &headers).await?;
    Ok(Json(app_tokens::list(&app).await?))
}

#[derive(Deserialize)]
struct TokenBody {
    name: String,
}

async fn create_token(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<TokenBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let name = app_tokens::clean_name(&body.name).map_err(ApiError::BadRequest)?;
    // A token made by hand opens rewards only; the stream key comes only through an approved request.
    let (token, secret) =
        app_tokens::create(&app, name, vec![app_tokens::SCOPE_REWARDS.to_owned()]).await?;
    app.audit(
        &owner.display_name,
        "app_token.create",
        &token.id,
        &token.name,
    )
    .await?;
    // The only time the token itself leaves the server.
    Ok(Json(json!({ "token": token, "secret": secret })))
}

/// Connection requests per address per minute: a few tries, never a flood.
const PAIR_REQUESTS_PER_MINUTE: usize = 6;
/// Collection attempts per address per minute: one every two seconds is enough.
const PAIR_COLLECTS_PER_MINUTE: usize = 60;

#[derive(Deserialize)]
struct PairBody {
    #[serde(default)]
    name: String,
    /// What the program asks to do besides rewards, such as `stream`; older programs send nothing.
    #[serde(default)]
    scopes: Vec<String>,
}

/// A program asks to connect by the site's address. Nothing is granted until the owner approves,
/// and nothing is even taken unless the owner has opened the window for requests.
async fn pair_request(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<PairBody>,
) -> ApiResult<axum::response::Response> {
    use axum::response::IntoResponse;
    let ip = client_ip(&app, &headers, peer.0);
    limit(&app, "app-pair", ip, PAIR_REQUESTS_PER_MINUTE, 60_000)?;
    let from_this_computer = ip.is_loopback();
    let local_admin_url = app
        .config
        .local_url()
        .map(|url| format!("{}/admin#rewards", url.trim_end_matches('/')));
    let started = match crate::app_pairing::request(
        &app,
        &body.name,
        &body.scopes,
        &ip.to_string(),
        from_this_computer,
    ) {
        Ok(started) => started,
        // Closed: say where the owner opens it, so the program can show the way.
        Err(error @ crate::app_pairing::PairError::Closed) => {
            return Ok((
                axum::http::StatusCode::FORBIDDEN,
                Json(json!({
                    "error": error.to_string(),
                    "code": "pairing_closed",
                    "approve_path": "/admin#rewards",
                    "local_admin_url": local_admin_url,
                })),
            )
                .into_response());
        }
        Err(error) => return Err(ApiError::BadRequest(error.to_string())),
    };
    Ok(Json(json!({
        "id": started.id,
        "secret": started.secret,
        "code": started.code,
        "expires_in_ms": started.expires_in_ms,
        // Where the owner approves: the creator's panel, section «Нагороди». The panel is often
        // open only on the computer the site runs on, so its local address comes too.
        "approve_path": "/admin#rewards",
        "local_admin_url": local_admin_url,
    }))
    .into_response())
}

#[derive(Deserialize)]
struct CollectBody {
    id: String,
    secret: String,
}

/// The program asks whether the owner approved; an approved token is handed out once.
async fn pair_collect(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<CollectBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "app-pair-collect",
        client_ip(&app, &headers, peer.0),
        PAIR_COLLECTS_PER_MINUTE,
        60_000,
    )?;
    Ok(Json(match app.pairings.collect(&body.id, &body.secret) {
        crate::app_pairing::Collected::Waiting => json!({ "status": "waiting" }),
        crate::app_pairing::Collected::Token(token) => {
            json!({ "status": "approved", "token": token })
        }
        crate::app_pairing::Collected::Denied => json!({ "status": "denied" }),
        crate::app_pairing::Collected::Gone => json!({ "status": "gone" }),
    }))
}

async fn pair_list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({
        "open_until": app.pairings.open_until(),
        "requests": app.pairings.pending(),
    })))
}

/// The owner opens the window for connection requests for ten minutes.
async fn pair_open(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let until = app.pairings.open();
    app.audit(&owner.display_name, "app_token.pair_window", "", "")
        .await?;
    Ok(Json(json!({ "open_until": until })))
}

async fn pair_close(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    app.pairings.close();
    Ok(Json(json!({ "ok": true })))
}

async fn pair_approve(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let name = crate::app_pairing::approve(&app, &code)
        .await?
        .ok_or_else(|| {
            ApiError::BadRequest(
                "Такого запиту вже немає: попросіть програму підключитися ще раз.".into(),
            )
        })?;
    app.audit(&owner.display_name, "app_token.pair", "", &name)
        .await?;
    Ok(Json(json!({ "ok": true, "name": name })))
}

async fn pair_deny(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({ "ok": crate::app_pairing::deny(&app, &code) })))
}

async fn revoke_token(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !app_tokens::revoke(&app, id.clone()).await? {
        return Err(ApiError::NotFound);
    }
    crate::sessions::changed(&app, &id);
    app.audit(&owner.display_name, "app_token.revoke", &id, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

/// The program behind `Authorization: Bearer sca_…`. Cookies are never looked at here.
async fn require_app(app: &App, headers: &HeaderMap, peer: Peer) -> ApiResult<AppToken> {
    let presented = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim);
    if let Some(presented) = presented
        && let Some(token) = app_tokens::verify(app, presented).await?
    {
        return Ok(token);
    }
    limit(
        app,
        "app-token",
        client_ip(app, headers, peer.0),
        BAD_TOKENS_PER_MINUTE,
        60_000,
    )?;
    Err(ApiError::Unauthorized)
}

async fn app_whoami(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let token = require_app(&app, &headers, peer).await?;
    let settings = rewards::points_settings(&app).await?;
    Ok(Json(json!({
        "token_name": token.name,
        "scopes": token.scopes,
        "site_name": app.site().site_name,
        "points": points_view(&settings, None),
        "api_version": APP_API_VERSION,
    })))
}

/// What OBS needs to stream to this site: the WHIP service, its address and the stream key as the
/// Bearer Token. Only for a token with `stream`, which the owner approved while connecting the
/// program. The key is a secret: never logged, never cached, and each read is in the audit log.
async fn app_stream(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let token = require_app(&app, &headers, peer).await?;
    if !token
        .scopes
        .iter()
        .any(|scope| scope == app_tokens::SCOPE_STREAM)
    {
        return Ok((
            axum::http::StatusCode::FORBIDDEN,
            Json(json!({
                "error": "Цій програмі не дозволено налаштовувати трансляцію. Підключіть її до сайту ще раз: під час підключення сайт попросить дозволу.",
                "code": "stream_not_allowed",
            })),
        )
            .into_response());
    }
    let key = super::media::current_stream_key(&app).await?;
    app.audit(&token.name, "app_token.stream_setup", &token.id, "")
        .await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "service": "whip_custom",
            "server": app.config.absolute("/whip"),
            "bearer_token": key,
        })),
    )
        .into_response())
}

async fn app_rewards(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Reward>>> {
    require_app(&app, &headers, peer).await?;
    Ok(Json(rewards::list(&app, true).await?))
}

async fn app_create(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(draft): Json<RewardDraft>,
) -> ApiResult<Json<Reward>> {
    let token = require_app(&app, &headers, peer).await?;
    let reward = rewards::create(&app, draft).await?;
    app.audit(
        &token.name,
        "reward.create",
        &reward.id,
        &reward.draft.title,
    )
    .await?;
    Ok(Json(reward))
}

async fn app_update(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(draft): Json<RewardDraft>,
) -> ApiResult<Json<Reward>> {
    let token = require_app(&app, &headers, peer).await?;
    let reward = rewards::update(&app, id, draft).await?;
    app.audit(
        &token.name,
        "reward.update",
        &reward.id,
        &reward.draft.title,
    )
    .await?;
    Ok(Json(reward))
}

async fn app_delete(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let token = require_app(&app, &headers, peer).await?;
    rewards::delete(&app, id.clone(), &token.name).await?;
    app.audit(&token.name, "reward.delete", &id, "").await?;
    Ok(Json(json!({ "ok": true })))
}

async fn app_redemptions(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Query(query): Query<RedemptionQuery>,
) -> ApiResult<Json<Vec<Redemption>>> {
    require_app(&app, &headers, peer).await?;
    Ok(Json(
        rewards::redemptions(
            &app,
            query.status,
            query.limit.unwrap_or(DEFAULT_REDEMPTIONS),
        )
        .await?,
    ))
}

async fn app_set_status(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<StatusBody>,
) -> ApiResult<Json<Redemption>> {
    let token = require_app(&app, &headers, peer).await?;
    Ok(Json(
        rewards::set_status(&app, id, body.status, &token.name).await?,
    ))
}

async fn app_events(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    let token = require_app(&app, &headers, peer).await?;
    // Programs only listen here, so nothing they send needs room (the library allows 64 MiB).
    Ok(upgrade
        .max_message_size(APP_FRAME_BYTES)
        .max_frame_size(APP_FRAME_BYTES)
        .read_buffer_size(super::chat::READ_BUFFER_BYTES)
        .on_upgrade(move |socket| async move {
            crate::one_request::alone(run_app_socket(app, socket, token)).await;
        })
        .into_response())
}

/// Version of the program API that `hello` and `whoami` name. Version 2 added `channel_event`;
/// version 3 added the `stream` scope and `GET /api/v1/app/stream`; version 4 added the `clip` kind
/// of `channel_event`. Programs made for older versions skip frames and kinds they do not know and
/// never ask for the new scope, so nothing breaks for them.
const APP_API_VERSION: u32 = 4;

/// The largest frame a program may send on its event socket.
const APP_FRAME_BYTES: usize = 4 * 1024;

/// Events a program needs: new redemptions, handled ones, changes of the reward list, and channel
/// events it may play in OBS.
fn app_frame(published: &crate::app::Published) -> Option<Utf8Bytes> {
    match published.event() {
        ServerEvent::Redemption { .. }
        | ServerEvent::RedemptionStatus { .. }
        | ServerEvent::RewardsChanged => published.frame(),
        ServerEvent::Message { message } => {
            channel_event(message).map(|frame| Utf8Bytes::from(frame.to_string()))
        }
        _ => None,
    }
}

/// A follow, subscription, gift, raid, money or membership on any platform, Donatello donations
/// included, as `{"t": "channel_event", "event": {…}}` (В-621, В-622).
/// RustTheater plays a video for it. Hidden messages, announcements and renames are left out. The
/// kind names are those of the on-screen alerts, so `resub` is a subscription of two or more months.
fn channel_event(message: &ChatView) -> Option<Value> {
    if message.hidden {
        return None;
    }
    if let Some(clip) = &message.clip {
        return Some(clip_event(message, clip));
    }
    let notice = message.notice.as_ref()?;
    let kind = match notice.kind {
        NoticeKind::Follow => "follow",
        NoticeKind::Subscription if notice.count > 1 => "resub",
        NoticeKind::Subscription => "subscription",
        NoticeKind::Gift => "gift",
        NoticeKind::Raid => "raid",
        NoticeKind::Support => "support",
        NoticeKind::Membership => "membership",
        NoticeKind::Milestone => "milestone",
        NoticeKind::Announcement | NoticeKind::Other | NoticeKind::Rename => return None,
    };
    let amount = syrnyk_core::amount::parse(&notice.amount);
    // On this site's own notices `detail` names the service the money came through.
    let service = if message.platform == Platform::SyrnykCast {
        notice.detail.to_lowercase()
    } else {
        String::new()
    };
    Some(json!({
        "t": "channel_event",
        "event": {
            "id": message.id,
            "platform": message.platform,
            "kind": kind,
            "name": message.author,
            "count": notice.count,
            "amount": notice.amount,
            "amount_value": amount.as_ref().map(|amount| amount.value),
            "currency": amount.map(|amount| amount.currency),
            "level": notice.level,
            "service": service,
            "text": message.text,
            "at": message.sent_at_ms,
        },
    }))
}

/// A clip shown in the site's chat (В-121), as a `channel_event` of the kind `clip`: the title is
/// in `text`, and `clip` says where the video and its frame are, relative to the site.
fn clip_event(message: &ChatView, clip: &syrnyk_core::chat::ClipCard) -> Value {
    json!({
        "t": "channel_event",
        "event": {
            "id": message.id,
            "platform": message.platform,
            "kind": "clip",
            "name": message.author,
            "count": 0,
            "amount": "",
            "amount_value": null,
            "currency": null,
            "level": "",
            "service": "",
            "text": clip.title,
            "at": message.sent_at_ms,
            "clip": {
                "id": clip.id,
                "title": clip.title,
                "duration_ms": clip.duration_ms,
                "video": format!("/api/v1/kept-clips/{}/video", clip.id),
                "frame": format!("/api/v1/kept-clips/{}/frame", clip.id),
            },
        },
    })
}

async fn run_app_socket(app: Arc<App>, socket: WebSocket, token: AppToken) {
    let mut changes = app.rights_changed.subscribe();
    let mut events = app.events.subscribe();
    let (mut sender, mut receiver) = socket.split();
    let hello = json!({ "t": "hello", "token_name": token.name, "api_version": APP_API_VERSION })
        .to_string();
    if !super::deliver(&mut sender, Message::Text(hello.into())).await {
        return;
    }
    let mut ping = tokio::time::interval(PING_INTERVAL);
    let mut heard = tokio::time::Instant::now();
    loop {
        tokio::select! {
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                // Programs only listen here; anything they send, pongs included, only shows that
                // they are still there.
                Some(Ok(_)) => heard = tokio::time::Instant::now(),
            },
            event = events.recv() => match event {
                Ok(published) => {
                    let Some(frame) = app_frame(&published) else { continue };
                    if !super::deliver(&mut sender, Message::Text(frame)).await {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    // The program reloads the queue after reconnecting, so nothing is lost.
                    let _ = super::deliver(&mut sender, Message::Close(None)).await;
                    return;
                }
                Err(RecvError::Closed) => return,
            },
            // A program whose token was taken back must not go on listening.
            change = changes.recv() => {
                let about_it = match change {
                    Ok(id) => id == token.id,
                    Err(RecvError::Lagged(_)) => true,
                    Err(RecvError::Closed) => return,
                };
                if about_it && matches!(app_tokens::works(&app, token.id.clone()).await, Ok(false)) {
                    let _ = super::deliver(&mut sender, Message::Close(None)).await;
                    return;
                }
            }
            _ = ping.tick() => {
                if heard.elapsed() > PING_INTERVAL * 3
                    || !super::deliver(&mut sender, Message::Ping(Vec::new().into())).await
                {
                    return;
                }
            }
        }
    }
}
