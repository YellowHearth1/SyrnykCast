//! HTTP routes and the protections every request passes through.

mod achievements;
mod address_change;
mod admin;
mod ai_report;
mod alerts;
pub(crate) mod auth;
mod auto_replies;
mod backups;
mod badges;
mod ban_evasion;
mod channel_friends;
mod channel_goals;
mod chat;
mod chat_admission;
mod chat_overlay;
mod cinema;
mod commands;
mod country_allowlist;
mod directory;
mod donatello;
mod donation_codes;
mod frequent;
mod games;
mod go;
mod guide;
pub mod local;
mod media;
mod media_requests;
mod messaging;
mod moving;
mod network;
mod nudity;
mod obs_pages;
mod packs;
mod saved_media;
/// Link previews store their pictures the way uploads do (`crate::link_previews`).
pub(crate) use admin::{nudity_doubt, store_unchecked};
mod about;
mod about_order;
mod chat_link;
mod design_suggestions;
mod emoji_favourites;
mod fluxer_community;
mod latest;
mod my_data;
pub(crate) mod pages;
mod privatbank;
mod push;
mod recordings;
mod rehearsal;
mod restream;
mod rewards;
mod rtmp_ingest;
mod scene;
mod security;
mod sessions;
mod share;
mod stats;
mod stickers;
mod subscriptions;
mod timers;
mod tomatoes;
mod tools;
mod transcoding;
mod tts;
pub mod tunnel;
mod turns;
mod viewer_look;
mod votes;

use crate::app::{App, AppError};
use crate::crypto::CryptoError;
use crate::people::{self, Viewer};
use axum::Json;
use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use syrnyk_core::roles::Permission;
use tower_http::CompressionLevel;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};

/// Largest accepted request body. Custom CSS and HTML are the biggest legitimate payloads.
const MAX_BODY_BYTES: usize = 1024 * 1024;

pub(crate) use chat::OpenSockets;
pub(crate) use games::store_game_cover;

/// What a viewer reads when a page from before the free-site switch offers something paid (В-588).
const FREE_SITE_TEXT: &str =
    "Сайт тепер безплатний: підписка й оплата не потрібні, усе відкрито для всіх.";

/// An error answer for the browser.
#[derive(Debug)]
pub enum ApiError {
    /// Bad input, with an explanation.
    BadRequest(String),
    /// Sign-in is required.
    Unauthorized,
    /// Not allowed.
    Forbidden,
    /// Nothing there.
    NotFound,
    /// The owner must switch on two-factor sign-in first.
    TwoFactorRequired,
    /// This works only on the computer running the server.
    LocalOnly,
    /// Too many requests.
    TooMany,
    /// The nudity filter refused a picture; the owner may still add it after looking.
    NudityFlagged(String),
    /// The site became free (В-588) while a page opened before the switch still offered
    /// something paid; the page shows the plain explanation instead of a failure.
    FreeSite,
    /// Server failure; details stay in the log.
    Internal,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if matches!(self, Self::TwoFactorRequired) {
            let body = json!({ "error": "Спершу ввімкніть двофакторний вхід.", "need_2fa": true });
            return (StatusCode::FORBIDDEN, Json(body)).into_response();
        }
        if matches!(self, Self::LocalOnly) {
            let body = json!({
                "error": "Це доступно лише на комп'ютері, де працює сервер, через локальну адресу.",
                "local_only": true,
            });
            return (StatusCode::FORBIDDEN, Json(body)).into_response();
        }
        if let Self::NudityFlagged(message) = self {
            let body = json!({ "error": message, "nudity": true });
            return (StatusCode::BAD_REQUEST, Json(body)).into_response();
        }
        if matches!(self, Self::FreeSite) {
            let body = json!({ "error": FREE_SITE_TEXT, "free_site": true });
            return (StatusCode::CONFLICT, Json(body)).into_response();
        }
        let (status, message) = match self {
            Self::BadRequest(message) | Self::NudityFlagged(message) => {
                (StatusCode::BAD_REQUEST, message)
            }
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "Спершу увійдіть.".to_owned()),
            Self::Forbidden | Self::TwoFactorRequired | Self::LocalOnly => {
                (StatusCode::FORBIDDEN, "Недостатньо прав.".to_owned())
            }
            Self::NotFound => (StatusCode::NOT_FOUND, "Не знайдено.".to_owned()),
            Self::FreeSite => (StatusCode::CONFLICT, FREE_SITE_TEXT.to_owned()),
            Self::TooMany => (
                StatusCode::TOO_MANY_REQUESTS,
                "Забагато спроб. Зачекайте трохи.".to_owned(),
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Сталася внутрішня помилка.".to_owned(),
            ),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        tracing::error!(%error, "request failed");
        Self::Internal
    }
}

