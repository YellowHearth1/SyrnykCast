//! Routes of subscribers' own packs: a subscriber's packs and
//! pictures, shared packs, the packs one added, and the owner's settings and waiting pictures.

use super::admin::{nudity_doubt, store_unchecked};
use super::{ApiError, ApiResult, Peer, client_ip, limit, require_owner, require_viewer};
use crate::app::App;
use crate::images::{ImageKind, MAX_UPLOAD_BYTES};
use crate::packs::{self, NewItem, PackError, PackSettings};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::packs::{PackKind, PackLimits};
use syrnyk_core::sticker_access::Marks;

const MINUTE_MS: u64 = 60_000;
/// Uploads per address per minute, as for the channel's emoji.
const UPLOADS_PER_MINUTE: usize = 30;

/// Uploads are refused before their body is read: a stranger, or a person past the upload limit,
/// cannot make the server hold many large bodies in memory only to turn them away.
async fn require_uploader(
    State(app): State<Arc<App>>,
    peer: Peer,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if request.method() == axum::http::Method::POST {
        let ip = client_ip(&app, request.headers(), peer.0);
        if let Err(error) = limit(&app, "pack_upload", ip, UPLOADS_PER_MINUTE, MINUTE_MS) {
            return error.into_response();
        }
    }
    if let Err(error) = require_viewer(&app, request.headers()).await {
        return error.into_response();
    }
    next.run(request).await
}

pub(super) fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    let uploads = Router::new()
        .route(
            "/api/v1/me/packs/{id}/items/{name}",
            post(upload).delete(remove_item).put(mark_item),
        )
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .route_layer(axum::middleware::from_fn_with_state(
            Arc::clone(app),
            require_uploader,
        ));
    Router::new()
        .merge(uploads)
        .route("/api/v1/me/packs", get(mine).post(create))
        .route("/api/v1/me/packs/{id}", put(update).delete(remove))
        .route(
            "/api/v1/me/library/{id}",
            post(add_to_library).delete(remove_from_library),
        )
        .route("/api/v1/me/saved", get(saved_list).post(save))
        .route("/api/v1/me/saved/{hash}", delete(unsave))
        .route("/api/v1/packs", get(shared))
        .route("/api/v1/packs/{id}", get(shared_pack))
        .route("/api/v1/packs/{id}/archive", get(pack_archive))
        .route("/api/v1/admin/packs", get(overview).put(save_settings))
        .route("/api/v1/admin/packs/decide", post(decide))
        .route("/api/v1/admin/packs/{id}/{name}", delete(owner_remove))
}

