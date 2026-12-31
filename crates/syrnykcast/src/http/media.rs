//! WHIP publishing and WHEP playback endpoints.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_viewer};
use crate::app::App;
use crate::crypto::{random_token, secrets_equal, sha256_hex};
use crate::lifecycle::RUN;
use crate::server::STREAM_KEY;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError};
use syrnyk_media::relay::StartedSession;
use syrnyk_media::{QualityChoice, RelayError};

/// SDP offers are short text; anything larger is abuse.
const MAX_SDP_BYTES: usize = 64 * 1024;
const SDP_TYPE: &str = "application/sdp";
/// Sessions remembered by their address. Viewers who simply close the tab never say goodbye, so
/// without a limit this list would grow for as long as the server runs.
const MAX_TRACKED_SESSIONS: usize = 10_000;

pub(super) fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    let watching = Router::new()
        .route("/whep", post(watch))
        .route_layer(axum::middleware::from_fn_with_state(
            Arc::clone(app),
            super::require_watcher,
        ))
        .route("/whep", axum::routing::options(options));
    Router::new()
        .route("/whip", post(publish).options(options))
        .route("/whip/{token}", axum::routing::delete(stop_publish))
        .merge(watching)
        .route("/whep/{token}", axum::routing::delete(stop_watch))
        .route("/whep/{token}/quality", post(set_quality))
        .layer(DefaultBodyLimit::max(MAX_SDP_BYTES))
}

async fn options() -> Response {
    (
        StatusCode::NO_CONTENT,
        [(HeaderName::from_static("accept-post"), SDP_TYPE)],
    )
        .into_response()
}

fn sdp_text(headers: &HeaderMap, body: &Bytes) -> ApiResult<String> {
    let is_sdp = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with(SDP_TYPE));
    if !is_sdp {
        return Err(ApiError::BadRequest("Очікується application/sdp.".into()));
    }
    String::from_utf8(body.to_vec()).map_err(|_| ApiError::BadRequest("Некоректний SDP.".into()))
}

fn relay_error(error: RelayError) -> ApiError {
    match error {
        RelayError::BadOffer | RelayError::Negotiation => {
            ApiError::BadRequest("Не вдалося узгодити з'єднання.".into())
        }
        RelayError::Full | RelayError::TooManyFromOneAddress => ApiError::TooMany,
        RelayError::Stopped | RelayError::Socket(_) => ApiError::Internal,
    }
}

/// Remembers a session; when the list is full, the older half is forgotten. Session numbers only
/// grow, and a forgotten session still ends by itself when its connection goes silent.
fn remember_session(sessions: &mut HashMap<String, u64>, token: String, id: u64) {
    if sessions.len() >= MAX_TRACKED_SESSIONS {
        let oldest_kept = id.saturating_sub(MAX_TRACKED_SESSIONS as u64 / 2);
        sessions.retain(|_, known| *known > oldest_kept);
    }
    sessions.insert(token, id);
}

/// Tells the page which start of the server its video comes from (`PublicStatus::run`).
const RUN_HEADER: HeaderName = HeaderName::from_static("x-server-run");

fn session_response(app: &App, kind: &str, session: StartedSession) -> ApiResult<Response> {
    let token = random_token()?;
    remember_session(
        &mut app
            .media_sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        token.clone(),
        session.id,
    );
    let location =
        HeaderValue::from_str(&format!("/{kind}/{token}")).map_err(|_| ApiError::Internal)?;
    Ok((
        StatusCode::CREATED,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(SDP_TYPE)),
            (header::LOCATION, location),
            (RUN_HEADER, HeaderValue::from_static(RUN.as_str())),
        ],
        session.answer,
    )
        .into_response())
}

async fn check_stream_key(app: &App, headers: &HeaderMap) -> ApiResult<()> {
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or(ApiError::Unauthorized)?;
    let expected: String = app
        .load_secret(STREAM_KEY.to_owned())
        .await?
        .ok_or(ApiError::Internal)?;
    if secrets_equal(
        &sha256_hex(provided.as_bytes()),
        &sha256_hex(expected.as_bytes()),
    ) {
        Ok(())
    } else {
        Err(ApiError::Unauthorized)
    }
}

async fn publish(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    limit(&app, "whip", client_ip(&app, &headers, peer.0), 10, 60_000)?;
    check_stream_key(&app, &headers).await?;
    let session = app
        .media
        .publish(sdp_text(&headers, &body)?)
        .await
        .map_err(relay_error)?;
    session_response(&app, "whip", session)
}

