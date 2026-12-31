//! Pages, static assets and feeds.

use super::ApiResult;
use crate::app::App;
use crate::feeds;
use crate::lifecycle::public_status;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use quick_xml::escape::escape;
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::json;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use syrnyk_bridge::now_ms;
use syrnyk_core::look::{self, FontChoice};

#[derive(RustEmbed)]
#[folder = "../../web/"]
struct Assets;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/", get(viewer_page))
        .route("/studio", get(|state| page(state, "studio.html")))
        .route("/admin", get(|state| page(state, "admin.html")))
        .route("/setup", get(setup_page))
        .route("/offline", get(|state| page(state, "offline.html")))
        .route("/help", get(|state| page(state, "help.html")))
        .route("/privacy", get(|state| page(state, "privacy.html")))
        .route("/recordings", get(recordings_page))
        .route("/clips", get(clips_page))
        .route("/region", get(|state| page(state, "region.html")))
        .route("/chat", get(|state| page(state, "chat.html")))
        .route("/emotes", get(|state| page(state, "emotes.html")))
        .route("/alerts", get(|state| page(state, "alerts.html")))
        .route(
            "/chat-overlay",
            get(|state| page(state, "chat-overlay.html")),
        )
        .route(
            "/votes-overlay",
            get(|state| page(state, "votes-overlay.html")),
        )
        .route("/tts-overlay", get(|state| page(state, "tts-overlay.html")))
        .route(
            "/goals-overlay",
            get(|state| page(state, "goals-overlay.html")),
        )
        .route("/scene", get(|state| page(state, "scene.html")))
        .route("/qr", get(|state| page(state, "qr.html")))
        .route("/api/v1/qr", get(qr_codes))
        .route("/check", get(|state| page(state, "check.html")))
        .route("/requests/player", get(request_player_page))
        .route("/embed", get(embed_page))
        .route("/latency", get(latency_page))
        .route(
            "/latency/source",
            get(|state| page(state, "latency-source.html")),
        )
        .route("/api/v1/time", get(server_time))
        .route("/avatars/{hash}", get(avatar))
        .route("/api/v1/channel", get(channel))
        .route("/api/v1/admin/offline-export", get(offline_export))
        .route("/assets/{*path}", get(asset))
        .route("/theme.css", get(theme))
        .route("/custom.css", get(custom_css))
        .route("/themes.css", get(themes_css))
        .route("/api/v1/look", get(channel_look))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(service_worker))
        .route("/robots.txt", get(super::share::robots))
        .route("/frame.jpg", get(super::share::frame))
        .route("/feed.rss", get(rss))
        .route("/feed.atom", get(atom))
        .route("/schedule.ics", get(schedule))
        .route("/api/v1/status", get(status))
        .route("/healthz", get(|| async { "ok" }))
}

/// Reads an embedded text file.
pub(crate) fn embedded_text(name: &str) -> Option<String> {
    Assets::get(name).map(|file| String::from_utf8_lossy(&file.data).into_owned())
}

/// The form exists only on this computer; the public address just says so.
async fn setup_page(state: State<Arc<App>>) -> Response {
    let name = if super::local::is_local(&state) {
        "setup.html"
    } else {
        "setup-public.html"
    };
    page(state, name).await
}

/// The QR codes for the stream screen (В-580): public, like the addresses they hold. The
/// ПриватБанк envelope's code is there too while the streamer shows the envelope (В-628).
pub(super) async fn qr_codes(State(app): State<Arc<App>>) -> Json<serde_json::Value> {
    let mut codes = crate::qr::public_codes(&app);
    let envelope = if app.site().free_site {
        None
    } else {
        crate::privat_envelope::load(&app).await.ok().flatten()
    };
    codes["envelope"] = envelope
        .and_then(|envelope| crate::qr::labelled(&envelope.url))
        .unwrap_or_default();
    Json(codes)
}

async fn page(State(app): State<Arc<App>>, name: &'static str) -> Response {
    render_page(&app, name, "", &super::share::page_tags(&app, name))
}

#[derive(Deserialize)]
struct OneQuery {
    /// The recording or clip the link opens; anything but a number opens the list.
    id: Option<String>,
}

impl OneQuery {
    /// The number, unless what it opens is only for people who signed in.
    fn shared(self, app: &App) -> Option<i64> {
        let id = self.id?.parse().ok()?;
        (!app.site().members_only_stream).then_some(id)
    }
}

/// The recordings page; a link to one recording is shared with its title and cover.
async fn recordings_page(State(app): State<Arc<App>>, Query(query): Query<OneQuery>) -> Response {
    let name = "recordings.html";
    let one = match query.shared(&app) {
        Some(id) => crate::recordings::find(&app, id).await.ok().flatten(),
        None => None,
    };
    let tags = one.map_or_else(
        || super::share::page_tags(&app, name),
        |(recording, _)| super::share::recording_tags(&app, &recording),
    );
    render_page(&app, name, "", &tags)
}

