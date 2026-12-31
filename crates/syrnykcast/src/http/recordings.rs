//! Routes of recordings (requirement В-708): the public list, each recording's parts with their
//! times, and the part files with byte ranges, so a browser jumps anywhere in a five-hour
//! recording without downloading it; the owner's choice, the «Keep» mark and removal. While a
//! broadcast is recorded, viewers go back in it (requirement В-733): its complete parts and the
//! live window, the last minutes as short pieces the browser's media source plays.

use super::{ApiError, ApiResult, require_owner, require_viewer};
use crate::app::App;
use crate::recordings::clips::{self, Refusal, Source};
use crate::recordings::kept::{self, KeepRefusal, RemoveRefusal};
use crate::recordings::whole::{self, WholeError, WholeState};
use crate::recordings::{self, RecordingSettings};
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::http_range::{Wanted, wanted};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// Bytes read from the disk at a time while sending a file.
const CHUNK: usize = 256 * 1024;

/// The list and the owner's routes.
pub(super) fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/recordings", get(list))
        .route("/api/v1/recordings/{id}/parts", get(parts))
        .route("/api/v1/recordings/{id}/chat", get(chat))
        .route("/api/v1/rewind", get(rewind))
        .route("/api/v1/rewind/clip", axum::routing::post(clip_live))
        .route(
            "/api/v1/recordings/{id}/clip",
            axum::routing::post(clip_recording),
        )
        .route("/api/v1/clips/limits", get(clip_limits))
        .route("/api/v1/clips/{id}", get(clip_state))
        .route("/api/v1/clips/{id}/keep", axum::routing::post(keep_clip))
        .route("/api/v1/kept-clips/{id}", get(one_kept).delete(remove_kept))
        .route("/api/v1/kept-clips", get(gallery))
        .route("/api/v1/admin/recordings", get(overview).put(save))
        .route("/api/v1/admin/recordings/{id}/keep", put(keep))
        .route(
            "/api/v1/admin/recordings/{id}",
            axum::routing::delete(remove),
        )
        .route(
            "/api/v1/admin/recordings/{id}/whole",
            get(whole_state).post(make_whole).delete(remove_whole),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            Arc::clone(app),
            super::require_watcher,
        ))
}

/// The files. They are added to the router outside its compression layer: a video is already
/// compressed, and a compressed answer could not be cut into byte ranges.
pub(super) fn file_routes(app: &Arc<App>) -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/recordings/{id}/parts/{part}", get(part_file))
        .route("/api/v1/recordings/{id}/cover", get(cover))
        .route("/api/v1/admin/recordings/{id}/whole/file", get(whole_file))
        .route("/api/v1/rewind/parts/{part}", get(rewind_part))
        .route("/api/v1/rewind/window/{file}", get(rewind_window))
        .route("/api/v1/rewind/buffer/{file}", get(rewind_buffer))
        .route("/api/v1/clips/{id}/file", get(clip_file))
        .route("/api/v1/kept-clips/{id}/video", get(kept_video))
        .route("/api/v1/kept-clips/{id}/frame", get(kept_frame))
        .route_layer(axum::middleware::from_fn_with_state(
            Arc::clone(app),
            super::require_watcher,
        ))
}

/// A clip: seconds on the recording's timeline and, if asked, the height to scale it to.
#[derive(Deserialize)]
struct ClipBody {
    start: f64,
    end: f64,
    #[serde(default)]
    upscale: Option<u32>,
}

async fn clip_live(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<ClipBody>,
) -> ApiResult<Json<Value>> {
    start_clip(&app, &headers, Source::Writing, &body).await
}

async fn clip_recording(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<ClipBody>,
) -> ApiResult<Json<Value>> {
    start_clip(&app, &headers, Source::Recording(id), &body).await
}