/// The quality a viewer starts with: `?quality=720`, `?quality=audio` and so on.
#[derive(Deserialize)]
struct WatchQuery {
    quality: Option<String>,
}

/// Tallest picture a quality may name: 8K (В-493, В-494).
const MAX_PICTURE_HEIGHT: u32 = 4320;

/// Reads a starting quality; anything unknown starts with the strongest layer, as before.
fn starting_quality(text: Option<&str>) -> QualityChoice {
    match text {
        Some("medium") => QualityChoice::Medium,
        Some("low") => QualityChoice::Low,
        Some("audio") => QualityChoice::Audio,
        Some(height) => height
            .parse::<u32>()
            .ok()
            .filter(|height| (1..=MAX_PICTURE_HEIGHT).contains(height))
            .map_or(QualityChoice::High, QualityChoice::Height),
        None => QualityChoice::High,
    }
}

async fn watch(
    State(app): State<Arc<App>>,
    peer: Peer,
    Query(query): Query<WatchQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Response> {
    let from = client_ip(&app, &headers, peer.0);
    limit(&app, "whep", from, 30, 60_000)?;
    let session = app
        .media
        .watch_from(
            sdp_text(&headers, &body)?,
            starting_quality(query.quality.as_deref()),
            from,
        )
        .await
        .map_err(relay_error)?;
    session_response(&app, "whep", session)
}

fn take_session(app: &App, token: &str) -> Option<u64> {
    app.media_sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(token)
}

async fn stop_publish(
    State(app): State<Arc<App>>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    check_stream_key(&app, &headers).await?;
    let id = take_session(&app, &token).ok_or(ApiError::NotFound)?;
    app.broadcast.stopped_by_streamer();
    app.media.close(id);
    Ok(StatusCode::OK)
}

async fn stop_watch(
    State(app): State<Arc<App>>,
    Path(token): Path<String>,
) -> ApiResult<StatusCode> {
    let id = take_session(&app, &token).ok_or(ApiError::NotFound)?;
    app.media.close(id);
    Ok(StatusCode::OK)
}

#[derive(Deserialize)]
struct QualityBody {
    quality: QualityChoice,
}

async fn set_quality(
    State(app): State<Arc<App>>,
    Path(token): Path<String>,
    Json(body): Json<QualityBody>,
) -> ApiResult<StatusCode> {
    let id = app
        .media_sessions
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&token)
        .copied()
        .ok_or(ApiError::NotFound)?;
    app.media.set_quality(id, body.quality);
    Ok(StatusCode::NO_CONTENT)
}

/// Stream key for the settings page.
pub(super) async fn current_stream_key(app: &App) -> ApiResult<String> {
    app.load_secret(STREAM_KEY.to_owned())
        .await?
        .ok_or(ApiError::Internal)
}

/// Replaces the stream key.
pub(super) async fn rotate_stream_key(app: &App, headers: &HeaderMap) -> ApiResult<String> {
    require_viewer(app, headers).await?;
    let key = random_token()?;
    app.save_secret(STREAM_KEY.to_owned(), &key).await?;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_list_cannot_grow_forever() {
        let mut sessions = HashMap::new();
        let total = MAX_TRACKED_SESSIONS as u64 * 3;
        for id in 1..=total {
            remember_session(&mut sessions, format!("token-{id}"), id);
        }
        assert!(sessions.len() <= MAX_TRACKED_SESSIONS);
        assert_eq!(sessions.get(&format!("token-{total}")), Some(&total));
        assert_eq!(sessions.get("token-1"), None);
    }

    #[test]
    fn a_viewer_can_start_with_the_quality_their_screen_needs() {
        assert_eq!(starting_quality(None), QualityChoice::High);
        assert_eq!(starting_quality(Some("720")), QualityChoice::Height(720));
        assert_eq!(starting_quality(Some("4320")), QualityChoice::Height(4320));
        assert_eq!(starting_quality(Some("audio")), QualityChoice::Audio);
        assert_eq!(starting_quality(Some("low")), QualityChoice::Low);
        // Nonsense starts the way every viewer started before.
        for odd in ["0", "4321", "-1", "720p", "", "HIGH"] {
            assert_eq!(starting_quality(Some(odd)), QualityChoice::High, "{odd}");
        }
    }
}