/// The clips page; a link to one clip is shared with its title and frame.
async fn clips_page(State(app): State<Arc<App>>, Query(query): Query<OneQuery>) -> Response {
    let name = "clips.html";
    let one = match query.shared(&app) {
        Some(id) => crate::recordings::kept::one(&app, id).await.ok().flatten(),
        None => None,
    };
    let tags = one.map_or_else(
        || super::share::page_tags(&app, name),
        |clip| super::share::clip_tags(&app, &clip),
    );
    render_page(&app, name, "", &tags)
}

/// Footer line for viewers of a site behind Cloudflare (В-738), in the language the browser asks
/// for first, the same way the pages choose it (`i18n.js`).
fn proxy_footer_note(app: &App, headers: &HeaderMap) -> &'static str {
    if app.config.tunnel.provider.public_name().is_none() {
        return "";
    }
    if prefers_ukrainian(headers) {
        "<p class=\"note proxy-note\">Сайт працює через Cloudflare: він бачить вашу IP-адресу й сторінки, \
         які ви тут відкриваєте. <a href=\"/privacy#cloudflare\">Докладніше</a></p>"
    } else {
        "<p class=\"note proxy-note\">This site runs through Cloudflare, which sees your IP address and \
         the pages you open here. <a href=\"/privacy#cloudflare\">Details</a></p>"
    }
}

/// True when the first language the browser names that the site speaks is Ukrainian (or
/// Belarusian, which the pages show in Ukrainian).
fn prefers_ukrainian(headers: &HeaderMap) -> bool {
    let list = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    for tag in list.split(',') {
        let primary = tag
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .split('-')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match primary.as_str() {
            "uk" | "be" => return true,
            "en" => return false,
            _ => {}
        }
    }
    false
}

/// The privacy page's line about third parties: none, or Cloudflare when the site runs behind it.
fn third_parties_line(app: &App, ukrainian: bool) -> &'static str {
    let behind_proxy = app.config.tunnel.provider.public_name().is_some();
    match (ukrainian, behind_proxy) {
        (true, false) => THIRD_PARTIES_UK,
        (false, false) => THIRD_PARTIES_EN,
        (true, true) => THIRD_PARTIES_PROXY_UK,
        (false, true) => THIRD_PARTIES_PROXY_EN,
    }
}

const THIRD_PARTIES_UK: &str = "<li><b>Сторонні сервіси</b> її не отримують: тут немає реклами, лічильників, \
зовнішніх шрифтів і сторонніх серверів для відео.</li>";
const THIRD_PARTIES_EN: &str = "<li><b>Third parties</b> do not receive it: there are no ads, counters, external \
fonts or outside video servers here.</li>";
const THIRD_PARTIES_PROXY_UK: &str = "<li><b>Сторонні сервіси:</b> її бачить лише Cloudflare, через який працює цей \
сайт (розділ нижче). Реклами, лічильників і зовнішніх шрифтів тут немає.</li>";
const THIRD_PARTIES_PROXY_EN: &str = "<li><b>Third parties:</b> only Cloudflare, which this site runs through, sees \
it (section below). There are no ads, counters or external fonts here.</li>";

/// The privacy page's section about Cloudflare, in one language; empty without a tunnel.
fn proxy_privacy_section(app: &App, ukrainian: bool) -> &'static str {
    if app.config.tunnel.provider.public_name().is_none() {
        return "";
    }
    if ukrainian {
        PROXY_PRIVACY_UK
    } else {
        PROXY_PRIVACY_EN
    }
}

const PROXY_PRIVACY_UK: &str = "<section class=\"card stack\" id=\"cloudflare\"><h2>Сайт працює через Cloudflare</h2>\n\
<p>Цей сайт не має власної публічної IP-адреси, тому відвідувачі приходять на нього через Cloudflare Tunnel. \
Cloudflare розшифровує з'єднання на своїх серверах: він бачить вашу IP-адресу, сторінки, які ви відкриваєте, \
і повідомлення чату, перш ніж передати їх сюди. Як Cloudflare поводиться з цими даними, описано в \
<a href=\"https://www.cloudflare.com/privacypolicy/\" rel=\"noreferrer\">його політиці приватності</a>.</p>\n\
<p>Сам сайт поводиться так, як описано на цій сторінці, і вашої адреси не зберігає. До інших сайтів SyrnykCast \
ваш браузер і цей сайт звертаються напряму, не через Cloudflare.</p></section>";

const PROXY_PRIVACY_EN: &str = "<section class=\"card stack\" id=\"cloudflare\"><h2>This site runs through Cloudflare</h2>\n\
<p>This site has no public IP address of its own, so visitors reach it through Cloudflare Tunnel. Cloudflare \
decrypts the connection on its servers: it sees your IP address, the pages you open and the chat messages \
before passing them on here. How Cloudflare handles this data is described in \
<a href=\"https://www.cloudflare.com/privacypolicy/\" rel=\"noreferrer\">its privacy policy</a>.</p>\n\
<p>The site itself behaves as this page describes and does not keep your address. Your browser and this site \
reach other SyrnykCast sites directly, not through Cloudflare.</p></section>";

