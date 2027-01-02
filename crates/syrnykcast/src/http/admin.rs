//! Settings pages available to the owner and staff.

use super::media::{current_stream_key, rotate_stream_key};
use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_permission};
use crate::app::App;
use crate::crypto::{random_id, sha256_hex};
use crate::images::{ImageInfo, ImageKind, MAX_UPLOAD_BYTES, check_prepared, inspect, optimize};
use crate::linked::{account_key, load_account};
use crate::oauth::{self, ProviderKeys};
use crate::probe_helper::{ProbeRequest, uploads_dir};
use crate::settings::SiteSettings;
use crate::webhooks::{self, NewWebhook};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::HeaderMap;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, PoisonError};
use syrnyk_bridge::{AccountKind, ModerationCommand};
use syrnyk_core::chat::Platform;
use syrnyk_core::filter::{RuleSet, WordRule};
use syrnyk_core::roles::{BuiltinRole, Permission};
use syrnyk_media::presets::{QUALITY_PRESETS, Targets, recommend};
use syrnyk_media::probe;

const ACCOUNT_KINDS: [AccountKind; 3] = [
    AccountKind::TwitchBot,
    AccountKind::TwitchBroadcaster,
    AccountKind::YouTubeBot,
];
const MAX_SEARCH_RESULTS: i64 = 30;
/// Roles a site keeps, the built-in ones included.
const MAX_ROLES: i64 = 40;
/// Changes of the stream title and game accepted per minute.
const MAX_STREAM_CHANGES: usize = 30;
const MINUTE_MS: u64 = 60_000;

/// Uploads are refused before their body is read, so strangers cannot fill the server's memory.
pub(super) async fn require_uploader(
    State(app): State<Arc<App>>,
    request: Request,
    next: Next,
) -> Response {
    match require_permission(&app, request.headers(), Permission::ManageEmotes).await {
        Ok(_) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

pub(super) fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    let uploads = Router::new()
        .route(
            "/api/v1/admin/emotes/{name}",
            post(upload_emote).delete(remove_emote),
        )
        .route(
            "/api/v1/admin/channel-image/{kind}",
            post(upload_channel_image),
        )
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(app),
            require_uploader,
        ));
    Router::new()
        .merge(uploads)
        .route("/api/v1/admin/overview", get(overview))
        .route("/api/v1/admin/summary", get(summary))
        .route("/api/v1/admin/settings", put(save_settings))
        .route("/api/v1/admin/stream", put(save_stream))
        .route("/api/v1/admin/stream/recent", get(recent_streams))
        .route("/api/v1/admin/rules", get(get_rules).put(save_rules))
        .route(
            "/api/v1/admin/providers/{id}",
            put(save_provider).delete(remove_provider),
        )
        .route("/api/v1/admin/accounts/{kind}", delete(unlink_account))
        .route(
            "/api/v1/admin/accounts/{kind}/device",
            get(device_state).post(device_start).delete(device_cancel),
        )
        .route(
            "/api/v1/admin/donatello",
            get(donatello_status)
                .put(donatello_connect)
                .delete(donatello_disconnect),
        )
        .route(
            "/api/v1/admin/donatello/board",
            get(donatello_board_settings).put(donatello_board_save),
        )
        .route("/api/v1/donatello/board", get(donatello_board))
        .route(
            "/api/v1/admin/monobank",
            get(monobank_status)
                .put(monobank_connect)
                .delete(monobank_disconnect),
        )
        .route("/api/v1/admin/monobank/jars", post(monobank_jars))
        .route("/api/v1/admin/monobank/shown", put(monobank_jar_shown))
        .route(
            "/api/v1/monobank/hook/{secret}",
            get(monobank_hook_check).post(monobank_hook),
        )
        .route(
            "/api/v1/admin/donatello/callback",
            get(donatello_callback_setup)
                .post(donatello_callback_on)
                .delete(donatello_callback_off),
        )
        .route("/api/v1/donatello/callback", post(donatello_callback))
        .route(
            "/api/v1/admin/kofi",
            get(kofi_setup).put(kofi_connect).delete(kofi_disconnect),
        )
        .route(crate::kofi::WEBHOOK_PATH, post(kofi_webhook))
        .route(
            "/api/v1/admin/foreign-support",
            get(foreign_support).put(save_foreign_support),
        )
        .route(
            "/api/v1/admin/patreon",
            get(patreon_setup)
                .put(patreon_connect)
                .delete(patreon_disconnect),
        )
        .route(crate::patreon::WEBHOOK_PATH, post(patreon_webhook))
        .route(
            "/api/v1/admin/spelling",
            get(spelling).put(save_spelling).post(check_spelling),
        )
        .route(
            "/api/v1/admin/buy-me-a-coffee",
            get(buy_me_a_coffee_setup)
                .put(buy_me_a_coffee_connect)
                .delete(buy_me_a_coffee_disconnect),
        )
        .route(
            crate::buy_me_a_coffee::WEBHOOK_PATH,
            post(buy_me_a_coffee_webhook),
        )
        .route("/api/v1/admin/stream-key", post(new_stream_key))
        .route("/api/v1/admin/hardware", post(hardware))
        .route("/api/v1/admin/hardware/benchmark", post(run_benchmark))
        .route("/api/v1/admin/hardware/speeds", post(run_speeds))
        .route(
            "/api/v1/admin/webhooks",
            get(list_webhooks).post(create_webhook),
        )
        .route("/api/v1/admin/webhooks/{id}", delete(remove_webhook))
        .route("/api/v1/admin/webhooks/{id}/test", post(test_webhook))
        .route(
            "/api/v1/admin/webhooks/{id}/deliveries",
            get(webhook_deliveries),
        )
        .route("/api/v1/admin/people", get(search_people))
        .route("/api/v1/admin/people/{id}", put(update_person))
        .route("/api/v1/admin/roles", get(list_roles).post(save_role))
        .route("/api/v1/admin/roles/{id}", delete(delete_role))
        .route("/api/v1/emotes", get(list_emotes))
        .route("/api/v1/admin/emote-categories", put(save_categories))
        .route("/api/v1/admin/emote-category", put(set_emote_category))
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

/// Runs a compression job in the isolated helper when it is available.
async fn compress(app: &App, kind: ImageKind, name: &str) -> ApiResult<()> {
    let result = match app.probe.get() {
        Some(helper) => {
            let answer = helper
                .request(&ProbeRequest::Optimize {
                    kind,
                    name: name.to_owned(),
                })
                .await;
            match answer {
                Some(value) if value["ok"] == true => Ok(()),
                Some(value) => Err(value["error"]
                    .as_str()
                    .unwrap_or("Не вдалося стиснути файл.")
                    .to_owned()),
                None => Err("Обробка зображень зараз недоступна.".to_owned()),
            }
        }
        None => {
            let folder = uploads_dir(&app.config.data_dir);
            optimize(
                &app.config.media.ffmpeg,
                &folder.join(format!("{name}.src")),
                &folder.join(format!("{name}.webp")),
                kind,
            )
            .await
        }
    };
    result.map_err(ApiError::BadRequest)
}

/// Turns an upload into a stored picture and returns its hash and facts.
pub(super) async fn store_upload(
    app: &App,
    kind: ImageKind,
    mode: &str,
    body: Vec<u8>,
) -> ApiResult<(String, ImageInfo, usize)> {
    store_checked_upload(app, kind, mode, body, false).await
}