impl From<crate::db::DbError> for ApiError {
    fn from(error: crate::db::DbError) -> Self {
        AppError::from(error).into()
    }
}

impl From<CryptoError> for ApiError {
    fn from(error: CryptoError) -> Self {
        AppError::from(error).into()
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(error: serde_json::Error) -> Self {
        AppError::from(error).into()
    }
}

/// Result type of handlers.
pub type ApiResult<T> = Result<T, ApiError>;

/// Name of the session cookie. `__Host-` makes browsers refuse it without HTTPS.
pub(crate) fn session_cookie(app: &App) -> &'static str {
    if local::is_local(app) {
        "sc_session"
    } else {
        "__Host-sc_session"
    }
}

/// Name of the cookie tying a sign-in to one browser.
pub(crate) fn flow_cookie(app: &App) -> &'static str {
    if local::is_local(app) {
        "sc_flow"
    } else {
        "__Host-sc_flow"
    }
}

/// Name of the browser marker cookie (В-703): a random number that tells the site a browser
/// it has seen at a sign-in before. Only its hash is stored, next to the people who used it.
pub(crate) fn marker_cookie(app: &App) -> &'static str {
    if local::is_local(app) {
        "sc_browser"
    } else {
        "__Host-sc_browser"
    }
}

/// Builds a `Set-Cookie` value.
fn build_cookie(
    name: &str,
    value: &str,
    max_age_seconds: i64,
    attributes: &str,
) -> ApiResult<HeaderValue> {
    HeaderValue::from_str(&format!(
        "{name}={value}; Path=/; HttpOnly; Max-Age={max_age_seconds}; {attributes}"
    ))
    .map_err(|_| ApiError::Internal)
}

pub(crate) fn cookie_header(
    app: &App,
    name: &str,
    value: &str,
    max_age_seconds: i64,
) -> ApiResult<HeaderValue> {
    // Cookies ignore ports, so one set on the local door must not follow links from other sites.
    let attributes = if local::on_local_door() {
        "SameSite=Strict"
    } else if app.config.is_local_development() {
        "SameSite=Lax"
    } else {
        "SameSite=Lax; Secure"
    };
    build_cookie(name, value, max_age_seconds, attributes)
}

/// The cookie that ties a sign-in to this browser.
///
/// The way back from a sign-in service is a navigation from another site, which a `Strict` cookie
/// would not survive. It grants nothing alone: it works only with the one-time state value and
/// expires with the flow.
pub(crate) fn flow_cookie_header(
    app: &App,
    value: &str,
    max_age_seconds: i64,
) -> ApiResult<HeaderValue> {
    let attributes = if local::is_local(app) {
        "SameSite=Lax"
    } else {
        "SameSite=Lax; Secure"
    };
    build_cookie(flow_cookie(app), value, max_age_seconds, attributes)
}

/// Reads one cookie.
pub(crate) fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
}

/// The stored hash of the session this request came with; empty when it came without one.
pub(super) fn session_hash(app: &App, headers: &HeaderMap) -> String {
    read_cookie(headers, session_cookie(app))
        .map(|token| crate::crypto::sha256_hex(token.as_bytes()))
        .unwrap_or_default()
}

/// The signed-in person, if any.
pub(crate) async fn current_viewer(app: &App, headers: &HeaderMap) -> ApiResult<Option<Viewer>> {
    let Some(token) = read_cookie(headers, session_cookie(app)) else {
        return Ok(None);
    };
    Ok(people::viewer_for_session(app, &token).await?)
}