/// Fills a page template with the site's settings; `footer_note` follows the streamer's footer,
/// `share_tags` describe the page to messengers.
fn render_page(app: &App, name: &str, footer_note: &str, share_tags: &str) -> Response {
    page_answer(filled_page(app, name, footer_note, share_tags))
}

/// A page that plays the broadcast. It brings the state of the broadcast along and names the words of
/// the visitor's language, so the picture waits for no other question to the server.
fn render_player_page(app: &App, name: &str, headers: &HeaderMap, footer_note: &str) -> Response {
    let language = if prefers_ukrainian(headers) {
        "uk"
    } else {
        "en"
    };
    let status = serde_json::to_string(&public_status(app)).unwrap_or_default();
    let html =
        filled_page(app, name, footer_note, &super::share::page_tags(app, name)).map(|html| {
            html.replace("{{LOCALE}}", language)
                .replace("{{STATUS}}", &escape(status.as_str()))
        });
    page_answer(html)
}

fn page_answer(html: Option<String>) -> Response {
    html.map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        |html| ([(header::CACHE_CONTROL, "no-cache")], Html(html)).into_response(),
    )
}

fn filled_page(app: &App, name: &str, footer_note: &str, share_tags: &str) -> Option<String> {
    let template = embedded_text(name)?;
    let site = app.site();
    let html = template
        .replace("{{SHARE_TAGS}}", share_tags)
        .replace("{{SITE_NAME}}", &escape(site.site_name.as_str()))
        .replace("{{TAGLINE}}", &escape(site.tagline.as_str()))
        .replace("{{BOT_NAME}}", &escape(site.bot_name.as_str()))
        // Every page starts with the streamer's look; a viewer's own choice replaces it in the
        // browser before the page is drawn (see `web/assets/look.js`).
        .replace("{{THEME}}", "streamer")
        .replace("{{THEME_COLOR}}", &site.resolved_palette().panel.to_hex())
        .replace("{{CHAT_PLACE}}", site.layout.chat_side.id())
        .replace("{{HEADER_HTML}}", &site.custom_header_html)
        .replace(
            "{{FOOTER_HTML}}",
            &format!("{}{footer_note}", site.custom_footer_html),
        )
        .replace("{{THIRD_PARTIES_UK}}", third_parties_line(app, true))
        .replace("{{THIRD_PARTIES_EN}}", third_parties_line(app, false))
        .replace("{{PROXY_PRIVACY_UK}}", proxy_privacy_section(app, true))
        .replace("{{PROXY_PRIVACY_EN}}", proxy_privacy_section(app, false));
    Some(html)
}

/// Whether an `If-None-Match` header names `etag`. The comparison is weak, as the standard asks
/// for this header: a proxy that compresses the file, as Cloudflare does in front of `cloudflared`,
/// marks the tag `W/`, and the browser sends it back that way. The header may list several tags.
fn etag_matches(header: &str, etag: &str) -> bool {
    header
        .split(',')
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
}

/// Serves one embedded file from `web/assets`.
pub(crate) async fn asset(Path(path): Path<String>, headers: HeaderMap) -> Response {
    let name = format!("assets/{path}");
    let Some(file) = Assets::get(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let etag = format!("\"{}\"", hex::encode(file.metadata.sha256_hash()));
    let mime = mime_guess::from_path(&name).first_or_octet_stream();
    part_of_program(&name, &etag, &mime, file.data, &headers)
}

/// Answers with a file that changes only with the program: «not modified» to a browser that has it,
/// packed once for the rest.
fn part_of_program(
    name: &str,
    etag: &str,
    mime: &mime_guess::Mime,
    data: Cow<'static, [u8]>,
    headers: &HeaderMap,
) -> Response {
    let Ok(etag_value) = HeaderValue::from_str(etag) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Browsers ask again about a file with symbols for every new element that shows one of them: a
    // platform's logo in each chat message was a request to the server from every viewer. So these
    // files stay fresh for a minute; everything else is asked about, so no page mixes two versions.
    let revalidate = HeaderValue::from_static(if *mime == mime_guess::mime::IMAGE_SVG {
        "max-age=60"
    } else {
        "no-cache"
    });
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| etag_matches(value, etag))
    {
        return (
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, etag_value),
                (header::CACHE_CONTROL, revalidate),
            ],
        )
            .into_response();
    }
    let Ok(content_type) = HeaderValue::from_str(mime.as_ref()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let takes_gzip = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .is_some_and(accepts_gzip);
    let packed = (takes_gzip && compressible(mime))
        .then(|| gzipped(name, &data))
        .flatten();
    let mut response = (
        [
            (header::CONTENT_TYPE, content_type),
            (header::ETAG, etag_value),
            (header::CACHE_CONTROL, revalidate),
        ],
        match &packed {
            Some(bytes) => axum::body::Body::from(bytes.clone()),
            None => axum::body::Body::from(data),
        },
    )
        .into_response();
    if packed.is_some() {
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        headers.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    }
    response
}

