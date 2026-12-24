//! The wallet and subscriptions: the tiers and the currency, a viewer's
//! code, wallet and purchases, the subscribers, and the streamer's tools.

use super::{ApiError, ApiResult, require_owner, require_viewer};
use crate::app::App;
use crate::subscriptions::{self, Refusal};
use crate::wallet;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::subscriptions::{BADGE_MONTHS, MAX_MONTHS, PERIOD_DAYS, SubscriptionSettings};
use syrnyk_core::wallet::CurrencySettings;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/subscriptions", get(offer))
        .route("/api/v1/subscribers", get(subscribers))
        .route("/api/v1/me/subscription", get(mine).post(buy))
        .route("/api/v1/me/subscription/quote", get(quote))
        .route("/api/v1/me/subscription/gift", post(gift))
        .route("/api/v1/admin/subscriptions", get(settings).put(save))
        .route("/api/v1/admin/currency", get(currency).put(save_currency))
        .route("/api/v1/admin/subscriptions/people/{id}", get(person))
        .route("/api/v1/admin/subscriptions/grant", post(grant))
        .route("/api/v1/admin/subscriptions/trial", post(trial))
        .route(
            "/api/v1/admin/wallet/missed-donation",
            post(missed_donation),
        )
        .route("/api/v1/admin/subscriptions/revoke", post(revoke))
        .route("/api/v1/admin/wallet/adjust", post(adjust))
}

/// Where people top their wallets up: the channel's Donatello page, when Donatello is connected.
pub(super) fn donatello_url(app: &App) -> Option<String> {
    crate::donatello::status(app)
        .filter(|status| !status.page.is_empty())
        .map(|status| format!("https://donatello.to/{}", status.page))
}

/// A page opened before the site became free may still offer a subscription; the viewer gets the
/// plain reason instead of a failure (В-588).
fn refuse_on_free_site(app: &App) -> ApiResult<()> {
    if app.site().free_site {
        return Err(ApiError::FreeSite);
    }
    Ok(())
}

/// What the «Підписатися» window shows to everybody.
async fn offer(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let settings = subscriptions::settings(&app).await?;
    let url = donatello_url(&app);
    // Wallets fill through Donatello or the streamer's monobank jar, by the code in the message.
    let jar = crate::monobank::top_up_url(&app);
    let currency = wallet::settings(&app).await?;
    // Or by a transfer to the streamer's ПриватБанк sole-trader account, which the server reads
    // itself, when the streamer wrote where to send it (В-628).
    let transfer_auto =
        crate::privatbank::status(&app).is_some() && !currency.transfer_details.is_empty();
    Ok(Json(json!({
        "enabled": settings.enabled && (url.is_some() || jar.is_some() || transfer_auto),
        "transfer_auto": transfer_auto,
        // Pages word their texts by it: on a free site nobody is called a subscriber (В-588).
        "free_site": app.site().free_site,
        "tiers": settings.tiers,
        "period_days": PERIOD_DAYS,
        "max_months": MAX_MONTHS,
        "donatello_url": url,
        "monobank_url": jar,
        "badge_months": BADGE_MONTHS,
        "badge_images": settings.badge_images,
        "currency": currency,
        // Gifts happen live only (В-433, В-434).
        "gifts_open": crate::lifecycle::public_status(&app).live,
    })))
}

pub(super) async fn subscribers(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let settings = subscriptions::settings(&app).await?;
    if !settings.enabled {
        return Ok(Json(json!([])));
    }
    Ok(Json(serde_json::to_value(
        subscriptions::subscribers(&app).await?,
    )?))
}

/// The signed-in viewer's code for donation messages, wallet, its history and subscription.
async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    // A free site has no currency: no code, wallet or subscription to show (requirement В-588).
    refuse_on_free_site(&app)?;
    Ok(Json(json!({
        "code": wallet::code_for(&app, viewer.id.clone()).await?,
        "balance": wallet::balance(&app, viewer.id.clone()).await?,
        "history": wallet::history(&app, viewer.id.clone()).await?,
        "status": subscriptions::status(&app, viewer.id).await?,
    })))
}

#[derive(Deserialize)]
struct Purchase {
    tier: usize,
    months: u32,
}

/// What a purchase would cost the viewer now: the window asks before the button is pressed.
async fn quote(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Query(purchase): Query<Purchase>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    refuse_on_free_site(&app)?;
    let (quote, balance) =
        subscriptions::quote(&app, viewer.id, purchase.tier, purchase.months).await?;
    Ok(Json(match quote {
        Ok(quote) => json!({
            "cost": quote.cost,
            "upgrade_cost": quote.upgrade_cost,
            "balance": balance,
            "enough": balance >= quote.cost,
        }),
        Err(error) => json!({ "balance": balance, "error": error.to_string() }),
    }))
}

/// Buys a subscription from the viewer's wallet.
async fn buy(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(purchase): Json<Purchase>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    refuse_on_free_site(&app)?;
    match subscriptions::buy(&app, viewer.id.clone(), purchase.tier, purchase.months).await? {
        Ok(_) => Ok(Json(json!({
            "balance": wallet::balance(&app, viewer.id.clone()).await?,
            "status": subscriptions::status(&app, viewer.id).await?,
        }))),
        Err(refusal) => Err(ApiError::BadRequest(refusal_text(&app, refusal).await?)),
    }
}