/// When the streamer shows the stream to signed-in people only, every road to its picture asks for
/// a sign-in: WebRTC, the fallback through the site, rewinding, recordings and clips.
pub(super) async fn require_watcher(
    State(app): State<Arc<App>>,
    request: axum::extract::Request,
    next: middleware::Next,
) -> Response {
    if app.site().members_only_stream {
        match current_viewer(&app, request.headers()).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({
                        "error": "Етер на цьому сайті бачать лише ті, хто ввійшов.",
                        "code": "sign_in_to_watch",
                    })),
                )
                    .into_response();
            }
            Err(error) => return error.into_response(),
        }
    }
    next.run(request).await
}

/// The signed-in person, or an error.
pub(crate) async fn require_viewer(app: &App, headers: &HeaderMap) -> ApiResult<Viewer> {
    current_viewer(app, headers)
        .await?
        .ok_or(ApiError::Unauthorized)
}

/// The signed-in person with a permission, or an error.
pub(crate) async fn require_permission(
    app: &App,
    headers: &HeaderMap,
    permission: Permission,
) -> ApiResult<Viewer> {
    let viewer = require_viewer(app, headers).await?;
    if !viewer.can(permission) {
        return Err(ApiError::Forbidden);
    }
    if viewer.is_owner() {
        require_enrolled(app).await?;
    }
    Ok(viewer)
}

/// Away from the server the owner has no powers unless that was allowed on the server itself,
/// and on a public site they stay locked until the second factor is on.
async fn require_enrolled(app: &App) -> ApiResult<()> {
    if !crate::security::owner_allowed_here(app) {
        Err(ApiError::LocalOnly)
    } else if crate::security::must_enroll(app).await? {
        Err(ApiError::TwoFactorRequired)
    } else {
        Ok(())
    }
}

/// The signed-in owner, even before two-factor sign-in is set up.
pub(crate) async fn require_owner_session(app: &App, headers: &HeaderMap) -> ApiResult<Viewer> {
    let viewer = require_viewer(app, headers).await?;
    if !viewer.is_owner() {
        Err(ApiError::Forbidden)
    } else if crate::security::owner_allowed_here(app) {
        Ok(viewer)
    } else {
        Err(ApiError::LocalOnly)
    }
}

/// The server owner with every protection in place, or an error.
pub(crate) async fn require_owner(app: &App, headers: &HeaderMap) -> ApiResult<Viewer> {
    let viewer = require_owner_session(app, headers).await?;
    require_enrolled(app).await?;
    Ok(viewer)
}

tokio::task_local! {
    /// The visitor's address for the request being served, as [`client_ip`] finds it.
    static CLIENT: IpAddr;
}

/// The address of the visitor whose request is being served, when one is known.
#[must_use]
pub fn current_client() -> Option<IpAddr> {
    CLIENT.try_with(|ip| *ip).ok()
}

/// Remembers the visitor's address for checks that run deep in a handler, such as the owner's
/// list of allowed addresses.
async fn remember_client(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or_else(|| SocketAddr::from(([127, 0, 0, 1], 0)), |info| info.0);
    let ip = client_ip(&app, request.headers(), peer);
    CLIENT.scope(ip, next.run(request)).await
}

/// How long one frame may wait for a WebSocket that stopped reading. A page that hangs, or a
/// connection that a stranger keeps open without reading, would otherwise hold its task, its
/// place and its queue forever.
const SEND_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Sends one frame, or gives up after [`SEND_LIMIT`]. Returns whether it went out.
pub(crate) async fn deliver<S, M>(sender: &mut S, message: M) -> bool
where
    S: futures_util::Sink<M> + Unpin,
{
    deliver_within(sender, message, SEND_LIMIT).await
}

async fn deliver_within<S, M>(sender: &mut S, message: M, limit: std::time::Duration) -> bool
where
    S: futures_util::Sink<M> + Unpin,
{
    use futures_util::SinkExt;
    matches!(
        tokio::time::timeout(limit, sender.send(message)).await,
        Ok(Ok(()))
    )
}