/// Emoji, stickers and alert pictures go past the nudity filter (requirement В-454).
const fn filtered(kind: ImageKind) -> bool {
    matches!(
        kind,
        ImageKind::Emote | ImageKind::Sticker | ImageKind::Alert
    )
}

/// Prepares the upload's frames in the isolated helper when it is available.
async fn prepare_frames(app: &App, name: &str) -> Result<(), String> {
    match app.probe.get() {
        Some(helper) => match helper
            .request(&ProbeRequest::Frames {
                name: name.to_owned(),
            })
            .await
        {
            Some(value) if value["ok"] == true => Ok(()),
            Some(value) => Err(value["error"]
                .as_str()
                .unwrap_or("Фільтр не зміг прочитати цю картинку.")
                .to_owned()),
            None => Err("Обробка зображень зараз недоступна.".to_owned()),
        },
        None => {
            let folder = uploads_dir(&app.config.data_dir);
            crate::images::frames_for_check(
                &app.config.media.ffmpeg,
                &folder.join(format!("{name}.src")),
                &folder.join(format!("{name}.rgb")),
            )
            .await
        }
    }
}

/// What the nudity filter doubts in an upload, in plain words, or `None` when it found nothing
/// or is not installed.
pub(crate) async fn nudity_doubt(app: &App, body: &[u8]) -> ApiResult<Option<String>> {
    let settings = crate::nudity::settings(app).await?;
    if !settings.enabled || !crate::nudity::installed(app) {
        return Ok(None);
    }
    let folder = uploads_dir(&app.config.data_dir);
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|_| ApiError::Internal)?;
    let name = random_id()?;
    let source = folder.join(format!("{name}.src"));
    let frames_file = folder.join(format!("{name}.rgb"));
    tokio::fs::write(&source, body)
        .await
        .map_err(|_| ApiError::Internal)?;
    let prepared = prepare_frames(app, &name).await;
    let frames = tokio::fs::read(&frames_file).await;
    // Temporary files may be absent after a failed run.
    let _ = tokio::fs::remove_file(&source).await;
    let _ = tokio::fs::remove_file(&frames_file).await;
    prepared.map_err(ApiError::BadRequest)?;
    let frames = frames
        .ok()
        .filter(|frames| !frames.is_empty() && frames.len() % crate::nudity::FRAME_BYTES == 0)
        .ok_or_else(|| ApiError::BadRequest("Фільтр не зміг прочитати цю картинку.".into()))?;
    Ok(match crate::nudity::check(app, frames).await? {
        crate::nudity::Verdict::Flagged { part, score } => Some(format!(
            "Фільтр знайшов на картинці: {part} (певність {} %).",
            (score * 100.0).round()
        )),
        _ => None,
    })
}

/// Runs the nudity filter on an upload. `allow_flagged` lets the owner add a picture the filter
/// refused by mistake; nobody else can.
async fn check_nudity(app: &App, body: &[u8], allow_flagged: bool) -> ApiResult<()> {
    match nudity_doubt(app, body).await? {
        Some(doubt) if !allow_flagged => Err(ApiError::NudityFlagged(format!(
            "{doubt} Таку картинку не додано."
        ))),
        _ => Ok(()),
    }
}

/// [`store_upload`] with the owner's permission to add a picture the nudity filter refused.
pub(super) async fn store_checked_upload(
    app: &App,
    kind: ImageKind,
    mode: &str,
    body: Vec<u8>,
    allow_flagged: bool,
) -> ApiResult<(String, ImageInfo, usize)> {
    if filtered(kind) {
        check_nudity(app, &body, allow_flagged).await?;
    }
    store_unchecked(app, kind, mode, body).await
}

/// Compresses and stores a picture whose nudity check the caller has already made: a subscriber's
/// doubtful picture is stored, but waits for the owner (`packs`).
pub(crate) async fn store_unchecked(
    app: &App,
    kind: ImageKind,
    mode: &str,
    body: Vec<u8>,
) -> ApiResult<(String, ImageInfo, usize)> {
    if crate::disk::almost_full(&app.config.data_dir) {
        return Err(ApiError::BadRequest(crate::disk::ALMOST_FULL.to_owned()));
    }
    // The upload is rebuilt from its own parts first, so a refusal names the real problem
    // (SVG, not a picture, damaged) before any size check (В-713).
    let body = syrnyk_core::image_clean::clean(&body)
        .map_err(ApiError::BadRequest)?
        .bytes;
    let data = if mode == "manual" {
        check_prepared(&body, kind).map_err(ApiError::BadRequest)?;
        body
    } else {
        let folder = uploads_dir(&app.config.data_dir);
        tokio::fs::create_dir_all(&folder)
            .await
            .map_err(|_| ApiError::Internal)?;
        let name = random_id()?;
        let source = folder.join(format!("{name}.src"));
        let target = folder.join(format!("{name}.webp"));
        tokio::fs::write(&source, &body)
            .await
            .map_err(|_| ApiError::Internal)?;
        let outcome = compress(app, kind, &name).await;
        let produced = if outcome.is_ok() {
            tokio::fs::read(&target).await.ok()
        } else {
            None
        };
        // Temporary files may be absent after a failed run.
        let _ = tokio::fs::remove_file(&source).await;
        let _ = tokio::fs::remove_file(&target).await;
        outcome?;
        produced.ok_or(ApiError::Internal)?
    };
    // Nothing but the picture is stored: no tail, metadata or foreign blocks (В-713).
    let data = syrnyk_core::image_clean::clean(&data)
        .map_err(ApiError::BadRequest)?
        .bytes;
    let info = inspect(&data).ok_or(ApiError::Internal)?;
    let size = data.len();
    let hash = sha256_hex(&data);
    crate::avatars::store(app, hash.clone(), info.mime, data).await?;
    Ok((hash, info, size))
}

pub(super) fn valid_emote_name(name: &str) -> bool {
    (2..=32).contains(&name.chars().count())
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Longest category name.
const MAX_CATEGORY_CHARS: usize = 40;
/// Most categories one channel may have.
const MAX_CATEGORIES: usize = 50;

/// Every emoji with its category, and the categories in the streamer's order.
/// The channel's emoji. While they are kept for subscribers (В-745), `kept_for_subscribers` tells
/// the pages to draw only the channel emoji a message carries, and `usable` tells the picker
/// whether the person asking may use them now.
async fn list_emotes(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    use syrnyk_core::sticker_access::{SetKind, Verdict};
    let viewer = super::current_viewer(&app, &headers).await?;
    let usable = crate::sticker_access::verdict(
        &app,
        SetKind::Emoji,
        viewer.as_ref().map(|viewer| viewer.id.as_str()),
    )
    .await?
        == Verdict::Allowed;
    let kept_for_subscribers = crate::sticker_access::emoji_kept_for_subscribers(&app).await?;
    let terms = crate::sticker_access::terms(&app, SetKind::Emoji).await?;
    let goal = if kept_for_subscribers {
        crate::fund_goal::public(&app).await?
    } else {
        None
    };
    let currency = match goal {
        Some(_) => Some(crate::wallet::settings(&app).await?),
        None => None,
    };
    let marks = crate::set_marks::load(&app).await?;
    let (mut rows, categories): (Vec<Value>, Vec<String>) = app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT name, hash, animated, bytes, category FROM emotes ORDER BY lower(name)",
            )?;
            let rows = statement
                .query_map([], |row| {
                    Ok(json!({ "name": row.get::<_, String>(0)?, "hash": row.get::<_, String>(1)?, "animated": row.get::<_, bool>(2)?, "bytes": row.get::<_, i64>(3)?, "category": row.get::<_, String>(4)? }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut statement = db.prepare("SELECT name FROM emote_categories ORDER BY position, lower(name)")?;
            let categories = statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok((rows, categories))
        })
        .await?;
    // The marks viewers see on each emoji (В-768, В-769).
    for row in &mut rows {
        let shown = marks.shown(SetKind::Emoji, row["name"].as_str().unwrap_or_default());
        row["marks"] = json!(shown);
    }
    Ok(Json(json!({
        "emotes": rows,
        "categories": categories,
        "limits": ImageKind::Emote.limits(),
        "kept_for_subscribers": kept_for_subscribers,
        "usable": usable,
        "terms": terms,
        "goal": goal,
        "currency": currency,
    })))
}

/// Trims a category name; an empty name means «no category».
fn clean_category(name: &str) -> Result<String, ApiError> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).collect();
    if name.chars().count() > MAX_CATEGORY_CHARS {
        return Err(ApiError::BadRequest(format!(
            "Назва категорії: щонайбільше {MAX_CATEGORY_CHARS} символів."
        )));
    }
    Ok(name)
}

