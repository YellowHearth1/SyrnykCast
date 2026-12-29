//! Routes of chat stickers (requirements В-182 and В-435): the set and its price for a viewer,
//! sending one, and the streamer's set and settings. Also who may use the channel's stickers and
//! emoji (В-745, В-747) and the fundraising goal that opens them to everybody (В-746).

use super::admin::{require_uploader, store_checked_upload, valid_emote_name};
use super::{
    ApiError, ApiResult, Peer, client_ip, current_viewer, limit, require_owner, require_permission,
    require_viewer,
};
use crate::app::App;
use crate::images::{ImageKind, MAX_UPLOAD_BYTES};
use crate::sticker_access::{self, EmojiSettings};
use crate::stickers::{self, SendError, StickerInfo, StickerSettings};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::HeaderMap;
use axum::middleware;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;
use syrnyk_core::sticker_access::{Access, Marks, SetKind, Verdict};

const MINUTE_MS: u64 = 60_000;
/// Stickers sent per address per minute, on top of the chat's own pace; generous for a household
/// behind one address.
const SENDS_PER_MINUTE: usize = 30;
/// Uploads per address per minute, as for emoji.
const UPLOADS_PER_MINUTE: usize = 30;

pub(super) fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    let uploads = Router::new()
        .route("/api/v1/admin/stickers/{name}", post(upload).delete(remove))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(app),
            require_uploader,
        ));
    Router::new()
        .merge(uploads)
        .route("/api/v1/stickers", get(offer))
        .route("/api/v1/me/stickers", post(send))
        .route("/api/v1/admin/stickers", get(overview).put(save_settings))
        .route("/api/v1/goal", get(goal))
        .route(
            "/api/v1/admin/sticker-access",
            get(access_overview).put(save_access),
        )
        .route("/api/v1/admin/sticker-access/preset", put(save_preset))
        .route("/api/v1/admin/set-marks", put(save_marks))
        .route("/api/v1/admin/goal", post(start_goal).delete(end_goal))
        .route("/api/v1/admin/goal/adjust", post(adjust_goal))
        .route(
            "/api/v1/admin/goal/archive/{started_at}",
            axum::routing::delete(forget_goal),
        )
}