/// Whether an `Accept-Encoding` value allows gzip (`gzip;q=0` refuses it).
fn accepts_gzip(value: &str) -> bool {
    value.split(',').any(|part| {
        let mut pieces = part.split(';');
        let name = pieces.next().unwrap_or_default().trim();
        let refused = pieces.any(|piece| {
            piece
                .trim()
                .strip_prefix("q=")
                .and_then(|q| q.trim().parse::<f32>().ok())
                .is_some_and(|q| q <= 0.0)
        });
        (name.eq_ignore_ascii_case("gzip") || name == "*") && !refused
    })
}

/// Text that gzip shrinks; fonts and pictures are compressed already.
fn compressible(mime: &mime_guess::Mime) -> bool {
    // `subtype()` leaves out what follows the «+», so the whole name is compared.
    mime.type_() == mime_guess::mime::TEXT
        || matches!(
            mime.essence_str(),
            "application/javascript"
                | "application/json"
                | "application/manifest+json"
                | "application/xml"
                | "image/svg+xml"
        )
}

/// Each file of the program packed once with the strongest gzip, instead of again for every visitor:
/// a raid of new viewers then costs the server no compression at all. The files are part of the
/// program, so the list cannot grow past them.
fn gzipped(name: &str, data: &[u8]) -> Option<axum::body::Bytes> {
    static PACKED: LazyLock<Mutex<HashMap<String, Option<axum::body::Bytes>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(known) = PACKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(name)
    {
        return known.clone();
    }
    let packed = if data.len() < 1024 {
        None
    } else {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        std::io::Write::write_all(&mut encoder, data).ok()?;
        let bytes = encoder.finish().ok()?;
        (bytes.len() < data.len()).then(|| axum::body::Bytes::from(bytes))
    };
    PACKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(name.to_owned(), packed.clone());
    packed
}

/// Whether the request comes from somebody who may see a picture hidden from the rest: the staff
/// who decide about it, or its author.
async fn may_see_hidden(app: &App, headers: &HeaderMap, hash: String) -> ApiResult<bool> {
    let Ok(viewer) = super::require_viewer(app, headers).await else {
        return Ok(false);
    };
    Ok(viewer.is_owner()
        || viewer.can(syrnyk_core::roles::Permission::DeleteMessages)
        || crate::avatars::is_author(app, hash, viewer.id).await?)
}

async fn avatar(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(hash): Path<String>,
) -> ApiResult<Response> {
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    // Not found now may be found later: a waiting picture is shown once the owner allows it.
    let missing = || {
        (
            StatusCode::NOT_FOUND,
            [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        )
            .into_response()
    };
    let Some(stored) = crate::avatars::load(&app, hash.clone()).await? else {
        return Ok(missing());
    };
    if stored.hidden && !may_see_hidden(&app, &headers, hash).await? {
        return Ok(missing());
    }
    let caching = if stored.hidden {
        "private, no-store"
    } else {
        "public, max-age=31536000, immutable"
    };
    let content_type =
        HeaderValue::from_str(&stored.mime).map_err(|_| super::ApiError::Internal)?;
    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, HeaderValue::from_static(caching)),
        ],
        stored.data,
    )
        .into_response())
}

fn channel_json(app: &App) -> serde_json::Value {
    let site = app.site();
    json!({
        "site_name": site.site_name,
        "tagline": site.tagline,
        "social_links": site.social_links,
        "next_stream_at_ms": site.next_stream_at_ms,
        "next_stream_note": site.next_stream_note,
        "avatar": site.channel_avatar,
        "banner": site.channel_banner,
        "panels": site.panels,
    })
}

/// Public facts kept by the service worker for the offline page.
async fn channel(State(app): State<Arc<App>>) -> Json<serde_json::Value> {
    Json(channel_json(&app))
}

/// A self-contained page for free static hosting, for when this computer is switched off.
async fn offline_export(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Response> {
    super::require_owner(&app, &headers).await?;
    let site = app.site();
    let links: String = site
        .social_links
        .iter()
        .map(|link| {
            format!(
                "<li><a href=\"{}\" rel=\"me noopener\">{}</a></li>",
                escape(link.url.as_str()),
                escape(link.title.as_str())
            )
        })
        .collect();
    let when = site
        .next_stream_at_ms
        .map(feeds::rfc3339)
        .map(|time| format!("<p><time datetime=\"{time}\">{time}</time></p>"))
        .unwrap_or_default();
    let html = format!(
        "<!doctype html><html lang=\"uk\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{name}</title><style>body{{font:18px/1.5 system-ui;max-width:36rem;margin:3rem auto;padding:0 1rem}}</style><h1>{name}</h1><p>{tagline}</p><p><a href=\"{site}\">Перейти на трансляцію</a></p>{when}<p>{note}</p><ul>{links}</ul></html>",
        name = escape(site.site_name.as_str()),
        tagline = escape(site.tagline.as_str()),
        site = escape(app.config.origin().as_str()),
        note = escape(site.next_stream_note.as_str()),
    );
    Ok((
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"index.html\"",
            ),
        ],
        html,
    )
        .into_response())
}