#[derive(Deserialize)]
struct CategoryList {
    categories: Vec<String>,
}

/// Replaces the list of categories and their order. Emoji of removed categories lose theirs.
async fn save_categories(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<CategoryList>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageEmotes).await?;
    let mut names: Vec<String> = Vec::new();
    for name in &body.categories {
        let name = clean_category(name)?;
        if !name.is_empty()
            && !names
                .iter()
                .any(|known| known.to_lowercase() == name.to_lowercase())
        {
            names.push(name);
        }
    }
    if names.len() > MAX_CATEGORIES {
        return Err(ApiError::BadRequest(format!(
            "Щонайбільше {MAX_CATEGORIES} категорій."
        )));
    }
    let stored = names.clone();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            transaction.execute("DELETE FROM emote_categories", [])?;
            for (position, name) in stored.iter().enumerate() {
                transaction.execute(
                    "INSERT INTO emote_categories (name, position) VALUES (?1, ?2)",
                    params![name, i64::try_from(position).unwrap_or(i64::MAX)],
                )?;
            }
            transaction.execute(
                "UPDATE emotes SET category = '' WHERE category <> '' AND category NOT IN (SELECT name FROM emote_categories)",
                [],
            )?;
            transaction.commit()
        })
        .await?;
    app.audit(&actor.display_name, "emote_categories", "", "")
        .await?;
    Ok(Json(json!({ "categories": names })))
}

#[derive(Deserialize)]
struct EmoteCategoryBody {
    names: Vec<String>,
    category: String,
}

/// Moves emoji into a category, creating it at the end of the list when it is new.
async fn set_emote_category(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<EmoteCategoryBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageEmotes).await?;
    let category = clean_category(&body.category)?;
    let names = body.names;
    let target = category.clone();
    let moved = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            if !target.is_empty() {
                let count: i64 = transaction.query_row("SELECT COUNT(*) FROM emote_categories", [], |row| row.get(0))?;
                if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_CATEGORIES {
                    let exists: bool = transaction.query_row(
                        "SELECT EXISTS(SELECT 1 FROM emote_categories WHERE name = ?1)",
                        [&target],
                        |row| row.get(0),
                    )?;
                    if !exists {
                        return Ok(None);
                    }
                }
                transaction.execute(
                    "INSERT OR IGNORE INTO emote_categories (name, position) VALUES (?1, (SELECT COALESCE(MAX(position), -1) + 1 FROM emote_categories))",
                    [&target],
                )?;
            }
            let mut moved = 0;
            for name in &names {
                moved += transaction.execute("UPDATE emotes SET category = ?1 WHERE name = ?2", params![target, name])?;
            }
            transaction.commit()?;
            Ok(Some(moved))
        })
        .await?
        .ok_or_else(|| ApiError::BadRequest(format!("Щонайбільше {MAX_CATEGORIES} категорій.")))?;
    app.audit(&actor.display_name, "emote_category", &category, "")
        .await?;
    Ok(Json(json!({ "moved": moved, "category": category })))
}

async fn upload_emote(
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
        30,
        60_000,
    )?;
    if !valid_emote_name(&name) {
        return Err(ApiError::BadRequest(
            "Назва: 2–32 літери, цифри або _.".into(),
        ));
    }
    let raw_hash = crate::crypto::sha256_hex(&body);
    let (hash, info, size) = store_checked_upload(
        &app,
        ImageKind::Emote,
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
    let row = (
        name.clone(),
        hash.clone(),
        info.animated,
        i64::try_from(size).unwrap_or(i64::MAX),
        actor.display_name.clone(),
        syrnyk_bridge::now_ms(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT OR REPLACE INTO emotes (name, hash, animated, bytes, created_by, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![row.0, row.1, row.2, row.3, row.4, row.5],
            )
            .map(|_| ())
        })
        .await?;
    app.audit(&actor.display_name, "emote_saved", &name, "")
        .await?;
    Ok(Json(
        json!({ "name": name, "hash": hash, "bytes": size, "animated": info.animated, "width": info.width, "height": info.height }),
    ))
}

async fn remove_emote(
    State(app): State<Arc<App>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageEmotes).await?;
    let target = name.clone();
    let removed = app
        .db
        .run(move |db| db.execute("DELETE FROM emotes WHERE name = ?1", [target]))
        .await?;
    if removed == 0 {
        return Err(ApiError::NotFound);
    }
    crate::set_marks::forget_item(&app, syrnyk_core::sticker_access::SetKind::Emoji, &name).await?;
    app.audit(&actor.display_name, "emote_deleted", &name, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn upload_channel_image(
    State(app): State<Arc<App>>,
    Path(kind): Path<String>,
    Query(query): Query<UploadQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let image_kind = match kind.as_str() {
        "avatar" => ImageKind::Avatar,
        "banner" => ImageKind::Banner,
        "panel" => ImageKind::Panel,
        _ => return Err(ApiError::NotFound),
    };
    let (hash, _, size) = store_upload(&app, image_kind, &query.mode, body.to_vec()).await?;
    // A panel's picture is saved with its panel, when the owner saves the panels (В-572).
    if image_kind == ImageKind::Panel {
        return Ok(Json(json!({ "hash": hash, "bytes": size })));
    }
    let mut settings = (*app.site()).clone();
    if image_kind == ImageKind::Avatar {
        settings.channel_avatar = Some(hash.clone());
    } else {
        settings.channel_banner = Some(hash.clone());
    }
    app.save_setting("site", &settings).await?;
    store_settings(&app, settings);
    app.audit(&owner.display_name, "channel_image", &kind, "")
        .await?;
    Ok(Json(json!({ "hash": hash, "bytes": size })))
}

fn account_name(kind: AccountKind) -> &'static str {
    match kind {
        AccountKind::TwitchBot => "twitch_bot",
        AccountKind::TwitchBroadcaster => "twitch_broadcaster",
        AccountKind::YouTubeBot => "youtube_bot",
    }
}

/// Numbers for the home page of the creator's panel.
async fn summary(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let mut summary = serde_json::to_value(crate::dashboard::summary(&app).await?)?;
    // Only then does the page load the list of what still knows the old address (В-753).
    summary["address_changed"] = crate::address_change::unfinished(&app).await?.into();
    Ok(Json(summary))
}