/// Guests make no clips (docs/CLIPS.md): a clip belongs to a signed-in person.
async fn start_clip(
    app: &Arc<App>,
    headers: &HeaderMap,
    source: Source,
    body: &ClipBody,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(app, headers).await?;
    match clips::start(app, &viewer.id, source, body.start, body.end, body.upscale).await {
        Ok(id) => Ok(Json(json!({ "id": id }))),
        Err(Refusal::Choice) => Err(ApiError::BadRequest(
            "Кліп триває щонайменше 1 секунду. Збільшити до 720p, 1080p або 1440p можна кліп до \
             1 хвилини."
                .into(),
        )),
        Err(Refusal::TooLong(seconds)) => Err(ApiError::BadRequest(format!(
            "На цьому сайті кліп триває до {}.",
            clip_length_words(seconds)
        ))),
        Err(Refusal::NoRecording) => Err(ApiError::NotFound),
        Err(Refusal::Busy) => Err(ApiError::TooMany),
        Err(Refusal::NoSpace) => Err(ApiError::BadRequest(NO_SPACE.into())),
    }
}

/// The longest clip in words: «1 хвилини», «2,5 хвилини», «5 хвилин».
fn clip_length_words(seconds: u32) -> String {
    let minutes = seconds / 60;
    let rest = seconds % 60;
    if rest == 0 {
        let word = if minutes == 1 {
            "хвилини"
        } else {
            "хвилин"
        };
        format!("{minutes} {word}")
    } else {
        format!("{minutes} хв {rest} с")
    }
}

/// How long a clip may be here, for the clip panel.
async fn clip_limits(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let chosen = recordings::settings(&app).await?;
    Ok(Json(json!({
        "max_seconds": chosen.max_clip_seconds,
        "upscale_up_to_seconds": recordings::UPSCALE_UP_TO_SECONDS,
    })))
}

/// Why no clip is made or kept while the disk is nearly full (requirement В-142).
const NO_SPACE: &str = "На сервері замало вільного місця, тож кліпи зараз недоступні. Власник сайту \
    може звільнити місце або змінити межу «Лишати вільними на диску» в налаштуваннях записів.";

async fn clip_state(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let state = clips::state(&app, id, &viewer.id).ok_or(ApiError::NotFound)?;
    Ok(Json(serde_json::to_value(state)?))
}

async fn clip_file(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> ApiResult<Response> {
    let viewer = require_viewer(&app, &headers).await?;
    let (path, name) = clips::file(&app, id, &viewer.id).ok_or(ApiError::NotFound)?;
    let mut response = send_file(&path, &headers, "video/mp4").await?;
    // The name is the server's own: digits, «clip-» and «.mp4».
    if let Ok(value) = HeaderValue::try_from(format!("attachment; filename=\"{name}\"")) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

/// The title its author gives a clip kept on the site.
#[derive(Deserialize)]
struct KeepClipBody {
    title: String,
}

/// Keeps a ready clip on the site and shows it in the chat as a card (requirement В-121).
async fn keep_clip(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<u64>,
    Json(body): Json<KeepClipBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    match kept::keep(&app, &viewer, id, &body.title).await {
        Ok(kept) => Ok(Json(json!({ "id": kept }))),
        Err(KeepRefusal::Title) => Err(ApiError::BadRequest(format!(
            "Назва кліпу — від 1 до {} символів.",
            kept::TITLE_CHARS
        ))),
        Err(KeepRefusal::NotReady) => Err(ApiError::NotFound),
        Err(KeepRefusal::Chat(crate::chat::ChatRefusal::Internal(error))) => {
            tracing::error!(%error, "a kept clip's title could not be checked");
            Err(ApiError::Internal)
        }
        Err(KeepRefusal::Chat(refusal)) => Err(ApiError::BadRequest(refusal.to_string())),
        Err(KeepRefusal::NoSpace) => Err(ApiError::BadRequest(NO_SPACE.into())),
        Err(KeepRefusal::DiskMissing) => Err(ApiError::BadRequest(
            "Диск, який власник сайту вибрав для кліпів, зараз не підключено, тож кліп не \
             збережено. Завантажити його на свій пристрій можна й далі."
                .into(),
        )),
        Err(KeepRefusal::Quota(limit)) => Err(ApiError::BadRequest(format!(
            "Ліміт кліпів у чаті на добу ({limit}) вичерпано. Спробуйте пізніше."
        ))),
        Err(KeepRefusal::Internal(error)) => {
            tracing::error!(%error, "a clip could not be kept");
            Err(ApiError::Internal)
        }
    }
}

/// Deletes a kept clip and its message in the chat, for its author or a moderator.
async fn remove_kept(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    match kept::remove(&app, &viewer, id).await {
        Ok(()) => Ok(Json(json!({ "ok": true }))),
        Err(RemoveRefusal::NotFound) => Err(ApiError::NotFound),
        Err(RemoveRefusal::NotAllowed) => Err(ApiError::Forbidden),
        Err(RemoveRefusal::Internal(error)) => {
            tracing::error!(%error, "a kept clip could not be deleted");
            Err(ApiError::Internal)
        }
    }
}

/// The video of a kept clip, with byte ranges; anyone who sees the card may play it.
async fn kept_video(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let path = kept::video(&app, id).ok_or(ApiError::NotFound)?;
    send_file(&path, &headers, "video/mp4").await
}

#[derive(serde::Deserialize)]
struct GalleryQuery {
    before: Option<i64>,
}

/// The clips section (В-540): kept clips, newest first, a page at a time.
async fn gallery(
    State(app): State<Arc<App>>,
    axum::extract::Query(query): axum::extract::Query<GalleryQuery>,
) -> ApiResult<Json<Value>> {
    let clips = kept::gallery(&app, query.before).await?;
    let more = clips.len() == usize::try_from(kept::GALLERY_PAGE).unwrap_or(usize::MAX);
    Ok(Json(json!({ "clips": clips, "more": more })))
}

/// One clip, for its own link.
async fn one_kept(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
) -> ApiResult<Json<kept::GalleryClip>> {
    kept::one(&app, id)
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound)
}

/// The frame on a kept clip's card.
async fn kept_frame(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let path = kept::frame(&app, id).ok_or(ApiError::NotFound)?;
    send_file(&path, &headers, "image/jpeg").await
}

/// A picture from the recording, for the list and for a shared link.
async fn cover(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let path = recordings::cover(&app, id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let mut response = send_file(&path, &headers, "image/jpeg").await?;
    // The picture of a finished recording never changes.
    let kept = HeaderValue::from_static("private, max-age=86400");
    response.headers_mut().insert(header::CACHE_CONTROL, kept);
    Ok(response)
}

async fn rewind(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(recordings::rewind(&app).await?)?))
}