/// Address used for rate limits. Behind Caddy the last forwarded hop is the real client.
pub(crate) fn client_ip(app: &App, headers: &HeaderMap, peer: SocketAddr) -> IpAddr {
    // Through the site's own tunnel the visitor's address is in Cloudflare's header (В-738);
    // `X-Forwarded-For` there may carry entries the visitor wrote, so it is not read.
    if tunnel::on_tunnel_door() {
        return tunnel::visitor_address(headers).unwrap_or_else(|| peer.ip());
    }
    if app.config.trusts_proxy(peer.ip())
        && let Some(forwarded) = headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
        && let Some(ip) = forwarded
            .rsplit(',')
            .next()
            .and_then(|hop| hop.trim().parse().ok())
    {
        return ip;
    }
    peer.ip()
}

/// Applies a per-address limit.
pub(crate) fn limit(
    app: &App,
    bucket: &'static str,
    ip: IpAddr,
    count: usize,
    window_ms: u64,
) -> ApiResult<()> {
    if app.limiter.allow(bucket, ip, count, window_ms) {
        Ok(())
    } else {
        Err(ApiError::TooMany)
    }
}

/// [`crate::monobank::HOOK_PATH`] with the slash before the secret part.
const MONOBANK_HOOK: &str = "/api/v1/monobank/hook/";

/// Paths used by OBS, players, the streamer's programs and services such as Donatello. They
/// authenticate with a key or a bearer token, never with the session cookie, and send no browser
/// `Origin`.
fn is_token_path(path: &str) -> bool {
    path.starts_with("/whip")
        || path.starts_with("/whep")
        || path.starts_with("/api/v1/app/")
        // Donatello's server sends donations here with its own key.
        || path == "/api/v1/donatello/callback"
        // monobank calls the address with a secret part right after a transfer.
        || path.starts_with(MONOBANK_HOOK)
        // Ko-fi's server sends donations here with the owner's verification token.
        || path == crate::kofi::WEBHOOK_PATH
        // Buy Me a Coffee's server signs the donations it sends here.
        || path == crate::buy_me_a_coffee::WEBHOOK_PATH
        // So does Patreon's, for new pledges.
        || path == crate::patreon::WEBHOOK_PATH
}

/// Refuses state-changing requests that come from other websites.
async fn check_origin(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let changes_state = !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if changes_state && !is_token_path(request.uri().path()) {
        let origin = request
            .headers()
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok());
        if origin != Some(local::request_origin(&app).as_str()) {
            return ApiError::Forbidden.into_response();
        }
    }
    next.run(request).await
}

/// Answers from refused countries before any other work is done (В-659), unless the visitor's pass
/// code is in «Дозволені» (В-664). Nothing about the visitor is logged or stored.
async fn check_country(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    // The refusal page needs its own stylesheet and picture.
    if request.uri().path().starts_with("/assets/blocked") {
        return next.run(request).await;
    }
    let Some(country) = refused_country(&app, &request) else {
        return next.run(request).await;
    };
    let pass = read_cookie(request.headers(), crate::geo::PASS_COOKIE)
        .and_then(|code| crate::geo::clean_code(&code));
    if let Some(code) = &pass
        && crate::geo::is_allowed(&app, code).await.unwrap_or(false)
    {
        return next.run(request).await;
    }
    pages::blocked_page(&app, country, pass)
}