async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let mut providers = Vec::new();
    for (id, title) in oauth::PROVIDERS {
        let keys = oauth::provider_keys(&app, id).await?;
        providers.push(json!({
            "id": id,
            "title": title,
            "configured": keys.as_ref().is_some_and(|keys| !keys.client_id.is_empty()),
            "client_id": keys.as_ref().map(|keys| keys.client_id.clone()).unwrap_or_default(),
            "base_url": keys.map(|keys| keys.base_url).unwrap_or_default(),
            "redirect_uri": oauth::redirect_uri(&app, id),
            "local_redirect_uri": oauth::local_redirect_uri(&app, id),
        }));
    }
    let mut accounts = Vec::new();
    for kind in ACCOUNT_KINDS {
        let account = load_account(&app, kind).await?;
        accounts.push(json!({
            "kind": account_name(kind),
            "with_code": account.as_ref().is_some_and(|account| account.issued_to.is_some()),
            "login": account.map(|account| account.login),
        }));
    }
    let connections: Vec<Value> = app
        .connections
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(platform, (connected, detail))| json!({ "platform": platform, "connected": connected, "detail": detail }))
        .collect();
    Ok(Json(json!({
        "settings": &*app.site(),
        "providers": providers,
        "accounts": accounts,
        "twitch_code": crate::twitch_device::shared_client_id(&app).is_some(),
        "connections": connections,
        "site_url": app.config.origin(),
        "whip_url": app.config.absolute("/whip"),
        "stream_key": current_stream_key(&app).await?,
        "presets": QUALITY_PRESETS,
    })))
}

pub(super) fn store_settings(app: &App, settings: SiteSettings) {
    *app.settings.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(settings);
}

async fn save_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(mut settings): Json<SiteSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    settings.sanitize();
    // Has its own endpoint with its own checks, so this form can never switch it on.
    settings.owner_remote_access = app.site().owner_remote_access;
    settings
        .owner_networks
        .clone_from(&app.site().owner_networks);
    // Changes only through «Попросити всіх пройти знову», never by saving an older form.
    settings.chat_admission.epoch = app.site().chat_admission.epoch;
    // The game follows its card and changes only through the stream form.
    settings.game_title.clone_from(&app.site().game_title);
    settings.game_url.clone_from(&app.site().game_url);
    // The bridge takes these when it starts, so a change restarts it.
    let moderator_changed = settings.twitch_bot_is_moderator != app.site().twitch_bot_is_moderator
        || settings.relay.twitch_delay_s != app.site().relay.twitch_delay_s
        || settings.relay.youtube_delay_s != app.site().relay.youtube_delay_s;
    let free_site_changed =
        (settings.free_site != app.site().free_site).then_some(settings.free_site);
    let closed_to_guests = settings.members_only_stream && !app.site().members_only_stream;
    app.save_setting("site", &settings).await?;
    store_settings(&app, settings);
    if closed_to_guests {
        // Whoever watches already was let in without a sign-in. Players of signed-in people come
        // back by themselves in a moment, the others are asked to sign in.
        app.media.close_viewers();
    }
    app.audit(&owner.display_name, "settings", "site", "")
        .await?;
    if moderator_changed {
        crate::linked::restart_bridge(&app).await?;
    }
    app.publish(crate::app::ServerEvent::Status {
        status: crate::lifecycle::public_status(&app),
    });
    if let Some(free_site) = free_site_changed {
        app.publish(crate::app::ServerEvent::FreeSiteChanged { free_site });
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct StreamBody {
    title: String,
    game: String,
    game_url: String,
    /// Game picked from the catalog's search results.
    #[serde(default)]
    game_id: Option<String>,
    /// Own description of a game added by hand.
    #[serde(default)]
    game_description: Option<String>,
    /// Uploaded cover of a game added by hand.
    #[serde(default)]
    game_cover: Option<String>,
    /// Platforms that should get the new title and category too.
    #[serde(default)]
    sync: Vec<Platform>,
}

async fn save_stream(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<StreamBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageStream).await?;
    // Choosing a game can start downloads from other sites.
    limit(
        &app,
        "stream_info",
        client_ip(&app, &headers, peer.0),
        MAX_STREAM_CHANGES,
        MINUTE_MS,
    )?;
    let game = crate::games::change(
        &app,
        crate::games::GameInput {
            title: body.game,
            link: body.game_url,
            description: body.game_description,
            cover: body.game_cover,
            catalog_id: body.game_id,
        },
    )
    .await?;
    let (game_title, game_url) = crate::games::public_fields(game.as_deref());
    let mut synced = Vec::new();
    for platform in body.sync {
        if platform == Platform::SyrnykCast {
            continue;
        }
        let command = ModerationCommand::UpdateStream {
            title: body.title.clone(),
            category: game_title.clone(),
        };
        let result = match app.current_bridge() {
            Some(bridge) => bridge
                .moderate(platform, command)
                .await
                .map_err(|error| super::tools::explain(&error)),
            None => Err("Платформу не підключено.".to_owned()),
        };
        synced.push(match result {
            Ok(note) => json!({"platform": platform, "ok": true, "detail": note.unwrap_or_else(|| "оновлено".into())}),
            Err(detail) => json!({"platform": platform, "ok": false, "detail": detail}),
        });
    }
    let mut settings = (*app.site()).clone();
    settings.stream_title = body.title;
    settings.game_title = game_title;
    settings.game_url = game_url;
    settings.sanitize();
    app.save_setting("site", &settings).await?;
    store_settings(&app, settings);
    crate::chapters::note_game(&app, false).await;
    app.audit(&actor.display_name, "stream_info", "stream", "")
        .await?;
    app.publish(crate::app::ServerEvent::Status {
        status: crate::lifecycle::public_status(&app),
    });
    Ok(Json(json!({
        "ok": true,
        "game": game.as_ref().map(|game| &game.card),
        "platforms": synced,
    })))
}

/// Titles and games of the latest broadcasts, for the Studio's form.
async fn recent_streams(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageStream).await?;
    Ok(Json(
        json!({ "streams": crate::recent_streams::list(&app).await? }),
    ))
}

async fn get_rules(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<WordRule>>> {
    require_permission(&app, &headers, Permission::ManageBot).await?;
    Ok(Json(app.word_rules().rules().to_vec()))
}

async fn save_rules(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(rules): Json<Vec<WordRule>>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageBot).await?;
    let compiled =
        RuleSet::new(rules.clone()).map_err(|error| ApiError::BadRequest(error.to_string()))?;
    app.save_setting("rules", &rules).await?;
    *app.rules.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(compiled);
    app.audit(
        &actor.display_name,
        "word_rules",
        "rules",
        &rules.len().to_string(),
    )
    .await?;
    Ok(Json(json!({ "ok": true, "count": rules.len() })))
}

pub(super) fn known_provider(id: &str) -> ApiResult<()> {
    if oauth::PROVIDERS.iter().any(|(known, _)| *known == id) {
        Ok(())
    } else {
        Err(ApiError::NotFound)
    }
}