/// A complete part of the recording being written.
async fn rewind_part(
    State(app): State<Arc<App>>,
    Path(index): Path<usize>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let folder = recordings::writing_folder(&app).ok_or(ApiError::NotFound)?;
    let parts = tokio::task::spawn_blocking({
        let folder = folder.clone();
        move || syrnyk_media::record::read_parts(&folder)
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    let part = parts.get(index).ok_or(ApiError::NotFound)?;
    send_file(&folder.join(&part.file), &headers, "video/mp4").await
}

/// A piece of the live window or its init piece; the name is checked against FFmpeg's own.
async fn rewind_window(
    State(app): State<Arc<App>>,
    Path(file): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if !syrnyk_media::live_window::is_window_file(&file) {
        return Err(ApiError::NotFound);
    }
    let folder = recordings::writing_folder(&app).ok_or(ApiError::NotFound)?;
    let path = folder
        .join(syrnyk_media::live_window::LIVE_FOLDER)
        .join(&file);
    send_file(&path, &headers, "video/mp4").await
}

/// The clip buffer's init piece (`init.mp4`) or a piece by its number, from memory
/// (requirements В-119, В-122). A number names another piece in the next broadcast, so nothing
/// is cached.
async fn rewind_buffer(
    State(app): State<Arc<App>>,
    Path(file): Path<String>,
) -> ApiResult<Response> {
    let piece = match file.as_str() {
        "init.mp4" => None,
        number
            if !number.is_empty()
                && number.len() <= 20
                && number.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            Some(number.parse::<u64>().map_err(|_| ApiError::NotFound)?)
        }
        _ => return Err(ApiError::NotFound),
    };
    let bytes = recordings::buffer_bytes(&app, piece).ok_or(ApiError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("video/mp4")),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        Bytes::copy_from_slice(&bytes),
    )
        .into_response())
}

async fn list(State(app): State<Arc<App>>) -> ApiResult<Json<Value>> {
    let recordings = recordings::list(&app).await?;
    Ok(Json(json!({ "recordings": recordings })))
}