/// The refused country a request comes from: named by the proxy's country header, when one is
/// configured, or found by the visitor's address in the site's own copy of the country database.
/// Either one is enough, so a forged header cannot hide an address from a refused country.
///
/// Cloudflare's `CF-IPCountry` counts only for requests that came through the site's own tunnel
/// (В-738); on any other listener the header is someone's text like any other.
fn refused_country(app: &App, request: &Request) -> Option<[u8; 2]> {
    let geo = &app.config.geo;
    let from_tunnel = if tunnel::on_tunnel_door() {
        tunnel::visitor_country(request.headers()).filter(|country| geo.refuses(*country))
    } else {
        None
    };
    if from_tunnel.is_some() {
        return from_tunnel;
    }
    let from_header = if geo.country_header.is_empty() {
        None
    } else {
        request
            .headers()
            .get(geo.country_header.as_str())
            .and_then(|value| value.to_str().ok())
            .and_then(crate::geo::country_code)
            .filter(|country| geo.refuses(*country))
    };
    from_header.or_else(|| {
        let peer = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map_or_else(|| SocketAddr::from(([127, 0, 0, 1], 0)), |info| info.0);
        // Only refused countries are loaded, so any answer is a refused one.
        app.geo.country(client_ip(app, request.headers(), peer))
    })
}

/// Refuses every request from a browser set to a muscovite interface, on every page, stream and API
/// (В-648…В-650). Not a per-site setting. Only the request's own `Accept-Language` header is read:
/// nothing is logged, stored or sent anywhere, and the person can open the site again by choosing
/// another language. The client-side gate (`region-gate.js`) covers what the header does not show.
async fn check_interface_language(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    // The refusal page needs its own stylesheet and picture; the donation services' servers are
    // not people.
    let exempt = path.starts_with("/assets/blocked")
        || path == "/api/v1/donatello/callback"
        || path == crate::kofi::WEBHOOK_PATH
        || path == crate::buy_me_a_coffee::WEBHOOK_PATH
        || path == crate::patreon::WEBHOOK_PATH;
    if !exempt && asks_for_russian(request.headers()) {
        return pages::russian_interface_page();
    }
    next.run(request).await
}

/// Whether any `Accept-Language` header of the request names muscovite in any form.
fn asks_for_russian(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_LANGUAGE)
        .iter()
        .any(|value| {
            syrnyk_core::interface_language::accept_language_is_russian(&String::from_utf8_lossy(
                value.as_bytes(),
            ))
        })
}

/// Start of the rule that lets a page be shown in frames of other sites; only `/embed` has it.
pub(crate) const SHOWN_IN_FRAMES: &str = "frame-ancestors 'self'";

/// Content security policy for a site at `origin`.
pub(crate) fn policy_for(origin: &str) -> String {
    let websocket = origin.replacen("http", "ws", 1);
    format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; \
         media-src 'self' blob:; connect-src 'self' {websocket}; manifest-src 'self'; worker-src 'self'; \
         base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
    )
}

fn content_security_policy(app: &App) -> String {
    policy_for(&local::request_origin(app))
}

async fn security_headers(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let fixed = [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
        (
            HeaderName::from_static("permissions-policy"),
            "camera=(), microphone=(), geolocation=(), payment=(), usb=()",
        ),
    ];
    for (name, value) in fixed {
        headers.insert(name, HeaderValue::from_static(value));
    }
    // A page with narrower needs may have set its own policy.
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY)
        && let Ok(policy) = HeaderValue::from_str(&content_security_policy(&app))
    {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    // The older header knows no list of sites: next to such a list it would refuse them all.
    let framed = headers
        .get(header::CONTENT_SECURITY_POLICY)
        .and_then(|policy| policy.to_str().ok())
        .is_some_and(|policy| policy.contains(SHOWN_IN_FRAMES));
    if framed {
        headers.remove(header::X_FRAME_OPTIONS);
    }
    if !local::is_local(&app) {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000"),
        );
    }
    response
}

/// Address of the connecting peer. Tests without connection info count as loopback.
pub(crate) struct Peer(pub SocketAddr);

impl<S: Send + Sync> FromRequestParts<S> for Peer {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let address = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0);
        Ok(Self(
            address.unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 0))),
        ))
    }
}

/// What gzip is spent on. Pictures and event streams are left out by the library; fonts of the web,
/// sound, video and archives are packed already, and packing them again for every visitor only took
/// processor time.
fn worth_compressing() -> impl Predicate {
    DefaultPredicate::new()
        .and(NotForContentType::const_new("font/woff"))
        .and(NotForContentType::const_new("audio/"))
        .and(NotForContentType::const_new("video/"))
        .and(NotForContentType::const_new("application/zip"))
}