impl From<SendError> for ApiError {
    fn from(error: SendError) -> Self {
        match error {
            SendError::App(error) | SendError::Chat(crate::chat::ChatRefusal::Internal(error)) => {
                error.into()
            }
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// The set, and what one sticker costs the person asking.
/// The channel's stickers with the marks viewers see on each (В-768, В-769).
fn with_marks(list: Vec<StickerInfo>, marks: &crate::set_marks::ChannelMarks) -> Vec<Value> {
    list.into_iter()
        .map(|sticker| {
            let shown = marks.shown(SetKind::Stickers, &sticker.name);
            let mut value = json!(sticker);
            value["marks"] = json!(shown);
            value
        })
        .collect()
}

async fn offer(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let settings = stickers::settings(&app).await?;
    let viewer = current_viewer(&app, &headers).await?;
    // A subscriber's own packs and the packs they added (В-457, В-458), ready pictures only.
    let packs = match &viewer {
        Some(viewer) if crate::packs::allowed(&app, &viewer.id).await?.is_ok() => {
            let (own, added, _) = crate::packs::mine(&app, viewer.id.clone()).await?;
            let ready = |mut pack: crate::packs::Pack| {
                pack.items.retain(|item| item.state == "ready");
                pack
            };
            let stickers_only = |pack: &crate::packs::Pack| pack.kind == "stickers";
            Some((
                own.into_iter()
                    .chain(added)
                    .filter(stickers_only)
                    .map(ready)
                    .collect::<Vec<_>>(),
                crate::packs::saved(&app, viewer.id.clone()).await?,
            ))
        }
        _ => None,
    };
    let (packs, saved) = match packs {
        Some((packs, saved)) => (Some(packs), Some(saved)),
        None => (None, None),
    };
    if !settings.enabled && packs.is_none() {
        return Ok(Json(json!({ "enabled": false })));
    }
    let cost = match &viewer {
        Some(viewer) => stickers::price_for(&app, settings, &viewer.id).await?,
        None => i64::from(settings.price),
    };
    let verdict = sticker_access::verdict(
        &app,
        SetKind::Stickers,
        viewer.as_ref().map(|viewer| viewer.id.as_str()),
    )
    .await?;
    Ok(Json(json!({
        "enabled": true,
        "channel": settings.enabled,
        // The channel's set is kept for subscribers and this person is not one (В-745).
        "locked": verdict != Verdict::Allowed,
        "terms": sticker_access::terms(&app, SetKind::Stickers).await?,
        "goal": crate::fund_goal::public(&app).await?,
        // On a free site nothing costs anything (requirement В-588).
        "price": if app.site().free_site { 0 } else { settings.price },
        "cost": cost,
        "currency": crate::wallet::settings(&app).await?,
        "stickers": if settings.enabled {
            with_marks(stickers::list(&app).await?, &crate::set_marks::load(&app).await?)
        } else {
            Vec::new()
        },
        "packs": packs,
        "saved": saved,
    })))
}

#[derive(Deserialize)]
struct SendBody {
    name: String,
    /// A subscriber's pack the sticker comes from; the channel's set when absent.
    #[serde(default)]
    pack: Option<String>,
    /// The picture of a sticker the person saved from the chat (В-453).
    #[serde(default)]
    saved: Option<String>,
}

async fn send(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<SendBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "sticker",
        client_ip(&app, &headers, peer.0),
        SENDS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    // Roles and bans may have changed since the page loaded, so they are read again.
    let current = crate::people::viewer_by_id(&app, viewer.id.clone())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    let (cost, item) = match (&body.pack, &body.saved) {
        (_, Some(hash)) => (
            stickers::send_saved(&app, &current, hash).await?,
            format!("s:{hash}"),
        ),
        (Some(pack), None) => (
            stickers::send_from_pack(&app, &current, pack, &body.name).await?,
            format!("p:{pack}:{}", body.name),
        ),
        (None, None) => (
            stickers::send(&app, &current, &body.name).await?,
            format!("c:{}", body.name),
        ),
    };
    crate::menu_usage::record(&app, &current.id, crate::menu_usage::Kind::Sticker, &item).await;
    Ok(Json(json!({ "cost": cost })))
}

/// The streamer's set, settings and the limits of a prepared file.
async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageEmotes).await?;
    Ok(Json(json!({
        "settings": stickers::settings(&app).await?,
        "stickers": stickers::list(&app).await?,
        "limits": ImageKind::Sticker.limits(),
        "max": stickers::MAX_STICKERS,
    })))
}

/// The sticker card of the admin page: the switch, the price and, when sent, who may use them.
#[derive(Deserialize)]
struct StickerSettingsBody {
    enabled: bool,
    price: u32,
    /// Kept as stored when absent, so the price card never undoes the access card.
    #[serde(default)]
    access: Option<Access>,
}

/// Switching stickers on and their price are the owner's: the price is the channel's money.
async fn save_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<StickerSettingsBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let stored = stickers::settings(&app).await?;
    let settings = StickerSettings {
        enabled: body.enabled,
        price: body.price,
        access: body.access.unwrap_or(stored.access),
    };
    stickers::save_settings(&app, settings).await?;
    app.audit(&owner.display_name, "sticker_settings", "", "")
        .await?;
    Ok(Json(serde_json::to_value(settings)?))
}