async fn save_provider(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(mut keys): Json<ProviderKeys>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    known_provider(&id)?;
    keys.client_id = keys.client_id.trim().to_owned();
    keys.client_secret = keys.client_secret.trim().to_owned();
    keys.base_url = keys.base_url.trim().to_owned();
    if !keys.base_url.is_empty() {
        oauth::instance_url(&app, &keys, "").map_err(|_| {
            ApiError::BadRequest(
                "Адреса сервера має бути публічною й починатися з https://.".into(),
            )
        })?;
    }
    // An empty secret keeps the stored one, so the page never has to display it.
    if keys.client_secret.is_empty()
        && let Some(existing) = oauth::provider_keys(&app, &id).await?
    {
        keys.client_secret = existing.client_secret;
    }
    app.save_secret(format!("provider:{id}"), &keys).await?;
    app.audit(&owner.display_name, "provider_saved", &id, "")
        .await?;
    if crate::linked::uses_provider(&id) {
        crate::linked::restart_bridge(&app).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn remove_provider(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    known_provider(&id)?;
    app.delete_secret(format!("provider:{id}")).await?;
    app.audit(&owner.display_name, "provider_removed", &id, "")
        .await?;
    if crate::linked::uses_provider(&id) {
        crate::linked::restart_bridge(&app).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn unlink_account(
    State(app): State<Arc<App>>,
    Path(kind): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let kind = ACCOUNT_KINDS
        .into_iter()
        .find(|candidate| account_name(*candidate) == kind)
        .ok_or(ApiError::NotFound)?;
    app.delete_secret(account_key(kind)).await?;
    app.audit(
        &owner.display_name,
        "account_unlinked",
        account_name(kind),
        "",
    )
    .await?;
    crate::linked::restart_bridge(&app).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Where Donatello stands; `null` while no key is saved.
async fn donatello_status(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(crate::donatello::status(&app))?))
}

#[derive(Deserialize)]
struct DonatelloKey {
    token: String,
}

/// Checks the owner's Donatello key, saves it encrypted and starts watching for donations.
async fn donatello_connect(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<DonatelloKey>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    limit(
        &app,
        "donatello_key",
        client_ip(&app, &headers, peer.0),
        10,
        10 * MINUTE_MS,
    )?;
    let status = crate::donatello::connect(&app, &body.token, &owner.display_name)
        .await
        .map_err(|error| match error {
            crate::donatello::DonatelloError::App(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    Ok(Json(serde_json::to_value(status)?))
}

/// The address and key for Donatello's «Колбеки» page (В-543).
async fn donatello_callback_setup(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let origin = super::local::request_origin(&app);
    Ok(Json(serde_json::to_value(
        crate::donatello::callback_setup(&app, &origin).await?,
    )?))
}

/// Turns instant donations on with a new key.
async fn donatello_callback_on(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let origin = super::local::request_origin(&app);
    Ok(Json(serde_json::to_value(
        crate::donatello::enable_callback(&app, &owner.display_name, &origin).await?,
    )?))
}

async fn donatello_callback_off(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::donatello::disable_callback(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Tells a payment service that its message arrived. The service does not send the payment again
/// after that, so the payment is on the disk first and a power cut a second later loses nothing.
async fn taken(app: &App, answer: Value) -> ApiResult<Json<Value>> {
    app.db.settle().await?;
    Ok(Json(answer))
}

/// A donation pushed by Donatello's server. Answers say nothing about why a key is wrong, and
/// callbacks that are off look like an unknown address.
async fn donatello_callback(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "donatello_callback",
        client_ip(&app, &headers, peer.0),
        120,
        MINUTE_MS,
    )?;
    let key = headers.get("x-key").and_then(|value| value.to_str().ok());
    match crate::donatello::receive_callback(&app, key, &body).await {
        Ok(()) => taken(&app, json!({ "success": true })).await,
        Err(crate::donatello::CallbackError::Off) => Err(ApiError::NotFound),
        Err(crate::donatello::CallbackError::WrongKey) => Err(ApiError::Unauthorized),
        Err(crate::donatello::CallbackError::Malformed) => {
            Err(ApiError::BadRequest("Це не донат Donatello.".into()))
        }
        Err(crate::donatello::CallbackError::App(error)) => Err(error.into()),
    }
}

/// What Ko-fi and Buy Me a Coffee payments give: rates and matched membership levels.
async fn foreign_support(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let tiers: Vec<String> = crate::subscriptions::stored_settings(&app)
        .await?
        .tiers
        .into_iter()
        .map(|tier| tier.name)
        .collect();
    Ok(Json(json!({
        "settings": crate::foreign_support::settings(&app).await?,
        "tiers": tiers,
        "free_site": app.site().free_site,
    })))
}

async fn save_foreign_support(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<crate::foreign_support::ForeignSupport>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = crate::foreign_support::save_settings(&app, &owner.display_name, body)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(json!({ "settings": saved })))
}

/// The owner's LanguageTool server for the channel's public texts; empty when the check is off.
async fn spelling(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(
        json!({ "settings": crate::spelling::settings(&app).await? }),
    ))
}

async fn save_spelling(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<crate::spelling::Spelling>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = crate::spelling::save_settings(&app, &owner.display_name, body)
        .await
        .map_err(spelling_error)?;
    Ok(Json(json!({ "settings": saved })))
}

#[derive(serde::Deserialize)]
struct SpellingBody {
    text: String,
    #[serde(default)]
    language: String,
}

/// Checks one public text of the channel; only the owner may ask, so the chat never goes there.
async fn check_spelling(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<SpellingBody>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    // A public LanguageTool server takes about 20 checks a minute; a page pressing faster would
    // only get the site's address refused there.
    limit(
        &app,
        "spelling_check",
        client_ip(&app, &headers, peer.0),
        20,
        MINUTE_MS,
    )?;
    let mistakes = crate::spelling::check(&app, &body.text, &body.language)
        .await
        .map_err(spelling_error)?;
    Ok(Json(json!({ "mistakes": mistakes })))
}

fn spelling_error(error: crate::spelling::SpellingError) -> ApiError {
    match error {
        crate::spelling::SpellingError::App(error) => error.into(),
        other => ApiError::BadRequest(other.to_string()),
    }
}

/// Ko-fi's webhook address and whether the token is saved (В-691).
async fn kofi_setup(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let origin = super::local::request_origin(&app);
    Ok(Json(serde_json::to_value(
        crate::kofi::setup(&app, &origin).await?,
    )?))
}

/// Saves the verification token copied from Ko-fi's «Webhooks» page.
async fn kofi_connect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<DonatelloKey>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::kofi::connect(&app, &owner.display_name, &body.token)
        .await
        .map_err(|error| match error {
            crate::kofi::TokenError::App(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    Ok(Json(json!({ "ok": true })))
}

async fn kofi_disconnect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::kofi::disconnect(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

/// A payment pushed by Ko-fi's server. Ko-fi retries anything but a success, so a shop order is
/// answered as taken too; a request without the saved token is refused, and so is any request
/// while Ko-fi is not connected.
async fn kofi_webhook(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "kofi_webhook",
        client_ip(&app, &headers, peer.0),
        120,
        MINUTE_MS,
    )?;
    match crate::kofi::receive(&app, &body).await {
        Ok(_) => taken(&app, json!({ "ok": true })).await,
        Err(crate::kofi::WebhookError::Off) => Err(ApiError::NotFound),
        Err(crate::kofi::WebhookError::WrongToken) => Err(ApiError::Unauthorized),
        Err(crate::kofi::WebhookError::Malformed) => {
            Err(ApiError::BadRequest("Це не запит Ko-fi.".into()))
        }
        Err(crate::kofi::WebhookError::App(error)) => Err(error.into()),
    }
}

/// Buy Me a Coffee's webhook address and whether the signing secret is saved (В-691).
async fn buy_me_a_coffee_setup(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let origin = super::local::request_origin(&app);
    Ok(Json(serde_json::to_value(
        crate::buy_me_a_coffee::setup(&app, &origin).await?,
    )?))
}

/// Saves the signing secret copied from the webhook's page on Buy Me a Coffee.
async fn buy_me_a_coffee_connect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<DonatelloKey>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::buy_me_a_coffee::connect(&app, &owner.display_name, &body.token)
        .await
        .map_err(|error| match error {
            crate::buy_me_a_coffee::SecretError::App(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    Ok(Json(json!({ "ok": true })))
}

async fn buy_me_a_coffee_disconnect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::buy_me_a_coffee::disconnect(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

/// An event signed by Buy Me a Coffee. Kinds that are not shown are answered as taken, so the
/// service does not retry them; a request without the right signature is refused.
async fn buy_me_a_coffee_webhook(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "buy_me_a_coffee_webhook",
        client_ip(&app, &headers, peer.0),
        120,
        MINUTE_MS,
    )?;
    let signature = headers
        .get(crate::buy_me_a_coffee::SIGNATURE_HEADER)
        .and_then(|value| value.to_str().ok());
    match crate::buy_me_a_coffee::receive(&app, signature, &body).await {
        Ok(_) => taken(&app, json!({ "ok": true })).await,
        Err(crate::buy_me_a_coffee::WebhookError::Off) => Err(ApiError::NotFound),
        Err(crate::buy_me_a_coffee::WebhookError::WrongSignature) => Err(ApiError::Unauthorized),
        Err(crate::buy_me_a_coffee::WebhookError::Malformed) => {
            Err(ApiError::BadRequest("Це не подія Buy Me a Coffee.".into()))
        }
        Err(crate::buy_me_a_coffee::WebhookError::App(error)) => Err(error.into()),
    }
}

/// Patreon's webhook address, whether its secret is saved and the page's currency (В-691).
async fn patreon_setup(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let origin = super::local::request_origin(&app);
    Ok(Json(serde_json::to_value(
        crate::patreon::setup(&app, &origin).await?,
    )?))
}

#[derive(serde::Deserialize)]
struct PatreonKey {
    token: String,
    currency: String,
}

/// Saves the webhook's secret copied from Patreon and the currency of the creator's page.
async fn patreon_connect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<PatreonKey>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::patreon::connect(&app, &owner.display_name, &body.token, &body.currency)
        .await
        .map_err(|error| match error {
            crate::patreon::SecretError::App(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    Ok(Json(json!({ "ok": true })))
}

async fn patreon_disconnect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::patreon::disconnect(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

/// An event signed by Patreon. Kinds that are not shown are answered as taken, so the service
/// does not retry them; a request without the right signature is refused, and while Patreon is
/// not connected the address answers «not found».
async fn patreon_webhook(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "patreon_webhook",
        client_ip(&app, &headers, peer.0),
        120,
        MINUTE_MS,
    )?;
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    match crate::patreon::receive(
        &app,
        header(crate::patreon::EVENT_HEADER),
        header(crate::patreon::SIGNATURE_HEADER),
        &body,
    )
    .await
    {
        Ok(_) => taken(&app, json!({ "ok": true })).await,
        Err(crate::patreon::WebhookError::Off) => Err(ApiError::NotFound),
        Err(crate::patreon::WebhookError::WrongSignature) => Err(ApiError::Unauthorized),
        Err(crate::patreon::WebhookError::Malformed) => {
            Err(ApiError::BadRequest("Це не подія Patreon.".into()))
        }
        Err(crate::patreon::WebhookError::App(error)) => Err(error.into()),
    }
}

async fn monobank_status(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let mut answer = serde_json::to_value(crate::monobank::status(&app))?;
    if let Some(object) = answer.as_object_mut() {
        object.insert(
            "jar_shown".into(),
            json!(crate::monobank::jar_shown(&app).await?),
        );
    }
    Ok(Json(answer))
}

#[derive(Deserialize)]
struct Shown {
    shown: bool,
}

/// Shows or hides the jar's progress under the stream and on the stream screen (В-629).
async fn monobank_jar_shown(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Shown>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    crate::monobank::show_jar(&app, body.shown).await?;
    Ok(Json(json!({ "shown": body.shown })))
}

#[derive(Deserialize)]
struct MonobankToken {
    token: String,
    #[serde(default)]
    jar_id: String,
}

fn monobank_refusal(error: crate::monobank::MonobankError) -> ApiError {
    match error {
        crate::monobank::MonobankError::App(error) => ApiError::from(error),
        other => ApiError::BadRequest(other.to_string()),
    }
}

/// The jars the owner's monobank token sees, to pick one from.
async fn monobank_jars(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<MonobankToken>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    limit(
        &app,
        "monobank_token",
        client_ip(&app, &headers, peer.0),
        10,
        10 * MINUTE_MS,
    )?;
    let jars = crate::monobank::jars(&app, &body.token)
        .await
        .map_err(monobank_refusal)?;
    Ok(Json(json!({ "jars": jars })))
}

/// Saves the token and the chosen jar, and starts reading it.
async fn monobank_connect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<MonobankToken>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let status = crate::monobank::connect(&app, &body.token, &body.jar_id, &owner.display_name)
        .await
        .map_err(monobank_refusal)?;
    Ok(Json(serde_json::to_value(status)?))
}

/// monobank checks the hook address with a plain request before it pushes anything.
async fn monobank_hook_check(
    State(app): State<Arc<App>>,
    Path(secret): Path<String>,
) -> ApiResult<Json<Value>> {
    if crate::monobank::hook_known(&app, &secret).await? {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError::NotFound)
    }
}

/// A movement pushed by monobank. A wrong secret looks like an unknown address.
async fn monobank_hook(
    State(app): State<Arc<App>>,
    Path(secret): Path<String>,
    peer: Peer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "monobank_hook",
        client_ip(&app, &headers, peer.0),
        120,
        MINUTE_MS,
    )?;
    match crate::monobank::receive_hook(&app, &secret, &body).await {
        Ok(()) => taken(&app, json!({ "ok": true })).await,
        Err(crate::monobank::HookError::Unknown) => Err(ApiError::NotFound),
        Err(crate::monobank::HookError::Malformed) => {
            Err(ApiError::BadRequest("Це не рух коштів monobank.".into()))
        }
        Err(crate::monobank::HookError::App(error)) => Err(error.into()),
    }
}

async fn monobank_disconnect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::monobank::disconnect(&app, &owner.display_name)
        .await
        .map_err(monobank_refusal)?;
    Ok(Json(json!({ "ok": true })))
}

async fn donatello_disconnect(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::donatello::disconnect(&app, &owner.display_name).await?;
    Ok(Json(json!({ "ok": true })))
}

/// The board under the stream: totals, top donors and the latest donations, without hidden donors.
/// Open to everybody, so a self-made game or widget can read it too.
pub(super) async fn donatello_board(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(
        crate::donatello::board(&app).await?,
    )?))
}

/// What the panel needs to set up the board: whether it is shown, who is hidden, the ten donors
/// Donatello lists and the other names from the latest donations.
async fn donatello_board_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(json!({
        "shown": crate::donatello::board_shown(&app).await?,
        "hidden": crate::donatello::hidden(&app).await?,
        "donors": crate::donatello::top_donors(&app),
        "others": crate::donatello::other_donors(&app),
    })))
}

#[derive(Deserialize)]
struct BoardSettings {
    shown: bool,
    #[serde(default)]
    hidden: Vec<String>,
}

async fn donatello_board_save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<BoardSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    crate::donatello::show_board(&app, body.shown).await?;
    let hidden = crate::donatello::set_hidden(&app, &owner.display_name, body.hidden).await?;
    Ok(Json(json!({ "shown": body.shown, "hidden": hidden })))
}

fn twitch_account(kind: &str) -> ApiResult<AccountKind> {
    [AccountKind::TwitchBot, AccountKind::TwitchBroadcaster]
        .into_iter()
        .find(|candidate| account_name(*candidate) == kind)
        .ok_or(ApiError::NotFound)
}

/// Asks Twitch for a code that links the bot or the channel through the shared application.
async fn device_start(
    State(app): State<Arc<App>>,
    Path(kind): Path<String>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    limit(
        &app,
        "twitch_code",
        client_ip(&app, &headers, peer.0),
        10,
        10 * MINUTE_MS,
    )?;
    let kind = twitch_account(&kind)?;
    let state = crate::twitch_device::start(&app, kind, &owner.display_name)
        .await
        .map_err(|error| match error {
            crate::twitch_device::DeviceError::App(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    Ok(Json(serde_json::to_value(state)?))
}

/// Where linking with a code stands; `null` when nothing was started.
async fn device_state(
    State(app): State<Arc<App>>,
    Path(kind): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let kind = twitch_account(&kind)?;
    Ok(Json(serde_json::to_value(app.device_links.state(kind))?))
}

async fn device_cancel(
    State(app): State<Arc<App>>,
    Path(kind): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    app.device_links.cancel(twitch_account(&kind)?);
    Ok(Json(json!({ "ok": true })))
}

async fn new_stream_key(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let key = rotate_stream_key(&app, &headers).await?;
    app.audit(&owner.display_name, "stream_key_rotated", "stream", "")
        .await?;
    Ok(Json(json!({ "stream_key": key })))
}

async fn detect(app: &App) -> ApiResult<probe::HardwareReport> {
    match app.probe.get() {
        Some(helper) => {
            let value = helper
                .request(&ProbeRequest::Detect)
                .await
                .ok_or_else(|| ApiError::BadRequest("Перевірка обладнання не відповіла.".into()))?;
            Ok(serde_json::from_value(value)?)
        }
        None => Ok(probe::detect_hardware(&app.config.media.ffmpeg).await),
    }
}

async fn hardware(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(targets): Json<Targets>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    limit(
        &app,
        "hardware",
        client_ip(&app, &headers, peer.0),
        6,
        60_000,
    )?;
    let report = detect(&app).await?;
    let recommendation = recommend(&report, targets);
    Ok(Json(
        json!({ "report": report, "recommendation": recommendation }),
    ))
}

#[derive(Deserialize)]
struct BenchmarkBody {
    encoder: String,
    width: u32,
    height: u32,
    fps: u32,
    sessions: u32,
}

async fn run_benchmark(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<BenchmarkBody>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    limit(
        &app,
        "benchmark",
        client_ip(&app, &headers, peer.0),
        3,
        60_000,
    )?;
    // The encoder name reaches a command line, so only names found by the probe are accepted.
    let report = detect(&app).await?;
    let allowed = report
        .encoders
        .iter()
        .any(|encoder| encoder.works && encoder.name == body.encoder);
    let sane = (160..=3840).contains(&body.width)
        && (90..=2160).contains(&body.height)
        && (1..=120).contains(&body.fps);
    if !allowed || !sane {
        return Err(ApiError::BadRequest(
            "Такий тест неможливо запустити.".into(),
        ));
    }
    let request = ProbeRequest::Benchmark {
        encoder: body.encoder.clone(),
        width: body.width,
        height: body.height,
        fps: body.fps,
        sessions: body.sessions,
    };
    let result = match app.probe.get() {
        Some(helper) => helper.request(&request).await,
        None => serde_json::to_value(
            probe::benchmark(
                &app.config.media.ffmpeg,
                &body.encoder,
                body.width,
                body.height,
                body.fps,
                body.sessions,
            )
            .await,
        )
        .ok(),
    };
    Ok(Json(json!({ "result": result })))
}

#[derive(Deserialize)]
struct SpeedsBody {
    width: u32,
    height: u32,
    fps: u32,
}

/// Measures every working encoder at this size, one after another, and advises the best way to
/// encode H.264 here (requirement В-507). Each measurement is a separate helper request, so a long
/// list never runs into the helper's time limit.
async fn run_speeds(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<SpeedsBody>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    limit(&app, "speeds", client_ip(&app, &headers, peer.0), 2, 60_000)?;
    let sane = (160..=3840).contains(&body.width)
        && (90..=2160).contains(&body.height)
        && (1..=120).contains(&body.fps);
    if !sane {
        return Err(ApiError::BadRequest(
            "Такий розмір кадру виміряти неможливо.".into(),
        ));
    }
    let report = detect(&app).await?;
    let mut measured = Vec::new();
    for encoder in report.encoders.iter().filter(|encoder| encoder.works) {
        let speed = match app.probe.get() {
            Some(helper) => helper
                .request(&ProbeRequest::Speed {
                    encoder: encoder.name.clone(),
                    width: body.width,
                    height: body.height,
                    fps: body.fps,
                })
                .await
                .and_then(|answer| answer["speed"].as_f64()),
            None => {
                probe::measure_speed(
                    &app.config.media.ffmpeg,
                    &encoder.name,
                    body.width,
                    body.height,
                    body.fps,
                )
                .await
            }
        };
        measured.push((encoder.clone(), speed));
    }
    let best = syrnyk_media::presets::best_by_speed(&measured).map(str::to_owned);
    let results: Vec<Value> = measured
        .iter()
        .map(|(encoder, speed)| {
            json!({
                "name": encoder.name, "codec": encoder.codec, "backend": encoder.backend,
                "speed": speed,
                "fps": speed.map(|speed| (speed * f64::from(body.fps)).round()),
            })
        })
        .collect();
    Ok(Json(json!({
        "results": results,
        "best": best,
        "margin": syrnyk_media::presets::SPEED_MARGIN,
    })))
}

async fn list_webhooks(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(
        json!({ "webhooks": webhooks::list(&app).await?, "events": webhooks::EVENTS }),
    ))
}

async fn create_webhook(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<NewWebhook>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    match webhooks::create(&app, body).await? {
        Ok(id) => {
            app.audit(&owner.display_name, "webhook_created", &id, "")
                .await?;
            Ok(Json(json!({ "id": id })))
        }
        Err(message) => Err(ApiError::BadRequest(message.to_owned())),
    }
}

async fn remove_webhook(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !webhooks::delete(&app, id.clone()).await? {
        return Err(ApiError::NotFound);
    }
    app.audit(&owner.display_name, "webhook_deleted", &id, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn test_webhook(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let (ok, status, detail) = webhooks::send_test(&app, &id)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(
        json!({ "ok": ok, "status": status, "detail": detail }),
    ))
}

async fn webhook_deliveries(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(
        webhooks::deliveries(&app, id).await?,
    )?))
}

#[derive(Deserialize)]
struct PeopleQuery {
    #[serde(default)]
    q: String,
}

async fn search_people(
    State(app): State<Arc<App>>,
    Query(query): Query<PeopleQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageRoles).await?;
    let pattern = format!("%{}%", query.q.replace(['%', '_'], ""));
    // A wallet code from a transfer's payment purpose finds its owner too (requirement В-470).
    let code = syrnyk_core::wallet::find_code(&query.q).unwrap_or_default();
    let rows: Vec<Value> = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT p.id, p.display_name, p.filter_exempt,
                        (SELECT json_group_array(role_id) FROM person_roles WHERE person_id = p.id),
                        (SELECT json_group_array(provider || ':' || handle) FROM identities WHERE person_id = p.id)
                 FROM people p
                 WHERE p.display_name LIKE ?1
                    OR p.id = (SELECT person_id FROM wallet_codes WHERE code = ?3)
                 ORDER BY p.created_at DESC LIMIT ?2",
            )?;
            let rows = statement.query_map(params![pattern, MAX_SEARCH_RESULTS, code], |row| {
                let roles: String = row.get(3)?;
                let identities: String = row.get(4)?;
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "display_name": row.get::<_, String>(1)?,
                    "filter_exempt": row.get::<_, bool>(2)?,
                    "roles": serde_json::from_str::<Value>(&roles).unwrap_or_default(),
                    "identities": serde_json::from_str::<Value>(&identities).unwrap_or_default(),
                }))
            })?;
            rows.collect()
        })
        .await?;
    Ok(Json(Value::Array(rows)))
}