/// Builds the whole router.
pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .merge(auth::routes())
        .merge(achievements::routes())
        .merge(ai_report::routes())
        .merge(channel_goals::routes())
        .merge(chat::routes())
        .merge(channel_friends::routes())
        .merge(chat_admission::routes())
        .merge(ban_evasion::routes())
        .merge(auto_replies::routes())
        .merge(commands::routes())
        .merge(timers::routes())
        .merge(admin::routes(&app))
        .merge(games::routes(&app))
        .merge(go::routes())
        .merge(guide::routes())
        .merge(directory::routes())
        .merge(tools::routes())
        .merge(media::routes(&app))
        .merge(messaging::routes())
        .merge(rewards::routes())
        .merge(alerts::routes(&app))
        .merge(chat_overlay::routes())
        .merge(scene::routes())
        .merge(security::routes())
        .merge(sessions::routes())
        .merge(subscriptions::routes())
        .merge(media_requests::routes())
        .merge(donatello::routes())
        .merge(donation_codes::routes())
        .merge(cinema::routes())
        .merge(push::routes())
        .merge(nudity::routes())
        .merge(transcoding::routes())
        .merge(restream::routes())
        .merge(recordings::routes(&app))
        .merge(rehearsal::routes())
        .merge(badges::routes())
        .merge(packs::routes(&app))
        .merge(votes::routes())
        .merge(stats::routes())
        .merge(viewer_look::routes())
        .merge(emoji_favourites::routes())
        .merge(design_suggestions::routes())
        .merge(chat_link::routes())
        .merge(my_data::routes())
        .merge(fluxer_community::routes())
        .merge(privatbank::routes())
        .merge(tomatoes::routes())
        .merge(tts::routes())
        .merge(latest::routes())
        .merge(about::routes())
        .merge(rtmp_ingest::routes())
        .merge(about_order::routes())
        .merge(saved_media::routes())
        .merge(frequent::routes())
        .merge(moving::routes())
        .merge(address_change::routes())
        .merge(backups::routes())
        .merge(stickers::routes(&app))
        .merge(country_allowlist::routes())
        .merge(network::routes())
        .merge(obs_pages::routes())
        .merge(pages::routes())
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(
            CompressionLayer::new()
                .gzip(true)
                // Answers of a few dozen KiB come out within a tenth of the size of the usual level 6
                // for about half of its time.
                .quality(CompressionLevel::Precise(3))
                .compress_when(worth_compressing()),
        )
        .merge(recordings::file_routes(&app))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            check_origin,
        ))
        .layer(middleware::from_fn(check_interface_language))
        .layer(middleware::from_fn_with_state(
            Arc::new(turns::Turns::default()),
            turns::take_turn,
        ))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            check_country,
        ))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            security_headers,
        ))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            remember_client,
        ))
        .layer(middleware::from_fn(answer_alone))
        .with_state(app)
}

/// A mistake of the program in one request answers that request with an error and leaves the
/// stream and everybody else alone.
pub(crate) async fn answer_alone(request: Request, next: Next) -> Response {
    crate::one_request::alone(next.run(request))
        .await
        .unwrap_or_else(|| ApiError::Internal.into_response())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::pin::Pin;
    use std::task::{Context, Poll};

    /// A connection whose other side stopped reading: nothing ever fits.
    struct Stuck;

    impl futures_util::Sink<u8> for Stuck {
        type Error = ();
        fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
            Poll::Pending
        }
        fn start_send(self: Pin<&mut Self>, _: u8) -> Result<(), ()> {
            Ok(())
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
            Poll::Pending
        }
        fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), ()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn a_socket_that_stops_reading_is_given_up_on() {
        let limit = std::time::Duration::from_millis(50);
        let started = std::time::Instant::now();
        assert!(!super::deliver_within(&mut Stuck, 1, limit).await);
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        let mut open: Vec<u8> = Vec::new();
        assert!(super::deliver_within(&mut open, 2, limit).await);
        assert_eq!(open, [2]);
    }
}