async fn parts(State(app): State<Arc<App>>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let Some((recording, _)) = recordings::find(&app, id).await? else {
        return Err(ApiError::NotFound);
    };
    let Some((_, parts)) = recordings::parts(&app, id).await? else {
        return Err(ApiError::NotFound);
    };
    let times: Vec<Value> = parts
        .iter()
        .map(|part| json!({ "start": part.start, "end": part.end }))
        .collect();
    let duration = parts.last().map_or(0.0, |part| part.end);
    let chat = recordings::settings(&app).await?.show_chat;
    let chapters = crate::chapters::of_recording(&app, recording.started_at, duration).await?;
    Ok(Json(
        json!({ "parts": times, "duration": duration, "chat": chat, "chapters": chapters }),
    ))
}

/// Seconds of chat one answer holds at most.
const CHAT_WINDOW: f64 = 600.0;

/// Where on the recording's timeline the chat is read from, in seconds.
#[derive(Deserialize)]
struct ChatFrom {
    #[serde(default)]
    from: f64,
}

/// What the chat said while a part of the recording was live, when the owner lets it show. Each
/// message stands at its second of the recording; `until` is where the next answer begins.
async fn chat(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
    Query(ChatFrom { from }): Query<ChatFrom>,
) -> ApiResult<Json<Value>> {
    if !recordings::settings(&app).await?.show_chat {
        return Err(ApiError::NotFound);
    }
    let Some((recording, _)) = recordings::find(&app, id).await? else {
        return Err(ApiError::NotFound);
    };
    // The parts and not `duration_ms`, which a recording cut short by a power cut does not have.
    let parts = recordings::parts(&app, id).await?;
    let length = parts
        .and_then(|(_, parts)| parts.last().map(|part| part.end))
        .unwrap_or(0.0);
    if !(0.0..=length).contains(&from) {
        return Ok(Json(json!({ "messages": [], "until": length })));
    }
    let until = (from + CHAT_WINDOW).min(length);
    let moment = |seconds: f64| recording.started_at + (seconds * 1000.0) as i64;
    let messages = crate::chat::between(&app, moment(from), moment(until)).await?;
    let second = |sent_at: i64| (sent_at - recording.started_at) as f64 / 1000.0;
    // A busy chat fills the answer before its time is over: the next one goes on from there. When
    // that many messages share one moment, the rest of them is skipped rather than asked forever.
    let until = match messages.last() {
        Some(last) if messages.len() == crate::chat::MAX_BETWEEN => {
            second(last.sent_at_ms).max(from + 0.001)
        }
        _ => until,
    };
    let messages = messages
        .into_iter()
        .filter(|message| second(message.sent_at_ms) < until || until >= length)
        .map(|message| {
            let at = second(message.sent_at_ms);
            serde_json::to_value(message).map(|mut message| {
                message["at"] = json!(at);
                message
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(json!({ "messages": messages, "until": until })))
}

async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    Ok(Json(serde_json::to_value(recordings::view(&app).await?)?))
}

async fn save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<RecordingSettings>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !body.is_valid() {
        return Err(ApiError::BadRequest(
            "Дні — від 0 до 3650, гігабайти — від 1 до 100 000.".into(),
        ));
    }
    recordings::save(&app, &body).await?;
    let action = if body.enabled {
        "recordings_on"
    } else {
        "recordings_off"
    };
    app.audit(&owner.display_name, action, "", "").await?;
    Ok(Json(serde_json::to_value(recordings::view(&app).await?)?))
}

#[derive(Deserialize)]
struct KeepBody {
    keep: bool,
}

async fn keep(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<KeepBody>,
) -> ApiResult<Json<Value>> {
    require_owner(&app, &headers).await?;
    if !recordings::set_keep(&app, id, body.keep).await? {
        return Err(ApiError::NotFound);
    }
    Ok(Json(json!({ "ok": true })))
}

impl From<WholeError> for ApiError {
    fn from(error: WholeError) -> Self {
        match error {
            WholeError::Missing => Self::NotFound,
            WholeError::Internal(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// How the one file of a recording stands.
async fn whole_state(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<WholeState>> {
    require_owner(&app, &headers).await?;
    Ok(Json(whole::state(&app, id)))
}

/// Joins the parts of a recording into one file, for an editor or YouTube.
async fn make_whole(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<WholeState>> {
    require_owner(&app, &headers).await?;
    whole::start(&app, id).await?;
    Ok(Json(whole::state(&app, id)))
}

/// Stops the joining or removes the ready file; the recording itself stays.
async fn remove_whole(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<WholeState>> {
    require_owner(&app, &headers).await?;
    whole::remove(&app, id).await;
    Ok(Json(whole::state(&app, id)))
}

/// The one file, with byte ranges and a tag, so the browser goes on with a broken download from
/// where it stopped.
async fn whole_file(
    State(app): State<Arc<App>>,
    mut headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    require_owner(&app, &headers).await?;
    let WholeState::Ready { bytes, until_ms } = whole::state(&app, id) else {
        return Err(ApiError::NotFound);
    };
    let tag =
        HeaderValue::try_from(format!("\"{bytes}-{until_ms}\"")).map_err(|_| ApiError::Internal)?;
    // The rest of a file made anew would not fit the beginning of the old one.
    if headers.get(header::IF_RANGE).is_some_and(|had| had != tag) {
        headers.remove(header::RANGE);
    }
    let path = whole::file(&app, id).ok_or(ApiError::NotFound)?;
    let mut response = send_file(&path, &headers, "video/mp4").await?;
    let given = response.headers_mut();
    given.insert(header::ETAG, tag);
    // The page gives the file its name, after the broadcast.
    given.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment"),
    );
    Ok(response)
}

async fn remove(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner(&app, &headers).await?;
    if !recordings::remove(&app, id).await? {
        return Err(ApiError::NotFound);
    }
    app.audit(
        &owner.display_name,
        "recording_removed",
        &id.to_string(),
        "",
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn part_file(
    State(app): State<Arc<App>>,
    Path((id, index)): Path<(i64, usize)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let Some((folder, parts)) = recordings::parts(&app, id).await? else {
        return Err(ApiError::NotFound);
    };
    // Part names come from the recorder's own list and are checked by `read_parts`.
    let Some(part) = parts.get(index) else {
        return Err(ApiError::NotFound);
    };
    send_file(&folder.join(&part.file), &headers, "video/mp4").await
}

/// Sends a file whole or one byte range of it, without keeping it in memory.
async fn send_file(
    path: &std::path::Path,
    headers: &HeaderMap,
    content_type: &'static str,
) -> ApiResult<Response> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|_| ApiError::NotFound)?;
    let len = file.metadata().await.map_err(|_| ApiError::Internal)?.len();
    let asked = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let (status, start, count) = match wanted(asked, len) {
        Wanted::Whole => (StatusCode::OK, 0, len),
        Wanted::Part(start, end) => (StatusCode::PARTIAL_CONTENT, start, end - start + 1),
        Wanted::Unsatisfiable => {
            let mut response = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            response.headers_mut().insert(
                header::CONTENT_RANGE,
                HeaderValue::try_from(format!("bytes */{len}")).map_err(|_| ApiError::Internal)?,
            );
            return Ok(response);
        }
    };
    file.seek(std::io::SeekFrom::Start(start))
        .await
        .map_err(|_| ApiError::Internal)?;
    let body = Body::from_stream(
        futures_util::stream::unfold((file, count), |(mut file, left)| async move {
            if left == 0 {
                return None;
            }
            let size = usize::try_from(left).map_or(CHUNK, |left| left.min(CHUNK));
            let mut buffer = vec![0_u8; size];
            match file.read(&mut buffer).await {
                Ok(0) => None,
                Ok(read) => {
                    buffer.truncate(read);
                    let left = left.saturating_sub(read as u64);
                    Some((
                        Ok::<Bytes, std::io::Error>(Bytes::from(buffer)),
                        (file, left),
                    ))
                }
                Err(error) => Some((Err(error), (file, 0))),
            }
        })
        .fuse(),
    );
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let answer = response.headers_mut();
    answer.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    answer.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    answer.insert(header::CONTENT_LENGTH, HeaderValue::from(count));
    // The owner may remove a recording; the browser asks again instead of keeping a copy.
    answer.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if status == StatusCode::PARTIAL_CONTENT {
        let end = start + count - 1;
        answer.insert(
            header::CONTENT_RANGE,
            HeaderValue::try_from(format!("bytes {start}-{end}/{len}"))
                .map_err(|_| ApiError::Internal)?,
        );
    }
    Ok(response)
}