/// The fundraising goal as viewers see it; `null` when there is none or the site is free.
pub(super) async fn goal(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({
        "goal": crate::fund_goal::public(&app).await?,
        "currency": crate::wallet::settings(&app).await?,
        // Where viewers give towards the goal: the channel's Donatello page, when it is known.
        "donatello_url": super::subscriptions::donatello_url(&app),
        // The streamer's monobank jar and how full it is (В-629).
        "jar": crate::monobank::public_progress(&app).await?,
        // The jar with a window of choices: a GIF, a sound, a vote or a video by a code (В-578).
        "jar_choice": crate::donation_codes::jar(&app)
            .await?
            .map(|(title, url)| json!({ "title": title, "url": url })),
        // Earlier goals and what each raised (В-629).
        "archive": crate::fund_goal::archive(&app).await?,
        // The streamer's ПриватБанк envelope, with a QR code of its link (В-628).
        "envelope": envelope_view(&app).await?,
    })))
}

/// The envelope as viewers see it; none on a free site, which takes no money.
async fn envelope_view(app: &App) -> ApiResult<Option<Value>> {
    if app.site().free_site {
        return Ok(None);
    }
    Ok(crate::privat_envelope::load(app).await?.map(|envelope| {
        json!({
            "title": envelope.title,
            "url": envelope.url,
            "raised": envelope.raised,
            "goal": envelope.goal,
            "percent": envelope.percent(),
            "updated_at": envelope.updated_at,
            "qr": crate::qr::public_code(&envelope.url),
        })
    }))
}

/// Takes an earlier goal out of the archive.
async fn forget_goal(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    axum::extract::Path(started_at): axum::extract::Path<i64>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if crate::fund_goal::forget(&app, &owner.display_name, started_at).await? {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError::NotFound)
    }
}

/// The owner's card: who uses the channel's emoji and stickers, and the goal.
async fn access_overview(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let goal = crate::fund_goal::load(&app).await?;
    let switches = sticker_access::switches(&app).await?;
    Ok(Json(json!({
        "emoji": switches.emoji,
        "stickers": switches.stickers,
        "packs": switches.packs,
        "preset": sticker_access::Preset::matching(switches),
        "free_site": app.site().free_site,
        "subscriptions": crate::subscriptions::settings(&app).await?.enabled,
        "goal": goal.active.then(|| crate::fund_goal::GoalView::from(&goal)),
        "archive": crate::fund_goal::archive(&app).await?,
        "currency": crate::wallet::settings(&app).await?,
        "marks": crate::set_marks::load(&app).await?,
    })))
}

/// The streamer's marks on a whole set, or on one picture when `name` is given (В-768, В-769).
#[derive(Deserialize)]
struct MarksBody {
    kind: SetKind,
    #[serde(default)]
    name: Option<String>,
    #[serde(flatten)]
    marks: Marks,
}

/// Marks the channel's emoji or stickers: the streamer is their author.
async fn save_marks(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<MarksBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    match body.name {
        Some(name) => {
            if !valid_emote_name(&name) {
                return Err(ApiError::NotFound);
            }
            crate::set_marks::mark_item(&app, &owner.display_name, body.kind, &name, body.marks)
                .await?;
        }
        None => {
            crate::set_marks::mark_set(&app, &owner.display_name, body.kind, body.marks).await?;
        }
    }
    Ok(Json(
        json!({ "marks": crate::set_marks::load(&app).await? }),
    ))
}

#[derive(Deserialize)]
struct AccessBody {
    emoji: Access,
    stickers: Access,
}

/// Keeping the channel's emoji or stickers for subscribers is the owner's: it is about money.
async fn save_access(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AccessBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    sticker_access::save_emoji_settings(
        &app,
        &owner.display_name,
        EmojiSettings { access: body.emoji },
    )
    .await?;
    let settings = StickerSettings {
        access: body.stickers,
        ..stickers::settings(&app).await?
    };
    stickers::save_settings(&app, settings).await?;
    app.audit(
        &owner.display_name,
        "sticker_access",
        "",
        body.stickers.as_str(),
    )
    .await?;
    Ok(Json(
        json!({ "emoji": body.emoji, "stickers": body.stickers }),
    ))
}

#[derive(Deserialize)]
struct PresetBody {
    preset: sticker_access::Preset,
}