#[derive(Deserialize)]
struct PersonUpdate {
    roles: Vec<String>,
    filter_exempt: bool,
}

async fn update_person(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<PersonUpdate>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageRoles).await?;
    let owner_role = BuiltinRole::Owner.id();
    if body.roles.iter().any(|role| role == owner_role) && !actor.is_owner() {
        return Err(ApiError::Forbidden);
    }
    if id == actor.id && actor.is_owner() && !body.roles.iter().any(|role| role == owner_role) {
        return Err(ApiError::BadRequest(
            "Не можна забрати роль власника в самого себе.".into(),
        ));
    }
    let person = id.clone();
    let by_owner = actor.is_owner();
    let updated = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let exists = transaction.query_row("SELECT 1 FROM people WHERE id = ?1", [&person], |_| Ok(())).optional()?.is_some();
            if !exists {
                return Ok(Some(false));
            }
            // Only an owner may change an owner: otherwise whoever manages roles could take the
            // role from the streamer.
            let is_owner = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM person_roles WHERE person_id = ?1 AND role_id = ?2)",
                (&person, BuiltinRole::Owner.id()),
                |row| row.get(0),
            )?;
            if is_owner && !by_owner {
                return Ok(None);
            }
            transaction.execute("UPDATE people SET filter_exempt = ?1 WHERE id = ?2", params![body.filter_exempt, person])?;
            transaction.execute("DELETE FROM person_roles WHERE person_id = ?1", [&person])?;
            for role in &body.roles {
                transaction.execute(
                    "INSERT INTO person_roles (person_id, role_id) SELECT ?1, id FROM roles WHERE id = ?2",
                    (&person, role),
                )?;
            }
            transaction.commit()?;
            Ok(Some(true))
        })
        .await?;
    match updated {
        None => return Err(ApiError::Forbidden),
        Some(false) => return Err(ApiError::NotFound),
        Some(true) => {}
    }
    crate::sessions::changed(&app, &id);
    app.audit(&actor.display_name, "person_updated", &id, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn list_roles(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageRoles).await?;
    let rows: Vec<Value> = app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT id, title, color, permissions, builtin,
                        (SELECT COUNT(*) FROM person_roles WHERE role_id = roles.id)
                 FROM roles ORDER BY builtin DESC, title",
            )?;
            let rows = statement.query_map([], |row| {
                let id: String = row.get(0)?;
                let permissions: String = row.get(3)?;
                let first = BuiltinRole::ALL.iter().find(|role| role.id() == id);
                Ok(json!({
                    "id": id,
                    "people": row.get::<_, i64>(5)?,
                    // What a built-in role starts with, for «Типові права».
                    "defaults": first.map(|role| role.permissions()),
                    "title": row.get::<_, String>(1)?,
                    "color": row.get::<_, String>(2)?,
                    "permissions": serde_json::from_str::<Value>(&permissions).unwrap_or_default(),
                    "builtin": row.get::<_, bool>(4)?,
                }))
            })?;
            rows.collect()
        })
        .await?;
    Ok(Json(Value::Array(rows)))
}

