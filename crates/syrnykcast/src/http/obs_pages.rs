//! Where the pages for OBS are open, for the cards of the creator's panel that give their addresses.

use super::{ApiResult, Peer, client_ip, require_permission};
use crate::app::App;
use crate::obs_pages::{Page, Places};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use syrnyk_core::roles::Permission;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/v1/admin/obs-pages", get(show))
}

/// What is open now, as the person behind this request may be told.
pub(super) fn open_now(app: &App, headers: &HeaderMap, peer: Peer) -> BTreeMap<Page, Places> {
    app.obs_pages.seen_from(client_ip(app, headers, peer.0))
}

/// Counts alone, so the whole team may see them: polls, goals and the look of the site belong to
/// different roles. `site` is the address that works from everywhere: the owner's panel is open at
/// `localhost`, and OBS on another computer cannot use that.
async fn show(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    Ok(Json(json!({
        "site": app.config.origin(),
        "open": open_now(&app, &headers, peer),
    })))
}