/// The viewer's page may show the game's page from the catalog's site and Spotify's player when
/// the streamer set one (В-117), and only those in a frame. Each frame is created when someone
/// opens it, and it is sandboxed by the page's script.
async fn viewer_page(state: State<Arc<App>>, headers: HeaderMap) -> Response {
    let origin = super::local::request_origin(&state);
    let mut frames: Vec<String> = crate::games::catalog_origin(&state).into_iter().collect();
    if crate::latest::spotify_shown(&state).await.unwrap_or(false) {
        frames.push("https://open.spotify.com".into());
    }
    let mut response = render_player_page(
        &state,
        "index.html",
        &headers,
        proxy_footer_note(&state, &headers),
    );
    if !frames.is_empty() {
        let policy = format!(
            "{}; frame-src {}",
            super::policy_for(&origin),
            frames.join(" ")
        );
        if let Ok(value) = HeaderValue::from_str(&policy) {
            response
                .headers_mut()
                .insert(header::CONTENT_SECURITY_POLICY, value);
        }
    }
    response
}

/// The request player for OBS may embed only YouTube's privacy-enhanced player
/// (the one exception to the policy for requests). The frame asks for it with the site's address
/// alone as the referrer, which YouTube needs; the rest of the site sends none.
async fn request_player_page(state: State<Arc<App>>) -> Response {
    let origin = super::local::request_origin(&state);
    let mut response = page(state, "requests-player.html").await;
    let policy = format!(
        "{}; frame-src https://www.youtube-nocookie.com",
        super::policy_for(&origin)
    );
    if let Ok(value) = HeaderValue::from_str(&policy) {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, value);
    }
    response
}

/// The player for other sites. Only the sites the owner named may show it, and only this page: the
/// rest of the site stays closed to frames, so nobody can lay an invisible chat or panel under a
/// button of theirs. Without named sites there is no such page.
async fn embed_page(state: State<Arc<App>>, headers: HeaderMap) -> Response {
    let sites = state.site().embed_sites.clone();
    if sites.is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let origin = super::local::request_origin(&state);
    let mut response = render_player_page(&state, "embed.html", &headers, "");
    let policy = super::policy_for(&origin).replace(
        "frame-ancestors 'none'",
        &format!("{} {}", super::SHOWN_IN_FRAMES, sites.join(" ")),
    );
    if let Ok(value) = HeaderValue::from_str(&policy) {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, value);
    }
    response
}

/// The comparison page may embed only the official Twitch player, and only after a click.
async fn latency_page(state: State<Arc<App>>) -> Response {
    let origin = super::local::request_origin(&state);
    let mut response = page(state, "latency.html").await;
    let policy = format!(
        "{}; frame-src https://player.twitch.tv",
        super::policy_for(&origin)
    );
    if let Ok(value) = HeaderValue::from_str(&policy) {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, value);
    }
    response
}

async fn server_time() -> Response {
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "now_ms": now_ms() })),
    )
        .into_response()
}

fn css_response(css: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        css,
    )
        .into_response()
}

/// The streamer's colours, typeface and sizes as CSS custom properties.
///
/// Every value here comes from checked settings (colours are only `#rrggbb`, the rest are
/// enumerations and clamped numbers), so nothing a person typed can break out of the rules.
async fn theme(State(app): State<Arc<App>>) -> Response {
    let site = app.site();
    // A built-in theme that changes shapes as well as colours keeps them for the streamer's pick.
    let shapes = if site.palette.is_none() {
        look::preset_extra_css(&site.theme, "html[data-theme=\"streamer\"]")
    } else {
        String::new()
    };
    css_response(format!(
        "/* The streamer's look. */\n:root[data-theme=\"streamer\"] {{ {} }}\n:root:not([data-streamer-layout=\"off\"]) {{ {} }}\n{}{shapes}",
        site.resolved_palette().css_declarations(),
        site.layout.css_declarations(),
        site.own_look.css(site.layout.font.stack())
    ))
}

/// The streamer's own stylesheet. Kept apart so viewers can switch it off on its own.
async fn custom_css(State(app): State<Arc<App>>) -> Response {
    css_response(app.site().custom_css.clone())
}