#[derive(Deserialize)]
struct RoleBody {
    id: String,
    title: String,
    #[serde(default)]
    color: String,
    permissions: Vec<Permission>,
    /// A role that must not exist yet, so a name typed twice does not overwrite the first one.
    #[serde(default)]
    new: bool,
}

async fn save_role(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<RoleBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let id_is_valid = !body.id.is_empty()
        && body.id.len() <= 32
        && body
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let title: String = body.title.trim().chars().take(32).collect();
    if !id_is_valid || title.is_empty() {
        return Err(ApiError::BadRequest(
            "Вкажіть назву й ідентифікатор ролі латиницею.".into(),
        ));
    }
    if body.id == BuiltinRole::Owner.id() {
        return Err(ApiError::Forbidden);
    }
    let rights: Vec<Permission> = BuiltinRole::Owner
        .permissions()
        .iter()
        .copied()
        .filter(|right| body.permissions.contains(right))
        .collect();
    let permissions = serde_json::to_string(&rights)?;
    let builtin = BuiltinRole::ALL.iter().any(|role| role.id() == body.id);
    let row = (body.id.clone(), title, body.color, permissions, builtin);
    let refused = app
        .db
        .run(move |db| {
            if body.new
                && db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM roles WHERE id = ?1)",
                    [&row.0],
                    |found| found.get(0),
                )?
            {
                return Ok(Some("Роль із таким ідентифікатором уже є. Виберіть інший."));
            }
            let count: i64 = db.query_row(
                "SELECT COUNT(*) FROM roles WHERE id != ?1",
                [&row.0],
                |found| found.get(0),
            )?;
            if count >= MAX_ROLES {
                return Ok(Some("Ролей забагато. Видаліть ті, якими не користуєтесь."));
            }
            db.execute(
                "INSERT INTO roles (id, title, color, permissions, builtin) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET title = excluded.title, color = excluded.color, permissions = excluded.permissions",
                params![row.0, row.1, row.2, row.3, row.4],
            )
            .map(|_| None)
        })
        .await?;
    if let Some(reason) = refused {
        return Err(ApiError::BadRequest(reason.into()));
    }
    app.audit(&owner.display_name, "role_saved", &body.id, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

/// Deletes an own role and takes it from everyone who had it. The built-in ones stay: the bot's
/// commands and the subscriptions name them.
async fn delete_role(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if BuiltinRole::ALL.iter().any(|role| role.id() == id) {
        return Err(ApiError::BadRequest(
            "Вбудовану роль не видалити. Заберіть у неї права, і вона нічого не дозволятиме."
                .into(),
        ));
    }
    let role = id.clone();
    let deleted = app
        .db
        .run(move |db| db.execute("DELETE FROM roles WHERE id = ?1", [role]))
        .await?;
    if deleted == 0 {
        return Err(ApiError::NotFound);
    }
    app.audit(&owner.display_name, "role_deleted", &id, "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}