#[derive(Deserialize)]
struct GiftBody {
    person_id: String,
    tier: usize,
}

/// Gives a month of a tier to someone from the chat, paid from the viewer's wallet.
async fn gift(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<GiftBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    refuse_on_free_site(&app)?;
    let live = crate::lifecycle::public_status(&app).live;
    subscriptions::gift(&app, viewer.id.clone(), body.person_id, body.tier, live)
        .await?
        .map_err(|refusal| ApiError::BadRequest(refusal.to_string()))?;
    Ok(Json(
        json!({ "balance": wallet::balance(&app, viewer.id).await? }),
    ))
}

/// The viewer's reason, with amounts in the channel's currency.
async fn refusal_text(app: &App, refusal: Refusal) -> ApiResult<String> {
    Ok(match refusal {
        Refusal::Off => "Підписки на цьому каналі зараз вимкнені.".to_owned(),
        Refusal::Rules(error) => error.to_string(),
        Refusal::NotEnough { cost, balance } => {
            let currency = wallet::settings(app).await?;
            format!(
                "Не вистачає: потрібно {}, а в гаманці {}. Поповніть його донатом із кодом.",
                currency.amount(cost),
                currency.amount(balance)
            )
        }
    })
}

async fn settings(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let currency = wallet::settings(&app).await?;
    Ok(Json(json!({
        "settings": subscriptions::stored_settings(&app).await?,
        "free_site": app.site().free_site,
        // Some way fills the wallets: Donatello, a monobank jar or the ПриватБанк sole-trader
        // account with its details written for viewers.
        "donatello_connected": crate::donatello::status(&app).is_some()
            || crate::monobank::top_up_url(&app).is_some()
            || (crate::privatbank::status(&app).is_some() && !currency.transfer_details.is_empty()),
        "currency": currency,
        "subscribers": subscriptions::subscribers(&app).await?,
    })))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<SubscriptionSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = subscriptions::save_settings(&app, &owner.display_name, body)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(serde_json::to_value(saved)?))
}

async fn currency(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(wallet::settings(&app).await?)?))
}

async fn save_currency(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<CurrencySettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = wallet::save_settings(&app, &owner.display_name, body)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(serde_json::to_value(saved)?))
}

/// One person's wallet and subscription, for the streamer's tools.
async fn person(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({
        "balance": wallet::balance(&app, id.clone()).await?,
        "history": wallet::history(&app, id.clone()).await?,
        "status": subscriptions::status(&app, id.clone()).await?,
        "journal": subscriptions::journal(&app, id).await?,
    })))
}

#[derive(Deserialize)]
struct GrantBody {
    person_id: String,
    tier: usize,
    #[serde(default)]
    months: u32,
    /// Why, for the streamer's own journal.
    #[serde(default)]
    note: String,
}

/// Gives a subscription, or moves a running one to another tier.
async fn grant(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<GrantBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    subscriptions::grant(
        &app,
        &owner.display_name,
        body.person_id.clone(),
        body.tier,
        body.months,
    )
    .await?
    .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    subscriptions::note(&app, &owner.display_name, &body.person_id, &body.note).await?;
    Ok(Json(json!({
        "status": subscriptions::status(&app, body.person_id).await?,
    })))
}

#[derive(Deserialize)]
struct PersonBody {
    person_id: String,
}

/// Ends a subscription now.
async fn revoke(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<PersonBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let ended = subscriptions::revoke(&app, &owner.display_name, body.person_id).await?;
    if !ended {
        return Err(ApiError::BadRequest(
            "У людини немає чинної підписки.".to_owned(),
        ));
    }
    Ok(Json(json!({ "ended": true })))
}

#[derive(Deserialize)]
struct AdjustBody {
    person_id: String,
    amount: i64,
    #[serde(default)]
    note: String,
}

/// Who gets a trial, at which tier and until when.
#[derive(Deserialize)]
struct TrialBody {
    person_id: String,
    tier: usize,
    /// End of the chosen day in the streamer's own time, Unix milliseconds.
    until: i64,
    /// Why, for the streamer's own journal.
    #[serde(default)]
    note: String,
}

/// A trial until a chosen day, which ends by itself (requirement В-585).
async fn trial(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<TrialBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    subscriptions::grant_trial(
        &app,
        &owner.display_name,
        body.person_id.clone(),
        body.tier,
        body.until,
    )
    .await?
    .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    subscriptions::note(&app, &owner.display_name, &body.person_id, &body.note).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct MissedBody {
    person_id: String,
    hryvnias: u32,
    reason: String,
}

/// A Donatello donation that went through but never reached the wallet (requirement В-585).
async fn missed_donation(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<MissedBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let credited = wallet::credit_missed_donation(
        &app,
        &owner.display_name,
        body.person_id,
        body.hryvnias,
        &body.reason,
    )
    .await?
    .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(json!({
        "credited": credited,
        "shown": wallet::settings(&app).await?.amount(credited),
    })))
}

/// Adds to or takes from a wallet by hand.
async fn adjust(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AdjustBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let balance = wallet::adjust(
        &app,
        &owner.display_name,
        body.person_id,
        body.amount,
        &body.note,
    )
    .await?
    .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(json!({ "balance": balance })))
}