/// The style sheet of the built-in themes and its tag.
static PRESETS_CSS: LazyLock<(String, String)> = LazyLock::new(|| {
    let css = look::presets_css();
    let tag = format!("\"{}\"", crate::crypto::sha256_hex(css.as_bytes()));
    (css, tag)
});

/// Every built-in theme, for viewers who pick their own.
pub(crate) async fn themes_css(headers: HeaderMap) -> Response {
    let (css, etag) = &*PRESETS_CSS;
    part_of_program(
        "themes.css",
        etag,
        &mime_guess::mime::TEXT_CSS_UTF_8,
        Cow::Borrowed(css.as_bytes()),
        &headers,
    )
}

/// The setup helper has no streamer settings yet, so its pages keep the default look.
pub(crate) async fn empty_css() -> Response {
    css_response(String::new())
}

/// The channel's look as data, for the theme pickers and for apps that draw their own interface.
///
/// Documented in `docs/THEMES.md`; apps rely on its shape, so fields are only ever added.
async fn channel_look(State(app): State<Arc<App>>) -> Json<serde_json::Value> {
    let site = app.site();
    let palette = site.resolved_palette();
    let tokens: serde_json::Map<String, serde_json::Value> = palette
        .tokens()
        .into_iter()
        .map(|(name, colour)| (name.to_owned(), colour.to_hex().into()))
        .collect();
    let fonts: Vec<_> = FontChoice::ALL
        .iter()
        .map(|font| json!({ "id": font.id(), "stack": font.stack() }))
        .collect();
    Json(json!({
        "version": 1,
        "channel": {
            "theme": site.theme,
            "custom_colours": site.palette.is_some(),
            "palette": palette,
            "tokens": tokens,
            "layout": site.layout,
            "has_custom_css": !site.custom_css.trim().is_empty(),
            "has_own_fonts": site.own_look.has_fonts(),
            "has_chat_background": site.own_look.has_chat_background(),
            "has_custom_html": !(site.custom_header_html.trim().is_empty() && site.custom_footer_html.trim().is_empty()),
        },
        "presets": look::PRESETS,
        "auto": { "dark": look::DEFAULT_PRESET, "light": look::AUTO_LIGHT_PRESET },
        "fonts": fonts,
        "minimum_contrast": look::MIN_TEXT_CONTRAST,
        "designs": site.design_gallery,
    }))
}

async fn manifest(State(app): State<Arc<App>>) -> Response {
    // The installed app speaks the site's main language (В-743) where the system shows its name.
    let lang = match crate::site_language::get(&app).await {
        Ok(crate::site_language::SiteLanguage::En) => "en",
        _ => "uk",
    };
    let site = app.site();
    let palette = site.resolved_palette();
    let body = json!({
        // A fixed id keeps one installed app when the start address ever changes.
        "id": "/",
        "name": site.site_name,
        "short_name": site.site_name,
        "description": site.tagline,
        "lang": lang,
        "start_url": "/",
        "scope": "/",
        "display": "standalone",
        "background_color": palette.bg.to_hex(),
        "theme_color": palette.panel.to_hex(),
        "icons": [
            { "src": "/assets/syrnyk-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any" },
            { "src": "/assets/syrnyk-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any" },
            { "src": "/assets/syrnyk-maskable-192.png", "sizes": "192x192", "type": "image/png", "purpose": "maskable" },
            { "src": "/assets/syrnyk-maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
        ],
    });
    (
        [(header::CONTENT_TYPE, "application/manifest+json")],
        body.to_string(),
    )
        .into_response()
}

async fn service_worker() -> Response {
    let Some(text) = embedded_text("sw.js") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        text,
    )
        .into_response()
}

