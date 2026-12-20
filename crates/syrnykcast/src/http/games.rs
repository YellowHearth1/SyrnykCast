//! The current game: its public card and the streamer's tools.

use super::admin::store_upload;
use super::{ApiError, ApiResult, Peer, client_ip, limit, require_permission};
use crate::app::App;
use crate::games::card::GameCard;
use crate::games::{self, GameError};
use crate::images::{ImageKind, MAX_UPLOAD_BYTES, check_prepared};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::HeaderMap;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use syrnyk_core::roles::Permission;

const MINUTE_MS: u64 = 60_000;
/// Searches accepted per minute. Each keystroke pause may send one.
const MAX_SEARCHES: usize = 90;
const MIN_QUERY_CHARS: usize = 2;
const MAX_QUERY_CHARS: usize = 100;

impl From<GameError> for ApiError {
    fn from(error: GameError) -> Self {
        match error {
            GameError::App(error) => error.into(),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

/// Uploads are refused before their body is read, so strangers cannot fill the server's memory.
async fn require_stream_manager(
    State(app): State<Arc<App>>,
    request: Request,
    next: Next,
) -> Response {
    match require_permission(&app, request.headers(), Permission::ManageStream).await {
        Ok(_) => next.run(request).await,
        Err(error) => error.into_response(),
    }
}

pub(super) fn routes(app: &Arc<App>) -> Router<Arc<App>> {
    let cover = Router::new()
        .route("/api/v1/admin/game-cover", post(upload_cover))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(app),
            require_stream_manager,
        ));
    Router::new()
        .merge(cover)
        .route("/api/v1/game", get(current_card))
        .route("/api/v1/admin/games/search", get(search))
}

/// Keeps a picture that is ready as it is and compresses any other.
pub(crate) async fn store_game_cover(app: &App, bytes: Vec<u8>) -> ApiResult<String> {
    let mode = if check_prepared(&bytes, ImageKind::Cover).is_ok() {
        "manual"
    } else {
        "auto"
    };
    let (hash, _, _) = store_upload(app, ImageKind::Cover, mode, bytes).await?;
    Ok(hash)
}

async fn upload_cover(State(app): State<Arc<App>>, body: Bytes) -> ApiResult<Json<Value>> {
    let hash = store_game_cover(&app, body.to_vec()).await?;
    Ok(Json(json!({ "hash": hash })))
}

async fn current_card(State(app): State<Arc<App>>) -> Json<Option<GameCard>> {
    Json(app.games.current().map(|game| game.card.clone()))
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
}

async fn search(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageStream).await?;
    limit(
        &app,
        "game_search",
        client_ip(&app, &headers, peer.0),
        MAX_SEARCHES,
        MINUTE_MS,
    )?;
    let catalog = games::catalog_page(&app);
    let chars = query.q.trim().chars().count();
    if !(MIN_QUERY_CHARS..=MAX_QUERY_CHARS).contains(&chars) {
        return Ok(Json(
            json!({ "available": true, "results": [], "catalog": catalog }),
        ));
    }
    // A catalog that is off or unreachable must not stop the streamer from typing a title.
    Ok(Json(match games::search(&app, &query.q).await {
        Ok(results) => json!({ "available": true, "results": results, "catalog": catalog }),
        Err(error @ (GameError::CatalogOff | GameError::CatalogUnavailable)) => {
            json!({ "available": false, "results": [], "message": error.to_string(), "catalog": catalog })
        }
        Err(error) => return Err(error.into()),
    }))
}