impl From<PackError> for ApiError {
    fn from(error: PackError) -> Self {
        match error {
            PackError::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// The streamer's limits, so the window can say how much is left.
fn limits(limits: PackLimits) -> Value {
    json!({
        "packs": limits.packs(), "stickers": limits.stickers, "emoji": limits.emoji,
        "bytes": limits.bytes(), "megabytes": limits.megabytes, "library": limits.library,
        "saved": limits.saved,
    })
}

/// The signed-in person's packs, the packs they added, their usage and whether they may make packs.
async fn mine(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let allowed = packs::allowed(&app, &viewer.id).await?;
    let (own, added, usage) = packs::mine(&app, viewer.id).await?;
    let settings = packs::settings(&app).await?;
    Ok(Json(json!({
        "allowed": allowed.is_ok(),
        "reason": allowed.err().map(|error| error.to_string()),
        "limits": limits(settings.limits),
        "usage": usage,
        "own": own,
        "added": added,
    })))
}

#[derive(Deserialize)]
struct NewPack {
    name: String,
    kind: String,
}

async fn create(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<NewPack>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let kind = PackKind::parse(&body.kind)
        .ok_or_else(|| ApiError::BadRequest("Пакунок — наліпки або емоджі.".into()))?;
    let id = packs::create(&app, viewer.id, &body.name, kind).await?;
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
struct PackChange {
    name: String,
    #[serde(default)]
    shared: bool,
    /// The author's marks for the whole pack (В-768, В-769); none when left out.
    #[serde(default)]
    marks: Marks,
}

async fn update(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<PackChange>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    packs::update(&app, viewer.id, id, &body.name, body.shared, body.marks).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    if !packs::delete(&app, viewer.id, id).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct UploadQuery {
    /// `auto` compresses with FFmpeg, `manual` keeps a file that already meets the limits.
    #[serde(default)]
    mode: String,
}

/// Puts a picture into the person's pack. A picture the nudity filter doubts is kept but waits for
/// the owner instead of being refused, so the owner decides (`docs/PACKS.md`).
async fn upload(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((id, name)): Path<(String, String)>,
    Query(query): Query<UploadQuery>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    // The address limit was counted before the body was read (`require_uploader`).
    let viewer = require_viewer(&app, &headers).await?;
    packs::allowed(&app, &viewer.id).await??;
    let kind = packs::kind_of_own(&app, viewer.id.clone(), id.clone())
        .await?
        .ok_or(ApiError::NotFound)?;
    if !syrnyk_core::packs::valid_item_name(&name) {
        return Err(PackError::Name.into());
    }
    packs::check_room(&app, viewer.id.clone(), id.clone(), name.clone(), kind).await?;
    if !viewer.is_owner() {
        packs::check_today(&app, &viewer.id).await?;
    }
    let image_kind = match kind {
        PackKind::Stickers => ImageKind::Sticker,
        PackKind::Emoji => ImageKind::Emote,
    };
    // Without a working nudity filter nobody can vouch for the picture: it waits for the owner
    // before anybody sees it.
    let filter_on = crate::nudity::settings(&app).await?.enabled && crate::nudity::installed(&app);
    let doubt = match nudity_doubt(&app, &body).await? {
        Some(doubt) => Some(doubt),
        None if !filter_on && !viewer.is_owner() => Some(
            "Фільтр оголеності ще не встановлено, тож картинку спершу перегляне власник каналу."
                .to_owned(),
        ),
        None => None,
    };
    let raw_hash = crate::crypto::sha256_hex(&body);
    let (hash, info, size) = store_unchecked(&app, image_kind, &query.mode, body.to_vec()).await?;
    packs::count_today(&app, &viewer.id, size);
    let item = NewItem {
        name: name.clone(),
        hash: hash.clone(),
        animated: info.animated,
        bytes: u64::try_from(size).unwrap_or(u64::MAX),
        doubt,
    };
    match put_into_pack(&app, &viewer, id, raw_hash, item).await {
        Ok(shown) => Ok(Json(
            json!({ "name": name, "hash": hash, "animated": info.animated, "bytes": size, "shown": shown }),
        )),
        Err(error) => {
            // The picture is stored already, but no pack has it.
            crate::avatars::release(&app, hash).await?;
            Err(error)
        }
    }
}

/// Adds a stored picture to the person's pack; tells whether it is shown at once.
async fn put_into_pack(
    app: &App,
    viewer: &crate::people::Viewer,
    pack: String,
    raw_hash: String,
    item: NewItem,
) -> ApiResult<bool> {
    // A byte-for-byte copy of somebody else's protected picture is refused (В-767), whether it
    // came as uploaded or as the site would store it.
    if crate::set_marks::foreign_protected(
        app,
        vec![raw_hash, item.hash.clone()],
        viewer.id.clone(),
        viewer.is_owner(),
    )
    .await?
    {
        return Err(ApiError::BadRequest(
            crate::set_marks::COPY_REFUSED.to_owned(),
        ));
    }
    Ok(packs::add_item(app, viewer.id.clone(), pack, item).await?)
}

/// Sets the author's marks on one picture of their own pack (В-768, В-769).
async fn mark_item(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((id, name)): Path<(String, String)>,
    Json(marks): Json<Marks>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    if !packs::mark_item(&app, viewer.id, id, name, marks).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

async fn remove_item(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((id, name)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    if !packs::remove_item(&app, viewer.id, id, name).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

async fn add_to_library(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    packs::add_to_library(&app, viewer.id, id).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_from_library(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    packs::remove_from_library(&app, viewer.id, id).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct SaveBody {
    message_id: String,
}

/// Saves the sticker of a chat message to send it again (В-453).
async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<SaveBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let saved = packs::save_from_message(&app, viewer.id, body.message_id).await?;
    Ok(Json(serde_json::to_value(saved)?))
}

async fn saved_list(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    Ok(Json(serde_json::to_value(
        packs::saved(&app, viewer.id).await?,
    )?))
}

async fn unsave(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(hash): Path<String>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    if !packs::unsave(&app, viewer.id, hash).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

/// Shared packs, when packs are on.
async fn shared(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    if !packs::settings(&app).await?.enabled {
        return Ok(Json(json!([])));
    }
    Ok(Json(serde_json::to_value(packs::shared(&app).await?)?))
}

async fn shared_pack(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if !packs::settings(&app).await?.enabled {
        return Err(ApiError::NotFound);
    }
    let pack = packs::shared_pack(&app, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(serde_json::to_value(pack)?))
}

/// A pack's pictures as a ZIP archive for one's own use elsewhere: anybody
/// signed in, for shared packs and their own.
async fn pack_archive(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<axum::response::Response> {
    use axum::response::IntoResponse;
    let viewer = require_viewer(&app, &headers).await?;
    limit(
        &app,
        "pack_archive",
        client_ip(&app, &headers, peer.0),
        10,
        60_000,
    )?;
    if !packs::settings(&app).await?.enabled {
        return Err(ApiError::NotFound);
    }
    let (name, archive) = packs::archive(&app, viewer.id, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    // A plain fallback name for old browsers, the real one in UTF-8 (RFC 6266).
    let encoded: String = format!("{name}.zip")
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    let disposition = format!("attachment; filename=\"stickers.zip\"; filename*=UTF-8''{encoded}");
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/zip".to_owned(),
            ),
            (axum::http::header::CONTENT_DISPOSITION, disposition),
        ],
        archive,
    )
        .into_response())
}

/// The owner's settings, the pictures waiting and how much subscribers hold.
async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    let (count, bytes) = packs::totals(&app).await?;
    let settings = packs::settings(&app).await?;
    Ok(Json(json!({
        "settings": settings,
        "subscribers": crate::subscriptions::subscribers(&app).await?.len(),
        "free_bytes": crate::disk::free_bytes(&app.config.data_dir),
        "waiting": packs::waiting(&app).await?,
        "packs": count,
        "bytes": bytes,
        "filter_installed": crate::nudity::installed(&app),
        "limits": limits(settings.limits),
    })))
}

async fn save_settings(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<PackSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    let saved = packs::save_settings(&app, &owner.display_name, body)
        .await?
        .map_err(|error| ApiError::BadRequest(error.to_string()))?;
    Ok(Json(serde_json::to_value(saved)?))
}

#[derive(Deserialize)]
struct Decision {
    pack_id: String,
    name: String,
    show: bool,
}

/// Shows a waiting picture or removes it.
async fn decide(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<Decision>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !packs::decide(
        &app,
        &owner.display_name,
        body.pack_id,
        body.name,
        body.show,
    )
    .await?
    {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

/// Removes any picture from any pack, for a complaint about a picture already shown.
async fn owner_remove(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path((id, name)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !packs::remove_any(&app, &owner.display_name, id, name).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}
