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
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, PoisonError};
use syrnyk_core::roles::Permission;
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

/// Forgets the sessions that have ended without telling the site, as when a tab is closed at once.
/// `running` was asked for after session `newest` started, so later ones stay too.
fn forget_ended(sessions: &mut HashMap<String, u64>, running: &[u64], newest: u64) {
    let running: HashSet<u64> = running.iter().copied().collect();
    sessions.retain(|_, known| *known > newest || running.contains(known));
}

/// Tells the page which start of the server its video comes from (`PublicStatus::run`).
const RUN_HEADER: HeaderName = HeaderName::from_static("x-server-run");

/// Remembers a session. A long evening leaves many ended ones in the list, so now and then only the
/// running ones are kept: everybody who still watches can change the quality.
async fn remember_session(app: &App, token: String, id: u64) {
    let list = || {
        app.media_sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    };
    let full = {
        let mut sessions = list();
        sessions.insert(token, id);
        sessions.len() >= MAX_TRACKED_SESSIONS.max(app.config.media.max_viewers.saturating_mul(2))
    };
    // A stopped relay runs nothing.
    if full {
        let running = app.media.sessions().await.unwrap_or_default();
        forget_ended(&mut list(), &running, id);
    }
}

async fn session_response(app: &App, kind: &str, session: StartedSession) -> ApiResult<Response> {
    let token = random_token()?;
    remember_session(app, token.clone(), session.id).await;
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
        crate::obs_door::wrong_key(app);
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
    // The key may have been changed meanwhile, and the change ended only what was on already.
    if let Err(refused) = check_stream_key(&app, &headers).await {
        app.media.close(session.id);
        return Err(refused);
    }
    session_response(&app, "whip", session).await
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
    if hidden_from(&app, &headers).await? {
        return Err(ApiError::NotFound);
    }
    let session = app
        .media
        .watch_from(
            sdp_text(&headers, &body)?,
            starting_quality(query.quality.as_deref()),
            from,
        )
        .await
        .map_err(relay_error)?;
    // A rehearsal that began meanwhile has already sent the other viewers away.
    if hidden_from(&app, &headers).await? {
        app.media.close(session.id);
        return Err(ApiError::NotFound);
    }
    session_response(&app, "whep", session).await
}

/// Whether a rehearsal («пробний етер») is on and this person has no part in it: only the owner and
/// whoever runs the stream see it.
async fn hidden_from(app: &App, headers: &HeaderMap) -> ApiResult<bool> {
    if !app.rehearsal.is_on() {
        return Ok(false);
    }
    let viewer = super::current_viewer(app, headers).await?;
    Ok(!viewer.is_some_and(|viewer| viewer.can(Permission::ManageStream)))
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

/// Replaces the stream key and ends the broadcast that is on: it came with the old key, and the
/// streamer may be changing it because a stranger broadcasts with it right now.
pub(super) async fn rotate_stream_key(app: &App, headers: &HeaderMap) -> ApiResult<String> {
    require_viewer(app, headers).await?;
    let key = random_token()?;
    app.save_secret(STREAM_KEY.to_owned(), &key).await?;
    if app.media.status().borrow().live {
        // Nothing waits for it to come back, as after a broken connection.
        app.broadcast.stopped_by_streamer();
    }
    app.rtmp_ingest.key_changed();
    app.media.close_broadcaster();
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_still_watches_stays_in_the_session_list() {
        let mut sessions: HashMap<String, u64> =
            (1..=10_000).map(|id| (format!("token-{id}"), id)).collect();
        // Session 3 has watched since the start, 10 000 has just begun; one more began meanwhile.
        sessions.insert("token-10001".into(), 10_001);
        forget_ended(&mut sessions, &[3, 10_000], 10_000);
        let mut kept: Vec<u64> = sessions.into_values().collect();
        kept.sort_unstable();
        assert_eq!(kept, [3, 10_000, 10_001]);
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