async fn rss(State(app): State<Arc<App>>) -> ApiResult<Response> {
    let items = feeds::recent_streams(&app).await?;
    let xml = feeds::rss(&app.site(), &app.config.origin(), &items);
    Ok((
        [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")],
        xml,
    )
        .into_response())
}

/// The announced broadcast for the calendar of a phone or a computer.
async fn schedule(State(app): State<Arc<App>>) -> Response {
    let text = feeds::calendar(&app.site(), &app.config.origin(), now_ms());
    (
        [
            (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "inline; filename=\"schedule.ics\"",
            ),
        ],
        text,
    )
        .into_response()
}

async fn atom(State(app): State<Arc<App>>) -> ApiResult<Response> {
    let items = feeds::recent_streams(&app).await?;
    let xml = feeds::atom(&app.site(), &app.config.origin(), &items, now_ms());
    Ok((
        [(header::CONTENT_TYPE, "application/atom+xml; charset=utf-8")],
        xml,
    )
        .into_response())
}

async fn status(State(app): State<Arc<App>>) -> Json<crate::lifecycle::PublicStatus> {
    Json(public_status(&app))
}

/// The page shown to visitors from refused countries. It stores and logs nothing.
pub(super) fn blocked_page(app: &App, country: [u8; 2], pass: Option<String>) -> Response {
    // A visitor without a valid code gets a new one; a valid code keeps being shown, so the code a
    // person already sent to the streamer stays the same.
    let code = pass.or_else(|| crate::geo::new_pass_code().ok());
    let (country_en, country_uk) = crate::geo::country_names(country);
    let page = embedded_text("blocked.html").unwrap_or_default();
    let body = country_section(&page, country)
        .replace("{{country_en}}", &country_en)
        .replace("{{country_uk}}", &country_uk)
        .replace("{{code}}", code.as_deref().unwrap_or(""));
    let mut response = (
        StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS,
        [(header::CACHE_CONTROL, "no-store")],
        Html(body),
    )
        .into_response();
    if let Some(code) = code
        && let Ok(cookie) = super::cookie_header(
            app,
            crate::geo::PASS_COOKIE,
            &code,
            crate::geo::PASS_MAX_AGE_SECONDS,
        )
    {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

/// Marks a part of the refusal page written for one country: `<!--country:RU-->…<!--/country-->`;
/// `<!--country:*-->` is the part for any other refused country.
const SECTION_START: &str = "<!--country:";
const SECTION_END: &str = "<!--/country-->";

/// Keeps the parts of the refusal page written for this country (or the general ones, when the page
/// has none for it) and drops the others (В-664, В-668).
fn country_section(page: &str, country: [u8; 2]) -> String {
    let own = format!("{SECTION_START}{}-->", String::from_utf8_lossy(&country));
    let wanted = if page.contains(&own) {
        own
    } else {
        format!("{SECTION_START}*-->")
    };
    let mut kept = String::with_capacity(page.len());
    let mut rest = page;
    while let Some(start) = rest.find(SECTION_START) {
        kept.push_str(&rest[..start]);
        let section = &rest[start..];
        let end = section.find(SECTION_END).unwrap_or(section.len());
        if let Some(text) = section[..end].strip_prefix(wanted.as_str()) {
            kept.push_str(text);
        }
        rest = section.get(end + SECTION_END.len()..).unwrap_or("");
    }
    kept.push_str(rest);
    kept
}

/// The refusal for a muscovite interface (В-648…В-650): the same page as `/region`. It must never
/// be cached for other people, so caches are told it depends on `Accept-Language` and is not stored.
pub(super) fn russian_interface_page() -> Response {
    let body = embedded_text("region.html").unwrap_or_default();
    (
        StatusCode::FORBIDDEN,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::VARY, "Accept-Language"),
        ],
        Html(body),
    )
        .into_response()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use syrnyk_core::look::{ChatSide, Density, default_preset};

    #[test]
    fn the_refusal_page_keeps_only_the_visitors_country() {
        let page = "a<!--country:RU-->ru<!--/country--><!--country:*-->any<!--/country-->b\
                    <!--country:RU-->RU<!--/country--><!--country:*-->ANY<!--/country-->c";
        assert_eq!(country_section(page, *b"RU"), "arubRUc");
        assert_eq!(country_section(page, *b"IR"), "aanybANYc");
        let real = embedded_text("blocked.html").unwrap();
        for country in [*b"RU", *b"IR", *b"KP"] {
            let kept = country_section(&real, country);
            assert!(!kept.contains("<!--country") && !kept.contains("<!--/country"));
            assert_eq!(kept.matches("<h1>").count(), 1);
            assert_eq!(kept.matches("<h2>").count(), 1);
        }
    }

    #[test]
    fn browser_copies_of_the_look_values_match_the_server() {
        let script = embedded_text("assets/look.js").unwrap();
        for font in FontChoice::ALL {
            let entry = format!("{}: '{}'", font.id(), font.stack());
            assert!(script.contains(&entry), "look.js lacks {entry}");
        }
        let places: Vec<String> = ChatSide::ALL
            .iter()
            .map(|place| format!("'{}'", place.id()))
            .collect();
        let entry = format!("const CHAT_PLACES = [{}];", places.join(", "));
        assert!(script.contains(&entry), "look.js lacks {entry}");
        for density in [Density::Compact, Density::Normal, Density::Roomy] {
            let id = serde_json::to_string(&density).unwrap();
            let (padding, line) = density.spacing();
            let entry = format!("{}: [{padding}, '{line}']", id.trim_matches('"'));
            assert!(script.contains(&entry), "look.js lacks {entry}");
        }
    }

    /// The account keeps exactly what the browser keeps (В-164).
    #[test]
    fn the_account_keeps_the_same_look_settings_as_the_browser() {
        let script = embedded_text("assets/look.js").unwrap();
        let schema = script
            .split_once("const SCHEMA = {")
            .and_then(|(_, rest)| rest.split_once("};"))
            .unwrap()
            .0;
        let browser: Vec<&str> = schema
            .split(['\n', ','])
            .filter_map(|part| part.trim().split_once(": ["))
            .map(|(key, _)| key)
            .collect();
        assert_eq!(browser, syrnyk_core::viewer_look::keys());
        let mut fonts: Vec<&str> = FontChoice::ALL.iter().map(|font| font.id()).collect();
        let mut kept = syrnyk_core::viewer_look::FONTS.to_vec();
        fonts.sort_unstable();
        kept.sort_unstable();
        assert_eq!(fonts, kept);
        let places: Vec<&str> = ChatSide::ALL.iter().map(|place| place.id()).collect();
        assert_eq!(places, syrnyk_core::viewer_look::CHAT_PLACES);
        assert!(script.contains(&format!(
            "const MAX_DESIGN_CSS = {} * 1024;",
            syrnyk_core::viewer_look::MAX_CSS / 1024
        )));
    }

    #[test]
    fn the_stylesheet_defaults_are_the_default_theme() {
        let css = embedded_text("assets/app.css").unwrap();
        let root = css
            .split_once(":root {")
            .and_then(|(_, rest)| rest.split_once('}'))
            .unwrap()
            .0;
        for (name, colour) in default_preset().palette.tokens() {
            let entry = format!("--{name}: {};", colour.to_hex());
            assert!(root.contains(&entry), "app.css :root lacks {entry}");
        }
    }

    #[test]
    fn pages_load_the_look_before_drawing_and_settings_pages_skip_custom_css() {
        for page in [
            "index.html",
            "studio.html",
            "offline.html",
            "admin.html",
            "setup.html",
            "help.html",
            "check.html",
        ] {
            let html = embedded_text(page).unwrap();
            let script = html
                .find("/assets/look.js")
                .unwrap_or_else(|| panic!("{page}"));
            let themes = html.find("/themes.css").unwrap_or_else(|| panic!("{page}"));
            assert!(themes < script, "{page}: stylesheets must come first");
            assert!(html.contains("data-theme=\"{{THEME}}\""), "{page}");
        }
        for page in [
            "admin.html",
            "setup.html",
            "setup-public.html",
            "check.html",
        ] {
            assert!(
                !embedded_text(page).unwrap().contains("/custom.css"),
                "{page} must stay usable whatever the custom CSS does"
            );
        }
    }

    async fn fetched(path: &str, accept: Option<&str>) -> (HeaderMap, Vec<u8>) {
        let mut headers = HeaderMap::new();
        if let Some(accept) = accept {
            headers.insert(
                header::ACCEPT_ENCODING,
                HeaderValue::from_str(accept).unwrap(),
            );
        }
        let response = asset(Path(path.to_owned()), headers).await;
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        (parts.headers, bytes.to_vec())
    }

    #[test]
    fn a_weak_or_listed_tag_still_means_not_modified() {
        let etag = "\"abc\"";
        assert!(etag_matches("\"abc\"", etag));
        assert!(etag_matches("W/\"abc\"", etag));
        assert!(etag_matches("\"old\", W/\"abc\"", etag));
        assert!(etag_matches("*", etag));
        assert!(!etag_matches("\"abd\"", etag));
        assert!(!etag_matches("abc", etag));
    }

    #[tokio::test]
    async fn text_files_go_out_packed_once_and_fonts_as_they_are() {
        let original = Assets::get("assets/viewer.js").unwrap().data.into_owned();
        let (headers, body) = fetched("viewer.js", Some("gzip, deflate, br")).await;
        assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
        assert_eq!(headers[header::VARY], "accept-encoding");
        assert!(
            body.len() * 3 < original.len(),
            "{} of {}",
            body.len(),
            original.len()
        );
        let mut unpacked = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&body[..]), &mut unpacked)
            .unwrap();
        assert_eq!(unpacked, original);
        // The second visitor gets the same packed bytes without packing again.
        assert_eq!(fetched("viewer.js", Some("gzip")).await.1, body);
        for refusing in [
            None,
            Some("identity"),
            Some("gzip;q=0, br"),
            Some("deflate"),
        ] {
            let (headers, plain) = fetched("viewer.js", refusing).await;
            assert!(
                !headers.contains_key(header::CONTENT_ENCODING),
                "{refusing:?}"
            );
            assert_eq!(plain, original, "{refusing:?}");
        }
        // The icons are text too, though their type begins with «image».
        let (headers, _) = fetched("icons.svg", Some("gzip")).await;
        assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
        // A chat message with a logo asks for nothing within a minute; code is asked about each time.
        assert_eq!(headers[header::CACHE_CONTROL], "max-age=60");
        let (headers, _) = fetched("viewer.js", None).await;
        assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
        let (headers, _) = fetched("fonts/FixelText-Regular.woff2", Some("gzip")).await;
        assert!(!headers.contains_key(header::CONTENT_ENCODING));
        assert!(accepts_gzip("br;q=1.0, gzip;q=0.8, *;q=0.1"));
        assert!(accepts_gzip("*"));
        assert!(!accepts_gzip("br"));
    }
}