/// A ready rule set fills the subscription's switches in one press (В-774). It is the owner's,
/// like each switch: it is about money.
async fn save_preset(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<PresetBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let switches = sticker_access::apply_preset(&app, &owner.display_name, body.preset).await?;
    Ok(Json(json!({
        "emoji": switches.emoji,
        "stickers": switches.stickers,
        "packs": switches.packs,
        "preset": body.preset,
    })))
}

#[derive(Deserialize)]
struct GoalBody {
    #[serde(default)]
    title: String,
    target: u32,
    /// The Donatello collection whose donations count; empty counts every donation.
    #[serde(default)]
    donatello_goal: String,
}

/// Starts a new goal; what was raised before starts again from zero.
async fn start_goal(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<GoalBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if app.site().free_site {
        return Err(ApiError::BadRequest(
            "Сайт безплатний: наліпки й емоджі й так доступні всім, ціль не потрібна.".into(),
        ));
    }
    let view = crate::fund_goal::start(
        &app,
        &owner.display_name,
        &body.title,
        body.target,
        &body.donatello_goal,
    )
    .await?
    .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(serde_json::to_value(view)?))
}

/// Ends the goal; a reached one stops opening the channel's sets.
async fn end_goal(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::fund_goal::end(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct AdjustBody {
    amount: i64,
}

/// Adds money that came another way, or takes a mistaken sum away.
async fn adjust_goal(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AdjustBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let view = crate::fund_goal::adjust(&app, &owner.display_name, body.amount)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(serde_json::to_value(view)?))
}

#[derive(Deserialize)]
struct UploadQuery {
    /// `auto` compresses with FFmpeg, `manual` keeps a file that already meets the limits.
    #[serde(default)]
    mode: String,
    /// The owner adds a picture the nudity filter refused by mistake.
    #[serde(default)]
    force: bool,
}

async fn upload(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    Query(query): Query<UploadQuery>,
    peer: Peer,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageEmotes).await?;
    limit(
        &app,
        "upload",
        client_ip(&app, &headers, peer.0),
        UPLOADS_PER_MINUTE,
        MINUTE_MS,
    )?;
    if !valid_emote_name(&name) {
        return Err(ApiError::BadRequest(
            "Назва: 2–32 літери, цифри або _.".into(),
        ));
    }
    let raw_hash = crate::crypto::sha256_hex(&body);
    let (hash, info, size) = store_checked_upload(
        &app,
        ImageKind::Sticker,
        &query.mode,
        body.to_vec(),
        query.force && actor.is_owner(),
    )
    .await?;
    // A byte-for-byte copy of somebody else's protected picture is refused (В-767).
    if crate::set_marks::foreign_protected(
        &app,
        vec![raw_hash, hash.clone()],
        actor.id.clone(),
        true,
    )
    .await?
    {
        return Err(ApiError::BadRequest(
            crate::set_marks::COPY_REFUSED.to_owned(),
        ));
    }
    let sticker = StickerInfo {
        name: name.clone(),
        hash: hash.clone(),
        animated: info.animated,
        bytes: i64::try_from(size).unwrap_or(i64::MAX),
    };
    if !stickers::store(&app, sticker, &actor.display_name).await? {
        return Err(ApiError::BadRequest(format!(
            "У наборі вже {} наліпок. Приберіть якусь, щоб додати нову.",
            stickers::MAX_STICKERS
        )));
    }
    app.audit(&actor.display_name, "sticker_saved", &name, "")
        .await?;
    Ok(Json(json!({
        "name": name, "hash": hash, "bytes": size, "animated": info.animated,
        "width": info.width, "height": info.height,
    })))
}

async fn remove(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageEmotes).await?;
    if !stickers::remove(&app, &name).await? {
        return Err(ApiError::NotFound);
    }
    crate::set_marks::forget_item(&app, SetKind::Stickers, &name).await?;
    app.audit(&actor.display_name, "sticker_deleted", &name, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}
