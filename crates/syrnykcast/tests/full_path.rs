//! Whole-server tests over real HTTP and WebSockets, with Twitch and sign-in imitated locally.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use axum::extract::ws::{Message as AxumMessage, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, delete, get, post};
use axum::{Form, Json, Router};
use futures_util::{SinkExt, StreamExt};
use reqwest::redirect::Policy;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use syrnykcast::app::{App, ServerEvent};
use syrnykcast::config::Config;
use syrnykcast::crypto::sha256_hex;
use syrnykcast::oauth::Endpoints;
use syrnykcast::owner_link::{OwnerLink, owner_link};
use syrnykcast::server;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

/// How long a test waits for something that must come. Every wait ends as soon as it comes, so a
/// longer limit costs nothing when all is well; 5 s ran out once while the whole workspace was
/// tested in parallel on an older computer (22.11.2026), and chat relayed into Twitch now waits 3 s
/// on purpose (requirement В-134).
const WAIT: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Mock {
    twitch_sent: Vec<Value>,
    /// What Donatello's `/subscribers` answers; `None` for an unknown address.
    donatello_subscribers: Option<Value>,
    /// Open EventSub connections: two for a linked channel.
    twitch_connections: usize,
    /// What Twitch's follower list answers, newest first.
    twitch_followers: Vec<Value>,
    /// The monobank jar's statement, as `/personal/statement` lists it.
    mono_statement: Vec<Value>,
    /// How many times the monobank client info was asked for.
    mono_info_calls: u32,
    /// The address monobank was asked to push movements to.
    mono_hook: Option<String>,
    /// Fluxer users in the streamer's community.
    fluxer_members: Vec<String>,
    /// Fluxer users who have the subscribers' role.
    fluxer_with_role: Vec<String>,
    /// The newest version GitHub knows of, if any.
    latest_release: Option<&'static str>,
    /// What the imitated GitHub says the time is, when it is not this computer's.
    github_date: Option<&'static str>,
    /// Bodies of the invites the bot made.
    fluxer_invites: Vec<Value>,
    /// The ПриватБанк account's statement, oldest first.
    privat_statement: Vec<Value>,
    twitch_bans: Vec<Value>,
    twitch_unbans: Vec<String>,
    webhook_bodies: Vec<(HeaderMap, String)>,
    webhook_failures_left: u32,
    token_verifier: Option<String>,
    token_redirect: Option<String>,
    forge_redirects: Vec<String>,
    helix_calls: Vec<HelixCall>,
    relay_events: Vec<Value>,
    events: Option<mpsc::UnboundedReceiver<String>>,
    /// Who signs in on Twitch for the next codes; otherwise the bot for bot scopes.
    device_people: std::collections::VecDeque<&'static str>,
    device_codes: u32,
    device_polls: HashMap<String, u32>,
    /// Client-Id header of every chat line the bot sent.
    twitch_client_ids: Vec<String>,
    /// Donations Donatello lists, newest first.
    donations: Vec<Value>,
    /// Notices the imitated push service accepted: headers and the encrypted body.
    pushes: Vec<(HeaderMap, Vec<u8>)>,
}

type Shared = Arc<Mutex<Mock>>;

#[derive(Clone, Debug)]
struct HelixCall {
    method: String,
    path: String,
    token: String,
    body: Value,
}

/// Stands in for every Twitch call that only has to be recorded.
async fn helix_call(
    State(mock): State<Shared>,
    method: axum::http::Method,
    uri: axum::http::Uri,
    headers: HeaderMap,
    body: String,
) -> Json<Value> {
    mock.lock().unwrap().helix_calls.push(HelixCall {
        method: method.to_string(),
        path: uri.to_string(),
        token: headers["authorization"].to_str().unwrap().to_owned(),
        body: serde_json::from_str(&body).unwrap_or(Value::Null),
    });
    Json(json!({"data": [{"id": "42"}]}))
}

/// The token monobank's imitation accepts.
const MONO_TOKEN: &str = "uMonoTestToken-1";

/// monobank's client info: two jars, one of them in dollars.
async fn mono_client_info(
    State(mock): State<Shared>,
    headers: HeaderMap,
) -> axum::response::Response {
    if headers.get("x-token").and_then(|value| value.to_str().ok()) != Some(MONO_TOKEN) {
        let refusal = json!({"errorDescription": "Unknown 'X-Token'"});
        return (StatusCode::FORBIDDEN, Json(refusal)).into_response();
    }
    mock.lock().unwrap().mono_info_calls += 1;
    Json(json!({"clientId": "c1", "name": "Олена", "accounts": [], "jars": [
        {"id": "jar-drone", "sendId": "jar/abc", "title": "На дрон", "description": "", "currencyCode": 980,
         "balance": 150_000, "goal": 1_000_000},
        {"id": "jar-usd", "sendId": "jar/usd", "title": "Dollars", "description": "", "currencyCode": 840,
         "balance": 500}
    ]}))
    .into_response()
}

/// monobank's «push movements here»: remembers the address.
async fn mono_set_hook(
    State(mock): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> StatusCode {
    if headers.get("x-token").and_then(|value| value.to_str().ok()) != Some(MONO_TOKEN) {
        return StatusCode::FORBIDDEN;
    }
    mock.lock().unwrap().mono_hook = body["webHookUrl"].as_str().map(str::to_owned);
    StatusCode::OK
}

/// The jar's statement since `from`, newest first like monobank's.
async fn mono_statement(
    State(mock): State<Shared>,
    Path((account, from)): Path<(String, i64)>,
    headers: HeaderMap,
) -> axum::response::Response {
    if headers.get("x-token").and_then(|value| value.to_str().ok()) != Some(MONO_TOKEN) {
        return StatusCode::FORBIDDEN.into_response();
    }
    assert_eq!(account, "jar-drone");
    let mut items: Vec<Value> = mock
        .lock()
        .unwrap()
        .mono_statement
        .iter()
        .filter(|item| item["time"].as_i64().unwrap() >= from)
        .cloned()
        .collect();
    items.reverse();
    Json(Value::Array(items)).into_response()
}

/// The newest published version, or GitHub's 404 while there is none.
async fn latest_release(State(mock): State<Shared>) -> axum::response::Response {
    let (latest, date) = {
        let mock = mock.lock().unwrap();
        (mock.latest_release, mock.github_date)
    };
    let mut answer = latest.map_or_else(
        || StatusCode::NOT_FOUND.into_response(),
        |tag| Json(json!({"tag_name": tag, "body": "…"})).into_response(),
    );
    if let Some(date) = date {
        answer.headers_mut().insert("date", date.parse().unwrap());
    }
    answer
}

/// The bot token the imitated Fluxer accepts, and its community, channel and roles.
const FLUXER_TOKEN: &str = "fluxer.bot-token_1";
const FLUXER_GUILD: &str = "100";

fn fluxer_bot(headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        == Some(&format!("Bot {FLUXER_TOKEN}"))
}

/// The bot as a member of the community: Fluxer's `GET /guilds/{g}/members/@me`.
async fn fluxer_me(headers: HeaderMap, Path(guild): Path<String>) -> axum::response::Response {
    if !fluxer_bot(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if guild != FLUXER_GUILD {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"code": "UNKNOWN_GUILD"})),
        )
            .into_response();
    }
    Json(json!({"user": {"id": "1"}, "roles": ["11"]})).into_response()
}

/// The community's roles: everyone, «Передплатник» (12) and the bot's role (11) above it.
async fn fluxer_roles(headers: HeaderMap) -> axum::response::Response {
    if !fluxer_bot(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!([
        {"id": "11", "position": 2, "permissions": "268435457"},
        {"id": "12", "position": 1, "permissions": "0"},
        {"id": FLUXER_GUILD, "position": 0, "permissions": "1024"}
    ]))
    .into_response()
}

async fn fluxer_invite(
    State(mock): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> axum::response::Response {
    if !fluxer_bot(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    mock.lock().unwrap().fluxer_invites.push(body);
    Json(json!({"code": "aBc123", "type": 0})).into_response()
}

/// Gives or takes the role; a person outside the community is an unknown member.
async fn fluxer_member_role(
    State(mock): State<Shared>,
    method: axum::http::Method,
    headers: HeaderMap,
    Path((_guild, user, _role)): Path<(String, String, String)>,
) -> axum::response::Response {
    if !fluxer_bot(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut mock = mock.lock().unwrap();
    if !mock.fluxer_members.contains(&user) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"code": "UNKNOWN_MEMBER"})),
        )
            .into_response();
    }
    mock.fluxer_with_role.retain(|given| *given != user);
    if method == axum::http::Method::PUT {
        mock.fluxer_with_role.push(user);
    }
    StatusCode::NO_CONTENT.into_response()
}

const PRIVAT_TOKEN: &str = "privat-autoclient-token";

fn privat_client(headers: &HeaderMap) -> bool {
    headers.get("token").and_then(|value| value.to_str().ok()) == Some(PRIVAT_TOKEN)
}

/// ПриватБанк's «is the day open» answer.
async fn privat_settings(headers: HeaderMap) -> axum::response::Response {
    if !privat_client(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({"status": "SUCCESS", "type": "settings", "settings": {}, "phase": "WRK", "work_balance": "N"}))
        .into_response()
}

/// The day's statement, one movement a page, so following pages is tested too.
async fn privat_interim(
    State(mock): State<Shared>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> axum::response::Response {
    if !privat_client(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let statement = mock.lock().unwrap().privat_statement.clone();
    let at: usize = query
        .get("followId")
        .and_then(|page| page.strip_prefix("page-"))
        .and_then(|page| page.parse().ok())
        .unwrap_or(0);
    let page: Vec<Value> = statement.iter().skip(at).take(1).cloned().collect();
    let more = at + 1 < statement.len();
    Json(
        json!({"status": "SUCCESS", "type": "transactions", "exist_next_page": more,
        "next_page_id": if more { json!(format!("page-{}", at + 1)) } else { Value::Null },
        "transactions": page}),
    )
    .into_response()
}

/// The channel's follower list, as `GET /helix/channels/followers` answers it.
async fn twitch_followers(State(mock): State<Shared>) -> Json<Value> {
    Json(json!({"data": mock.lock().unwrap().twitch_followers.clone()}))
}

/// The channel's own subscriber badges; one picture lives somewhere the server must not fetch from.
async fn channel_badges(headers: HeaderMap) -> Json<Value> {
    let host = headers["host"].to_str().unwrap().to_owned();
    Json(json!({"data": [{"set_id": "subscriber", "versions": [
        {"id": "0", "title": "Subscriber", "image_url_2x": format!("http://{host}/badges/v1/sub0/2")},
        {"id": "3", "title": "3-Month Subscriber", "image_url_2x": format!("http://{host}/badges/v1/sub3/2")},
        {"id": "9", "title": "Elsewhere", "image_url_2x": "http://192.0.2.1/elsewhere.png"}
    ]}]}))
}

/// Twitch's global badges: the role badges the site keeps (version 1 only) and one it does not.
async fn global_badges(headers: HeaderMap) -> Json<Value> {
    let host = headers["host"].to_str().unwrap().to_owned();
    let version = |id: &str, name: &str| json!({"id": id, "title": name, "image_url_2x": format!("http://{host}/badges/v1/{name}/2")});
    Json(json!({"data": [
        {"set_id": "subscriber", "versions": [version("0", "globalsub")]},
        {"set_id": "moderator", "versions": [version("1", "mod")]},
        {"set_id": "vip", "versions": [version("1", "vip"), version("2", "vip2")]},
        {"set_id": "broadcaster", "versions": [version("1", "broadcaster")]},
        {"set_id": "staff", "versions": [version("1", "staff")]}
    ]}))
}

/// A badge picture as Twitch's server sends it.
async fn badge_picture() -> impl IntoResponse {
    let png = b"\x89PNG\r\n\x1a\nbadge".to_vec();
    ([(axum::http::header::CONTENT_TYPE, "image/png")], png)
}

/// Twitch's stream key of the channel, recorded like other Helix calls.
async fn stream_key(
    State(mock): State<Shared>,
    uri: axum::http::Uri,
    headers: HeaderMap,
) -> Json<Value> {
    mock.lock().unwrap().helix_calls.push(HelixCall {
        method: "GET".into(),
        path: uri.to_string(),
        token: headers["authorization"].to_str().unwrap().to_owned(),
        body: Value::Null,
    });
    Json(json!({"data": [{"stream_key": "live_123456789_FakeKeyWXYZ"}]}))
}

/// A Nostr relay that stores every note and says OK.
async fn nostr_relay(State(mock): State<Shared>, upgrade: WebSocketUpgrade) -> impl IntoResponse {
    upgrade.on_upgrade(move |mut socket| async move {
        while let Some(Ok(AxumMessage::Text(text))) = socket.recv().await {
            let value: Value = serde_json::from_str(text.as_str()).unwrap();
            if value[0] == "EVENT" {
                let id = value[1]["id"].clone();
                mock.lock().unwrap().relay_events.push(value[1].clone());
                let answer = json!(["OK", id, true, ""]).to_string();
                if socket.send(AxumMessage::Text(answer.into())).await.is_err() {
                    return;
                }
            }
        }
    })
}

async fn google_user(headers: HeaderMap) -> Json<Value> {
    match headers["authorization"].to_str().unwrap() {
        // The same verified address as the Twitch account «mailer», written differently.
        "Bearer token-mailer" => Json(
            json!({"sub": "g-2000", "name": "Двійник", "email": " Same@Example.ua", "email_verified": true}),
        ),
        "Bearer token-unverified" => Json(
            json!({"sub": "g-3000", "name": "Незнайомка", "email": "same@example.ua", "email_verified": false}),
        ),
        _ => Json(json!({"sub": "g-1093", "name": "Олена з YouTube", "email": "olena@example.ua"})),
    }
}

/// Value the key check sends instead of a real authorization code.
const KEY_CHECK_CODE: &str = "syrnykcast-key-check";
const FORGE_TOKEN: &str = "forge-personal-token";
const FORGE_SECRET: &str = "forge-client-secret";
const GITLAB_TOKEN: &str = "gitlab-admin-token";
const GITLAB_SECRET: &str = "gitlab-client-secret";
/// The client id of the shared public application in these tests.
const SHARED_CLIENT: &str = "shared-client";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// Gives a code for twitch.tv/activate, like Twitch's device endpoint.
async fn twitch_device(
    State(mock): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> axum::response::Response {
    if form.get("client_id").map(String::as_str) != Some(SHARED_CLIENT) {
        let refusal = json!({"status": 400, "message": "invalid client"});
        return (StatusCode::BAD_REQUEST, Json(refusal)).into_response();
    }
    let mut mock = mock.lock().unwrap();
    mock.device_codes += 1;
    let number = mock.device_codes;
    let person = mock
        .device_people
        .pop_front()
        .unwrap_or(if form["scopes"].contains("user:bot") {
            "bot"
        } else {
            "streamer"
        });
    Json(json!({
        "device_code": format!("device-{person}-{number}"),
        "user_code": format!("CODE{number}"),
        "verification_uri": format!("https://www.twitch.tv/activate?public=true&device-code=CODE{number}"),
        "expires_in": 1800,
        "interval": 1,
    }))
    .into_response()
}

/// Says whose token it is, like Twitch's validate endpoint.
async fn twitch_validate(headers: HeaderMap) -> Json<Value> {
    let (id, login) = match headers["authorization"].to_str().unwrap() {
        "OAuth token-bot" => ("200", "syrnyk_bot"),
        "OAuth token-streamer" => ("100", "streamer"),
        _ => ("777", "viewer777"),
    };
    Json(
        json!({"client_id": SHARED_CLIENT, "login": login, "user_id": id, "scopes": [], "expires_in": 14_000}),
    )
}

/// The owner types the code on Twitch after the first check.
fn device_token(mock: &Shared, form: &HashMap<String, String>) -> axum::response::Response {
    assert!(
        !form.contains_key("client_secret"),
        "a public application has no secret"
    );
    assert_eq!(form["client_id"], SHARED_CLIENT);
    let code = form["device_code"].clone();
    let polls = {
        let mut mock = mock.lock().unwrap();
        let polls = mock.device_polls.entry(code.clone()).or_default();
        *polls += 1;
        *polls
    };
    if polls == 1 {
        let pending = json!({"status": 400, "message": "authorization_pending"});
        return (StatusCode::BAD_REQUEST, Json(pending)).into_response();
    }
    let person = code.split('-').nth(1).unwrap();
    Json(json!({"access_token": format!("token-{person}"), "refresh_token": "refresh", "expires_in": 14_000, "scope": ["user:bot"], "token_type": "bearer"}))
        .into_response()
}

const DONATELLO_KEY: &str = "donatello-test-key";

fn donatello_refusal(headers: &HeaderMap) -> Option<axum::response::Response> {
    let key = headers.get("x-token").and_then(|value| value.to_str().ok());
    // Donatello answers a wrong key with `success: false`, here with status 200 as it may.
    (key != Some(DONATELLO_KEY))
        .then(|| Json(json!({"success": false, "message": "Invalid token"})).into_response())
}

async fn donatello_me(headers: HeaderMap) -> axum::response::Response {
    if let Some(refusal) = donatello_refusal(&headers) {
        return refusal;
    }
    Json(json!({
        // The whole address of the page; some accounts get the name alone.
        "nickname": "Тестова сторінка", "pubId": "U1", "page": "https://donatello.to/test-channel", "isActive": true,
        "isPublic": true, "donates": {"totalAmount": 300, "totalCount": 1}, "createdAt": "2024-01-01 10:00:00"
    }))
    .into_response()
}

async fn donatello_donates(
    State(mock): State<Shared>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> axum::response::Response {
    if let Some(refusal) = donatello_refusal(&headers) {
        return refusal;
    }
    let page: usize = query["page"].parse().unwrap();
    let size: usize = query["size"].parse().unwrap();
    let all = mock.lock().unwrap().donations.clone();
    let total = all.len();
    let content: Vec<Value> = all.into_iter().skip(page * size).take(size).collect();
    let last = (page + 1) * size >= total;
    Json(json!({"content": content, "page": page, "size": size, "num": content.len(), "first": page == 0, "last": last, "total": total}))
        .into_response()
}

/// The subscribers a test put there, or 404 as for an address Donatello does not have.
async fn donatello_subscribers(
    State(mock): State<Shared>,
    headers: HeaderMap,
) -> axum::response::Response {
    if let Some(refusal) = donatello_refusal(&headers) {
        return refusal;
    }
    match mock.lock().unwrap().donatello_subscribers.clone() {
        Some(answer) => Json(answer).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn donatello_clients(headers: HeaderMap) -> axum::response::Response {
    if let Some(refusal) = donatello_refusal(&headers) {
        return refusal;
    }
    Json(json!({"clients": [
        {"clientName": "Колишній", "totalAmount": 5000},
        {"clientName": "Оля", "totalAmount": 1500},
        {"clientName": "Тарас", "totalAmount": "50"}
    ]}))
    .into_response()
}

/// Answers like YouTube's oEmbed: a title for a known video, 401 for one that may not be embedded.
async fn youtube_oembed(Query(query): Query<HashMap<String, String>>) -> axum::response::Response {
    assert_eq!(query["format"], "json");
    if query["url"] == "https://www.youtube.com/watch?v=dQw4w9WgXcQ" {
        return Json(json!({"title": "Пісня для етеру", "author_name": "Гурт"})).into_response();
    }
    StatusCode::UNAUTHORIZED.into_response()
}

/// Answers like Wikidata: a search finds a film and a novella of the same name.
async fn wikidata(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    if query["action"] == "wbsearchentities" {
        return Json(json!({"search": [{"id": "Q1409627"}, {"id": "Q12163224"}]}));
    }
    let film = json!({"labels": {"uk": {"value": "Тіні забутих предків"}},
    "descriptions": {"uk": {"value": "фільм 1965 року режисера Сергія Параджанова"}},
    "claims": {
        "P31": [{"mainsnak": {"datavalue": {"value": {"id": "Q11424"}}}}],
        "P577": [{"mainsnak": {"datavalue": {"value": {"time": "+1965-09-04T00:00:00Z"}}}}],
        "P2047": [{"mainsnak": {"datavalue": {"value": {"amount": "+97", "unit": "http://www.wikidata.org/entity/Q7727"}}}}]
    }});
    let novella = json!({"labels": {"uk": {"value": "Тіні забутих предків"}},
        "claims": {"P31": [{"mainsnak": {"datavalue": {"value": {"id": "Q7725634"}}}}]}});
    let mut entities = serde_json::Map::new();
    for id in query["ids"].split('|') {
        match id {
            "Q1409627" => entities.insert(id.to_owned(), film.clone()),
            "Q12163224" => entities.insert(id.to_owned(), novella.clone()),
            _ => entities.insert(id.to_owned(), json!({"missing": ""})),
        };
    }
    Json(json!({"entities": entities}))
}

fn kitsu_record() -> Value {
    json!({"id": "176", "attributes": {"canonicalTitle": "Spirited Away",
        "titles": {"en": "Spirited Away", "ja_jp": "千と千尋の神隠し"}, "startDate": "2001-07-20",
        "subtype": "movie", "episodeLength": 125, "synopsis": "A girl…"}})
}

/// Answers like Kitsu: one full-length anime.
async fn kitsu_search(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    assert_eq!(query["filter[subtype]"], "movie");
    Json(json!({"data": [kitsu_record()]}))
}

async fn kitsu_one(
    axum::extract::Path(id): axum::extract::Path<String>,
) -> axum::response::Response {
    if id == "176" {
        return Json(json!({"data": kitsu_record()})).into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

/// A page with preview tags, as a news site or a blog has.
async fn mock_page() -> axum::response::Response {
    (
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
        r#"<html><head><title>Запасна</title>
        <meta property="og:title" content="Сирники &amp; сметана">
        <meta property="og:description" content="Найкращий рецепт">
        <meta property="og:site_name" content="Кухня">
        <meta property="og:image" content="/site/picture.gif"></head><body>Текст</body></html>"#,
    )
        .into_response()
}

/// A one-pixel GIF.
async fn mock_picture() -> axum::response::Response {
    let gif: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
    (
        [(axum::http::header::CONTENT_TYPE, "image/gif")],
        gif.to_vec(),
    )
        .into_response()
}

/// A file that is not the NudeNet model, as if the download had been tampered with.
async fn fake_model() -> Vec<u8> {
    vec![7_u8; 1024]
}

/// Answers like a browser's push service; the address `gone` belongs to a browser that unsubscribed.
async fn push_service(
    State(mock): State<Shared>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> StatusCode {
    if id == "gone" {
        return StatusCode::GONE;
    }
    mock.lock().unwrap().pushes.push((headers, body.to_vec()));
    StatusCode::CREATED
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// The test's own Web Push decryption (RFC 8291), to read what the site sent to a browser.
fn open_push(body: &[u8], browser: &aws_lc_rs::agreement::PrivateKey, auth: &[u8]) -> Value {
    use aws_lc_rs::{aead, agreement, hkdf};
    struct Length(usize);
    impl hkdf::KeyType for Length {
        fn len(&self) -> usize {
            self.0
        }
    }
    let expand = |salt: &[u8], secret: &[u8], info: &[u8], length: usize| {
        let mut out = vec![0; length];
        hkdf::Salt::new(hkdf::HKDF_SHA256, salt)
            .extract(secret)
            .expand(&[info], Length(length))
            .unwrap()
            .fill(&mut out)
            .unwrap();
        out
    };
    let (salt, rest) = body.split_at(16);
    assert_eq!(u32::from_be_bytes(rest[..4].try_into().unwrap()), 4096);
    let (sender, ciphertext) = rest[5..].split_at(usize::from(rest[4]));
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(browser.compute_public_key().unwrap().as_ref());
    key_info.extend_from_slice(sender);
    let keying = agreement::agree(
        browser,
        agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, sender),
        (),
        |shared| Ok(expand(auth, shared, &key_info, 32)),
    )
    .unwrap();
    let key = expand(salt, &keying, b"Content-Encoding: aes128gcm\0", 16);
    let nonce = expand(salt, &keying, b"Content-Encoding: nonce\0", 12);
    let mut record = ciphertext.to_vec();
    let opened = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).unwrap())
        .open_in_place(
            aead::Nonce::try_assume_unique_for_key(&nonce).unwrap(),
            aead::Aad::empty(),
            &mut record,
        )
        .unwrap();
    assert_eq!(opened.last(), Some(&2), "a single, last record");
    serde_json::from_slice(&opened[..opened.len() - 1]).unwrap()
}

/// Turns Donatello's callbacks on and returns a way to send one, which answers with the status.
async fn donatello_callbacks(
    h: &Harness,
    owner: &Browser,
) -> impl Fn(Value) -> std::pin::Pin<Box<dyn Future<Output = u16> + Send>> {
    let setup = owner
        .post("/api/v1/admin/donatello/callback", json!({}))
        .await
        .1;
    let key = setup["key"].as_str().unwrap().to_owned();
    let url = format!("{}/api/v1/donatello/callback", h.base);
    move |body| {
        let request = reqwest::Client::new()
            .post(&url)
            .header("X-Key", &key)
            .json(&body);
        Box::pin(async move { request.send().await.unwrap().status().as_u16() })
    }
}

/// A callback as Donatello's own page describes it (В-543), with nothing out of the ordinary.
fn donatello_callback_body(id: &str, name: &str, message: &str) -> Value {
    json!({
        "pubId": id, "clientName": name, "message": message, "amount": "100", "currency": "UAH",
        "source": "donatello", "goal": "", "interactionMedia": "", "interactionMediaStartTime": "0",
        "isPaidFee": false, "isSubscription": false, "show": true, "createdAt": "1796126400"
    })
}

fn donation(id: &str, name: &str, message: &str, amount: u32, published: bool) -> Value {
    json!({
        "pubId": id, "clientName": name, "message": message, "amount": amount, "currency": "UAH",
        "goal": "", "isPublished": published, "createdAt": "2026-11-19 20:00:00"
    })
}

async fn token(
    State(mock): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> axum::response::Response {
    if form.get("grant_type").map(String::as_str) == Some(DEVICE_GRANT) {
        return device_token(&mock, &form);
    }
    let keys_fit = form.get("client_secret").is_some_and(|key| key == "secret");
    if form
        .get("grant_type")
        .is_some_and(|kind| kind == "client_credentials")
    {
        return if keys_fit {
            Json(json!({"access_token": "app", "expires_in": 60, "token_type": "bearer"}))
                .into_response()
        } else {
            let refusal = json!({"status": 403, "message": "invalid client secret"});
            (StatusCode::FORBIDDEN, Json(refusal)).into_response()
        };
    }
    if form["code"] == KEY_CHECK_CODE {
        let error = if keys_fit {
            "bad_verification_code"
        } else {
            "incorrect_client_credentials"
        };
        return Json(json!({"error": error})).into_response();
    }
    {
        let mut mock = mock.lock().unwrap();
        mock.token_verifier = form.get("code_verifier").cloned();
        mock.token_redirect = form.get("redirect_uri").cloned();
    }
    Json(
        json!({"access_token": format!("token-{}", form["code"]), "refresh_token": "refresh", "expires_in": 14_000}),
    )
    .into_response()
}

/// Answers like Forgejo: the id, the secret, the return address and the code, in this order.
async fn forge_token(
    State(mock): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let known_redirect = mock
        .lock()
        .unwrap()
        .forge_redirects
        .contains(&form["redirect_uri"]);
    let (error, description) = if form["client_id"] != "forge-app" {
        ("invalid_client", "cannot load client with client id: 'x'")
    } else if form["client_secret"] != FORGE_SECRET {
        ("unauthorized_client", "invalid client secret")
    } else if !known_redirect {
        ("unauthorized_client", "unexpected redirect URI")
    } else {
        ("unauthorized_client", "client is not authorized")
    };
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"error": error, "error_description": description})),
    )
}

async fn forge_create_app(
    State(mock): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    if headers["authorization"] != format!("token {FORGE_TOKEN}").as_str() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"message": "token is required"})),
        );
    }
    assert_eq!(body["confidential_client"], true);
    let redirects: Vec<String> = serde_json::from_value(body["redirect_uris"].clone()).unwrap();
    mock.lock().unwrap().forge_redirects = redirects;
    (
        StatusCode::CREATED,
        Json(
            json!({"id": 1, "name": body["name"], "client_id": "forge-app", "client_secret": FORGE_SECRET}),
        ),
    )
}

async fn gitlab_token(Form(form): Form<HashMap<String, String>>) -> impl IntoResponse {
    if form["client_id"] == "gitlab-app" && form["client_secret"] == GITLAB_SECRET {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_grant"})),
        )
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "invalid_client"})),
        )
    }
}

async fn gitlab_create_app(
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    if headers["authorization"] != format!("Bearer {GITLAB_TOKEN}").as_str() {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"message": "403 Forbidden"})),
        );
    }
    assert_eq!(form["scopes"], "read_user");
    (
        StatusCode::CREATED,
        Json(json!({"id": 2, "application_id": "gitlab-app", "secret": GITLAB_SECRET})),
    )
}

async fn github_user(headers: HeaderMap) -> impl IntoResponse {
    let auth = headers["authorization"].to_str().unwrap();
    let (id, name) = match auth {
        "Bearer token-olena" => (1, "Олена"),
        "Bearer token-lookalike" => (2, "Oлeнa"),
        _ => (3, "Тарас"),
    };
    (
        [(
            "github-authentication-token-expiration",
            "2030-01-01 00:00:00 UTC",
        )],
        Json(json!({"id": id, "login": format!("user{id}"), "name": name})),
    )
}

/// The imitated files of Piper's voice collection.
fn piper_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "uk/uk_UA/lada/x_low/uk_UA-lada-x_low.onnx",
            b"lada model".repeat(1000),
        ),
        (
            "uk/uk_UA/lada/x_low/uk_UA-lada-x_low.onnx.json",
            br#"{"num_speakers":1}"#.to_vec(),
        ),
        (
            "uk/uk_UA/lada/x_low/MODEL_CARD",
            b"Licence: see the source".to_vec(),
        ),
        (
            "uk/uk_UA/broken/x_low/uk_UA-broken-x_low.onnx",
            b"not what the list says".to_vec(),
        ),
        (
            "uk/uk_UA/broken/x_low/uk_UA-broken-x_low.onnx.json",
            b"{}".to_vec(),
        ),
        ("en/en_GB/alan/low/en_GB-alan-low.onnx", b"alan".to_vec()),
        ("en/en_GB/alan/low/en_GB-alan-low.onnx.json", b"{}".to_vec()),
        (
            "de/de_DE/thorsten/low/de_DE-thorsten-low.onnx",
            b"thorsten".to_vec(),
        ),
        (
            "de/de_DE/thorsten/low/de_DE-thorsten-low.onnx.json",
            b"{}".to_vec(),
        ),
    ]
}

/// The collection's list in its own shape: each file with its size and MD5 digest. The broken
/// voice's model does not match its digest.
async fn piper_list() -> Json<Value> {
    use md5::Digest;
    let mut voices = serde_json::Map::new();
    for (path, bytes) in piper_files() {
        let name = path.rsplit('/').next().unwrap();
        let key = name.split('.').next().unwrap().to_owned();
        let key = if name == "MODEL_CARD" {
            "uk_UA-lada-x_low".to_owned()
        } else {
            key
        };
        let digest = if key.contains("broken") && name.ends_with(".onnx") {
            "00000000000000000000000000000000".to_owned()
        } else {
            hex::encode(md5::Md5::digest(&bytes))
        };
        let family = &key[..2];
        let entry = voices.entry(key.clone()).or_insert_with(|| {
            json!({"key": key, "quality": "x_low", "num_speakers": 1, "files": {},
                "language": {"family": family, "name_native": if family == "uk" { "українська" } else { "English" }}})
        });
        entry["files"][path] = json!({"size_bytes": bytes.len(), "md5_digest": digest});
    }
    Json(Value::Object(voices))
}

async fn piper_file(Path(path): Path<String>) -> axum::response::Response {
    piper_files()
        .into_iter()
        .find(|(known, _)| *known == path)
        .map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |(_, bytes)| bytes.into_response(),
        )
}

/// Patreon's identity document, as v2 sends it: only the fields asked for.
async fn patreon_identity(
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    assert_eq!(query["fields[user]"], "full_name,vanity,image_url");
    let (id, vanity, name) = match headers["authorization"].to_str().unwrap() {
        "Bearer token-marta" => ("77", Value::Null, "Марта"),
        "Bearer token-ivan" => ("99", json!("ivan"), "Іван"),
        _ => ("88", json!("taras"), "Тарас"),
    };
    Json(json!({
        "data": {"id": id, "type": "user", "attributes": {"full_name": name, "vanity": vanity, "image_url": ""}},
        "links": {"self": format!("https://www.patreon.com/api/oauth2/v2/user/{id}")}
    }))
}

async fn twitch_user(headers: HeaderMap) -> Json<Value> {
    let auth = headers["authorization"].to_str().unwrap();
    let (id, login) = match auth {
        "Bearer token-bot" => ("200", "syrnyk_bot"),
        "Bearer token-streamer" => ("100", "streamer"),
        "Bearer token-mailer" => {
            let user = json!({"id": "778", "login": "mailer", "display_name": "mailer", "email": "same@example.ua"});
            return Json(json!({"data": [user]}));
        }
        _ => ("777", "viewer777"),
    };
    Json(json!({"data": [{"id": id, "login": login, "display_name": login}]}))
}

async fn chat_messages(
    State(mock): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    let mut mock = mock.lock().unwrap();
    let client_id = headers
        .get("client-id")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    mock.twitch_client_ids.push(client_id);
    mock.twitch_sent.push(body);
    Json(json!({"data": [{"message_id": "bot-copy-1", "is_sent": true, "drop_reason": null}]}))
}

async fn subscriptions() -> impl IntoResponse {
    (StatusCode::ACCEPTED, Json(json!({"data": []})))
}

async fn bans(State(mock): State<Shared>, Json(body): Json<Value>) -> Json<Value> {
    mock.lock().unwrap().twitch_bans.push(body);
    Json(json!({"data": []}))
}

async fn unban(
    State(mock): State<Shared>,
    Query(query): Query<HashMap<String, String>>,
) -> StatusCode {
    mock.lock()
        .unwrap()
        .twitch_unbans
        .push(query["user_id"].clone());
    StatusCode::NO_CONTENT
}

async fn delete_chat() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn webhook(State(mock): State<Shared>, headers: HeaderMap, body: String) -> StatusCode {
    let mut mock = mock.lock().unwrap();
    if mock.webhook_failures_left > 0 {
        mock.webhook_failures_left -= 1;
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    mock.webhook_bodies.push((headers, body));
    StatusCode::NO_CONTENT
}

fn eventsub_frame(id: &str, kind: &str, subscription: Option<&str>, payload: Value) -> AxumMessage {
    let mut metadata = json!({"message_id": id, "message_type": kind});
    if let Some(subscription) = subscription {
        metadata["subscription_type"] = json!(subscription);
    }
    AxumMessage::Text(
        json!({"metadata": metadata, "payload": payload})
            .to_string()
            .into(),
    )
}

async fn eventsub(State(mock): State<Shared>, upgrade: WebSocketUpgrade) -> impl IntoResponse {
    upgrade.on_upgrade(move |mut socket| async move {
        let welcome = json!({"session": {"id": "s", "keepalive_timeout_seconds": 60}});
        socket
            .send(eventsub_frame("w", "session_welcome", None, welcome))
            .await
            .unwrap();
        let mut receiver = {
            let mut mock = mock.lock().unwrap();
            mock.twitch_connections += 1;
            mock.events.take()
        };
        // Until the site hangs up; the next connection then gets the events.
        loop {
            let next = async {
                match receiver.as_mut() {
                    Some(events) => events.recv().await,
                    None => std::future::pending().await,
                }
            };
            let frame = tokio::select! {
                frame = next => frame,
                heard = socket.recv() => if let Some(Ok(_)) = heard { continue } else { None },
            };
            let Some(frame) = frame else { break };
            let value: Value = serde_json::from_str(&frame).unwrap();
            let subscription = value["type"].as_str().unwrap();
            let id = value["id"].as_str().unwrap();
            let notification = eventsub_frame(
                id,
                "notification",
                Some(subscription),
                json!({"event": value["event"]}),
            );
            socket.send(notification).await.unwrap();
        }
        let mut mock = mock.lock().unwrap();
        mock.twitch_connections -= 1;
        if receiver.is_some() {
            mock.events = receiver;
        }
    })
}

/// An imitation of LanguageTool: marks every «помилкa» (with a Latin «a») and says which language
/// it was asked for.
async fn languagetool_check(
    axum::extract::Form(form): axum::extract::Form<std::collections::HashMap<String, String>>,
) -> Json<Value> {
    let text = form.get("text").cloned().unwrap_or_default();
    let language = form.get("language").cloned().unwrap_or_default();
    let mut matches = Vec::new();
    for (start, _) in text.match_indices("помилкa") {
        let offset = text[..start].encode_utf16().count();
        matches.push(json!({
            "message": format!("Латинська літера ({language})"),
            "offset": offset,
            "length": "помилкa".encode_utf16().count(),
            "replacements": [{"value": "помилка"}, {"value": "помилки"}],
            "rule": {"id": "MIXED_ALPHABETS"}
        }));
    }
    Json(json!({ "matches": matches }))
}

async fn catalog_meta() -> Json<Value> {
    Json(json!({"version": 1, "word": 2, "parts": {"games": 1024, "find": 512, "names": 128}}))
}

async fn catalog_rules() -> Json<Value> {
    Json(json!({"except": [], "rules": [
        {"s": [], "n": ["genshin"], "c": [], "p": 1, "note": "Чому не раджу."}
    ]}))
}

async fn catalog_games() -> Json<Value> {
    let warning = |text: &str| {
        json!({"kind": "hostile", "label": "Ворожий розробник", "text": text,
               "source": "За базою VARTA.", "url": "https://varta.games/"})
    };
    Json(json!({
        "s275850": {"id": "s275850", "name": "No Man's Sky", "status": "Редагують: 70%", "tone": "wip",
                    "alert": null, "page": "https://example.org/ua/g/s275850",
                    "html": "<section>Уся сторінка гри лишається на сайті каталогу.</section>"},
        "s1924360": {"id": "s1924360", "name": "Погана гра", "status": "Ворожий розробник", "tone": "bad",
                     "alert": warning("Не купуйте цю гру."), "html": "<section>Попередження</section>"},
        "s66": {"id": "s66", "name": "", "status": "Ворожий розробник", "tone": "bad",
                "alert": warning("Лише вердикт.")}
    }))
}

async fn catalog_find() -> Json<Value> {
    Json(json!([
        [
            "s275850",
            "No Man's Sky",
            "Редагують: 70%",
            "wip",
            "",
            9,
            ""
        ],
        [
            "s1924360",
            "Погана гра",
            "Ворожий розробник",
            "bad",
            "hostile",
            1,
            ""
        ]
    ]))
}

async fn catalog_names() -> Json<Value> {
    Json(json!([]))
}

struct Harness {
    base: String,
    local: String,
    mock_base: String,
    mock: Shared,
    twitch_events: mpsc::UnboundedSender<String>,
    app: Arc<App>,
    data_dir: PathBuf,
}

fn free_udp() -> SocketAddr {
    UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

async fn harness() -> Harness {
    harness_at(None).await
}

async fn harness_at(public_site: Option<&str>) -> Harness {
    harness_with_catalog(public_site, None).await
}

/// `catalog` replaces the imitated game catalog, for example with an address nobody answers on.
async fn harness_with_catalog(public_site: Option<&str>, catalog: Option<&str>) -> Harness {
    harness_with(public_site, catalog, true).await
}

/// `local_instances` lets servers typed by the owner live on this computer, as the imitations do.
async fn harness_with(
    public_site: Option<&str>,
    catalog: Option<&str>,
    local_instances: bool,
) -> Harness {
    harness_blocking(public_site, catalog, local_instances, None).await
}

/// `blocked_sites` replaces the list of blocked sites the program carries (В-736).
async fn harness_blocking(
    public_site: Option<&str>,
    catalog: Option<&str>,
    local_instances: bool,
    blocked_sites: Option<syrnyk_core::blocked_sites::BlockedSites>,
) -> Harness {
    harness_configured(public_site, catalog, local_instances, blocked_sites, "").await
}

/// `settings` are more lines of the settings file, before its sections.
async fn harness_configured(
    public_site: Option<&str>,
    catalog: Option<&str>,
    local_instances: bool,
    blocked_sites: Option<syrnyk_core::blocked_sites::BlockedSites>,
    settings: &str,
) -> Harness {
    let (twitch_events, events) = mpsc::unbounded_channel();
    let mock = Arc::new(Mutex::new(Mock {
        events: Some(events),
        ..Mock::default()
    }));
    let router = Router::new()
        .route("/github/access_token", post(token))
        .route("/twitch/token", post(token))
        .route("/patreon/api/oauth2/token", post(token))
        .route("/piper-voices/voices.json", get(piper_list))
        .route(
            "/github-api/repos/YellowHearth1/SyrnykCast/releases/latest",
            get(latest_release),
        )
        .route("/piper-voices/{*path}", get(piper_file))
        .route("/patreon/api/oauth2/v2/identity", get(patreon_identity))
        .route("/twitch/device", post(twitch_device))
        .route("/donatello/me", get(donatello_me))
        .route("/youtube/oembed", get(youtube_oembed))
        .route("/wikidata/api", get(wikidata))
        .route("/kitsu/anime", get(kitsu_search))
        .route("/kitsu/anime/{id}", get(kitsu_one))
        .route("/donatello/donates", get(donatello_donates))
        .route("/donatello/clients", get(donatello_clients))
        .route("/donatello/subscribers", get(donatello_subscribers))
        .route("/twitch/validate", get(twitch_validate))
        .route("/google/userinfo", get(google_user))
        .route("/relay", any(nostr_relay))
        .route("/helix/moderation/warnings", any(helix_call))
        .route("/helix/moderation/moderators", any(helix_call))
        .route("/helix/channels/vips", any(helix_call))
        .route("/helix/chat/shoutouts", any(helix_call))
        .route("/helix/clips", any(helix_call))
        .route("/helix/channels/followers", get(twitch_followers))
        .route("/monobank/personal/client-info", get(mono_client_info))
        .route("/fluxer/v1/guilds/{guild}/members/@me", get(fluxer_me))
        .route("/fluxer/v1/guilds/{guild}/roles", get(fluxer_roles))
        .route("/privat/api/statements/settings", get(privat_settings))
        .route(
            "/privat/api/statements/transactions/interim",
            get(privat_interim),
        )
        .route("/fluxer/v1/channels/{channel}/invites", post(fluxer_invite))
        .route(
            "/fluxer/v1/guilds/{guild}/members/{user}/roles/{role}",
            any(fluxer_member_role),
        )
        .route("/monobank/personal/webhook", post(mono_set_hook))
        .route(
            "/monobank/personal/statement/{account}/{from}",
            get(mono_statement),
        )
        .route("/helix/chat/announcements", any(helix_call))
        .route("/helix/chat/settings", any(helix_call))
        .route("/helix/channels", any(helix_call))
        .route("/helix/games", any(helix_call))
        .route("/helix/streams/key", get(stream_key))
        .route("/helix/chat/badges", get(channel_badges))
        .route("/helix/chat/badges/global", get(global_badges))
        .route("/badges/v1/{id}/{size}", get(badge_picture))
        .route("/forge/login/oauth/access_token", post(forge_token))
        .route(
            "/forge/api/v1/user/applications/oauth2",
            post(forge_create_app),
        )
        .route("/gitlab/oauth/token", post(gitlab_token))
        .route("/gitlab/api/v4/applications", post(gitlab_create_app))
        .route("/github-api/user", get(github_user))
        .route("/helix/users", get(twitch_user))
        .route("/helix/chat/messages", post(chat_messages))
        .route("/helix/eventsub/subscriptions", post(subscriptions))
        .route("/helix/moderation/bans", post(bans).delete(unban))
        .route("/helix/moderation/chat", delete(delete_chat))
        .route("/eventsub", any(eventsub))
        .route("/hook", post(webhook))
        .route("/push/{id}", post(push_service))
        .route("/nudenet/model", get(fake_model))
        .route("/site/page", get(mock_page))
        .route("/site/picture.gif", get(mock_picture))
        .route("/catalog/ua/api/1/meta.json", get(catalog_meta))
        .route("/languagetool/v2/check", post(languagetool_check))
        .route("/catalog/ua/api/1/rules.json", get(catalog_rules))
        .route("/catalog/ua/api/1/g/{file}", get(catalog_games))
        .route("/catalog/ua/api/1/find/{file}", get(catalog_find))
        .route("/catalog/ua/api/1/names/{file}", get(catalog_names))
        .with_state(mock.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });
    let mock_base = format!("http://{mock_address}");

    let site_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = site_listener.local_addr().unwrap();
    let data_dir = std::env::temp_dir().join(format!(
        "syrnyk-test-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    let udp = free_udp();
    let text = format!(
        "base_url = '{}'\ndata_dir = '{}'\ntrusted_proxy = false\nlanguage = 'uk'\n{settings}\n[media]\nudp_bind = '{udp}'\nannounce = '{udp}'\n[geo]\ncountry_header = 'x-country'\n",
        public_site.map_or_else(
            || format!("http://127.0.0.1:{}", address.port()),
            str::to_owned
        ),
        data_dir.display()
    );
    let config = Config::parse(&text).unwrap();
    let endpoints = Endpoints {
        twitch_id: format!("{mock_base}/twitch"),
        twitch_api: format!("{mock_base}/helix"),
        twitch_eventsub: format!("ws://{mock_address}/eventsub"),
        github: format!("{mock_base}/github"),
        github_api: format!("{mock_base}/github-api"),
        google_auth: format!("{mock_base}/google/auth"),
        google_token: format!("{mock_base}/twitch/token"),
        google_userinfo: format!("{mock_base}/google/userinfo"),
        patreon: format!("{mock_base}/patreon"),
        piper_voices: format!("{mock_base}/piper-voices"),
        game_catalog: Some(catalog.map_or_else(|| format!("{mock_base}/catalog/"), str::to_owned)),
        allow_local_instances: local_instances,
        twitch_shared_client_id: SHARED_CLIENT.to_owned(),
        donatello_api: format!("{mock_base}/donatello"),
        donatello_poll: Duration::from_millis(200),
        monobank_api: format!("{mock_base}/monobank"),
        monobank_poll: Duration::from_millis(200),
        monobank_file_poll: Duration::from_millis(50),
        monobank_hook_anywhere: true,
        fluxer_api: format!("{mock_base}/fluxer"),
        fluxer_invite: "https://fluxer.example".to_owned(),
        fluxer_sync: Duration::from_millis(200),
        privatbank_api: format!("{mock_base}/privat"),
        privatbank_poll: Duration::from_millis(200),
        youtube_oembed: format!("{mock_base}/youtube/oembed"),
        wikidata_api: format!("{mock_base}/wikidata/api"),
        kitsu_api: format!("{mock_base}/kitsu"),
        nudenet_model: format!("{mock_base}/nudenet/model"),
        twitch_badges: format!("{mock_base}/badges/v1/"),
        // The imitated sites count as safe ones; 127.0.0.2 stays an unknown site.
        extra_safe_hosts: vec!["127.0.0.1".to_owned()],
        blocked_sites,
        ..Endpoints::default()
    };
    let (app, background) = server::build(config, endpoints).await.unwrap();
    server::start_background(&app, background).await.unwrap();
    let service =
        syrnykcast::http::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(site_listener, service).await });
    let door_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let door_address = door_listener.local_addr().unwrap();
    let door = syrnykcast::http::local::router(app.clone())
        .into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(door_listener, door).await });
    Harness {
        base: format!("http://{address}"),
        local: format!("http://{door_address}"),
        mock_base,
        mock,
        twitch_events,
        app,
        data_dir,
    }
}

/// Every test has a folder of its own of some 2 MB, and there are many tests. The folder of a failed
/// one stays, to look into.
impl Drop for Harness {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.data_dir);
        }
    }
}

#[derive(Clone)]
struct Browser {
    client: reqwest::Client,
    base: String,
    origin: String,
    cookies: Arc<Mutex<HashMap<String, String>>>,
}

impl Browser {
    fn new(base: &str) -> Self {
        // The server may close a connection on purpose, for example when it refuses an upload
        // before reading it; a pooled connection would then fail the next request at random.
        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            .pool_max_idle_per_host(0)
            .build()
            .unwrap();
        Self {
            client,
            base: base.to_owned(),
            origin: base.to_owned(),
            cookies: Arc::default(),
        }
    }

    fn cookie_header(&self) -> String {
        self.cookies
            .lock()
            .unwrap()
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The secret of the sign-in, as the browser keeps it.
    fn session_token(&self) -> String {
        let cookies = self.cookies.lock().unwrap();
        let found = cookies.iter().find(|(name, _)| name.ends_with("session"));
        found.expect("signed in").1.clone()
    }

    fn remember(&self, response: &reqwest::Response) {
        for value in response.headers().get_all("set-cookie") {
            let pair = value.to_str().unwrap().split(';').next().unwrap();
            let (name, content) = pair.split_once('=').unwrap();
            let mut cookies = self.cookies.lock().unwrap();
            if content.is_empty() {
                cookies.remove(name);
            } else {
                cookies.insert(name.into(), content.into());
            }
        }
    }

    async fn raw(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> reqwest::Response {
        let url = if path.starts_with("http") {
            path.to_owned()
        } else {
            format!("{}{path}", self.base)
        };
        let mut request = self
            .client
            .request(method, url)
            .header("Origin", &self.origin)
            .header("Cookie", self.cookie_header());
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        self.remember(&response);
        response
    }

    async fn json(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
        let response = self.raw(method, path, body).await;
        let status = response.status().as_u16();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> (u16, Value) {
        self.json(reqwest::Method::GET, path, None).await
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.json(reqwest::Method::POST, path, Some(body)).await
    }
    async fn put(&self, path: &str, body: Value) -> (u16, Value) {
        self.json(reqwest::Method::PUT, path, Some(body)).await
    }

    /// Follows the provider redirect by hand, as a browser would, with a chosen fake user.
    async fn oauth(&self, start_path: &str, provider: &str, code: &str) -> String {
        let start = self.raw(reqwest::Method::GET, start_path, None).await;
        assert_eq!(start.status(), 303, "{start_path}");
        let location = start.headers()["location"].to_str().unwrap().to_owned();
        let url = url::Url::parse(&location).unwrap();
        let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(query["code_challenge_method"], "S256");
        let callback = format!(
            "/auth/callback/{provider}?code={code}&state={}",
            query["state"]
        );
        let done = self.raw(reqwest::Method::GET, &callback, None).await;
        assert_eq!(done.status(), 303);
        done.headers()["location"].to_str().unwrap().to_owned()
    }

    async fn socket(&self) -> Socket {
        let url = format!("{}/api/v1/ws", self.base.replacen("http", "ws", 1));
        let mut request = url.into_client_request().unwrap();
        request
            .headers_mut()
            .insert("Origin", self.base.parse().unwrap());
        request
            .headers_mut()
            .insert("Cookie", self.cookie_header().parse().unwrap());
        let mut socket = tokio_tungstenite::connect_async(request).await.unwrap().0;
        // The server sends its first frame after it starts listening for events. Without this
        // wait a message sent right away could be published before this socket hears anything.
        expect(&mut socket, |frame| frame["t"] == "status").await;
        socket
    }
}

/// What a browser offers when it opens the stream: one picture to receive.
const WATCH_OFFER: &str = "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\na=group:BUNDLE 0\r\n\
    m=video 9 UDP/TLS/RTP/SAVPF 96\r\nc=IN IP4 0.0.0.0\r\na=mid:0\r\na=ice-ufrag:abcd\r\n\
    a=ice-pwd:abcdefghijklmnopqrstuvwx\r\na=fingerprint:sha-256 \
    00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF\r\n\
    a=setup:actpass\r\na=recvonly\r\na=rtcp-mux\r\na=rtcp-rsize\r\na=rtpmap:96 H264/90000\r\n\
    a=fmtp:96 level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f\r\n";

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn say(socket: &mut Socket, text: &str, reply_to: Option<&str>) {
    let frame = json!({"t": "send", "text": text, "reply_to": reply_to}).to_string();
    socket.send(Message::Text(frame.into())).await.unwrap();
}

/// Reads frames until one satisfies the predicate.
async fn expect(socket: &mut Socket, wanted: impl Fn(&Value) -> bool) -> Value {
    timeout(WAIT, async {
        loop {
            let Message::Text(text) = socket.next().await.unwrap().unwrap() else {
                continue;
            };
            let value: Value = serde_json::from_str(text.as_str()).unwrap();
            if wanted(&value) {
                return value;
            }
        }
    })
    .await
    .expect("expected chat frame did not arrive")
}

async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    timeout(WAIT, async {
        while !check() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

async fn owner(h: &Harness) -> Browser {
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let browser = Browser::new(&h.base);
    // Copied from a terminal the way people do it: zsh showed a `%` after the code.
    let pasted = format!(" {}%", code.trim());
    let body = json!({"code": pasted, "display_name": "Стример", "password": "дуже довгий пароль"});
    assert_eq!(browser.post("/api/v1/setup", body).await.0, 200);
    browser
}

async fn configure_provider(owner: &Browser, id: &str) {
    let (status, body) = owner
        .put(
            &format!("/api/v1/admin/providers/{id}"),
            json!({"client_id": "app", "client_secret": "secret"}),
        )
        .await;
    assert_eq!(status, 200, "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn first_run_is_protected_and_happens_once() {
    let h = harness().await;
    let stranger = Browser::new(&h.base);
    let (status, _) = stranger.post("/api/v1/setup", json!({"code": "wrong", "display_name": "Зловмисник", "password": "дуже довгий пароль"})).await;
    assert_eq!(status, 400);
    let written = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    assert!(
        written.ends_with('\n'),
        "without a final line break zsh shows a % after the code"
    );
    let code = written.trim();
    let mut one_digit_off = code.to_owned();
    let last = if code.ends_with('0') { "1" } else { "0" };
    one_digit_off.replace_range(code.len() - 1.., last);
    let (status, _) = stranger
        .post(
            "/api/v1/setup",
            json!({"code": format!("{one_digit_off}%"), "display_name": "Зловмисник", "password": "дуже довгий пароль"}),
        )
        .await;
    assert_eq!(
        status, 400,
        "dropping extra signs does not loosen the check"
    );
    // `syrnykcast setup-link` hands out the code inside the address (requirement В-619).
    let link = owner_link(&h.app.config, None).unwrap();
    let door = h
        .app
        .config
        .local_url()
        .unwrap_or_else(|| h.app.config.origin());
    assert_eq!(link, OwnerLink::Setup(format!("{door}/setup#code={code}")));
    let owner = owner(&h).await;
    assert!(!h.data_dir.join("setup-code").exists());
    assert_eq!(
        owner_link(&h.app.config, None).unwrap(),
        OwnerLink::Settings(format!("{door}/admin")),
        "once the owner exists, the same command leads to the settings"
    );
    assert_eq!(
        owner.get("/api/v1/me").await.1["viewer"]["display_name"],
        "Стример"
    );
    let (status, _) = stranger
        .post(
            "/api/v1/setup",
            json!({"code": "x", "display_name": "Другий", "password": "дуже довгий пароль"}),
        )
        .await;
    assert_eq!(status, 404);
    assert_eq!(stranger.get("/api/v1/admin/overview").await.0, 401);
    let bad = Browser::new(&h.base);
    assert_eq!(
        bad.post("/api/v1/login", json!({"password": "неправильний пароль"}))
            .await
            .0,
        400
    );
    let good = Browser::new(&h.base);
    assert_eq!(
        good.post("/api/v1/login", json!({"password": "дуже довгий пароль"}))
            .await
            .0,
        200
    );
    assert_eq!(good.get("/api/v1/admin/overview").await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_key_review_lists_when_secrets_last_changed() {
    let h = harness().await;
    let owner = owner(&h).await;
    let kinds = |state: &serde_json::Value| -> Vec<String> {
        state["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| key["kind"].as_str().unwrap().to_owned())
            .collect()
    };
    let (status, state) = owner.get("/api/v1/admin/security/keys").await;
    assert_eq!(status, 200, "{state}");
    assert_eq!(kinds(&state), ["password", "stream_key"]);
    assert_eq!(state["keys"][1]["changed"], false);
    assert_eq!(state["keys"][1]["due"], false);
    assert_eq!(owner.get("/api/v1/admin/security").await.1["keys_due"], 0);

    assert_eq!(
        owner.post("/api/v1/admin/stream-key", json!({})).await.0,
        200
    );
    let key = json!({"destination": "youtube", "key": "abcd-efgh-ijkl-mnop-WXYZ"});
    assert_eq!(owner.put("/api/v1/admin/restream/key", key).await.0, 200);
    let state = owner.get("/api/v1/admin/security/keys").await.1;
    assert_eq!(
        kinds(&state),
        ["password", "stream_key", "restream_youtube"]
    );
    assert_eq!(state["keys"][1]["changed"], true);
    assert!(!state.to_string().contains("abcd-efgh"), "{state}");

    let removed = json!({"destination": "youtube", "key": ""});
    assert_eq!(
        owner.put("/api/v1/admin/restream/key", removed).await.0,
        200
    );
    let state = owner.get("/api/v1/admin/security/keys").await.1;
    assert_eq!(
        kinds(&state),
        ["password", "stream_key"],
        "a removed key needs no reminder"
    );
    let (status, _) = Browser::new(&h.base)
        .get("/api/v1/admin/security/keys")
        .await;
    assert_eq!(status, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_sees_sign_ins_and_ends_another_session() {
    let h = harness().await;
    let owner = owner(&h).await;
    let other = Browser::new(&h.base);
    assert_eq!(
        other
            .post("/api/v1/login", json!({"password": "дуже довгий пароль"}))
            .await
            .0,
        200
    );
    let (status, state) = owner.get("/api/v1/admin/security/sessions").await;
    assert_eq!(status, 200, "{state}");
    let sessions = state["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2, "{state}");
    assert_eq!(sessions.iter().filter(|s| s["current"] == true).count(), 1);
    let logins = state["logins"].as_array().unwrap();
    assert_eq!(logins.len(), 1, "the setup is not a sign-in: {state}");
    assert!(["local", "internet"].contains(&logins[0]["place"].as_str().unwrap()));
    // The ids open nothing: they are not the cookie and not its stored hash.
    let mine = sessions.iter().find(|s| s["current"] == true).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let theirs = sessions.iter().find(|s| s["current"] == false).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(mine.len(), 16);
    async fn delete(browser: &Browser, id: String) -> u16 {
        let path = format!("/api/v1/admin/security/sessions/{id}");
        browser
            .raw(reqwest::Method::DELETE, &path, None)
            .await
            .status()
            .as_u16()
    }
    assert_eq!(
        delete(&owner, mine.clone()).await,
        400,
        "the current one ends with «Вийти»"
    );
    assert_eq!(delete(&owner, "0000000000000000".into()).await, 404);
    assert_eq!(delete(&Browser::new(&h.base), theirs.clone()).await, 401);
    assert_eq!(delete(&owner, theirs).await, 200);
    assert_eq!(other.get("/api/v1/admin/overview").await.0, 401);
    assert_eq!(owner.get("/api/v1/admin/overview").await.0, 200);
    let state = owner.get("/api/v1/admin/security/sessions").await.1;
    assert_eq!(state["sessions"].as_array().unwrap().len(), 1);
}

/// Waits until the server closes the connection and tells its code.
async fn closed(socket: &mut Socket) -> u16 {
    timeout(WAIT, async {
        loop {
            if let Message::Close(Some(frame)) = socket.next().await.unwrap().unwrap() {
                return frame.code.into();
            }
        }
    })
    .await
    .expect("the server did not close the connection")
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ended_session_loses_the_chat_at_once() {
    let h = harness().await;
    let owner = owner(&h).await;
    let stolen = Browser::new(&h.base);
    let sign_in = json!({"password": "дуже довгий пароль"});
    assert_eq!(stolen.post("/api/v1/login", sign_in).await.0, 200);
    let mut mine = owner.socket().await;
    let mut theirs = stolen.socket().await;
    say(&mut theirs, "ще тут", None).await;
    expect(&mut mine, |frame| frame["message"]["text"] == "ще тут").await;

    let state = owner.get("/api/v1/admin/security/sessions").await.1;
    let other = state["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|session| session["current"] == false)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/v1/admin/security/sessions/{other}");
    let ended = owner.raw(reqwest::Method::DELETE, &path, None).await;
    assert_eq!(ended.status(), 200);
    assert_eq!(closed(&mut theirs).await, 4001);
    // The one who ended it goes on as before.
    say(&mut mine, "мій чат лишився", None).await;
    expect(&mut mine, |frame| {
        frame["message"]["text"] == "мій чат лишився"
    })
    .await;

    // A session that is gone without a word, as after a command on the server, writes nothing.
    let quiet = Browser::new(&h.base);
    let sign_in = json!({"password": "дуже довгий пароль"});
    assert_eq!(quiet.post("/api/v1/login", sign_in).await.0, 200);
    let mut silent = quiet.socket().await;
    let hash = sha256_hex(quiet.session_token().as_bytes());
    h.app
        .db
        .run(move |db| db.execute("DELETE FROM sessions WHERE token_hash = ?1", [hash]))
        .await
        .unwrap();
    say(&mut silent, "від чужого імені", None).await;
    let refused = expect(&mut silent, |frame| frame["t"] == "error").await;
    assert_eq!(refused["message"], "Сеанс більше не дійсний.");
    let history = owner.get("/api/v1/chat/history").await.1.to_string();
    assert!(!history.contains("від чужого імені"), "{history}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_signs_out_everywhere_else() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (home, phone, stranger) = (
        Browser::new(&h.base),
        Browser::new(&h.base),
        Browser::new(&h.base),
    );
    for (browser, login) in [(&home, "olena"), (&phone, "olena"), (&stranger, "taras")] {
        browser.oauth("/auth/start/github", "github", login).await;
    }
    let guest = Browser::new(&h.base);
    assert_eq!(guest.get("/api/v1/me/sessions").await.0, 401);
    let end = |browser: Browser, path: String| async move {
        let answer = browser.raw(reqwest::Method::DELETE, &path, None).await;
        (
            answer.status().as_u16(),
            answer.json::<Value>().await.unwrap(),
        )
    };
    assert_eq!(end(guest, "/api/v1/me/sessions".into()).await.0, 401);

    let (status, state) = home.get("/api/v1/me/sessions").await;
    assert_eq!(status, 200, "{state}");
    let sessions = state["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2, "only their own: {state}");
    assert_eq!(sessions.iter().filter(|s| s["current"] == true).count(), 1);
    // Nothing in the list opens a session.
    let token = phone.session_token();
    assert!(!state.to_string().contains(&token));
    assert!(!state.to_string().contains(&sha256_hex(token.as_bytes())));

    let mut lost = phone.socket().await;
    let person = home.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, ended) = end(home.clone(), "/api/v1/me/sessions".into()).await;
    assert_eq!((status, &ended["ended"]), (200, &json!(1)), "{ended}");
    assert_eq!(closed(&mut lost).await, 4001);
    assert!(phone.get("/api/v1/me").await.1["viewer"].is_null());
    assert_eq!(home.get("/api/v1/me/sessions").await.0, 200);
    assert_eq!(stranger.get("/api/v1/me/sessions").await.0, 200);

    // The owner ends every sign-in of a stolen account; nobody else may.
    let path = format!("/api/v1/admin/people/{person}/sessions");
    assert_eq!(end(stranger.clone(), path.clone()).await.0, 403);
    assert_eq!(home.get("/api/v1/me/sessions").await.0, 200);
    let mut open = home.socket().await;
    assert_eq!(
        end(owner.clone(), path.clone()).await,
        (200, json!({"ended": 1}))
    );
    assert_eq!(closed(&mut open).await, 4001);
    assert!(home.get("/api/v1/me").await.1["viewer"].is_null());
    assert_eq!(stranger.get("/api/v1/me/sessions").await.0, 200);
    assert_eq!(end(owner.clone(), path).await.1["ended"], 0);
    let nobody = "/api/v1/admin/people/nobody/sessions".to_owned();
    assert_eq!(end(owner.clone(), nobody).await.0, 404);
    let own = owner.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/v1/admin/people/{own}/sessions");
    assert_eq!(end(owner.clone(), path).await.0, 400);
    assert_eq!(owner.get("/api/v1/admin/overview").await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_taken_role_takes_the_news_of_the_staff() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let helper = Browser::new(&h.base);
    helper.oauth("/auth/start/github", "github", "olena").await;
    let id = helper.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/v1/admin/people/{id}");
    let roles = |roles: Value| json!({"roles": roles, "filter_exempt": false});
    // The role given while the page is open works there at once, and so does its loss.
    let mut socket = helper.socket().await;
    let wait = Duration::from_millis(300);
    assert_eq!(owner.put(&path, roles(json!(["moderator"]))).await.0, 200);
    tokio::time::sleep(wait).await;
    h.app.publish(ServerEvent::FilterQueue { open: 7 });
    expect(&mut socket, |frame| frame["t"] == "filter_queue").await;
    assert_eq!(owner.put(&path, roles(json!([]))).await.0, 200);
    tokio::time::sleep(wait).await;
    h.app.publish(ServerEvent::FilterQueue { open: 7 });
    let mut mine = owner.socket().await;
    say(&mut mine, "після", None).await;
    let heard = expect(&mut socket, |frame| {
        frame["t"] == "filter_queue" || frame["message"]["text"] == "після"
    })
    .await;
    assert_eq!(heard["t"], "message", "{heard}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_program_is_disconnected() {
    let h = harness().await;
    let owner = owner(&h).await;
    let mut programs = Vec::new();
    for name in ["RustTheater", "Інша"] {
        let token = owner
            .post("/api/v1/admin/app-tokens", json!({ "name": name }))
            .await
            .1;
        let id = token["token"]["id"].as_str().unwrap().to_owned();
        let mut socket = app_socket(&h.base, token["secret"].as_str().unwrap()).await;
        expect(&mut socket, |frame| frame["t"] == "hello").await;
        programs.push((id, socket));
    }
    let (_, mut kept) = programs.pop().unwrap();
    let (id, mut taken) = programs.pop().unwrap();
    let path = format!("/api/v1/admin/app-tokens/{id}");
    let revoked = owner.raw(reqwest::Method::DELETE, &path, None).await;
    assert_eq!(revoked.status(), 200);
    timeout(WAIT, async {
        while let Some(Ok(message)) = taken.next().await {
            if matches!(message, Message::Close(_)) {
                break;
            }
        }
    })
    .await
    .expect("the revoked program is still connected");
    h.app.publish(ServerEvent::RewardsChanged);
    expect(&mut kept, |frame| frame["t"] == "rewards_changed").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn moderators_search_the_kept_chat() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = "/api/v1/mod/messages";
    assert_eq!(viewer.get(&format!("{path}?q=а")).await.0, 403);
    assert_eq!(
        Browser::new(&h.base).get(&format!("{path}?q=а")).await.0,
        401
    );
    assert_eq!(owner.get(path).await.0, 400, "nothing was asked");
    assert_eq!(owner.get(&format!("{path}?q=%20")).await.0, 400);

    // A long chat: many lines in the same milliseconds, a few that matter, one deleted, one hidden.
    let account = person.clone();
    h.app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            for row in 0..45_000_i64 {
                let text = if row % 1_000 == 7 { "Знову КРИПТА тут" } else { "звичайна розмова" };
                transaction.execute(
                    "INSERT INTO messages (id, platform, author_id, author_name, person_id, text, hidden, deleted_at, sent_at)
                     VALUES (?1, 'syrnykcast', ?2, 'Олена', ?2, ?3, ?4, ?5, ?6)",
                    (
                        format!("s{row}"),
                        &account,
                        text,
                        row == 44_007,
                        (row == 43_007).then_some(1_i64),
                        1_000 + row / 3,
                    ),
                )?;
            }
            transaction.execute(
                "INSERT INTO messages (id, platform, author_id, author_name, text, sent_at)
                 VALUES ('t1', 'twitch', '77', 'Тарас', 'крипта це погано', 900)",
                [],
            )?;
            transaction.commit()
        })
        .await
        .unwrap();
    let ids = |page: &Value| {
        let found = page["messages"].as_array().unwrap();
        found
            .iter()
            .map(|message| message["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    // «крипта», percent-encoded; the newest first, and every answer goes on where the last stopped.
    let word = "%D0%BA%D1%80%D0%B8%D0%BF%D1%82%D0%B0";
    let (mut found, mut before, mut pages) = (Vec::new(), String::new(), 0);
    loop {
        let (status, page) = owner.get(&format!("{path}?q={word}{before}")).await;
        assert_eq!(status, 200, "{page}");
        assert!(page["messages"].as_array().unwrap().len() <= 30);
        found.extend(ids(&page));
        pages += 1;
        match page["next"].as_str() {
            Some(next) => before = format!("&before={next}"),
            None => break,
        }
    }
    let mut wanted: Vec<String> = (0..45)
        .rev()
        .map(|thousand| format!("s{}", thousand * 1_000 + 7))
        .filter(|id| id != "s43007")
        .collect();
    wanted.push("t1".into());
    assert_eq!(found, wanted);
    assert_eq!(pages, 2);

    // One account only, all it wrote; and a name together with a word.
    let page = owner
        .get(&format!("{path}?platform=twitch&author=77"))
        .await
        .1;
    assert_eq!(ids(&page), ["t1"]);
    assert_eq!(page["messages"][0]["author"], "Тарас");
    let page = owner
        .get(&format!("{path}?platform=syrnykcast&author={person}"))
        .await
        .1;
    assert_eq!(ids(&page)[..2], ["s44999", "s44998"]);
    assert!(page["next"].is_string());
    let taras = "%D1%82%D0%B0%D1%80%D0%B0%D1%81";
    let page = owner.get(&format!("{path}?q={taras}%20{word}")).await.1;
    assert!(
        page["messages"].as_array().unwrap().is_empty(),
        "40 000 looked at: {page}"
    );
    let next = page["next"].as_str().unwrap().to_owned();
    let page = owner
        .get(&format!("{path}?q={taras}%20{word}&before={next}"))
        .await
        .1;
    assert_eq!(ids(&page), ["t1"]);
    assert!(page["next"].is_null());
    let hidden = owner.get(&format!("{path}?q={word}")).await.1;
    assert_eq!(hidden["messages"][0]["hidden"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_names_people_and_shows_a_moderator_the_chat_alone() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (helper, guest) = (Browser::new(&h.base), Browser::new(&h.base));
    let mut ids = Vec::new();
    for (browser, login) in [(&helper, "taras"), (&guest, "olena")] {
        browser.oauth("/auth/start/github", "github", login).await;
        let me = browser.get("/api/v1/me").await.1;
        ids.push(me["viewer"]["id"].as_str().unwrap().to_owned());
    }
    let role = json!({"roles": ["moderator"], "filter_exempt": false});
    let path = format!("/api/v1/admin/people/{}", ids[0]);
    assert_eq!(owner.put(&path, role).await.0, 200);
    let ban = json!({"target": {"type": "person", "id": ids[1]}, "kind": "ban",
        "reason": "реклама", "platforms": ["syrnykcast"]});
    let (status, answer) = helper.post("/api/v1/mod/sanctions", ban).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        owner.post("/api/v1/admin/stream-key", json!({})).await.0,
        200
    );

    let log = "/api/v1/mod/audit";
    assert_eq!(guest.get(log).await.0, 403);
    let line = |entries: &Value, action: &str| {
        let mut entries = entries.as_array().unwrap().iter();
        entries.find(|entry| entry["action"] == action).cloned()
    };
    let all = owner.get(log).await.1;
    let banned = line(&all, "ban").unwrap();
    assert_eq!(banned["actor"], "Тарас", "{banned}");
    assert_eq!(
        (&banned["about"], &banned["note"]),
        (&json!("Олена"), &json!("реклама"))
    );
    assert_eq!(line(&all, "person_updated").unwrap()["about"], "Тарас");
    assert_eq!(
        line(&all, "stream_key_rotated").unwrap()["group"],
        "security"
    );
    let role = json!({"id": "helpers", "title": "Помічники", "permissions": ["ban"]});
    let (status, answer) = owner.post("/api/v1/admin/roles", role).await;
    assert_eq!(status, 200, "{answer}");
    let newest = owner.get(&format!("{log}?limit=1")).await.1;
    assert_eq!(newest[0]["about"], "Помічники", "{newest}");
    let all = owner.get(log).await.1;
    // The moderator asks for the keys and still gets the chat alone.
    for path in [log.to_owned(), format!("{log}?group=security")] {
        let seen = helper.get(&path).await.1;
        assert!(line(&seen, "ban").is_some(), "{seen}");
        let entries = seen.as_array().unwrap();
        assert!(
            entries.iter().all(|entry| entry["group"] == "moderation"),
            "{seen}"
        );
    }
    // By parts: each answer goes on where the last one stopped.
    let whole = all.as_array().unwrap().len();
    let (mut before, mut seen) = (String::new(), Vec::new());
    loop {
        let part = owner.get(&format!("{log}?limit=2{before}")).await.1;
        let part = part.as_array().unwrap().clone();
        let Some(last) = part.last() else { break };
        assert!(part.len() <= 2);
        before = format!("&before={}", last["id"]);
        seen.extend(part);
    }
    assert_eq!(seen.len(), whole);
    let keys = owner.get(&format!("{log}?group=security")).await.1;
    assert!(line(&keys, "ban").is_none() && line(&keys, "stream_key_rotated").is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_from_other_sites_and_tampered_logins_are_refused() {
    let h = harness().await;
    let owner = owner(&h).await;
    let response = owner
        .client
        .put(format!("{}/api/v1/admin/stream", h.base))
        .header("Origin", "https://evil.example")
        .header("Cookie", owner.cookie_header())
        .json(&json!({"title": "x", "game": "", "game_url": ""}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    assert!(
        response.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("script-src 'self'")
    );

    configure_provider(&owner, "github").await;
    let attacker = Browser::new(&h.base);
    let started = attacker
        .raw(reqwest::Method::GET, "/auth/start/github", None)
        .await;
    let location = started.headers()["location"].to_str().unwrap().to_owned();
    let state: String = url::Url::parse(&location)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .unwrap()
        .1
        .into_owned();
    // A victim's browser without the flow cookie must not complete the attacker's sign-in.
    let victim = Browser::new(&h.base);
    let done = victim
        .raw(
            reqwest::Method::GET,
            &format!("/auth/callback/github?code=olena&state={state}"),
            None,
        )
        .await;
    assert!(
        done.headers()["location"]
            .to_str()
            .unwrap()
            .contains("login_error=expired")
    );
    assert_eq!(victim.get("/api/v1/me").await.1["viewer"], Value::Null);

    let country = owner
        .client
        .get(format!("{}/", h.base))
        .header("x-country", "RU")
        .send()
        .await
        .unwrap();
    assert_eq!(country.status(), 451);
    let allowed = owner
        .client
        .get(format!("{}/", h.base))
        .header("x-country", "UA")
        .send()
        .await
        .unwrap();
    assert_eq!(allowed.status(), 200);
}

/// Sends `method path` with an optional `Accept-Language`; a POST carries a minimal WHEP offer.
async fn request_in(
    base: &str,
    method: reqwest::Method,
    path: &str,
    language: Option<&str>,
) -> reqwest::Response {
    let post = method == reqwest::Method::POST;
    let mut request = reqwest::Client::new().request(method, format!("{base}{path}"));
    if let Some(language) = language {
        request = request.header("accept-language", language);
    }
    if post {
        request = request
            .header("content-type", "application/sdp")
            .body("v=0\r\n");
    }
    request.send().await.unwrap()
}

/// В-648…В-650: a muscovite interface in any form is refused on pages, the stream and the API,
/// without JavaScript; Belarusian, Ukrainian and other browsers pass.
#[tokio::test(flavor = "multi_thread")]
async fn a_russian_interface_is_refused_on_pages_streams_and_the_api() {
    let h = harness().await;
    let paths = [
        (reqwest::Method::GET, "/"),
        (reqwest::Method::GET, "/chat"),
        (reqwest::Method::GET, "/region"),
        (reqwest::Method::GET, "/api/v1/me"),
        (reqwest::Method::POST, "/whep"),
    ];
    for language in [
        "ru-RU",
        "ru",
        "ru-BY",
        "uk-UA,uk;q=0.9,ru;q=0.8",
        "be-BY,ru-RU;q=0.5",
    ] {
        for (method, path) in &paths {
            let response = request_in(&h.base, method.clone(), path, Some(language)).await;
            assert_eq!(response.status(), 403, "{language} {method} {path}");
            assert_eq!(response.headers()["cache-control"], "no-store");
            assert_eq!(response.headers()["vary"], "Accept-Language");
            let body = response.text().await.unwrap();
            assert!(body.contains("Not available in a muscovite interface"));
            assert!(body.contains("Недоступно з московським інтерфейсом"));
            assert!(!body.contains("1991"), "the old question is gone");
        }
        // The refusal page keeps its stylesheet and picture.
        let style = request_in(
            &h.base,
            reqwest::Method::GET,
            "/assets/blocked.css",
            Some(language),
        )
        .await;
        assert_eq!(style.status(), 200, "{language}");
    }
    for language in [
        Some("be-BY"),
        Some("be"),
        Some("be-tarask"),
        Some("be-Latn"),
        Some("uk-UA,uk;q=0.9,en-US;q=0.8"),
        Some("en-US"),
        Some("pl"),
        Some("uk, ru;q=0"),
        Some(""),
        None,
    ] {
        for (method, path) in &paths {
            let response = request_in(&h.base, method.clone(), path, language).await;
            assert_ne!(response.status(), 403, "{language:?} {method} {path}");
            if *method == reqwest::Method::GET {
                assert_eq!(response.status(), 200, "{language:?} {method} {path}");
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_identity_cannot_be_impersonated_by_a_similar_name() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    assert_eq!(
        olena.oauth("/auth/start/github", "github", "olena").await,
        "/"
    );
    assert_eq!(
        olena.get("/api/v1/me").await.1["viewer"]["display_name"],
        "Олена"
    );
    assert!(
        h.mock
            .lock()
            .unwrap()
            .token_verifier
            .as_ref()
            .is_some_and(|verifier| verifier.len() >= 43)
    );

    // A different account with a look-alike name gets a visibly different one.
    let copycat = Browser::new(&h.base);
    copycat
        .oauth("/auth/start/github", "github", "lookalike")
        .await;
    assert_eq!(
        copycat.get("/api/v1/me").await.1["viewer"]["display_name"],
        "Oлeнa2"
    );
    let (status, _) = copycat
        .post("/api/v1/me/name", json!({"name": "ОЛЕНА"}))
        .await;
    assert_eq!(status, 400);

    // Signing in again returns the same person.
    let again = Browser::new(&h.base);
    again.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(
        again.get("/api/v1/me").await.1["viewer"]["id"],
        olena.get("/api/v1/me").await.1["viewer"]["id"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_filter_moderation_and_lifting_work_end_to_end() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut rules: Value = owner.get("/api/v1/admin/rules").await.1;
    rules.as_array_mut().unwrap().push(json!({
        "id": "site-spam", "patterns": ["реклама"], "exceptions": [],
        "twitch": {"kind": "allow"}, "youtube": {"kind": "allow"}, "syrnykcast": {"kind": "timeout", "seconds": 600},
    }));
    assert_eq!(owner.put("/api/v1/admin/rules", rules).await.0, 200);

    let mut guest = Browser::new(&h.base).socket().await;
    say(&mut guest, "можна?", None).await;
    expect(&mut guest, |frame| frame["t"] == "error").await;

    let mut viewer_socket = viewer.socket().await;
    let mut staff = owner.socket().await;
    say(&mut viewer_socket, "привіт усім", None).await;
    let first = expect(&mut staff, |frame| frame["t"] == "message").await;
    assert_eq!(first["message"]["text"], "привіт усім");
    let first_id = first["message"]["id"].as_str().unwrap().to_owned();

    say(&mut staff, "вітаю", Some(&first_id)).await;
    let reply = expect(&mut viewer_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "вітаю"
    })
    .await;
    assert_eq!(reply["message"]["reply"]["author"], "Олена");

    // A viewer cannot moderate.
    let target = json!({"target": {"type": "person", "id": person}, "kind": "ban", "reason": "x"});
    assert_eq!(
        viewer.post("/api/v1/mod/sanctions", target.clone()).await.0,
        403
    );

    // The word rule times the author out and the message never appears.
    say(&mut viewer_socket, "купуйте реклама тут", None).await;
    expect(&mut viewer_socket, |frame| frame["t"] == "error").await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    say(&mut viewer_socket, "а тепер?", None).await;
    let blocked = expect(&mut viewer_socket, |frame| frame["t"] == "error").await;
    assert!(blocked["message"].as_str().unwrap().contains("заборонено"));

    let sanctions = owner.get("/api/v1/mod/sanctions").await.1;
    let id = sanctions[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(sanctions[0]["source"], "filter");
    assert_eq!(
        owner
            .post(&format!("/api/v1/mod/sanctions/{id}/lift"), json!({}))
            .await
            .0,
        200
    );
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut viewer_socket, "дякую за зняття", None).await;
    expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "дякую за зняття"
    })
    .await;

    assert_eq!(
        owner
            .raw(
                reqwest::Method::DELETE,
                &format!("/api/v1/mod/messages/{first_id}"),
                None
            )
            .await
            .status(),
        200
    );
    expect(&mut viewer_socket, |frame| {
        frame["t"] == "deleted" && frame["id"] == first_id.as_str()
    })
    .await;
    let history = viewer.get("/api/v1/chat/history").await.1;
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .all(|message| message["id"] != first_id.as_str())
    );

    // A manual ban removes the right to write and the owner cannot be banned.
    assert_eq!(owner.post("/api/v1/mod/sanctions", target).await.0, 200);
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut viewer_socket, "ще раз", None).await;
    let refused = expect(&mut viewer_socket, |frame| frame["t"] == "error").await;
    assert!(refused["message"].as_str().unwrap().contains("заблоковано"));
    let owner_id = owner.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let self_ban = json!({"target": {"type": "person", "id": owner_id}, "kind": "ban"});
    assert_eq!(owner.post("/api/v1/mod/sanctions", self_ban).await.0, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ban_can_delete_all_of_a_persons_messages() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let mut staff = owner.socket().await;
    let mut people = Vec::new();
    for login in ["olena", "taras"] {
        let viewer = Browser::new(&h.base);
        viewer.oauth("/auth/start/github", "github", login).await;
        let id = viewer.get("/api/v1/me").await.1["viewer"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut socket = viewer.socket().await;
        let text = format!("давнє від {login}");
        say(&mut socket, &text, None).await;
        expect(&mut staff, |frame| {
            frame["t"] == "message" && frame["message"]["text"] == text.as_str()
        })
        .await;
        people.push((id, text));
    }
    // Both messages are two hours old, outside the hour that every ban already clears.
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    db.execute("UPDATE messages SET sent_at = sent_at - 7200000", [])
        .unwrap();
    let ban = |id: &str, delete_all: bool| json!({"target": {"type": "person", "id": id}, "kind": "ban", "reason": "x", "delete_all": delete_all});
    let (kept, gone) = (&people[0], &people[1]);
    assert_eq!(
        owner
            .post("/api/v1/mod/sanctions", ban(&kept.0, false))
            .await
            .0,
        200
    );
    assert_eq!(
        owner
            .post("/api/v1/mod/sanctions", ban(&gone.0, true))
            .await
            .0,
        200
    );
    let cleared = expect(&mut staff, |frame| {
        frame["t"] == "user_cleared" && frame["person_id"] == gone.0.as_str()
    })
    .await;
    assert_eq!(cleared["person_id"], gone.0.as_str());
    let history = Browser::new(&h.base).get("/api/v1/chat/history").await.1;
    let texts: Vec<&str> = history
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message["text"].as_str())
        .collect();
    assert!(texts.contains(&kept.1.as_str()));
    assert!(!texts.contains(&gone.1.as_str()));
}

fn twitch_chat(id: &str, user: &str, name: &str, text: &str) -> String {
    json!({"id": id, "type": "channel.chat.message", "event": {
        "chatter_user_id": user, "chatter_user_name": name, "message_id": format!("tw-{id}"),
        "message": {"text": text}, "badges": [],
    }})
    .to_string()
}

/// 🇷🇺 never reaches anyone (В-665): written on the site or brought from Twitch, it is stored and
/// shown as the `moskovia` flag, and Twitch reads a fixed text for that flag (В-672); flags
/// around it stay as they are. See `muscovy_flag`.
#[tokio::test(flavor = "multi_thread")]
async fn the_flag_of_muscovy_is_never_stored_shown_or_relayed() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    owner
        .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
        .await;
    owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let mut viewer_socket = viewer.socket().await;
    let mut staff = owner.socket().await;
    let tricolor = |text: &str| text.replace("🇦🇷🇺🇸", "").contains('\u{1F1F7}');

    say(&mut viewer_socket, "Прапор 🇷🇺 і 🇦🇷🇺🇸", None).await;
    let shown = expect(&mut staff, |frame| frame["t"] == "message").await;
    assert_eq!(shown["message"]["text"], "Прапор :moskovia: і 🇦🇷🇺🇸");
    let mock = h.mock.clone();
    eventually("the relayed line", || {
        !mock.lock().unwrap().twitch_sent.is_empty()
    })
    .await;
    let line = mock.lock().unwrap().twitch_sent[0]["message"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        line.contains("(Прапор країни гній)") && !line.contains(":moskovia:") && !tricolor(&line),
        "{line}"
    );

    h.twitch_events
        .send(twitch_chat("e1", "555", "Гість", "з Twitch🇷🇺"))
        .unwrap();
    let incoming = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["platform"] == "twitch"
    })
    .await;
    assert_eq!(incoming["message"]["text"], "з Twitch :moskovia:");

    let history = owner.get("/api/v1/chat/history").await.1.to_string();
    assert!(
        history.contains(":moskovia:") && !tricolor(&history),
        "{history}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn chats_bridge_with_masking_and_twitch_bans_reach_the_site() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    configure_provider(&owner, "github").await;
    assert_eq!(
        owner
            .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
            .await,
        "/admin#accounts"
    );
    assert_eq!(
        owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await,
        "/admin#accounts"
    );
    let overview = owner.get("/api/v1/admin/overview").await.1;
    assert_eq!(overview["accounts"][0]["login"], "syrnyk_bot");
    assert!(!overview.to_string().contains("token-bot"));

    // A viewer who signed in through Twitch is one person on both platforms.
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let mut viewer_socket = viewer.socket().await;
    let mut staff = owner.socket().await;

    say(
        &mut viewer_socket,
        "тут кацап і https://spam.example/x",
        None,
    )
    .await;
    let mock = h.mock.clone();
    eventually("the relayed line", || {
        !mock.lock().unwrap().twitch_sent.is_empty()
    })
    .await;
    let line = mock.lock().unwrap().twitch_sent[0]["message"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(line, "[SC] viewer777: тут к***п і [посилання]");
    let source = expect(&mut staff, |frame| frame["t"] == "message").await;
    assert_eq!(
        source["message"]["text"], "тут кацап і https://spam.example/x",
        "the site keeps the allowed word"
    );

    // Twitch messages appear in the unified chat; the bot's own copy does not come back.
    h.twitch_events
        .send(twitch_chat(
            "e1",
            "200",
            "syrnyk_bot",
            "[SC] viewer777: луна",
        ))
        .unwrap();
    h.twitch_events
        .send(twitch_chat("e2", "555", "Гість", "привіт із Twitch"))
        .unwrap();
    let incoming = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["platform"] == "twitch"
    })
    .await;
    assert_eq!(incoming["message"]["text"], "привіт із Twitch");

    // A reply on the site is threaded under the Twitch message.
    say(
        &mut viewer_socket,
        "і тобі привіт",
        incoming["message"]["id"].as_str(),
    )
    .await;
    eventually("the threaded reply", || {
        mock.lock()
            .unwrap()
            .twitch_sent
            .iter()
            .any(|sent| sent["reply_parent_message_id"] == "tw-e2")
    })
    .await;

    // Banning the person on the site also bans the Twitch account.
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let (status, outcome) = owner
        .post(
            "/api/v1/mod/sanctions",
            json!({"target": {"type": "person", "id": person}, "kind": "ban", "reason": "спам"}),
        )
        .await;
    assert_eq!(status, 200, "{outcome}");
    assert!(
        outcome["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["platform"] == "twitch" && item["ok"] == true),
        "{outcome}"
    );
    assert_eq!(
        mock.lock().unwrap().twitch_bans[0]["data"]["user_id"],
        "777"
    );
    let youtube = outcome["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["platform"] == "youtube")
        .unwrap()
        .clone();
    assert_eq!(
        youtube["ok"], false,
        "an unlinked platform is reported honestly"
    );

    let id = outcome["id"].as_str().unwrap();
    assert_eq!(
        owner
            .post(&format!("/api/v1/mod/sanctions/{id}/lift"), json!({}))
            .await
            .0,
        200
    );
    assert_eq!(mock.lock().unwrap().twitch_unbans, ["777"]);

    // A ban made on Twitch stops that person on the site too.
    h.twitch_events.send(json!({"id": "e3", "type": "channel.ban", "event": {"user_id": "777", "user_name": "viewer777", "reason": "образи", "ends_at": null}}).to_string()).unwrap();
    let app = h.app.clone();
    let person_id = person.as_str().unwrap().to_owned();
    timeout(WAIT, async {
        while syrnykcast::moderation::block_reason(&app, &person_id)
            .await
            .unwrap()
            .is_none()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the Twitch ban did not reach the site");
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut viewer_socket, "я все одно напишу", None).await;
    expect(&mut viewer_socket, |frame| frame["t"] == "error").await;
}

/// Waits until linking with a code finishes and returns its final state.
async fn code_outcome(owner: &Browser, kind: &str) -> Value {
    timeout(Duration::from_secs(10), async {
        loop {
            let state = owner
                .get(&format!("/api/v1/admin/accounts/{kind}/device"))
                .await
                .1;
            if state["state"] != "waiting" {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .expect("linking with a code did not finish")
}

#[tokio::test(flavor = "multi_thread")]
async fn twitch_bot_and_channel_link_with_a_code_without_the_sites_own_keys() {
    let h = harness().await;
    let owner = owner(&h).await;
    let overview = owner.get("/api/v1/admin/overview").await.1;
    assert_eq!(overview["twitch_code"], true);

    // Only the owner can ask Twitch for a code.
    let stranger = Browser::new(&h.base);
    let (status, _) = stranger
        .post("/api/v1/admin/accounts/twitch_bot/device", json!({}))
        .await;
    assert_eq!(status, 401);
    let (status, _) = owner
        .post("/api/v1/admin/accounts/youtube_bot/device", json!({}))
        .await;
    assert_eq!(status, 404, "only Twitch accounts link with a code");

    let (status, started) = owner
        .post(
            "/api/v1/admin/accounts/twitch_broadcaster/device",
            json!({}),
        )
        .await;
    assert_eq!(status, 200, "{started}");
    assert_eq!(started["state"], "waiting");
    assert!(
        started["verification_uri"]
            .as_str()
            .unwrap()
            .contains("twitch.tv/activate")
    );
    let linked = code_outcome(&owner, "twitch_broadcaster").await;
    assert_eq!(linked, json!({"state": "linked", "login": "streamer"}));

    // The channel's own account never becomes the bot (requirement В-382).
    h.mock.lock().unwrap().device_people.push_back("streamer");
    owner
        .post("/api/v1/admin/accounts/twitch_bot/device", json!({}))
        .await;
    let refused = code_outcome(&owner, "twitch_bot").await;
    assert_eq!(refused["state"], "failed");
    assert!(
        refused["reason"]
            .as_str()
            .unwrap()
            .contains("окремим акаунтом")
    );

    owner
        .post("/api/v1/admin/accounts/twitch_bot/device", json!({}))
        .await;
    let linked = code_outcome(&owner, "twitch_bot").await;
    assert_eq!(linked, json!({"state": "linked", "login": "syrnyk_bot"}));
    let overview = owner.get("/api/v1/admin/overview").await.1;
    assert_eq!(overview["accounts"][0]["login"], "syrnyk_bot");
    assert_eq!(overview["accounts"][0]["with_code"], true);
    assert!(!overview.to_string().contains("token-bot"));

    // The bridge runs on the shared application: chat from the site reaches Twitch under its id.
    let mut staff = owner.socket().await;
    say(&mut staff, "привіт з сайту", None).await;
    let mock = h.mock.clone();
    eventually("the relayed line", || {
        !mock.lock().unwrap().twitch_sent.is_empty()
    })
    .await;
    assert_eq!(mock.lock().unwrap().twitch_client_ids[0], SHARED_CLIENT);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_donation_is_not_lost_when_the_wallet_fails_or_the_key_changes() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let code = olena.get("/api/v1/me/subscription").await.1["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let balance = || async { olena.get("/api/v1/me/subscription").await.1["balance"].clone() };
    let donate = |id: &str, amount: u32| {
        let made = donation(id, "Оля", &format!("тримай {code}"), amount, true);
        h.mock.lock().unwrap().donations.insert(0, made);
    };
    let key = || owner.put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}));
    h.mock
        .lock()
        .unwrap()
        .donations
        .push(donation("OLD", "Тарас", "давній донат", 50, true));
    assert_eq!(key().await.0, 200);

    // The database refuses the wallet for a while: the donation waits and is counted later, once.
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER broken BEFORE INSERT ON wallet_entries BEGIN SELECT RAISE(ABORT, 'x'); END",
    )
    .unwrap();
    donate("D1", 100);
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(balance().await, 0);
    db.execute_batch("DROP TRIGGER broken").unwrap();
    for _ in 0..100 {
        if balance().await == 100 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(balance().await, 100);
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(balance().await, 100, "counted once");

    // A donation made while the key was being changed still tops the wallet up.
    let (status, _) = owner
        .json(reqwest::Method::DELETE, "/api/v1/admin/donatello", None)
        .await;
    assert_eq!(status, 200);
    donate("D2", 70);
    assert_eq!(key().await.0, 200);
    assert_eq!(balance().await, 170);
}

#[tokio::test(flavor = "multi_thread")]
async fn donatello_donations_become_support_notices_once() {
    let h = harness().await;
    let owner = owner(&h).await;
    let (status, nothing) = owner.get("/api/v1/admin/donatello").await;
    assert_eq!((status, nothing), (200, Value::Null));

    // Only the owner can save a key, and a wrong one is refused with a clear reason.
    let stranger = Browser::new(&h.base);
    let (status, _) = stranger
        .put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}))
        .await;
    assert_eq!(status, 401);
    let (status, refused) = owner
        .put("/api/v1/admin/donatello", json!({"token": "wrong-key"}))
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("не прийняв ключ"), "{refused}");
    let (status, _) = owner
        .put("/api/v1/admin/donatello", json!({"token": "з пробілом"}))
        .await;
    assert_eq!(status, 400);

    // A donation made before the key was saved is not announced.
    h.mock
        .lock()
        .unwrap()
        .donations
        .push(donation("OLD", "Тарас", "давній донат", 50, true));
    let mut staff = owner.socket().await;
    let (status, connected) = owner
        .put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}))
        .await;
    assert_eq!(status, 200, "{connected}");
    assert_eq!(connected["connected"], true);
    assert_eq!(connected["nickname"], "Тестова сторінка");
    assert!(!connected.to_string().contains(DONATELLO_KEY));

    {
        let mut mock = h.mock.lock().unwrap();
        mock.donations
            .insert(0, donation("NEW1", "Оля", "На мікрофон!", 150, true));
        mock.donations
            .insert(0, donation("NEW2", "Справжнє ім'я", "особисте", 20, false));
    }
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["author"], "Оля");
    assert_eq!(shown["message"]["text"], "На мікрофон!");
    assert_eq!(shown["message"]["notice"]["amount"], "150\u{a0}₴");
    assert_eq!(shown["message"]["notice"]["detail"], "Donatello");
    let hidden = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(hidden["message"]["author"], "Анонім");
    assert_eq!(hidden["message"]["text"], "");

    // Donations without a number are not taken for one another.
    for message in ["перший без номера", "другий без номера"] {
        h.mock
            .lock()
            .unwrap()
            .donations
            .insert(0, donation("", "Марко", message, 10, true));
        let shown = expect(&mut staff, |frame| {
            frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
        })
        .await;
        assert_eq!(shown["message"]["text"], message);
    }

    // Later checks announce nothing twice, and the old donation never appears.
    tokio::time::sleep(Duration::from_millis(700)).await;
    let messages = owner.get("/api/v1/chat/history").await.1.to_string();
    assert_eq!(messages.matches("На мікрофон!").count(), 1, "{messages}");
    assert_eq!(messages.matches("без номера").count(), 2, "{messages}");
    assert!(!messages.contains("давній донат"));

    let (_, state) = owner.get("/api/v1/admin/donatello").await;
    assert_eq!(state["connected"], true);
    assert_eq!(state["page"], "test-channel", "the panel builds the link");

    // The QR codes for the stream screen (В-580): the Donatello page once it is connected.
    let codes = stranger.get("/api/v1/qr").await.1;
    assert_eq!(
        codes["donatello"]["url"],
        "https://donatello.to/test-channel"
    );
    assert_eq!(codes["donatello"]["label"], "donatello.to/test-channel");
    let size = codes["donatello"]["size"].as_u64().unwrap();
    assert_eq!(
        codes["donatello"]["bits"].as_str().unwrap().len() as u64,
        size * size
    );
    assert!(codes["site"]["url"].as_str().unwrap().starts_with("http"));

    // The board under the stream stays off until the streamer turns it on.
    assert_eq!(
        stranger.get("/api/v1/donatello/board").await.1["enabled"],
        false
    );
    let settings = owner.get("/api/v1/admin/donatello/board").await.1;
    assert_eq!(settings["shown"], false);
    assert_eq!(settings["donors"][0]["name"], "Колишній");
    // Donatello lists only the most generous, so the rest are named from the latest donations.
    assert_eq!(settings["donors"].as_array().unwrap().len(), 3);
    assert!(!settings.to_string().contains("Справжнє"), "{settings}");
    let turn_on = json!({"shown": true, "hidden": ["  КОЛИШНІЙ "]});
    assert_eq!(
        stranger
            .put("/api/v1/admin/donatello/board", turn_on.clone())
            .await
            .0,
        401
    );
    let (status, saved) = owner.put("/api/v1/admin/donatello/board", turn_on).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["hidden"], json!(["КОЛИШНІЙ"]));
    // Everybody can read it, and the hidden donor is in neither list.
    let board = stranger.get("/api/v1/donatello/board").await.1;
    assert_eq!(board["enabled"], true);
    assert_eq!(board["page_url"], "https://donatello.to/test-channel");
    assert_eq!(board["total"], "300\u{a0}₴");
    assert_eq!(
        board["top"][0],
        json!({"name": "Оля", "amount": "1\u{a0}500\u{a0}₴"})
    );
    assert_eq!(board["top"][1]["amount"], "50\u{a0}₴");
    assert!(!board.to_string().contains("Колишній"), "{board}");
    assert!(
        !board.to_string().contains("Справжнє"),
        "an unpublished donation stays private: {board}"
    );

    let (status, _) = owner
        .json(reqwest::Method::DELETE, "/api/v1/admin/donatello", None)
        .await;
    assert_eq!(status, 200);
    assert_eq!(owner.get("/api/v1/admin/donatello").await.1, Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn youtube_requests_take_minutes_play_in_order_and_give_back_what_did_not_play() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let link = "https://youtu.be/dQw4w9WgXcQ?t=30";

    // A new site keeps requests closed until the streamer opens them.
    assert_eq!(viewer.get("/api/v1/requests").await.1["enabled"], false);
    let (status, _) = viewer
        .post(
            "/api/v1/me/requests",
            json!({"url": link, "start_s": 30, "end_s": 210}),
        )
        .await;
    assert_eq!(status, 400);
    let (status, saved) = owner
        .put(
            "/api/v1/admin/requests",
            json!({"enabled": true, "only_live": false, "max_queue": 20, "max_per_person": 3,
                   "block_minutes": 10, "block_price": 20, "announce": true}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(
        viewer.put("/api/v1/admin/requests", saved).await.0,
        403,
        "only the owner changes the settings"
    );

    // YouTube is asked about the video; a link elsewhere or a video that may not be embedded is refused.
    let (status, preview) = viewer
        .post("/api/v1/requests/preview", json!({"url": link}))
        .await;
    assert_eq!(status, 200, "{preview}");
    assert_eq!(preview["title"], "Пісня для етеру");
    assert_eq!(preview["start_hint"], 30);
    // A number too large for a moment is no moment.
    let huge = "https://youtu.be/dQw4w9WgXcQ?t=9999999999999999h";
    let (status, preview) = viewer
        .post("/api/v1/requests/preview", json!({"url": huge}))
        .await;
    assert_eq!(status, 200, "{preview}");
    assert_eq!(preview["start_hint"], Value::Null);
    for bad in [
        "https://evil.example/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/aaaaaaaaaaa",
    ] {
        let (status, _) = viewer
            .post("/api/v1/requests/preview", json!({"url": bad}))
            .await;
        assert_eq!(status, 400, "{bad}");
    }

    // Without minutes nothing is ordered; ten minutes are bought with the channel's currency.
    let (status, refused) = viewer
        .post(
            "/api/v1/me/requests",
            json!({"url": link, "start_s": 30, "end_s": 210}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(
        refused.to_string().contains("Не вистачає хвилин"),
        "{refused}"
    );
    let (status, _) = viewer
        .post("/api/v1/me/requests/time", json!({"blocks": 1}))
        .await;
    assert_eq!(status, 400, "an empty wallet buys nothing");
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 50, "note": "перевірка"}),
        )
        .await;
    let (status, bought) = viewer
        .post("/api/v1/me/requests/time", json!({"blocks": 1}))
        .await;
    assert_eq!(status, 200, "{bought}");
    assert_eq!(bought["time"]["bought_s"], 600);

    // A three-minute fragment from 0:30 to 3:30.
    let (status, ordered) = viewer
        .post(
            "/api/v1/me/requests",
            json!({"url": link, "start_s": 30, "end_s": 210}),
        )
        .await;
    assert_eq!(status, 200, "{ordered}");
    let mine = viewer.get("/api/v1/me/requests").await.1;
    assert_eq!(mine["time"]["bought_s"], 420);
    let queue = viewer.get("/api/v1/requests").await.1;
    assert_eq!(queue["queue"][0]["title"], "Пісня для етеру");
    assert_eq!(queue["queue"][0]["state"], "queued");

    // The player in OBS needs its own key.
    let player_url = owner.get("/api/v1/admin/requests").await.1["player_url"]
        .as_str()
        .unwrap()
        .to_owned();
    let key = player_url.split("key=").nth(1).unwrap().to_owned();
    let stranger = Browser::new(&h.base);
    let (status, _) = stranger
        .post("/api/v1/requests/player/next", json!({"key": "guess"}))
        .await;
    assert_eq!(status, 403);
    let (status, next) = stranger
        .post("/api/v1/requests/player/next", json!({"key": key}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(next["item"]["video_id"], "dQw4w9WgXcQ");
    assert_eq!(next["item"]["state"], "playing");
    let id = next["item"]["id"].as_str().unwrap().to_owned();

    // The video ended after one minute of the three: two come back.
    let (status, after) = stranger
        .post(
            "/api/v1/requests/player/report",
            json!({"key": key, "id": id, "ending": "ended", "played_s": 60}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(after["item"], Value::Null);
    assert_eq!(
        viewer.get("/api/v1/me/requests").await.1["time"]["bought_s"],
        540
    );
    let (status, _) = stranger
        .post(
            "/api/v1/requests/player/report",
            json!({"key": key, "id": id, "ending": "skipped", "played_s": 0}),
        )
        .await;
    assert_eq!(status, 403, "only staff skip");

    // Staff remove a waiting request: all of it comes back.
    let ordered = viewer
        .post(
            "/api/v1/me/requests",
            json!({"url": link, "start_s": 0, "end_s": 120}),
        )
        .await
        .1;
    let id = ordered["id"].as_str().unwrap().to_owned();
    assert_eq!(
        viewer
            .post(&format!("/api/v1/mod/requests/{id}/remove"), json!({}))
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .post(&format!("/api/v1/mod/requests/{id}/remove"), json!({}))
            .await
            .0,
        200
    );
    assert_eq!(
        viewer.get("/api/v1/me/requests").await.1["time"]["bought_s"],
        540
    );
    assert_eq!(viewer.get("/api/v1/requests").await.1["queue"], json!([]));

    // The player's page may frame YouTube's privacy-enhanced player and nothing else.
    let page = stranger
        .raw(reqwest::Method::GET, "/requests/player", None)
        .await;
    let policy = page.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(
        policy.contains("frame-src https://www.youtube-nocookie.com"),
        "{policy}"
    );
    assert!(!policy.contains("script-src 'self' https"), "{policy}");
    let viewer_policy = stranger.raw(reqwest::Method::GET, "/", None).await;
    assert!(
        !viewer_policy.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("youtube"),
        "the exception stays on the player page"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn films_are_found_without_keys_ordered_once_and_given_back_when_removed() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();

    // Closed on a new site.
    assert_eq!(viewer.get("/api/v1/cinema").await.1["enabled"], false);
    assert_eq!(viewer.get("/api/v1/cinema/search?q=тіні").await.0, 400);
    let (status, _) = owner
        .put(
            "/api/v1/admin/cinema",
            json!({"enabled": true, "film_price": 300, "anime": true, "max_per_person": 1}),
        )
        .await;
    assert_eq!(status, 200);

    // Films from Wikidata (the novella of the same name is left out) and anime from Kitsu.
    let (status, found) = viewer.get("/api/v1/cinema/search?q=тіні").await;
    assert_eq!(status, 200, "{found}");
    let films = found["films"].as_array().unwrap();
    assert_eq!(films.len(), 2, "{found}");
    assert_eq!(films[0]["title"], "Тіні забутих предків");
    assert_eq!(
        (films[0]["year"].clone(), films[0]["minutes"].clone()),
        (json!(1965), json!(97))
    );
    assert_eq!(films[1]["kind"], "anime");
    assert_eq!(
        Browser::new(&h.base)
            .get("/api/v1/cinema/search?q=x")
            .await
            .0,
        401
    );
    // Posters are fetched only for films a search showed or someone ordered.
    assert_eq!(
        Browser::new(&h.base)
            .get("/api/v1/cinema/poster/kitsu/31337")
            .await
            .0,
        404
    );

    // The price comes from the wallet; a forged id is refused.
    let order = json!({"source": "wikidata", "id": "Q1409627"});
    let (status, refused) = viewer.post("/api/v1/me/cinema", order.clone()).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("Не вистачає"), "{refused}");
    for forged in [
        json!({"source": "wikidata", "id": "Q1 OR 1"}),
        json!({"source": "evil", "id": "1"}),
    ] {
        assert_eq!(viewer.post("/api/v1/me/cinema", forged).await.0, 400);
    }
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 300, "note": "перевірка"}),
        )
        .await;
    let (status, ordered) = viewer.post("/api/v1/me/cinema", order.clone()).await;
    assert_eq!(status, 200, "{ordered}");
    assert_eq!(
        ordered["title"], "Тіні забутих предків",
        "the title comes from Wikidata"
    );
    assert_eq!(viewer.get("/api/v1/me/subscription").await.1["balance"], 0);
    let (status, again) = viewer
        .post("/api/v1/me/cinema", json!({"source": "kitsu", "id": "176"}))
        .await;
    assert_eq!(status, 400, "one film waits per person: {again}");

    // The streamer puts it on: the board shows it; removing it gives the price back.
    let id = ordered["id"].as_str().unwrap().to_owned();
    assert_eq!(
        viewer
            .post(
                &format!("/api/v1/admin/cinema/{id}"),
                json!({"action": "watching"})
            )
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .post(
                &format!("/api/v1/admin/cinema/{id}"),
                json!({"action": "watching"})
            )
            .await
            .0,
        200
    );
    let board = viewer.get("/api/v1/cinema").await.1;
    assert_eq!(board["now"]["title"], "Тіні забутих предків");
    assert_eq!(
        board["now"]["poster"],
        "/api/v1/cinema/poster/wikidata/Q1409627"
    );
    assert_eq!(
        owner
            .post(
                &format!("/api/v1/admin/cinema/{id}"),
                json!({"action": "remove"})
            )
            .await
            .0,
        200
    );
    assert_eq!(
        viewer.get("/api/v1/me/subscription").await.1["balance"],
        300
    );
    assert_eq!(viewer.get("/api/v1/cinema").await.1["now"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_support_ukraine_card_starts_on_and_takes_only_https_links() {
    let h = harness().await;
    let owner = owner(&h).await;
    let visitor = Browser::new(&h.base);
    // Two banners to start with (В-741), each with its English page where the fund has one.
    let banner = visitor.get("/api/v1/support-banner").await.1;
    assert_eq!(banner["enabled"], true);
    assert_eq!(banner["position"], "first");
    assert_eq!(banner["links"].as_array().unwrap().len(), 2);
    assert_eq!(banner["links"][0]["name"], "Спільнота Стерненка");
    assert_eq!(
        banner["links"][0]["url_en"],
        "https://www.sternenkofund.org/en"
    );
    assert_eq!(banner["links"][1]["url"], "https://standforukraine.com/");
    // Other funds are one click away for the owner only.
    assert_eq!(
        visitor.get("/api/v1/admin/support-banner/funds").await.0,
        401
    );
    let funds = owner.get("/api/v1/admin/support-banner/funds").await.1;
    assert!(
        funds
            .as_array()
            .unwrap()
            .iter()
            .any(|fund| fund["name"] == "Повернись живим")
    );
    let mut changed = banner.clone();
    changed["links"] = json!([{"name": "Збір", "url": "http://fund.example.ua"}]);
    assert_eq!(
        owner
            .put("/api/v1/admin/support-banner", changed.clone())
            .await
            .0,
        400
    );
    changed["links"] = json!([{"name": "Збір", "url": "https://fund.example.ua/donate"}]);
    assert_eq!(
        visitor
            .put("/api/v1/admin/support-banner", changed.clone())
            .await
            .0,
        401
    );
    assert_eq!(
        owner.put("/api/v1/admin/support-banner", changed).await.0,
        200
    );
    assert_eq!(
        visitor.get("/api/v1/support-banner").await.1["links"][0]["url"],
        "https://fund.example.ua/donate"
    );
    // The streamer's own site: off until set, https only, links on the same site.
    assert_eq!(visitor.get("/api/v1/own-site").await.1, Value::Null);
    assert_eq!(
        owner
            .post(
                "/api/v1/admin/own-site/discover",
                json!({"url": "http://fox.example.ua"})
            )
            .await
            .0,
        400
    );
    let site = json!({"enabled": true, "url": "https://fox.example.ua", "title": "Лисиця",
        "links": [{"label": "Чуже", "url": "https://evil.example/x"}]});
    assert_eq!(owner.put("/api/v1/admin/own-site", site).await.0, 400);
    let site = json!({"enabled": true, "url": "https://fox.example.ua", "title": "Лисиця",
        "links": [{"label": "Арти", "url": "https://fox.example.ua/arts"}]});
    assert_eq!(
        visitor.put("/api/v1/admin/own-site", site.clone()).await.0,
        401
    );
    assert_eq!(owner.put("/api/v1/admin/own-site", site).await.0, 200);
    assert_eq!(
        visitor.get("/api/v1/own-site").await.1["links"][0]["label"],
        "Арти"
    );

    // The minute of silence at 9:00 Kyiv time starts on for a Ukrainian site (В-742, В-743).
    let language = owner.get("/api/v1/admin/site-language").await.1;
    assert_eq!(language, json!({"language": "uk", "source": "setup"}));
    assert_eq!(visitor.get("/api/v1/admin/site-language").await.0, 401);
    assert_eq!(
        owner.get("/api/v1/admin/minute-of-silence").await.1["enabled"],
        true
    );
    assert_eq!(visitor.get("/api/v1/admin/minute-of-silence").await.0, 401);
    // An English site starts without it, until the streamer decides.
    assert_eq!(
        owner
            .put("/api/v1/admin/site-language", json!({"language": "en"}))
            .await
            .0,
        200
    );
    assert_eq!(
        owner.get("/api/v1/admin/site-language").await.1["source"],
        "owner"
    );
    // The installed app speaks the site's language too.
    assert_eq!(visitor.get("/manifest.webmanifest").await.1["lang"], "en");
    assert_eq!(
        owner.get("/api/v1/admin/minute-of-silence").await.1["enabled"],
        false
    );
    owner
        .put("/api/v1/admin/minute-of-silence", json!({"enabled": true}))
        .await;
    // The streamer's own choice stays whatever the language.
    owner
        .put("/api/v1/admin/site-language", json!({"language": "uk"}))
        .await;
    owner
        .put("/api/v1/admin/minute-of-silence", json!({"enabled": false}))
        .await;
    owner
        .put("/api/v1/admin/site-language", json!({"language": "en"}))
        .await;
    assert_eq!(
        owner.get("/api/v1/admin/minute-of-silence").await.1["enabled"],
        false
    );
    assert_eq!(
        owner
            .put("/api/v1/admin/site-language", json!({"language": "ru"}))
            .await
            .0,
        422
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn followers_browsers_get_a_notice_only_they_can_read() {
    use aws_lc_rs::agreement::{ECDH_P256, PrivateKey};
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;

    let site = viewer.get("/api/v1/push").await.1;
    assert_eq!(site["enabled"], true, "{site}");
    let site_key = site["key"].as_str().unwrap().to_owned();
    assert_eq!(
        Browser::new(&h.base).get("/api/v1/push").await.1["key"],
        site_key.as_str(),
        "one key for everybody"
    );

    let browser = PrivateKey::generate(&ECDH_P256).unwrap();
    let auth = [9_u8; 16];
    let browser_key = b64(browser.compute_public_key().unwrap().as_ref());
    let subscription = |path: &str, lang: &str| {
        json!({
            "endpoint": format!("{}/push/{path}", h.mock_base),
            "keys": {"p256dh": browser_key, "auth": b64(&auth)},
            "lang": lang,
        })
    };
    // Only followers, only signed in.
    let (status, refused) = viewer
        .post("/api/v1/me/push", subscription("phone", "en"))
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("Стежити"), "{refused}");
    assert_eq!(
        Browser::new(&h.base)
            .post("/api/v1/me/push", subscription("phone", "en"))
            .await
            .0,
        401
    );
    viewer.post("/api/v1/follow", json!({"follow": true})).await;
    // A key that is not a point on the curve is refused before it is stored.
    let mut broken = subscription("phone", "en");
    broken["keys"]["p256dh"] = json!(b64(&[4_u8; 65]));
    assert_eq!(viewer.post("/api/v1/me/push", broken).await.0, 400);
    assert_eq!(
        viewer
            .post("/api/v1/me/push", subscription("phone", "en"))
            .await
            .0,
        200
    );
    assert_eq!(
        viewer
            .post("/api/v1/me/push", subscription("gone", "en"))
            .await
            .0,
        200
    );
    assert_eq!(owner.get("/api/v1/admin/push").await.1["browsers"], 2);

    // The stream starts: the push service gets a notice it cannot read; the browser can.
    let report = syrnykcast::push::announce_live(&h.app)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((report.sent, report.removed, report.failed), (1, 1, 0));
    let (headers, body) = h.mock.lock().unwrap().pushes.last().cloned().unwrap();
    assert_eq!(headers["content-encoding"], "aes128gcm");
    assert_eq!(headers["ttl"], "7200");
    let authorization = headers["authorization"].to_str().unwrap();
    assert!(authorization.starts_with("vapid t="), "{authorization}");
    assert!(
        authorization.ends_with(&format!(", k={site_key}")),
        "{authorization}"
    );
    assert!(
        !String::from_utf8_lossy(&body).contains("Live"),
        "the body is encrypted"
    );
    let notice = open_push(&body, &browser, &auth);
    assert!(
        notice["body"].as_str().unwrap().starts_with("Live now"),
        "{notice}"
    );
    assert_eq!(
        (notice["url"].clone(), notice["tag"].clone()),
        (json!("/"), json!("live"))
    );
    // The browser that unsubscribed is forgotten; a restart within half an hour stays quiet.
    assert_eq!(owner.get("/api/v1/admin/push").await.1["browsers"], 1);
    assert!(
        syrnykcast::push::announce_live(&h.app)
            .await
            .unwrap()
            .is_none()
    );
    let panel = owner.get("/api/v1/admin/push").await.1;
    assert_eq!(panel["report"]["sent"], 1, "{panel}");

    // Unfollowing forgets the browsers.
    viewer
        .post("/api/v1/follow", json!({"follow": false}))
        .await;
    assert_eq!(owner.get("/api/v1/admin/push").await.1["browsers"], 0);

    // The streamer's test notice goes to their own browsers only, in their language.
    let (status, nothing) = owner.post("/api/v1/admin/push/test", json!({})).await;
    assert_eq!(status, 400, "{nothing}");
    owner.post("/api/v1/follow", json!({"follow": true})).await;
    assert_eq!(
        owner
            .post("/api/v1/me/push", subscription("streamer", "uk"))
            .await
            .0,
        200
    );
    let (status, sent) = owner.post("/api/v1/admin/push/test", json!({})).await;
    assert_eq!((status, sent["sent"].clone()), (200, json!(1)), "{sent}");
    let (_, body) = h.mock.lock().unwrap().pushes.last().cloned().unwrap();
    assert!(
        open_push(&body, &browser, &auth)["body"]
            .as_str()
            .unwrap()
            .starts_with("Перевірка")
    );
    assert_eq!(
        viewer.post("/api/v1/admin/push/test", json!({})).await.0,
        403
    );

    // Switched off: browsers cannot subscribe and nothing is sent.
    assert_eq!(
        owner
            .put("/api/v1/admin/push", json!({"enabled": false}))
            .await
            .0,
        200
    );
    assert_eq!(
        viewer.get("/api/v1/push").await.1,
        json!({"enabled": false, "apps": false})
    );
    assert!(
        syrnykcast::push::announce_live(&h.app)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn apps_get_notices_through_unifiedpush_once_they_confirm_the_address() {
    use aws_lc_rs::agreement::{ECDH_P256, PrivateKey};
    let h = harness().await;
    let owner = owner(&h).await;
    // An app keeps its channels on the phone and never signs in.
    let phone = Browser::new(&h.base);
    assert_eq!(phone.get("/api/v1/push").await.1["apps"], true);
    let device = PrivateKey::generate(&ECDH_P256).unwrap();
    let auth = [5_u8; 16];
    let endpoint = format!("{}/push/phone", h.mock_base);
    let subscription = json!({
        "endpoint": endpoint,
        "keys": {"p256dh": b64(device.compute_public_key().unwrap().as_ref()), "auth": b64(&auth)},
        "lang": "en",
    });
    let pushes = || h.mock.lock().unwrap().pushes.len();
    let last_push = || h.mock.lock().unwrap().pushes.last().cloned().unwrap().1;

    // A new address gets only a code, encrypted for the app.
    let before = pushes();
    let (status, answer) = phone.post("/api/v1/push/app", subscription.clone()).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(pushes(), before + 1);
    let confirmation = open_push(&last_push(), &device, &auth);
    assert_eq!(confirmation["kind"], "confirm", "{confirmation}");
    assert_eq!(confirmation["site"], h.base.as_str());
    let code = confirmation["code"].as_str().unwrap().to_owned();

    // Unconfirmed, it gets no stream notice.
    assert_eq!(owner.get("/api/v1/admin/push").await.1["apps"], 0);
    assert!(
        syrnykcast::push::announce_live(&h.app)
            .await
            .unwrap()
            .is_none()
    );

    // A wrong code is refused; the right one confirms the address.
    let wrong = json!({"endpoint": endpoint, "code": "not-the-code"});
    assert_eq!(phone.post("/api/v1/push/app/confirm", wrong).await.0, 400);
    let right = json!({"endpoint": endpoint, "code": code});
    assert_eq!(
        phone
            .post("/api/v1/push/app/confirm", right.clone())
            .await
            .0,
        200
    );
    assert_eq!(
        phone.post("/api/v1/push/app/confirm", right).await.0,
        400,
        "a code works once"
    );
    assert_eq!(owner.get("/api/v1/admin/push").await.1["apps"], 1);

    // Subscribing again with the same keys sends nothing and keeps it confirmed.
    let before = pushes();
    assert_eq!(
        phone.post("/api/v1/push/app", subscription.clone()).await.0,
        200
    );
    assert_eq!(pushes(), before);

    // The stream starts: the app gets the notice with the site's address.
    h.app
        .save_setting("push_last_live_ms", &0_i64)
        .await
        .unwrap();
    let report = syrnykcast::push::announce_live(&h.app)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((report.sent, report.failed), (1, 0));
    let notice = open_push(&last_push(), &device, &auth);
    assert!(
        notice["body"].as_str().unwrap().starts_with("Live now"),
        "{notice}"
    );
    assert_eq!(notice["site"], h.base.as_str());

    // A distributor that refuses the code: the app hears why.
    let mut dropped = subscription.clone();
    dropped["endpoint"] = json!(format!("{}/push/gone", h.mock_base));
    let (status, refused) = phone.post("/api/v1/push/app", dropped).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("Розповсюджувач"), "{refused}");

    // Whoever holds the address can remove it.
    let (status, _) = phone
        .json(
            reqwest::Method::DELETE,
            "/api/v1/push/app",
            Some(json!({"endpoint": endpoint})),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(owner.get("/api/v1/admin/push").await.1["apps"], 0);

    // The streamer can switch apps off.
    assert_eq!(
        owner
            .put(
                "/api/v1/admin/push",
                json!({"enabled": true, "apps": false})
            )
            .await
            .0,
        200
    );
    assert_eq!(phone.post("/api/v1/push/app", subscription).await.0, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_recordings_card_names_its_folder_and_ffmpeg_for_the_owner_only() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;

    // «Вручну» (В-757) shows where the recordings go and which FFmpeg writes them.
    let view = owner.get("/api/v1/admin/recordings").await.1;
    assert_eq!(view["ffmpeg_path"], "ffmpeg", "{view}");
    assert!(
        view["folder"]
            .as_str()
            .is_some_and(|folder| folder.ends_with("recordings")),
        "{view}"
    );
    assert_eq!(viewer.get("/api/v1/admin/recordings").await.0, 403);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_lets_clips_run_up_to_five_minutes() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;

    // A minute until the owner chooses more (В-119).
    assert_eq!(
        viewer.get("/api/v1/clips/limits").await.1["max_seconds"],
        60
    );
    let long = json!({"start": 0.0, "end": 120.0});
    let (status, body) = viewer.post("/api/v1/rewind/clip", long.clone()).await;
    assert_eq!(status, 400, "{body}");
    assert!(body.to_string().contains("1 хвилини"), "{body}");

    let mut settings = owner.get("/api/v1/admin/recordings").await.1["settings"].clone();
    settings["max_clip_seconds"] = json!(301);
    assert_eq!(
        owner
            .put("/api/v1/admin/recordings", settings.clone())
            .await
            .0,
        400
    );
    settings["max_clip_seconds"] = json!(180);
    settings["min_free_gb"] = json!(1);
    assert_eq!(owner.put("/api/v1/admin/recordings", settings).await.0, 200);
    assert_eq!(
        viewer.get("/api/v1/clips/limits").await.1["max_seconds"],
        180
    );
    // Two minutes pass the limit now: nothing is recorded, so no clip either.
    let (status, body) = viewer.post("/api/v1/rewind/clip", long).await;
    assert_eq!(status, 404, "{body}");
    let (status, body) = viewer
        .post("/api/v1/rewind/clip", json!({"start": 0.0, "end": 240.0}))
        .await;
    assert_eq!(status, 400);
    assert!(body.to_string().contains("3 хвилин"), "{body}");
    // A clip longer than a minute is not made taller.
    let taller = json!({"start": 0.0, "end": 120.0, "upscale": 1080});
    assert_eq!(viewer.post("/api/v1/rewind/clip", taller).await.0, 400);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_chooses_who_makes_the_qualities() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;

    // OBS makes the qualities on a new site.
    let view = owner.get("/api/v1/admin/video-processing").await.1;
    assert_eq!(view["settings"]["server_layers"], false, "{view}");
    assert_eq!(view["state"]["state"], "waiting");
    // «Вручну» names the FFmpeg the server runs (В-757).
    assert_eq!(view["ffmpeg"], "ffmpeg");
    assert_eq!(viewer.get("/api/v1/admin/video-processing").await.0, 403);

    // Only known encoders; the viewer cannot switch.
    let hostile = json!({"server_layers": true, "encoder": "-i /etc/passwd"});
    assert_eq!(
        owner.put("/api/v1/admin/video-processing", hostile).await.0,
        400
    );
    let too_low = json!({"server_layers": true, "encoder": "libx264", "layers": [{"height": 480, "kbps": 50}]});
    assert_eq!(
        owner.put("/api/v1/admin/video-processing", too_low).await.0,
        400
    );
    let twice = json!({"server_layers": true, "encoder": "libx264", "layers": [{"height": 480, "kbps": 0}, {"height": 480, "kbps": 900}]});
    assert_eq!(
        owner.put("/api/v1/admin/video-processing", twice).await.0,
        400
    );
    let odd = json!({"server_layers": true, "encoder": "libx264", "layers": [{"height": 333, "kbps": 0}]});
    assert_eq!(
        owner.put("/api/v1/admin/video-processing", odd).await.0,
        400
    );
    let too_low = json!({"server_layers": true, "encoder": "libx264", "layers": [{"height": 1080, "kbps": 99}]});
    assert_eq!(
        owner.put("/api/v1/admin/video-processing", too_low).await.0,
        400
    );
    let too_high = json!({"server_layers": true, "encoder": "libx264", "layers": [{"height": 2160, "kbps": 50_001}]});
    assert_eq!(
        owner
            .put("/api/v1/admin/video-processing", too_high)
            .await
            .0,
        400
    );
    // From a 4K or 8K original the server may make 2160p and 1440p (В-493, В-494).
    let four_k = json!({"server_layers": true, "encoder": "libx264", "layers": [{"height": 2160, "kbps": 50_000}, {"height": 1440, "kbps": 0}]});
    let (status, view) = owner.put("/api/v1/admin/video-processing", four_k).await;
    assert_eq!(status, 200, "{view}");
    assert!(
        view["network"]["receive"].as_u64().unwrap_or(0) > 0,
        "the panel tells the network buffer: {view}"
    );
    // The quality set: 720p, 480p, 360p and 144p under a 1080p original.
    let owners = json!([{"height": 720, "kbps": 0}, {"height": 480, "kbps": 900}, {"height": 360, "kbps": 0}, {"height": 144, "kbps": 0}]);
    let server = json!({"server_layers": true, "encoder": "libx264", "layers": owners});
    assert_eq!(
        viewer
            .put("/api/v1/admin/video-processing", server.clone())
            .await
            .0,
        403
    );
    let (status, view) = owner.put("/api/v1/admin/video-processing", server).await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["encoder"], "libx264");
    assert_eq!(
        view["settings"]["layers"], owners,
        "the streamer's set is kept"
    );
    assert_eq!(
        view["state"]["state"], "waiting",
        "nothing to transcode before a broadcast"
    );

    // And back: the server stops making layers.
    let (_, view) = owner
        .put(
            "/api/v1/admin/video-processing",
            json!({"server_layers": false, "encoder": "auto"}),
        )
        .await;
    assert_eq!(view["encoder"], Value::Null, "{view}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_nudity_filter_installs_only_the_checked_model_and_is_the_owners() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;

    let state = owner.get("/api/v1/admin/nudity").await.1;
    assert_eq!(state["installed"], false, "{state}");
    assert_eq!(state["settings"]["enabled"], true);
    assert_eq!(state["settings"]["threshold_percent"], 40);
    assert_eq!(viewer.get("/api/v1/admin/nudity").await.0, 403);

    // A file that is not the checked model is never installed.
    let (status, refused) = owner.post("/api/v1/admin/nudity/model", json!({})).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("не збігається"), "{refused}");
    assert_eq!(
        owner.get("/api/v1/admin/nudity").await.1["installed"],
        false
    );
    assert_eq!(
        viewer.post("/api/v1/admin/nudity/model", json!({})).await.0,
        403
    );

    // Settings: the owner's, with a sane threshold.
    let strict = json!({"enabled": true, "strict": true, "threshold_percent": 50});
    assert_eq!(
        viewer.put("/api/v1/admin/nudity", strict.clone()).await.0,
        403
    );
    let too_low = json!({"enabled": true, "strict": false, "threshold_percent": 5});
    assert_eq!(owner.put("/api/v1/admin/nudity", too_low).await.0, 400);
    assert_eq!(owner.put("/api/v1/admin/nudity", strict).await.0, 200);
    assert_eq!(
        owner.get("/api/v1/admin/nudity").await.1["settings"]["strict"],
        true
    );

    // Without the model, emoji are added as before.
    let png = png_file(64, 64);
    let response = owner
        .client
        .post(format!("{}/api/v1/admin/emotes/kotyk?mode=manual", h.base))
        .header("Origin", &h.base)
        .header("Cookie", owner.cookie_header())
        .body(png)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trial_ends_on_its_day_and_a_missed_donation_comes_with_its_reason() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let day = 86_400_000_i64;
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let trial = |until: i64| json!({"person_id": person, "tier": 1, "until": until});

    // A trial ends after now and at most a month ahead (requirement В-585).
    for bad in [now - 1000, now + 40 * day] {
        let (status, refused) = owner
            .post("/api/v1/admin/subscriptions/trial", trial(bad))
            .await;
        assert_eq!(status, 400, "{refused}");
    }
    let until = now + 7 * day;
    let (status, given) = owner
        .post("/api/v1/admin/subscriptions/trial", trial(until))
        .await;
    assert_eq!(status, 200, "{given}");
    let status_now = viewer.get("/api/v1/me/subscription").await.1["status"].clone();
    assert_eq!(
        (
            &status_now["trial"],
            &status_now["months"],
            &status_now["expires_at"]
        ),
        (&json!(true), &json!(0), &json!(until))
    );
    let (status, again) = owner
        .post("/api/v1/admin/subscriptions/trial", trial(until))
        .await;
    assert_eq!(status, 400, "a trial is for people without one: {again}");

    // A month given turns it into an ordinary subscription that goes on after the trial's day.
    let (status, _) = owner
        .post(
            "/api/v1/admin/subscriptions/grant",
            json!({"person_id": person, "tier": 1, "months": 1, "note": "  переможець\nконкурсу  "}),
        )
        .await;
    assert_eq!(status, 200);
    let status_now = viewer.get("/api/v1/me/subscription").await.1["status"].clone();
    assert_eq!(
        (
            &status_now["trial"],
            &status_now["months"],
            &status_now["expires_at"]
        ),
        (&json!(false), &json!(1), &json!(until + 30 * day))
    );
    // The streamer's journal of this subscription, newest first, with the note in one line.
    let journal = owner
        .get(&format!(
            "/api/v1/admin/subscriptions/people/{}",
            person.as_str().unwrap()
        ))
        .await
        .1["journal"]
        .clone();
    let actions: Vec<&str> = journal
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["note", "granted", "trial"]);
    assert_eq!(journal[0]["detail"], "переможець конкурсу");
    assert_eq!(journal[1]["detail"], "1:1");

    // A donation that never reached the wallet: hryvnias at the rate, the reason kept.
    let missed = |hryvnias: u32, reason: &str| json!({"person_id": person, "hryvnias": hryvnias, "reason": reason});
    for bad in [missed(25, "   "), missed(0, "код з помилкою")] {
        let (status, refused) = owner
            .post("/api/v1/admin/wallet/missed-donation", bad)
            .await;
        assert_eq!(status, 400, "{refused}");
    }
    assert_eq!(
        viewer
            .post(
                "/api/v1/admin/wallet/missed-donation",
                missed(25, "сам собі")
            )
            .await
            .0,
        403,
        "only the owner credits by hand"
    );
    let reason = "донат 25 грн 28.11, код з помилкою";
    let (status, credited) = owner
        .post("/api/v1/admin/wallet/missed-donation", missed(25, reason))
        .await;
    assert_eq!(status, 200, "{credited}");
    assert_eq!(credited["credited"], 25, "one unit a hryvnia by default");
    let wallet = viewer.get("/api/v1/me/subscription").await.1;
    assert_eq!(wallet["balance"], 25);
    let entry = &wallet["history"][0];
    assert_eq!(
        (
            &entry["kind"],
            &entry["detail"]["note"],
            &entry["detail"]["manual"]
        ),
        (&json!("donation"), &json!(reason), &json!(true))
    );
    let log = owner.get("/api/v1/mod/audit").await.1;
    assert!(
        log.as_array().unwrap().iter().any(|row| {
            row["action"] == "wallet.missed_donation"
                && row["detail"].as_str().unwrap_or_default().contains(reason)
        }),
        "the reason is in the log: {log}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_film_mode_switch_reaches_the_board_and_only_the_owner_turns_it() {
    let h = harness().await;
    let owner = owner(&h).await;
    let stranger = Browser::new(&h.base);
    assert_eq!(stranger.get("/api/v1/cinema").await.1["film_mode"], false);
    assert_eq!(
        stranger
            .post("/api/v1/admin/film-mode", json!({"on": true}))
            .await
            .0,
        401
    );
    let (status, set) = owner
        .post("/api/v1/admin/film-mode", json!({"on": true}))
        .await;
    assert_eq!(status, 200, "{set}");
    // RustTheater reads the same open board and blurs Twitch and YouTube (requirement В-586).
    assert_eq!(stranger.get("/api/v1/cinema").await.1["film_mode"], true);
    let (status, _) = owner
        .post("/api/v1/admin/film-mode", json!({"on": false}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(stranger.get("/api/v1/cinema").await.1["film_mode"], false);
}

/// The owner's tools added on 28–29.11.2026 sit behind the same `Origin` check as the rest:
/// another site cannot use the owner's signed-in browser to grant a trial, credit a wallet or
/// turn the film mode on, and a viewer cannot grant a trial either.
#[tokio::test(flavor = "multi_thread")]
async fn the_owners_new_tools_refuse_other_sites_and_viewers() {
    let h = harness().await;
    let mut owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let trial = json!({"person_id": person, "tier": 1, "until": i64::MAX});
    let missed = json!({"person_id": person, "hryvnias": 25, "reason": "чужий сайт"});

    let home = std::mem::replace(&mut owner.origin, "https://evil.example".into());
    for (path, body) in [
        ("/api/v1/admin/subscriptions/trial", trial.clone()),
        ("/api/v1/admin/wallet/missed-donation", missed),
        ("/api/v1/admin/film-mode", json!({"on": true})),
    ] {
        assert_eq!(owner.post(path, body).await.0, 403, "{path}");
    }
    assert_eq!(viewer.get("/api/v1/cinema").await.1["film_mode"], false);
    let subscription = viewer.get("/api/v1/me/subscription").await.1;
    assert_eq!(subscription["balance"], 0, "{subscription}");
    assert!(subscription["status"]["trial"] != true, "{subscription}");
    assert_eq!(
        viewer
            .post("/api/v1/admin/subscriptions/trial", trial)
            .await
            .0,
        403,
        "only the owner grants a trial"
    );

    // The same session from the site itself still works, so the refusals came from `Origin`.
    owner.origin = home;
    let (status, set) = owner
        .post("/api/v1/admin/film-mode", json!({"on": true}))
        .await;
    assert_eq!(status, 200, "{set}");
}

#[tokio::test(flavor = "multi_thread")]
async fn subscribers_get_a_fluxer_invite_and_the_role_while_they_pay() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        viewer.get("/api/v1/fluxer-community").await.1["offered"],
        false
    );

    // The owner's setup: a wrong token and a community without the bot are refused; a role
    // above the bot's is saved with an explanation.
    let setup = |token: &str, guild: &str, role: &str| json!({"token": token, "guild_id": guild, "channel_id": "200", "role_id": role});
    let (status, body) = owner
        .put(
            "/api/v1/admin/fluxer-community",
            setup("wrong", FLUXER_GUILD, "12"),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    let (status, body) = owner
        .put(
            "/api/v1/admin/fluxer-community",
            setup(FLUXER_TOKEN, "999", "12"),
        )
        .await;
    assert!(
        status == 400 && body.to_string().contains("Бота немає"),
        "{body}"
    );
    let (status, body) = owner
        .put(
            "/api/v1/admin/fluxer-community",
            setup(FLUXER_TOKEN, FLUXER_GUILD, "11"),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["problems"].as_array().map(Vec::len), Some(1), "{body}");
    // An empty token keeps the saved one.
    let (status, body) = owner
        .put(
            "/api/v1/admin/fluxer-community",
            setup("", FLUXER_GUILD, "12"),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["problems"], json!([]), "{body}");
    assert!(!body.to_string().contains(FLUXER_TOKEN), "{body}");
    assert_eq!(viewer.get("/api/v1/admin/fluxer-community").await.0, 403);
    assert_eq!(
        viewer.get("/api/v1/fluxer-community").await.1["offered"],
        true
    );

    // Only subscribers get an invite.
    let (status, body) = viewer.post("/api/v1/me/fluxer-invite", json!({})).await;
    assert!(
        status == 400 && body.to_string().contains("передплатники"),
        "{body}"
    );
    let mut tiers = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    tiers["enabled"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/subscriptions", tiers).await.0, 200);
    let grant = json!({"person_id": person, "tier": 1, "months": 1});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );
    let (status, invite) = viewer.post("/api/v1/me/fluxer-invite", json!({})).await;
    assert_eq!(status, 200, "{invite}");
    assert_eq!(invite["url"], "https://fluxer.example/aBc123");
    assert_eq!(invite["linked"], false, "no Fluxer sign-in yet");
    assert_eq!(
        h.mock.lock().unwrap().fluxer_invites.last().unwrap()["max_uses"],
        1
    );

    // Signed in with Fluxer: the role comes once they are in the community.
    let subject = "127.0.0.1:777";
    let owner_of = person.clone();
    h.app
        .db
        .run(move |db| {
            db.execute(
                "INSERT INTO identities (provider, subject, person_id, handle, created_at) VALUES ('fluxer', ?1, ?2, 'olena', 1)",
                rusqlite::params![subject, owner_of],
            )
        })
        .await
        .unwrap();
    assert_eq!(
        viewer.post("/api/v1/me/fluxer-invite", json!({})).await.1["linked"],
        true
    );
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(h.mock.lock().unwrap().fluxer_with_role.is_empty());
    h.mock.lock().unwrap().fluxer_members.push("777".into());
    assert_eq!(
        viewer.post("/api/v1/me/fluxer-role", json!({})).await.0,
        200
    );
    eventually("the role", || {
        h.mock.lock().unwrap().fluxer_with_role == ["777"]
    })
    .await;
    eventually("the panel's count", || {
        syrnykcast::fluxer_community::status(&h.app).is_some_and(|status| status.with_role == 1)
    })
    .await;

    // The subscription ends: the role goes, the person stays in the community.
    let ended = person.clone();
    h.app
        .db
        .run(move |db| {
            db.execute(
                "UPDATE subscriptions SET expires_at = 1 WHERE person_id = ?1",
                [ended],
            )
        })
        .await
        .unwrap();
    eventually("the role taken back", || {
        h.mock.lock().unwrap().fluxer_with_role.is_empty()
    })
    .await;
    assert_eq!(h.mock.lock().unwrap().fluxer_members, ["777"]);

    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                "/api/v1/admin/fluxer-community",
                None
            )
            .await
            .0,
        200
    );
    assert_eq!(
        viewer.get("/api/v1/fluxer-community").await.1["offered"],
        false
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_free_site_sells_nothing_and_gives_everything_away() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();

    // First the streamer sets up paid things: subscriptions, stickers, requests and films.
    let mut tiers = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    tiers["enabled"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/subscriptions", tiers).await.0, 200);
    let grant = json!({"person_id": person, "tier": 1, "months": 1});
    let (status, given) = owner
        .post("/api/v1/admin/subscriptions/grant", grant.clone())
        .await;
    assert_eq!(status, 200, "{given}");
    assert_eq!(
        viewer
            .get("/api/v1/subscribers")
            .await
            .1
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    for (path, body) in [
        (
            "/api/v1/admin/stickers",
            json!({"enabled": true, "price": 2}),
        ),
        (
            "/api/v1/admin/requests",
            json!({"enabled": true, "only_live": false, "max_queue": 20, "max_per_person": 3,
                   "block_minutes": 10, "block_price": 20, "announce": true}),
        ),
        (
            "/api/v1/admin/cinema",
            json!({"enabled": true, "film_price": 300, "anime": true, "max_per_person": 1}),
        ),
    ] {
        assert_eq!(owner.put(path, body).await.0, 200, "{path}");
    }

    // One switch makes the whole site free (requirement В-588). A page opened before it learns
    // at once, so its «Підписатися» button goes away without a reload.
    let mut socket = viewer.socket().await;
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["free_site"] = json!(true);
    assert_eq!(
        owner
            .put("/api/v1/admin/settings", settings.clone())
            .await
            .0,
        200
    );
    expect(&mut socket, |frame| {
        frame["t"] == "free_site_changed" && frame["free_site"] == true
    })
    .await;

    // No subscriptions and no wallet, though the streamer's tiers stay stored.
    assert_eq!(
        viewer.get("/api/v1/subscriptions").await.1["enabled"],
        false
    );
    assert_eq!(viewer.get("/api/v1/subscribers").await.1, json!([]));
    assert_eq!(
        viewer.get("/api/v1/subscriptions").await.1["free_site"],
        true
    );
    // A stale button gets the plain reason, never a failure or a price.
    for (status, refused) in [
        viewer.get("/api/v1/me/subscription").await,
        viewer
            .get("/api/v1/me/subscription/quote?tier=1&months=1")
            .await,
        viewer
            .post("/api/v1/me/subscription", json!({"tier": 1, "months": 1}))
            .await,
    ] {
        assert_eq!(status, 409, "{refused}");
        assert_eq!(refused["free_site"], true, "{refused}");
        assert!(
            refused["error"]
                .as_str()
                .is_some_and(|text| text.starts_with("Сайт тепер безплатний")),
            "{refused}"
        );
    }
    let (status, refused) = owner.post("/api/v1/admin/subscriptions/grant", grant).await;
    assert_eq!(status, 400, "{refused}");
    let panel = owner.get("/api/v1/admin/subscriptions").await.1;
    assert_eq!(
        (&panel["settings"]["enabled"], &panel["free_site"]),
        (&json!(true), &json!(true))
    );

    // The subscriber's badge is gone from the chat.
    say(&mut socket, "сайт тепер безплатний", None).await;
    let line = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "сайт тепер безплатний"
    })
    .await;
    assert_eq!(line["message"]["subscription"], Value::Null);

    // Stickers cost nothing.
    let stickers = viewer.get("/api/v1/stickers").await.1;
    assert_eq!(
        (&stickers["price"], &stickers["cost"]),
        (&json!(0), &json!(0))
    );

    // Requests count no minutes and sell none.
    assert_eq!(viewer.get("/api/v1/me/requests").await.1["free"], true);
    let (status, ordered) = viewer
        .post(
            "/api/v1/me/requests",
            json!({"url": "https://youtu.be/dQw4w9WgXcQ?t=30", "start_s": 30, "end_s": 210}),
        )
        .await;
    assert_eq!(status, 200, "{ordered}");
    let (status, refused) = viewer
        .post("/api/v1/me/requests/time", json!({"blocks": 1}))
        .await;
    assert_eq!(status, 400, "{refused}");

    // A film is ordered without money: the first tier gives no film and the wallet is empty.
    let board = viewer.get("/api/v1/cinema").await.1;
    assert_eq!(
        (&board["free"], &board["price"]),
        (&json!(true), &json!(""))
    );
    let (status, film) = viewer
        .post(
            "/api/v1/me/cinema",
            json!({"source": "wikidata", "id": "Q1409627"}),
        )
        .await;
    assert_eq!(status, 200, "{film}");

    // Turning the switch off brings everything back, and the free request took no minutes.
    settings["free_site"] = json!(false);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    expect(&mut socket, |frame| {
        frame["t"] == "free_site_changed" && frame["free_site"] == false
    })
    .await;
    assert_eq!(
        viewer.get("/api/v1/subscriptions").await.1["free_site"],
        false
    );
    assert_eq!(
        viewer
            .get("/api/v1/subscribers")
            .await
            .1
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(viewer.get("/api/v1/stickers").await.1["price"], 2);
    assert_eq!(
        viewer.get("/api/v1/me/requests").await.1["time"]["subscription_s"],
        600,
        "the first tier's ten minutes are untouched"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn stickers_cost_currency_unless_free_and_land_in_chat() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let send = |name: &'static str| viewer.post("/api/v1/me/stickers", json!({"name": name}));
    let balance = || async { viewer.get("/api/v1/me/subscription").await.1["balance"].clone() };

    // Off on a new site.
    assert_eq!(
        viewer.get("/api/v1/stickers").await.1,
        json!({"enabled": false})
    );
    assert_eq!(send("kotyk").await.0, 400);

    // The streamer fills the set; a viewer cannot, and a picture bigger than 512 is refused.
    let upload = |who: &Browser, body: Vec<u8>| {
        who.client
            .post(format!(
                "{}/api/v1/admin/stickers/kotyk?mode=manual",
                h.base
            ))
            .header("Origin", &h.base)
            .header("Cookie", who.cookie_header())
            .body(body)
            .send()
    };
    let png = png_file;
    assert_eq!(upload(&viewer, png(400, 300)).await.unwrap().status(), 403);
    let too_big = upload(&owner, png(600, 600)).await.unwrap();
    assert_eq!(too_big.status(), 400);
    assert!(too_big.text().await.unwrap().contains("512"));
    assert_eq!(upload(&owner, png(400, 300)).await.unwrap().status(), 200);
    assert_eq!(
        viewer
            .put(
                "/api/v1/admin/stickers",
                json!({"enabled": true, "price": 0})
            )
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .put(
                "/api/v1/admin/stickers",
                json!({"enabled": true, "price": 2})
            )
            .await
            .0,
        200
    );
    let offer = viewer.get("/api/v1/stickers").await.1;
    assert_eq!(
        (offer["cost"].clone(), offer["stickers"][0]["name"].clone()),
        (json!(2), json!("kotyk")),
        "{offer}"
    );

    // An empty wallet or an unknown name: refused, nothing taken.
    let (status, refused) = send("kotyk").await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("Не вистачає"), "{refused}");
    assert_eq!(send("nemaye").await.0, 400);
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 3, "note": "перевірка"}),
        )
        .await;

    // Paid: two units go, the sticker lands in chat with its name for text-only places.
    let (status, sent) = send("kotyk").await;
    assert_eq!((status, sent["cost"].clone()), (200, json!(2)), "{sent}");
    assert_eq!(balance().await, 1);
    let history = viewer.get("/api/v1/chat/history").await.1;
    let last = history.as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["sticker"]["name"], "kotyk", "{last}");
    assert_eq!(last["text"], "🖼 kotyk");
    assert!(
        last["sticker"]["hash"]
            .as_str()
            .is_some_and(|hash| !hash.is_empty())
    );

    // A timed-out person is refused before anything is paid.
    let timeout = json!({"target": {"type": "person", "id": person}, "kind": "timeout", "seconds": 60, "reason": "x"});
    assert_eq!(owner.post("/api/v1/mod/sanctions", timeout).await.0, 200);
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 5, "note": "перевірка"}),
        )
        .await;
    assert_eq!(send("kotyk").await.0, 400);
    assert_eq!(balance().await, 6);
    let sanctions = owner.get("/api/v1/mod/sanctions").await.1;
    let id = sanctions[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        owner
            .post(&format!("/api/v1/mod/sanctions/{id}/lift"), json!({}))
            .await
            .0,
        200
    );

    // A tier with stickers sends them for free.
    let (status, given) = owner
        .post(
            "/api/v1/admin/subscriptions/grant",
            json!({"person_id": person, "tier": 1, "months": 1}),
        )
        .await;
    assert_eq!(status, 200, "{given}");
    assert_eq!(viewer.get("/api/v1/stickers").await.1["cost"], 0);
    assert_eq!(send("kotyk").await.1["cost"], 0);
    assert_eq!(balance().await, 6);

    // A removed sticker cannot be sent, but the messages that showed it keep it.
    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                "/api/v1/admin/stickers/kotyk",
                None
            )
            .await
            .0,
        200
    );
    assert_eq!(send("kotyk").await.0, 400);
    let history = viewer.get("/api/v1/chat/history").await.1;
    assert_eq!(
        history.as_array().unwrap().last().unwrap()["sticker"]["name"],
        "kotyk"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_owner_internet_access_reaches_the_webhook() {
    let h = harness().await;
    let owner = owner(&h).await;
    let url = format!("{}/hook", h.mock_base);
    let (status, created) = owner.post("/api/v1/admin/webhooks", json!({"name": "Безпека", "format": "generic", "url": url, "events": ["owner_access"], "allow_private": true})).await;
    assert_eq!(status, 200, "{created}");
    let (status, body) = owner
        .put("/api/v1/admin/security/remote", json!({"enabled": false}))
        .await;
    assert_eq!(status, 200, "{body}");
    let mock = h.mock.clone();
    timeout(Duration::from_secs(8), async {
        while mock.lock().unwrap().webhook_bodies.is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the webhook did not arrive");
    let body: Value = serde_json::from_str(&mock.lock().unwrap().webhook_bodies[0].1).unwrap();
    assert_eq!(body["event"], "owner_access");
    assert_eq!(body["data"]["action"], "owner_remote_off");
    assert!(body["text"].as_str().unwrap().contains("закрито"));
}

#[tokio::test(flavor = "multi_thread")]
async fn webhooks_are_signed_logged_and_retried() {
    let h = harness().await;
    let owner = owner(&h).await;
    let url = format!("{}/hook", h.mock_base);
    let (status, body) = owner.post("/api/v1/admin/webhooks", json!({"name": "Публічна заборона", "format": "generic", "url": url, "events": ["test"]})).await;
    assert_eq!(
        status, 400,
        "a local address needs explicit permission: {body}"
    );
    let (status, created) = owner.post("/api/v1/admin/webhooks", json!({"name": "Мій сервіс", "format": "generic", "url": url, "events": ["chat_message"], "allow_private": true})).await;
    assert_eq!(status, 200, "{created}");
    let id = created["id"].as_str().unwrap();

    let result = owner
        .post(&format!("/api/v1/admin/webhooks/{id}/test"), json!({}))
        .await
        .1;
    assert_eq!(result["ok"], true, "{result}");
    let list = owner.get("/api/v1/admin/webhooks").await.1;
    let secret = list["webhooks"][0]["signing_secret"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        !list.to_string().contains("/hook"),
        "the full address stays hidden"
    );
    {
        let mock = h.mock.lock().unwrap();
        let (headers, body) = &mock.webhook_bodies[0];
        let timestamp = headers["x-syrnyk-timestamp"].to_str().unwrap();
        let signed = format!("{timestamp}.{body}");
        let expected =
            syrnykcast::crypto::hmac_sha256_hex(secret.as_bytes(), signed.as_bytes()).unwrap();
        assert_eq!(
            headers["x-syrnyk-signature"].to_str().unwrap(),
            format!("sha256={expected}")
        );
    }

    h.mock.lock().unwrap().webhook_failures_left = 1;
    let mut socket = owner.socket().await;
    say(&mut socket, "подія для вебхука", None).await;
    let mock = h.mock.clone();
    let deadline = Duration::from_secs(8);
    timeout(deadline, async {
        while mock.lock().unwrap().webhook_bodies.len() < 2 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the retry did not arrive");
    let log = owner
        .get(&format!("/api/v1/admin/webhooks/{id}/deliveries"))
        .await
        .1;
    let log = log.as_array().unwrap();
    assert!(
        log.iter()
            .any(|entry| entry["ok"] == false && entry["status"] == 500),
        "{log:?}"
    );
    assert!(
        log.iter()
            .any(|entry| entry["ok"] == true && entry["attempt"] == 2),
        "{log:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn publishing_requires_the_stream_key_and_feeds_are_valid() {
    let h = harness().await;
    let owner = owner(&h).await;
    let client = reqwest::Client::new();
    let response = client
        .post(format!("{}/whip", h.base))
        .header("Content-Type", "application/sdp")
        .body("v=0")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    let response = client
        .post(format!("{}/whip", h.base))
        .bearer_auth("wrong")
        .header("Content-Type", "application/sdp")
        .body("v=0")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();
    let response = client
        .post(format!("{}/whip", h.base))
        .bearer_auth(key)
        .header("Content-Type", "application/sdp")
        .body("not sdp")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let rss = client
        .get(format!("{}/feed.rss", h.base))
        .send()
        .await
        .unwrap();
    assert!(
        rss.headers()["content-type"]
            .to_str()
            .unwrap()
            .contains("rss")
    );
    assert!(rss.text().await.unwrap().contains("<rss"));
    let atom = client
        .get(format!("{}/feed.atom", h.base))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(atom.contains("<feed"));
}

#[test]
fn the_isolated_server_cannot_read_personal_files() {
    let root = std::env::temp_dir().join(format!(
        "syrnyk-sandbox-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let secret = root.join("browser-cookies");
    std::fs::write(&secret, "cookie").unwrap();
    let own = data.join("own-file");
    std::fs::write(&own, "data").unwrap();
    let config = root.join("config.toml");
    std::fs::write(
        &config,
        format!(
            "base_url = 'http://localhost:1'\ndata_dir = '{}'\n",
            data.display()
        ),
    )
    .unwrap();
    let probe = |target: &PathBuf| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_syrnykcast"))
            .args(["sandbox-check", "--config"])
            .arg(&config)
            .arg(target)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    };
    let outside = probe(&secret);
    let inside = probe(&own);
    std::fs::remove_dir_all(&root).unwrap();
    assert!(inside.ends_with("readable"), "{inside}");
    assert_eq!(outside, "Full blocked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_linked_external_account_never_opens_the_owner_session() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    assert_eq!(
        owner.oauth("/auth/start/github", "github", "olena").await,
        "/?linked=1"
    );
    let accounts = owner.get("/api/v1/me/accounts").await.1;
    assert_eq!(accounts["accounts"][0]["provider"], "github");
    let stranger = Browser::new(&h.base);
    assert_eq!(
        stranger
            .oauth("/auth/start/github", "github", "olena")
            .await,
        "/?login_error=owner"
    );
    assert_eq!(stranger.get("/api/v1/me").await.1["viewer"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_data_is_public_but_the_export_is_not() {
    let h = harness().await;
    let owner = owner(&h).await;
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["social_links"] = json!([{"title": "Fediverse", "url": "https://social.example.ua/@olena"}, {"title": "Погане", "url": "javascript:alert(1)"}]);
    settings["next_stream_note"] = json!("У п'ятницю ввечері");
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let guest = Browser::new(&h.base);
    let channel = guest.get("/api/v1/channel").await.1;
    assert_eq!(channel["social_links"].as_array().unwrap().len(), 1);
    assert_eq!(channel["next_stream_note"], "У п'ятницю ввечері");
    assert_eq!(guest.get("/api/v1/admin/offline-export").await.0, 401);
    let export = owner
        .raw(reqwest::Method::GET, "/api/v1/admin/offline-export", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(export.contains("social.example.ua/@olena") && !export.contains("javascript:"));
}

#[tokio::test(flavor = "multi_thread")]
async fn language_rule_hides_russian_but_respects_the_allowlist() {
    let h = harness().await;
    let owner = owner(&h).await;
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["language_filter"]["syrnykcast"] = json!({"kind": "delete"});
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut socket = viewer.socket().await;
    let mut staff = owner.socket().await;

    say(&mut socket, "прывітанне ўсім як справы сёння", None).await;
    expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "прывітанне ўсім як справы сёння"
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut socket, "привет всем как дела сегодня", None).await;
    expect(&mut socket, |frame| frame["t"] == "error").await;

    let entry =
        json!({"platform": "syrnykcast", "platform_user_id": person, "display_name": "Олена"});
    assert_eq!(
        viewer
            .post("/api/v1/mod/language-allowlist", entry.clone())
            .await
            .0,
        403
    );
    assert_eq!(
        owner.post("/api/v1/mod/language-allowlist", entry).await.0,
        200
    );
    say(&mut socket, "привет всем как дела сегодня", None).await;
    expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "привет всем как дела сегодня"
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn emoji_uploads_are_checked_and_strangers_are_stopped_early() {
    let h = harness().await;
    let owner = owner(&h).await;
    let stranger = Browser::new(&h.base);
    // The server answers before reading the body, so the client may also see a closed connection.
    let attempt = stranger
        .client
        .post(format!("{}/api/v1/admin/emotes/syrnyk", h.base))
        .header("Origin", &h.base)
        .body(vec![0_u8; 2 * 1024 * 1024])
        .send()
        .await;
    match attempt {
        Ok(response) => assert_eq!(response.status(), 401),
        Err(error) => assert!(error.is_request(), "{error}"),
    }
    assert_eq!(stranger.get("/api/v1/emotes").await.1["emotes"], json!([]));
    let upload = |query: &str, body: Vec<u8>| {
        owner
            .client
            .post(format!(
                "{}/api/v1/admin/emotes/syrnyk?mode={query}",
                h.base
            ))
            .header("Origin", &h.base)
            .header("Cookie", owner.cookie_header())
            .body(body)
            .send()
    };
    let wrong = upload("manual", b"<svg></svg>".to_vec()).await.unwrap();
    assert_eq!(wrong.status(), 400);
    let oversized = png_file(3840, 2160);
    let response = upload("manual", oversized).await.unwrap();
    assert_eq!(response.status(), 400);
    assert!(response.text().await.unwrap().contains("112"));
    let small = png_file(64, 64);
    assert_eq!(upload("manual", small).await.unwrap().status(), 200);
    let emotes = stranger.get("/api/v1/emotes").await.1;
    assert_eq!(emotes["emotes"][0]["name"], "syrnyk");
    assert_eq!(emotes["emotes"][0]["category"], "");
    assert_eq!(emotes["limits"]["width"], 112);

    // Categories: a stranger cannot sort, the owner can, and order is kept.
    let move_body = json!({"names": ["syrnyk"], "category": "Friends"});
    assert_eq!(
        stranger
            .put("/api/v1/admin/emote-category", move_body.clone())
            .await
            .0,
        401
    );
    assert_eq!(
        owner.put("/api/v1/admin/emote-category", move_body).await.0,
        200
    );
    let order = json!({"categories": ["Ігри", "Friends", " ", "friends"]});
    let (status, saved) = owner.put("/api/v1/admin/emote-categories", order).await;
    assert_eq!(
        (status, &saved["categories"]),
        (200, &json!(["Ігри", "Friends"])),
        "blank and repeated names are dropped"
    );
    let emotes = stranger.get("/api/v1/emotes").await.1;
    assert_eq!(emotes["categories"], json!(["Ігри", "Friends"]));
    assert_eq!(emotes["emotes"][0]["category"], "Friends");
    let too_long = json!({"names": ["syrnyk"], "category": "x".repeat(41)});
    assert_eq!(
        owner.put("/api/v1/admin/emote-category", too_long).await.0,
        400
    );
    owner
        .put(
            "/api/v1/admin/emote-categories",
            json!({"categories": ["Ігри"]}),
        )
        .await;
    assert_eq!(
        stranger.get("/api/v1/emotes").await.1["emotes"][0]["category"],
        "",
        "removing a category frees its emoji"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn staff_cannot_reach_the_owner_through_a_platform_account_or_read_deleted_text() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    configure_provider(&owner, "twitch").await;
    assert_eq!(
        owner.oauth("/auth/start/twitch", "twitch", "viewer").await,
        "/?linked=1"
    );
    let moderator = Browser::new(&h.base);
    moderator
        .oauth("/auth/start/github", "github", "olena")
        .await;
    let moderator_id = moderator.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _) = owner
        .put(
            &format!("/api/v1/admin/people/{moderator_id}"),
            json!({"roles": ["moderator"], "filter_exempt": false}),
        )
        .await;
    assert_eq!(status, 200);
    let via_twitch = json!({"target": {"type": "account", "platform": "twitch", "platform_user_id": "777", "display_name": "x"}, "kind": "ban"});
    assert_eq!(
        moderator.post("/api/v1/mod/sanctions", via_twitch).await.0,
        400
    );
    let owner_id = owner.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let via_site = json!({"target": {"type": "account", "platform": "syrnykcast", "platform_user_id": owner_id, "display_name": "x"}, "kind": "ban"});
    assert_eq!(
        moderator.post("/api/v1/mod/sanctions", via_site).await.0,
        400
    );

    let mut staff = owner.socket().await;
    let mut socket = moderator.socket().await;
    say(&mut socket, "таємний текст", None).await;
    let original = expect(&mut staff, |frame| frame["t"] == "message").await;
    let id = original["message"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        owner
            .raw(
                reqwest::Method::DELETE,
                &format!("/api/v1/mod/messages/{id}"),
                None
            )
            .await
            .status(),
        200
    );
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut socket, "відповідь на видалене", Some(&id)).await;
    let reply = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "відповідь на видалене"
    })
    .await;
    assert_eq!(
        reply["message"]["reply"],
        Value::Null,
        "deleted text must not return through a reply"
    );
}

fn secret_bytes(text: &str) -> Vec<u8> {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut out, mut buffer, mut bits) = (Vec::new(), 0_u32, 0_u32);
    for letter in text.chars() {
        buffer = (buffer << 5) | u32::try_from(ALPHABET.find(letter).unwrap()).unwrap();
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 255) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    out
}

fn current_code(secret: &[u8], offset: i64) -> String {
    let step = syrnykcast::security::step_at(syrnyk_bridge_now()) + offset;
    syrnykcast::security::code_for_step(secret, step).unwrap()
}

fn syrnyk_bridge_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

async fn enable_two_factor(owner: &Browser) -> (Vec<u8>, Vec<String>) {
    let started = owner
        .post("/api/v1/admin/security/totp/start", json!({}))
        .await
        .1;
    let secret = secret_bytes(started["secret"].as_str().unwrap());
    assert!(
        started["uri"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://totp/")
    );
    assert_eq!(
        owner
            .post(
                "/api/v1/admin/security/totp/confirm",
                json!({"code": "000000x"})
            )
            .await
            .0,
        400
    );
    let (status, done) = owner
        .post(
            "/api/v1/admin/security/totp/confirm",
            json!({"code": current_code(&secret, -1)}),
        )
        .await;
    assert_eq!(status, 200, "{done}");
    let codes = done["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|code| code.as_str().unwrap().to_owned())
        .collect();
    (secret, codes)
}

#[tokio::test(flavor = "multi_thread")]
async fn owner_sign_in_requires_a_fresh_second_factor() {
    let h = harness().await;
    let owner = owner(&h).await;
    let (secret, recovery) = enable_two_factor(&owner).await;
    assert_eq!(recovery.len(), 10);
    let password = "дуже довгий пароль";

    let without = Browser::new(&h.base);
    let (status, body) = without
        .post("/api/v1/login", json!({"password": password}))
        .await;
    assert_eq!((status, body["need_code"].as_bool()), (401, Some(true)));
    assert_eq!(without.get("/api/v1/admin/overview").await.0, 401);

    let wrong_password = Browser::new(&h.base);
    let (status, body) = wrong_password
        .post(
            "/api/v1/login",
            json!({"password": "неправильний пароль", "code": current_code(&secret, 0)}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(
        body.get("need_code").is_none(),
        "a wrong password reveals nothing about the second factor"
    );

    let good = Browser::new(&h.base);
    let code = current_code(&secret, 0);
    assert_eq!(
        good.post("/api/v1/login", json!({"password": password, "code": code}))
            .await
            .0,
        200
    );
    assert_eq!(good.get("/api/v1/admin/overview").await.0, 200);
    let replay = Browser::new(&h.base);
    assert_eq!(
        replay
            .post("/api/v1/login", json!({"password": password, "code": code}))
            .await
            .0,
        401,
        "a code works once"
    );

    let by_recovery = Browser::new(&h.base);
    assert_eq!(
        by_recovery
            .post(
                "/api/v1/login",
                json!({"password": password, "code": recovery[0]})
            )
            .await
            .0,
        200
    );
    assert_eq!(
        syrnykcast::security::verify_login(&h.app, &recovery[0])
            .await
            .unwrap(),
        syrnykcast::security::LoginCheck::Wrong,
        "a recovery code works once"
    );
    assert_eq!(
        by_recovery.get("/api/v1/admin/security").await.1["recovery_left"],
        9
    );
}

const PUBLIC_SITE: &str = "https://stream.example.ua";
const OWNER_PASSWORD: &str = "дуже довгий пароль";

fn public_browser(h: &Harness) -> Browser {
    let mut browser = Browser::new(&h.base);
    browser.origin = PUBLIC_SITE.into();
    browser
}

/// В-753: a site that starts at another address lists the services it uses that know the old one.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_address_lists_what_still_knows_the_old_one() {
    const PATH: &str = "/api/v1/admin/address-change";
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let owner = Browser::new(&h.local);
    let setup = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});
    assert_eq!(owner.post("/api/v1/setup", setup).await.0, 200);
    configure_provider(&owner, "twitch").await;
    let token = json!({"token": "00000000-0000-4000-8000-000000000000"});
    assert_eq!(owner.put("/api/v1/admin/kofi", token).await.0, 200);

    // The first start only remembers the address.
    assert_eq!(owner.get(PATH).await.1["change"], Value::Null);
    let summary = owner.get("/api/v1/admin/summary").await.1;
    assert_eq!(summary["address_changed"], false);

    // As if the last start had been at another domain.
    let old = "https://old.example.ua";
    h.app.save_setting("site_address", &old).await.unwrap();
    syrnykcast::address_change::note(&h.app).await.unwrap();
    let summary = owner.get("/api/v1/admin/summary").await.1;
    assert_eq!(summary["address_changed"], true);
    let change = owner.get(PATH).await.1["change"].clone();
    assert_eq!(
        (&change["from"], &change["to"]),
        (&json!(old), &json!(PUBLIC_SITE))
    );
    let places: Vec<(&str, &str)> = change["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["id"].as_str().unwrap(),
                item["address"].as_str().unwrap(),
            )
        })
        .collect();
    // Only what this site uses: no GitHub, no Donatello, no programs, no other sites.
    assert_eq!(
        places,
        [
            (
                "sign-in-twitch",
                "https://stream.example.ua/auth/callback/twitch"
            ),
            (
                "webhook-kofi",
                "https://stream.example.ua/api/v1/kofi/webhook"
            ),
            ("obs", "https://stream.example.ua/whip"),
            ("overlays", "https://stream.example.ua/scene"),
        ]
    );

    // A tick stays over a restart; an unknown name changes nothing.
    let (status, ticked) = owner.post(PATH, json!({"id": "obs", "done": true})).await;
    assert_eq!(
        (status, &ticked["change"]["items"][2]["done"]),
        (200, &json!(true))
    );
    let unknown = json!({"id": "no-such-place", "done": true});
    assert_eq!(owner.post(PATH, unknown).await.1, ticked);
    syrnykcast::address_change::note(&h.app).await.unwrap();
    assert_eq!(owner.get(PATH).await.1, ticked);

    assert_eq!(public_browser(&h).get(PATH).await.0, 401);
    let check = format!("{PATH}/check");
    assert_eq!(public_browser(&h).post(&check, json!({})).await.0, 401);
    let closed = owner.raw(reqwest::Method::DELETE, PATH, None).await;
    assert_eq!(closed.status(), 200);
    assert_eq!(owner.get(PATH).await.1["change"], Value::Null);
    // Nothing to check without a change, and nobody is asked.
    assert_eq!(owner.post(&check, json!({})).await.1["reach"], Value::Null);
}

/// After a change of the address the site asks who answers there, and knows itself from another server.
#[tokio::test(flavor = "multi_thread")]
async fn a_site_knows_itself_behind_its_address() {
    use syrnykcast::address_change::{Answer, ask};
    let h = harness().await;
    let client = reqwest::Client::new();
    let who = async |origin: &str| ask(&client, &url::Url::parse(origin).unwrap()).await;
    assert_eq!(who(&h.base).await, Answer::Here);
    assert_eq!(who(&h.mock_base).await, Answer::Elsewhere);
    // The old domain in the web server of the site: it sends people on to the new one.
    let to = h.base.clone();
    let old = Router::new().fallback(move |uri: axum::http::Uri| {
        let to = format!("{to}{uri}");
        async move { axum::response::Redirect::permanent(&to) }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let serving = tokio::spawn(async move { axum::serve(listener, old).await });
    assert_eq!(who(&format!("http://{address}")).await, Answer::Here);
    serving.abort();
    let _ = serving.await;
    // A client of its own: the first one may still hold a connection that outlived the listener.
    let gone = url::Url::parse(&format!("http://{address}")).unwrap();
    assert_eq!(ask(&reqwest::Client::new(), &gone).await, Answer::Silent);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_public_site_is_set_up_only_from_this_computer() {
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let setup = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});

    let stranger = public_browser(&h);
    let (status, refused) = stranger.post("/api/v1/setup", setup.clone()).await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
    assert!(
        h.data_dir.join("setup-code").exists(),
        "the code stays unused"
    );
    assert_eq!(stranger.get("/api/v1/me").await.1["setup_needed"], false);
    // Visitors are not even offered the owner's sign-in; on this computer it is there.
    assert_eq!(stranger.get("/api/v1/me").await.1["owner_login"], false);
    assert_eq!(
        Browser::new(&h.local).get("/api/v1/me").await.1["owner_login"],
        true
    );
    let page = stranger
        .raw(reqwest::Method::GET, "/setup", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(!page.contains("id=\"code\""), "the public page has no form");

    let owner = Browser::new(&h.local);
    assert_eq!(owner.get("/api/v1/me").await.1["setup_needed"], true);
    let form = owner
        .raw(reqwest::Method::GET, "/setup", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(form.contains("id=\"code\""), "the local page has the form");
    assert_eq!(owner.post("/api/v1/setup", setup).await.0, 200);
    assert!(owner.cookie_header().starts_with("sc_session="));
    assert_eq!(owner.get("/api/v1/admin/overview").await.0, 200);
    let security = owner.get("/api/v1/admin/security").await.1;
    assert_eq!(
        (&security["local"], &security["must_enroll"]),
        (&json!(true), &json!(false))
    );

    let (status, refused) = stranger
        .post("/api/v1/login", json!({"password": OWNER_PASSWORD}))
        .await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));

    // Even a stolen session cookie gives nothing through the public address.
    let token = owner.cookie_header().replacen("sc_session=", "", 1);
    stranger
        .cookies
        .lock()
        .unwrap()
        .insert("__Host-sc_session".into(), token);
    let (status, refused) = stranger.get("/api/v1/admin/overview").await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
}

#[tokio::test(flavor = "multi_thread")]
async fn remote_owner_access_is_opt_in_and_needs_two_factor() {
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let owner = Browser::new(&h.local);
    let setup = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});
    assert_eq!(owner.post("/api/v1/setup", setup).await.0, 200);
    let enable = json!({"enabled": true});
    assert_eq!(
        owner
            .put("/api/v1/admin/security/remote", enable.clone())
            .await
            .0,
        400
    );

    let (secret, _) = enable_two_factor(&owner).await;
    assert_eq!(
        owner
            .put("/api/v1/admin/security/remote", enable.clone())
            .await
            .0,
        200
    );

    let remote = public_browser(&h);
    let login = json!({"password": OWNER_PASSWORD, "code": current_code(&secret, 0)});
    assert_eq!(remote.post("/api/v1/login", login).await.0, 200);
    assert_eq!(remote.get("/api/v1/admin/overview").await.0, 200);

    // The general settings form cannot change this switch.
    let mut settings = remote.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["owner_remote_access"] = json!(false);
    assert_eq!(remote.put("/api/v1/admin/settings", settings).await.0, 200);
    assert_eq!(
        remote.get("/api/v1/admin/security").await.1["remote_access"],
        true
    );

    assert_eq!(
        remote.put("/api/v1/admin/security/remote", enable).await.0,
        403
    );
    let close = json!({"enabled": false});
    assert_eq!(
        remote.put("/api/v1/admin/security/remote", close).await.0,
        200
    );
    let (status, refused) = remote.get("/api/v1/admin/overview").await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
    assert_eq!(
        owner.get("/api/v1/admin/overview").await.0,
        401,
        "other browsers sign in again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_can_limit_internet_sign_in_to_listed_addresses() {
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let owner = Browser::new(&h.local);
    let setup = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});
    assert_eq!(owner.post("/api/v1/setup", setup).await.0, 200);
    let (secret, _) = enable_two_factor(&owner).await;
    let enable = json!({"enabled": true});
    assert_eq!(
        owner.put("/api/v1/admin/security/remote", enable).await.0,
        200
    );

    let elsewhere = json!({"networks": ["192.0.2.0/24", ""]});
    let (status, saved) = owner
        .put("/api/v1/admin/security/networks", elsewhere)
        .await;
    assert_eq!(
        (status, saved["networks"].clone()),
        (200, json!(["192.0.2.0/24"]))
    );
    let remote = public_browser(&h);
    let login = json!({"password": OWNER_PASSWORD, "code": current_code(&secret, 0)});
    let (status, refused) = remote.post("/api/v1/login", login).await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
    let log = owner.get("/api/v1/mod/audit").await.1.to_string();
    assert!(
        log.contains("owner_networks_changed") && !log.contains("192.0.2"),
        "{log}"
    );

    let wrong = json!({"networks": ["не адреса"]});
    assert_eq!(
        owner.put("/api/v1/admin/security/networks", wrong).await.0,
        400
    );
    let here = json!({"networks": ["127.0.0.1"]});
    let (status, saved) = owner.put("/api/v1/admin/security/networks", here).await;
    assert_eq!(
        (status, saved["networks"].clone()),
        (200, json!(["127.0.0.1/32"]))
    );
    let login = json!({"password": OWNER_PASSWORD, "code": current_code(&secret, 0)});
    assert_eq!(remote.post("/api/v1/login", login).await.0, 200);
    assert_eq!(remote.get("/api/v1/admin/overview").await.0, 200);

    // Only the server itself changes the list, so a stolen session cannot widen it.
    let any = json!({"networks": []});
    let (status, refused) = remote
        .put("/api/v1/admin/security/networks", any.clone())
        .await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
    let mut settings = remote.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["owner_networks"] = json!([]);
    assert_eq!(remote.put("/api/v1/admin/settings", settings).await.0, 200);
    assert_eq!(
        owner.get("/api/v1/admin/security").await.1["networks"],
        json!(["127.0.0.1/32"])
    );
    assert_eq!(
        owner.put("/api/v1/admin/security/networks", any).await.0,
        200
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_local_door_accepts_only_this_computer() {
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let client = reqwest::Client::new();
    let setup = format!("{}/setup", h.local);
    let foreign = client
        .get(&setup)
        .header("Host", "stream.example.ua")
        .send()
        .await
        .unwrap();
    assert_eq!(
        foreign.status(),
        403,
        "a rebound or proxied name is refused"
    );
    let page = client.get(&setup).send().await.unwrap();
    assert_eq!(page.status(), 200);
    assert!(!page.headers().contains_key("strict-transport-security"));

    let mut other_site = Browser::new(&h.local);
    other_site.origin = "https://evil.example".into();
    let body = json!({"code": "x", "display_name": "Зловмисник", "password": OWNER_PASSWORD});
    assert_eq!(other_site.post("/api/v1/setup", body).await.0, 403);

    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let body = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});
    let response = Browser::new(&h.local)
        .raw(reqwest::Method::POST, "/api/v1/setup", Some(body))
        .await;
    assert_eq!(response.status(), 200);
    let cookie = response.headers()["set-cookie"].to_str().unwrap();
    assert!(
        cookie.contains("SameSite=Strict") && !cookie.contains("Secure"),
        "{cookie}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_public_site_stays_locked_until_two_factor_is_on() {
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let owner = Browser::new(&h.local);
    let body = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});
    assert_eq!(owner.post("/api/v1/setup", body).await.0, 200);
    let (secret, _) = enable_two_factor(&owner).await;
    let enable = json!({"enabled": true});
    assert_eq!(
        owner.put("/api/v1/admin/security/remote", enable).await.0,
        200
    );
    let disable = json!({"password": OWNER_PASSWORD, "code": current_code(&secret, 0)});
    assert_eq!(
        owner
            .post("/api/v1/admin/security/totp/disable", disable)
            .await
            .0,
        200
    );
    assert_eq!(
        owner.get("/api/v1/admin/security").await.1["remote_access"],
        false,
        "remote sign-in ends together with the second factor"
    );
    enable_two_factor(&owner).await;
    assert_eq!(owner.get("/api/v1/admin/overview").await.0, 200);

    let (status, reminder) = owner
        .post(
            "/api/v1/admin/security/github-token",
            json!({"token": "github_pat_11ABCDEFG0abcdefghijkl"}),
        )
        .await;
    assert_eq!(status, 200, "{reminder}");
    assert_eq!(reminder["level"], "ok");
    let stored = owner.get("/api/v1/admin/security").await.1;
    assert!(
        !stored.to_string().contains("github_pat"),
        "the token must not be kept"
    );
    assert_eq!(stored["github"]["login"], "user3");
}

#[tokio::test(flavor = "multi_thread")]
async fn password_and_second_factor_change_only_on_this_computer() {
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let owner = Browser::new(&h.local);
    let setup = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});
    assert_eq!(owner.post("/api/v1/setup", setup).await.0, 200);
    let (secret, recovery) = enable_two_factor(&owner).await;
    let enable = json!({"enabled": true});
    assert_eq!(
        owner.put("/api/v1/admin/security/remote", enable).await.0,
        200
    );

    let remote = public_browser(&h);
    let login = json!({"password": OWNER_PASSWORD, "code": current_code(&secret, 0)});
    assert_eq!(remote.post("/api/v1/login", login).await.0, 200);
    assert_eq!(remote.get("/api/v1/admin/overview").await.0, 200);
    let new_password = "інший дуже довгий пароль";
    let change = json!({"current_password": OWNER_PASSWORD, "new_password": new_password, "code": recovery[0]});
    let (status, refused) = remote
        .post("/api/v1/admin/security/password", change.clone())
        .await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
    let disable = json!({"password": OWNER_PASSWORD, "code": recovery[0]});
    let (status, refused) = remote
        .post("/api/v1/admin/security/totp/disable", disable)
        .await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
    let (status, refused) = remote
        .post("/api/v1/admin/security/totp/start", json!({}))
        .await;
    assert_eq!((status, refused["local_only"].as_bool()), (403, Some(true)));
    let state = remote.get("/api/v1/admin/security").await.1;
    assert_eq!(
        (&state["enabled"], &state["recovery_left"]),
        (&json!(true), &json!(10)),
        "nothing was changed or spent from the public address"
    );

    let short = json!({"current_password": OWNER_PASSWORD, "new_password": "короткий", "code": recovery[0]});
    assert_eq!(
        owner.post("/api/v1/admin/security/password", short).await.0,
        400
    );
    let wrong = json!({"current_password": "не той пароль", "new_password": new_password, "code": recovery[0]});
    assert_eq!(
        owner.post("/api/v1/admin/security/password", wrong).await.0,
        400
    );
    let without_code = json!({"current_password": OWNER_PASSWORD, "new_password": new_password});
    assert_eq!(
        owner
            .post("/api/v1/admin/security/password", without_code)
            .await
            .0,
        400
    );
    let (status, body) = owner.post("/api/v1/admin/security/password", change).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        owner.get("/api/v1/admin/overview").await.0,
        200,
        "this browser stays signed in"
    );
    assert_eq!(
        remote.get("/api/v1/admin/overview").await.0,
        401,
        "other browsers must sign in again"
    );

    let old = json!({"password": OWNER_PASSWORD, "code": recovery[1]});
    assert_eq!(
        Browser::new(&h.local).post("/api/v1/login", old).await.0,
        400
    );
    let fresh = json!({"password": new_password, "code": recovery[1]});
    let again = Browser::new(&h.local);
    assert_eq!(again.post("/api/v1/login", fresh).await.0, 200);
    assert_eq!(again.get("/api/v1/admin/overview").await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_look_is_served_checked_and_optional_for_viewers() {
    let h = harness().await;
    let owner = owner(&h).await;
    let viewer = Browser::new(&h.base);
    let text = |path: &'static str| {
        let viewer = Browser::new(&h.base);
        async move {
            viewer
                .raw(reqwest::Method::GET, path, None)
                .await
                .text()
                .await
                .unwrap()
        }
    };

    let theme = text("/theme.css").await;
    assert!(theme.contains(":root[data-theme=\"streamer\"]"), "{theme}");
    assert!(
        theme.contains("--accent: #ffc339;"),
        "a new site starts in the theme of the artist's badges (В-780)"
    );
    let themes = text("/themes.css").await;
    assert!(
        themes.contains(":root[data-theme=\"papir\"]")
            && themes.contains(":root[data-theme=\"auto\"]")
    );
    let (status, look) = viewer.get("/api/v1/look").await;
    assert_eq!(status, 200);
    assert!(look["presets"].as_array().unwrap().len() >= 20);
    assert_eq!(
        (
            &look["channel"]["theme"],
            &look["channel"]["tokens"]["accent"]
        ),
        (&json!("chornytsia"), &json!("#ffc339"))
    );
    let page = text("/").await;
    assert!(page.contains("data-theme=\"streamer\"") && page.contains("/assets/look.js"));
    assert!(
        page.contains("content=\"#22170d\""),
        "the browser bar follows the theme"
    );

    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["theme"] = json!("lis");
    settings["palette"] = json!({
        "light": false, "bg": "#101010", "panel": "#202020", "raised": "#303030", "line": "#404040",
        "text": "#FAFAFA", "muted": "#c0c0c0", "accent": "#ff00aa", "danger": "#ff6b6b", "ok": "#4fd18b", "live": "#eb0400"
    });
    settings["layout"] =
        json!({"font": "serif", "text_scale": 500, "chat_side": "left", "radius": 6});
    settings["custom_css"] = json!(".topbar { outline: 1px solid red; }");
    // Badges of the site's chat placed in the constructor (В-705): kept inside their ranges, and a
    // name that is not a badge is refused rather than written into the style sheet.
    settings["own_look"]["marks"] =
        json!({"owner": {"dx": 900, "dy": -50, "scale": 150}, "vip": {"scale": 100}});
    let mut unknown_mark = settings.clone();
    unknown_mark["own_look"]["marks"] = json!({"x} body{display:none": {"dx": 1}});
    let (status, _) = owner.put("/api/v1/admin/settings", unknown_mark).await;
    assert!(matches!(status, 400 | 422), "{status}");
    let (status, body) = owner.put("/api/v1/admin/settings", settings.clone()).await;
    assert_eq!(status, 200, "{body}");
    let theme = text("/theme.css").await;
    for expected in [
        "--accent: #ff00aa;",
        "--text: #fafafa;",
        "--ui-scale: 1.6;",
        "--radius: 6px;",
        "ui-serif",
        "> .badge.owner { transform: translate(calc(var(--cap-h, var(--cap-default)) * 1), calc(var(--cap-h, var(--cap-default)) * -0.5)) rotate(0deg) scale(1.5); }",
    ] {
        assert!(theme.contains(expected), "{expected} in {theme}");
    }
    assert!(
        !theme.contains("outline"),
        "the custom CSS lives in its own file"
    );
    assert!(!theme.contains(".badge.vip"), "{theme}");
    assert!(
        text("/").await.contains("data-chat=\"left\""),
        "the chosen chat position reaches the page"
    );
    assert!(text("/custom.css").await.contains("outline: 1px solid red"));
    let look = viewer.get("/api/v1/look").await.1;
    assert_eq!(
        (
            &look["channel"]["custom_colours"],
            &look["channel"]["layout"]["text_scale"],
            &look["channel"]["has_custom_css"]
        ),
        (&json!(true), &json!(160), &json!(true))
    );
    let manifest = text("/manifest.webmanifest").await;
    assert!(
        manifest.contains("\"theme_color\":\"#202020\""),
        "{manifest}"
    );
    let manifest: Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(
        (&manifest["id"], &manifest["scope"]),
        (&json!("/"), &json!("/"))
    );
    assert!(["uk", "en"].contains(&manifest["lang"].as_str().unwrap()));

    // Nothing but a colour can reach the generated CSS.
    let mut forged = settings.clone();
    forged["palette"]["accent"] = json!("red;} body { display: none");
    assert_eq!(owner.put("/api/v1/admin/settings", forged).await.0, 422);
    let mut forged = settings.clone();
    forged["layout"]["font"] = json!("\"Comic\"; } *{");
    assert_eq!(owner.put("/api/v1/admin/settings", forged).await.0, 422);
    assert!(text("/theme.css").await.contains("--accent: #ff00aa;"));

    let mut reset = settings;
    reset["theme"] = json!("../../etc");
    reset["palette"] = Value::Null;
    assert_eq!(owner.put("/api/v1/admin/settings", reset).await.0, 200);
    let look = viewer.get("/api/v1/look").await.1;
    assert_eq!(
        (
            &look["channel"]["theme"],
            &look["channel"]["custom_colours"]
        ),
        (&json!("chornytsia"), &json!(false))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_offers_viewer_designs_on_the_site() {
    let h = harness().await;
    let owner = owner(&h).await;
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["design_gallery"] = json!([
        {"name": "Нічний", "code": "https://stream.example.ua/#design=eyJzeXJueWtjYXN0X2Rlc2lnbiI6MX0"},
        {"name": "Зламаний", "code": "<img src=x>"},
        {"name": "", "code": "eyJhIjoxfQ"}
    ]);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let look = Browser::new(&h.base).get("/api/v1/look").await.1;
    assert_eq!(
        look["designs"],
        json!([{"name": "Нічний", "code": "eyJzeXJueWtjYXN0X2Rlc2lnbiI6MX0"}])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn viewers_offer_designs_and_the_streamer_decides() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let (viewer, _) = signed_in_viewer(&h, "taras").await;
    let offer = |name: &str, code: &str| json!({"name": name, "code": code});

    let url = "/api/v1/me/design-suggestions";
    assert_eq!(
        Browser::new(&h.base)
            .post(url, offer("Ніч", "eyJhIjoxfQ"))
            .await
            .0,
        401
    );
    let outcome = |answer: (u16, Value)| answer.1["outcome"].as_str().unwrap().to_owned();
    assert_eq!(
        outcome(olena.post(url, offer("Ніч", "eyJhIjoxfQ")).await),
        "queued"
    );
    assert_eq!(
        outcome(viewer.post(url, offer("Копія", "eyJhIjoxfQ")).await),
        "already_there"
    );
    assert_eq!(
        outcome(olena.post(url, offer("Скрипт", "<b>")).await),
        "unusable"
    );
    for code in ["eyJiIjoyfQ", "eyJjIjozfQ"] {
        assert_eq!(outcome(olena.post(url, offer("Ще", code)).await), "queued");
    }
    assert_eq!(
        outcome(olena.post(url, offer("Забагато", "eyJkIjo0fQ")).await),
        "too_many"
    );

    // Viewers do not see the queue, and nothing reaches the gallery before the streamer's choice.
    assert_eq!(viewer.get("/api/v1/admin/design-suggestions").await.0, 403);
    assert_eq!(
        Browser::new(&h.base).get("/api/v1/look").await.1["designs"],
        json!([])
    );
    let queue = owner.get("/api/v1/admin/design-suggestions").await.1;
    let waiting = queue["waiting"].as_array().unwrap();
    assert_eq!(waiting.len(), 3, "{queue}");
    assert_eq!(waiting[0]["name"], "Ніч");
    let first = waiting[0]["id"].as_i64().unwrap();
    let second = waiting[1]["id"].as_i64().unwrap();
    let decide = |id: i64| format!("/api/v1/admin/design-suggestions/{id}");
    let (status, added) = owner.post(&decide(first), json!({"add": true})).await;
    assert_eq!(status, 200, "{added}");
    assert_eq!(
        added["gallery"],
        json!([{"name": "Ніч", "code": "eyJhIjoxfQ"}])
    );
    assert_eq!(
        owner.post(&decide(second), json!({"add": false})).await.0,
        200
    );
    assert_eq!(
        owner.post(&decide(second), json!({"add": false})).await.0,
        404
    );
    assert_eq!(
        Browser::new(&h.base).get("/api/v1/look").await.1["designs"],
        json!([{"name": "Ніч", "code": "eyJhIjoxfQ"}])
    );
    assert_eq!(
        owner.get("/api/v1/admin/design-suggestions").await.1["waiting"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn moderators_use_chat_commands_like_on_twitch() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let (taras, _) = signed_in_viewer(&h, "taras").await;
    let name = olena.get("/api/v1/me").await.1["viewer"]["display_name"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut staff = owner.socket().await;
    async fn command(socket: &mut Socket, text: String) -> Value {
        let frame = json!({"t": "send", "text": text}).to_string();
        socket.send(Message::Text(frame.into())).await.unwrap();
        expect(socket, |frame| {
            frame["t"] == "notice" || frame["t"] == "error"
        })
        .await
    }

    // Nobody of that name wrote yet: nothing happens, and the command never reaches the chat.
    let answer = command(&mut staff, format!("/ban {name}")).await;
    assert_eq!(answer["t"], "error", "{answer}");
    assert_eq!(try_to_write(&olena, "привіт").await, "");

    let answer = command(&mut staff, format!("/timeout @{name} 10m флуд")).await;
    assert_eq!(answer["t"], "notice", "{answer}");
    assert!(
        !try_to_write(&olena, "ще раз").await.is_empty(),
        "a timeout keeps her quiet"
    );
    let sanctions = owner.get("/api/v1/mod/sanctions").await.1.to_string();
    assert!(
        sanctions.contains("флуд") && sanctions.contains("timeout"),
        "{sanctions}"
    );
    assert_eq!(
        command(&mut staff, format!("/unban {name}")).await["t"],
        "notice"
    );
    assert_eq!(try_to_write(&olena, "дякую").await, "");

    // Roles: the owner makes her a moderator; a viewer without the right gets a refusal.
    assert_eq!(
        command(&mut staff, format!("/mod {name}")).await["t"],
        "notice"
    );
    let me = olena.get("/api/v1/me").await.1;
    assert!(
        me["viewer"]["roles"].to_string().contains("moderator"),
        "{me}"
    );
    let mut viewer = taras.socket().await;
    let refused = command(&mut viewer, format!("/ban {name}")).await;
    assert_eq!(refused["t"], "error", "{refused}");
    assert_eq!(
        command(&mut staff, format!("/unmod {name}")).await["t"],
        "notice"
    );
    let history = owner.get("/api/v1/chat/history").await.1.to_string();
    assert!(
        !history.contains("/ban") && !history.contains("/mod"),
        "{history}"
    );

    // The site's own chat: slow mode and clearing.
    assert_eq!(command(&mut staff, "/slow 20".into()).await["t"], "notice");
    let settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    assert_eq!(settings["slow_mode_seconds"], 20);
    assert_eq!(command(&mut staff, "/slowoff".into()).await["t"], "notice");
    assert_eq!(command(&mut viewer, "/clear".into()).await["t"], "error");
    assert_eq!(command(&mut staff, "/clear".into()).await["t"], "notice");
}

/// The event stream of a program such as RustTheater: no cookies, no `Origin`, only the token.
async fn app_socket(base: &str, secret: &str) -> Socket {
    let url = format!("{}/api/v1/app/events", base.replacen("http", "ws", 1));
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Authorization", format!("Bearer {secret}").parse().unwrap());
    tokio_tungstenite::connect_async(request).await.unwrap().0
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_asks_for_a_clip_in_the_chat_and_only_they_hear_back() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let mut socket = olena.socket().await;
    let mut watcher = owner.socket().await;
    async fn ask(socket: &mut Socket, text: &str) -> Value {
        say(socket, text, None).await;
        expect(socket, |frame| {
            ["error", "notice", "clip_started"].contains(&frame["t"].as_str().unwrap_or_default())
        })
        .await
    }

    // A wrong length gets the usage; with nothing on air there is nothing to cut.
    let answer = ask(&mut socket, "!кліп 99").await;
    assert_eq!(answer["t"], "error", "{answer}");
    assert!(
        answer["message"].as_str().unwrap().contains("!кліп 45"),
        "{answer}"
    );
    let answer = ask(&mut socket, "!clip").await;
    assert_eq!(answer["t"], "error", "{answer}");
    assert!(
        answer["message"].as_str().unwrap().contains("етер не йде"),
        "{answer}"
    );

    // The command itself never reaches the chat: the next message others see is the ordinary one.
    say_after_pause(&mut socket, "привіт").await;
    let next = expect(&mut watcher, |frame| frame["t"] == "message").await;
    assert_eq!(next["message"]["text"], "привіт", "{next}");
}

#[tokio::test(flavor = "multi_thread")]
async fn rewards_are_redeemed_queued_and_refunded_through_the_program_api() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;

    // The owner makes a token for the OBS plugin. It is shown once and never listed again.
    let (status, made) = owner
        .post(
            "/api/v1/admin/app-tokens",
            json!({"name": "RustTheater у OBS"}),
        )
        .await;
    assert_eq!(status, 200, "{made}");
    let secret = made["secret"].as_str().unwrap().to_owned();
    assert!(secret.starts_with("sca_") && secret.len() > 40);
    let listed = owner.get("/api/v1/admin/app-tokens").await.1;
    assert_eq!(listed[0]["name"], "RustTheater у OBS");
    assert!(!listed.to_string().contains(&secret));

    // A program has no cookies and sends no Origin; only the token opens its routes.
    let program = reqwest::Client::new();
    let url = |path: &str| format!("{}{path}", h.base);
    let who = program
        .get(url("/api/v1/app/whoami"))
        .bearer_auth(&secret)
        .send()
        .await
        .unwrap();
    assert_eq!(who.status(), 200);
    assert_eq!(
        who.json::<Value>().await.unwrap()["token_name"],
        "RustTheater у OBS"
    );
    let anonymous = program.get(url("/api/v1/app/whoami")).send().await.unwrap();
    assert_eq!(anonymous.status(), 401);
    let wrong = program
        .get(url("/api/v1/app/whoami"))
        .bearer_auth("sca_wrong")
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 401);
    // The owner's session cookie does not open the program routes either.
    assert_eq!(owner.get("/api/v1/app/rewards").await.0, 401);

    let mut events = app_socket(&h.base, &secret).await;
    expect(&mut events, |frame| frame["t"] == "hello").await;

    let created = program
        .post(url("/api/v1/app/rewards"))
        .bearer_auth(&secret)
        .json(&json!({"title": "Заморозити стрімера", "prompt": "На 30 секунд", "cost": 50, "source_ref": "twitch:abc-1"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), 200);
    let created: Value = created.json().await.unwrap();
    let reward_id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["source_ref"], "twitch:abc-1");
    expect(&mut events, |frame| frame["t"] == "rewards_changed").await;
    // Titles are unique regardless of letter case, as on Twitch.
    let duplicate = program
        .post(url("/api/v1/app/rewards"))
        .bearer_auth(&secret)
        .json(&json!({"title": "заморозити  СТРІМЕРА", "cost": 5}))
        .send()
        .await
        .unwrap();
    assert_eq!(duplicate.status(), 400);

    // Without enough points the viewer is refused and loses nothing.
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let redeem_path = format!("/api/v1/rewards/{reward_id}/redeem");
    let (status, refused) = viewer.post(&redeem_path, json!({})).await;
    assert_eq!(status, 400, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("Бракує балів"),
        "{refused}"
    );

    syrnykcast::rewards::grant(&h.app, vec![(person.clone(), 120)])
        .await
        .unwrap();
    let menu = viewer.get("/api/v1/rewards").await.1;
    assert_eq!(menu["points"]["balance"], 120);
    assert_eq!(menu["points"]["text"], "120 балів");
    assert_eq!(menu["rewards"][0]["title"], "Заморозити стрімера");
    // Viewers do not see which Twitch reward it mirrors.
    assert!(menu["rewards"][0].get("source_ref").is_none());

    let (status, done) = viewer
        .post(&redeem_path, json!({"input": "  привіт \n стрімере "}))
        .await;
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["points"]["balance"], 70);
    let first = done["redemption"]["id"].as_str().unwrap().to_owned();
    let event = expect(&mut events, |frame| frame["t"] == "redemption").await;
    assert_eq!(event["redemption"]["id"], first);
    assert_eq!(event["redemption"]["reward_id"], reward_id);
    assert_eq!(event["redemption"]["display_name"], "Олена");
    assert_eq!(event["redemption"]["input"], "привіт стрімере");

    // The plugin sees the queue, plays the reward and marks it done; the points stay spent.
    let queue: Value = program
        .get(url("/api/v1/app/redemptions?status=unfulfilled"))
        .bearer_auth(&secret)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(queue.as_array().unwrap().len(), 1);
    let set_status = |id: String, status: &'static str| {
        let request = program
            .put(url(&format!("/api/v1/app/redemptions/{id}")))
            .bearer_auth(&secret)
            .json(&json!({ "status": status }));
        async move { request.send().await.unwrap().status().as_u16() }
    };
    assert_eq!(set_status(first.clone(), "fulfilled").await, 200);
    expect(&mut events, |frame| {
        frame["t"] == "redemption_status" && frame["status"] == "fulfilled"
    })
    .await;
    // A handled redemption cannot be canceled afterwards for a free refund.
    assert_eq!(set_status(first, "canceled").await, 400);
    assert_eq!(viewer.get("/api/v1/points").await.1["balance"], 70);

    // Two quick clicks cannot spend the same points twice: 70 points pay for one reward of 50.
    let (one, two) = tokio::join!(
        viewer.post(&redeem_path, json!({})),
        viewer.post(&redeem_path, json!({}))
    );
    let mut statuses = [one.0, two.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 400], "{} / {}", one.1, two.1);
    assert_eq!(viewer.get("/api/v1/points").await.1["balance"], 20);
    let second = if one.0 == 200 { one.1 } else { two.1 };
    let second = second["redemption"]["id"].as_str().unwrap().to_owned();

    // Canceling returns the points.
    assert_eq!(set_status(second, "canceled").await, 200);
    assert_eq!(viewer.get("/api/v1/points").await.1["balance"], 70);

    // Deleting a reward refunds what is still waiting in the queue.
    assert_eq!(viewer.post(&redeem_path, json!({})).await.0, 200);
    assert_eq!(viewer.get("/api/v1/points").await.1["balance"], 20);
    let removed = program
        .delete(url(&format!("/api/v1/app/rewards/{reward_id}")))
        .bearer_auth(&secret)
        .send()
        .await
        .unwrap();
    assert_eq!(removed.status(), 200);
    assert_eq!(viewer.get("/api/v1/points").await.1["balance"], 70);
    assert_eq!(viewer.post(&redeem_path, json!({})).await.0, 404);

    // A revoked token stops working at once.
    let token_id = listed[0]["id"].as_str().unwrap().to_owned();
    let (status, _) = owner
        .json(
            reqwest::Method::DELETE,
            &format!("/api/v1/admin/app-tokens/{token_id}"),
            None,
        )
        .await;
    assert_eq!(status, 200);
    let after = program
        .get(url("/api/v1/app/rewards"))
        .bearer_auth(&secret)
        .send()
        .await
        .unwrap();
    assert_eq!(after.status(), 401);

    // Points are given out only during a live stream.
    assert_eq!(
        syrnykcast::rewards::accrue_interval(&h.app).await.unwrap(),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_staff_manage_rewards_and_only_the_owner_makes_tokens() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let reward = json!({"title": "Пісня", "cost": 10, "input_required": true});
    assert_eq!(
        viewer.post("/api/v1/admin/rewards", reward.clone()).await.0,
        403
    );
    assert_eq!(
        viewer
            .post("/api/v1/admin/app-tokens", json!({"name": "x"}))
            .await
            .0,
        403
    );
    let (status, made) = owner.post("/api/v1/admin/rewards", reward).await;
    assert_eq!(status, 200, "{made}");
    // A text is required for this reward.
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    syrnykcast::rewards::grant(&h.app, vec![(person, 100)])
        .await
        .unwrap();
    let path = format!("/api/v1/rewards/{}/redeem", made["id"].as_str().unwrap());
    let (status, refused) = viewer.post(&path, json!({"input": "   "})).await;
    assert_eq!(status, 400);
    assert!(
        refused["error"]
            .as_str()
            .unwrap()
            .contains("потребує тексту")
    );
    // Another site cannot make the viewer's browser redeem.
    let mut forged = Browser::new(&h.base);
    forged.cookies = viewer.cookies.clone();
    forged.origin = "https://evil.example".into();
    assert_eq!(forged.post(&path, json!({"input": "x"})).await.0, 403);
    // The queue and the points settings are for staff.
    assert_eq!(viewer.get("/api/v1/admin/redemptions").await.0, 403);
    let (status, points) = owner.get("/api/v1/admin/points").await;
    assert_eq!(status, 200);
    assert_eq!(points["name_many"], "балів");
    let renamed = json!({"enabled": true, "name_one": "сирничок", "name_few": "сирнички", "name_many": "сирничків",
                         "per_interval": 10, "interval_minutes": 5, "chat_bonus": 5, "icon": "cake-variant-outline"});
    assert_eq!(owner.put("/api/v1/admin/points", renamed).await.0, 200);
    assert_eq!(
        viewer.get("/api/v1/points").await.1["text"],
        "100 сирничків"
    );
    // The currency's own icon, and what an hour on stream brings in its own words.
    let menu = viewer.get("/api/v1/rewards").await.1;
    assert_eq!(menu["points"]["icon"], "cake-variant-outline");
    assert_eq!(menu["points"]["per_hour_text"], "120 сирничків");
    assert_eq!(menu["points"]["per_hour_chatting_text"], "180 сирничків");
    // Staff can give points by hand; viewers cannot give themselves any.
    let me = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let grant = json!({"person_id": me, "amount": 25});
    assert_eq!(
        viewer
            .post("/api/v1/admin/points/grant", grant.clone())
            .await
            .0,
        403
    );
    let (status, granted) = owner.post("/api/v1/admin/points/grant", grant).await;
    assert_eq!(status, 200, "{granted}");
    assert_eq!(granted["balance"], 125);
    // The card of a person shows the points and takes some back, never below nothing.
    let card = format!("/api/v1/mod/user?platform=syrnykcast&id={me}");
    assert_eq!(owner.get(&card).await.1["points"], 125);
    for (amount, left) in [(-25, 100), (-1_000, 0), (125, 125)] {
        let change = json!({"person_id": me, "amount": amount});
        let (status, changed) = owner.post("/api/v1/admin/points/grant", change).await;
        assert_eq!(status, 200, "{changed}");
        assert_eq!(changed["balance"], left);
    }
    let zero = json!({"person_id": me, "amount": 0});
    assert_eq!(owner.post("/api/v1/admin/points/grant", zero).await.0, 400);
    let nobody = json!({"person_id": "nobody", "amount": 5});
    assert_eq!(
        owner.post("/api/v1/admin/points/grant", nobody).await.0,
        404
    );
}

const STREAM_FORM: &str = "/api/v1/admin/stream";

fn game_form(game: &str, link: &str) -> Value {
    json!({"title": "Етер", "game": game, "game_url": link})
}

#[tokio::test(flavor = "multi_thread")]
async fn the_game_page_stays_on_the_catalog_site() {
    let h = harness().await;
    let owner = owner(&h).await;
    let viewer = Browser::new(&h.base);

    let search = "/api/v1/admin/games/search?q=no%20man";
    assert_eq!(viewer.get(search).await.0, 401);
    let found = owner.get(search).await.1;
    assert_eq!(found["results"][0]["id"], "s275850");
    assert_eq!(found["results"][0]["status"], "Редагують: 70%");
    assert_eq!(found["catalog"], format!("{}/catalog/ua", h.mock_base));

    // A typed title is enough, in any letter case.
    let (status, saved) = owner.put(STREAM_FORM, game_form("no man's sky", "")).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["game"]["source"], "catalog");
    let public = viewer.get("/api/v1/status").await.1;
    assert_eq!(public["game"], "No Man's Sky");
    assert_eq!(public["game_card"]["status"], "Редагують: 70%");
    assert_eq!(public["game_card"]["alert"], Value::Null);

    // Only a summary is kept here; the browser loads the page from the catalog.
    let card = viewer.get("/api/v1/game").await.1;
    assert_eq!(
        card["embed_url"],
        format!("{}/catalog/ua/embed?g=s275850", h.mock_base)
    );
    assert!(!card.to_string().contains("<section"));
    let stored = syrnykcast::games::load_stored(&h.app).await;
    assert!(stored.is_ok());
    let page = viewer.raw(reqwest::Method::GET, "/", None).await;
    let policy = page.headers()["content-security-policy"].to_str().unwrap();
    let catalog = h.mock_base.as_str();
    assert!(policy.contains(&format!("frame-src {catalog}")), "{policy}");
    let other = viewer.raw(reqwest::Method::GET, "/studio", None).await;
    let policy = other.headers()["content-security-policy"].to_str().unwrap();
    assert!(!policy.contains("frame-src"), "{policy}");

    // The form sent back as it was shown does not ask the catalog again.
    let again = game_form("No Man's Sky", "");
    assert_eq!(owner.put(STREAM_FORM, again).await.0, 200);
    let same = viewer.get("/api/v1/game").await.1;
    assert_eq!(same["updated_at_ms"], card["updated_at_ms"]);

    // A pasted page of the catalog works too.
    assert_eq!(owner.put(STREAM_FORM, game_form("", "")).await.0, 200);
    assert_eq!(viewer.get("/api/v1/game").await.1, Value::Null);
    assert_eq!(viewer.get("/api/v1/status").await.1["game"], "");
    let link = format!("{}/catalog/ua/g/s275850", h.mock_base);
    let (status, saved) = owner.put(STREAM_FORM, game_form(&link, "")).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["game"]["title"], "No Man's Sky");
}

#[tokio::test(flavor = "multi_thread")]
async fn viewers_are_warned_and_offered_nothing_to_buy() {
    let h = harness().await;
    let owner = owner(&h).await;
    let viewer = Browser::new(&h.base);

    let shop = "https://store.steampowered.com/app/1924360/";
    let mut form = game_form("", shop);
    form["game_id"] = json!("s1924360");
    let (status, saved) = owner.put(STREAM_FORM, form).await;
    assert_eq!(status, 200, "{saved}");
    let public = viewer.get("/api/v1/status").await.1;
    assert_eq!(public["game"], "Погана гра");
    assert_eq!(public["game_card"]["alert"], "hostile");
    assert_eq!(public["game_url"], "", "no link to a shop");
    let card = viewer.get("/api/v1/game").await.1;
    assert_eq!(card["alert"]["text"], "Не купуйте цю гру.");
    assert_eq!(card["alert"]["source_url"], "https://varta.games/");
    assert_eq!(card["stores"], json!([]));

    // A Steam link is enough, even when only the verdict about that number is known.
    let steam = "https://store.steampowered.com/app/66/";
    let (status, saved) = owner.put(STREAM_FORM, game_form("", steam)).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["game"]["title"], "Гра зі Steam");
    assert_eq!(saved["game"]["alert"]["text"], "Лише вердикт.");

    // A title typed by hand is checked against the catalog's rules as well.
    let (status, saved) = owner
        .put(
            STREAM_FORM,
            game_form("Genshin Impact", "https://example.ua/shop"),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["game"]["source"], "manual");
    assert_eq!(saved["game"]["alert"]["kind"], "not_recommended");
    assert_eq!(saved["game"]["alert"]["text"], "Чому не раджу.");
    assert_eq!(saved["game"]["stores"], json!([]));
    assert_eq!(viewer.get("/api/v1/status").await.1["game_url"], "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_added_by_hand_keeps_its_own_look_and_data() {
    let h = harness().await;
    let owner = owner(&h).await;
    let viewer = Browser::new(&h.base);
    assert_eq!(viewer.put(STREAM_FORM, game_form("Гра", "")).await.0, 401);
    let cover = viewer
        .raw(
            reqwest::Method::POST,
            "/api/v1/admin/game-cover",
            Some(json!({})),
        )
        .await;
    assert_eq!(cover.status(), 401);

    let mut form = game_form("Моя інді-гра", "https://olena.example.ua/game");
    form["game_description"] = json!("Гра про їжака.");
    let (status, saved) = owner.put(STREAM_FORM, form).await;
    assert_eq!(status, 200, "{saved}");
    let card = viewer.get("/api/v1/game").await.1;
    assert_eq!(card["source"], "manual");
    assert_eq!(card["status"], "Додано стримером");
    assert_eq!(card["description"], "Гра про їжака.");
    assert_eq!(card["stores"][0]["url"], "https://olena.example.ua/game");
    let public = viewer.get("/api/v1/status").await.1;
    assert_eq!(public["game_card"]["source"], "manual");
    assert_eq!(public["game_url"], "https://olena.example.ua/game");

    let mut changed = game_form("Моя інді-гра", "https://olena.example.ua/game");
    changed["game_description"] = json!("Новий опис.");
    assert_eq!(owner.put(STREAM_FORM, changed).await.0, 200);
    assert_eq!(
        viewer.get("/api/v1/game").await.1["description"],
        "Новий опис."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_can_be_set_while_the_catalog_is_down() {
    let h = harness_with_catalog(None, Some("http://127.0.0.1:9/")).await;
    let owner = owner(&h).await;
    let (status, saved) = owner.put(STREAM_FORM, game_form("Будь-яка гра", "")).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["game"]["source"], "manual");
    assert_eq!(saved["game"]["unchecked"], true);
    let found = owner.get("/api/v1/admin/games/search?q=гра").await.1;
    assert_eq!(found["available"], false);
    let mut pick = game_form("", "");
    pick["game_id"] = json!("s275850");
    assert_eq!(
        owner.put(STREAM_FORM, pick).await.0,
        400,
        "nothing to pick from"
    );
    assert_eq!(owner.get("/api/v1/status").await.1["game"], "Будь-яка гра");
}

fn step<'a>(list: &'a Value, id: &str) -> &'a Value {
    list["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["id"] == id)
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_steps_follow_the_real_state_of_the_server() {
    let h = harness().await;
    let stranger = Browser::new(&h.base);
    assert_eq!(stranger.get("/api/v1/admin/first-steps").await.0, 401);
    let owner = owner(&h).await;
    let list = owner.get("/api/v1/admin/first-steps").await.1;
    assert_eq!(list["required_left"], 3, "{list}");
    assert_eq!(list["live"], false);
    assert!(
        list["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|step| step["done"] == false)
    );

    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["site_name"] = json!("Канал Олени");
    settings["theme"] = json!("syrnyk-svitlyi");
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    configure_provider(&owner, "github").await;
    h.app
        .db
        .run(|db| {
            db.execute("INSERT INTO streams (id, title, game, started_at) VALUES ('old', '', '', 1)", [])?;
            db.execute("INSERT INTO emotes (name, hash, animated, bytes, created_by, created_at) VALUES ('kit', 'h', 0, 1, 'x', 1)", [])
        })
        .await
        .unwrap();
    enable_two_factor(&owner).await;

    let list = owner.get("/api/v1/admin/first-steps").await.1;
    for id in [
        "two_factor",
        "channel",
        "obs",
        "viewer_login",
        "emotes",
        "look",
    ] {
        assert_eq!(step(&list, id)["done"], true, "{id}: {list}");
    }
    let pictures = step(&list, "pictures");
    assert_eq!(
        (&pictures["have"], &pictures["need"], &pictures["optional"]),
        (&json!(0), &json!(2), &json!(true))
    );
    assert_eq!(step(&list, "twitch")["done"], false);
    assert_eq!(step(&list, "youtube")["done"], false);
    assert_eq!(
        list["required_left"], 0,
        "the site works without an avatar and a banner"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn saved_keys_are_tried_against_the_service() {
    let h = harness().await;
    let stranger = Browser::new(&h.base);
    assert_eq!(
        stranger
            .post("/api/v1/admin/providers/github/check", json!({}))
            .await
            .0,
        401
    );
    let owner = owner(&h).await;
    assert_eq!(
        owner
            .post("/api/v1/admin/providers/nothing/check", json!({}))
            .await
            .0,
        404
    );
    let (status, answer) = owner
        .post("/api/v1/admin/providers/github/check", json!({}))
        .await;
    assert_eq!(status, 400, "no keys yet: {answer}");

    for (provider, wrong) in [("github", "wrong_keys"), ("twitch", "wrong_secret")] {
        configure_provider(&owner, provider).await;
        let path = format!("/api/v1/admin/providers/{provider}/check");
        let (status, answer) = owner.post(&path, json!({})).await;
        assert_eq!(
            (status, answer["verdict"].as_str()),
            (200, Some("accepted")),
            "{answer}"
        );
        assert!(!answer.to_string().contains("\"secret\""));
        let keys = json!({"client_id": "app", "client_secret": "stale"});
        assert_eq!(
            owner
                .put(&format!("/api/v1/admin/providers/{provider}"), keys)
                .await
                .0,
            200
        );
        let (_, answer) = owner.post(&path, json!({})).await;
        assert_eq!(answer["verdict"], wrong, "{provider}: {answer}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forge_application_is_created_with_a_token_that_is_not_kept() {
    let h = harness().await;
    let owner = owner(&h).await;
    let server = format!("{}/forge", h.mock_base);
    let path = "/api/v1/admin/providers/forgejo/create";
    let (status, refused) = owner
        .post(path, json!({"token": "someone-else", "base_url": server}))
        .await;
    assert_eq!(status, 400, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("токен"),
        "{refused}"
    );
    assert_eq!(
        owner.get("/api/v1/admin/overview").await.1["providers"][3]["configured"],
        false
    );

    let (status, created) = owner
        .post(
            path,
            json!({"token": format!(" {FORGE_TOKEN}\n"), "base_url": server}),
        )
        .await;
    assert_eq!(status, 200, "{created}");
    assert_eq!(created["check"]["verdict"], "accepted", "{created}");
    let overview = owner.get("/api/v1/admin/overview").await.1;
    let forgejo = &overview["providers"][3];
    assert_eq!(
        (&forgejo["id"], &forgejo["configured"]),
        (&json!("forgejo"), &json!(true))
    );
    assert_eq!(forgejo["client_id"], "forge-app");
    assert_eq!(forgejo["base_url"], server.as_str());
    for shown in [created.to_string(), overview.to_string()] {
        assert!(!shown.contains(FORGE_SECRET) && !shown.contains(FORGE_TOKEN));
    }
    let stored: Vec<Vec<u8>> = h
        .app
        .db
        .run(|db| {
            let mut rows = db.prepare("SELECT value FROM secrets")?;
            rows.query_map([], |row| row.get(0))?.collect()
        })
        .await
        .unwrap();
    let needle = FORGE_TOKEN.as_bytes();
    assert!(
        stored
            .iter()
            .all(|value| !value.windows(needle.len()).any(|part| part == needle)),
        "the personal token must not reach the database"
    );

    let again = json!({"token": FORGE_TOKEN, "base_url": server});
    assert_eq!(
        owner.post(path, again).await.0,
        400,
        "saved keys are not replaced silently"
    );
    let again = json!({"token": FORGE_TOKEN, "base_url": server, "replace": true});
    assert_eq!(owner.post(path, again).await.0, 200);

    h.mock.lock().unwrap().forge_redirects = vec!["https://other.example/back".into()];
    let (_, answer) = owner
        .post("/api/v1/admin/providers/forgejo/check", json!({}))
        .await;
    assert_eq!(answer["verdict"], "wrong_redirect", "{answer}");
}

#[tokio::test(flavor = "multi_thread")]
async fn gitlab_needs_its_own_server_and_an_administrator_token() {
    let h = harness().await;
    let owner = owner(&h).await;
    let path = "/api/v1/admin/providers/gitlab/create";
    let (status, _) = owner.post(path, json!({"token": GITLAB_TOKEN})).await;
    assert_eq!(
        status, 400,
        "gitlab.com has no such API for ordinary accounts"
    );
    let server = format!("{}/gitlab", h.mock_base);
    let (status, _) = owner
        .post(path, json!({"token": "plain-user", "base_url": server}))
        .await;
    assert_eq!(status, 400);
    let (status, created) = owner
        .post(path, json!({"token": GITLAB_TOKEN, "base_url": server}))
        .await;
    assert_eq!(status, 200, "{created}");
    assert_eq!(created["check"]["verdict"], "accepted", "{created}");
    let (status, _) = owner
        .post(
            "/api/v1/admin/providers/github/create",
            json!({"token": "x"}),
        )
        .await;
    assert_eq!(status, 400, "GitHub has no API for this");
}

#[tokio::test(flavor = "multi_thread")]
async fn servers_on_private_addresses_are_refused() {
    let h = harness_with(None, None, false).await;
    let owner = owner(&h).await;
    for server in [
        "http://127.0.0.1:9",
        "https://localhost/",
        "https://192.168.1.1/",
        "не адреса",
    ] {
        let body = json!({"token": "x", "base_url": server});
        let (status, answer) = owner
            .post("/api/v1/admin/providers/gitea/create", body)
            .await;
        assert_eq!(status, 400, "{server}: {answer}");
        assert!(
            answer["error"].as_str().unwrap().contains("https://"),
            "{answer}"
        );
        let keys = json!({"client_id": "a", "client_secret": "b", "base_url": server});
        assert_eq!(
            owner.put("/api/v1/admin/providers/gitea", keys).await.0,
            400,
            "{server}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bot_accounts_are_linked_through_the_local_door() {
    let h = harness_at(Some(PUBLIC_SITE)).await;
    let code = std::fs::read_to_string(h.data_dir.join("setup-code")).unwrap();
    let owner = Browser::new(&h.local);
    let body = json!({"code": code, "display_name": "Стример", "password": OWNER_PASSWORD});
    assert_eq!(owner.post("/api/v1/setup", body).await.0, 200);
    configure_provider(&owner, "twitch").await;
    let providers = owner.get("/api/v1/admin/overview").await.1["providers"].clone();
    let twitch = providers
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == "twitch")
        .unwrap();
    assert_eq!(
        twitch["redirect_uri"],
        format!("{PUBLIC_SITE}/auth/callback/twitch")
    );
    assert!(
        twitch["local_redirect_uri"]
            .as_str()
            .unwrap()
            .ends_with("/auth/callback/twitch")
    );
    assert!(
        providers[0]["local_redirect_uri"].is_null(),
        "GitHub signs in viewers only"
    );

    let start = owner
        .raw(reqwest::Method::GET, "/auth/link/twitch_bot", None)
        .await;
    assert_eq!(start.status(), 303);
    let cookie = start.headers()["set-cookie"].to_str().unwrap();
    assert!(
        cookie.contains("SameSite=Lax"),
        "the way back comes from another site: {cookie}"
    );
    let location = url::Url::parse(start.headers()["location"].to_str().unwrap()).unwrap();
    let query: HashMap<String, String> = location.query_pairs().into_owned().collect();
    let expected = format!("{}/auth/callback/twitch", h.local);
    assert_eq!(
        query["redirect_uri"], expected,
        "the flow returns to the door it left"
    );

    let back = format!("/auth/callback/twitch?code=bot&state={}", query["state"]);
    let done = owner.raw(reqwest::Method::GET, &back, None).await;
    assert_eq!(done.headers()["location"], "/admin#accounts");
    assert_eq!(
        h.mock.lock().unwrap().token_redirect.as_deref(),
        Some(expected.as_str())
    );
    let overview = owner.get("/api/v1/admin/overview").await.1;
    assert_eq!(overview["accounts"][0]["login"], "syrnyk_bot");

    let stale = owner
        .raw(
            reqwest::Method::GET,
            "/auth/callback/twitch?code=bot&state=old",
            None,
        )
        .await;
    assert_eq!(
        stale.headers()["location"],
        "/admin?link_error=expired#accounts",
        "the owner returns to the settings, not to the viewer page"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_owner_password_is_replaced_on_the_server() {
    let h = harness().await;
    assert!(
        syrnykcast::security::reset_password_offline(&h.data_dir).is_err(),
        "there is nobody to reset before the first run"
    );
    let owner = owner(&h).await;
    assert_eq!(owner.get("/api/v1/admin/overview").await.0, 200);
    let password = syrnykcast::security::reset_password_offline(&h.data_dir).unwrap();
    assert!(password.len() >= 32);
    assert_eq!(
        owner.get("/api/v1/admin/overview").await.0,
        401,
        "old sessions end"
    );
    let visitor = Browser::new(&h.base);
    let old = json!({"password": "дуже довгий пароль"});
    assert_eq!(visitor.post("/api/v1/login", old).await.0, 400);
    assert_eq!(
        visitor
            .post("/api/v1/login", json!({"password": password}))
            .await
            .0,
        200
    );
    assert_eq!(visitor.get("/api/v1/admin/overview").await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setup_script_on_the_server_gets_a_short_owner_session() {
    use syrnykcast::security::{SCRIPT_SESSION_MAX_MINUTES, owner_session_offline};
    let h = harness().await;
    assert!(
        owner_session_offline(&h.data_dir, 15).is_err(),
        "there is no owner to act for before the first run"
    );
    let _owner = owner(&h).await;
    let token = owner_session_offline(&h.data_dir, 15).unwrap();
    assert!(token.len() >= 32);
    let script = Browser::new(&h.base);
    script
        .cookies
        .lock()
        .unwrap()
        .insert("sc_session".into(), token);
    assert_eq!(script.get("/api/v1/admin/overview").await.0, 200);
    assert_eq!(script.post("/api/v1/logout", json!({})).await.0, 200);
    assert_eq!(
        script.get("/api/v1/admin/overview").await.0,
        401,
        "the script ends its session when it finishes"
    );

    owner_session_offline(&h.data_dir, 0).unwrap();
    owner_session_offline(&h.data_dir, 100_000).unwrap();
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    let mut lives: Vec<i64> = db
        .prepare("SELECT expires_at - created_at FROM sessions ORDER BY expires_at - created_at")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    lives.retain(|life| *life <= SCRIPT_SESSION_MAX_MINUTES * 60_000);
    assert_eq!(
        lives,
        [60_000, SCRIPT_SESSION_MAX_MINUTES * 60_000],
        "a script session lasts at least a minute and at most an hour"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn visitors_addresses_stay_out_of_the_database() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness().await;
    let owner = owner(&h).await;
    let mut socket = owner.socket().await;
    say(&mut socket, "перевірка приватності", None).await;
    expect(&mut socket, |frame| frame["t"] == "message").await;
    let visitor = Browser::new(&h.base);
    assert_eq!(
        visitor
            .post("/api/v1/login", json!({"password": "неправильний"}))
            .await
            .0,
        400
    );

    let columns: Vec<String> = h
        .app
        .db
        .run(|db| {
            let mut rows = db.prepare(
                "SELECT lower(m.name || '.' || p.name) FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type = 'table'",
            )?;
            rows.query_map([], |row| row.get(0))?.collect()
        })
        .await
        .unwrap();
    assert!(columns.len() > 50, "the schema was read: {}", columns.len());
    for column in &columns {
        let field = column.split('.').nth(1).unwrap();
        let words: Vec<&str> = field.split('_').collect();
        assert!(
            !words.iter().any(|word| matches!(
                *word,
                "ip" | "ipv4" | "ipv6" | "addr" | "address" | "agent" | "useragent"
            )),
            "{column} looks like it stores where a visitor came from"
        );
    }
    h.app
        .db
        .run(|db| db.execute_batch("PRAGMA wal_checkpoint(FULL);"))
        .await
        .unwrap();
    for suffix in ["", "-wal"] {
        let path = h.data_dir.join(format!("syrnykcast.db{suffix}"));
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        for needle in ["127.0.0.1", "::ffff:127"] {
            assert!(
                !bytes
                    .windows(needle.len())
                    .any(|part| part == needle.as_bytes()),
                "{needle} is stored in {}",
                path.display()
            );
        }
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{} is readable by others", path.display());
    }
}

async fn owner_with_twitch(h: &Harness) -> Browser {
    let owner = owner(h).await;
    configure_provider(&owner, "twitch").await;
    for (account, code) in [("twitch_broadcaster", "streamer"), ("twitch_bot", "bot")] {
        let path = format!("/auth/link/{account}");
        assert_eq!(owner.oauth(&path, "twitch", code).await, "/admin#accounts");
    }
    owner
}

/// Waits until the bot has really subscribed, so events sent next are not lost.
async fn twitch_is_connected(h: &Harness) {
    let app = h.app.clone();
    eventually("the Twitch connection", || {
        app.connections
            .lock()
            .unwrap()
            .get(&syrnyk_core::chat::Platform::Twitch)
            .is_some_and(|state| state.0)
    })
    .await;
}

fn twitch_event(id: &str, kind: &str, event: Value) -> String {
    json!({"id": id, "type": kind, "event": event}).to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn replies_show_who_answered_whom_across_platforms() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let viewer_id = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let mut viewer_socket = viewer.socket().await;
    let mut staff = owner.socket().await;

    h.twitch_events
        .send(twitch_chat("e1", "555", "Taras", "хто грає?"))
        .unwrap();
    let first = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "хто грає?"
    })
    .await;

    // Typing @name is an answer, and the name is not repeated in the text.
    say(&mut viewer_socket, "@taras я граю", None).await;
    let answer = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "я граю"
    })
    .await;
    assert_eq!(answer["message"]["reply"]["author"], "Taras");
    assert_eq!(answer["message"]["reply"]["id"], first["message"]["id"]);
    assert_eq!(answer["message"]["reply"]["platform"], "twitch");
    let mock = h.mock.clone();
    eventually("the threaded answer", || {
        mock.lock().unwrap().twitch_sent.iter().any(|sent| {
            sent["message"] == "[SC] viewer777: я граю"
                && sent["reply_parent_message_id"] == "tw-e1"
        })
    })
    .await;

    // A Twitch reply to the viewer's message reaches them as an answer, without "@name".
    let parent_id = answer["message"]["id"].as_str().unwrap().to_owned();
    let copy = {
        let mock = h.mock.clone();
        let sent = mock.lock().unwrap().twitch_sent.len();
        assert!(sent > 0);
        "bot-copy-1"
    };
    let mut reply: Value =
        serde_json::from_str(&twitch_chat("e2", "555", "Taras", "@syrnyk_bot круто")).unwrap();
    reply["event"]["reply"] = json!({
        "parent_message_id": copy, "parent_user_name": "syrnyk_bot",
        "parent_user_login": "syrnyk_bot", "parent_message_body": "[SC] viewer777: я граю",
    });
    let app = h.app.clone();
    let wanted = parent_id.clone();
    timeout(WAIT, async {
        loop {
            let id = wanted.clone();
            let stored: i64 = app
                .db
                .run(move |db| {
                    db.query_row(
                        "SELECT COUNT(*) FROM relay_copies WHERE source_id = ?1",
                        [id],
                        |row| row.get(0),
                    )
                })
                .await
                .unwrap();
            if stored > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    h.twitch_events.send(reply.to_string()).unwrap();
    let frame = expect(&mut viewer_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "круто"
    })
    .await;
    assert_eq!(frame["message"]["reply"]["author"], "viewer777");
    assert_eq!(
        frame["message"]["reply"]["person_id"], viewer_id,
        "the page can tell it is for them"
    );

    // A reply to something this server never saw still says whom it answers.
    let mut unknown: Value =
        serde_json::from_str(&twitch_chat("e3", "556", "Oksana", "згодна")).unwrap();
    unknown["event"]["reply"] = json!({
        "parent_message_id": "gone", "parent_user_name": "Давній", "parent_user_login": "old",
        "parent_message_body": "старе повідомлення",
    });
    h.twitch_events.send(unknown.to_string()).unwrap();
    let frame = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "згодна"
    })
    .await;
    assert_eq!(frame["message"]["reply"]["author"], "Давній");
    assert_eq!(frame["message"]["reply"]["excerpt"], "старе повідомлення");
    assert!(frame["message"]["reply"]["id"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn channel_events_appear_and_cleared_chats_disappear() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let mut staff = owner.socket().await;
    let token = owner
        .post("/api/v1/admin/app-tokens", json!({"name": "RustTheater"}))
        .await
        .1;
    let mut program = app_socket(&h.base, token["secret"].as_str().unwrap()).await;
    expect(&mut program, |frame| frame["t"] == "hello").await;
    h.twitch_events
        .send(twitch_event("n1", "channel.chat.notification", json!({
            "broadcaster_user_id": "100", "chatter_user_id": "555", "chatter_user_name": "Taras",
            "chatter_user_login": "taras", "chatter_is_anonymous": false, "message_id": "raid-1",
            "notice_type": "raid", "system_message": "150 raiders", "message": {"text": ""},
            "badges": [{"set_id": "vip", "id": "1", "info": ""}], "raid": {"viewer_count": 150},
        })))
        .unwrap();
    let frame = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["author_id"] == "555"
    })
    .await;
    assert_eq!(frame["message"]["notice"]["kind"], "raid");
    assert_eq!(frame["message"]["notice"]["count"], 150);
    assert_eq!(frame["message"]["badges"], json!(["vip"]));
    // RustTheater gets the raid with its viewers, to play a video for it.
    let event = expect(&mut program, |frame| frame["t"] == "channel_event").await;
    assert_eq!(event["event"]["kind"], "raid", "{event}");
    assert_eq!(event["event"]["platform"], "twitch");
    assert_eq!(event["event"]["count"], 150);
    assert_eq!(event["event"]["name"], "Taras");
    assert!(event["event"]["amount_value"].is_null());
    let history = owner.get("/api/v1/chat/history").await.1;
    assert_eq!(
        history[0]["notice"]["kind"], "raid",
        "events survive a reload"
    );

    h.twitch_events
        .send(twitch_event(
            "c1",
            "channel.chat.clear",
            json!({"broadcaster_user_id": "100"}),
        ))
        .unwrap();
    let frame = expect(&mut staff, |frame| frame["t"] == "platform_cleared").await;
    assert_eq!(frame["platform"], "twitch");
    assert_eq!(owner.get("/api/v1/chat/history").await.1, json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_sees_and_uses_each_platforms_tools() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let mut staff = owner.socket().await;
    let mut message: Value =
        serde_json::from_str(&twitch_chat("e1", "555", "Taras", "привіт")).unwrap();
    message["event"]["chatter_user_login"] = json!("taras");
    h.twitch_events.send(message.to_string()).unwrap();
    expect(&mut staff, |frame| frame["t"] == "message").await;

    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(
        viewer
            .get("/api/v1/mod/user?platform=twitch&id=555")
            .await
            .0,
        403
    );

    let card = owner.get("/api/v1/mod/user?platform=twitch&id=555").await.1;
    assert_eq!(
        (&card["name"], &card["handle"], &card["messages"]),
        (&json!("Taras"), &json!("taras"), &json!(1))
    );
    let tool = |action: &str, on: &str| {
        card["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["action"] == action && tool["platform"] == on)
            .cloned()
    };
    for action in [
        "timeout",
        "ban",
        "warn",
        "add_moderator",
        "add_vip",
        "shoutout",
    ] {
        assert!(
            tool(action, "twitch").unwrap()["blocked"].is_null(),
            "{action}: {card}"
        );
    }
    assert_eq!(
        tool("add_site_vip", "syrnykcast").unwrap()["blocked"],
        "no_profile"
    );

    let act = |action: &'static str| json!({"platform": "twitch", "id": "555", "on": "twitch", "action": action, "reason": "спам"});
    for action in ["warn", "add_vip", "add_moderator", "shoutout"] {
        let (status, answer) = owner.post("/api/v1/mod/user/action", act(action)).await;
        assert_eq!(
            (status, &answer["result"]["ok"]),
            (200, &json!(true)),
            "{action}: {answer}"
        );
    }
    let (_, refused) = owner
        .post("/api/v1/mod/user/action", act("launch_rockets"))
        .await;
    assert_eq!(refused["result"]["ok"], false);
    let calls = h.mock.lock().unwrap().helix_calls.clone();
    let find = |path: &str| {
        calls
            .iter()
            .find(|call| call.path.starts_with(path))
            .unwrap_or_else(|| panic!("{path}: {calls:?}"))
    };
    let warning = find("/helix/moderation/warnings");
    assert_eq!(
        warning.body["data"],
        json!({"user_id": "555", "reason": "спам"})
    );
    assert_eq!(warning.token, "Bearer token-bot");
    assert_eq!(
        find("/helix/channels/vips").token,
        "Bearer token-streamer",
        "only the channel may name VIPs"
    );
    assert_eq!(find("/helix/moderation/moderators").method, "POST");
    assert!(
        find("/helix/chat/shoutouts")
            .path
            .contains("to_broadcaster_id=555")
    );

    let body = json!({"text": "Етер за годину https://x.example", "platforms": ["syrnykcast", "twitch", "youtube"]});
    let answer = owner.post("/api/v1/mod/announce", body).await.1;
    let results = answer["results"].as_array().unwrap();
    assert_eq!(
        (&results[0]["ok"], &results[1]["ok"], &results[2]["ok"]),
        (&json!(true), &json!(true), &json!(false)),
        "{answer}"
    );
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message"
            && frame["message"]["notice"]["kind"] == "announcement"
            && frame["message"]["text"]
                .as_str()
                .unwrap()
                .starts_with("Етер")
    })
    .await;
    assert_eq!(shown["message"]["platform"], "syrnykcast");
    let calls = h.mock.lock().unwrap().helix_calls.clone();
    let sent = calls
        .iter()
        .find(|call| call.path.starts_with("/helix/chat/announcements"))
        .unwrap();
    assert_eq!(
        sent.body["message"], "Етер за годину [посилання]",
        "links never leave through the bot"
    );

    let modes = json!({"emote_only": true, "slow_seconds": 30});
    let answer = owner.put("/api/v1/mod/chat-modes", modes).await.1;
    assert_eq!(answer["results"][0]["platform"], "syrnykcast");
    assert_eq!(
        answer["results"][2]["ok"], false,
        "YouTube has no such setting: {answer}"
    );
    assert_eq!(
        owner.get("/api/v1/admin/overview").await.1["settings"]["slow_mode_seconds"],
        30
    );

    let stream = json!({"title": "Новий етер", "game": "Hitman", "game_url": "", "sync": ["twitch", "youtube"]});
    let (status, saved) = owner.put("/api/v1/admin/stream", stream).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["platforms"][0]["ok"], true, "{saved}");
    assert_eq!(
        saved["platforms"][1]["ok"], false,
        "YouTube is not linked here"
    );
    let calls = h.mock.lock().unwrap().helix_calls.clone();
    let update = calls
        .iter()
        .find(|call| call.path.starts_with("/helix/channels?"))
        .unwrap();
    assert_eq!(
        (update.method.as_str(), update.token.as_str()),
        ("PATCH", "Bearer token-streamer")
    );
    assert_eq!(update.body, json!({"title": "Новий етер", "game_id": "42"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn viewers_can_sign_in_with_google_and_no_address_is_shown() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "google").await;
    let visitor = Browser::new(&h.base);
    let providers = visitor.get("/api/v1/me").await.1["providers"].clone();
    assert!(
        providers
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == "google"),
        "{providers}"
    );
    let start = visitor
        .raw(reqwest::Method::GET, "/auth/start/google", None)
        .await;
    let location = url::Url::parse(start.headers()["location"].to_str().unwrap()).unwrap();
    let query: HashMap<String, String> = location.query_pairs().into_owned().collect();
    assert_eq!(
        query["scope"], "openid profile email",
        "the address for the ban check, and no YouTube access"
    );
    let back = format!("/auth/callback/google?code=viewer&state={}", query["state"]);
    assert_eq!(
        visitor
            .raw(reqwest::Method::GET, &back, None)
            .await
            .status(),
        303
    );
    let me = visitor.get("/api/v1/me").await.1;
    assert_eq!(me["viewer"]["display_name"], "Олена з YouTube");
    let accounts = visitor.get("/api/v1/me/accounts").await.1;
    assert!(!accounts.to_string().contains("example.ua"), "{accounts}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_learns_of_a_new_version_and_may_switch_the_look_off() {
    let h = harness().await;
    let owner = owner(&h).await;
    let path = "/api/v1/admin/version";
    let start = owner.get(path).await.1;
    assert_eq!(start["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        (&start["enabled"], &start["newer"]),
        (&json!(true), &Value::Null)
    );
    // Nothing is published yet: that is an answer, not a failure.
    let (status, none) = owner.post(path, json!({})).await;
    assert_eq!((status, &none["newer"]), (200, &Value::Null));
    assert!(none["checked_at"].is_i64());
    h.mock.lock().unwrap().latest_release = Some("v99.1.0");
    let found = owner.post(path, json!({})).await.1;
    assert_eq!(found["newer"], "99.1.0");
    assert_eq!(
        found["page"],
        "https://github.com/YellowHearth1/SyrnykCast/releases/tag/v99.1.0"
    );
    let off = owner.put(path, json!({"enabled": false})).await.1;
    assert_eq!(
        (&off["enabled"], &off["newer"]),
        (&json!(false), &Value::Null)
    );
    let stranger = Browser::new(&h.base);
    assert_eq!(stranger.get(path).await.0, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_clock_is_named_in_the_panel_and_beside_a_refused_code() {
    let h = harness().await;
    let owner = owner(&h).await;
    let state = async || owner.get("/api/v1/admin/health").await.1;
    let before = state().await;
    assert!(before["clock"].is_null() && before["now"].is_i64());

    let look = "/api/v1/admin/version";
    assert_eq!(owner.post(look, json!({})).await.0, 200);
    let right = state().await;
    assert!(right["clock"]["off_s"].as_i64().unwrap().abs() < 30);
    assert!(!right["troubles"].to_string().contains("clock"));
    let confirm = json!({"code": "000000"});
    let start = owner.post("/api/v1/admin/security/totp/start", json!({}));
    assert_eq!(start.await.0, 200);
    let path = "/api/v1/admin/security/totp/confirm";
    let refused = owner.post(path, confirm.clone()).await.1;
    assert!(!refused.to_string().contains("Годинник"), "{refused}");

    h.mock.lock().unwrap().github_date = Some("Thu, 01 Jan 2015 00:00:00 GMT");
    assert_eq!(owner.post(look, json!({})).await.0, 200);
    let wrong = state().await;
    assert!(wrong["clock"]["off_s"].as_i64().unwrap() > 86_400);
    assert!(wrong["troubles"].to_string().contains("clock"), "{wrong}");
    let refused = owner.post(path, confirm).await.1;
    let words = refused["error"].as_str().unwrap();
    assert!(
        words.contains("Годинник комп'ютера сервера поспішає на"),
        "{words}"
    );

    // The owner has set the clock.
    h.mock.lock().unwrap().github_date = None;
    assert_eq!(owner.post(look, json!({})).await.0, 200);
    assert!(!state().await["troubles"].to_string().contains("clock"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shared_link_shows_the_channel_and_search_engines_skip_the_panel() {
    let h = harness().await;
    let owner = owner(&h).await;
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["site_name"] = json!("Кава й код");
    settings["tagline"] = json!("Пишемо ігри");
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let visitor = Browser::new(&h.base);
    let page = |path: &'static str| {
        let visitor = &visitor;
        async move { visitor.raw(reqwest::Method::GET, path, None).await }
    };
    let html = page("/").await.text().await.unwrap();
    assert!(html.contains("<meta property=\"og:title\" content=\"Кава й код\">"));
    assert!(html.contains("<meta property=\"og:description\" content=\"Пишемо ігри\">"));
    let studio = page("/studio").await.text().await.unwrap();
    assert!(!studio.contains("og:title") && !studio.contains("{{"));
    // Between broadcasts the picture is the channel's own.
    let frame = page("/frame.jpg").await;
    assert_eq!(frame.status(), 307);
    assert_eq!(frame.headers()["location"], "/assets/syrnyk-512.png");
    let robots = page("/robots.txt").await.text().await.unwrap();
    assert!(robots.contains("Disallow: /admin\n"));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_sees_how_the_servers_computer_feels() {
    let h = harness().await;
    let owner = owner(&h).await;
    assert_eq!(
        Browser::new(&h.base).get("/api/v1/admin/health").await.0,
        401
    );
    configure_provider(&owner, "github").await;
    let (viewer, _) = signed_in_viewer(&h, "olena").await;
    assert_eq!(viewer.get("/api/v1/admin/health").await.0, 403);
    let (status, state) = owner.get("/api/v1/admin/health").await;
    assert_eq!(status, 200, "{state}");
    assert!(state["cores"].as_u64().unwrap() >= 1);
    assert!(state["started_at"].as_i64().unwrap() > 1_700_000_000_000);
    assert_eq!(state["viewers"], 0);
    assert!(state["looks"].is_array() && state["journal"].is_array());
    if cfg!(target_os = "linux") {
        assert!(state["memory_total"].as_u64().unwrap() > state["own_memory"].as_u64().unwrap());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_player_page_opens_only_in_frames_of_the_named_sites() {
    let h = harness().await;
    let owner = owner(&h).await;
    let visitor = Browser::new(&h.base);
    let get = |path: &'static str| {
        let visitor = &visitor;
        async move { visitor.raw(reqwest::Method::GET, path, None).await }
    };
    assert_eq!(get("/embed").await.status(), 404);
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["embed_sites"] = json!(["https://Blog.example.ua/page", "not a site"]);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let player = get("/embed").await;
    assert_eq!(player.status(), 200);
    assert!(player.headers().get("x-frame-options").is_none());
    let policy = player.headers()["content-security-policy"]
        .to_str()
        .unwrap();
    assert!(policy.ends_with("frame-ancestors 'self' https://blog.example.ua"));
    // Everything else, the panel above all, stays closed to frames.
    for path in ["/", "/admin", "/studio", "/chat"] {
        let page = get(path).await;
        assert_eq!(page.headers()["x-frame-options"], "DENY", "{path}");
        let policy = page.headers()["content-security-policy"].to_str().unwrap();
        assert!(policy.contains("frame-ancestors 'none'"), "{path}");
    }
}

/// The owner takes a recording away as one file: the parts joined without touching the picture, the
/// sound in the format editors open. Nobody else can, and the recording itself stays as it was.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_gets_a_recording_as_one_file() {
    let has = |program: &str| {
        std::process::Command::new(program)
            .arg("-version")
            .output()
            .is_ok()
    };
    if !has("ffmpeg") || !has("ffprobe") {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (viewer, _) = signed_in_viewer(&h, "olena").await;
    let folder = h.app.config.data_dir.join("recordings/1700000000000");
    std::fs::create_dir_all(&folder).unwrap();
    // As the recorder writes them: H.264 with Opus, each part from its own zero.
    for (part, seconds) in [("part-00000.mp4", "4"), ("part-00001.mp4", "3")] {
        let made = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error"])
            .args(["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"])
            .args(["-t", seconds, "-c:v", "libx264", "-preset", "ultrafast"])
            .args(["-pix_fmt", "yuv420p", "-c:a", "libopus"])
            .arg(folder.join(part))
            .status()
            .unwrap();
        assert!(made.success());
    }
    let list = "part-00000.mp4,0.000000,4.000000\npart-00001.mp4,4.000000,7.000000\n";
    std::fs::write(folder.join("parts.csv"), list).unwrap();
    h.app
        .db
        .run(|db| {
            db.execute_batch(
                "INSERT INTO recordings (id, file, title, started_at, duration_ms, bytes, keep)
                 VALUES (1, '1700000000000', 'Етер', 1700000000000, 7000, 10, 1),
                        (2, '1700000000001', 'Без частин', 1700000000001, 0, 0, 1)",
            )
        })
        .await
        .unwrap();
    let path = "/api/v1/admin/recordings/1/whole";
    let file = "/api/v1/admin/recordings/1/whole/file";
    assert_eq!(viewer.get(path).await.0, 403);
    assert_eq!(viewer.post(path, json!({})).await.0, 403);
    assert_eq!(viewer.get(file).await.0, 403);
    assert_eq!(owner.get(path).await.1["state"], "none");
    assert_eq!(owner.get(file).await.0, 404);
    let empty = owner.post("/api/v1/admin/recordings/2/whole", json!({}));
    assert_eq!(empty.await.0, 404);

    // The space the owner keeps free stays free.
    let mut settings = owner.get("/api/v1/admin/recordings").await.1["settings"].clone();
    settings["min_free_gb"] = json!(100_000);
    let saved = owner.put("/api/v1/admin/recordings", settings.clone());
    assert_eq!(saved.await.0, 200);
    let (status, refused) = owner.post(path, json!({})).await;
    assert_eq!(status, 400, "{refused}");
    assert!(refused.to_string().contains("замало місця"), "{refused}");
    settings["min_free_gb"] = json!(1);
    assert_eq!(owner.put("/api/v1/admin/recordings", settings).await.0, 200);

    assert_eq!(owner.post(path, json!({})).await.0, 200);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let ready = loop {
        let state = owner.get(path).await.1;
        if state["state"] == "ready" {
            break state;
        }
        assert_eq!(state["state"], "making", "{state}");
        assert!(std::time::Instant::now() < deadline, "{state}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(
        owner.get("/api/v1/admin/recordings").await.1["wholes"]["1"],
        ready
    );
    let whole = owner.raw(reqwest::Method::GET, file, None).await;
    assert_eq!(whole.status(), 200);
    assert_eq!(whole.headers()["content-disposition"], "attachment");
    let tag = whole.headers()["etag"].to_str().unwrap().to_owned();
    let bytes = whole.bytes().await.unwrap();
    assert_eq!(Some(bytes.len() as u64), ready["bytes"].as_u64());
    let saved = h.data_dir.join("saved.mp4");
    std::fs::write(&saved, &bytes).unwrap();
    let probe = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries"])
        .args(["stream=codec_name,duration,nb_frames", "-of", "json"])
        .arg(&saved)
        .output()
        .unwrap();
    let probe: Value = serde_json::from_slice(&probe.stdout).unwrap();
    let (picture, sound) = (&probe["streams"][0], &probe["streams"][1]);
    assert_eq!(picture["codec_name"], "h264", "{probe}");
    assert_eq!(picture["nb_frames"], "210", "every picture of both parts");
    assert_eq!(sound["codec_name"], "aac", "{probe}");
    for stream in [picture, sound] {
        let length: f64 = stream["duration"].as_str().unwrap().parse().unwrap();
        assert!((length - 7.0).abs() < 0.1, "{probe}");
    }

    // A download that broke goes on, but never with the rest of another file.
    let rest = |known: String| {
        owner
            .client
            .get(format!("{}{file}", h.base))
            .header("Cookie", owner.cookie_header())
            .header("Range", "bytes=1000-")
            .header("If-Range", known)
            .send()
    };
    let part = rest(tag).await.unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.bytes().await.unwrap(), bytes[1000..]);
    assert_eq!(rest("\"other\"".into()).await.unwrap().status(), 200);

    let (status, state) = owner.json(reqwest::Method::DELETE, path, None).await;
    assert_eq!((status, &state["state"]), (200, &json!("none")));
    assert_eq!(owner.get(file).await.0, 404);
    assert!(folder.join("part-00001.mp4").is_file());

    // What a stopped server left half-made goes away, and so does a file whose day is over.
    let left = h.app.config.data_dir.join("recordings/whole");
    for name in ["1.tmp", "1.txt", "7.mp4", "8.mp4"] {
        std::fs::write(left.join(name), "x").unwrap();
    }
    let old = std::time::SystemTime::now() - Duration::from_secs(25 * 60 * 60);
    std::fs::File::options()
        .write(true)
        .open(left.join("7.mp4"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    syrnykcast::recordings::cleanup(&h.app).await.unwrap();
    let names: Vec<_> = std::fs::read_dir(&left)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["8.mp4"]);
}

/// The page names the modules of the visitor's language and says whether the channel is live, so the
/// picture does not wait for another question to the server.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_with_the_player_brings_the_state_of_the_broadcast_along() {
    let h = harness().await;
    let owner = owner(&h).await;
    let visitor = Browser::new(&h.base);
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["embed_sites"] = json!(["https://blog.example.ua"]);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let title = "«Етер» \"o'clock\" </main><script>alert(1)</script> &amp; {{LOCALE}}";
    let form = json!({"title": title, "game": "", "game_url": ""});
    assert_eq!(owner.put(STREAM_FORM, form).await.0, 200);

    for path in ["/", "/embed"] {
        let page = visitor.raw(reqwest::Method::GET, path, None).await;
        let html = page.text().await.unwrap();
        let (_, carried) = html.split_once(" data-status=\"").unwrap();
        let (carried, _) = carried.split_once("\">").unwrap();
        assert!(!carried.contains(['<', '>', '\'', '"']), "{carried}");
        let carried = carried
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        let carried: Value = serde_json::from_str(&carried).unwrap();
        assert_eq!(carried, visitor.get("/api/v1/status").await.1);
        assert_eq!(carried["title"], title);
    }
    for (languages, file) in [
        ("uk-UA,uk;q=0.9", "uk"),
        ("be-tarask, en;q=0.5", "uk"),
        ("de-DE, en;q=0.8, uk;q=0.5", "en"),
        ("ja", "en"),
    ] {
        let page = reqwest::Client::new()
            .get(&h.base)
            .header("accept-language", languages)
            .send()
            .await
            .unwrap();
        let html = page.text().await.unwrap();
        let named = format!("rel=\"modulepreload\" href=\"/assets/locales/{file}.js\"");
        assert!(html.contains(&named), "{languages}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recording_has_a_cover_and_a_card_for_its_link() {
    let h = harness().await;
    let owner = owner(&h).await;
    let root = h.app.config.data_dir.join("recordings");
    let folder = |name: &str| {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("parts.csv"), "part-00000.mp4,0,4\n").unwrap();
        folder
    };
    let whole = folder("1700000000000");
    let made = std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .args(["testsrc=size=320x180:rate=10:duration=4", "-c:v", "libx264"])
        .args(["-pix_fmt", "yuv420p", "-y"])
        .arg(whole.join("part-00000.mp4"))
        .status();
    if !made.is_ok_and(|status| status.success()) {
        return;
    }
    let broken = folder("1700000100000");
    std::fs::write(broken.join("part-00000.mp4"), "не відео").unwrap();
    h.app
        .db
        .run(|db| {
            db.execute_batch(
                "INSERT INTO recordings (id, file, title, started_at, duration_ms, bytes) VALUES
                 (1, '1700000000000', 'Бос \"останній\"', 1700000000000, 4000, 10),
                 (2, '1700000100000', '', 1700000100000, 4000, 10);",
            )
        })
        .await
        .unwrap();
    let visitor = Browser::new(&h.base);
    let get = |path: &'static str| {
        let visitor = &visitor;
        async move { visitor.raw(reqwest::Method::GET, path, None).await }
    };
    let cover = get("/api/v1/recordings/1/cover").await;
    assert_eq!(cover.status(), 200);
    assert_eq!(cover.headers()["content-type"], "image/jpeg");
    assert!(cover.bytes().await.unwrap().starts_with(&[0xff, 0xd8]));
    assert!(whole.join("cover.jpg").is_file());
    // A recording no picture comes from is tried once, not for every visitor.
    assert_eq!(get("/api/v1/recordings/2/cover").await.status(), 404);
    let mark = std::fs::metadata(broken.join("cover.jpg")).unwrap();
    assert_eq!(mark.len(), 0);
    assert_eq!(get("/api/v1/recordings/2/cover").await.status(), 404);
    assert_eq!(get("/api/v1/recordings/3/cover").await.status(), 404);
    // The link to one recording is shared with its title and cover; a strange one opens the list.
    let html = get("/recordings?id=1").await.text().await.unwrap();
    assert!(html.contains("og:title\" content=\"Бос &quot;останній&quot; · "));
    assert!(html.contains("/api/v1/recordings/1/cover\">"));
    let list = get("/recordings?id=ні").await;
    assert_eq!(list.status(), 200);
    assert!(
        list.text()
            .await
            .unwrap()
            .contains("content=\"Записи етерів · ")
    );
    // Nothing of it for a stranger once the stream is for signed-in people alone.
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["members_only_stream"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    assert_eq!(get("/api/v1/recordings/1/cover").await.status(), 401);
    let html = get("/recordings?id=1").await.text().await.unwrap();
    assert!(!html.contains("останній"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chat_shows_beside_a_recording_only_when_the_owner_wants() {
    let h = harness().await;
    let owner = owner(&h).await;
    let folder = h.app.config.data_dir.join("recordings/1700000000000");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("parts.csv"),
        "part-00000.mp4,0,900\npart-00001.mp4,900,1500\n",
    )
    .unwrap();
    for part in ["part-00000.mp4", "part-00001.mp4"] {
        std::fs::write(folder.join(part), "x").unwrap();
    }
    h.app
        .db
        .run(|db| {
            // Cut short by a power cut: its length is known only from its parts.
            db.execute(
                "INSERT INTO recordings (id, file, title, started_at, duration_ms, bytes, keep)
                 VALUES (1, '1700000000000', 'Етер', 1700000000000, 0, 10, 1)",
                [],
            )?;
            let say = |id: &str, second: i64, hidden: bool, deleted: Option<i64>| {
                db.execute(
                    "INSERT INTO messages (id, platform, author_id, author_name, text, hidden, deleted_at, sent_at)
                     VALUES (?1, 'syrnykcast', 'olena', 'Олена', ?1, ?2, ?3, ?4)",
                    rusqlite::params![id, hidden, deleted, 1_700_000_000_000 + second * 1000],
                )
            };
            say("до етеру", -5, false, None)?;
            say("привіт", 10, false, None)?;
            say("приховане", 11, true, None)?;
            say("видалене", 12, false, Some(1))?;
            say("пізніше", 700, false, None)?;
            say("після етеру", 1600, false, None)?;
            // Six hundred in the last minutes: more than one answer holds.
            for index in 0..600 {
                say(&format!("n{index:03}"), 1300 + index / 10, false, None)?;
            }
            Ok(())
        })
        .await
        .unwrap();
    let visitor = Browser::new(&h.base);
    let chat = |from: f64| {
        let visitor = &visitor;
        async move {
            visitor
                .get(&format!("/api/v1/recordings/1/chat?from={from}"))
                .await
        }
    };
    // Off until the owner turns it on.
    assert_eq!(chat(0.0).await.0, 404);
    assert_eq!(
        visitor.get("/api/v1/recordings/1/parts").await.1["chat"],
        false
    );
    let mut chosen = owner.get("/api/v1/admin/recordings").await.1["settings"].clone();
    assert_eq!(chosen["show_chat"], false);
    chosen["show_chat"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/recordings", chosen).await.0, 200);
    assert_eq!(
        visitor.get("/api/v1/recordings/1/parts").await.1["chat"],
        true
    );

    let texts = |answer: &Value| -> Vec<String> {
        let messages = answer["messages"].as_array().unwrap();
        let text = |message: &Value| message["text"].as_str().unwrap().to_owned();
        messages.iter().map(text).collect()
    };
    let (status, first) = chat(0.0).await;
    assert_eq!((status, &first["until"]), (200, &json!(600.0)));
    assert_eq!(texts(&first), ["привіт"]);
    assert_eq!(first["messages"][0]["at"], 10.0);
    // Going on from where each answer ended brings everything once, up to the recording's end.
    let mut from = 600.0;
    let mut seen = Vec::new();
    while from < 1500.0 {
        let answer = chat(from).await.1;
        seen.extend(texts(&answer));
        let until = answer["until"].as_f64().unwrap();
        assert!(until > from);
        from = until;
    }
    assert_eq!(seen.len(), 601);
    assert_eq!((&*seen[0], &*seen[600]), ("пізніше", "n599"));
    assert_eq!(chat(1500.0).await.1["until"], 1500.0);
    for strange in ["-1", "NaN", "99999"] {
        let path = format!("/api/v1/recordings/1/chat?from={strange}");
        assert_eq!(visitor.get(&path).await.1["messages"], json!([]));
    }
    assert_eq!(visitor.get("/api/v1/recordings/2/chat").await.0, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn own_roles_open_only_their_part_of_the_panel_and_can_be_deleted() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (taras, taras_id) = signed_in_viewer(&h, "taras").await;
    let role = |permissions: Value| json!({"id": "role-games", "title": "Ведучий ігор", "permissions": permissions});
    let roles = "/api/v1/admin/roles";
    let first = role(json!(["manage_rewards", "manage_rewards"]));
    assert_eq!(owner.post(roles, first).await.0, 200);
    let person = format!("/api/v1/admin/people/{taras_id}");
    let given = json!({"roles": ["role-games"], "filter_exempt": false});
    assert_eq!(owner.put(&person, given).await.0, 200);
    assert_eq!(taras.get("/api/v1/admin/rewards").await.0, 200);
    assert_eq!(taras.get("/api/v1/admin/rules").await.0, 403);
    // The rights change for everyone who has the role at once.
    let other = role(json!(["manage_bot"]));
    assert_eq!(owner.post(roles, other).await.0, 200);
    assert_eq!(taras.get("/api/v1/admin/rewards").await.0, 403);
    assert_eq!(taras.get("/api/v1/admin/rules").await.0, 200);
    let list = owner.get(roles).await.1;
    let find = |id: &str| {
        let all = list.as_array().unwrap();
        all.iter().find(|role| role["id"] == id).unwrap().clone()
    };
    assert_eq!(find("role-games")["people"], 1);
    assert_eq!(find("role-games")["defaults"], Value::Null);
    assert_eq!(find("artist")["defaults"], json!(["manage_emotes"]));
    // Only the owner changes and deletes roles, and the built-in ones stay.
    let delete = reqwest::Method::DELETE;
    let path = |id: &str| format!("{roles}/{id}");
    let own = path("role-games");
    assert_eq!(taras.json(delete.clone(), &own, None).await.0, 403);
    let vip = path("vip");
    assert_eq!(owner.json(delete.clone(), &vip, None).await.0, 400);
    assert_eq!(owner.json(delete.clone(), &own, None).await.0, 200);
    assert_eq!(owner.json(delete, &own, None).await.0, 404);
    assert_eq!(taras.get("/api/v1/admin/rules").await.0, 403);
    let me = taras.get("/api/v1/me").await.1;
    assert_eq!(me["viewer"]["roles"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn kept_clips_keep_to_the_limits_and_go_away_for_their_author_or_a_moderator() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (olena, olena_id) = signed_in_viewer(&h, "olena").await;
    // The imitation of GitHub knows three people: Олена, a look-alike name and Тарас.
    let (other, _) = signed_in_viewer(&h, "lookalike").await;
    let (taras, taras_id) = signed_in_viewer(&h, "taras").await;
    let roles = json!({"roles": ["moderator"], "filter_exempt": false});
    assert_eq!(
        owner
            .put(&format!("/api/v1/admin/people/{taras_id}"), roles)
            .await
            .0,
        200
    );
    // Two clips Олена kept; making a real one needs a stream, so the rows are written directly.
    let author = olena_id.clone();
    let ids: Vec<i64> = h
        .app
        .db
        .run(move |db| {
            let mut ids = Vec::new();
            for title in ["Перший", "Другий"] {
                db.execute(
                    "INSERT INTO kept_clips (person_id, title, duration_ms, bytes, created_at)
                     VALUES (?1, ?2, 5000, 1000, 1)",
                    (&author, title),
                )?;
                ids.push(db.last_insert_rowid());
            }
            Ok(ids)
        })
        .await
        .unwrap();
    let path = |id: i64| format!("/api/v1/kept-clips/{id}");
    let delete = reqwest::Method::DELETE;
    // The link to one clip opens it, and a messenger shows its title.
    let (status, clip) = other.get(&path(ids[0])).await;
    assert_eq!((status, &clip["title"]), (200, &json!("Перший")));
    let link = format!("/clips?id={}", ids[0]);
    let html = |link: String| {
        let other = &other;
        async move {
            let page = other.raw(reqwest::Method::GET, &link, None).await;
            page.text().await.unwrap()
        }
    };
    let shown = html(link.clone()).await;
    assert!(shown.contains("og:title\" content=\"Перший · "));
    assert!(shown.contains(&format!("kept-clips/{}/video\">", ids[0])));
    // Another viewer may not delete it, the author may, a moderator may delete anyone's.
    assert_eq!(other.json(delete.clone(), &path(ids[0]), None).await.0, 403);
    assert_eq!(olena.json(delete.clone(), &path(ids[0]), None).await.0, 200);
    assert_eq!(olena.json(delete.clone(), &path(ids[0]), None).await.0, 404);
    assert_eq!(other.get(&path(ids[0])).await.0, 404);
    assert!(!html(link).await.contains("Перший"));
    assert_eq!(taras.json(delete, &path(ids[1]), None).await.0, 200);
    let left: i64 = h
        .app
        .db
        .run(|db| db.query_row("SELECT COUNT(*) FROM kept_clips", [], |row| row.get(0)))
        .await
        .unwrap();
    assert_eq!(left, 0);

    // Before a clip is kept: a disk below the owner's floor refuses it, and so does the daily
    // limit of a viewer, both before the clip itself is looked for.
    let keep = json!({"title": "Третій"});
    let mut settings = owner.get("/api/v1/admin/recordings").await.1["settings"].clone();
    settings["min_free_gb"] = json!(100_000);
    assert_eq!(
        owner
            .put("/api/v1/admin/recordings", settings.clone())
            .await
            .0,
        200
    );
    let (status, full) = olena.post("/api/v1/clips/77/keep", keep.clone()).await;
    assert_eq!(status, 400);
    assert!(full.to_string().contains("замало вільного місця"), "{full}");
    settings["min_free_gb"] = json!(1);
    settings["clips_per_day"] = json!(2);
    assert_eq!(owner.put("/api/v1/admin/recordings", settings).await.0, 200);
    let author = olena_id.clone();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let now = i64::try_from(now).unwrap();
    h.app
        .db
        .run(move |db| {
            for title in ["Сьогодні 1", "Сьогодні 2"] {
                db.execute(
                    "INSERT INTO kept_clips (person_id, title, duration_ms, bytes, created_at)
                     VALUES (?1, ?2, 5000, 1000, ?3)",
                    (&author, title, now),
                )?;
            }
            Ok(())
        })
        .await
        .unwrap();
    let (status, limited) = olena.post("/api/v1/clips/77/keep", keep).await;
    assert_eq!(status, 400);
    assert!(limited.to_string().contains("на добу (2)"), "{limited}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panel_keeps_its_picture_width_and_description() {
    let h = harness().await;
    let owner = owner(&h).await;
    let uploaded: Value = owner
        .client
        .post(format!(
            "{}/api/v1/admin/channel-image/panel?mode=manual",
            h.base
        ))
        .header("Origin", &h.base)
        .header("Cookie", owner.cookie_header())
        .body(png_file(320, 160))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let hash = uploaded["hash"].as_str().unwrap().to_owned();
    // A panel's picture changes neither the channel's picture nor its banner (В-572).
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    assert_ne!(settings["channel_avatar"], json!(hash));
    settings["panels"] = json!([
        {"title": "Розклад", "text": "# Щовечора", "link_url": "https://example.org/plan",
         "link_title": "", "wide": true, "image": hash, "image_alt": " Таблиця етерів "},
        {"title": "Друга", "text": "", "link_url": "", "link_title": "", "image": "../secret.key"}
    ]);
    let (status, body) = owner.put("/api/v1/admin/settings", settings).await;
    assert_eq!(status, 200, "{body}");
    let panels = Browser::new(&h.base).get("/api/v1/channel").await.1["panels"].clone();
    assert_eq!(
        (
            &panels[0]["image"],
            &panels[0]["image_alt"],
            &panels[0]["wide"]
        ),
        (&json!(hash), &json!("Таблиця етерів"), &json!(true))
    );
    assert_eq!(
        panels[1]["image"],
        Value::Null,
        "only a stored picture's hash is kept"
    );
    assert_eq!(panels[1]["wide"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_chooses_where_pages_show_the_running_choice() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    // Both places until the streamer chooses (В-636).
    assert_eq!(
        olena.get("/api/v1/votes").await.1["place"],
        json!({"above_chat": true, "over_video": true})
    );
    let only_video = json!({"above_chat": false, "over_video": true});
    assert_eq!(
        olena
            .put("/api/v1/admin/votes-place", only_video.clone())
            .await
            .0,
        403
    );
    let mut socket = olena.socket().await;
    assert_eq!(
        owner
            .put("/api/v1/admin/votes-place", only_video.clone())
            .await
            .0,
        200
    );
    expect(&mut socket, |frame| frame["t"] == "votes_changed").await;
    assert_eq!(olena.get("/api/v1/votes").await.1["place"], only_video);
    assert_eq!(owner.get("/api/v1/admin/votes-place").await.1, only_video);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tomato_costs_the_set_price_lands_where_aimed_and_waits_for_the_pause() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let person = olena.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(olena.get("/api/v1/tomatoes").await.1["enabled"], false);
    let (status, closed) = olena
        .post("/api/v1/tomatoes", json!({"x": 500, "y": 500}))
        .await;
    assert_eq!(status, 400);
    assert!(closed.to_string().contains("не вмикав"), "{closed}");

    // Only the owner sets them, within limits.
    let on = json!({"enabled": true, "price": 5, "pause_seconds": 30});
    assert_eq!(olena.put("/api/v1/admin/tomatoes", on.clone()).await.0, 403);
    let (status, refused) = owner
        .put(
            "/api/v1/admin/tomatoes",
            json!({"enabled": true, "price": 20_000, "pause_seconds": 30}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("10 000"), "{refused}");
    assert_eq!(owner.put("/api/v1/admin/tomatoes", on).await.0, 200);
    let offer = olena.get("/api/v1/tomatoes").await.1;
    assert_eq!(
        (&offer["enabled"], &offer["price"]),
        (&json!(true), &json!(5))
    );

    // Nobody is live in the test, so a throw through the page waits for a stream.
    let (status, offline) = olena
        .post("/api/v1/tomatoes", json!({"x": 500, "y": 500}))
        .await;
    assert_eq!(status, 400);
    assert!(offline.to_string().contains("під час етеру"), "{offline}");

    // During a stream: an empty wallet refuses, and the refusal does not start the pause.
    let throw = || syrnykcast::tomatoes::throw(&h.app, &person, "Олена", 500, 1250, true);
    let poor = throw().await.unwrap().unwrap_err();
    assert!(poor.to_string().contains("помідор коштує 5"), "{poor}");
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 12}),
        )
        .await;
    let mut socket = olena.socket().await;
    let thrown = throw().await.unwrap().unwrap();
    assert_eq!(
        (thrown.x, thrown.y),
        (500, 1000),
        "a spot past the edge stays on the picture"
    );
    let frame = expect(&mut socket, |frame| frame["t"] == "tomato").await;
    assert_eq!(
        (&frame["throw"]["name"], &frame["throw"]["x"]),
        (&json!("Олена"), &json!(500))
    );
    let wallet = olena.get("/api/v1/me/subscription").await.1;
    assert_eq!(wallet["balance"], 7, "{wallet}");
    let soon = throw().await.unwrap().unwrap_err();
    assert!(
        matches!(soon, syrnykcast::tomatoes::ThrowRefusal::TooSoon(_)),
        "{soon}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_privatbank_envelope_shows_its_link_qr_code_and_the_sums_the_owner_enters() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(olena.get("/api/v1/goal").await.1["envelope"], Value::Null);

    // Only a link to the bank's own sites is taken, and only from the owner.
    let look_alike = json!({"url": "https://privat24.ua.example.com/send/abc"});
    let (status, refused) = owner.put("/api/v1/admin/privat-envelope", look_alike).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("privat24.ua"), "{refused}");
    let envelope = json!({"title": " На  дрон ", "url": "https://www.privat24.ua/send/abc123",
        "raised": 1500, "goal": 10000});
    assert_eq!(
        olena
            .put("/api/v1/admin/privat-envelope", envelope.clone())
            .await
            .0,
        403
    );
    let (status, saved) = owner.put("/api/v1/admin/privat-envelope", envelope).await;
    assert_eq!(status, 200, "{saved}");
    let shown = olena.get("/api/v1/goal").await.1["envelope"].clone();
    assert_eq!(
        (&shown["title"], &shown["url"], &shown["percent"]),
        (
            &json!("На дрон"),
            &json!("https://www.privat24.ua/send/abc123"),
            &json!(15)
        ),
        "{shown}"
    );
    assert!(shown["qr"]["size"].as_u64().is_some_and(|size| size >= 21));
    // The same code for the stream screen, at /qr?for=envelope.
    let codes = olena.get("/api/v1/qr").await.1;
    assert_eq!(
        codes["envelope"]["url"],
        "https://www.privat24.ua/send/abc123"
    );

    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                "/api/v1/admin/privat-envelope",
                None
            )
            .await
            .0,
        200
    );
    assert_eq!(olena.get("/api/v1/goal").await.1["envelope"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn transfers_to_a_privatbank_sole_trader_account_count_as_donations() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let code = olena.get("/api/v1/me/subscription").await.1["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let transfer = |reference: &str, sum: &str, purpose: &str| {
        json!({"REF": reference, "REFN": 1, "TRANTYPE": "C", "PR_PR": "r", "SUM": sum,
               "CCY": "UAH", "OSND": purpose, "AUT_CNTR_NAM": "Тарас Шевчук"})
    };
    // Before connecting: a donation with Олена's code, counted into her wallet without a line.
    h.mock.lock().unwrap().privat_statement.push(transfer(
        "OLD",
        "20.00",
        &format!("донат {code}"),
    ));

    let account = "UA21 3052 9900 0002 6000 0000 0000 1";
    let (status, refused) = owner
        .put(
            "/api/v1/admin/privatbank",
            json!({"token": "wrong", "account": account}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("не прийняв"), "{refused}");
    let (status, refused) = owner
        .put(
            "/api/v1/admin/privatbank",
            json!({"token": PRIVAT_TOKEN, "account": "5168 7420 1234 5678"}),
        )
        .await;
    assert_eq!(status, 400, "a card number is no account: {refused}");
    assert_eq!(
        olena
            .put(
                "/api/v1/admin/privatbank",
                json!({"token": PRIVAT_TOKEN, "account": account})
            )
            .await
            .0,
        403
    );
    let (status, connected) = owner
        .put(
            "/api/v1/admin/privatbank",
            json!({"token": PRIVAT_TOKEN, "account": account}),
        )
        .await;
    assert_eq!(status, 200, "{connected}");
    assert_eq!(connected["account_end"], "0001");
    assert!(!connected.to_string().contains(PRIVAT_TOKEN));
    // With subscriptions on and the account's details written for viewers, the «Підписатися»
    // window opens without Donatello or a jar: the server credits such transfers itself.
    let mut tiers = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    tiers["enabled"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/subscriptions", tiers).await.0, 200);
    assert_eq!(olena.get("/api/v1/subscriptions").await.1["enabled"], false);
    let mut currency = owner.get("/api/v1/admin/currency").await.1;
    currency["transfer_details"] = json!("IBAN UA213052990000026000000000001, ФОП Олена");
    assert_eq!(owner.put("/api/v1/admin/currency", currency).await.0, 200);
    let offer = olena.get("/api/v1/subscriptions").await.1;
    assert_eq!(
        (&offer["enabled"], &offer["transfer_auto"]),
        (&json!(true), &json!(true)),
        "{offer}"
    );
    eventually("the old donation in the wallet", || {
        h.mock.lock().unwrap().privat_statement.len() == 1
    })
    .await;
    let mut balance = Value::Null;
    for _ in 0..50 {
        balance = olena.get("/api/v1/me/subscription").await.1["balance"].clone();
        if balance == 20 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(balance, 20, "the code in the purpose tops up the wallet");

    // New transfers: a client's payment is no donation; a «донат» is, with neither the payer's
    // name nor the purpose in the chat.
    let mut staff = owner.socket().await;
    {
        let mut mock = h.mock.lock().unwrap();
        mock.privat_statement
            .push(transfer("CLIENT", "5000.00", "Оплата за договором 7"));
        mock.privat_statement.push(
            json!({"REF": "OUT", "REFN": 1, "TRANTYPE": "D", "PR_PR": "r", "SUM": "10.00",
                         "CCY": "UAH", "OSND": "донат"}),
        );
        mock.privat_statement
            .push(transfer("NEW", "150.50", "Донат на дрон від Тараса"));
    }
    let line = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["detail"] == "ПриватБанк"
    })
    .await;
    assert_eq!(line["message"]["author"], "Анонім", "{line}");
    assert_eq!(line["message"]["notice"]["amount"], "150,50\u{a0}₴");
    assert_eq!(line["message"]["text"], "", "{line}");
    assert!(!line.to_string().contains("Тарас"), "{line}");
    tokio::time::sleep(Duration::from_millis(700)).await;
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    let ids: Vec<String> = db
        .prepare("SELECT id FROM messages WHERE id LIKE 'privat-%'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        ids,
        ["privat-NEW-1"],
        "one line, read again without repeats"
    );

    // The owner shows the purpose: it comes without the wallet code.
    let (status, changed) = owner
        .put(
            "/api/v1/admin/privatbank",
            json!({"account": account, "show_purpose": true}),
        )
        .await;
    assert_eq!(status, 200, "the saved token is kept: {changed}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    h.mock.lock().unwrap().privat_statement.push(transfer(
        "THIRD",
        "30.00",
        &format!("Донат {code} дякую"),
    ));
    let line = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["id"] == "privat-THIRD-1"
    })
    .await;
    assert_eq!(line["message"]["text"], "Донат дякую", "{line}");

    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/privatbank", None)
            .await
            .0,
        200
    );
    assert_eq!(owner.get("/api/v1/admin/privatbank").await.1, Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_monobank_jar_brings_its_top_ups_into_the_chat_wallets_and_the_goal() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let code = olena.get("/api/v1/me/subscription").await.1["code"]
        .as_str()
        .unwrap()
        .to_owned();

    // A wrong token is refused in plain words; the right one lists the jars to pick from.
    let (status, refused) = owner
        .post(
            "/api/v1/admin/monobank/jars",
            json!({"token": "wrong-token"}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("не прийняв"), "{refused}");
    assert_eq!(
        olena
            .post("/api/v1/admin/monobank/jars", json!({"token": MONO_TOKEN}))
            .await
            .0,
        403
    );
    let (status, listed) = owner
        .post("/api/v1/admin/monobank/jars", json!({"token": MONO_TOKEN}))
        .await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["jars"][0]["title"], "На дрон");
    assert_eq!(
        (&listed["jars"][0]["balance"], &listed["jars"][0]["goal"]),
        (&json!(1500), &json!(10000))
    );
    assert_eq!(listed["jars"][1]["hryvnias"], false);
    let (status, refused) = owner
        .put(
            "/api/v1/admin/monobank",
            json!({"token": MONO_TOKEN, "jar_id": "jar-elsewhere"}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("Цієї банки"), "{refused}");
    let (status, connected) = owner
        .put(
            "/api/v1/admin/monobank",
            json!({"token": MONO_TOKEN, "jar_id": "jar-drone"}),
        )
        .await;
    assert_eq!(status, 200, "{connected}");
    assert_eq!(connected["jar_title"], "На дрон");
    // Picking the jar used the list already read: monobank answers once a minute.
    assert_eq!(h.mock.lock().unwrap().mono_info_calls, 1);
    // Viewers see how full the jar is and where to top it up, unless the streamer hides it.
    let jar = olena.get("/api/v1/goal").await.1["jar"].clone();
    assert_eq!(
        (&jar["title"], &jar["raised"], &jar["goal"], &jar["percent"]),
        (&json!("На дрон"), &json!(1500), &json!(10000), &json!(15)),
        "{jar}"
    );
    assert_eq!(jar["url"], "https://send.monobank.ua/jar/abc");
    // The «Підписатися» window offers the jar for topping up a wallet with the code.
    assert_eq!(
        olena.get("/api/v1/subscriptions").await.1["monobank_url"],
        "https://send.monobank.ua/jar/abc"
    );
    let hide = json!({"shown": false});
    assert_eq!(
        olena
            .put("/api/v1/admin/monobank/shown", hide.clone())
            .await
            .0,
        403
    );
    assert_eq!(owner.put("/api/v1/admin/monobank/shown", hide).await.0, 200);
    assert_eq!(olena.get("/api/v1/goal").await.1["jar"], Value::Null);
    assert_eq!(
        owner.get("/api/v1/admin/monobank").await.1["jar_shown"],
        false
    );
    assert_eq!(
        owner
            .put("/api/v1/admin/monobank/shown", json!({"shown": true}))
            .await
            .0,
        200
    );
    assert_eq!(
        owner
            .post("/api/v1/admin/goal", json!({"target": 1000}))
            .await
            .0,
        200
    );

    // A top-up with Олена's code: a «Підтримка» line without the donor's name or the code, the
    // wallet and the goal grow; money going out of the jar is no donation.
    let mut staff = owner.socket().await;
    let now_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    {
        let mut mock = h.mock.lock().unwrap();
        mock.mono_statement
            .push(json!({"id": "out-1", "time": now_s, "amount": -5000,
            "currencyCode": 980, "description": "Переказ"}));
        mock.mono_statement.push(json!({"id": "m1", "time": now_s, "amount": 15050,
            "currencyCode": 980, "comment": format!("на дрон {code}"), "description": "Від: Тарас"}));
    }
    let line = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["detail"] == "monobank"
    })
    .await;
    assert_eq!(line["message"]["author"], "Анонім", "{line}");
    assert_eq!(line["message"]["text"], "на дрон");
    assert_eq!(line["message"]["notice"]["amount"], "150,50\u{a0}₴");
    assert!(!line.to_string().contains("Тарас"), "{line}");
    let mut balance = Value::Null;
    for _ in 0..50 {
        balance = olena.get("/api/v1/me/subscription").await.1["balance"].clone();
        if balance == 150 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(balance, 150, "the wallet is topped up from the code");
    assert_eq!(owner.get("/api/v1/goal").await.1["goal"]["raised"], 150);

    // Reading again repeats nothing.
    tokio::time::sleep(Duration::from_millis(700)).await;
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    let lines: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM messages WHERE id LIKE 'mono-%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(lines, 1);
    let status = owner.get("/api/v1/admin/monobank").await.1;
    assert_eq!(
        (&status["connected"], &status["instant"]),
        (&json!(true), &json!(true)),
        "{status}"
    );

    // monobank pushes a top-up to the secret address the server gave it: the line comes at once,
    // and the same movement read again or pushed twice counts once.
    let hook = h.mock.lock().unwrap().mono_hook.clone().unwrap();
    let path = url::Url::parse(&hook).unwrap().path().to_owned();
    assert!(path.starts_with("/api/v1/monobank/hook/"), "{path}");
    let stranger = Browser::new(&h.base);
    assert_eq!(
        stranger.get(&path).await.0,
        200,
        "monobank's check of the address"
    );
    assert_eq!(stranger.get("/api/v1/monobank/hook/guess").await.0, 404);
    let pushed = json!({"type": "StatementItem", "data": {"account": "jar-drone", "statementItem": {
        "id": "m2", "time": now_s, "amount": 2000, "currencyCode": 980, "comment": "ще трохи"}}});
    assert_eq!(
        stranger
            .post("/api/v1/monobank/hook/guess", pushed.clone())
            .await
            .0,
        404
    );
    let other_account = json!({"type": "StatementItem", "data": {"account": "card-1", "statementItem": {
        "id": "c1", "time": now_s, "amount": 99_900, "currencyCode": 980, "comment": "зарплата"}}});
    assert_eq!(stranger.post(&path, other_account).await.0, 200);
    // The bank's servers send no `Origin`: the secret address is what lets the push in.
    let bank = reqwest::Client::new();
    let push = |path: &str| bank.post(format!("{}{path}", h.base)).json(&pushed).send();
    assert_eq!(push(&path).await.unwrap().status(), 200);
    assert_eq!(
        push("/api/v1/monobank/hook/guess").await.unwrap().status(),
        404
    );
    for _ in 0..2 {
        assert_eq!(stranger.post(&path, pushed.clone()).await.0, 200);
    }
    let second = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["detail"] == "monobank"
    })
    .await;
    assert_eq!(second["message"]["text"], "ще трохи", "{second}");
    h.mock
        .lock()
        .unwrap()
        .mono_statement
        .push(json!({"id": "m2", "time": now_s,
        "amount": 2000, "currencyCode": 980, "comment": "ще трохи"}));
    tokio::time::sleep(Duration::from_millis(700)).await;
    let lines: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM messages WHERE id LIKE 'mono-%'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(lines, 2, "the other account and the repeats add nothing");

    // A choice by a code (В-578) next to the wallet's code: both work, the chat shows neither. The
    // jar's address is known from monobank.
    let panel = owner.get("/api/v1/admin/jar/choices").await.1;
    let mut settings = panel["settings"].clone();
    settings["enabled"] = json!(true);
    let saved = owner.put("/api/v1/admin/jar/choices", settings).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
    let bell = json!({"title": "Дзвін", "sound": {"type": "chime"}});
    let bell = owner.post("/api/v1/admin/jar/sounds", bell).await.1;
    let offer = stranger.get("/api/v1/jar/choices").await.1;
    assert_eq!(offer["url"], "https://send.monobank.ua/jar/abc", "{offer}");
    assert_eq!(offer["sound"]["items"][0]["code"], bell["code"], "{offer}");
    let comment = format!(
        "{} {} ура",
        bell["code"].as_str().unwrap(),
        code.to_lowercase()
    );
    let chosen = json!({"type": "StatementItem", "data": {"account": "jar-drone", "statementItem": {
        "id": "m3", "time": now_s, "amount": 5000, "currencyCode": 980, "comment": comment}}});
    assert_eq!(stranger.post(&path, chosen).await.0, 200);
    let third = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["detail"] == "monobank"
    })
    .await;
    assert_eq!(third["message"]["text"], "ура", "{third}");
    assert_eq!(
        third["message"]["notice"]["choice"],
        json!({"sound": {"type": "chime"}}),
        "{third}"
    );
    assert_eq!(olena.get("/api/v1/me/subscription").await.1["balance"], 200);

    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/monobank", None)
            .await
            .0,
        200
    );
    assert_eq!(owner.get("/api/v1/admin/monobank").await.1, Value::Null);
}

/// A donation written into the file by the other program reaches the pages for OBS exactly once,
/// and with a file named in the settings the site takes no monobank token (В-626).
#[tokio::test(flavor = "multi_thread")]
async fn a_monobank_file_brings_each_donation_to_the_alerts_once() {
    let folder = std::env::temp_dir().join(format!(
        "syrnyk-jar-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    let file = folder.join("own/donations.json");
    std::fs::create_dir_all(folder.join("own")).unwrap();
    let write = |rows: &[Value]| {
        let next = file.with_extension("next");
        let content = json!({"account": "ПОТАЄМНЕ", "rows": rows}).to_string();
        std::fs::write(&next, content).unwrap();
        std::fs::rename(&next, &file).unwrap();
    };
    let settings = format!("monobank_file = '{}'", file.display());
    let h = harness_configured(None, None, true, None, &settings).await;
    let owner = owner(&h).await;
    let state = async |wanted: &str| {
        for _ in 0..100 {
            let state = owner.get("/api/v1/admin/monobank").await.1;
            if state.to_string().contains(wanted) {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the panel never said {wanted}");
    };

    // No file yet: the panel says so, and the site works.
    let missing = state("ще немає").await;
    assert_eq!(missing["connected"], false, "{missing}");
    assert_eq!(missing["file"]["name"], "donations.json");
    let viewer = Browser::new(&h.base);
    assert_eq!(viewer.get("/api/v1/goal").await.0, 200);
    assert_eq!(viewer.get("/api/v1/admin/monobank").await.0, 401);

    // No token is taken, and only the settings file turns this way off.
    let token = json!({"token": MONO_TOKEN, "jar_id": "jar-drone"});
    for (status, answer) in [
        owner
            .post("/api/v1/admin/monobank/jars", token.clone())
            .await,
        owner.put("/api/v1/admin/monobank", token).await,
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/monobank", None)
            .await,
    ] {
        assert_eq!(status, 400, "{answer}");
        assert!(answer.to_string().contains("monobank_file"), "{answer}");
    }

    // The page for OBS listens without signing in. The donation is made after the site started.
    let mut obs = viewer.socket().await;
    let now_s = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    let old = json!({"id": "00000000000a", "at": now_s - 86_400, "sum": 100_000, "text": "давно"});
    let fresh = json!({"id": "5f0c1a2b3d4e", "at": now_s, "sum": 5_050,
        "text": "<img src=x onerror=alert(1)> дякую"});
    let broken = json!({"id": "5f0c1a2b3d4e", "at": "зараз", "sum": 5_000, "text": "ПОТАЄМНЕ"});
    write(&[old.clone(), broken.clone(), fresh.clone()]);
    let line = expect(&mut obs, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(line["message"]["id"], "mono-5f0c1a2b3d4e", "{line}");
    assert_eq!(line["message"]["author"], "Анонім");
    assert_eq!(
        line["message"]["text"],
        "<img src=x onerror=alert(1)> дякую"
    );
    assert_eq!(line["message"]["notice"]["amount"], "50,50\u{a0}₴");
    assert_eq!(line["message"]["notice"]["detail"], "monobank");

    // The same rows in new files, a damaged file in between and a restart of the reader: whatever
    // the page for OBS hears next is the next donation.
    for _ in 0..3 {
        write(&[old.clone(), broken.clone(), fresh.clone()]);
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    std::fs::write(&file, "{\"rows\": [ПОТАЄМНЕ").unwrap();
    let damaged = state("пошкоджено").await;
    assert!(!damaged.to_string().contains("ПОТАЄМНЕ"), "{damaged}");
    write(&[old.clone(), broken.clone(), fresh.clone()]);
    let working = state("\"connected\":true").await;
    assert_eq!(working["file"]["skipped"], 1, "{working}");
    assert!(working["checked_at"].as_i64().unwrap() >= now_s * 1000);
    assert!(working["file"]["written_at"].as_i64().unwrap() >= now_s * 1000 - 2000);
    assert!(!working.to_string().contains("own/"), "{working}");
    syrnykcast::monobank::resume(&h.app).await.unwrap();
    let next = json!({"id": "5f0c1a2b3d4f", "at": now_s, "sum": 100, "text": "ще"});
    write(&[old, broken, fresh, next]);
    let line = expect(&mut obs, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(line["message"]["id"], "mono-5f0c1a2b3d4f", "{line}");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Codes in the comments of a jar's top-ups (В-578, В-629): a GIF, a sound, a vote and a video start
/// only for a code the site gave out, from the streamer's least sum, once, and the code itself is
/// shown nowhere. Whatever is wrong with a code, the donation stays an ordinary one.
#[tokio::test(flavor = "multi_thread")]
async fn codes_in_jar_comments_start_what_the_viewer_chose() {
    let folder = std::env::temp_dir().join(format!(
        "syrnyk-jar-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    let file = folder.join("own/donations.json");
    std::fs::create_dir_all(folder.join("own")).unwrap();
    let settings = format!("monobank_file = '{}'", file.display());
    let h = harness_configured(None, None, true, None, &settings).await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let guest = Browser::new(&h.base);
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let mut obs = guest.socket().await;
    let now_s = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    let rows = std::sync::Mutex::new(Vec::new());
    let donate = |sum: i64, text: String, at: i64| {
        let mut rows = rows.lock().unwrap();
        let id = format!("5f0c1a2b{:04x}", rows.len());
        rows.push(json!({"id": id, "at": at, "sum": sum * 100, "text": text}));
        let next = file.with_extension("next");
        std::fs::write(&next, json!({"rows": *rows}).to_string()).unwrap();
        std::fs::rename(&next, &file).unwrap();
    };
    // The next donation as the page for OBS hears it.
    async fn heard(obs: &mut Socket) -> Value {
        let line = expect(obs, |frame| {
            frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
        })
        .await;
        line["message"].clone()
    }
    let last = async || owner.get("/api/v1/admin/jar/choices").await.1["last"][0].clone();

    // Off on a new site: no window, and the words of a donation stay as they are.
    assert_eq!(guest.get("/api/v1/jar/choices").await.0, 404);
    assert_eq!(guest.get("/api/v1/goal").await.1["jar_choice"], Value::Null);
    donate(50, "zmgwkwyq гарного етеру".into(), now_s);
    assert_eq!(heard(&mut obs).await["text"], "zmgwkwyq гарного етеру");

    // The settings are the owner's, and the button leads only to monobank.
    assert_eq!(guest.get("/api/v1/admin/jar/choices").await.0, 401);
    assert_eq!(olena.get("/api/v1/admin/jar/choices").await.0, 403);
    let panel = owner.get("/api/v1/admin/jar/choices").await.1;
    assert_eq!(panel["settings"]["enabled"], false, "{panel}");
    assert_eq!(panel["jar"]["connected"], true, "{panel}");
    assert_eq!(panel["alert"]["on"], true, "{panel}");
    let mut wanted = panel["settings"].clone();
    wanted["enabled"] = json!(true);
    wanted["video"] = json!({"on": true, "least": 100});
    wanted["vote"]["least"] = json!(10);
    assert_eq!(
        olena
            .put("/api/v1/admin/jar/choices", wanted.clone())
            .await
            .0,
        403
    );
    wanted["jar_url"] = json!("https://example.com/jar/abc");
    let (status, refused) = owner.put("/api/v1/admin/jar/choices", wanted.clone()).await;
    assert_eq!(status, 400, "{refused}");
    wanted["jar_url"] = json!("send.monobank.ua/jar/abc?utm=1");
    let (status, panel) = owner.put("/api/v1/admin/jar/choices", wanted.clone()).await;
    assert_eq!((status, &panel["open"]), (200, &json!(true)), "{panel}");
    assert_eq!(
        guest.get("/api/v1/goal").await.1["jar_choice"],
        json!({"title": "", "url": "https://send.monobank.ua/jar/abc"})
    );
    let empty = guest.get("/api/v1/jar/choices").await.1;
    for kind in ["gif", "sound", "vote", "video"] {
        assert_eq!(empty[kind], Value::Null, "{empty}");
    }

    // A GIF, a sound, a poll and open requests: now there is something to choose.
    let upload = owner
        .client
        .post(format!(
            "{}/api/v1/admin/stickers/kotyk?mode=manual",
            h.base
        ))
        .header("Origin", &h.base)
        .header("Cookie", owner.cookie_header())
        .body(png_file(200, 200))
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), 200);
    let steel = json!({"title": " Оплески  залу ", "sound": {"type": "library", "id": "steel-04"}});
    assert_eq!(
        olena
            .post("/api/v1/admin/jar/sounds", steel.clone())
            .await
            .0,
        403
    );
    for wrong in [
        json!({"title": " ", "sound": {"type": "chime"}}),
        json!({"title": "Тиша", "sound": {"type": "none"}}),
        json!({"title": "Чуже", "sound": {"type": "library", "id": "../steel-04"}}),
        json!({"title": "Чуже", "sound": {"type": "file", "name": "../../secret"}}),
    ] {
        let (status, answer) = owner.post("/api/v1/admin/jar/sounds", wrong).await;
        assert_eq!(status, 400, "{answer}");
    }
    let sound = owner.post("/api/v1/admin/jar/sounds", steel).await.1;
    assert_eq!(sound["title"], "Оплески залу", "{sound}");
    let poll =
        json!({"question": "Куди далі?", "options": ["Ліс", "Море"], "duration_seconds": 300});
    assert_eq!(owner.post("/api/v1/votes/poll", poll).await.0, 200);
    let mut requests = owner.get("/api/v1/admin/requests").await.1["settings"].clone();
    requests["enabled"] = json!(true);
    requests["only_live"] = json!(false);
    assert_eq!(
        owner
            .put("/api/v1/admin/requests", requests.clone())
            .await
            .0,
        200
    );
    let offer = guest.get("/api/v1/jar/choices").await.1;
    assert_eq!(offer["signed_in"], false, "{offer}");
    assert_eq!(offer["comment_chars"], 160);
    assert_eq!(offer["gif"]["items"][0]["name"], "kotyk", "{offer}");
    assert_eq!(offer["sound"]["items"][0]["code"], sound["code"]);
    assert_eq!(offer["vote"]["items"][1]["text"], "Море", "{offer}");
    assert_eq!(offer["video"]["max_s"], 60);
    // The codes stay the same for everybody.
    let again = olena.get("/api/v1/jar/choices").await.1;
    assert_eq!(again["signed_in"], true);
    for kind in ["gif", "sound", "vote"] {
        assert_eq!(again[kind], offer[kind]);
    }
    let code = |value: &Value| value["code"].as_str().unwrap().to_owned();
    let gif = code(&offer["gif"]["items"][0]);
    let clap = code(&sound);
    let sea = code(&offer["vote"]["items"][1]);
    let hash = offer["gif"]["items"][0]["hash"].clone();

    // A GIF and a sound with words: the alert gets both, nobody sees the codes.
    donate(
        20,
        format!("{gif} {} гарного етеру", clap.to_uppercase()),
        now_s,
    );
    let line = heard(&mut obs).await;
    assert_eq!(line["text"], "гарного етеру", "{line}");
    assert_eq!(line["notice"]["choice"]["picture"], hash);
    assert_eq!(
        line["notice"]["choice"]["sound"],
        json!({"type": "library", "id": "steel-04"})
    );
    assert!(!line.to_string().contains(&gif), "{line}");
    let outcome = last().await;
    assert_eq!(
        (&outcome["ok"], &outcome["title"]),
        (&json!(true), &json!("Оплески залу")),
        "{outcome}"
    );

    // A typo, a code nobody gave out and a sum below the least one: an ordinary donation.
    let mut typo: Vec<char> = gif.chars().collect();
    typo[7] = if typo[7] == '7' { '8' } else { '7' };
    donate(
        20,
        format!("{} ура", typo.iter().collect::<String>()),
        now_s,
    );
    let line = heard(&mut obs).await;
    assert_eq!(line["text"], "ура", "{line}");
    assert_eq!(line["notice"]["choice"], Value::Null, "{line}");
    assert_eq!(last().await["reason"], "код із помилкою");
    donate(19, gif.clone(), now_s);
    let line = heard(&mut obs).await;
    assert_eq!(
        (&line["text"], &line["notice"]["choice"]),
        (&json!(""), &Value::Null)
    );
    assert_eq!(last().await["reason"], "сума менша за 20 ₴");

    // One donation is one vote whatever its sum; it is told apart from the free ones.
    let vote = json!({"option": 1, "count": 1});
    assert_eq!(olena.post("/api/v1/votes/poll/vote", vote).await.0, 200);
    donate(500, format!("{sea} {sea}"), now_s);
    assert_eq!(heard(&mut obs).await["text"], "");
    let answer = guest.get("/api/v1/votes").await.1["poll"]["answers"][1].clone();
    assert_eq!(
        (&answer["votes"], &answer["donated"]),
        (&json!(2), &json!(1)),
        "{answer}"
    );
    assert_eq!(answer["percent"], 100);

    // A video is for people who signed in: a code of their own, the same for the same piece.
    let piece = json!({"url": "https://youtu.be/dQw4w9WgXcQ", "start_s": 30, "end_s": 60});
    assert_eq!(guest.post("/api/v1/jar/video", piece.clone()).await.0, 401);
    let long = json!({"url": "https://youtu.be/dQw4w9WgXcQ", "start_s": 0, "end_s": 61});
    let (status, refused) = olena.post("/api/v1/jar/video", long).await;
    assert_eq!(status, 400, "{refused}");
    let strange = json!({"url": "https://example.com/v", "start_s": 0, "end_s": 30});
    assert_eq!(olena.post("/api/v1/jar/video", strange).await.0, 400);
    let video = olena.post("/api/v1/jar/video", piece.clone()).await.1;
    assert_eq!(video["title"], "Пісня для етеру", "{video}");
    assert_eq!(
        olena.post("/api/v1/jar/video", piece.clone()).await.1,
        video
    );
    let tried = json!({"comment": format!("{} {clap}", code(&video)), "sum": 100});
    assert_eq!(
        olena.post("/api/v1/admin/jar/check", tried.clone()).await.0,
        403
    );
    let tried = owner.post("/api/v1/admin/jar/check", tried).await.1;
    assert_eq!(tried["outcomes"][0]["ok"], true, "{tried}");
    assert_eq!(tried["outcomes"][1]["ok"], false, "{tried}");
    let queue = async || {
        owner.get("/api/v1/requests").await.1["queue"]
            .as_array()
            .unwrap()
            .clone()
    };
    assert_eq!(queue().await.len(), 0, "a check starts nothing");
    donate(100, format!("{} {clap} на вечір", code(&video)), now_s);
    let line = heard(&mut obs).await;
    assert_eq!(line["text"], "на вечір", "{line}");
    assert_eq!(
        line["notice"]["choice"],
        Value::Null,
        "a video has its own sound"
    );
    let waiting = queue().await;
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(waiting[0]["person_name"], "Олена", "{waiting:?}");
    assert_eq!(
        (&waiting[0]["start_s"], &waiting[0]["end_s"]),
        (&json!(30), &json!(60))
    );
    // The code is used up; the same piece may be chosen anew.
    donate(100, format!("{} {clap}", code(&video)), now_s);
    let line = heard(&mut obs).await;
    assert_eq!(
        line["notice"]["choice"]["sound"]["id"], "steel-04",
        "{line}"
    );
    assert_eq!(queue().await.len(), 1);
    let panel = owner.get("/api/v1/admin/jar/choices").await.1;
    assert!(
        panel["last"].to_string().contains("уже спрацював"),
        "{panel}"
    );
    let second = olena.post("/api/v1/jar/video", piece.clone()).await.1;
    assert_ne!(second["code"], video["code"]);

    // A refusal by the queue gives the code back, and a donation read late still orders its video.
    requests["enabled"] = json!(false);
    owner.put("/api/v1/admin/requests", requests.clone()).await;
    assert_eq!(
        guest.get("/api/v1/jar/choices").await.1["video"],
        Value::Null
    );
    donate(100, code(&second), now_s);
    heard(&mut obs).await;
    assert_eq!(queue().await.len(), 1);
    assert!(
        last().await["reason"]
            .as_str()
            .unwrap()
            .contains("вимкнено")
    );
    requests["enabled"] = json!(true);
    owner.put("/api/v1/admin/requests", requests).await;
    donate(100, code(&second), now_s);
    heard(&mut obs).await;
    assert_eq!(queue().await.len(), 2);

    // The poll is over, the sticker and the sound are gone: their codes start nothing.
    assert_eq!(owner.post("/api/v1/votes/poll/end", json!({})).await.0, 200);
    assert_eq!(
        guest.get("/api/v1/jar/choices").await.1["vote"],
        Value::Null
    );
    for path in [
        format!("/api/v1/admin/jar/sounds/{clap}"),
        "/api/v1/admin/stickers/kotyk".to_owned(),
    ] {
        let removed = owner.json(reqwest::Method::DELETE, &path, None).await;
        assert_eq!(removed.0, 200, "{path}");
    }
    donate(500, format!("{gif} {clap} {sea} дякую"), now_s);
    let line = heard(&mut obs).await;
    assert_eq!(line["text"], "дякую");
    assert_eq!(line["notice"]["choice"], Value::Null, "{line}");
    let panel = owner.get("/api/v1/admin/jar/choices").await.1;
    for index in 0..3 {
        assert_eq!(panel["last"][index]["ok"], false, "{panel}");
    }
    let answer = guest.get("/api/v1/votes").await.1["poll"]["answers"][1].clone();
    assert_eq!(answer["donated"], 1, "{answer}");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Naming a file forgets the token saved before, and its secret address stops working.
#[tokio::test(flavor = "multi_thread")]
async fn a_monobank_file_replaces_the_saved_token() {
    let folder = std::env::temp_dir().join(format!(
        "syrnyk-jar-{}",
        syrnykcast::crypto::random_id().unwrap()
    ));
    std::fs::create_dir_all(folder.join("own")).unwrap();
    let settings = format!("monobank_file = '{}/own/donations.json'", folder.display());
    let h = harness_configured(None, None, true, None, &settings).await;
    let owner = owner(&h).await;
    let secret = json!({"token": MONO_TOKEN, "jar_id": "jar-drone", "jar_title": "На дрон", "hook": "address"});
    h.app.save_secret("monobank".into(), &secret).await.unwrap();
    syrnykcast::monobank::resume(&h.app).await.unwrap();
    let kept: Option<Value> = h.app.load_secret("monobank".into()).await.unwrap();
    assert_eq!(kept, None);
    let bank = Browser::new(&h.base);
    assert_eq!(bank.get("/api/v1/monobank/hook/address").await.0, 404);
    assert_eq!(h.mock.lock().unwrap().mono_info_calls, 0);
    let state = owner.get("/api/v1/admin/monobank").await.1;
    assert_eq!(state["file"]["name"], "donations.json", "{state}");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_downloads_everything_the_site_keeps_about_them() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let anonymous = Browser::new(&h.base);
    assert_eq!(anonymous.get("/api/v1/me/data").await.0, 401);
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let mut socket = olena.socket().await;
    say(&mut socket, "мій рядок для файлу", None).await;
    expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "мій рядок для файлу"
    })
    .await;
    let code = olena.get("/api/v1/me/subscription").await.1["code"].clone();

    let file = olena
        .raw(reqwest::Method::GET, "/api/v1/me/data", None)
        .await;
    assert_eq!(file.status(), 200);
    assert!(
        file.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );
    let data: Value = file.json().await.unwrap();
    let tables = &data["tables"];
    assert_eq!(tables["people"][0]["display_name"], "Олена", "{data}");
    assert!(tables["people"][0].get("password_hash").is_none());
    assert_eq!(tables["identities"][0]["provider"], "github");
    assert!(tables["identities"][0].get("email_hash").is_none());
    assert!(
        tables["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["text"] == "мій рядок для файлу"),
        "{data}"
    );
    assert_eq!(tables["wallet_codes"][0]["code"], code);
    // Nobody else's data: the owner's account is not in Олена's file.
    let owner_id = owner.get("/api/v1/me").await.1["viewer"]["id"].clone();
    assert!(!data.to_string().contains(owner_id.as_str().unwrap()));
    // Every table that names a person is in the file or deliberately left out.
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    let named: Vec<String> = db
        .prepare(
            "SELECT m.name FROM sqlite_master m, pragma_table_info(m.name) p
             WHERE m.type = 'table' AND p.name = 'person_id'",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for table in &named {
        assert!(
            syrnykcast::my_data::TABLES
                .iter()
                .any(|(name, _, _)| name == table)
                || syrnykcast::my_data::LEFT_OUT.contains(&table.as_str()),
            "{table} is neither in the file nor left out on purpose"
        );
    }
    // The owner's file has no password hash either.
    let mine = owner.get("/api/v1/me/data").await.1;
    assert!(!mine.to_string().contains("password_hash"), "{mine}");
    assert!(!mine.to_string().contains("$argon2"), "{mine}");
}

#[tokio::test(flavor = "multi_thread")]
async fn restarts_of_the_bridge_leave_one_connection_and_the_accounts_newest_tokens() {
    use syrnyk_bridge::{AccountKind, OAuthTokens};
    use syrnykcast::linked::{load_account, restart_bridge, save_tokens};
    let h = harness().await;
    owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    // One connection for the chat and one for the streamer's own events.
    let mock = h.mock.clone();
    let open = || mock.lock().unwrap().twitch_connections;
    eventually("both connections", || open() == 2).await;
    // Settings saved several times in a row while nobody writes in the chat.
    let (first, second) = tokio::join!(restart_bridge(&h.app), restart_bridge(&h.app));
    first.unwrap();
    second.unwrap();
    restart_bridge(&h.app).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    eventually("only the newest connections", || open() == 2).await;

    let kind = AccountKind::TwitchBot;
    let linked = load_account(&h.app, kind).await.unwrap().unwrap().tokens;
    let renewed = |access: &str| OAuthTokens {
        access_token: access.into(),
        refresh_token: Some(format!("refresh-{access}")),
        ..linked.clone()
    };
    // A renewal of the account linked before this one comes late: it has nothing to replace here.
    save_tokens(&h.app, kind, &renewed("before"), renewed("late"))
        .await
        .unwrap();
    let kept = load_account(&h.app, kind).await.unwrap().unwrap().tokens;
    assert_eq!(kept.access_token, linked.access_token);
    save_tokens(&h.app, kind, &linked, renewed("next"))
        .await
        .unwrap();
    let kept = load_account(&h.app, kind).await.unwrap().unwrap().tokens;
    assert_eq!(kept.refresh_token.as_deref(), Some("refresh-next"));
}

#[tokio::test(flavor = "multi_thread")]
async fn twitch_follows_missed_while_the_site_was_off_arrive_after_a_restart() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let follower = |id: &str, name: &str, at: &str| json!({"user_id": id, "user_login": name.to_lowercase(), "user_name": name, "followed_at": at});
    let mut staff = owner.socket().await;
    let live = follower("701", "Олена", "2026-11-19T12:00:00Z");
    h.twitch_events
        .send(twitch_event("live", "channel.follow", live.clone()))
        .unwrap();
    expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["author_id"] == "701"
    })
    .await;

    // The site was off: Тарас followed meanwhile. The list also holds Олена and someone who
    // followed long before; only Тарас is new.
    h.mock.lock().unwrap().twitch_followers = vec![
        follower("702", "Тарас", "2026-11-19T15:00:00Z"),
        live,
        follower("700", "Давній", "2026-11-01T10:00:00Z"),
    ];
    syrnykcast::linked::restart_bridge(&h.app).await.unwrap();
    let caught = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "follow"
    })
    .await;
    assert_eq!(caught["message"]["author_id"], "702", "{caught}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    let stored: Vec<String> = db
        .prepare(
            "SELECT author_id FROM messages WHERE json_extract(notice, '$.kind') = 'follow'
             ORDER BY sent_at",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(stored, ["701", "702"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn follows_are_thanked_everywhere_without_offensive_names() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let mut staff = owner.socket().await;
    let follow = |n: u32, name: &str| {
        twitch_event(
            &format!("f{n}"),
            "channel.follow",
            json!({
                "user_id": format!("{}", 900 + n), "user_login": name.to_lowercase(), "user_name": name,
                "broadcaster_user_id": "100", "followed_at": "2026-11-19T12:00:00.000000000Z",
            }),
        )
    };
    let sent = |h: &Harness| -> Vec<String> {
        h.mock
            .lock()
            .unwrap()
            .twitch_sent
            .iter()
            .map(|line| line["message"].as_str().unwrap().to_owned())
            .collect()
    };
    let wait_for = |count: usize| {
        let mock = h.mock.clone();
        async move {
            eventually("the thanks on Twitch", || {
                mock.lock().unwrap().twitch_sent.len() >= count
            })
            .await;
        }
    };

    // A slur in the name: the bot thanks without it, and the staff learn why, never the name.
    h.twitch_events.send(follow(1, "StrimerPidaras")).unwrap();
    let frame = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["author_id"] == "901"
    })
    .await;
    assert_eq!(frame["message"]["notice"]["kind"], "follow");
    assert_eq!(
        frame["message"]["author"], "глядач",
        "the site never writes such a name"
    );
    wait_for(1).await;
    assert_eq!(sent(&h)[0], "[TW] Дякую за фолов!");
    let hidden = expect(&mut staff, |frame| frame["t"] == "follow_name_hidden").await;
    assert_eq!(hidden["entry"]["platform"], "twitch");
    assert_eq!(hidden["entry"]["reason"]["kind"], "built_in");
    assert!(
        !hidden.to_string().to_lowercase().contains("idar"),
        "{hidden}"
    );
    let (status, kept) = owner.get("/api/v1/mod/hidden-follow-names").await;
    assert_eq!((status, kept.as_array().map(Vec::len)), (200, Some(1)));
    assert_eq!(
        Browser::new(&h.base)
            .get("/api/v1/mod/hidden-follow-names")
            .await
            .0,
        401,
        "only the staff see hidden names"
    );

    // A clean name is written in full with the template.
    h.twitch_events.send(follow(2, "Олена")).unwrap();
    wait_for(2).await;
    assert_eq!(sent(&h)[1], "[TW] Дякую за фолов, Олена!");

    // The streamer's own template from the settings page.
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    assert_eq!(settings["follow_thanks"]["enabled"], true);
    settings["follow_thanks"]["template"] = json!("Вітаю, {name}!");
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    h.twitch_events.send(follow(3, "Petro")).unwrap();
    wait_for(3).await;
    assert_eq!(sent(&h)[2], "[TW] Вітаю, Petro!");

    // Follows close together are thanked in one line; a refused name becomes «і ще 1» (В-698).
    for (n, name) in [(4, "Тарас"), (5, "StrimerPidaras"), (6, "Оксана")] {
        h.twitch_events.send(follow(n, name)).unwrap();
    }
    wait_for(4).await;
    assert_eq!(sent(&h)[3], "[TW] Дякую за фолов: Тарас, Оксана і ще 1!");

    // A long wave is split between names into lines Twitch accepts, and no name is lost.
    let names: Vec<String> = (10..60).map(|n| format!("Глядачка_{n}")).collect();
    for (n, name) in (10..).zip(&names) {
        h.twitch_events.send(follow(n, name)).unwrap();
    }
    wait_for(6).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let lines = sent(&h)[4..].to_vec();
    assert_eq!(lines.len(), 2, "{lines:?}");
    let mut listed = Vec::new();
    for line in &lines {
        assert!(line.chars().count() <= 500, "{line}");
        let list = line
            .strip_prefix("[TW] Дякую за фолов: ")
            .and_then(|rest| rest.strip_suffix('!'))
            .unwrap_or_else(|| panic!("{line}"));
        listed.extend(list.split(", ").map(str::to_owned));
    }
    assert_eq!(listed, names);
}

#[tokio::test(flavor = "multi_thread")]
async fn long_site_messages_end_at_a_word_elsewhere() {
    // This harness runs on this computer only, so there is no address to name: a bare «…». The
    // address itself is covered by `Config::public_host` and `relay::format_for_site` tests.
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let mut socket = owner.socket().await;
    // A long message: with the tag and the name it is over Twitch's 500.
    let text: String = (1..=60)
        .map(|n| format!("речення номер {n},"))
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(500)
        .collect();
    say(&mut socket, &text, None).await;
    let mock = h.mock.clone();
    let relayed = move || {
        mock.lock()
            .unwrap()
            .twitch_sent
            .iter()
            .filter_map(|line| line["message"].as_str().map(str::to_owned))
            .find(|line| line.contains("речення номер 1,"))
    };
    let probe = relayed.clone();
    eventually("the long line on Twitch", move || probe().is_some()).await;
    let line = relayed().unwrap();
    assert!(!line.contains("більше"), "{line}");
    assert!(line.chars().count() <= 500, "{line}");
    let kept = line.strip_suffix('…').unwrap_or_else(|| panic!("{line}"));
    let whole = format!("[SC] Стример: {text}");
    assert!(whole.starts_with(kept), "{line}");
    assert!(
        whole[kept.len()..].starts_with(' '),
        "cut inside a word: {line}"
    );
}

/// A page that floods the chat socket is closed; the server never asks the database for the
/// frames past the budget, and other people keep chatting (В-710).
#[tokio::test(flavor = "multi_thread")]
async fn a_flooding_socket_is_closed_and_the_chat_goes_on() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mut calm = viewer.socket().await;
    let mut flooder = owner.socket().await;
    let heavy = "😀".repeat(1000);
    // 20 frames in the budget, 50 past it, and the one that closes the connection: no frame
    // stays unread, so the close frame arrives instead of a reset connection.
    for n in 0..71 {
        let frame = json!({"t": "send", "text": format!("{heavy} {n}")}).to_string();
        if flooder.send(Message::Text(frame.into())).await.is_err() {
            break;
        }
    }
    let code = timeout(WAIT, async {
        loop {
            match flooder.next().await {
                Some(Ok(Message::Close(Some(frame)))) => return Some(u16::from(frame.code)),
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return None,
            }
        }
    })
    .await
    .expect("the flooding socket stays open");
    assert_eq!(code, Some(1008));

    say(&mut calm, "після флуду", None).await;
    expect(&mut calm, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "після флуду"
    })
    .await;
    assert_eq!(viewer.get("/healthz").await.0, 200);
}

#[tokio::test]
async fn a_page_learns_that_the_site_is_there_and_that_its_message_was_taken() {
    let h = harness().await;
    let owner = owner(&h).await;
    let mut socket = owner.socket().await;
    // The page counts from it when it stopped hearing the site.
    let beat = expect(&mut socket, |frame| frame["t"] == "beat").await;
    let at = beat["at"].as_i64().unwrap();
    assert!((at - syrnyk_bridge::now_ms()).abs() < 60_000, "{beat}");
    say(&mut socket, "привіт", None).await;
    let answer = expect(&mut socket, |frame| {
        frame["t"] == "sent" || frame["t"] == "error"
    })
    .await;
    assert_eq!(answer, json!({ "t": "sent" }));
    say(&mut socket, "", None).await;
    let answer = expect(&mut socket, |frame| {
        frame["t"] == "sent" || frame["t"] == "error"
    })
    .await;
    assert_eq!(
        answer["t"], "error",
        "a refused message is not said to be sent"
    );
    // A page that doubts its connection asks, and anybody gets the answer, signed in or not.
    let mut guest = Browser::new(&h.base).socket().await;
    expect(&mut guest, |frame| frame["t"] == "beat").await;
    guest
        .send(Message::Text(json!({ "t": "beat" }).to_string().into()))
        .await
        .unwrap();
    let answer = expect(&mut guest, |frame| {
        frame["t"] == "beat" || frame["t"] == "error"
    })
    .await;
    assert_eq!(answer["t"], "beat");
}

/// No message breaks the server or a page (В-700, В-701): the site's own setting decides how long a
/// message may be, «Zalgo» keeps two marks per letter, a flood of emoji is cut to a hundred,
/// direction controls are removed, and a message from Twitch is tamed the same way.
#[tokio::test(flavor = "multi_thread")]
async fn heavy_messages_are_tamed_and_the_length_follows_the_setting() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let limits = || async { Browser::new(&h.base).get("/api/v1/chat/limits").await.1 };
    assert_eq!(limits().await["max_message_chars"], 1000);
    let mut socket = owner.socket().await;
    let shown = |text: &'static str| {
        move |frame: &Value| {
            frame["t"] == "message"
                && frame["message"]["text"]
                    .as_str()
                    .is_some_and(|shown| shown.starts_with(text))
        }
    };

    say(&mut socket, &"ж".repeat(1001), None).await;
    let refusal = expect(&mut socket, |frame| frame["t"] == "error").await;
    assert!(
        refusal["message"].as_str().unwrap().contains("1000"),
        "{refusal}"
    );

    let zalgo: String = "Zalgo"
        .chars()
        .flat_map(|c| std::iter::once(c).chain("\u{30D}\u{30E}\u{304}\u{305}\u{33F}".chars()))
        .collect();
    say(&mut socket, &format!("{zalgo} \u{202E}txt.exe"), None).await;
    let tamed = expect(&mut socket, shown("Z")).await;
    let text = tamed["message"]["text"].as_str().unwrap();
    assert_eq!(
        text.chars()
            .filter(|c| ('\u{300}'..='\u{36F}').contains(c))
            .count(),
        10
    );
    assert!(
        text.ends_with(" txt.exe") && !text.contains('\u{202E}'),
        "{text}"
    );

    // The longest limit: 2000 emoji arrive in one frame and every one of them is kept (В-710).
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["max_message_chars"] = json!(5000);
    assert_eq!(
        owner
            .put("/api/v1/admin/settings", settings.clone())
            .await
            .0,
        200
    );
    assert_eq!(
        limits().await["max_message_chars"],
        2000,
        "clamped to the longest"
    );
    say(&mut socket, &"😀".repeat(2000), None).await;
    let smiles = expect(&mut socket, shown("😀")).await;
    assert_eq!(
        smiles["message"]["text"].as_str().unwrap().chars().count(),
        2000
    );

    settings["max_message_chars"] = json!(5);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    assert_eq!(
        limits().await["max_message_chars"],
        200,
        "clamped to the shortest"
    );
    say(&mut socket, &"ї".repeat(201), None).await;
    let refusal = expect(&mut socket, |frame| frame["t"] == "error").await;
    assert!(
        refusal["message"].as_str().unwrap().contains("200"),
        "{refusal}"
    );

    let flood = format!("{zalgo}{}", "\n".repeat(3000));
    h.twitch_events
        .send(twitch_chat("e1", "555", "Гість\u{202E}", &flood))
        .unwrap();
    let incoming = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["platform"] == "twitch"
    })
    .await;
    let text = incoming["message"]["text"].as_str().unwrap();
    assert_eq!(
        text.chars()
            .filter(|c| ('\u{300}'..='\u{36F}').contains(c))
            .count(),
        10
    );
    assert!(text.matches('\n').count() < 20, "{text:?}");
    assert!(
        incoming.to_string().contains("Гість") && !incoming.to_string().contains('\u{202E}'),
        "the name loses its direction control too: {incoming}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn viewers_agree_to_the_chat_rules_before_writing() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(
        viewer.get("/api/v1/me").await.1["chat_rules"]["version"],
        "",
        "no rules, nothing to agree to"
    );

    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["chat_rules"] = json!("1. Без образ.\n2. Без спойлерів.");
    assert_eq!(
        owner
            .put("/api/v1/admin/settings", settings.clone())
            .await
            .0,
        200
    );
    let rules = viewer.get("/api/v1/me").await.1["chat_rules"].clone();
    assert_eq!(rules["text"], "1. Без образ.\n2. Без спойлерів.");
    assert_eq!(rules["accepted"], false);
    let version = rules["version"].as_str().unwrap().to_owned();
    assert_eq!(version.len(), 16);

    let mut socket = viewer.socket().await;
    say(&mut socket, "привіт", None).await;
    let refusal = expect(&mut socket, |frame| frame["t"] == "error").await;
    assert!(refusal["message"].as_str().unwrap().contains("Погоджуюся"));

    let stale = json!({"version": "0000000000000000"});
    assert_eq!(viewer.post("/api/v1/me/rules", stale).await.0, 400);
    let agree = json!({"version": version});
    assert_eq!(
        Browser::new(&h.base)
            .post("/api/v1/me/rules", agree.clone())
            .await
            .0,
        401
    );
    assert_eq!(viewer.post("/api/v1/me/rules", agree).await.0, 200);
    assert_eq!(
        viewer.get("/api/v1/me").await.1["chat_rules"]["accepted"],
        true
    );
    say(&mut socket, "привіт усім", None).await;
    expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "привіт усім"
    })
    .await;

    settings["chat_rules"] = json!("1. Без образ.\n2. Без спойлерів.\n3. Без реклами.");
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    assert_eq!(
        viewer.get("/api/v1/me").await.1["chat_rules"]["accepted"],
        false,
        "changed rules are agreed to again"
    );
    assert_eq!(
        owner.get("/api/v1/me").await.1["chat_rules"]["accepted"],
        true,
        "the owner wrote them"
    );
}

/// Saves the chat rules and the way into the chat, as the studio does.
async fn set_admission(owner: &Browser, rules: &str, admission: Value) {
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["chat_rules"] = json!(rules);
    settings["chat_admission"] = admission;
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
}

async fn signed_in_viewer(h: &Harness, code: &str) -> (Browser, String) {
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", code).await;
    let id = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (viewer, id)
}

/// Says something and returns the refusal text, or an empty string when it was published.
async fn try_to_write(viewer: &Browser, text: &str) -> String {
    let mut socket = viewer.socket().await;
    say(&mut socket, text, None).await;
    let frame = expect(&mut socket, |frame| {
        frame["t"] == "error" || (frame["t"] == "message" && frame["message"]["text"] == text)
    })
    .await;
    frame["message"].as_str().unwrap_or_default().to_owned()
}

async fn admission_of(viewer: &Browser) -> Value {
    let (status, details) = viewer.get("/api/v1/chat/admission").await;
    assert_eq!(status, 200, "{details}");
    details
}

#[tokio::test(flavor = "multi_thread")]
async fn rule_points_are_agreed_to_one_by_one_and_doubts_go_to_moderators() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let rules = "1. Без образ.\n   Навіть жартома.\n2. Без спойлерів.\n3. Без реклами.";
    set_admission(&owner, rules, json!({"mode": "rule_points"})).await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let details = admission_of(&olena).await;
    assert_eq!(details["gate"]["state"], "needed");
    assert_eq!(details["points"].as_array().unwrap().len(), 3);
    assert_eq!(details["points"][0], "1. Без образ.\nНавіть жартома.");
    assert!(try_to_write(&olena, "привіт").await.contains("допуск"));
    let version = details["version"].clone();
    let stale = json!({"version": "0000000000000000", "agreed": [true, true, true]});
    assert_eq!(olena.post("/api/v1/chat/admission", stale).await.0, 400);
    let (status, answer) = olena
        .post(
            "/api/v1/chat/admission",
            json!({"version": version, "agreed": [true, true, true]}),
        )
        .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["gate"]["state"], "open");
    assert_eq!(try_to_write(&olena, "привіт усім").await, "");

    let (taras, taras_id) = signed_in_viewer(&h, "taras").await;
    let (_, answer) = taras
        .post(
            "/api/v1/chat/admission",
            json!({"version": version, "agreed": [true, false, true]}),
        )
        .await;
    assert_eq!(answer["gate"]["state"], "pending");
    assert!(try_to_write(&taras, "а я?").await.contains("розглядають"));
    assert_eq!(
        taras.get("/api/v1/mod/admission").await.0,
        403,
        "viewers do not see the queue"
    );
    let queue = owner.get("/api/v1/mod/admission").await.1;
    assert_eq!(queue["open"], 1);
    assert_eq!(queue["items"][0]["person_id"], taras_id.as_str());
    assert_eq!(queue["items"][0]["declined"], json!(["2. Без спойлерів."]));
    let admit = json!({"decision": "admit"});
    assert_eq!(
        owner
            .post(&format!("/api/v1/mod/admission/{taras_id}"), admit)
            .await
            .0,
        200
    );
    assert_eq!(try_to_write(&taras, "дякую").await, "");
    assert_eq!(owner.get("/api/v1/mod/admission").await.1["open"], 0);
    let audit = owner.get("/api/v1/mod/audit").await.1;
    assert!(
        audit
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["action"] == "chat_admission" && row["target"] == taras_id.as_str())
    );

    set_admission(
        &owner,
        &format!("{rules}\n4. Без політики."),
        json!({"mode": "rule_points"}),
    )
    .await;
    assert_eq!(
        admission_of(&olena).await["gate"]["state"],
        "needed",
        "changed rules are agreed to again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_form_waits_for_moderators_who_admit_decline_or_keep_out() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let form = json!({"mode": "form", "form": [
        {"text": "Як ви дізналися про канал?", "kind": "text", "required": true},
        {"text": "Скільки вам років?", "kind": "choice", "options": ["До 18", "18 і більше"], "required": true},
    ]});
    set_admission(&owner, "", form).await;
    assert_eq!(
        Browser::new(&h.base).get("/api/v1/chat/admission").await.0,
        401
    );
    let (olena, olena_id) = signed_in_viewer(&h, "olena").await;
    let details = admission_of(&olena).await;
    assert_eq!(details["mode"], "form");
    assert_eq!(details["questions"][1]["options"][1], "18 і більше");
    let version = details["version"].clone();
    let empty = json!({"version": version, "answers": [{"text": " "}, {"choice": 1}]});
    let (status, refusal) = olena.post("/api/v1/chat/admission", empty).await;
    assert_eq!(status, 400);
    assert!(refusal.to_string().contains("питання 1"), "{refusal}");
    let answers = json!({"version": version, "answers": [{"text": "Від друга"}, {"choice": 1}]});
    let (_, answer) = olena.post("/api/v1/chat/admission", answers.clone()).await;
    assert_eq!(answer["gate"]["state"], "pending");
    assert_eq!(
        olena
            .post("/api/v1/chat/admission", answers.clone())
            .await
            .0,
        400,
        "one request at a time"
    );
    let queue = owner.get("/api/v1/mod/admission").await.1;
    assert_eq!(
        queue["items"][0]["answers"][1],
        json!({"question": "Скільки вам років?", "answer": "18 і більше"})
    );

    let decide = |decision: &str| json!({ "decision": decision });
    let path = format!("/api/v1/mod/admission/{olena_id}");
    assert_eq!(owner.post(&path, decide("reject")).await.0, 200);
    assert_eq!(admission_of(&olena).await["gate"]["state"], "rejected");
    assert!(try_to_write(&olena, "привіт").await.contains("відхилили"));
    let (_, answer) = olena.post("/api/v1/chat/admission", answers.clone()).await;
    assert_eq!(
        answer["gate"]["state"], "pending",
        "a declined request may be sent again"
    );
    assert_eq!(owner.post(&path, decide("refuse")).await.0, 200);
    assert_eq!(admission_of(&olena).await["gate"]["state"], "refused");
    assert_eq!(olena.post("/api/v1/chat/admission", answers).await.0, 400);
    assert!(try_to_write(&olena, "привіт").await.contains("не допущено"));
    set_admission(&owner, "1. Без образ.", json!({"mode": "rules"})).await;
    let rules_version = olena.get("/api/v1/me").await.1["chat_rules"]["version"].clone();
    assert_eq!(
        olena
            .post("/api/v1/me/rules", json!({"version": rules_version}))
            .await
            .0,
        400,
        "whoever is kept out stays out under every way"
    );
    assert_eq!(owner.post(&path, decide("admit")).await.0, 200);
    assert_eq!(
        olena.get("/api/v1/me").await.1["chat_admission"]["gate"]["state"],
        "needed",
        "the plain rules are still agreed to"
    );
    assert_eq!(
        owner
            .post("/api/v1/mod/admission/nobody", decide("admit"))
            .await
            .0,
        404
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_test_waits_for_another_try_or_keeps_the_person_out() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let quiz = |failure: &str, minutes: u32| {
        json!({"mode": "quiz", "on_quiz_failure": failure, "retry_minutes": minutes, "quiz": [
            {"text": "Столиця України?", "options": ["Львів", "Київ"], "correct": 1},
            {"text": "Чий Крим?", "options": ["України", "Нічий"], "correct": 0},
        ]})
    };
    set_admission(&owner, "", quiz("retry", 10)).await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let details = admission_of(&olena).await;
    assert!(!details.to_string().contains("correct"), "{details}");
    let version = details["version"].clone();
    let wrong = json!({"version": version, "answers": [{"choice": 0}, {"choice": 0}]});
    let right = json!({"version": version, "answers": [{"choice": 1}, {"choice": 0}]});
    let (_, answer) = olena.post("/api/v1/chat/admission", wrong.clone()).await;
    assert_eq!(answer["gate"]["state"], "failed");
    assert_eq!(answer["mistakes"], 1);
    let (status, refusal) = olena.post("/api/v1/chat/admission", right.clone()).await;
    assert_eq!(status, 400);
    assert!(refusal.to_string().contains("хв"), "{refusal}");
    assert!(
        try_to_write(&olena, "привіт")
            .await
            .contains("Тест не пройдено")
    );

    set_admission(&owner, "", quiz("retry", 0)).await;
    let version = admission_of(&olena).await["version"].clone();
    let right = json!({"version": version, "answers": [{"choice": 1}, {"choice": 0}]});
    let (_, answer) = olena.post("/api/v1/chat/admission", right.clone()).await;
    assert_eq!(answer["gate"]["state"], "open");

    set_admission(&owner, "", quiz("refuse", 0)).await;
    let (taras, taras_id) = signed_in_viewer(&h, "taras").await;
    let version = admission_of(&taras).await["version"].clone();
    let wrong = json!({"version": version, "answers": [{"choice": 0}, {"choice": 1}]});
    let (_, answer) = taras.post("/api/v1/chat/admission", wrong).await;
    assert_eq!(answer["gate"]["state"], "refused");
    let queue = owner.get("/api/v1/mod/admission?all=true").await.1;
    let entry = queue["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["person_id"] == taras_id.as_str())
        .unwrap()
        .clone();
    assert_eq!(entry["status"], "refused");
    assert_eq!(entry["mistakes"], 2);
    let retry = json!({"decision": "reject"});
    assert_eq!(
        owner
            .post(&format!("/api/v1/mod/admission/{taras_id}"), retry)
            .await
            .0,
        200
    );
    let right = json!({"version": version, "answers": [{"choice": 1}, {"choice": 0}]});
    let (_, answer) = taras.post("/api/v1/chat/admission", right).await;
    assert_eq!(
        answer["gate"]["state"], "open",
        "a moderator gave another try"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_was_let_in_stays_until_the_owner_asks_everyone_again() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    set_admission(&owner, "1. Без образ.", json!({"mode": "rules"})).await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let version = olena.get("/api/v1/me").await.1["chat_rules"]["version"].clone();
    assert_eq!(
        olena
            .post("/api/v1/me/rules", json!({"version": version}))
            .await
            .0,
        200
    );
    let quiz = json!({"mode": "quiz", "quiz": [{"text": "2 + 2?", "options": ["4", "5"], "correct": 0}], "epoch": 77});
    set_admission(&owner, "1. Без образ.", quiz.clone()).await;
    assert_eq!(
        olena
            .post("/api/v1/me/rules", json!({"version": version}))
            .await
            .0,
        400,
        "the plain button belongs to the plain rules"
    );
    assert_eq!(try_to_write(&olena, "я вже тут").await, "");
    assert_eq!(
        owner.get("/api/v1/admin/overview").await.1["settings"]["chat_admission"]["epoch"],
        0,
        "the epoch is not set by saving the form"
    );

    let (moderator, moderator_id) = signed_in_viewer(&h, "mykola").await;
    let roles = json!({"roles": ["moderator"], "filter_exempt": false});
    assert_eq!(
        owner
            .put(&format!("/api/v1/admin/people/{moderator_id}"), roles)
            .await
            .0,
        200
    );
    assert_eq!(try_to_write(&moderator, "модератор без тесту").await, "");

    assert_eq!(
        Browser::new(&h.base)
            .post("/api/v1/admin/chat-admission/reset", json!({}))
            .await
            .0,
        401
    );
    let (status, reset) = owner
        .post("/api/v1/admin/chat-admission/reset", json!({}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(reset["epoch"], 1);
    assert_eq!(admission_of(&olena).await["gate"]["state"], "needed");
    assert!(try_to_write(&olena, "а тепер?").await.contains("допуск"));
    set_admission(&owner, "1. Без образ.", json!({"mode": "rules"})).await;
    assert_eq!(
        olena.get("/api/v1/me").await.1["chat_rules"]["accepted"],
        false,
        "the rules are agreed to again after the reset too"
    );
    assert_eq!(try_to_write(&moderator, "і далі пишу").await, "");
}

#[tokio::test]
async fn forgejo_and_gitea_are_separate_buttons_for_the_same_kind_of_proof() {
    let h = harness().await;
    let visitor = Browser::new(&h.base);
    let start = |kind: &str| json!({"kind": kind, "account": "not an account"});
    for kind in [
        "forgejo",
        "gitea",
        "forge",
        "fediverse",
        "peertube",
        "bluesky",
    ] {
        let (status, _) = visitor.post("/api/v1/auth/proof/start", start(kind)).await;
        assert_eq!(
            status, 400,
            "{kind} is a known kind, only the account is wrong"
        );
    }
    let (status, _) = visitor
        .post("/api/v1/auth/proof/start", start("gogs"))
        .await;
    assert_eq!(status, 404);
}

/// A real, well-formed PNG of this size: the site rebuilds every picture from its parts (В-713),
/// so a bare header is refused. The pixel data is never decoded in `manual` mode.
fn png_file(width: u32, height: u32) -> Vec<u8> {
    let chunk = |kind: &[u8; 4], data: &[u8]| {
        let mut out = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend(syrnyk_core::image_clean::crc32(&[kind, data]).to_be_bytes());
        out
    };
    let mut header = width.to_be_bytes().to_vec();
    header.extend(height.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &header));
    out.extend(chunk(
        b"IDAT",
        &[0x78, 0x01, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0, 0, 0, 1],
    ));
    out.extend(chunk(b"IEND", &[]));
    out
}

async fn filter_queue(owner: &Browser) -> Value {
    owner.get("/api/v1/mod/filter-queue").await.1
}

#[tokio::test(flavor = "multi_thread")]
async fn removed_messages_wait_for_the_streamer_to_ban_or_forgive() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    configure_provider(&owner, "github").await;
    owner
        .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
        .await;
    owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await;
    let mut staff = owner.socket().await;

    // A slur on Twitch is deleted there and waits in the queue with the words as written.
    h.twitch_events
        .send(twitch_chat("q1", "901", "Злюка", "ти нігер тут"))
        .unwrap();
    let event = expect(&mut staff, |frame| frame["t"] == "filter_queue").await;
    assert_eq!(event["open"], 1);
    let list = filter_queue(&owner).await;
    let entry = list["items"][0].clone();
    assert_eq!(entry["platform"], "twitch");
    assert_eq!(entry["account_id"], "901");
    assert_eq!(entry["text"], "ти нігер тут");
    assert_eq!(entry["reason"], "words");
    assert_eq!(entry["rules"], json!(["racial"]));
    assert_eq!(entry["action"], "delete");

    // Viewers never see the queue.
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(viewer.get("/api/v1/mod/filter-queue").await.0, 403);
    let id = entry["id"].as_str().unwrap();
    let (status, _) = viewer
        .post(
            &format!("/api/v1/mod/filter-queue/{id}"),
            json!({"kind": "ban"}),
        )
        .await;
    assert_eq!(status, 403);

    // A ban from the queue bans the account on Twitch and closes the entry.
    let (status, outcome) = owner
        .post(
            &format!("/api/v1/mod/filter-queue/{id}"),
            json!({"kind": "ban"}),
        )
        .await;
    assert_eq!(status, 200, "{outcome}");
    assert_eq!(outcome["closed"], 1);
    assert!(
        outcome["sanction"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["platform"] == "twitch" && item["ok"] == true),
        "{outcome}"
    );
    assert_eq!(
        h.mock.lock().unwrap().twitch_bans[0]["data"]["user_id"],
        "901"
    );
    assert_eq!(filter_queue(&owner).await["open"], 0);

    // Immunity: the next message of that account is left alone and shown on the site.
    h.twitch_events
        .send(twitch_chat("q2", "902", "Друг", "kys лол, жартую"))
        .unwrap();
    expect(&mut staff, |frame| {
        frame["t"] == "filter_queue" && frame["open"] == 1
    })
    .await;
    let entry = filter_queue(&owner).await["items"][0].clone();
    assert_eq!(entry["immune"], false);
    let id = entry["id"].as_str().unwrap();
    let (status, outcome) = owner
        .post(
            &format!("/api/v1/mod/filter-queue/{id}"),
            json!({"kind": "immunity"}),
        )
        .await;
    assert_eq!(status, 200, "{outcome}");
    let all = owner.get("/api/v1/mod/filter-queue?all=true").await.1;
    let decided = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id)
        .unwrap()
        .clone();
    assert_eq!(decided["decision"], "immunity");
    assert_eq!(decided["immune"], true);
    h.twitch_events
        .send(twitch_chat("q3", "902", "Друг", "kys знову жартую"))
        .unwrap();
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "kys знову жартую"
    })
    .await;
    assert_eq!(shown["message"]["hidden"], false);
    assert_eq!(filter_queue(&owner).await["open"], 0);

    // Taking immunity away puts the filter back to work for that account.
    let immune = owner.get("/api/v1/mod/filter-immunity").await.1;
    assert_eq!(immune[0]["account_id"], "902");
    let revoke = json!({"platform": "twitch", "account_id": "902"});
    assert_eq!(
        viewer
            .json(
                reqwest::Method::DELETE,
                "/api/v1/mod/filter-immunity",
                Some(revoke.clone())
            )
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                "/api/v1/mod/filter-immunity",
                Some(revoke.clone())
            )
            .await
            .0,
        200
    );
    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                "/api/v1/mod/filter-immunity",
                Some(revoke)
            )
            .await
            .0,
        404
    );
    h.twitch_events
        .send(twitch_chat("q4", "902", "Друг", "kys втретє"))
        .unwrap();
    expect(&mut staff, |frame| {
        frame["t"] == "filter_queue" && frame["open"] == 1
    })
    .await;
    let entry = filter_queue(&owner).await["items"][0].clone();
    let id = entry["id"].as_str().unwrap();
    assert_eq!(
        owner
            .post(
                &format!("/api/v1/mod/filter-queue/{id}"),
                json!({"kind": "timeout", "seconds": 600})
            )
            .await
            .0,
        200
    );

    // A message refused on the site waits too; dismissing it changes nothing else.
    let mut socket = viewer.socket().await;
    say(&mut socket, "ось підар тут", None).await;
    expect(&mut socket, |frame| frame["t"] == "error").await;
    let entry = filter_queue(&owner).await["items"][0].clone();
    assert_eq!(entry["platform"], "syrnykcast");
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    assert_eq!(entry["account_id"], person);
    assert_eq!(entry["text"], "ось підар тут");
    let id = entry["id"].as_str().unwrap();
    let (status, outcome) = owner
        .post(
            &format!("/api/v1/mod/filter-queue/{id}"),
            json!({"kind": "dismiss"}),
        )
        .await;
    assert_eq!(status, 200, "{outcome}");
    assert_eq!(outcome["closed"], 1);
    assert!(outcome["sanction"].is_null());
    assert_eq!(filter_queue(&owner).await["open"], 0);
    let audit = owner.get("/api/v1/mod/audit").await.1.to_string();
    assert!(
        audit.contains("filter_dismiss") && audit.contains("filter_immunity"),
        "{audit}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn russian_goes_to_the_queue_while_belarusian_and_ukrainian_stay() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    owner
        .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
        .await;
    owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await;
    let mut staff = owner.socket().await;

    for (id, user, text) in [
        ("l1", "801", "Добры вечар, як справы ў чаце?"),
        ("l2", "802", "го в доту після стріму, буде весело"),
        ("l3", "803", "Ты новый секретарь? Я должна вас отпустить."),
    ] {
        h.twitch_events
            .send(twitch_chat(id, user, "Глядач", text))
            .unwrap();
        let shown = expect(&mut staff, |frame| {
            frame["t"] == "message" && frame["message"]["author_id"] == user
        })
        .await;
        assert_eq!(shown["message"]["hidden"], user == "803", "{text}");
    }
    let queue = filter_queue(&owner).await;
    assert_eq!(queue["open"], 1);
    assert_eq!(queue["items"][0]["reason"], "language");
    assert_eq!(queue["items"][0]["account_id"], "803");
}

#[tokio::test(flavor = "multi_thread")]
async fn achievements_are_earned_given_and_shown_next_to_the_name() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut socket = viewer.socket().await;

    // The first message earns «Перше слово», and the page hears about it.
    say(&mut socket, "привіт усім", None).await;
    let earned = expect(&mut socket, |frame| frame["t"] == "achievement_earned").await;
    assert_eq!(earned["person_id"], person.as_str());
    assert_eq!(earned["achievement_id"], "messages-1");
    let profile = Browser::new(&h.base)
        .get(&format!("/api/v1/people/{person}/profile"))
        .await
        .1;
    assert_eq!(profile["messages"], 1);
    assert_eq!(profile["achievements"][0]["id"], "messages-1");

    // The streamer's own achievement, given by hand.
    let linux =
        json!({"title": "Встановити Linux", "description": "За перехід на Linux", "icon": "linux"});
    assert_eq!(
        viewer
            .post("/api/v1/admin/achievements", linux.clone())
            .await
            .0,
        403
    );
    let (status, created) = owner.post("/api/v1/admin/achievements", linux).await;
    assert_eq!(status, 200, "{created}");
    let id = created["id"].as_str().unwrap().to_owned();
    let catalog = Browser::new(&h.base).get("/api/v1/achievements").await.1;
    assert!(
        catalog["achievements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == id.as_str() && item["icon"] == "linux")
    );
    let grant = json!({"person_id": person});
    let (status, answer) = owner
        .post(
            &format!("/api/v1/admin/achievements/{id}/grant"),
            grant.clone(),
        )
        .await;
    assert_eq!((status, answer["added"].clone()), (200, json!(true)));

    // The person shows it with a colour of their own; strangers' achievements are refused.
    let look = |shown: Value, color: &str| json!({"shown": shown, "name_color": color});
    for (body, why) in [
        (look(json!(["messages-100"]), ""), "not earned"),
        (look(json!(["messages-1", id, "a", "b"]), ""), "too many"),
        (look(json!([]), "red"), "not a colour"),
    ] {
        assert_eq!(viewer.put("/api/v1/me/look", body).await.0, 400, "{why}");
    }
    assert_eq!(
        viewer
            .put(
                "/api/v1/me/look",
                look(json!([id, "messages-1"]), "#FF8800")
            )
            .await
            .0,
        200
    );
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut socket, "тепер із значком", None).await;
    let shown = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "тепер із значком"
    })
    .await;
    assert_eq!(shown["message"]["name_color"], "#ff8800");
    assert_eq!(shown["message"]["achievements"], json!(["messages-1", id]));

    // Time on the stream counts too.
    syrnykcast::achievements::record_watching(&h.app, vec![person.clone()], 60)
        .await
        .unwrap();
    let profile = viewer
        .get(&format!("/api/v1/people/{person}/profile"))
        .await
        .1;
    assert_eq!(profile["watch_minutes"], 60);
    let ids: Vec<&str> = profile["achievements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"watch-60"), "{ids:?}");

    // Earned achievements stay; given ones can be taken back or removed with the achievement.
    let (status, _) = owner
        .post(
            "/api/v1/admin/achievements/messages-1/revoke",
            grant.clone(),
        )
        .await;
    assert_eq!(status, 404);
    let holders = owner
        .get(&format!("/api/v1/admin/achievements/{id}/holders"))
        .await
        .1;
    assert_eq!(holders[0]["id"], person.as_str());
    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                &format!("/api/v1/admin/achievements/{id}"),
                None
            )
            .await
            .0,
        200
    );
    let profile = viewer
        .get(&format!("/api/v1/people/{person}/profile"))
        .await
        .1;
    assert!(!profile.to_string().contains(&id));
    assert_eq!(
        Browser::new(&h.base)
            .get("/api/v1/people/nobody/profile")
            .await
            .0,
        404
    );
}

/// gzip is spent once on each text file and never on what is packed already: a crowd that opens the page
/// when a broadcast starts must not cost the streamer's computer the same work again and again.
#[tokio::test(flavor = "multi_thread")]
async fn packed_files_are_not_compressed_again_for_every_visitor() {
    let h = harness().await;
    let http = reqwest::Client::new();
    let coding = async |path: &str| {
        let answer = http
            .get(format!("{}{path}", h.base))
            .header("accept-encoding", "gzip, deflate, br")
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 200, "{path}");
        let coding = answer.headers().get("content-encoding").cloned();
        // The packed length is known in advance only for what was packed beforehand.
        (
            coding.is_some(),
            answer.headers().contains_key("content-length"),
        )
    };
    for path in [
        "/assets/chat.js",
        "/assets/icons.svg",
        "/assets/app.css",
        "/themes.css",
    ] {
        assert_eq!(coding(path).await, (true, true), "{path}");
    }
    for path in [
        "/assets/fonts/FixelText-Regular.woff2",
        "/assets/sounds/steel-04.ogg",
        "/assets/syrnyk-64.png",
    ] {
        assert_eq!(coding(path).await, (false, true), "{path}");
    }
    // The themes come with the program too: a browser that has them is told so, without the text.
    let themes = format!("{}/themes.css", h.base);
    let first = http.get(&themes).send().await.unwrap();
    let tag = first.headers()["etag"].clone();
    assert!(first.text().await.unwrap().contains("data-theme="));
    let again = http
        .get(&themes)
        .header("if-none-match", tag)
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 304);
    assert!(again.bytes().await.unwrap().is_empty());
    // Pages and lists change, so they are packed as they go.
    for path in ["/", "/api/v1/about"] {
        assert!(coding(path).await.0, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn alerts_are_set_up_tested_and_follows_are_announced_once() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;

    // The overlay reads the settings without signing in; every kind has a built-in look.
    let anonymous = Browser::new(&h.base);
    let (status, settings) = anonymous.get("/api/v1/alerts/settings").await;
    assert_eq!(status, 200);
    assert_eq!(
        settings["kinds"]["follow"]["template"],
        "{name} стежить за каналом!"
    );
    assert_eq!(settings["kinds"]["raid"]["sound"]["type"], "horn");

    // Only staff change them; an unknown variable is refused with an explanation.
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mut changed = settings.clone();
    changed["kinds"]["raid"]["template"] = json!("Рейд від {name}: {viewers}!");
    changed["kinds"]["raid"]["min_count"] = json!(5);
    changed["position"] = json!("bottom");
    // Any font of the computer, a background of its own, variations and the streamer's own CSS.
    changed["look"]["font"] = json!("JetBrains Mono");
    changed["look"]["card"] = json!("banner");
    changed["look"]["smoothing"] = json!("pixel");
    changed["kinds"]["raid"]["variants"] =
        json!([{"label": "  Великий рейд ", "min_count": 50, "particles": "fireworks"}]);
    changed["custom_css"] = json!(".alert-title { letter-spacing: .1em; }");
    // A place on the scene for raids alone, and numbers no scene has (В-705).
    changed["kinds"]["raid"]["place"] = json!({"x": 1888, "y": 5000, "hold_x": "end", "hold_y": "end", "scale": 1000, "rotate": -15});
    assert_eq!(
        viewer.put("/api/v1/admin/alerts", changed.clone()).await.0,
        403
    );
    // A font name cannot break out of the CSS it goes into.
    let mut sneaky = changed.clone();
    sneaky["look"]["font"] = json!("x\"; } body { display: none");
    assert_eq!(owner.put("/api/v1/admin/alerts", sneaky).await.0, 400);
    // A side that does not exist is no place.
    let mut nowhere = changed.clone();
    nowhere["place"] = json!({"x": 0, "y": 0, "hold_x": "left", "hold_y": "top", "scale": 100});
    assert_eq!(owner.put("/api/v1/admin/alerts", nowhere).await.0, 422);
    let mut broken = changed.clone();
    broken["kinds"]["gift"]["template"] = json!("{name} дарує {подарунки}");
    let (status, refusal) = owner.put("/api/v1/admin/alerts", broken).await;
    assert_eq!(status, 400);
    assert!(
        refusal["error"].as_str().unwrap().contains("{подарунки}"),
        "{refusal}"
    );

    let mut overlay = anonymous.socket().await;
    let (status, saved) = owner.put("/api/v1/admin/alerts", changed).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["kinds"]["raid"]["min_count"], 5);
    assert_eq!(
        saved["kinds"]["raid"]["variants"][0]["label"],
        "Великий рейд"
    );
    assert_eq!(saved["look"]["font"], "JetBrains Mono");
    assert_eq!(
        saved["kinds"]["raid"]["place"],
        json!({"x": 1888, "y": 1080, "hold_x": "end", "hold_y": "end", "scale": 300, "rotate": -15})
    );
    assert!(saved["place"].is_null() && saved["film_place"].is_null());
    expect(&mut overlay, |frame| frame["t"] == "alerts_changed").await;
    // The own CSS is a style sheet of this site, so the strict CSP stays as it is.
    let style = anonymous
        .client
        .get(format!("{}/api/v1/alerts/custom.css", h.base))
        .send()
        .await
        .unwrap();
    assert_eq!(style.headers()["content-type"], "text/css; charset=utf-8");
    assert!(style.text().await.unwrap().contains("letter-spacing: .1em"));
    assert_eq!(
        anonymous.get("/api/v1/alerts/settings").await.1["position"],
        "bottom"
    );

    // «Перевірити» reaches every open overlay, even one without a sign-in.
    assert_eq!(
        viewer
            .post("/api/v1/admin/alerts/test", json!({"kind": "raid"}))
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .post("/api/v1/admin/alerts/test", json!({"kind": "raid"}))
            .await
            .0,
        200
    );
    let sample = expect(&mut overlay, |frame| frame["t"] == "alert_test").await;
    assert_eq!(sample["kind"], "raid");
    assert!(sample["variant"].is_null());
    // A variation can be tried on its own.
    assert_eq!(
        owner
            .post(
                "/api/v1/admin/alerts/test",
                json!({"kind": "raid", "variant": 0})
            )
            .await
            .0,
        200
    );
    let sample = expect(&mut overlay, |frame| frame["t"] == "alert_test").await;
    assert_eq!(sample["variant"], 0);

    // The page for OBS says which it is, and the panel knows whether anybody can see the sample.
    let pages = owner.get("/api/v1/admin/obs-pages").await.1;
    assert_eq!(pages, json!({"site": h.base, "open": {}}));
    assert_eq!(viewer.get("/api/v1/admin/obs-pages").await.0, 403);
    assert_eq!(anonymous.get("/api/v1/admin/obs-pages").await.0, 401);
    let here = json!({"t": "here", "pages": ["scene", "alerts", "alerts"], "obs": true});
    let mut source = anonymous.socket().await;
    source
        .send(Message::Text(here.to_string().into()))
        .await
        .unwrap();
    expect(&mut source, |frame| frame["t"] == "beat").await;
    expect(&mut source, |frame| frame["t"] == "beat").await;
    let in_obs = json!({"obs": 1, "obs_elsewhere": 0, "browser": 0});
    assert_eq!(
        owner.get("/api/v1/admin/obs-pages").await.1["open"],
        json!({"scene": in_obs, "alerts": in_obs})
    );
    let sent = owner
        .post("/api/v1/admin/alerts/test", json!({"kind": "raid"}))
        .await;
    assert_eq!(sent.1["open"]["alerts"], in_obs);
    source.close(None).await.unwrap();
    let closed = async {
        while owner.get("/api/v1/admin/obs-pages").await.1["open"] != json!({}) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), closed)
        .await
        .expect("a page that was closed still counts as open");

    // A sound is rebuilt (В-713): the overlay gets Opus in Ogg with nothing but the sound.
    let upload = |path: &str, body: Vec<u8>| {
        let request = owner
            .client
            .post(format!("{}/api/v1/admin/alerts/{path}", h.base))
            .header("Origin", &owner.origin)
            .header("Cookie", owner.cookie_header())
            .body(body);
        async move {
            let response = request.send().await.unwrap();
            (
                response.status().as_u16(),
                response.json::<Value>().await.unwrap_or(Value::Null),
            )
        }
    };
    let served_sound = |hash: String| {
        let request = owner.client.get(format!("{}/avatars/{hash}", h.base));
        async move {
            let response = request.send().await.unwrap();
            assert_eq!(response.headers()["content-type"], "audio/ogg");
            response.bytes().await.unwrap().to_vec()
        }
    };
    // A library jingle made in a music program carries its tags; the stored copy does not.
    let ogg = include_bytes!("../../../web/assets/sounds/8bit-01.ogg").to_vec();
    assert!(ogg.windows(9).any(|part| part == b"FL Studio"));
    let (status, stored) = upload("sound", ogg).await;
    assert_eq!(status, 200, "{stored}");
    let clean = served_sound(stored["hash"].as_str().unwrap().to_owned()).await;
    assert!(clean.windows(8).any(|part| part == b"OpusHead"));
    assert!(!clean.windows(9).any(|part| part == b"FL Studio"));
    // An MP3 with a title, a cover picture and a script glued after its end loses all three.
    let song_dir = std::env::temp_dir().join(format!("syrnyk-sound-{}", std::process::id()));
    std::fs::create_dir_all(&song_dir).unwrap();
    let song_path = song_dir.join("song.mp3");
    let made = std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=3"])
        .args(["-f", "lavfi", "-i", "color=c=red:s=64x64:d=1"])
        .args([
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-c:a",
            "libmp3lame",
            "-c:v",
            "mjpeg",
        ])
        .args([
            "-disposition:v",
            "attached_pic",
            "-metadata",
            "title=Secret title",
        ])
        .arg(&song_path)
        .status()
        .unwrap();
    assert!(made.success());
    let mut mp3 = std::fs::read(&song_path).unwrap();
    std::fs::remove_dir_all(&song_dir).unwrap();
    assert!(mp3.windows(12).any(|part| part == b"Secret title"));
    assert!(mp3.windows(4).any(|part| part == b"APIC"));
    mp3.extend_from_slice(b"<script>alert(1)</script>");
    let (status, stored) = upload("sound", mp3).await;
    assert_eq!(status, 200, "{stored}");
    let clean = served_sound(stored["hash"].as_str().unwrap().to_owned()).await;
    assert!(clean.starts_with(b"OggS"));
    for hidden in [&b"Secret title"[..], b"<script>", b"APIC"] {
        assert!(!clean.windows(hidden.len()).any(|part| part == hidden));
    }
    let (status, refused) = upload("sound", b"<html><script>alert(1)</script>".to_vec()).await;
    assert_eq!(status, 400, "{refused}");
    // A file that only starts like a sound is refused with a reason.
    let mut fake = b"OggS\0\x02".to_vec();
    fake.extend(std::iter::repeat_n(7_u8, 200));
    let (status, refused) = upload("sound", fake).await;
    assert_eq!(status, 400, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("пошкоджений"),
        "{refused}"
    );

    // A whole song may be uploaded and trimmed; FLAC is welcome too.
    let flac_dir = std::env::temp_dir().join(format!("syrnyk-flac-{}", std::process::id()));
    std::fs::create_dir_all(&flac_dir).unwrap();
    let flac_path = flac_dir.join("song.flac");
    let made = std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i", "sine=frequency=220:duration=90"])
        .arg(&flac_path)
        .status()
        .unwrap();
    assert!(made.success());
    let flac = std::fs::read(&flac_path).unwrap();
    std::fs::remove_dir_all(&flac_dir).unwrap();
    let (status, stored) = upload("sound", flac).await;
    assert_eq!(status, 200, "{stored}");
    let song = stored["hash"].as_str().unwrap().to_owned();
    let mut trimmed = owner.get("/api/v1/alerts/settings").await.1;
    trimmed["kinds"]["raid"]["sound"] = json!({"type": "file", "name": song, "start_ms": 20_000, "end_ms": 500_000, "fade_out_ms": 1500});
    trimmed["kinds"]["follow"]["sound"] = json!({"type": "library", "id": "steel-04"});
    let (status, saved) = owner.put("/api/v1/admin/alerts", trimmed.clone()).await;
    assert_eq!(status, 200, "{saved}");
    // An alert plays at most a minute of the song.
    assert_eq!(saved["kinds"]["raid"]["sound"]["end_ms"], 80_000);
    let mut unknown = trimmed;
    unknown["kinds"]["follow"]["sound"] = json!({"type": "library", "id": "../../etc/passwd"});
    assert_eq!(owner.put("/api/v1/admin/alerts", unknown).await.0, 400);
    // The library is part of the site itself: nothing is fetched from elsewhere.
    let jingle = owner
        .client
        .get(format!("{}/assets/sounds/steel-04.ogg", h.base))
        .send()
        .await
        .unwrap();
    assert_eq!(jingle.status().as_u16(), 200);
    assert_eq!(jingle.headers()["content-type"], "audio/ogg");

    // So is a font: kept on this server, served as a font, nothing else accepted. Only a whole
    // font passes (В-713): a fake header or anything after the end of the font is refused.
    let woff2 = include_bytes!("../../../web/assets/fonts/FixelText-Regular.woff2").to_vec();
    let mut fake = b"wOF2\0\x01\0\0".to_vec();
    fake.extend(std::iter::repeat_n(3_u8, 300));
    let mut polyglot = woff2.clone();
    polyglot.extend_from_slice(b"<html><script>alert(1)</script>");
    for refused in [fake, polyglot] {
        let (status, answer) = upload("font", refused).await;
        assert_eq!(status, 400, "{answer}");
        assert!(answer.to_string().contains("пошкоджений"), "{answer}");
    }
    let (status, stored) = upload("font", woff2.clone()).await;
    assert_eq!(status, 200, "{stored}");
    let font = owner
        .client
        .get(format!(
            "{}/avatars/{}",
            h.base,
            stored["hash"].as_str().unwrap()
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(font.headers()["content-type"], "font/woff2");
    let (status, refused) = upload("font", b"<svg onload=alert(1)>".to_vec()).await;
    assert_eq!(status, 400, "{refused}");

    // Following on the site: the first follow is announced like a Twitch follow, once per person.
    let (status, state) = viewer.get("/api/v1/follow").await;
    assert_eq!(
        (
            status,
            state["following"].clone(),
            state["followers"].clone()
        ),
        (200, json!(false), json!(0))
    );
    assert_eq!(
        anonymous
            .post("/api/v1/follow", json!({"follow": true}))
            .await
            .0,
        401
    );
    let (status, state) = viewer.post("/api/v1/follow", json!({"follow": true})).await;
    assert_eq!(
        (
            status,
            state["following"].clone(),
            state["followers"].clone()
        ),
        (200, json!(true), json!(1))
    );
    let announced = expect(&mut overlay, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "follow"
    })
    .await;
    assert_eq!(announced["message"]["author"], "Олена");
    assert_eq!(announced["message"]["platform"], "syrnykcast");
    assert_eq!(
        viewer
            .post("/api/v1/follow", json!({"follow": false}))
            .await
            .1["followers"],
        0
    );
    assert_eq!(
        viewer
            .post("/api/v1/follow", json!({"follow": true}))
            .await
            .1["followers"],
        1
    );
    // Following again is not a new event: a probe message arrives first, with no second follow before it.
    owner
        .post("/api/v1/admin/alerts/test", json!({"kind": "follow"}))
        .await;
    let next = expect(&mut overlay, |frame| {
        frame["t"] == "alert_test"
            || (frame["t"] == "message" && frame["message"]["notice"]["kind"] == "follow")
    })
    .await;
    assert_eq!(
        next["t"], "alert_test",
        "a second follow announcement was sent: {next}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_channel_joins_the_shared_list_with_a_signed_note() {
    use syrnyk_client::directory::{Event, listing_from, verify};
    let h = harness().await;
    let owner = owner(&h).await;
    let relay = format!("{}/relay", h.mock_base.replacen("http", "ws", 1));
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["site_name"] = json!("Канал Олени");
    settings["directory"] = json!({"enabled": true, "relays": [relay, "https://not-a-relay.example", relay],
        "language": "ru", "topics": ["#Ігри", "ігри", "Speedrun", "два слова"]});
    assert_eq!(
        owner
            .put("/api/v1/admin/settings", settings.clone())
            .await
            .0,
        200
    );
    let saved = owner.get("/api/v1/admin/directory").await.1;
    assert_eq!(
        saved["settings"]["relays"],
        json!([relay]),
        "only WebSocket addresses, each once"
    );
    assert_eq!(
        saved["settings"]["language"], "",
        "the muscovite language is never kept"
    );
    assert_eq!(saved["settings"]["topics"], json!(["ігри", "speedrun"]));
    settings["directory"]["language"] = json!("uk");
    let (status, _) = owner.put("/api/v1/admin/settings", settings.clone()).await;
    assert_eq!(status, 200);

    let (status, published) = owner
        .post("/api/v1/admin/directory/publish", json!({}))
        .await;
    assert_eq!(status, 200, "{published}");
    assert_eq!(published["relays"][0]["ok"], true, "{published}");
    let note: Event =
        serde_json::from_value(h.mock.lock().unwrap().relay_events[0].clone()).unwrap();
    assert!(verify(&note), "the note is signed");
    let tag = |name: &str| {
        note.tags
            .iter()
            .find(|tag| tag[0] == name)
            .map(|tag| tag[1].clone())
    };
    assert_eq!(tag("r").as_deref(), Some(h.base.as_str()));
    assert_eq!(tag("title").as_deref(), Some("Канал Олени"));
    assert_eq!(tag("status").as_deref(), Some("ended"));
    assert_eq!(tag("t").as_deref(), Some("syrnykcast"));
    assert_eq!(tag("language").as_deref(), Some("uk"));
    let topics: Vec<&str> = note
        .tags
        .iter()
        .filter(|tag| tag[0] == "t")
        .map(|tag| tag[1].as_str())
        .collect();
    assert_eq!(topics, ["syrnykcast", "ігри", "speedrun"]);
    let now = syrnyk_bridge_now() / 1_000;
    assert_eq!(
        listing_from(&note, now),
        None,
        "apps list only sites with https://, and this test server has none"
    );

    let visitor = Browser::new(&h.base);
    let confirmation = visitor.get("/api/v1/directory").await.1;
    assert_eq!(
        confirmation["pubkey"],
        note.pubkey.as_str(),
        "the site vouches for its own note"
    );

    settings["directory"]["enabled"] = json!(false);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    assert_eq!(visitor.get("/api/v1/directory").await.1["enabled"], false);
    let (_, skipped) = owner
        .post("/api/v1/admin/directory/publish", json!({}))
        .await;
    assert!(
        skipped["note"].as_str().unwrap().contains("вимкнено"),
        "{skipped}"
    );
    assert_eq!(
        h.mock.lock().unwrap().relay_events.len(),
        1,
        "nothing is sent while switched off"
    );
    assert_eq!(
        Browser::new(&h.base).get("/api/v1/admin/directory").await.0,
        401
    );
}

/// The scene for OBS (В-705): one page holds the chat, the goals, the poll and the alerts. Its places
/// are public like the page, only the staff who manage the site change them, numbers are kept in
/// range, and open pages hear of a change.
#[tokio::test(flavor = "multi_thread")]
async fn one_page_for_obs_holds_the_whole_scene() {
    let h = harness().await;
    let owner = owner(&h).await;
    let anonymous = Browser::new(&h.base);
    let first = anonymous.get("/api/v1/scene/settings").await.1;
    assert_eq!(first["alerts"], true, "{first}");
    assert_eq!(first["emotes"], false, "{first}");
    assert_eq!(first["widgets"]["chat"]["height"], 600, "{first}");
    assert_eq!(first["widgets"]["votes"]["place"]["hold_x"], "end");

    let mut changed = first.clone();
    changed["widgets"]["chat"] = json!({"on": true, "width": 9000, "height": 1,
        "place": {"x": -7, "y": 5000, "hold_x": "start", "hold_y": "end", "scale": 1000, "rotate": 10}});
    changed["widgets"]["votes"]["on"] = json!(false);
    changed["widgets"].as_object_mut().unwrap().remove("goals");
    let path = "/api/v1/admin/scene";
    assert_eq!(anonymous.put(path, changed.clone()).await.0, 401);
    let mut unknown = changed.clone();
    unknown["widgets"]["camera"] = changed["widgets"]["chat"].clone();
    let (status, _) = owner.put(path, unknown).await;
    assert!(matches!(status, 400 | 422), "{status}");
    let mut listener = anonymous.socket().await;
    let (status, saved) = owner.put(path, changed).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(
        saved["widgets"]["chat"],
        json!({"on": true, "width": 1920, "height": 120,
            "place": {"x": 0, "y": 1080, "hold_x": "start", "hold_y": "end", "scale": 300, "rotate": 10}})
    );
    assert_eq!(
        saved["widgets"]["goals"], first["widgets"]["goals"],
        "a part left out of the request keeps its first place"
    );
    expect(&mut listener, |frame| frame["t"] == "scene_changed").await;
    assert_eq!(
        anonymous.get("/api/v1/scene/settings").await.1,
        saved,
        "the page reads what was saved"
    );
    assert_eq!(
        anonymous.get("/api/v1/scene/settings?defaults=1").await.1,
        first,
        "the first places for the constructor"
    );

    // The page itself: every element its parts draw into, and nothing that starts them all.
    let page = anonymous
        .raw(reqwest::Method::GET, "/scene", None)
        .await
        .text()
        .await
        .unwrap();
    for part in [
        "id=\"scene\"",
        "id=\"alerts\"",
        "id=\"wall\"",
        "/assets/scene.js",
    ] {
        assert!(page.contains(part), "{part}");
    }
    assert!(
        !page.contains("/assets/alerts.js"),
        "a part loads by itself"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bot_keeps_one_name_and_the_chat_overlay_is_set_up_safely() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    let mut staff = owner.socket().await;

    // A line the bot account writes itself, not a relayed one, appears under the bot's name from
    // the settings, whatever the account is called on Twitch.
    h.twitch_events
        .send(twitch_chat(
            "e1",
            "200",
            "syrnyk_bot",
            "Дякуємо за фоловінг!",
        ))
        .unwrap();
    let from_bot = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["platform"] == "twitch"
    })
    .await;
    assert_eq!(from_bot["message"]["author"], "Бот");
    assert_eq!(from_bot["message"]["badges"], json!(["bot"]));
    assert_eq!(from_bot["message"]["person_id"], Value::Null);

    // Renaming the bot takes effect with its next line; other people keep their names.
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["bot_name"] = json!("Сирник-бот");
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    h.twitch_events
        .send(twitch_chat("e2", "200", "syrnyk_bot", "Команди: !правила"))
        .unwrap();
    h.twitch_events
        .send(twitch_chat("e3", "555", "Taras", "привіт"))
        .unwrap();
    let renamed = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "Команди: !правила"
    })
    .await;
    assert_eq!(renamed["message"]["author"], "Сирник-бот");
    let viewer = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "привіт"
    })
    .await;
    assert_eq!(viewer["message"]["author"], "Taras");
    assert_eq!(viewer["message"]["badges"], json!([]));
    let history = owner.get("/api/v1/chat/history?limit=10").await.1;
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["author"] == "Сирник-бот" && message["badges"] == json!(["bot"])),
        "{history}"
    );

    // The overlay reads its settings without signing in; only staff change them.
    let anonymous = Browser::new(&h.base);
    let (status, defaults) = anonymous.get("/api/v1/chat-overlay/settings").await;
    assert_eq!(status, 200);
    assert_eq!(
        defaults["platforms"],
        json!(["syrnykcast", "twitch", "youtube"])
    );
    assert_eq!(defaults["text"]["line_height"], 135);
    let mut changed = defaults.clone();
    changed["platforms"] = json!(["twitch"]);
    changed["text"]["size"] = json!(500);
    changed["hidden_names"] = json!(["Nightbot", "@nightbot"]);
    changed["platform_looks"]["youtube"]["font"] = json!("Fixel Text");
    changed["custom_css"] = json!(".co-name { letter-spacing: .05em; }");
    // A badge placed in the constructor (В-705) is kept inside its ranges; one that changes
    // nothing is forgotten, so the aligned look stays the default.
    changed["marks"] =
        json!({"logo": {"dx": 500, "rotate": 30}, "vip": {"scale": 100}, "follower": {"dy": -20}});
    assert_eq!(
        anonymous
            .put("/api/v1/admin/chat-overlay", changed.clone())
            .await
            .0,
        401
    );
    let mut sneaky = changed.clone();
    sneaky["platform_looks"]["twitch"]["font"] = json!("x\"; } body { display: none");
    let (status, refusal) = owner.put("/api/v1/admin/chat-overlay", sneaky).await;
    assert_eq!(status, 400);
    assert!(refusal.to_string().contains("Назва шрифту"), "{refusal}");
    let mut unknown_mark = changed.clone();
    unknown_mark["marks"] = json!({"sticker": {"dx": 1}});
    let (status, _) = owner.put("/api/v1/admin/chat-overlay", unknown_mark).await;
    assert!(matches!(status, 400 | 422), "{status}");
    let mut listener = anonymous.socket().await;
    let (status, saved) = owner.put("/api/v1/admin/chat-overlay", changed).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["text"]["size"], 72);
    assert_eq!(saved["hidden_names"], json!(["Nightbot"]));
    assert_eq!(
        saved["marks"],
        json!({
            "logo": {"dx": 100, "dy": 0, "scale": 100, "rotate": 30},
            "follower": {"dx": 0, "dy": -20, "scale": 100, "rotate": 0}
        })
    );
    expect(&mut listener, |frame| frame["t"] == "chat_overlay_changed").await;
    assert_eq!(
        anonymous.get("/api/v1/chat-overlay/settings").await.1["platforms"],
        json!(["twitch"])
    );
    let css = anonymous
        .raw(
            reqwest::Method::GET,
            "/api/v1/chat-overlay/custom.css",
            None,
        )
        .await
        .text()
        .await
        .unwrap();
    assert_eq!(css, ".co-name { letter-spacing: .05em; }");
    assert_eq!(
        anonymous
            .post("/api/v1/admin/chat-overlay/test", json!({}))
            .await
            .0,
        401
    );
    assert_eq!(
        owner
            .post("/api/v1/admin/chat-overlay/test", json!({}))
            .await
            .0,
        200
    );
    expect(&mut listener, |frame| frame["t"] == "chat_overlay_test").await;
    let page = anonymous
        .raw(reqwest::Method::GET, "/chat-overlay", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(page.contains("data-bot-name=\"Сирник-бот\""), "{page}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_clips_section_is_open_to_everyone_and_starts_empty() {
    let h = harness().await;
    let guest = Browser::new(&h.base);
    assert_eq!(
        guest.get("/api/v1/kept-clips").await,
        (200, json!({"clips": [], "more": false}))
    );
    assert_eq!(guest.get("/api/v1/kept-clips?before=10").await.0, 200);
    let page = guest
        .raw(reqwest::Method::GET, "/clips", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(page.contains("/assets/clips.js"), "{page}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_account_is_tied_to_a_profile_with_a_code_typed_in_that_chat() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    configure_provider(&owner, "github").await;
    twitch_is_connected(&h).await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let mut socket = viewer.socket().await;
    assert_eq!(
        Browser::new(&h.base)
            .post("/api/v1/me/chat-link", json!({}))
            .await
            .0,
        401,
        "a code belongs to a signed-in person"
    );
    let (status, issued) = viewer.post("/api/v1/me/chat-link", json!({})).await;
    assert_eq!(status, 200, "{issued}");
    let code = issued["code"].as_str().unwrap().to_owned();
    assert!(code.starts_with("SC-"), "{issued}");
    let mock = h.mock.clone();
    let answer_to = |id: &'static str| {
        let mock = mock.clone();
        async move {
            eventually("the bot's answer on Twitch", || {
                mock.lock()
                    .unwrap()
                    .twitch_sent
                    .iter()
                    .any(|sent| sent["reply_parent_message_id"] == format!("tw-{id}"))
            })
            .await;
            mock.lock()
                .unwrap()
                .twitch_sent
                .iter()
                .find(|sent| sent["reply_parent_message_id"] == format!("tw-{id}"))
                .unwrap()["message"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };

    // A wrong code ties nothing; the right one ties the Twitch account, once.
    h.twitch_events
        .send(twitch_chat("k1", "557", "Olena_tw", "!код SC-WRONG2"))
        .unwrap();
    assert!(answer_to("k1").await.contains("Такого коду немає"));
    h.twitch_events
        .send(twitch_chat(
            "k2",
            "557",
            "Olena_tw",
            &format!("!код {}", code.to_lowercase()),
        ))
        .unwrap();
    assert!(answer_to("k2").await.starts_with("Готово"));
    h.twitch_events
        .send(twitch_chat(
            "k3",
            "558",
            "Stranger",
            &format!("!код {code}"),
        ))
        .unwrap();
    assert_eq!(
        viewer.get("/api/v1/me/chat-link").await.1["linked"],
        json!([{"platform": "twitch", "accounts": 1}])
    );
    let sent = mock.lock().unwrap().twitch_sent.clone();
    assert!(
        !sent
            .iter()
            .any(|line| line["message"].as_str().unwrap_or("").contains(&code)),
        "the code is not passed on: {sent:?}"
    );

    // Her next line on Twitch carries her profile.
    h.twitch_events
        .send(twitch_chat("k4", "557", "Olena_tw", "привіт із Twitch"))
        .unwrap();
    let line = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "привіт із Twitch"
    })
    .await;
    assert_eq!(line["message"]["person_id"], person, "{line}");
    // The stranger who typed the same code after her tied nothing: a code serves once. (Twitch
    // drops a repeated line, so the bot's identical refusal is not checked here.)
    assert_eq!(
        viewer.get("/api/v1/me/chat-link").await.1["linked"],
        json!([{"platform": "twitch", "accounts": 1}])
    );

    // Untying leaves nothing tied.
    assert_eq!(
        viewer
            .json(
                reqwest::Method::DELETE,
                "/api/v1/me/chat-link",
                Some(json!({"platform": "twitch"}))
            )
            .await
            .0,
        200
    );
    assert_eq!(
        viewer.get("/api/v1/me/chat-link").await.1["linked"],
        json!([])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_commands_are_answered_where_they_were_written() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    configure_provider(&owner, "github").await;
    twitch_is_connected(&h).await;
    let stream = json!({"title": "Тихий вечір", "game": "Hitman: Codename 47", "game_url": ""});
    assert_eq!(owner.put("/api/v1/admin/stream", stream).await.0, 200);
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mut socket = viewer.socket().await;

    // On the site the bot answers in this chat, under the command, and nothing goes to Twitch.
    say(&mut socket, "!гра", None).await;
    let command = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "!гра"
    })
    .await;
    let answer = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["badges"] == json!(["bot"])
    })
    .await;
    assert_eq!(
        answer["message"]["text"],
        "Зараз граємо: Hitman: Codename 47"
    );
    assert_eq!(answer["message"]["author"], "Бот");
    assert_eq!(answer["message"]["reply"]["id"], command["message"]["id"]);
    // The pause stops a second answer right away.
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut socket, "!ГРА", None).await;
    expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "!ГРА"
    })
    .await;

    // On Twitch the bot answers on Twitch, threaded under the command.
    h.twitch_events
        .send(twitch_chat("c1", "555", "Taras", "!етер"))
        .unwrap();
    let mock = h.mock.clone();
    eventually("the answer on Twitch", || {
        mock.lock()
            .unwrap()
            .twitch_sent
            .iter()
            .any(|sent| sent["reply_parent_message_id"] == "tw-c1")
    })
    .await;
    let sent = mock.lock().unwrap().twitch_sent.clone();
    let reply = sent
        .iter()
        .find(|sent| sent["reply_parent_message_id"] == "tw-c1")
        .unwrap();
    assert_eq!(reply["message"], "Етер зараз не йде.");
    // «!кліп» on Twitch asks Twitch for a clip only while the stream is on.
    h.twitch_events
        .send(twitch_chat("c9", "556", "Olha", "!кліп"))
        .unwrap();
    eventually("the clip answer on Twitch", || {
        mock.lock()
            .unwrap()
            .twitch_sent
            .iter()
            .any(|sent| sent["reply_parent_message_id"] == "tw-c9")
    })
    .await;
    {
        let mock = mock.lock().unwrap();
        let answer = mock
            .twitch_sent
            .iter()
            .find(|sent| sent["reply_parent_message_id"] == "tw-c9")
            .unwrap();
        assert_eq!(answer["message"], "Кліп можна зробити лише під час етеру.");
        assert!(
            !mock
                .helix_calls
                .iter()
                .any(|call| call.path.starts_with("/helix/clips")),
            "no clip is asked for while offline"
        );
    }
    assert!(
        !sent
            .iter()
            .any(|line| line["message"].as_str().unwrap_or("").contains("!гра")),
        "a command from the site was relayed: {sent:?}"
    );
    // The bot hears its own answer: it shows under the bot's name and is not answered again.
    h.twitch_events
        .send(twitch_chat("c2", "200", "syrnyk_bot", "Етер зараз не йде."))
        .unwrap();
    // `twitch_chat` already writes `tw-` into the platform id, and the bridge adds its own.
    let echo = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["id"] == "tw-tw-c2"
    })
    .await;
    assert_eq!(echo["message"]["badges"], json!(["bot"]));

    // Only whoever runs the bot changes the list; it is checked before it is saved.
    assert_eq!(viewer.get("/api/v1/admin/commands").await.0, 403);
    let (status, list) = owner.get("/api/v1/admin/commands").await;
    assert_eq!(status, 200);
    assert_eq!(list["commands"][0]["name"], "гра");
    let mut commands = list["commands"].as_array().unwrap().clone();
    commands.push(json!({"name": "!Linux", "response": "{user}, ставимо Linux: {args} ({count})", "cooldown_seconds": 0}));
    commands.push(
        json!({"name": "бан_усіх", "response": "Лише для модераторів", "audience": "moderators"}),
    );
    let bad = json!([{"name": "x", "response": "{password}"}]);
    let (status, error) = owner.put("/api/v1/admin/commands", bad).await;
    assert_eq!(status, 400);
    assert!(
        error["error"].as_str().unwrap().contains("{password}"),
        "{error}"
    );
    assert_eq!(
        viewer
            .put("/api/v1/admin/commands", json!(commands))
            .await
            .0,
        403
    );
    let (status, saved) = owner.put("/api/v1/admin/commands", json!(commands)).await;
    assert_eq!(status, 200, "{saved}");
    assert!(
        saved["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["name"] == "linux")
    );

    // What a viewer writes after the command never brings a link or a mention into the answer.
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut socket, "!linux https://spam.example @Taras", None).await;
    let custom = expect(&mut socket, |frame| {
        frame["t"] == "message"
            && frame["message"]["badges"] == json!(["bot"])
            && frame["message"]["text"]
                .as_str()
                .unwrap_or("")
                .contains("Linux")
    })
    .await;
    let me = viewer.get("/api/v1/me").await.1["viewer"]["display_name"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        custom["message"]["text"],
        format!("{me}, ставимо Linux: [посилання] Taras (1)")
    );
    // A command for moderators does nothing for a viewer.
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut socket, "!бан_усіх", None).await;
    say_after_pause(&mut socket, "звичайне повідомлення").await;
    let next = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "звичайне повідомлення"
    })
    .await;
    assert_ne!(next["message"]["badges"], json!(["bot"]));
    let history = owner
        .get("/api/v1/chat/history?limit=50")
        .await
        .1
        .to_string();
    assert!(!history.contains("Лише для модераторів"), "{history}");
}

async fn say_after_pause(socket: &mut Socket, text: &str) {
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(socket, text, None).await;
}

#[tokio::test]
async fn a_program_connects_only_when_the_owner_opens_the_window_and_types_its_code() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let program = Browser::new(&h.base);

    // Closed by default: nobody can even ask, from anywhere.
    let (status, refused) = program
        .post("/api/v1/app/pair", json!({"name": "RustTheater в OBS"}))
        .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "pairing_closed");
    assert_eq!(refused["approve_path"], "/admin#rewards");

    // Only the owner opens the window, lists and answers requests.
    assert_eq!(
        viewer
            .post("/api/v1/admin/app-pairs/open", json!({}))
            .await
            .0,
        403
    );
    assert_eq!(viewer.get("/api/v1/admin/app-pairs").await.0, 403);
    let (status, opened) = owner.post("/api/v1/admin/app-pairs/open", json!({})).await;
    assert_eq!(status, 200, "{opened}");
    assert!(opened["open_until"].as_i64().unwrap() > 0);

    let (status, asked) = program
        .post("/api/v1/app/pair", json!({"name": "RustTheater в OBS"}))
        .await;
    assert_eq!(status, 200, "{asked}");
    let code = asked["code"].as_str().unwrap().to_owned();
    let collect = json!({"id": asked["id"], "secret": asked["secret"]});
    assert_eq!(code.len(), 9);
    // The owner's list shows the request but never its code.
    let (_, listed) = owner.get("/api/v1/admin/app-pairs").await;
    assert_eq!(listed["requests"][0]["name"], "RustTheater в OBS");
    assert!(!listed.to_string().contains(&code));

    assert_eq!(
        program
            .post("/api/v1/app/pair/collect", collect.clone())
            .await
            .1["status"],
        "waiting"
    );
    let wrong = json!({"id": asked["id"], "secret": "guess"});
    assert_eq!(
        program.post("/api/v1/app/pair/collect", wrong).await.1["status"],
        "gone"
    );
    // Someone who is not the owner, or a wrong code, gets nothing.
    assert_eq!(
        viewer
            .post(
                &format!("/api/v1/admin/app-pairs/{code}/approve"),
                json!({})
            )
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .post("/api/v1/admin/app-pairs/ZZZZ-ZZZZ/approve", json!({}))
            .await
            .0,
        400
    );

    // The owner types the code (small letters and no dash are fine).
    let typed = code.to_lowercase().replace('-', "");
    let (status, approved) = owner
        .post(
            &format!("/api/v1/admin/app-pairs/{typed}/approve"),
            json!({}),
        )
        .await;
    assert_eq!(status, 200, "{approved}");
    let (_, got) = program
        .post("/api/v1/app/pair/collect", collect.clone())
        .await;
    assert_eq!(got["status"], "approved");
    let token = got["token"].as_str().unwrap().to_owned();
    assert!(token.starts_with("sca_"));
    // Handed out once.
    assert_eq!(
        program.post("/api/v1/app/pair/collect", collect).await.1["status"],
        "gone"
    );
    // The token works for rewards, like one made by hand, and is in the owner's list.
    let who = program
        .client
        .get(format!("{}/api/v1/app/whoami", h.base))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(who.status().as_u16(), 200);
    let (_, tokens) = owner.get("/api/v1/admin/app-tokens").await;
    assert!(tokens.to_string().contains("RustTheater в OBS"));

    // One connection per opening: the window closed by itself.
    assert_eq!(
        program
            .post("/api/v1/app/pair", json!({"name": "RustTheater"}))
            .await
            .0,
        403
    );
}

/// The stream key reaches a program only through a request that asked for it and that the owner
/// approved (`stream` scope), so RustTheater can fill in OBS without anything copied.
#[tokio::test]
async fn a_program_gets_the_stream_address_and_key_only_when_the_owner_approved_asking_for_them() {
    let h = harness().await;
    let owner = owner(&h).await;
    let program = Browser::new(&h.base);
    let stream_setup = |token: String| {
        let client = program.client.clone();
        let url = format!("{}/api/v1/app/stream", h.base);
        async move {
            let response = client.get(url).bearer_auth(token).send().await.unwrap();
            let status = response.status().as_u16();
            let no_store = response
                .headers()
                .get("cache-control")
                .is_some_and(|value| value == "no-store");
            (
                status,
                no_store,
                response.json::<Value>().await.unwrap_or_default(),
            )
        }
    };
    let pair = |request: Value| {
        let (owner, program) = (&owner, &program);
        async move {
            owner.post("/api/v1/admin/app-pairs/open", json!({})).await;
            let (status, asked) = program.post("/api/v1/app/pair", request).await;
            assert_eq!(status, 200, "{asked}");
            let listed = owner.get("/api/v1/admin/app-pairs").await.1;
            let wants_stream = listed["requests"][0]["wants_stream"].clone();
            let code = asked["code"].as_str().unwrap().to_owned();
            let (status, approved) = owner
                .post(
                    &format!("/api/v1/admin/app-pairs/{code}/approve"),
                    json!({}),
                )
                .await;
            assert_eq!(status, 200, "{approved}");
            let collect = json!({"id": asked["id"], "secret": asked["secret"]});
            let got = program.post("/api/v1/app/pair/collect", collect).await.1;
            (wants_stream, got["token"].as_str().unwrap().to_owned())
        }
    };

    // Asked for and approved: the owner saw it in the list, and the program gets what OBS needs.
    let (wants_stream, token) = pair(json!({
        "name": "RustTheater в OBS",
        "scopes": ["stream", "admin"],
    }))
    .await;
    assert_eq!(wants_stream, true);
    let who = program
        .client
        .get(format!("{}/api/v1/app/whoami", h.base))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(who["scopes"], json!(["rewards", "stream"]), "{who}");
    assert_eq!(who["api_version"], 4);
    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, no_store, setup) = stream_setup(token.clone()).await;
    assert_eq!(status, 200, "{setup}");
    assert!(no_store, "the key is never cached");
    assert_eq!(setup["service"], "whip_custom");
    assert_eq!(setup["server"], format!("{}/whip", h.base));
    assert_eq!(setup["bearer_token"], key);
    // A new key in the panel: the program reads the new one.
    let (status, rotated) = owner.post("/api/v1/admin/stream-key", json!({})).await;
    assert_eq!(status, 200, "{rotated}");
    let (_, _, setup) = stream_setup(token).await;
    assert_eq!(setup["bearer_token"], rotated["stream_key"]);
    assert_ne!(setup["bearer_token"], key);

    // Older programs ask for nothing: rewards only, and the key stays on the site.
    let (wants_stream, rewards_only) = pair(json!({"name": "RustTheater"})).await;
    assert_eq!(wants_stream, false);
    let (status, _, refused) = stream_setup(rewards_only).await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "stream_not_allowed");
    // A token made by hand opens rewards only, too.
    let made = owner
        .post("/api/v1/admin/app-tokens", json!({"name": "Свій скрипт"}))
        .await
        .1;
    let (status, _, _) = stream_setup(made["secret"].as_str().unwrap().to_owned()).await;
    assert_eq!(status, 403);
    // Without a token, nothing; the owner's cookie does not open it either.
    assert_eq!(stream_setup("sca_wrong".into()).await.0, 401);
    assert_eq!(owner.get("/api/v1/app/stream").await.0, 401);
}

#[tokio::test(flavor = "multi_thread")]
async fn donations_with_the_code_fill_the_wallet_and_it_buys_subscriptions() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (status, connected) = owner
        .put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}))
        .await;
    assert_eq!(status, 200, "{connected}");

    // Off until the streamer turns it on; tiers must grow in price.
    let anonymous = Browser::new(&h.base);
    assert_eq!(
        anonymous.get("/api/v1/subscriptions").await.1["enabled"],
        false
    );
    let mut settings = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    settings["enabled"] = json!(true);
    let mut wrong = settings.clone();
    wrong["tiers"][1]["price"] = json!(40);
    assert_eq!(owner.put("/api/v1/admin/subscriptions", wrong).await.0, 400);
    assert_eq!(
        anonymous
            .put("/api/v1/admin/subscriptions", settings.clone())
            .await
            .0,
        401
    );
    assert_eq!(
        owner.put("/api/v1/admin/subscriptions", settings).await.0,
        200
    );

    // The streamer names the channel's currency («Сирники»).
    let mut currency = owner.get("/api/v1/admin/currency").await.1;
    assert_eq!(currency["per_hryvnia"], 1);
    currency["name_one"] = json!("сирник");
    currency["name_few"] = json!("");
    currency["name_many"] = json!("сирників");
    assert_eq!(
        owner
            .put("/api/v1/admin/currency", currency.clone())
            .await
            .0,
        400
    );
    currency["name_few"] = json!("сирники");
    assert_eq!(
        anonymous
            .put("/api/v1/admin/currency", currency.clone())
            .await
            .0,
        401
    );
    currency["transfer_details"] = json!("  Картка 0000 0000 0000 0000,\n отримувач Олена ");
    assert_eq!(owner.put("/api/v1/admin/currency", currency).await.0, 200);
    let saved = owner.get("/api/v1/admin/currency").await.1;
    assert_eq!(
        saved["transfer_details"],
        "Картка 0000 0000 0000 0000, отримувач Олена"
    );
    let offer = anonymous.get("/api/v1/subscriptions").await.1;
    assert_eq!(
        offer["currency"]["transfer_details"],
        "Картка 0000 0000 0000 0000, отримувач Олена"
    );
    assert_eq!(offer["enabled"], true);
    assert_eq!(offer["donatello_url"], "https://donatello.to/test-channel");
    assert_eq!(offer["currency"]["name_many"], "сирників");
    let prices: Vec<i64> = offer["tiers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tier| tier["price"].as_i64().unwrap())
        .collect();
    assert_eq!(prices, [50, 100, 300]);

    // A viewer gets a personal code that stays the same, and an empty wallet.
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(anonymous.get("/api/v1/me/subscription").await.0, 401);
    let mine = viewer.get("/api/v1/me/subscription").await.1;
    let code = mine["code"].as_str().unwrap().to_owned();
    assert!(code.starts_with("SC-") && code.len() == 9, "{code}");
    assert_eq!(mine["status"], Value::Null);
    assert_eq!(mine["balance"], 0);
    assert_eq!(
        viewer.get("/api/v1/me/subscription").await.1["code"],
        code.as_str()
    );
    let me = viewer.get("/api/v1/me").await.1;
    let name = me["viewer"]["display_name"].as_str().unwrap().to_owned();
    let person = me["viewer"]["id"].as_str().unwrap().to_owned();
    // A transfer's payment purpose carries the code: the streamer finds its owner by it.
    let by_code = owner
        .get(&format!(
            "/api/v1/admin/people?q=topup%20{}",
            code.to_lowercase()
        ))
        .await
        .1;
    assert_eq!(by_code[0]["id"], person.as_str(), "{by_code}");

    // Nobody is live here: donations with the code still fill the wallet, any sum, and the code
    // stays out of the chat.
    let mut staff = owner.socket().await;
    {
        let mut mock = h.mock.lock().unwrap();
        mock.donations.insert(
            0,
            donation(
                "S1",
                "Будь-яке ім'я",
                &format!("Тримай {} 💛", code.to_lowercase()),
                100,
                true,
            ),
        );
        mock.donations.insert(
            0,
            donation("S2", "Інша людина", &format!("ще {code}"), 30, true),
        );
    }
    let support = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["id"] == "dn-S1"
    })
    .await;
    assert_eq!(support["message"]["text"], "Тримай 💛");
    expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["id"] == "dn-S2"
    })
    .await;
    let mine = viewer.get("/api/v1/me/subscription").await.1;
    assert_eq!(mine["balance"], 130);
    assert_eq!(mine["history"][0]["kind"], "donation");
    assert_eq!(mine["history"][0]["detail"]["hryvnias"], 30);
    // The same donation never counts twice.
    assert_eq!(
        syrnykcast::wallet::credit_donation(&h.app, "dn-S1".into(), &code, 100)
            .await
            .unwrap(),
        None
    );

    // The window asks the price first; too little in the wallet is said plainly.
    let quote = viewer
        .get("/api/v1/me/subscription/quote?tier=3&months=1")
        .await
        .1;
    assert_eq!(
        (quote["cost"].clone(), quote["enough"].clone()),
        (json!(300), json!(false))
    );
    let (status, refused) = viewer
        .post("/api/v1/me/subscription", json!({"tier": 3, "months": 1}))
        .await;
    assert_eq!(status, 400);
    assert!(
        refused
            .to_string()
            .contains("потрібно 300 сирників, а в гаманці 130 сирників"),
        "{refused}"
    );

    // Two months of tier 1 at once.
    let (status, bought) = viewer
        .post("/api/v1/me/subscription", json!({"tier": 1, "months": 2}))
        .await;
    assert_eq!(status, 200, "{bought}");
    assert_eq!(bought["balance"], 30);
    assert_eq!(bought["status"]["tier"], 1);
    assert_eq!(bought["status"]["months"], 2);
    assert_eq!(
        bought["status"]["request_seconds"], 600,
        "two months paid, still one month's minutes"
    );
    let thanks = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "subscription"
    })
    .await;
    assert_eq!(thanks["message"]["author"], name.as_str());
    assert_eq!(thanks["message"]["notice"]["count"], 2);
    assert_eq!(thanks["message"]["notice"]["level"], "Рівень 1");

    // Lifting the paid time to tier 2 costs the difference; the streamer tops the wallet up by hand.
    let app = h.app.clone();
    app.db
        .run(|db| db.execute("UPDATE subscriptions SET request_seconds = 300", []))
        .await
        .unwrap();
    let lift = viewer
        .get("/api/v1/me/subscription/quote?tier=2&months=0")
        .await
        .1;
    assert_eq!(lift["cost"], 100, "two months at 50 more each");
    assert_eq!(lift["enough"], false);
    assert_eq!(
        viewer
            .post(
                "/api/v1/admin/wallet/adjust",
                json!({"person_id": person, "amount": 100})
            )
            .await
            .0,
        403,
        "a viewer cannot fill their own wallet"
    );
    let (status, adjusted) = owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 100, "note": "донат без коду"}),
        )
        .await;
    assert_eq!((status, adjusted["balance"].clone()), (200, json!(130)));
    let expires = bought["status"]["expires_at"].as_i64().unwrap();
    let (status, lifted) = viewer
        .post("/api/v1/me/subscription", json!({"tier": 2, "months": 0}))
        .await;
    assert_eq!(status, 200, "{lifted}");
    assert_eq!(lifted["balance"], 30);
    assert_eq!(lifted["status"]["tier"], 2);
    assert_eq!(lifted["status"]["expires_at"], expires, "the end stays");
    assert_eq!(lifted["status"]["months"], 2);
    assert_eq!(
        lifted["status"]["request_seconds"], 1500,
        "the five minutes already used stay used"
    );
    let (status, lower) = viewer
        .post("/api/v1/me/subscription", json!({"tier": 1, "months": 1}))
        .await;
    assert_eq!(status, 400);
    assert!(lower.to_string().contains("вищий рівень"), "{lower}");

    // The badge shows next to the name, and the list under the stream knows the subscriber.
    let list = anonymous.get("/api/v1/subscribers").await.1;
    assert_eq!(list[0]["name"], name.as_str());
    assert_eq!(list[0]["tier_name"], "Рівень 2");
    let mut socket = viewer.socket().await;
    say(&mut socket, "я тепер підписник", None).await;
    let line = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "я тепер підписник"
    })
    .await;
    assert_eq!(
        line["message"]["subscription"],
        json!({"tier": 2, "months": 2, "badge": 1})
    );

    // The streamer's tools: give, move to another tier, take away, take from the wallet.
    let other = Browser::new(&h.base);
    other.oauth("/auth/start/github", "github", "taras").await;
    let taras = other.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let nothing = owner
        .post(
            "/api/v1/admin/subscriptions/grant",
            json!({"person_id": taras, "tier": 2, "months": 0}),
        )
        .await;
    assert_eq!(nothing.0, 400, "{}", nothing.1);
    let (status, given) = owner
        .post(
            "/api/v1/admin/subscriptions/grant",
            json!({"person_id": taras, "tier": 3, "months": 1}),
        )
        .await;
    assert_eq!(status, 200, "{given}");
    assert_eq!(given["status"]["films"], 1);
    let (status, moved) = owner
        .post(
            "/api/v1/admin/subscriptions/grant",
            json!({"person_id": taras, "tier": 1, "months": 0}),
        )
        .await;
    assert_eq!(status, 200, "{moved}");
    assert_eq!(moved["status"]["tier"], 1);
    assert_eq!(moved["status"]["months"], 1);
    let card = owner
        .get(&format!("/api/v1/admin/subscriptions/people/{taras}"))
        .await
        .1;
    assert_eq!(card["status"]["tier"], 1);
    assert_eq!(card["balance"], 0);
    assert_eq!(
        other
            .post(
                "/api/v1/admin/subscriptions/revoke",
                json!({"person_id": taras})
            )
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .post(
                "/api/v1/admin/subscriptions/revoke",
                json!({"person_id": taras})
            )
            .await
            .0,
        200
    );
    assert_eq!(
        other.get("/api/v1/me/subscription").await.1["status"],
        Value::Null
    );
    assert_eq!(
        owner
            .post(
                "/api/v1/admin/subscriptions/revoke",
                json!({"person_id": taras})
            )
            .await
            .0,
        400
    );
    let (status, too_much) = owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": -31}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(
        too_much.to_string().contains("лише 30 сирників"),
        "{too_much}"
    );

    // Gifts (В-433, В-434): live only, to someone else, the same tier or none, from the wallet.
    let gift = |tier: u64| json!({"person_id": taras, "tier": tier});
    let (status, offline) = viewer.post("/api/v1/me/subscription/gift", gift(1)).await;
    assert_eq!(status, 400);
    assert!(offline.to_string().contains("під час етеру"), "{offline}");
    assert_eq!(
        anonymous.get("/api/v1/subscriptions").await.1["gifts_open"],
        false
    );
    let refused = |result: Result<_, syrnykcast::subscriptions::GiftRefusal>| result.unwrap_err();
    assert_eq!(
        refused(
            syrnykcast::subscriptions::gift(&h.app, person.clone(), person.clone(), 1, true)
                .await
                .unwrap()
        ),
        syrnykcast::subscriptions::GiftRefusal::ToSelf
    );
    let poor = refused(
        syrnykcast::subscriptions::gift(&h.app, person.clone(), taras.clone(), 1, true)
            .await
            .unwrap(),
    );
    assert!(
        poor.to_string()
            .contains("коштує 50 сирників, а в гаманці 30 сирників"),
        "{poor}"
    );
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 70}),
        )
        .await;
    let given = syrnykcast::subscriptions::gift(&h.app, person.clone(), taras.clone(), 1, true)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(given.recipient_name, "Тарас");
    let line = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "gift"
    })
    .await;
    assert_eq!(line["message"]["notice"]["recipient"], "Тарас");
    assert_eq!(line["message"]["notice"]["level"], "Рівень 1");
    let card = owner
        .get(&format!("/api/v1/admin/subscriptions/people/{taras}"))
        .await
        .1;
    assert_eq!(card["status"]["tier"], 1);
    let mine = viewer.get("/api/v1/me/subscription").await.1;
    assert_eq!(mine["balance"], 50);
    assert_eq!(mine["history"][0]["kind"], "gift");
    assert_eq!(mine["history"][0]["detail"]["to"], "Тарас");
    let other_tier = refused(
        syrnykcast::subscriptions::gift(&h.app, person.clone(), taras.clone(), 2, true)
            .await
            .unwrap(),
    );
    assert_eq!(
        other_tier,
        syrnykcast::subscriptions::GiftRefusal::OtherTier
    );
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": -20}),
        )
        .await;

    // After a long pause more than a page of donations waits: the older page still fills wallets,
    // without flooding the chat with old donations.
    {
        let mut mock = h.mock.lock().unwrap();
        mock.donations
            .insert(0, donation("OLD", "Давно", &code, 50, true));
        for index in 0..20 {
            mock.donations.insert(
                0,
                donation(&format!("N{index}"), "Хтось", "без коду", 10, true),
            );
        }
    }
    expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["id"] == "dn-N19"
    })
    .await;
    assert_eq!(viewer.get("/api/v1/me/subscription").await.1["balance"], 80);

    // A new paid month brings a fresh allowance, not a sum of all months.
    app.db
        .run(|db| {
            db.execute(
                "UPDATE subscriptions SET run_started_at = run_started_at - 31 * 86400000, request_seconds = 0",
                [],
            )
        })
        .await
        .unwrap();
    let renewed = viewer.get("/api/v1/me/subscription").await.1["status"].clone();
    assert_eq!(renewed["request_seconds"], 1800);
}

#[tokio::test(flavor = "multi_thread")]
async fn subscribers_make_share_and_send_their_own_sticker_packs() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    let mut ids = Vec::new();
    for who in [&olena, &taras] {
        ids.push(
            who.get("/api/v1/me").await.1["viewer"]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let (olena_id, taras_id) = (ids[0].clone(), ids[1].clone());
    assert_ne!(olena_id, taras_id);
    let olena_name = olena.get("/api/v1/me").await.1["viewer"]["display_name"].clone();
    let png = |side: u32| png_file(side, side);
    let upload = |who: &Browser, pack: &str, name: &str, body: Vec<u8>| {
        who.client
            .post(format!(
                "{}/api/v1/me/packs/{pack}/items/{name}?mode=manual",
                h.base
            ))
            .header("Origin", &h.base)
            .header("Cookie", who.cookie_header())
            .body(body)
            .send()
    };

    // On by default (В-747), but only for subscribers whose tier includes stickers.
    let mine = olena.get("/api/v1/me/packs").await.1;
    assert_eq!(mine["allowed"], false);
    assert!(
        mine["reason"].as_str().unwrap().contains("передплатників"),
        "{mine}"
    );
    assert_eq!(
        owner.get("/api/v1/admin/packs").await.1["settings"]["enabled"],
        true
    );
    assert_eq!(mine["limits"]["stickers"], 50);
    assert_eq!(mine["limits"]["emoji"], 150);
    let settings = json!({"enabled": true, "review": false});
    assert_eq!(
        olena.put("/api/v1/admin/packs", settings.clone()).await.0,
        403
    );
    assert_eq!(owner.put("/api/v1/admin/packs", settings).await.0, 200);
    let new_pack = json!({"name": "  Мої   котики ", "kind": "stickers"});
    let (status, refused) = olena.post("/api/v1/me/packs", new_pack.clone()).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("передплатників"), "{refused}");
    for person in [&olena_id, &taras_id] {
        let grant = json!({"person_id": person, "tier": 1, "months": 1});
        assert_eq!(
            owner
                .post("/api/v1/admin/subscriptions/grant", grant)
                .await
                .0,
            200
        );
    }

    // A subscriber makes a pack and fills it. Without the nudity filter's model nobody can vouch
    // for a picture, so it waits for the owner; with it, it shows at once.
    let (status, made) = olena.post("/api/v1/me/packs", new_pack).await;
    assert_eq!(status, 200, "{made}");
    let pack = made["id"].as_str().unwrap().to_owned();
    let added = upload(&olena, &pack, "kit", png(256)).await.unwrap();
    assert_eq!(added.status(), 200);
    assert_eq!(added.json::<Value>().await.unwrap()["shown"], false);
    let show = json!({"pack_id": pack, "name": "kit", "show": true});
    assert_eq!(owner.post("/api/v1/admin/packs/decide", show).await.0, 200);
    assert_eq!(
        upload(&olena, &pack, "x", png(64)).await.unwrap().status(),
        400,
        "a one-letter name"
    );
    assert_eq!(
        upload(&taras, &pack, "chuzhyi", png(64))
            .await
            .unwrap()
            .status(),
        404,
        "nobody fills another person's pack"
    );
    let mine = olena.get("/api/v1/me/packs").await.1;
    assert_eq!(mine["own"][0]["name"], "Мої котики");
    assert_eq!(mine["own"][0]["items"][0]["state"], "ready");
    assert_eq!(mine["usage"]["stickers"], 1);

    // The streamer sets the limits; impossible ones are refused.
    let overview = owner.get("/api/v1/admin/packs").await.1;
    assert_eq!(overview["limits"]["megabytes"], 25, "{overview}");
    assert!(
        overview["free_bytes"]
            .as_u64()
            .is_some_and(|bytes| bytes > 0)
    );
    let tight = json!({"enabled": true, "review": false,
        "limits": {"stickers": 1, "emoji": 150, "megabytes": 25, "library": 20, "saved": 200}});
    let broken = json!({"enabled": true, "review": false,
        "limits": {"stickers": 0, "emoji": 150, "megabytes": 25, "library": 20, "saved": 200}});
    assert_eq!(owner.put("/api/v1/admin/packs", broken).await.0, 400);
    assert_eq!(owner.put("/api/v1/admin/packs", tight).await.0, 200);
    assert_eq!(
        olena.get("/api/v1/me/packs").await.1["limits"]["stickers"],
        1
    );
    let over = upload(&olena, &pack, "kit_more", png(64)).await.unwrap();
    assert_eq!(over.status(), 400);
    let over = over.text().await.unwrap();
    assert!(over.contains("1 наліпка"), "{over}");
    assert_eq!(
        owner
            .put(
                "/api/v1/admin/packs",
                json!({"enabled": true, "review": false})
            )
            .await
            .0,
        200,
        "settings without limits keep the defaults"
    );
    assert_eq!(
        olena.get("/api/v1/me/packs").await.1["limits"]["stickers"],
        50
    );

    // It is in the sticker menu and goes to chat, free for a tier with stickers.
    let offer = olena.get("/api/v1/stickers").await.1;
    assert_eq!(offer["enabled"], true, "{offer}");
    assert_eq!(offer["channel"], false);
    assert_eq!(offer["packs"][0]["items"][0]["name"], "kit");
    let (status, sent) = olena
        .post("/api/v1/me/stickers", json!({"name": "kit", "pack": pack}))
        .await;
    assert_eq!((status, sent["cost"].clone()), (200, json!(0)), "{sent}");
    let history = olena.get("/api/v1/chat/history").await.1;
    let last = history.as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["sticker"]["name"], "kit", "{last}");

    // Not shared yet: another subscriber can neither add it nor send from it.
    assert_eq!(
        taras.get("/api/v1/packs").await.1,
        json!([]),
        "nothing shared"
    );
    assert_eq!(
        taras
            .post(&format!("/api/v1/me/library/{pack}"), json!({}))
            .await
            .0,
        400
    );
    assert_eq!(
        taras
            .post("/api/v1/me/stickers", json!({"name": "kit", "pack": pack}))
            .await
            .0,
        400
    );

    // Shared: listed, added to another subscriber's menu, sent from there.
    let share = json!({"name": "Мої котики", "shared": true});
    assert_eq!(
        taras
            .put(&format!("/api/v1/me/packs/{pack}"), share.clone())
            .await
            .0,
        400,
        "only the author shares"
    );
    assert_eq!(
        olena
            .put(&format!("/api/v1/me/packs/{pack}"), share)
            .await
            .0,
        200
    );
    let listed = taras.get("/api/v1/packs").await.1;
    assert_eq!(listed[0]["id"], pack.as_str(), "{listed}");
    assert_eq!(listed[0]["author"], olena_name);
    assert_eq!(
        olena
            .post(&format!("/api/v1/me/library/{pack}"), json!({}))
            .await
            .0,
        400,
        "one's own pack is already in the menu"
    );
    assert_eq!(
        taras
            .post(&format!("/api/v1/me/library/{pack}"), json!({}))
            .await
            .0,
        200
    );
    assert_eq!(
        taras.get("/api/v1/me/packs").await.1["added"][0]["id"],
        pack.as_str()
    );
    assert_eq!(
        taras
            .post("/api/v1/me/stickers", json!({"name": "kit", "pack": pack}))
            .await
            .0,
        200
    );
    assert_eq!(taras.get("/api/v1/packs").await.1[0]["adds"], 1);

    // A follower without a subscription may collect the pack, but not use it.
    let follower = Browser::new(&h.base);
    follower
        .oauth("/auth/start/github", "github", "lookalike")
        .await;
    assert_eq!(
        follower
            .post(&format!("/api/v1/me/library/{pack}"), json!({}))
            .await
            .0,
        200
    );
    assert_eq!(taras.get("/api/v1/packs").await.1[0]["adds"], 2);
    let (status, refused) = follower
        .post("/api/v1/me/stickers", json!({"name": "kit", "pack": pack}))
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("передплатник"), "{refused}");
    // Pictures are protected from downloading (В-767): another person gets no archive, while the
    // author always gets their own.
    let archive_path = format!("/api/v1/packs/{pack}/archive");
    assert_eq!(
        follower
            .raw(reqwest::Method::GET, &archive_path, None)
            .await
            .status(),
        404,
        "protected by default"
    );
    assert_eq!(
        olena
            .raw(reqwest::Method::GET, &archive_path, None)
            .await
            .status(),
        200,
        "the author's own pack"
    );
    // A new pack refuses a byte-for-byte copy of somebody else's protected picture.
    let (status, copies) = taras
        .post(
            "/api/v1/me/packs",
            json!({"name": "Копії", "kind": "stickers"}),
        )
        .await;
    assert_eq!(status, 200, "{copies}");
    let copies = copies["id"].as_str().unwrap().to_owned();
    let refused = upload(&taras, &copies, "kopiia", png(256)).await.unwrap();
    assert_eq!(refused.status(), 400);
    assert!(
        refused.text().await.unwrap().contains("байт у байт"),
        "a copy of olena's kit"
    );
    // The author marks one picture «Вільне до завантаження» (В-768) and the whole pack
    // «Зроблено за допомогою ШІ» (В-769); both travel with the pack.
    assert_eq!(
        olena
            .put(
                &format!("/api/v1/me/packs/{pack}/items/kit"),
                json!({"free_download": true}),
            )
            .await
            .0,
        200
    );
    assert_eq!(
        taras
            .put(
                &format!("/api/v1/me/packs/{pack}/items/kit"),
                json!({"free_download": true}),
            )
            .await
            .0,
        404,
        "only the author marks"
    );
    let marked = json!({"name": "Мої котики", "shared": true, "marks": {"ai_made": true}});
    assert_eq!(
        olena
            .put(&format!("/api/v1/me/packs/{pack}"), marked)
            .await
            .0,
        200
    );
    let shared = taras.get(&format!("/api/v1/packs/{pack}")).await.1;
    assert_eq!(shared["marks"]["ai_made"], true, "{shared}");
    assert_eq!(shared["marks"]["free_download"], false, "{shared}");
    assert_eq!(
        shared["items"][0]["marks"]["free_download"], true,
        "{shared}"
    );
    // A free picture may be copied into another pack.
    assert_eq!(
        upload(&taras, &copies, "kopiia", png(256))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        taras
            .raw(
                reqwest::Method::DELETE,
                &format!("/api/v1/me/packs/{copies}"),
                None
            )
            .await
            .status(),
        200
    );
    // The free pictures can be downloaded as an archive for one's own use elsewhere.
    let archive = follower
        .raw(reqwest::Method::GET, &archive_path, None)
        .await;
    assert_eq!(archive.status(), 200);
    assert_eq!(archive.headers()["content-type"], "application/zip");
    assert!(
        archive.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("attachment")
    );
    let bytes = archive.bytes().await.unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"), "a ZIP archive");
    assert!(
        bytes.windows(4).any(|window| window == b"kit."),
        "the sticker kit is inside"
    );
    assert!(
        !bytes.windows(9).any(|window| window == b"nefilter."),
        "only shown pictures"
    );
    assert_eq!(
        Browser::new(&h.base)
            .raw(reqwest::Method::GET, &archive_path, None)
            .await
            .status(),
        401,
        "only for people signed in"
    );

    // A sticker seen in the chat can be saved and sent again (В-453); only a real sticker message.
    let history = taras.get("/api/v1/chat/history").await.1;
    let sticker_message = history
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["sticker"]["name"] == "kit")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, saved) = taras
        .post("/api/v1/me/saved", json!({"message_id": sticker_message}))
        .await;
    assert_eq!(status, 200, "{saved}");
    let hash = saved["hash"].as_str().unwrap().to_owned();
    assert_eq!(taras.get("/api/v1/me/saved").await.1[0]["name"], "kit");
    assert_eq!(
        taras.get("/api/v1/stickers").await.1["saved"][0]["hash"],
        hash.as_str()
    );
    let (status, sent) = taras
        .post("/api/v1/me/stickers", json!({"name": "kit", "saved": hash}))
        .await;
    assert_eq!((status, sent["cost"].clone()), (200, json!(0)), "{sent}");
    let mut text_socket = taras.socket().await;
    say(&mut text_socket, "просто текст", None).await;
    let text_line = expect(&mut text_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "просто текст"
    })
    .await;
    let text_id = text_line["message"]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        taras
            .post("/api/v1/me/saved", json!({"message_id": text_id}))
            .await
            .0,
        400,
        "a text message has no sticker to save"
    );
    assert_eq!(
        Browser::new(&h.base)
            .post("/api/v1/me/saved", json!({"message_id": sticker_message}))
            .await
            .0,
        401
    );
    assert_eq!(
        olena
            .post("/api/v1/me/stickers", json!({"name": "kit", "saved": hash}))
            .await
            .0,
        400,
        "only one's own saved stickers"
    );
    assert_eq!(
        taras
            .json(
                reqwest::Method::DELETE,
                &format!("/api/v1/me/saved/{hash}"),
                None
            )
            .await
            .0,
        200
    );
    assert_eq!(taras.get("/api/v1/me/saved").await.1, json!([]));

    // When the owner wants to see every new picture first, it waits; the owner shows it.
    assert_eq!(
        owner
            .put(
                "/api/v1/admin/packs",
                json!({"enabled": true, "review": true})
            )
            .await
            .0,
        200
    );
    let waits = upload(&olena, &pack, "kit_2", png(128)).await.unwrap();
    assert_eq!(waits.json::<Value>().await.unwrap()["shown"], false);
    assert_eq!(
        olena
            .post(
                "/api/v1/me/stickers",
                json!({"name": "kit_2", "pack": pack})
            )
            .await
            .0,
        400,
        "a waiting picture is not sent"
    );
    let overview = owner.get("/api/v1/admin/packs").await.1;
    assert_eq!(overview["waiting"][0]["name"], "kit_2", "{overview}");
    assert_eq!(overview["packs"], 1);
    let show = json!({"pack_id": pack, "name": "kit_2", "show": true});
    assert_eq!(
        olena
            .post("/api/v1/admin/packs/decide", show.clone())
            .await
            .0,
        403
    );
    assert_eq!(owner.post("/api/v1/admin/packs/decide", show).await.0, 200);
    assert_eq!(
        olena
            .post(
                "/api/v1/me/stickers",
                json!({"name": "kit_2", "pack": pack})
            )
            .await
            .0,
        200
    );

    // Emoji from one's own pack travel with the message, so everybody sees them.
    assert_eq!(
        owner
            .put(
                "/api/v1/admin/packs",
                json!({"enabled": true, "review": false})
            )
            .await
            .0,
        200
    );
    let (_, emoji_pack) = olena
        .post(
            "/api/v1/me/packs",
            json!({"name": "Емоджі", "kind": "emoji"}),
        )
        .await;
    let emoji_pack = emoji_pack["id"].as_str().unwrap().to_owned();
    let added = upload(&olena, &emoji_pack, "kotyk", png(64)).await.unwrap();
    assert_eq!(added.status(), 200);
    let show = json!({"pack_id": emoji_pack, "name": "kotyk", "show": true});
    assert_eq!(owner.post("/api/v1/admin/packs/decide", show).await.0, 200);
    let mut olena_socket = olena.socket().await;
    say(&mut olena_socket, "привіт :kotyk: о 10:30", None).await;
    let line = expect(&mut olena_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "привіт :kotyk: о 10:30"
    })
    .await;
    assert_eq!(line["message"]["own_emotes"][0]["name"], "kotyk", "{line}");
    let mut taras_socket = taras.socket().await;
    say(&mut taras_socket, "а в мене :kotyk: немає", None).await;
    let plain = expect(&mut taras_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "а в мене :kotyk: немає"
    })
    .await;
    assert!(plain["message"].get("own_emotes").is_none(), "{plain}");
    let history = taras.get("/api/v1/chat/history").await.1;
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["own_emotes"][0]["name"] == "kotyk"),
        "history keeps the emoji"
    );

    // Unsharing takes it out of other menus; removing the pack keeps sent stickers in chat.
    let unshare = json!({"name": "Мої котики", "shared": false});
    assert_eq!(
        olena
            .put(&format!("/api/v1/me/packs/{pack}"), unshare)
            .await
            .0,
        200
    );
    assert_eq!(taras.get("/api/v1/me/packs").await.1["added"], json!([]));
    assert_eq!(
        olena
            .json(
                reqwest::Method::DELETE,
                &format!("/api/v1/me/packs/{pack}"),
                None
            )
            .await
            .0,
        200
    );
    let history = olena.get("/api/v1/chat/history").await.1;
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["sticker"]["name"] == "kit")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn polls_count_free_and_bought_votes_and_predictions_split_the_losers_points_evenly() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    let mut ids = Vec::new();
    for who in [&olena, &taras] {
        ids.push(
            who.get("/api/v1/me").await.1["viewer"]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    syrnykcast::rewards::grant(&h.app, vec![(ids[0].clone(), 100), (ids[1].clone(), 100)])
        .await
        .unwrap();
    let points = |who: usize| {
        let person = ids[who].clone();
        let app = h.app.clone();
        async move { syrnykcast::rewards::balance(&app, &person).await.unwrap() }
    };
    let mut staff = owner.socket().await;

    // A poll: only the team starts it, the draft is checked, one at a time.
    let poll = json!({"question": "Чи пройде стример гру?", "options": ["Так", "Ні"],
        "duration_seconds": 60, "extra_vote_cost": 10});
    assert_eq!(olena.post("/api/v1/votes/poll", poll.clone()).await.0, 403);
    let wrong = json!({"question": "Що?", "options": ["Одне"], "duration_seconds": 60});
    assert_eq!(owner.post("/api/v1/votes/poll", wrong).await.0, 400);
    assert_eq!(owner.post("/api/v1/votes/poll", poll.clone()).await.0, 200);
    expect(&mut staff, |frame| {
        frame["t"] == "message"
            && frame["message"]["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("Голосування: Чи пройде стример гру?"))
    })
    .await;
    let (status, busy) = owner.post("/api/v1/votes/poll", poll).await;
    assert_eq!(status, 400);
    assert!(busy.to_string().contains("ще триває"), "{busy}");

    // One free vote each, extra votes for points.
    async fn vote(who: &Browser, option: u64, count: u64) -> (u16, Value) {
        who.post(
            "/api/v1/votes/poll/vote",
            json!({"option": option, "count": count}),
        )
        .await
    }
    assert_eq!(vote(&olena, 0, 1).await.0, 200);
    assert_eq!(points(0).await, 100, "the first vote is free");
    assert_eq!(vote(&olena, 0, 4).await.0, 200);
    assert_eq!(points(0).await, 60, "four bought votes at 10");
    let (status, poor) = vote(&olena, 0, 10).await;
    assert_eq!(status, 400);
    assert!(poor.to_string().contains("Не вистачає"), "{poor}");
    assert_eq!(vote(&taras, 1, 1).await.0, 200);
    assert_eq!(vote(&taras, 5, 1).await.0, 400, "no such answer");
    let mine = olena.get("/api/v1/votes").await.1;
    assert_eq!(mine["poll"]["my_vote"], 0, "{mine}");
    assert_eq!(mine["poll"]["my_extra_votes"], 4);
    assert_eq!(mine["poll"]["answers"][0]["votes"], 5);
    assert_eq!(mine["poll"]["answers"][0]["percent"], 83);
    assert_eq!(mine["poll"]["answers"][1]["percent"], 17);
    let anonymous = Browser::new(&h.base).get("/api/v1/votes").await.1;
    assert_eq!(anonymous["poll"]["my_vote"], Value::Null);
    assert_eq!(owner.post("/api/v1/votes/poll/end", json!({})).await.0, 200);
    let result = expect(&mut staff, |frame| {
        frame["t"] == "message"
            && frame["message"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("завершено"))
    })
    .await;
    assert!(
        result["message"]["text"]
            .as_str()
            .unwrap()
            .contains("переміг варіант «Так» — 5 голосів, 83 %"),
        "{result}"
    );
    assert_eq!(vote(&taras, 0, 1).await.0, 400, "the poll is over");

    // A poll whose time ran out while nobody looked is closed on the next read.
    let quick = json!({"question": "Ще раз?", "options": ["Так", "Ні"], "duration_seconds": 15});
    assert_eq!(owner.post("/api/v1/votes/poll", quick).await.0, 200);
    h.app
        .db
        .run(|db| {
            db.execute(
                "UPDATE polls SET ends_at = ends_at - 60000 WHERE ended_at IS NULL",
                [],
            )
        })
        .await
        .unwrap();
    assert_eq!(olena.get("/api/v1/votes").await.1["poll"]["ended"], true);
    expect(&mut staff, |frame| {
        frame["t"] == "message"
            && frame["message"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("«Ще раз?» завершено: ніхто не проголосував"))
    })
    .await;

    // A prediction: bets on one outcome only, the losers' points split evenly among the winners.
    let prediction = json!({"title": "Чи пройде стример гру за етер?", "outcomes": ["Так", "Ні"], "window_seconds": 60});
    assert_eq!(
        olena
            .post("/api/v1/votes/prediction", prediction.clone())
            .await
            .0,
        403
    );
    assert_eq!(
        owner.post("/api/v1/votes/prediction", prediction).await.0,
        200
    );
    async fn bet(who: &Browser, outcome: u64, amount: i64) -> (u16, Value) {
        who.post(
            "/api/v1/votes/prediction/bet",
            json!({"outcome": outcome, "amount": amount}),
        )
        .await
    }
    assert_eq!(bet(&olena, 0, 50).await.0, 200);
    let (status, other) = bet(&olena, 1, 5).await;
    assert_eq!(status, 400);
    assert!(other.to_string().contains("інший варіант"), "{other}");
    assert_eq!(bet(&olena, 0, 10).await.0, 200, "adding to one's own bet");
    assert_eq!(bet(&olena, 0, 1).await.0, 400, "no points left");
    assert_eq!(bet(&taras, 1, 30).await.0, 200);
    assert_eq!(bet(&taras, 1, 0).await.0, 400, "a bet of nothing");
    let view = taras.get("/api/v1/votes").await.1;
    assert_eq!(view["prediction"]["outcomes"][0]["points"], 60, "{view}");
    assert_eq!(view["prediction"]["my_bet"], json!([1, 30]));
    assert_eq!(
        owner
            .post("/api/v1/votes/prediction/lock", json!({}))
            .await
            .0,
        200
    );
    let (status, late) = bet(&taras, 1, 1).await;
    assert_eq!(status, 400);
    assert!(late.to_string().contains("Час вийшов"), "{late}");
    assert_eq!(
        owner
            .post("/api/v1/votes/prediction/resolve", json!({"winner": 7}))
            .await
            .0,
        400
    );
    assert_eq!(
        owner
            .post("/api/v1/votes/prediction/resolve", json!({"winner": 0}))
            .await
            .0,
        200
    );
    assert_eq!(points(0).await, 90, "60 back and the 30 taras lost");
    assert_eq!(points(1).await, 70);
    let resolved = expect(&mut staff, |frame| {
        frame["t"] == "message"
            && frame["message"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("переміг варіант «Так»"))
    })
    .await;
    assert!(
        resolved["message"]["text"]
            .as_str()
            .unwrap()
            .contains("Переможців: 1. Ставки повернуто, і до кожної виграшної ставки додано 30"),
        "{resolved}"
    );

    // Canceling gives everybody their points back.
    let again = json!({"title": "Ще одна?", "outcomes": ["Так", "Ні"], "window_seconds": 60});
    assert_eq!(owner.post("/api/v1/votes/prediction", again).await.0, 200);
    assert_eq!(bet(&taras, 0, 20).await.0, 200);
    assert_eq!(points(1).await, 50);
    assert_eq!(
        owner
            .post("/api/v1/votes/prediction/cancel", json!({}))
            .await
            .0,
        200
    );
    assert_eq!(points(1).await, 70);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_points_menu_lists_the_bot_commands_a_viewer_may_press() {
    let h = harness().await;
    let owner = owner(&h).await;
    let mut list = owner.get("/api/v1/admin/commands").await.1["commands"]
        .as_array()
        .unwrap()
        .clone();
    list.push(json!({"name": "so", "response": "Загляньте до {args}!", "audience": "moderators"}));
    list.push(json!({"name": "тихо", "response": "Тсс", "enabled": false}));
    list.push(json!({"name": "твіч", "response": "Лише на Twitch", "platforms": ["twitch"]}));
    assert_eq!(
        owner
            .put("/api/v1/admin/commands", Value::Array(list))
            .await
            .0,
        200
    );
    let viewer = Browser::new(&h.base).get("/api/v1/rewards").await.1;
    let names: Vec<&str> = viewer["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|command| command["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["гра", "етер", "сайт", "команди", "цитата"],
        "{viewer}"
    );
    assert_eq!(viewer["commands"][0]["preview"], "Зараз граємо: …");
    let team = owner.get("/api/v1/rewards").await.1;
    let shout = team["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"] == "so")
        .unwrap()
        .clone();
    assert_eq!(shout["takes_text"], true);
    assert_eq!(shout["moderators"], true);
    // Saving a quote takes the text after the command, like `{args}`.
    let add = team["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["name"] == "додати_цитату")
        .unwrap()
        .clone();
    assert_eq!(add["takes_text"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_follow_brings_points_once_and_multipliers_read_like_on_twitch() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let person = olena.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let points = || {
        let app = h.app.clone();
        let person = person.clone();
        async move { syrnykcast::rewards::balance(&app, &person).await.unwrap() }
    };

    // 300 points for the first follow, as on Twitch; unfollowing and following again gives nothing.
    assert_eq!(points().await, 0);
    assert_eq!(
        olena
            .post("/api/v1/follow", json!({"follow": true}))
            .await
            .0,
        200
    );
    assert_eq!(points().await, 300);
    assert_eq!(
        olena
            .post("/api/v1/follow", json!({"follow": false}))
            .await
            .0,
        200
    );
    assert_eq!(
        olena
            .post("/api/v1/follow", json!({"follow": true}))
            .await
            .0,
        200
    );
    assert_eq!(points().await, 300);

    // The menu shows the multiplier as «×1,2», not as a percent.
    let mut settings = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    settings["enabled"] = json!(true);
    assert_eq!(
        owner.put("/api/v1/admin/subscriptions", settings).await.0,
        200
    );
    let anonymous = Browser::new(&h.base).get("/api/v1/rewards").await.1;
    assert_eq!(anonymous["boost"]["best"], "×2", "{anonymous}");
    assert_eq!(anonymous["boost"]["mine"], Value::Null);
    let grant = json!({"person_id": person, "tier": 1, "months": 1});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );
    let mine = olena.get("/api/v1/rewards").await.1;
    assert_eq!(mine["boost"]["mine"], "×1,2", "{mine}");
    assert_eq!(mine["boost"]["mine_per_hour_text"], "144 бали");

    // The bonus is the streamer's to change; impossible values are refused.
    let mut points_settings = owner.get("/api/v1/admin/points").await.1;
    assert_eq!(points_settings["follow_bonus"], 300, "{points_settings}");
    points_settings["follow_bonus"] = json!(10_000_000);
    assert_eq!(
        owner.put("/api/v1/admin/points", points_settings).await.0,
        400
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn links_in_chat_get_a_preview_read_by_the_server_and_media_keeps_them_for_free() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mock = h.mock_base.clone();
    let page = format!("{mock}/site/page");
    let mut socket = viewer.socket().await;

    // A message with a link: the page is read in the background and the preview follows.
    let text = format!("дивіться {page}!");
    say(&mut socket, &text, None).await;
    let line = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == text.as_str()
    })
    .await;
    assert_eq!(line["message"]["link"], page.as_str(), "{line}");
    let preview = expect(&mut socket, |frame| {
        frame["t"] == "link_preview" && frame["url"] == page.as_str()
    })
    .await;
    assert_eq!(
        preview["preview"]["title"], "Сирники & сметана",
        "{preview}"
    );
    assert_eq!(preview["preview"]["description"], "Найкращий рецепт");
    assert_eq!(preview["preview"]["site"], "Кухня");
    assert_eq!(preview["preview"]["kind"], "page");
    let history = viewer.get("/api/v1/chat/history").await.1;
    let stored = history
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["text"] == text.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        stored["preview"]["title"], "Сирники & сметана",
        "history keeps the preview"
    );

    // A word that only looks like a domain never makes the server fetch anything.
    say(&mut socket, "сайт example.org без схеми", None).await;
    let plain = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "сайт example.org без схеми"
    })
    .await;
    assert!(plain["message"].get("link").is_none(), "{plain}");

    // «Медіа»: free for every signed-in viewer, only full links, forgotten on request.
    assert_eq!(
        Browser::new(&h.base)
            .post("/api/v1/me/media", json!({"url": page}))
            .await
            .0,
        401
    );
    assert_eq!(
        viewer
            .post("/api/v1/me/media", json!({"url": "example.org"}))
            .await
            .0,
        400
    );
    assert_eq!(
        viewer
            .post("/api/v1/me/media", json!({"url": page}))
            .await
            .0,
        200
    );
    let media = viewer.get("/api/v1/me/media").await.1;
    assert_eq!(media["media"][0]["url"], page.as_str(), "{media}");
    assert_eq!(media["media"][0]["preview"]["title"], "Сирники & сметана");
    assert_eq!(
        viewer
            .json(
                reqwest::Method::DELETE,
                "/api/v1/me/media",
                Some(json!({"url": page}))
            )
            .await
            .0,
        200
    );
    assert_eq!(viewer.get("/api/v1/me/media").await.1["media"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_site_moves_to_another_computer_byte_for_byte_through_the_panel() {
    // The old computer: an owner, a viewer and a message worth keeping.
    let old = harness().await;
    let old_owner = owner(&old).await;
    configure_provider(&old_owner, "github").await;
    let viewer = Browser::new(&old.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mut socket = viewer.socket().await;
    say(&mut socket, "переїжджаємо з усім добром", None).await;
    expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "переїжджаємо з усім добром"
    })
    .await;

    // Only the owner downloads the archive: it holds the key to every stored secret.
    assert_eq!(
        viewer
            .raw(reqwest::Method::GET, "/api/v1/admin/move/export", None)
            .await
            .status(),
        403
    );
    let download = old_owner
        .raw(reqwest::Method::GET, "/api/v1/admin/move/export", None)
        .await;
    assert_eq!(download.status(), 200);
    assert!(
        download.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("syrnykcast-move-")
    );
    let archive = download.bytes().await.unwrap().to_vec();
    let saved = old.data_dir.join("downloaded.tar");
    std::fs::write(&saved, &archive).unwrap();
    let manifest = syrnykcast::moving::verify(&saved).unwrap();
    assert!(manifest.files.iter().any(|file| file.path == "secret.key"));
    assert!(
        !std::fs::read_dir(&old.data_dir).unwrap().any(|entry| entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("export-")),
        "no copy of the archive lingers on the server"
    );

    // The new computer: a damaged archive is refused, a whole one waits for the next start.
    let new = harness().await;
    let new_owner = owner(&new).await;
    let upload = |bytes: Vec<u8>| {
        new_owner
            .client
            .post(format!("{}/api/v1/admin/move/import", new.base))
            .header("Origin", &new.base)
            .header("Cookie", new_owner.cookie_header())
            .body(bytes)
            .send()
    };
    let mut damaged = archive.clone();
    let middle = damaged.len() / 2;
    damaged[middle] ^= 0xff;
    let refused = upload(damaged).await.unwrap();
    assert_eq!(refused.status(), 400);
    assert_eq!(
        new_owner.get("/api/v1/admin/move").await.1["pending"],
        Value::Null
    );
    let accepted = upload(archive.clone()).await.unwrap();
    assert_eq!(accepted.status(), 200);
    let status = new_owner.get("/api/v1/admin/move").await.1;
    assert_eq!(status["pending"]["files"], manifest.files.len(), "{status}");
    // «Вручну» (В-757) names what an archive carries and where a waiting archive lies.
    let carried = status["carried"].as_array().unwrap();
    for name in ["syrnykcast.db", "secret.key"] {
        assert!(carried.iter().any(|item| item == name), "{status}");
    }
    assert_eq!(status["pending_file"], syrnykcast::moving::PENDING);
    let pending = new.data_dir.join(syrnykcast::moving::PENDING);
    assert_eq!(
        std::fs::read(&pending).unwrap(),
        archive,
        "stored byte for byte"
    );

    // What the next start does: the data takes its place, the old data steps aside.
    let target = new.data_dir.join("next-start");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::copy(&pending, target.join(syrnykcast::moving::PENDING)).unwrap();
    std::fs::write(target.join("secret.key"), [9_u8; 32]).unwrap();
    let imported = syrnykcast::moving::apply_pending(&target).unwrap().unwrap();
    assert!(imported.kept.is_some());
    assert!(!target.join(syrnykcast::moving::PENDING).exists());
    assert_eq!(
        std::fs::read(target.join("secret.key")).unwrap(),
        std::fs::read(old.data_dir.join("secret.key")).unwrap()
    );
    let moved: i64 = rusqlite::Connection::open(target.join("syrnykcast.db"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM messages WHERE text = 'переїжджаємо з усім добром'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(moved, 1);

    // A waiting archive can be dropped.
    assert_eq!(
        new_owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/move", None)
            .await
            .0,
        200
    );
    assert!(!pending.exists());
}

/// Opens a stream record as the relay would when a broadcast starts.
async fn open_stream(h: &Harness, id: &'static str, at: i64) {
    h.app
        .db
        .run(move |db| {
            db.execute(
                "INSERT INTO streams (id, title, game, started_at) VALUES (?1, '', '', ?2)",
                rusqlite::params![id, at],
            )
        })
        .await
        .unwrap();
}

/// Closes a stream record as the relay would when a broadcast ends.
async fn close_stream(h: &Harness, id: &'static str, at: i64) {
    h.app
        .db
        .run(move |db| {
            db.execute(
                "UPDATE streams SET ended_at = ?2 WHERE id = ?1",
                rusqlite::params![id, at],
            )
        })
        .await
        .unwrap();
}

/// A person's points.
async fn balance_of(browser: &Browser) -> Value {
    browser.get("/api/v1/points").await.1["balance"].clone()
}

/// What the request player in OBS is told to play now.
async fn player_next(player: &Browser, key: &str) -> Value {
    player
        .post("/api/v1/requests/player/next", json!({"key": key}))
        .await
        .1["item"]
        .clone()
}

/// Counts `minutes` minutes of watching from `from`, and returns who got points and how many.
async fn watch(h: &Harness, people: &[&Value], from: i64, minutes: i64) -> Vec<(String, i64, i64)> {
    let people: Vec<String> = people
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect();
    let mut credited = Vec::new();
    for minute in 1..=minutes {
        let notices =
            syrnykcast::streaks::record_minute(&h.app, people.clone(), from + minute * 60_000)
                .await
                .unwrap();
        credited.extend(notices.into_iter().map(|notice| {
            (
                notice.person_id,
                notice.streak,
                notice.points + notice.milestone,
            )
        }));
    }
    credited
}

#[tokio::test(flavor = "multi_thread")]
async fn watch_streaks_reward_broadcasts_in_a_row_like_twitch() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let taras_id = taras.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let mut olena_socket = olena.socket().await;
    let mut taras_socket = taras.socket().await;

    // The defaults are Twitch's; only staff change them, and nonsense is refused.
    let (status, defaults) = owner.get("/api/v1/admin/streaks").await;
    assert_eq!(status, 200);
    assert_eq!(
        (
            &defaults["first_reward"],
            &defaults["step"],
            &defaults["max_reward"]
        ),
        (&json!(300), &json!(50), &json!(450))
    );
    assert_eq!(
        (
            &defaults["watch_minutes"],
            &defaults["min_stream_minutes"],
            &defaults["gap_minutes"]
        ),
        (&json!(5), &json!(10), &json!(30))
    );
    assert_eq!(
        olena.put("/api/v1/admin/streaks", defaults.clone()).await.0,
        403
    );
    let mut broken = defaults.clone();
    broken["max_reward"] = json!(100);
    let (status, refusal) = owner.put("/api/v1/admin/streaks", broken).await;
    assert_eq!(status, 400);
    assert!(
        refusal.to_string().contains("Найбільша нагорода"),
        "{refusal}"
    );
    // A milestone every third broadcast, to reach one in this test.
    let mut settings = defaults.clone();
    settings["milestone_every"] = json!(3);
    assert_eq!(owner.put("/api/v1/admin/streaks", settings).await.0, 200);

    let minute = 60_000;
    let base = 1_800_000_000_000_i64;

    // Broadcast 1: Olena watches long enough, Taras only three minutes. Nobody is counted before
    // the broadcast lasts ten minutes, and the first broadcast of a streak brings no points.
    open_stream(&h, "s1", base).await;
    assert!(watch(&h, &[&olena_id, &taras_id], base, 3).await.is_empty());
    assert!(
        watch(&h, &[&olena_id], base + 3 * minute, 9)
            .await
            .is_empty()
    );
    let menu = olena.get("/api/v1/rewards").await.1;
    assert_eq!(menu["streak"]["standing"], "credited", "{menu}");
    assert_eq!(menu["streak"]["outlook"]["count"], 1);
    assert_eq!(menu["streak"]["outlook"]["next_reward"]["base"], 300);
    close_stream(&h, "s1", base + 20 * minute).await;

    // OBS restarts ten minutes later: the same broadcast. Olena is not counted twice; Taras's
    // three minutes from before the restart are kept, so five more make him count.
    open_stream(&h, "s1b", base + 30 * minute).await;
    assert!(
        watch(&h, &[&olena_id, &taras_id], base + 30 * minute, 5)
            .await
            .is_empty()
    );
    let menu = taras.get("/api/v1/rewards").await.1;
    assert_eq!(menu["streak"]["standing"], "credited", "{menu}");
    assert_eq!(menu["streak"]["outlook"]["count"], 1);
    close_stream(&h, "s1b", base + 50 * minute).await;

    // Broadcast 2 after a long break: Olena continues the streak and gets 300; Taras misses it.
    let second = base + 3 * 60 * minute;
    open_stream(&h, "s2", second).await;
    let credited = watch(&h, &[&olena_id], second, 12).await;
    assert_eq!(
        credited,
        vec![(olena_id.as_str().unwrap().to_owned(), 2, 300)]
    );
    assert_eq!(balance_of(&olena).await, 300);
    let notice = expect(&mut olena_socket, |frame| frame["t"] == "watch_streak").await;
    assert_eq!(notice["notice"]["streak"], 2);
    assert_eq!(notice["notice"]["total_text"], "300 балів");
    // Only Olena's own pages hear about her streak.
    say(&mut taras_socket, "перевірка тиші", None).await;
    let next = expect(&mut taras_socket, |frame| {
        frame["t"] == "watch_streak" || frame["t"] == "message"
    })
    .await;
    assert_eq!(next["t"], "message", "{next}");
    close_stream(&h, "s2", second + 20 * minute).await;

    // A five-minute broadcast neither continues nor breaks streaks.
    let short = second + 2 * 60 * minute;
    open_stream(&h, "short", short).await;
    assert!(watch(&h, &[&taras_id], short, 4).await.is_empty());
    close_stream(&h, "short", short + 5 * minute).await;

    // Broadcast 3: Olena's third in a row is the milestone, 350 + 500. Taras missed broadcast 2,
    // so his streak starts over and brings nothing yet.
    let third = short + 3 * 60 * minute;
    open_stream(&h, "s3", third).await;
    let credited = watch(&h, &[&olena_id, &taras_id], third, 10).await;
    assert_eq!(
        credited,
        vec![(olena_id.as_str().unwrap().to_owned(), 3, 850)]
    );
    assert_eq!(balance_of(&olena).await, 1150);
    assert_eq!(balance_of(&taras).await, 0);
    let notice = expect(&mut olena_socket, |frame| frame["t"] == "watch_streak").await;
    assert_eq!(notice["notice"]["milestone"], 500);
    close_stream(&h, "s3", third + 30 * minute).await;

    // Between broadcasts the menu shows the streak, the next reward and the next milestone.
    let menu = olena.get("/api/v1/rewards").await.1;
    let streak = &menu["streak"];
    assert_eq!(streak["standing"], "alive", "{menu}");
    assert_eq!(streak["live"], false);
    assert_eq!(streak["outlook"]["count"], 3);
    assert_eq!(streak["next_text"], "400 балів");
    assert_eq!(streak["outlook"]["next_milestone"], 6);
    assert_eq!(streak["best"], 3);
    let anonymous = Browser::new(&h.base).get("/api/v1/rewards").await.1;
    assert_eq!(anonymous["streak"]["enabled"], true);
    assert_eq!(anonymous["streak"]["outlook"]["count"], 0);

    // With points switched off nothing is counted.
    let mut points_settings = owner.get("/api/v1/admin/points").await.1;
    points_settings["enabled"] = json!(false);
    assert_eq!(
        owner.put("/api/v1/admin/points", points_settings).await.0,
        200
    );
    let fourth = third + 3 * 60 * minute;
    open_stream(&h, "s4", fourth).await;
    assert!(watch(&h, &[&olena_id], fourth, 12).await.is_empty());
    assert_eq!(
        olena.get("/api/v1/rewards").await.1["streak"]["enabled"],
        false
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn instant_playback_for_points_goes_before_the_queue_and_refunds_what_did_not_play() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let link = "https://youtu.be/dQw4w9WgXcQ";
    let instant = |start: i64, end: i64| json!({"url": link, "start_s": start, "end_s": end});

    // Off until the streamer sets a price.
    assert_eq!(
        viewer.get("/api/v1/rewards").await.1["instant"],
        Value::Null
    );
    let (status, refusal) = viewer
        .post("/api/v1/me/requests/instant", instant(0, 30))
        .await;
    assert_eq!(status, 400);
    assert!(refusal.to_string().contains("вимкнене"), "{refusal}");
    let mut settings = owner.get("/api/v1/admin/requests").await.1["settings"].clone();
    assert_eq!(settings["instant_price"], 0);
    settings["enabled"] = json!(true);
    settings["only_live"] = json!(false);
    settings["instant_price"] = json!(100);
    settings["instant_max_s"] = json!(60);
    let (status, saved) = owner.put("/api/v1/admin/requests", settings.clone()).await;
    assert_eq!(status, 200, "{saved}");
    let mut wrong = settings.clone();
    wrong["instant_max_s"] = json!(601);
    assert_eq!(owner.put("/api/v1/admin/requests", wrong).await.0, 400);
    let offer = viewer.get("/api/v1/rewards").await.1["instant"].clone();
    assert_eq!(offer["price_text"], "100 балів", "{offer}");
    assert_eq!(offer["max_s"], 60);
    let (status, _) = owner
        .post(
            "/api/v1/admin/points/grant",
            json!({"person_id": person, "amount": 200}),
        )
        .await;
    assert_eq!(status, 200);

    // The player in OBS has not been heard from: nothing would play, so nothing is taken.
    let (status, refusal) = viewer
        .post("/api/v1/me/requests/instant", instant(0, 30))
        .await;
    assert_eq!(status, 400);
    assert!(refusal.to_string().contains("Програвач в OBS"), "{refusal}");
    assert_eq!(balance_of(&viewer).await, 200);

    // A regular request is playing in OBS.
    let key = owner.get("/api/v1/admin/requests").await.1["player_url"]
        .as_str()
        .unwrap()
        .split("key=")
        .nth(1)
        .unwrap()
        .to_owned();
    let player = Browser::new(&h.base);
    assert_eq!(player_next(&player, &key).await, Value::Null);
    owner
        .post(
            "/api/v1/admin/wallet/adjust",
            json!({"person_id": person, "amount": 50, "note": "перевірка"}),
        )
        .await;
    assert_eq!(
        viewer
            .post("/api/v1/me/requests/time", json!({"blocks": 1}))
            .await
            .0,
        200
    );
    let (status, _) = viewer
        .post(
            "/api/v1/me/requests",
            json!({"url": link, "start_s": 0, "end_s": 120}),
        )
        .await;
    assert_eq!(status, 200);
    let regular = player_next(&player, &key).await;
    assert_eq!(regular["state"], "playing");
    assert_eq!(regular["instant"], false);
    let regular_id = regular["id"].as_str().unwrap().to_owned();
    // It has played for forty seconds.
    h.app
        .db
        .run(|db| {
            db.execute(
                "UPDATE media_requests SET started_at = started_at - 40000 WHERE state = 'playing'",
                [],
            )
        })
        .await
        .unwrap();

    // Too long, then a 30-second fragment for 50 points; a second one waits for the first.
    let (status, refusal) = viewer
        .post("/api/v1/me/requests/instant", instant(0, 90))
        .await;
    assert_eq!(status, 400);
    assert!(refusal.to_string().contains("1:00"), "{refusal}");
    let (status, ordered) = viewer
        .post("/api/v1/me/requests/instant", instant(10, 40))
        .await;
    assert_eq!(status, 200, "{ordered}");
    assert_eq!(ordered["points"]["balance"], 150);
    assert_eq!(ordered["item"]["instant"], true);
    let (status, refusal) = viewer
        .post("/api/v1/me/requests/instant", instant(0, 10))
        .await;
    assert_eq!(status, 400);
    assert!(refusal.to_string().contains("інше миттєве"), "{refusal}");

    // The player gets the instant playback at once; the regular request waits, cut by what played.
    let playing = player_next(&player, &key).await;
    assert_eq!(playing["instant"], true, "{playing}");
    let instant_id = playing["id"].as_str().unwrap().to_owned();
    let queue = viewer.get("/api/v1/requests").await.1["queue"].clone();
    assert_eq!(queue[0]["id"], instant_id.as_str(), "{queue}");
    assert_eq!(queue[1]["id"], regular_id.as_str());
    assert_eq!(queue[1]["start_s"], 40, "{queue}");
    // A late word from the player about the paused request does not end it.
    player
        .post(
            "/api/v1/requests/player/report",
            json!({"key": key, "id": regular_id, "ending": "ended", "played_s": 120}),
        )
        .await;
    assert_eq!(
        viewer.get("/api/v1/requests").await.1["queue"][1]["state"],
        "queued"
    );

    // Half of the instant playback played: half of its points come back, and the regular request
    // goes on from 0:40.
    let (status, after) = player
        .post(
            "/api/v1/requests/player/report",
            json!({"key": key, "id": instant_id, "ending": "ended", "played_s": 15}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(balance_of(&viewer).await, 175);
    assert_eq!(after["item"]["id"], regular_id.as_str(), "{after}");
    assert_eq!(after["item"]["start_s"], 40);
    // It plays to the end: forty seconds before and eighty after use the whole two minutes.
    player
        .post(
            "/api/v1/requests/player/report",
            json!({"key": key, "id": regular_id, "ending": "ended", "played_s": 80}),
        )
        .await;
    assert_eq!(
        viewer.get("/api/v1/me/requests").await.1["time"]["bought_s"],
        480
    );

    // Instant playback that never started (the server stopped) is refunded on the next start.
    assert_eq!(player_next(&player, &key).await, Value::Null);
    let (status, _) = viewer
        .post("/api/v1/me/requests/instant", instant(0, 6))
        .await;
    assert_eq!(status, 200);
    assert_eq!(balance_of(&viewer).await, 165);
    syrnykcast::media_requests::resume(&h.app).await.unwrap();
    assert_eq!(balance_of(&viewer).await, 175);
    assert_eq!(viewer.get("/api/v1/requests").await.1["queue"], json!([]));
}

/// Forwarding to Twitch and YouTube (requirement В-483): off until turned on, only the platforms'
/// own servers, keys that go in but come back as their last four characters, and the Twitch key
/// read through the channel's linked account.
#[tokio::test(flavor = "multi_thread")]
async fn forwarding_keeps_keys_secret_and_reads_the_twitch_key_from_the_channel() {
    let h = harness().await;
    let owner = owner(&h).await;
    let (status, view) = owner.get("/api/v1/admin/restream").await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["destinations"][0]["destination"], "twitch");
    assert_eq!(view["destinations"][0]["route"]["enabled"], false);
    assert_eq!(view["destinations"][0]["key_hint"], Value::Null);
    assert_eq!(view["destinations"][1]["destination"], "youtube");
    // «Вручну» names the FFmpeg the server runs (В-757).
    assert_eq!(view["ffmpeg"], "ffmpeg", "{view}");
    // The card says beforehand why the key cannot be taken from the platform yet.
    assert!(
        view["destinations"][0]["fetch_note"]
            .as_str()
            .is_some_and(|note| note.contains("Спершу підключіть")),
        "{view}"
    );

    // A server somebody typed is refused: the server only connects to the platforms' own.
    let youtube = view["destinations"][1]["route"].clone();
    let typed = json!({"enabled": true, "server": "rtmp://192.168.1.10/app", "height": 0, "audio_kbps": 160});
    let (status, _) = owner
        .put(
            "/api/v1/admin/restream",
            json!({"twitch": typed, "youtube": youtube}),
        )
        .await;
    assert_eq!(status, 400);

    // A pasted key is stored; only its end ever comes back.
    let (status, _) = owner
        .put(
            "/api/v1/admin/restream/key",
            json!({"destination": "youtube", "key": "not a key!"}),
        )
        .await;
    assert_eq!(status, 400);
    let (status, view) = owner
        .put(
            "/api/v1/admin/restream/key",
            json!({"destination": "youtube", "key": "abcd-efgh-ijkl-mnop-WXYZ"}),
        )
        .await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["destinations"][1]["key_hint"], "…WXYZ");
    assert!(!view.to_string().contains("abcd-efgh"), "{view}");

    // Without the channel's account there is nothing to read the Twitch key with.
    let (status, refusal) = owner
        .post(
            "/api/v1/admin/restream/fetch-key",
            json!({"destination": "twitch"}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(
        refusal.to_string().contains("Спершу підключіть"),
        "{refusal}"
    );
    configure_provider(&owner, "twitch").await;
    owner
        .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
        .await;
    owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await;
    let mut fetched = Value::Null;
    for _ in 0..50 {
        let (status, answer) = owner
            .post(
                "/api/v1/admin/restream/fetch-key",
                json!({"destination": "twitch"}),
            )
            .await;
        if status == 200 {
            fetched = answer;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(fetched["label"], "Twitch", "{fetched}");
    assert_eq!(
        fetched["view"]["destinations"][0]["fetch_note"],
        Value::Null,
        "{fetched}"
    );
    assert_eq!(fetched["view"]["destinations"][0]["key_hint"], "…WXYZ");
    assert!(!fetched.to_string().contains("FakeKey"), "{fetched}");
    let calls = h.mock.lock().unwrap().helix_calls.clone();
    let call = calls
        .iter()
        .find(|call| call.path.starts_with("/helix/streams/key"))
        .unwrap();
    assert!(call.path.contains("broadcaster_id="), "{}", call.path);
    assert_eq!(
        call.token, "Bearer token-streamer",
        "the channel's own account reads it"
    );

    // Twitch's connection test without going live marks the key and leaves its end alone.
    let (status, view) = owner
        .put("/api/v1/admin/restream/bandwidth-test", json!({"on": true}))
        .await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["destinations"][0]["bandwidth_test"], true);
    assert_eq!(view["destinations"][0]["key_hint"], "…WXYZ");
    let (_, view) = owner
        .put(
            "/api/v1/admin/restream/bandwidth-test",
            json!({"on": false}),
        )
        .await;
    assert_eq!(view["destinations"][0]["bandwidth_test"], false);

    // Turned on, a forwarder waits for the broadcast.
    let twitch = json!({"enabled": true, "server": "rtmps://euc10.contribute.live-video.net/app", "height": 720, "audio_kbps": 160});
    let (status, view) = owner
        .put(
            "/api/v1/admin/restream",
            json!({"twitch": twitch, "youtube": fetched["view"]["destinations"][1]["route"]}),
        )
        .await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["destinations"][0]["route"]["height"], 720);
    assert_eq!(view["destinations"][0]["state"]["state"], "waiting");

    // Nobody else reaches these routes.
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(viewer.get("/api/v1/admin/restream").await.0, 403);
    let (status, _) = viewer
        .put(
            "/api/v1/admin/restream/key",
            json!({"destination": "twitch", "key": "live_1_stolen_key_value"}),
        )
        .await;
    assert_eq!(status, 403);
}

/// The name colour a person chose on Twitch comes with their messages to the site and stays in
/// the history; Twitch's empty colour leaves the site's own one.
#[tokio::test(flavor = "multi_thread")]
async fn twitch_name_colours_reach_the_sites_chat() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    owner
        .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
        .await;
    owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await;
    let mut staff = owner.socket().await;
    let mut coloured: Value =
        serde_json::from_str(&twitch_chat("c1", "801", "Синій", "привіт")).unwrap();
    coloured["event"]["color"] = json!("#1e90ff");
    h.twitch_events.send(coloured.to_string()).unwrap();
    let frame = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "привіт"
    })
    .await;
    assert_eq!(frame["message"]["name_color"], "#1E90FF", "{frame}");
    let mut plain: Value = serde_json::from_str(&twitch_chat("c2", "802", "Без", "вітаю")).unwrap();
    plain["event"]["color"] = json!("");
    h.twitch_events.send(plain.to_string()).unwrap();
    let frame = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "вітаю"
    })
    .await;
    assert_eq!(frame["message"]["name_color"], Value::Null, "{frame}");
}

/// The Twitch channel's subscriber badge pictures are kept by the site and served from it, so
/// viewers' browsers load nothing from Twitch; only Twitch's badge address is fetched from, and
/// messages say which version their author shows.
#[tokio::test(flavor = "multi_thread")]
async fn twitch_subscriber_badges_are_kept_and_served_by_the_site() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    owner
        .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
        .await;
    owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await;
    let address = |version: &str| format!("{}/api/v1/badges/twitch/subscriber/{version}", h.base);
    let mut picture = None;
    for _ in 0..100 {
        let response = reqwest::get(address("3")).await.unwrap();
        if response.status() == 200 {
            picture = Some(response);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let picture = picture.expect("the badge picture was never kept");
    assert_eq!(picture.headers()["content-type"], "image/png");
    assert!(
        picture.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("max-age")
    );
    assert_eq!(
        picture.bytes().await.unwrap().as_ref(),
        b"\x89PNG\r\n\x1a\nbadge"
    );
    // A picture outside Twitch's badge address is never fetched; odd versions are refused.
    assert_eq!(reqwest::get(address("9")).await.unwrap().status(), 404);
    assert_eq!(reqwest::get(address("abc")).await.unwrap().status(), 404);

    let mut staff = owner.socket().await;
    let mut chat: Value =
        serde_json::from_str(&twitch_chat("b1", "901", "Підписниця", "привіт")).unwrap();
    chat["event"]["badges"] = json!([{"set_id": "subscriber", "id": "3", "info": "4"}]);
    h.twitch_events.send(chat.to_string()).unwrap();
    let frame = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "привіт"
    })
    .await;
    assert_eq!(frame["message"]["sub_badge"], "3", "{frame}");
    assert_eq!(frame["message"]["badges"], json!(["subscriber"]));
    assert!(frame["message"]["twitch_roles"].is_null(), "{frame}");

    // Twitch's role badges (В-693): the streamer, moderators and VIPs keep their Twitch pictures,
    // served by the site; other sets and versions are not kept.
    let role =
        |set: &str, version: &str| format!("{}/api/v1/badges/twitch/{set}/{version}", h.base);
    for set in ["broadcaster", "moderator", "vip"] {
        let response = reqwest::get(role(set, "1")).await.unwrap();
        assert_eq!(response.status(), 200, "{set}");
        assert_eq!(response.headers()["content-type"], "image/png");
    }
    assert_eq!(reqwest::get(role("vip", "2")).await.unwrap().status(), 404);
    assert_eq!(
        reqwest::get(role("staff", "1")).await.unwrap().status(),
        404
    );
    let mut chat: Value =
        serde_json::from_str(&twitch_chat("b2", "902", "Модераторка", "вітаю")).unwrap();
    chat["event"]["badges"] = json!([
        {"set_id": "moderator", "id": "1", "info": ""},
        {"set_id": "vip", "id": "1", "info": ""}
    ]);
    h.twitch_events.send(chat.to_string()).unwrap();
    let frame = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "вітаю"
    })
    .await;
    assert_eq!(
        frame["message"]["twitch_roles"],
        json!(["moderator", "vip"]),
        "{frame}"
    );
    // The history says the same.
    let history = owner.get("/api/v1/chat/history").await.1;
    let stored = history
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["text"] == "вітаю")
        .unwrap();
    assert_eq!(
        stored["twitch_roles"],
        json!(["moderator", "vip"]),
        "{stored}"
    );
}

/// Links from sites outside the registry of safe sites never become pictures:
/// «Медіа» refuses them with the reason, the chat shows them as plain text, and nothing is read
/// from such a site. The page learns the registry to warn before sending.
#[tokio::test(flavor = "multi_thread")]
async fn links_outside_the_safe_registry_never_become_pictures() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let unknown = h.mock_base.replace("127.0.0.1", "127.0.0.2") + "/site/page";
    let (status, refused) = viewer
        .post("/api/v1/me/media", json!({"url": unknown}))
        .await;
    assert_eq!(status, 400);
    assert!(
        refused.to_string().contains("не стане картинкою"),
        "{refused}"
    );
    assert!(refused.to_string().contains("GIPHY"), "{refused}");

    let mut socket = viewer.socket().await;
    let text = format!("глянь {unknown}");
    say(&mut socket, &text, None).await;
    expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == text.as_str()
    })
    .await;
    // A safe site's preview arrives within a second (the test above); give this one longer.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let history = viewer.get("/api/v1/chat/history").await.1;
    let stored = history
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["text"] == text.as_str())
        .unwrap();
    assert!(
        stored["preview"].is_null()
            || stored["preview"]["image"].is_null() && stored["preview"]["title"] == "",
        "{stored}"
    );

    let registry = Browser::new(&h.base)
        .get("/api/v1/media/safe-sites")
        .await
        .1;
    assert!(
        registry["names"].as_str().unwrap().contains("Tenor"),
        "{registry}"
    );
    assert!(
        registry["sites"]
            .as_array()
            .unwrap()
            .iter()
            .any(|site| site["pages"][0] == "giphy.com")
    );
}

/// A paid subscriber's gradient and texture on the name (В-525): saved only
/// with a subscription, shown in chat only while it lasts, and refused when odd.
#[tokio::test(flavor = "multi_thread")]
async fn subscribers_wear_a_gradient_name_and_others_do_not() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let style = json!({"zones": ["#ff0000", "#00ff00", "#0000ff"]});
    let (status, refused) = olena.put("/api/v1/me/name-style", style.clone()).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("передплатник"), "{refused}");

    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let grant = json!({"person_id": olena_id, "tier": 1, "months": 1});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );
    let odd = json!({"zones": ["#ff0000", "red; background: url(x)"]});
    assert_eq!(olena.put("/api/v1/me/name-style", odd).await.0, 400);
    let png = png_file(32, 32);
    let texture = olena
        .client
        .post(format!("{}/api/v1/me/name-texture", h.base))
        .header("Origin", &h.base)
        .header("Cookie", olena.cookie_header())
        .body(png)
        .send()
        .await
        .unwrap();
    assert_eq!(texture.status(), 200);
    let hash = texture.json::<Value>().await.unwrap()["hash"]
        .as_str()
        .unwrap()
        .to_owned();
    let with_texture = json!({"zones": ["#ff0000", "#00ff00", "#0000ff"], "texture": hash});
    let (status, saved) = olena.put("/api/v1/me/name-style", with_texture).await;
    assert_eq!(status, 200, "{saved}");
    // The profile hands the saved style back, so the editor opens on it.
    let (status, profile) = olena
        .get(&format!(
            "/api/v1/people/{}/profile",
            olena_id.as_str().unwrap()
        ))
        .await;
    assert_eq!(status, 200, "{profile}");
    assert_eq!(profile["name_style"]["zones"][0], "#ff0000", "{profile}");
    assert_eq!(profile["name_style"]["texture"], hash.as_str());

    let mut socket = olena.socket().await;
    say(&mut socket, "градієнт!", None).await;
    let frame = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "градієнт!"
    })
    .await;
    assert_eq!(
        frame["message"]["name_style"]["zones"][2], "#0000ff",
        "{frame}"
    );
    assert_eq!(frame["message"]["name_style"]["texture"], hash.as_str());

    // An empty style brings the plain colour back.
    assert_eq!(
        olena
            .put("/api/v1/me/name-style", json!({"zones": []}))
            .await
            .0,
        200
    );
    say(&mut socket, "звичайне ім'я", None).await;
    let frame = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "звичайне ім'я"
    })
    .await;
    assert!(frame["message"]["name_style"].is_null(), "{frame}");
}

/// A paid subscriber's name font (В-587): refused without a subscription and for a font the site
/// does not have, shown on every message while the subscription lasts, and removable.
#[tokio::test(flavor = "multi_thread")]
async fn subscribers_choose_a_name_font_that_everybody_sees() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let jura = json!({"font": "jura"});
    let (status, refused) = olena.put("/api/v1/me/name-font", jura.clone()).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("передплатник"), "{refused}");

    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let grant = json!({"person_id": olena_id, "tier": 1, "months": 1});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );
    let unknown = json!({"font": "comic-sans"});
    assert_eq!(olena.put("/api/v1/me/name-font", unknown).await.0, 400);
    assert_eq!(olena.put("/api/v1/me/name-font", jura).await.0, 200);
    let (_, profile) = olena
        .get(&format!(
            "/api/v1/people/{}/profile",
            olena_id.as_str().unwrap()
        ))
        .await;
    assert_eq!(profile["name_font"], "jura", "{profile}");

    // Somebody else in chat sees it too: the font is not the reader's choice.
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    let mut reader = taras.socket().await;
    let mut socket = olena.socket().await;
    say(&mut socket, "мій шрифт", None).await;
    let frame = expect(&mut reader, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "мій шрифт"
    })
    .await;
    assert_eq!(frame["message"]["name_font"], "jura", "{frame}");

    assert_eq!(
        olena
            .put("/api/v1/me/name-font", json!({"font": ""}))
            .await
            .0,
        200
    );
    say(&mut socket, "знову звичайний", None).await;
    let frame = expect(&mut reader, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "знову звичайний"
    })
    .await;
    assert!(frame["message"]["name_font"].is_null(), "{frame}");
}

/// Spelling of the channel's public texts (owner's decision of 25.12.2026): off until the owner
/// names a LanguageTool server, only the owner may ask, and the offsets fit a browser's text.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_checks_spelling_and_only_with_a_server_named() {
    let h = harness().await;
    let owner = owner(&h).await;
    let text = json!({"text": "Ось 👋 помилкa тут", "language": "uk"});
    let (status, off) = owner.post("/api/v1/admin/spelling", text.clone()).await;
    assert_eq!(status, 400, "{off}");
    assert!(off.to_string().contains("LanguageTool"), "{off}");
    let odd = json!({"url": "file:///etc/passwd"});
    assert_eq!(owner.put("/api/v1/admin/spelling", odd).await.0, 400);
    let url = json!({"url": format!("{}/languagetool/", h.mock_base)});
    let (status, saved) = owner.put("/api/v1/admin/spelling", url).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(
        saved["settings"]["url"],
        format!("{}/languagetool", h.mock_base)
    );

    let (status, answer) = owner.post("/api/v1/admin/spelling", text).await;
    assert_eq!(status, 200, "{answer}");
    let mistake = &answer["mistakes"][0];
    // «Ось 👋 » is seven UTF-16 units: the emoji counts as two, as in JavaScript.
    assert_eq!(mistake["offset"], 7, "{answer}");
    assert_eq!(mistake["length"], 7);
    assert_eq!(mistake["replacements"][0], "помилка");
    assert!(mistake["message"].as_str().unwrap().contains("uk-UA"));

    let viewer = Browser::new(&h.base);
    let (status, _) = viewer
        .post("/api/v1/admin/spelling", json!({"text": "помилкa"}))
        .await;
    assert!(status == 401 || status == 403, "{status}");
}

/// New patrons from Patreon (В-691, owner's decision of 25.12.2026): nothing is taken until the
/// owner connects it, the HMAC-MD5 signature is checked, and only a new pledge shows in chat.
#[tokio::test(flavor = "multi_thread")]
async fn patreon_pledges_show_in_chat_only_when_connected_and_signed() {
    use hmac::Mac;
    let h = harness().await;
    let owner = owner(&h).await;
    let webhook = format!("{}/api/v1/patreon/webhook", h.base);
    let secret = "patreon-webhook-secret";
    let service = reqwest::Client::new();
    let send = |kind: &str, body: String, key: &str| {
        let mut mac =
            <hmac::Hmac<md5::Md5> as hmac::KeyInit>::new_from_slice(key.as_bytes()).unwrap();
        mac.update(body.as_bytes());
        let signature = hex::encode(mac.finalize().into_bytes());
        service
            .post(&webhook)
            .header("Content-Type", "application/json")
            .header("X-Patreon-Event", kind)
            .header("X-Patreon-Signature", signature)
            .body(body)
            .send()
    };
    let pledge = |member: &str, cents: u64| {
        json!({
            "data": {
                "id": member, "type": "member",
                "attributes": {
                    "full_name": "Марта", "currently_entitled_amount_cents": cents,
                    "patron_status": "active_patron", "pledge_relationship_start": "2026-12-27T00:10:00.000+00:00"
                },
                "relationships": {"currently_entitled_tiers": {"data": [{"id": "1", "type": "tier"}]}}
            },
            "included": []
        })
        .to_string()
    };

    // Not connected: the address is not there.
    assert_eq!(
        send("members:pledge:create", pledge("m-1", 500), secret)
            .await
            .unwrap()
            .status(),
        404
    );
    let odd = json!({"token": secret, "currency": "долар"});
    assert_eq!(owner.put("/api/v1/admin/patreon", odd).await.0, 400);
    let key = json!({"token": secret, "currency": "eur"});
    assert_eq!(owner.put("/api/v1/admin/patreon", key).await.0, 200);
    let setup = owner.get("/api/v1/admin/patreon").await.1;
    assert_eq!(setup["enabled"], true, "{setup}");
    assert_eq!(setup["currency"], "EUR");
    assert!(!setup.to_string().contains(secret));

    // Another secret is refused.
    assert_eq!(
        send("members:pledge:create", pledge("m-1", 500), "another")
            .await
            .unwrap()
            .status(),
        401
    );
    let mut staff = owner.socket().await;
    assert_eq!(
        send("members:pledge:create", pledge("m-1", 500), secret)
            .await
            .unwrap()
            .status(),
        200
    );
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["author"], "Марта", "{shown}");
    assert_eq!(shown["message"]["notice"]["amount"], "5.00\u{a0}€");
    assert_eq!(shown["message"]["notice"]["detail"], "Patreon");

    // An update and a retry of the same pledge are taken without a second line; a new member is.
    for (kind, member, cents) in [
        ("members:pledge:update", "m-1", 300),
        ("members:pledge:create", "m-1", 300),
        ("members:pledge:create", "m-2", 700),
    ] {
        assert_eq!(
            send(kind, pledge(member, cents), secret)
                .await
                .unwrap()
                .status(),
            200
        );
    }
    let next = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    // Neither the update nor the retry made a line of 3.00: the next one is the new member's.
    assert_eq!(next["message"]["notice"]["amount"], "7.00\u{a0}€", "{next}");

    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/patreon", None)
            .await
            .0,
        200
    );
    assert_eq!(
        send("members:pledge:create", pledge("m-3", 500), secret)
            .await
            .unwrap()
            .status(),
        404
    );
}

/// A paid Patreon charge gives a month of the matched tier to the person who signed in with that
/// Patreon account (owner's word of 27.12.2026), once per charge; a charge that came before the
/// patron signed in waits for them.
#[tokio::test(flavor = "multi_thread")]
async fn patreon_charges_give_a_tier_to_the_patron_who_signed_in_with_patreon() {
    use hmac::Mac;
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "patreon").await;
    let mut settings = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    settings["enabled"] = json!(true);
    assert_eq!(
        owner.put("/api/v1/admin/subscriptions", settings).await.0,
        200
    );
    let secret = "patreon-webhook-secret";
    let key = json!({"token": secret, "currency": "usd"});
    assert_eq!(owner.put("/api/v1/admin/patreon", key).await.0, 200);
    let tiers =
        json!({"patreon_tiers": [{"name": " Сирник ", "tier": 1}, {"name": "556", "tier": 1}]});
    let (status, saved) = owner.put("/api/v1/admin/foreign-support", tiers).await;
    assert_eq!(status, 200, "{saved}");

    let webhook = format!("{}/api/v1/patreon/webhook", h.base);
    let service = reqwest::Client::new();
    let send = |kind: &str, body: Value| {
        let body = body.to_string();
        let mut mac =
            <hmac::Hmac<md5::Md5> as hmac::KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(body.as_bytes());
        let signature = hex::encode(mac.finalize().into_bytes());
        let request = service
            .post(&webhook)
            .header("Content-Type", "application/json")
            .header("X-Patreon-Event", kind)
            .header("X-Patreon-Signature", signature)
            .body(body);
        async move { request.send().await.unwrap().status() }
    };
    let charge = |user: &str, tier: &str, title: Option<&str>, date: &str, status: &str| {
        let included: Vec<Value> = title
            .map(|title| json!({"id": tier, "type": "tier", "attributes": {"title": title}}))
            .into_iter()
            .collect();
        json!({
            "data": {
                "id": format!("member-{user}"), "type": "member",
                "attributes": {
                    "full_name": "Патрон", "currently_entitled_amount_cents": 500,
                    "patron_status": "active_patron", "last_charge_status": status,
                    "last_charge_date": date, "pledge_relationship_start": "2026-12-01T00:00:00.000+00:00"
                },
                "relationships": {
                    "user": {"data": {"id": user, "type": "user"}},
                    "currently_entitled_tiers": {"data": [{"id": tier, "type": "tier"}]}
                }
            },
            "included": included
        })
    };
    let december = "2026-12-27T08:00:00.000+00:00";

    // Marta pays before she ever signs in: the month waits for her, and the panel learns the tier.
    assert_eq!(
        send(
            "members:update",
            charge("77", "555", Some("сирник"), december, "Paid")
        )
        .await,
        200
    );
    let setup = owner.get("/api/v1/admin/patreon").await.1;
    assert_eq!(
        setup["seen_tiers"],
        json!([{"id": "555", "title": "сирник"}]),
        "{setup}"
    );
    let marta = Browser::new(&h.base);
    assert_eq!(
        marta.oauth("/auth/start/patreon", "patreon", "marta").await,
        "/"
    );
    let mine = marta.get("/api/v1/me/subscription").await.1;
    assert_eq!(mine["status"]["tier"], 1, "{mine}");
    assert_eq!(mine["status"]["months"], 1, "{mine}");
    let me = marta.get("/api/v1/me").await.1;
    assert_eq!(me["viewer"]["display_name"], "Марта", "{me}");

    // The same charge again, or signing in again, gives nothing more; the next month's charge does.
    assert_eq!(
        send(
            "members:update",
            charge("77", "555", Some("сирник"), december, "Paid")
        )
        .await,
        200
    );
    marta.oauth("/auth/start/patreon", "patreon", "marta").await;
    let months =
        || async { marta.get("/api/v1/me/subscription").await.1["status"]["months"].clone() };
    assert_eq!(months().await, 1);
    let january = "2027-01-27T08:00:00.000+00:00";
    assert_eq!(
        send(
            "members:update",
            charge("77", "555", Some("Сирник"), january, "Declined")
        )
        .await,
        200
    );
    assert_eq!(months().await, 1, "a declined charge gives nothing");
    assert_eq!(
        send(
            "members:update",
            charge("77", "555", Some("Сирник"), january, "Paid")
        )
        .await,
        200
    );
    assert_eq!(months().await, 2);

    // Taras signed in first; Patreon names his tier only by its number, which the streamer matched.
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/patreon", "patreon", "taras").await;
    assert_eq!(
        send(
            "members:pledge:create",
            charge("88", "556", None, december, "Paid")
        )
        .await,
        200
    );
    let his = taras.get("/api/v1/me/subscription").await.1;
    assert_eq!(his["status"]["tier"], 1, "{his}");
    // A year paid at once gives the whole year, and waits for the patron longer than a month.
    let mut year = charge("99", "555", Some("сирник"), december, "Paid");
    year["data"]["attributes"]["pledge_cadence"] = json!(12);
    assert_eq!(send("members:pledge:create", year).await, 200);
    h.app
        .db
        .run(|db| db.execute("UPDATE patreon_waiting SET at = at - 90 * 86400000", []))
        .await
        .unwrap();
    let late = Browser::new(&h.base);
    late.oauth("/auth/start/patreon", "patreon", "ivan").await;
    let theirs = late.get("/api/v1/me/subscription").await.1;
    assert_eq!(theirs["status"]["months"], 12, "{theirs}");
    // A tier the streamer did not match gives nothing.
    assert_eq!(
        send(
            "members:update",
            charge("88", "999", Some("Інший"), january, "Paid")
        )
        .await,
        200
    );
    assert_eq!(
        taras.get("/api/v1/me/subscription").await.1["status"]["months"],
        1
    );
}

/// Piper voices with one button (owner's word of 27.12.2026): the owner sees the Ukrainian and
/// English voices of the collection, downloads one, and a voice whose file does not match the
/// collection's digest is not kept.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_downloads_a_piper_voice_checked_against_the_collections_list() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(viewer.get("/api/v1/admin/piper/voices").await.0, 403);
    assert_eq!(
        viewer
            .post(
                "/api/v1/admin/piper/voices",
                json!({"key": "uk_UA-lada-x_low"})
            )
            .await
            .0,
        403
    );

    let (status, listed) = owner.get("/api/v1/admin/piper/voices").await;
    assert_eq!(status, 200, "{listed}");
    let keys: Vec<&str> = listed["voices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|voice| voice["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        ["uk_UA-broken-x_low", "uk_UA-lada-x_low", "en_GB-alan-low"],
        "Ukrainian first, then English, no other language"
    );
    assert_eq!(listed["voices"][1]["installed"], false);

    let state = || async { owner.get("/api/v1/admin/piper").await.1["download"].clone() };
    let finished = || async {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            let now = state().await;
            if now["state"] != "running" {
                return now;
            }
            assert!(std::time::Instant::now() < deadline, "{now}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    assert_eq!(state().await["state"], "idle");
    let (status, started) = owner
        .post(
            "/api/v1/admin/piper/voices",
            json!({"key": "uk_UA-lada-x_low"}),
        )
        .await;
    assert_eq!(status, 200, "{started}");
    let done = finished().await;
    assert_eq!(done, json!({"state": "done", "key": "uk_UA-lada-x_low"}));
    let folder = h.data_dir.join("piper");
    assert_eq!(
        std::fs::read(folder.join("uk_UA-lada-x_low.onnx")).unwrap(),
        b"lada model".repeat(1000)
    );
    assert!(folder.join("uk_UA-lada-x_low.onnx.json").exists());
    assert!(folder.join("uk_UA-lada-x_low.MODEL_CARD.txt").exists());
    let listed = owner.get("/api/v1/admin/piper/voices").await.1;
    assert_eq!(listed["voices"][1]["installed"], true, "{listed}");

    // A model that does not match the list's digest leaves nothing behind.
    owner
        .post(
            "/api/v1/admin/piper/voices",
            json!({"key": "uk_UA-broken-x_low"}),
        )
        .await;
    let failed = finished().await;
    assert_eq!(failed["state"], "failed", "{failed}");
    let left: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.contains("broken"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    // A voice that is not in the list, or a path, is refused.
    for key in ["de_DE-unknown-low", "../../etc/passwd"] {
        let (status, refused) = owner
            .post("/api/v1/admin/piper/voices", json!({"key": key}))
            .await;
        assert_eq!(status, 400, "{refused}");
    }
}

/// The server's own voices (Piper, owner's decision of 25.12.2026): listed only when the program
/// and voices are there, one voice per speaker of a model, and only the words the server just sent
/// to the reading pages are spoken.
#[tokio::test(flavor = "multi_thread")]
async fn the_server_reads_with_piper_only_what_it_sent_to_the_reading_page() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness().await;
    let owner = owner(&h).await;
    let guest = Browser::new(&h.base);
    assert_eq!(guest.get("/api/v1/tts/voices").await.1["voices"], json!([]));
    let folder = h.data_dir.join("piper");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("uk_UA-ukrainian_tts-medium.onnx"), b"model").unwrap();
    std::fs::write(
        folder.join("uk_UA-ukrainian_tts-medium.onnx.json"),
        json!({"language": {"code": "uk_UA"}, "num_speakers": 3,
               "speaker_id_map": {"lada": 0, "mykyta": 1, "tetiana": 2}})
        .to_string(),
    )
    .unwrap();
    // An imitation of piper: the sound file holds its arguments and the words it got.
    let program = folder.join("piper");
    std::fs::write(
        &program,
        "#!/bin/sh\nout=''\nall=\"$*\"\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = --output_file ]; then out=\"$2\"; fi\n  shift\ndone\n{ printf 'RIFF....WAVE'; echo \"$all\"; cat; } > \"$out\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let voices = guest.get("/api/v1/tts/voices").await.1;
    assert_eq!(voices["voices"].as_array().unwrap().len(), 3, "{voices}");
    assert_eq!(voices["voices"][1]["id"], "uk_UA-ukrainian_tts-medium#1");
    assert_eq!(
        voices["voices"][1]["name"],
        "uk_UA-ukrainian_tts-medium: mykyta"
    );

    let on = json!({"enabled": true, "mode": "prefix", "prefix": "%", "max_chars": 100});
    assert_eq!(owner.put("/api/v1/admin/tts", on).await.0, 200);
    let mut page = guest.socket().await;
    let mut writer = owner.socket().await;
    say(&mut writer, "%привіт усім", None).await;
    let spoken = expect(&mut page, |frame| frame["t"] == "speak").await;
    let id = spoken["id"].as_str().unwrap().to_owned();
    let voice = "uk_UA-ukrainian_tts-medium%231";
    let answer = guest
        .client
        .get(format!("{}/api/v1/tts/speech/{id}?voice={voice}", h.base))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);
    assert_eq!(answer.headers()["content-type"], "audio/wav");
    let wav = String::from_utf8(answer.bytes().await.unwrap().to_vec()).unwrap();
    assert!(wav.starts_with("RIFF"), "{wav}");
    assert!(wav.contains("--speaker 1"), "{wav}");
    assert!(wav.contains("привіт усім"), "{wav}");

    // Nothing else is spoken: an unknown message, or a voice that is not there.
    let status = |path: String| {
        let client = guest.client.clone();
        async move { client.get(path).send().await.unwrap().status() }
    };
    assert_eq!(
        status(format!("{}/api/v1/tts/speech/other?voice={voice}", h.base)).await,
        404
    );
    assert_eq!(
        status(format!(
            "{}/api/v1/tts/speech/{id}?voice=..%2Fpiper",
            h.base
        ))
        .await,
        400
    );

    // The streamer may give viewers' pages a server voice too, only one that is there.
    let odd = json!({"enabled": true, "mode": "prefix", "prefix": "%", "max_chars": 100,
                     "viewers": "choice", "viewer_voice": "nobody"});
    assert_eq!(owner.put("/api/v1/admin/tts", odd).await.0, 400);
    let for_viewers = json!({"enabled": true, "mode": "prefix", "prefix": "%", "max_chars": 100,
                             "viewers": "choice", "viewer_voice": "uk_UA-ukrainian_tts-medium#2"});
    assert_eq!(owner.put("/api/v1/admin/tts", for_viewers).await.0, 200);
    say(&mut writer, "%і глядачам", None).await;
    let spoken = expect(&mut page, |frame| {
        frame["t"] == "speak" && frame["text"] == "і глядачам"
    })
    .await;
    assert_eq!(spoken["voice"], "uk_UA-ukrainian_tts-medium#2", "{spoken}");
}

/// Every route path the server's HTTP modules declare with `.route("…"`, read from the sources so
/// that a route added later is covered without touching this test.
fn declared_routes() -> Vec<String> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/http");
    let mut routes = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let source = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for (start, _) in source.match_indices(".route(") {
            let rest = source[start + ".route(".len()..].trim_start();
            if let Some(quoted) = rest.strip_prefix('"') {
                routes.push(quoted[..quoted.find('"').unwrap()].to_owned());
            }
        }
    }
    routes.sort();
    routes.dedup();
    routes
}

/// A viewer sees nothing of the owner's or the moderators' (В-256): no route under
/// `/api/v1/admin` or `/api/v1/mod` answers a signed-in viewer or a guest with success, whatever
/// the method, so nothing administrative is shown or changed for them.
#[tokio::test(flavor = "multi_thread")]
async fn viewers_and_guests_get_nothing_administrative() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let guest = Browser::new(&h.base);

    let guarded: Vec<String> = declared_routes()
        .into_iter()
        .filter(|path| path.starts_with("/api/v1/admin") || path.starts_with("/api/v1/mod"))
        .map(|path| {
            // Path parameters get a plausible value: what matters is who is asking.
            path.split('/')
                .map(|part| if part.starts_with('{') { "1" } else { part })
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    assert!(
        guarded.len() > 50,
        "the route scan found too little: {guarded:?}"
    );

    let methods = [
        reqwest::Method::GET,
        reqwest::Method::POST,
        reqwest::Method::PUT,
        reqwest::Method::DELETE,
        reqwest::Method::PATCH,
    ];
    let mut leaks = Vec::new();
    let mut answers: HashMap<u16, usize> = HashMap::new();
    for path in &guarded {
        for method in &methods {
            for (who, browser) in [("viewer", &viewer), ("guest", &guest)] {
                let body = (method != reqwest::Method::GET).then(|| json!({}));
                let status = browser
                    .raw(method.clone(), path, body)
                    .await
                    .status()
                    .as_u16();
                *answers.entry(status).or_default() += 1;
                if (200..400).contains(&status) {
                    leaks.push(format!("{who} {method} {path} → {status}"));
                }
            }
        }
    }
    assert!(
        leaks.is_empty(),
        "administrative routes answered: {leaks:#?}"
    );
    // The viewer is still a viewer: their own page keeps working.
    assert_eq!(viewer.get("/api/v1/me").await.0, 200);
    println!("{} routes checked, answers: {answers:?}", guarded.len());
}

/// The plate under a name (В-531…В-534): one colour for everybody
/// signed in, gradients for subscribers, never a name that vanishes into its plate, and an
/// outline where the contrast is weak.
#[tokio::test(flavor = "multi_thread")]
async fn name_plates_keep_every_name_readable() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let mut socket = olena.socket().await;

    // Ready-made looks in three sets.
    let (status, list) = olena.get("/api/v1/name-plates").await;
    assert_eq!(status, 200);
    let presets = list["presets"].as_array().unwrap();
    for category in ["light", "dark", "multi"] {
        assert!(
            presets.iter().filter(|p| p["category"] == category).count() >= 6,
            "{category}: {list}"
        );
    }

    // A white plate for a name with no colour of its own: the chat paints it black.
    let (status, saved) = olena
        .put(
            "/api/v1/me/name-plate",
            json!({"shape": "round", "colours": ["#ffffff"]}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    say(&mut socket, "на білій плашці", None).await;
    let frame = expect(&mut socket, |f| {
        f["t"] == "message" && f["message"]["text"] == "на білій плашці"
    })
    .await;
    let plate = &frame["message"]["name_plate"];
    assert_eq!(plate["shape"], "round", "{frame}");
    assert_eq!(plate["colours"][0], "#ffffff");
    assert_eq!(plate["text"], "#000000");

    // White on white is refused, as a plate with its name and as a later name colour.
    let (status, refused) = olena
        .put(
            "/api/v1/me/name-plate",
            json!({"colours": ["#ffffff"], "name": {"color": "#fefefe"}}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("не видно"), "{refused}");
    let (status, refused) = olena
        .put(
            "/api/v1/me/look",
            json!({"shown": [], "name_color": "#ffffff"}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("не видно"), "{refused}");

    // A weak contrast is saved, and the letters get an outline.
    let (status, saved) = olena
        .put(
            "/api/v1/me/name-plate",
            json!({"colours": ["#cccccc"], "name": {"color": "#ffffff"}}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    say(&mut socket, "з обведенням", None).await;
    let frame = expect(&mut socket, |f| {
        f["t"] == "message" && f["message"]["text"] == "з обведенням"
    })
    .await;
    assert_eq!(frame["message"]["name_color"], "#ffffff", "{frame}");
    assert_eq!(frame["message"]["name_plate"]["outline"], "#000000");
    assert!(frame["message"]["name_plate"]["text"].is_null());

    // Gradients wait for a subscription.
    let rainbow = json!(["#ef4444", "#facc15", "#22c55e", "#3b82f6"]);
    let (status, refused) = olena
        .put("/api/v1/me/name-plate", json!({"colours": rainbow}))
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("передплатник"), "{refused}");
    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let grant = json!({"person_id": olena_id, "tier": 1, "months": 1});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );
    // The rainbow look: a rainbow name on a rainbow plate, with the outline added by itself.
    let (status, saved) = olena
        .put(
            "/api/v1/me/name-plate",
            json!({"shape": "round", "colours": rainbow, "name": {"zones": rainbow}}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    say(&mut socket, "веселка", None).await;
    let frame = expect(&mut socket, |f| {
        f["t"] == "message" && f["message"]["text"] == "веселка"
    })
    .await;
    assert_eq!(
        frame["message"]["name_style"]["zones"][3], "#3b82f6",
        "{frame}"
    );
    assert_eq!(frame["message"]["name_plate"]["colours"][1], "#facc15");
    assert!(
        frame["message"]["name_plate"]["outline"]
            .as_str()
            .is_some_and(|outline| outline == "#000000" || outline == "#ffffff"),
        "{frame}"
    );
    let (_, profile) = olena
        .get(&format!(
            "/api/v1/people/{}/profile",
            olena_id.as_str().unwrap()
        ))
        .await;
    assert_eq!(profile["name_plate"]["colours"][0], "#ef4444", "{profile}");

    // An empty plate removes it.
    assert_eq!(
        olena
            .put("/api/v1/me/name-plate", json!({"colours": []}))
            .await
            .0,
        200
    );
    say(&mut socket, "без плашки", None).await;
    let frame = expect(&mut socket, |f| {
        f["t"] == "message" && f["message"]["text"] == "без плашки"
    })
    .await;
    assert!(frame["message"]["name_plate"].is_null(), "{frame}");
}

/// A rename is announced in chat with the old name and kept in the profile
/// (В-536); three a day at most, and somebody else's name stays theirs.
#[tokio::test(flavor = "multi_thread")]
async fn renames_are_announced_and_remembered() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut watcher = owner.socket().await;

    let (status, renamed) = olena
        .post("/api/v1/me/name", json!({"name": "Олена Пчілка"}))
        .await;
    assert_eq!(status, 200, "{renamed}");
    let frame = expect(&mut watcher, |f| {
        f["t"] == "message" && f["message"]["notice"]["kind"] == "rename"
    })
    .await;
    assert_eq!(frame["message"]["author"], "Олена Пчілка", "{frame}");
    assert_eq!(frame["message"]["notice"]["detail"], "Олена");
    assert_eq!(frame["message"]["person_id"], olena_id.as_str());

    // The same name again changes nothing and is not counted.
    assert_eq!(
        olena
            .post("/api/v1/me/name", json!({"name": "Олена Пчілка"}))
            .await
            .0,
        200
    );
    let (_, profile) = olena
        .get(&format!("/api/v1/people/{olena_id}/profile"))
        .await;
    let earlier = profile["earlier_names"].as_array().unwrap();
    assert_eq!(earlier.len(), 1, "{profile}");
    assert_eq!(earlier[0]["name"], "Олена");

    // Somebody else cannot take the name.
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    let (status, refused) = taras
        .post("/api/v1/me/name", json!({"name": "олена пчілка"}))
        .await;
    assert_eq!(status, 400, "{refused}");

    // Three renames a day, then a plain refusal.
    for name in ["Олена Т.", "Олена К."] {
        assert_eq!(
            olena.post("/api/v1/me/name", json!({"name": name})).await.0,
            200
        );
    }
    let (status, refused) = olena
        .post("/api/v1/me/name", json!({"name": "Ще одна Олена"}))
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("на добу"), "{refused}");
    let (_, profile) = olena
        .get(&format!("/api/v1/people/{olena_id}/profile"))
        .await;
    assert_eq!(profile["display_name"], "Олена К.");
    assert_eq!(profile["earlier_names"][0]["name"], "Олена Т.", "{profile}");
    assert_eq!(profile["earlier_names"].as_array().unwrap().len(), 3);
}

/// Donatello's callbacks (В-543): a donation arrives the moment it is made,
/// only with the key the panel gave, and the regular check never shows it a second time.
#[tokio::test(flavor = "multi_thread")]
async fn donatello_callbacks_bring_donations_at_once_and_only_once() {
    let h = harness().await;
    let owner = owner(&h).await;
    let callback = format!("{}/api/v1/donatello/callback", h.base);
    // Donatello's server sends no browser Origin.
    let donatello = reqwest::Client::new();
    let body = json!({
        "pubId": "CB1", "clientName": "Андрій", "message": "Привіт! Крутий стрім! 🤘",
        "amount": "100", "currency": "UAH", "actualAmount": "100", "actualCurrency": "UAH",
        "source": "donatello", "goal": "На мікрофон", "interactionMedia": "", "interactionMediaStartTime": "0",
        "show": true, "isPaidFee": false, "isSubscription": false, "createdAt": "1795359013"
    });

    // Off until the owner turns it on, and only the owner can.
    let setup = owner.get("/api/v1/admin/donatello/callback").await.1;
    assert_eq!(setup["enabled"], false, "{setup}");
    assert!(setup.get("key").is_none());
    let off = donatello
        .post(&callback)
        .header("X-Key", "anything")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(off.status(), 404);
    let stranger = Browser::new(&h.base);
    assert_eq!(
        stranger
            .json(
                reqwest::Method::POST,
                "/api/v1/admin/donatello/callback",
                None
            )
            .await
            .0,
        401
    );
    let (status, setup) = owner
        .json(
            reqwest::Method::POST,
            "/api/v1/admin/donatello/callback",
            None,
        )
        .await;
    assert_eq!(status, 200, "{setup}");
    assert_eq!(setup["enabled"], true);
    assert!(
        setup["url"]
            .as_str()
            .unwrap()
            .ends_with("/api/v1/donatello/callback")
    );
    let key = setup["key"].as_str().unwrap().to_owned();
    assert!(key.len() >= 40);

    // A wrong or missing key is refused.
    for wrong in [Some("not-the-key"), None] {
        let mut request = donatello.post(&callback).json(&body);
        if let Some(wrong) = wrong {
            request = request.header("X-Key", wrong);
        }
        assert_eq!(request.send().await.unwrap().status(), 401);
    }

    // The real one shows the donation at once, and a program such as RustTheater gets it as a
    // channel event with the amount read back into a number.
    let mut staff = owner.socket().await;
    let token = owner
        .post("/api/v1/admin/app-tokens", json!({"name": "RustTheater"}))
        .await
        .1;
    let mut program = app_socket(&h.base, token["secret"].as_str().unwrap()).await;
    let hello = expect(&mut program, |frame| frame["t"] == "hello").await;
    assert_eq!(hello["api_version"], 4);
    let sent = donatello
        .post(&callback)
        .header("X-Key", &key)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(sent.status(), 200);
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["author"], "Андрій", "{shown}");
    assert_eq!(shown["message"]["text"], "Привіт! Крутий стрім! 🤘");
    assert_eq!(shown["message"]["notice"]["amount"], "100\u{a0}₴");
    let event = expect(&mut program, |frame| frame["t"] == "channel_event").await;
    assert_eq!(
        (
            &event["event"]["kind"],
            &event["event"]["platform"],
            &event["event"]["service"],
            &event["event"]["name"],
            &event["event"]["amount_value"],
            &event["event"]["currency"],
        ),
        (
            &json!("support"),
            &json!("syrnykcast"),
            &json!("donatello"),
            &json!("Андрій"),
            &json!(100.0),
            &json!("UAH"),
        ),
        "{event}"
    );

    // A hidden donor stays «Анонім»; something that is not a donation is refused.
    let hidden = json!({"pubId": "CB2", "clientName": "Справжнє ім'я", "message": "особисте", "amount": "20", "currency": "UAH", "show": false});
    assert_eq!(
        donatello
            .post(&callback)
            .header("X-Key", &key)
            .json(&hidden)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["author"], "Анонім");
    assert_eq!(shown["message"]["text"], "");
    let junk = donatello
        .post(&callback)
        .header("X-Key", &key)
        .json(&json!({"pubId": "../../etc", "amount": "1"}))
        .send()
        .await
        .unwrap();
    assert_eq!(junk.status(), 400);

    // A donation without a number shows once too, however often it is sent; an empty object is none.
    let send = async |body: Value| {
        donatello
            .post(&callback)
            .header("X-Key", &key)
            .json(&body)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    };
    let unnumbered = |message: &str| json!({"pubId": "", "clientName": "Ірина", "message": message, "amount": "30", "currency": "UAH", "show": true, "createdAt": "1795359100"});
    assert_eq!(send(json!({})).await, 400);
    for message in ["без номера", "без номера", "ще один без номера"]
    {
        assert_eq!(send(unnumbered(message)).await, 200);
    }
    for message in ["без номера", "ще один без номера"] {
        let shown = expect(&mut staff, |frame| {
            frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
        })
        .await;
        assert_eq!(shown["message"]["text"], message, "{shown}");
    }

    // The same donation again, by callback and by the regular check, is not shown twice.
    assert_eq!(
        donatello
            .post(&callback)
            .header("X-Key", &key)
            .json(&body)
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let (status, _) = owner
        .put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}))
        .await;
    assert_eq!(status, 200);
    h.mock.lock().unwrap().donations.insert(
        0,
        donation("CB1", "Андрій", "Привіт! Крутий стрім! 🤘", 100, true),
    );
    tokio::time::sleep(Duration::from_millis(900)).await;
    let messages = owner.get("/api/v1/chat/history").await.1.to_string();
    assert_eq!(messages.matches("Крутий стрім").count(), 1, "{messages}");
    let setup = owner.get("/api/v1/admin/donatello/callback").await.1;
    assert!(setup["last_at"].as_i64().unwrap() > 0, "{setup}");
    // With the regular check on, a donation without a number waits for the check, which is the only
    // one to show it: the two write its time in different ways.
    assert_eq!(send(unnumbered("через перевірку")).await, 200);
    let mut listed = donation("", "Ірина", "через перевірку", 30, true);
    listed["pubId"] = Value::Null;
    h.mock.lock().unwrap().donations.insert(0, listed);
    tokio::time::sleep(Duration::from_millis(900)).await;
    let messages = owner.get("/api/v1/chat/history").await.1.to_string();
    assert_eq!(messages.matches("через перевірку").count(), 1, "{messages}");

    // Nor when the chat has already dropped the line: it keeps a day by default, and Donatello may
    // repeat a callback later than that.
    let dropped = h
        .app
        .db
        .run(|db| db.execute("DELETE FROM messages WHERE id = 'dn-CB1'", []))
        .await
        .unwrap();
    assert_eq!(dropped, 1);
    let late = donatello
        .post(&callback)
        .header("X-Key", &key)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(late.status(), 200);
    let messages = owner.get("/api/v1/chat/history").await.1.to_string();
    assert_eq!(messages.matches("Крутий стрім").count(), 0, "{messages}");

    // Turned off, the address answers as if it were not there.
    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                "/api/v1/admin/donatello/callback",
                None
            )
            .await
            .0,
        200
    );
    let gone = donatello
        .post(&callback)
        .header("X-Key", &key)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(gone.status(), 404);
}

/// A payment of a Donatello subscription (`isSubscription`, В-543) is called monthly in chat and is
/// still one «Підтримка» for the alerts and for programs; an ordinary donation is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_donatello_subscription_payment_is_called_monthly() {
    let h = harness().await;
    let owner = owner(&h).await;
    let send = donatello_callbacks(&h, &owner).await;
    for (id, name, mark) in [
        ("MS1", "Соломія", json!(true)),
        ("MS2", "Юрко", json!("1")),
        ("MS3", "Богдан", json!(false)),
        ("MS4", "Ярина", Value::Null),
    ] {
        let mut body = donatello_callback_body(id, name, "Дякую за етер");
        body["isSubscription"] = mark;
        assert_eq!(send(body).await, 200, "{id}");
    }
    let history = owner.get("/api/v1/chat/history").await.1;
    let rows = history.as_array().unwrap();
    for (name, monthly) in [("Соломія", 1), ("Юрко", 1), ("Богдан", 0), ("Ярина", 0)]
    {
        let row = rows
            .iter()
            .find(|row| row["author"] == name)
            .unwrap_or_else(|| panic!("{name}: {history}"));
        assert_eq!(row["notice"]["kind"], "support", "{row}");
        assert_eq!(row["notice"]["count"], monthly, "{row}");
        assert_eq!(row["notice"]["detail"], "Donatello", "{row}");
    }
}

/// Waits until the panel's «last video» satisfies `done` and returns it.
async fn last_donation_video(owner: &Browser, done: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..100 {
        let last = owner.get("/api/v1/admin/donatello/video").await.1["last"].clone();
        if done(&last) {
            return last;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the last video did not change in time");
}

/// The video of a Donatello donation (`interactionMedia`, В-543, В-578) joins the queue of requests:
/// only when the streamer wants it, once for a donation, with the queue's own checks, and without
/// showing a stranger's link anywhere. A refused video never costs the donation its chat line.
#[tokio::test(flavor = "multi_thread")]
async fn a_video_of_a_donatello_donation_joins_the_queue_of_requests() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let send = donatello_callbacks(&h, &owner).await;
    let with_video = |id: &str, name: &str, words: &str, link: &str, start: Value| {
        let mut body = donatello_callback_body(id, name, words);
        body["interactionMedia"] = json!(link);
        body["interactionMediaStartTime"] = start;
        body
    };
    let song = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30";
    let queue = async || {
        owner.get("/api/v1/requests").await.1["queue"]
            .as_array()
            .unwrap()
            .clone()
    };

    // Off on a new site: the donation shows, its video does not wait anywhere.
    assert_eq!(
        send(with_video("V1", "Соломія", "Привіт", song, json!("0"))).await,
        200
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    let state = owner.get("/api/v1/admin/donatello/video").await.1;
    assert_eq!(
        state["settings"],
        json!({"enabled": false, "max_s": 60}),
        "{state}"
    );
    assert_eq!(state["last"]["at"], 0, "{state}");
    assert_eq!(state["requests_open"], false, "{state}");

    // Only the owner turns it on, within sane bounds.
    let (viewer, person) = signed_in_viewer(&h, "olena").await;
    let on = json!({"enabled": true, "max_s": 45});
    assert_eq!(
        viewer.get("/api/v1/admin/donatello/video").await.0,
        403,
        "the panel is the owner's"
    );
    assert_eq!(
        viewer
            .put("/api/v1/admin/donatello/video", on.clone())
            .await
            .0,
        403
    );
    for wrong in [4, 601, -1] {
        let (status, _) = owner
            .put(
                "/api/v1/admin/donatello/video",
                json!({"enabled": true, "max_s": wrong}),
            )
            .await;
        assert_eq!(status, 400, "{wrong}");
    }
    let (status, saved) = owner.put("/api/v1/admin/donatello/video", on.clone()).await;
    assert_eq!((status, &saved), (200, &on));

    // Requests themselves are closed: the panel says why nothing plays.
    assert_eq!(
        send(with_video("V2", "Юрко", "", song, json!("0"))).await,
        200
    );
    let last = last_donation_video(&owner, |last| last["at"] != 0).await;
    assert_eq!(last["queued"], false, "{last}");
    assert!(
        last["reason"].as_str().unwrap().contains("вимкнено"),
        "{last}"
    );

    // Open: the fragment starts where Donatello says, or else where the link says, and lasts as
    // long as the streamer allows. Nobody's minutes are touched.
    let open = json!({"enabled": true, "only_live": false, "max_queue": 3, "max_per_person": 1,
        "block_minutes": 10, "block_price": 20, "announce": true});
    assert_eq!(owner.put("/api/v1/admin/requests", open).await.0, 200);
    assert_eq!(
        send(with_video("V3", "Богдан", "", song, json!("0"))).await,
        200
    );
    last_donation_video(&owner, |last| last["queued"] == true).await;
    let waiting = queue().await;
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(waiting[0]["title"], "Пісня для етеру");
    assert_eq!(waiting[0]["person_name"], "Богдан");
    assert_eq!(
        (&waiting[0]["start_s"], &waiting[0]["end_s"]),
        (&json!(30), &json!(75))
    );

    // The same donation again orders nothing more.
    assert_eq!(
        send(with_video("V3", "Богдан", "", song, json!("0"))).await,
        200
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(queue().await.len(), 1);

    // A name that does not pass the word filter waits as «Анонім».
    let mut rules: Value = owner.get("/api/v1/admin/rules").await.1;
    rules.as_array_mut().unwrap().push(json!({
        "id": "site-spam", "patterns": ["реклама"], "exceptions": [],
        "twitch": {"kind": "allow"}, "youtube": {"kind": "allow"}, "syrnykcast": {"kind": "drop"},
    }));
    assert_eq!(owner.put("/api/v1/admin/rules", rules).await.0, 200);
    assert_eq!(
        send(with_video("V4", "реклама", "", song, json!(12))).await,
        200
    );
    for _ in 0..100 {
        if queue().await.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let waiting = queue().await;
    assert_eq!(waiting[1]["person_name"], "Анонім", "{waiting:?}");
    assert_eq!(waiting[1]["start_s"], 12);

    // Refused ones leave a reason and nothing else: a page that is not YouTube, a video YouTube
    // does not let out, a donation that may not be shown, a blocked person.
    let code = viewer.get("/api/v1/me/subscription").await.1["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let ban = json!({"target": {"type": "person", "id": person}, "kind": "ban", "reason": "x"});
    assert_eq!(owner.post("/api/v1/mod/sanctions", ban).await.0, 200);
    let mut hidden = with_video("V7", "Таємниця", "", song, json!("0"));
    hidden["show"] = json!(false);
    for (body, reason) in [
        (
            with_video(
                "V5",
                "Ярина",
                "",
                "https://evil.example/watch?v=dQw4w9WgXcQ",
                json!("0"),
            ),
            "не відео з YouTube",
        ),
        (
            with_video(
                "V6",
                "Ярина",
                "",
                "https://youtu.be/aaaaaaaaaaa",
                json!("0"),
            ),
            "не знайшов відео",
        ),
        (hidden, "не показується"),
        (
            with_video("V8", "Ярина", &format!("Це вам {code}"), song, json!("0")),
            "заблоковано",
        ),
    ] {
        assert_eq!(send(body).await, 200, "{reason}");
        last_donation_video(&owner, |last| {
            last["queued"] == false && last["reason"].as_str().unwrap().contains(reason)
        })
        .await;
    }
    // A link that is no text, or far too long, is a refusal too, never a failure.
    let mut odd = with_video("V9", "Ярина", "", "", json!("0"));
    odd["interactionMedia"] = json!({"url": song});
    assert_eq!(send(odd).await, 200);
    let long = format!("{song}&x={}", "a".repeat(2_000));
    assert_eq!(
        send(with_video("V10", "Ярина", "", &long, json!("0"))).await,
        200
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(queue().await.len(), 2);

    // The queue has its limit, whoever pays.
    assert_eq!(
        send(with_video("V11", "Остап", "", song, json!("0"))).await,
        200
    );
    last_donation_video(&owner, |last| last["queued"] == true).await;
    assert_eq!(
        send(with_video("V12", "Остап", "", song, json!("0"))).await,
        200
    );
    last_donation_video(&owner, |last| {
        last["reason"].as_str().unwrap().contains("заповнена")
    })
    .await;

    // Every donation has its chat line, and no link reached the chat or the panel.
    let history = owner.get("/api/v1/chat/history").await.1.to_string();
    assert_eq!(history.matches("\"Donatello\"").count(), 12, "{history}");
    let panel = owner
        .get("/api/v1/admin/donatello/video")
        .await
        .1
        .to_string();
    for text in [&history, &panel] {
        assert!(
            !text.contains("youtu") && !text.contains("evil.example"),
            "{text}"
        );
    }

    // The player plays them one after another; nothing is owed to anybody afterwards.
    let player_url = owner.get("/api/v1/admin/requests").await.1["player_url"]
        .as_str()
        .unwrap()
        .to_owned();
    let key = player_url.split("key=").nth(1).unwrap().to_owned();
    let player = Browser::new(&h.base);
    for expected in ["Богдан", "Анонім", "Остап"] {
        let next = player
            .post("/api/v1/requests/player/next", json!({"key": key}))
            .await
            .1;
        assert_eq!(next["item"]["person_name"], expected, "{next}");
        let (status, _) = player
            .post(
                "/api/v1/requests/player/report",
                json!({"key": key, "id": next["item"]["id"], "ending": "ended", "played_s": 20}),
            )
            .await;
        assert_eq!(status, 200);
    }
    assert!(queue().await.is_empty());
    // The donors never signed in and could not ask to be forgotten, so their names are gone already.
    let names: Vec<String> = h
        .app
        .db
        .run(|db| {
            db.prepare("SELECT person_name FROM media_requests WHERE state = 'done'")?
                .query_map([], |row| row.get(0))?
                .collect()
        })
        .await
        .unwrap();
    assert_eq!(names, ["", "", ""]);
    // Sent once more after it played, the donation does not play again.
    assert_eq!(
        send(with_video("V3", "Богдан", "", song, json!("0"))).await,
        200
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(queue().await.is_empty());
}

/// The subscribers of the Donatello page (`/subscribers`, В-543) are read for the owner on demand;
/// an answer nobody understands gives the names of its fields and none of its values.
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_reads_donatello_subscribers_on_demand() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let path = "/api/v1/admin/donatello/subscribers";
    assert_eq!(owner.get(path).await, (200, Value::Null), "no key yet");
    let (status, _) = owner
        .put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}))
        .await;
    assert_eq!(status, 200);
    let stranger = Browser::new(&h.base);
    assert_eq!(stranger.get(path).await.0, 401);
    let (viewer, _) = signed_in_viewer(&h, "olena").await;
    assert_eq!(viewer.get(path).await.0, 403);

    h.mock.lock().unwrap().donatello_subscribers = Some(json!({"subscribers": [
        {"clientName": "Оля", "tier": "Сирник", "twitchName": "olia_live", "discordName": ""},
        {"clientName": "<b>Тарас</b>", "tier": "Вареник", "twitchName": null}
    ]}));
    let (status, list) = owner.get(path).await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(
        list,
        json!({"people": [
            {"name": "Оля", "tier": "Сирник", "twitch": "olia_live", "discord": ""},
            {"name": "<b>Тарас</b>", "tier": "Вареник", "twitch": "", "discord": ""}
        ], "more": false, "unknown": []})
    );

    h.mock.lock().unwrap().donatello_subscribers =
        Some(json!({"subscribers": [{"fullName": "Таємна Людина", "since": "2026-01-01"}]}));
    let (_, list) = owner.get(path).await;
    assert_eq!(list["people"], json!([]));
    assert_eq!(list["unknown"], json!(["fullName", "since"]));
    assert!(!list.to_string().contains("Таємна"), "{list}");

    // Donatello does not know the request: the owner reads it in words.
    h.mock.lock().unwrap().donatello_subscribers = None;
    let (status, refused) = owner.get(path).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("subscribers"), "{refused}");
}

/// Ko-fi's webhook (В-691): with the owner's verification token a donation shows in chat at once,
/// a private one without its name and words, a shop order not at all, and the same one never twice.
#[tokio::test(flavor = "multi_thread")]
async fn kofi_donations_show_in_chat_with_the_owners_token_only() {
    let h = harness().await;
    let owner = owner(&h).await;
    let webhook = format!("{}/api/v1/kofi/webhook", h.base);
    // Ko-fi's server sends no browser Origin, and its language is not the viewer's.
    let kofi = reqwest::Client::new();
    let send = |payment: Value| {
        kofi.post(&webhook)
            .header("Accept-Language", "ru-RU,ru;q=0.9")
            .form(&[("data", payment.to_string())])
            .send()
    };
    let token = "11111111-2222-3333-4444-555555555555";
    let donation = |id: &str, kind: &str, public: bool| {
        json!({
            "verification_token": token, "message_id": id, "timestamp": "2026-12-17T10:00:00Z",
            "type": kind, "is_public": public, "from_name": "Ann", "message": "Слава Україні! SC-7F3K9Q",
            "amount": "3.00", "url": "https://ko-fi.com/Home/CoffeeShop?txid=0", "email": "ann@example.com",
            "currency": "USD", "is_subscription_payment": false, "is_first_subscription_payment": false,
            "kofi_transaction_id": "00000000-1111-2222-3333-444444444444", "shop_items": null,
            "tier_name": null, "shipping": null
        })
    };

    // Not connected: the address answers as if it were not there, and only the owner connects.
    let setup = owner.get("/api/v1/admin/kofi").await.1;
    assert_eq!(setup["enabled"], false, "{setup}");
    assert!(
        setup["url"]
            .as_str()
            .unwrap()
            .ends_with("/api/v1/kofi/webhook")
    );
    assert_eq!(
        send(donation("k1", "Donation", true))
            .await
            .unwrap()
            .status(),
        404
    );
    let stranger = Browser::new(&h.base);
    assert_eq!(
        stranger
            .json(
                reqwest::Method::PUT,
                "/api/v1/admin/kofi",
                Some(json!({"token": token}))
            )
            .await
            .0,
        401
    );
    let (status, refused) = owner
        .put("/api/v1/admin/kofi", json!({"token": "два слова"}))
        .await;
    assert_eq!(status, 400, "{refused}");
    let (status, _) = owner
        .put("/api/v1/admin/kofi", json!({"token": format!(" {token} ")}))
        .await;
    assert_eq!(status, 200);
    let setup = owner.get("/api/v1/admin/kofi").await.1;
    assert_eq!(setup["enabled"], true);
    assert!(!setup.to_string().contains(token), "{setup}");

    // Another token is refused, and so is a body that is not Ko-fi's.
    let mut forged = donation("k1", "Donation", true);
    forged["verification_token"] = json!("not-the-token");
    assert_eq!(send(forged).await.unwrap().status(), 401);
    let junk = kofi
        .post(&webhook)
        .form(&[("data", "{}")])
        .send()
        .await
        .unwrap();
    assert_eq!(junk.status(), 400);

    // A public donation: name, words without the wallet code, and the amount programs can read.
    let mut staff = owner.socket().await;
    assert_eq!(
        send(donation("k1", "Donation", true))
            .await
            .unwrap()
            .status(),
        200
    );
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["author"], "Ann", "{shown}");
    assert_eq!(shown["message"]["text"], "Слава Україні!");
    assert_eq!(shown["message"]["notice"]["amount"], "3.00\u{a0}$");
    assert_eq!(shown["message"]["notice"]["detail"], "Ko-fi");

    // A private one stays «Анонім» without words; a shop order is taken but not shown.
    assert_eq!(
        send(donation("k2", "Subscription", false))
            .await
            .unwrap()
            .status(),
        200
    );
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["author"], "Анонім");
    assert_eq!(shown["message"]["text"], "");
    assert_eq!(
        send(donation("k3", "Shop Order", true))
            .await
            .unwrap()
            .status(),
        200
    );

    // Ko-fi retrying the first one does not show it twice.
    assert_eq!(
        send(donation("k1", "Donation", true))
            .await
            .unwrap()
            .status(),
        200
    );
    let messages = owner.get("/api/v1/chat/history").await.1.to_string();
    assert_eq!(messages.matches("Слава Україні").count(), 1, "{messages}");
    assert_eq!(messages.matches("Ko-fi").count(), 2, "{messages}");
    let setup = owner.get("/api/v1/admin/kofi").await.1;
    assert!(setup["last_at"].as_i64().unwrap() > 0, "{setup}");

    // Disconnected, the address is gone again.
    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/kofi", None)
            .await
            .0,
        200
    );
    assert_eq!(
        send(donation("k4", "Donation", true))
            .await
            .unwrap()
            .status(),
        404
    );
}

/// Buy Me a Coffee's webhook (В-691): only a request signed with the owner's secret shows in chat,
/// a hidden note stays hidden, renewals and refunds are not shown, and the same one never twice.
#[tokio::test(flavor = "multi_thread")]
async fn buy_me_a_coffee_donations_show_in_chat_only_when_signed() {
    let h = harness().await;
    let owner = owner(&h).await;
    let webhook = format!("{}/api/v1/buy-me-a-coffee/webhook", h.base);
    let secret = "whsec_test_test_test";
    let service = reqwest::Client::new();
    let send = |event: Value, key: &str| {
        let body = event.to_string();
        let signature =
            syrnykcast::crypto::hmac_sha256_hex(key.as_bytes(), body.as_bytes()).unwrap();
        service
            .post(&webhook)
            .header("Content-Type", "application/json")
            .header("X-Signature-Sha256", signature)
            .header("Accept-Language", "ru")
            .body(body)
            .send()
    };
    let event = |kind: &str, id: u64, hidden: bool| {
        json!({
            "event_id": id, "type": kind, "live_mode": true, "created": 1_719_825_600, "attempt": 1,
            "data": {
                "id": id, "object": "payment", "status": "succeeded", "refunded": "false",
                "supporter_name": "Alex", "supporter_email": "alex@example.com",
                "support_note": "Тримайтеся! SC-7F3K9Q", "note_hidden": if hidden { "true" } else { "false" },
                "amount": 5, "coffee_count": 1, "currency": "USD", "message": "Alex bought 1 coffee"
            }
        })
    };

    // Not connected: the address is not there, and only the owner connects.
    let setup = owner.get("/api/v1/admin/buy-me-a-coffee").await.1;
    assert_eq!(setup["enabled"], false, "{setup}");
    assert!(
        setup["url"]
            .as_str()
            .unwrap()
            .ends_with("/api/v1/buy-me-a-coffee/webhook")
    );
    assert_eq!(
        send(event("donation.created", 1, false), secret)
            .await
            .unwrap()
            .status(),
        404
    );
    let stranger = Browser::new(&h.base);
    assert_eq!(
        stranger
            .json(
                reqwest::Method::PUT,
                "/api/v1/admin/buy-me-a-coffee",
                Some(json!({"token": secret}))
            )
            .await
            .0,
        401
    );
    let (status, _) = owner
        .put("/api/v1/admin/buy-me-a-coffee", json!({"token": secret}))
        .await;
    assert_eq!(status, 200);
    assert!(
        !owner
            .get("/api/v1/admin/buy-me-a-coffee")
            .await
            .1
            .to_string()
            .contains(secret)
    );

    // Signed with another secret, or not signed, it is refused.
    assert_eq!(
        send(event("donation.created", 1, false), "another")
            .await
            .unwrap()
            .status(),
        401
    );
    let unsigned = service
        .post(&webhook)
        .body(event("donation.created", 1, false).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(unsigned.status(), 401);

    // Signed: name, the note without the wallet code, the amount programs can read.
    let mut staff = owner.socket().await;
    assert_eq!(
        send(event("donation.created", 1, false), secret)
            .await
            .unwrap()
            .status(),
        200
    );
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["author"], "Alex", "{shown}");
    assert_eq!(shown["message"]["text"], "Тримайтеся!");
    assert_eq!(shown["message"]["notice"]["amount"], "5\u{a0}$");
    assert_eq!(shown["message"]["notice"]["detail"], "Buy Me a Coffee");

    // A membership with a hidden note keeps the name but not the words.
    assert_eq!(
        send(event("membership.started", 2, true), secret)
            .await
            .unwrap()
            .status(),
        200
    );
    let shown = expect(&mut staff, |frame| {
        frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
    })
    .await;
    assert_eq!(shown["message"]["text"], "", "{shown}");

    // A refund is taken but not shown; the service retrying the donation does not show it twice.
    for kind in [
        "donation.refunded",
        "membership.updated",
        "donation.created",
    ] {
        assert_eq!(
            send(event(kind, 1, false), secret).await.unwrap().status(),
            200
        );
    }
    let messages = owner.get("/api/v1/chat/history").await.1.to_string();
    assert_eq!(messages.matches("Тримайтеся").count(), 1, "{messages}");
    assert!(
        owner.get("/api/v1/admin/buy-me-a-coffee").await.1["last_at"]
            .as_i64()
            .unwrap()
            > 0
    );

    // Disconnected, the address is gone again.
    assert_eq!(
        owner
            .json(
                reqwest::Method::DELETE,
                "/api/v1/admin/buy-me-a-coffee",
                None
            )
            .await
            .0,
        200
    );
    assert_eq!(
        send(event("donation.created", 3, false), secret)
            .await
            .unwrap()
            .status(),
        404
    );
}

/// The streamer's statistics and the viewers' ratings (В-537, В-538): counted
/// from the chat and subscriptions, without the owner, and without anyone who asked to stay out.
#[tokio::test(flavor = "multi_thread")]
async fn statistics_and_ratings_count_people_fairly() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;

    let mut olena_chat = olena.socket().await;
    for text in ["перше", "друге", "третє"] {
        say(&mut olena_chat, text, None).await;
        expect(&mut olena_chat, |f| {
            f["t"] == "message" && f["message"]["text"] == text
        })
        .await;
    }
    let mut taras_chat = taras.socket().await;
    say(&mut taras_chat, "привіт", None).await;
    expect(&mut taras_chat, |f| {
        f["t"] == "message" && f["message"]["text"] == "привіт"
    })
    .await;
    let mut owner_chat = owner.socket().await;
    for text in ["від стримера 1", "від стримера 2"] {
        say(&mut owner_chat, text, None).await;
        expect(&mut owner_chat, |f| {
            f["t"] == "message" && f["message"]["text"] == text
        })
        .await;
    }
    let taras_id = taras.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let grant = json!({"person_id": taras_id, "tier": 1, "months": 3});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );

    // Олена keeps a clip on the site: she leads the clip makers.
    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    rusqlite::Connection::open(h.data_dir.join("syrnykcast.db"))
        .unwrap()
        .execute(
            "INSERT INTO kept_clips (person_id, title, duration_ms, bytes, created_at)
             VALUES (?1, 'Гол', 30000, 1000, ?2)",
            rusqlite::params![olena_id, i64::try_from(now).unwrap()],
        )
        .unwrap();

    // The streamer sees the chat of every platform, without their own lines.
    let (status, stats) = owner.get("/api/v1/admin/stats?period=week").await;
    assert_eq!(status, 200, "{stats}");
    assert_eq!(stats["messages"], 4, "{stats}");
    assert_eq!(
        (
            &stats["clippers"][0]["name"],
            &stats["clippers"][0]["value"]
        ),
        (&json!("Олена"), &json!(1)),
        "{stats}"
    );
    assert_eq!(stats["chatters"][0]["name"], "Олена");
    assert_eq!(stats["chatters"][0]["value"], 3);
    assert_eq!(stats["ratings_shown"], true);
    let (status, _) = olena.get("/api/v1/admin/stats").await;
    assert_ne!(status, 200);
    // The same streams as a CSV file (В-57), with no viewer's name in it.
    let file = owner
        .raw(
            reqwest::Method::GET,
            "/api/v1/admin/stats/streams.csv?period=week",
            None,
        )
        .await;
    assert_eq!(file.status(), 200);
    assert!(
        file.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/csv")
    );
    let csv = file.text().await.unwrap();
    assert!(
        csv.starts_with(
            "\u{feff}started_utc,ended_utc,minutes,title,game,peak_viewers,chat_messages\r\n"
        ),
        "{csv}"
    );
    assert!(!csv.contains("Олена"), "{csv}");
    assert_ne!(
        olena
            .raw(
                reqwest::Method::GET,
                "/api/v1/admin/stats/streams.csv",
                None
            )
            .await
            .status(),
        200
    );

    // Viewers see the site's people, the owner never.
    let stranger = Browser::new(&h.base);
    let (_, ratings) = stranger.get("/api/v1/ratings?period=week").await;
    assert_eq!(ratings["enabled"], true, "{ratings}");
    let names: Vec<&str> = ratings["chatters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["Олена", "Тарас"], "{ratings}");
    assert_eq!(ratings["clippers"][0]["name"], "Олена", "{ratings}");
    assert!(ratings["subscribers"][0]["name"] == "Тарас", "{ratings}");
    assert!(ratings["subscribers"][0]["value"].as_i64().unwrap() >= 1);

    // A viewer may stay out; the streamer's own statistics still count them.
    assert_eq!(
        olena
            .put("/api/v1/me/ratings", json!({"hidden": true}))
            .await
            .0,
        200
    );
    assert_eq!(olena.get("/api/v1/me/ratings").await.1["hidden"], true);
    let (_, ratings) = stranger.get("/api/v1/ratings?period=week").await;
    assert!(!ratings.to_string().contains("Олена"), "{ratings}");
    let (_, stats) = owner.get("/api/v1/admin/stats?period=week").await;
    assert_eq!(stats["chatters"][0]["name"], "Олена");

    // The streamer can turn the ratings off.
    let (status, _) = olena
        .put("/api/v1/admin/ratings", json!({"shown": false}))
        .await;
    assert_ne!(status, 200);
    assert_eq!(
        owner
            .put("/api/v1/admin/ratings", json!({"shown": false}))
            .await
            .0,
        200
    );
    let (_, ratings) = stranger.get("/api/v1/ratings").await;
    assert_eq!(ratings["enabled"], false);
    assert!(ratings["chatters"].as_array().unwrap().is_empty());

    // The chat is kept a short time; once its messages are gone, their counts still add up.
    let mut db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let removed =
        syrnykcast::chat_keeping::forget_before(&mut db, i64::try_from(now).unwrap() + 60_000)
            .unwrap();
    assert!(removed >= 4, "{removed}");
    let left: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM messages WHERE notice IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
    let (_, after) = owner.get("/api/v1/admin/stats?period=week").await;
    assert_eq!(after["messages"], 4, "{after}");
    assert_eq!(after["chatters"][0]["name"], "Олена", "{after}");
    assert_eq!(after["chatters"][0]["value"], 3, "{after}");
}

fn browser_marker(browser: &Browser) -> String {
    let cookies = browser.cookies.lock().unwrap();
    let (_, value) = cookies
        .iter()
        .find(|(name, _)| name.ends_with("sc_browser"))
        .expect("a browser marker after the sign-in");
    value.clone()
}

async fn person_id(browser: &Browser) -> String {
    browser.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn ban_person(owner: &Browser, id: &str) {
    let ban = json!({"target": {"type": "person", "id": id}, "kind": "ban", "reason": "троль"});
    assert_eq!(owner.post("/api/v1/mod/sanctions", ban).await.0, 200);
}

async fn sign_out(browser: &Browser) {
    assert_eq!(browser.post("/api/v1/logout", json!({})).await.0, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_banned_person_cannot_return_through_another_account() {
    let h = harness().await;
    let owner = owner(&h).await;
    for provider in ["github", "twitch", "google"] {
        configure_provider(&owner, provider).await;
    }
    // A moderator who once signed in elsewhere.
    let moderator = Browser::new(&h.base);
    moderator
        .oauth("/auth/start/github", "github", "lookalike")
        .await;
    let moderator_id = person_id(&moderator).await;
    let roles = json!({"roles": ["moderator"], "filter_exempt": false});
    let path = format!("/api/v1/admin/people/{moderator_id}");
    assert_eq!(owner.put(&path, roles).await.0, 200);

    // Олена gets a marker at her first sign-in and is banned.
    let shared = Browser::new(&h.base);
    shared.oauth("/auth/start/github", "github", "olena").await;
    let marker = browser_marker(&shared);
    assert_eq!(marker.len(), 32);
    let olena = person_id(&shared).await;
    ban_person(&owner, &olena).await;

    // She comes back through another account in the same browser: banned at once.
    sign_out(&shared).await;
    shared.oauth("/auth/start/github", "github", "taras").await;
    assert_eq!(
        browser_marker(&shared),
        marker,
        "signing out keeps the marker"
    );
    let taras = person_id(&shared).await;
    assert_ne!(taras, olena);
    let queue = owner.get("/api/v1/mod/ban-evasion").await.1;
    assert_eq!(queue["open"], 1, "{queue}");
    let notice = &queue["items"][0];
    assert_eq!(
        (&notice["person_name"], &notice["banned_name"]),
        (&json!("Тарас"), &json!("Олена2")),
        "the moderator signed in first as «Oлeнa»"
    );
    assert_eq!(notice["auto_banned"], true);
    assert_eq!(notice["ban_active"], true);
    let active = owner.get("/api/v1/mod/sanctions").await.1;
    assert!(active.to_string().contains("Тарас"), "{active}");

    // «Це інша людина — розблокувати» lifts the ban, and the pair is never banned again.
    let release = format!(
        "/api/v1/mod/ban-evasion/{}/release",
        notice["id"].as_str().unwrap()
    );
    assert_eq!(moderator.post(&release, json!({})).await.0, 200);
    assert_eq!(moderator.post(&release, json!({})).await.0, 404);
    let active = owner.get("/api/v1/mod/sanctions").await.1;
    assert!(!active.to_string().contains("Тарас"), "{active}");
    sign_out(&shared).await;
    shared.oauth("/auth/start/github", "github", "taras").await;
    assert_eq!(owner.get("/api/v1/mod/ban-evasion").await.1["open"], 0);

    // The moderator in the same browser is only reported, never banned.
    sign_out(&shared).await;
    shared
        .oauth("/auth/start/github", "github", "lookalike")
        .await;
    let queue = owner.get("/api/v1/mod/ban-evasion").await.1;
    assert_eq!(queue["open"], 1, "{queue}");
    assert_eq!(queue["items"][0]["auto_banned"], false);
    assert!(
        !owner
            .get("/api/v1/mod/sanctions")
            .await
            .1
            .to_string()
            .contains("Oлeнa")
    );

    // The same verified address as a banned account: refused, whatever the case or spaces.
    let mailer = Browser::new(&h.base);
    mailer.oauth("/auth/start/twitch", "twitch", "mailer").await;
    let mailer_id = person_id(&mailer).await;
    ban_person(&owner, &mailer_id).await;
    let twin = Browser::new(&h.base);
    assert_eq!(
        twin.oauth("/auth/start/google", "google", "mailer").await,
        "/?login_error=banned"
    );
    assert_eq!(twin.get("/api/v1/me").await.1["viewer"], Value::Null);
    // An address Google does not call verified is ignored.
    let stranger = Browser::new(&h.base);
    assert_eq!(
        stranger
            .oauth("/auth/start/google", "google", "unverified")
            .await,
        "/"
    );
    // The banned person may still open their own account.
    let again = Browser::new(&h.base);
    assert_eq!(
        again.oauth("/auth/start/twitch", "twitch", "mailer").await,
        "/"
    );

    // Only keyed hashes are stored: no marker, no address, no IP address.
    let stranger_id = person_id(&stranger).await;
    let (stored, markers_before) = h
        .app
        .db
        .run(|db| {
            let mut dump = String::new();
            for query in [
                "SELECT marker_hash || ' ' || created_at FROM browser_markers",
                "SELECT marker_hash || ' ' || person_id || ' ' || last_seen FROM person_markers",
                "SELECT email_hash FROM identities WHERE email_hash IS NOT NULL",
                "SELECT id || ' ' || person_id || ' ' || banned_person_id || ' ' || COALESCE(sanction_id, '') FROM ban_evasion_notices",
            ] {
                let mut statement = db.prepare(query)?;
                for row in statement.query_map([], |row| row.get::<_, String>(0))? {
                    dump.push_str(&row?);
                    dump.push('\n');
                }
            }
            let markers: i64 = db.query_row("SELECT COUNT(*) FROM browser_markers", [], |row| row.get(0))?;
            Ok((dump, markers))
        })
        .await
        .unwrap();
    assert!(!stored.contains(&marker), "{stored}");
    assert!(!stored.to_lowercase().contains("example.ua"), "{stored}");
    assert!(!stored.contains("127.0.0.1"), "{stored}");

    // Everything goes away with the account.
    let (markers_after, emails_left) = h
        .app
        .db
        .run(move |db| {
            for person in [&stranger_id, &mailer_id] {
                db.execute("DELETE FROM people WHERE id = ?1", [person])?;
            }
            let markers: i64 =
                db.query_row("SELECT COUNT(*) FROM browser_markers", [], |row| row.get(0))?;
            let emails: i64 = db.query_row(
                "SELECT COUNT(*) FROM identities WHERE email_hash IS NOT NULL",
                [],
                |row| row.get(0),
            )?;
            Ok((markers, emails))
        })
        .await
        .unwrap();
    assert_eq!(
        markers_after,
        markers_before - 3,
        "the stranger's and both of the mailer's browsers were used by nobody else"
    );
    assert_eq!(emails_left, 0);
}

/// Links in chat (В-712): a look-alike domain never becomes a link and reaches staff, an ordinary
/// one opens only through the warning page, which reads the address from the stored message.
#[tokio::test(flavor = "multi_thread")]
async fn suspicious_links_stay_unclickable_and_reach_staff() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    configure_provider(&owner, "github").await;
    owner
        .oauth("/auth/link/twitch_broadcaster", "twitch", "streamer")
        .await;
    owner.oauth("/auth/link/twitch_bot", "twitch", "bot").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mut socket = viewer.socket().await;
    let text = "дивись https://redditt.com/r/ukraine і https://uk.wikipedia.org/wiki/Сирник";
    say(&mut socket, text, None).await;
    let frame = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == text
    })
    .await;
    let message = &frame["message"];
    let id = message["id"].as_str().unwrap().to_owned();
    let links = &message["links"];
    assert_eq!(links[0]["verdict"], "suspicious", "{links}");
    assert_eq!(links[0]["host"], "redditt.com");
    assert_eq!(
        links[0]["concerns"][0],
        json!({"kind": "looks_like", "domain": "reddit.com"})
    );
    assert!(
        links[0].get("go").is_none(),
        "a suspicious link opens nothing"
    );
    assert_eq!(links[1]["verdict"], "outside");
    assert_eq!(links[1]["go"], format!("/go?m={id}&i=1"));
    assert!(
        message.get("link").is_none(),
        "no preview is fetched for a suspicious first link"
    );

    // Staff get the message in the queue; links have no immunity.
    let entry = filter_queue(&owner).await["items"][0].clone();
    assert_eq!(entry["reason"], "link");
    assert_eq!(entry["platform"], "syrnykcast");
    assert_eq!(
        entry["rules"],
        json!(["redditt.com", "looks_like:reddit.com"])
    );
    let entry_id = entry["id"].as_str().unwrap();
    let (status, _) = owner
        .post(
            &format!("/api/v1/mod/filter-queue/{entry_id}"),
            json!({"kind": "immunity"}),
        )
        .await;
    assert_eq!(status, 400);

    // The warning page names the real domain and links to the address itself.
    let page = |path: String| {
        let visitor = Browser::new(&h.base);
        async move {
            let response = visitor.raw(reqwest::Method::GET, &path, None).await;
            let status = response.status().as_u16();
            let kind = response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            (status, kind, response.text().await.unwrap())
        }
    };
    let (status, kind, html) = page(format!("/go?m={id}&i=1")).await;
    assert_eq!(status, 200);
    assert!(kind.starts_with("text/html"), "{kind}");
    // The big warning (В-735): the real domain in large letters, the full address, who answers
    // for opening it, and the trust box that the page's script shows.
    assert!(
        html.contains("<h1 class=\"go-host\">uk.wikipedia.org</h1>"),
        "{html}"
    );
    assert!(html.contains("<code>https://uk.wikipedia.org/wiki/Сирник</code>"));
    assert!(html.contains(
        "Сайт не перевіряв цю адресу. Відкриваючи її, ви берете відповідальність на себе."
    ));
    assert!(html.contains("Довіряти uk.wikipedia.org і відкривати його посилання одразу"));
    assert!(html.contains("<label class=\"go-trust\" hidden>"));
    assert!(html.contains(">Відкрити</a>") && html.contains(">Скасувати</a>"));
    assert!(html.contains(
        "href=\"https://uk.wikipedia.org/wiki/Сирник\" rel=\"noopener noreferrer nofollow\""
    ));
    let (_, _, html) = page(format!("/go?m={id}&i=0")).await;
    assert!(html.contains("не відкривається") && html.contains("reddit.com"));
    assert!(
        !html.contains("go-button") && !html.contains("go-trust"),
        "a suspicious link gets no button and can never be trusted"
    );
    for wrong in [
        format!("/go?m={id}&i=7"),
        "/go?m=nothing&i=0".to_owned(),
        "/go?u=https://example.org".to_owned(),
    ] {
        let (status, _, html) = page(wrong.clone()).await;
        assert_eq!(status, 200);
        assert!(
            html.contains("не знайдено") && !html.contains("go-button"),
            "{wrong}"
        );
    }

    // Only the owner keeps the lists; the lists change what the links do.
    assert_ne!(viewer.get("/api/v1/admin/link-domains").await.0, 200);
    let (status, refused) = owner
        .put(
            "/api/v1/admin/link-domains",
            json!({"allowed": ["not a domain"], "blocked": []}),
        )
        .await;
    assert_eq!(status, 400, "{refused}");
    let (status, saved) = owner
        .put(
            "/api/v1/admin/link-domains",
            json!({"allowed": ["https://Wikipedia.org/"], "blocked": ["redditt.com"]}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["allowed"], json!(["wikipedia.org"]));
    let history = viewer.get("/api/v1/chat/history").await.1;
    let shown = history
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == id.as_str())
        .unwrap()
        .clone();
    assert_eq!(shown["links"][0]["verdict"], "blocked");
    assert_eq!(shown["links"][1]["verdict"], "allowed");
    assert!(shown["links"][1].get("go").is_none());

    // A deleted message opens nothing any more.
    let (status, _) = owner
        .json(
            reqwest::Method::DELETE,
            &format!("/api/v1/mod/messages/{id}"),
            None,
        )
        .await;
    assert!(status < 300, "{status}");
    let (_, _, html) = page(format!("/go?m={id}&i=1")).await;
    assert!(html.contains("не знайдено"));

    // A message from Twitch passes the same check.
    let mut staff = owner.socket().await;
    h.twitch_events
        .send(twitch_chat(
            "l1",
            "902",
            "Роздавач",
            "скіни тут https://stearncommunity.com/gift",
        ))
        .unwrap();
    expect(&mut staff, |frame| frame["t"] == "filter_queue").await;
    let entry = filter_queue(&owner).await["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["platform"] == "twitch")
        .unwrap()
        .clone();
    assert_eq!(entry["reason"], "link");
    assert_eq!(
        entry["rules"],
        json!(["stearncommunity.com", "looks_like:steamcommunity.com"])
    );
}

/// The list of blocked sites that comes with the program (В-736), here replaced by a test list:
/// a listed domain is blocked like the owner's «Заблоковані», even when the owner allows it, the
/// owner sees the list, and links from the channel's own texts open through the same warning
/// (В-735) while addresses nobody wrote there open nothing.
#[tokio::test(flavor = "multi_thread")]
async fn listed_sites_stay_blocked_and_channel_links_get_the_warning() {
    let sites = syrnyk_core::blocked_sites::BlockedSites::parse(
        "[[site]]\ndomain = \"spam.example\"\nadded = \"2026-12-12\"\n\
         reason_uk = \"Бот цього сайту засипає спільні чати посиланнями.\"\n\
         reason_en = \"A bot of this site floods shared chats with links.\"\n",
    )
    .unwrap();
    let h = harness_blocking(None, None, true, Some(sites)).await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;

    // The owner's «Дозволені» do not win over the program's list.
    let (status, _) = owner
        .put(
            "/api/v1/admin/link-domains",
            json!({"allowed": ["spam.example"], "blocked": []}),
        )
        .await;
    assert_eq!(status, 200);
    let lists = owner.get("/api/v1/admin/link-domains").await.1;
    assert_eq!(lists["project"].as_array().unwrap().len(), 1, "{lists}");
    assert_eq!(lists["project"][0]["domain"], "spam.example");
    assert_eq!(lists["project"][0]["added"], "2026-12-12");
    assert_eq!(
        lists["project"][0]["reason_en"],
        "A bot of this site floods shared chats with links."
    );

    let mut socket = viewer.socket().await;
    let text = "заходьте https://live.spam.example/join";
    say(&mut socket, text, None).await;
    let frame = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == text
    })
    .await;
    let message = &frame["message"];
    let id = message["id"].as_str().unwrap().to_owned();
    let link = &message["links"][0];
    assert_eq!(link["verdict"], "blocked", "{link}");
    assert_eq!(link["concerns"][0]["kind"], "listed");
    assert_eq!(
        link["concerns"][0]["reason_uk"],
        "Бот цього сайту засипає спільні чати посиланнями."
    );
    assert!(link.get("go").is_none(), "a listed site opens nothing");
    let entry = filter_queue(&owner).await["items"][0].clone();
    assert_eq!(entry["reason"], "link");
    assert_eq!(entry["rules"], json!(["live.spam.example", "listed"]));

    let page = |path: String| {
        let visitor = Browser::new(&h.base);
        async move {
            let response = visitor.raw(reqwest::Method::GET, &path, None).await;
            let status = response.status().as_u16();
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            (status, location, response.text().await.unwrap())
        }
    };
    let (status, _, html) = page(format!("/go?m={id}&i=0")).await;
    assert_eq!(status, 200);
    assert!(html.contains("не відкривається"), "{html}");
    assert!(html.contains("Причина: Бот цього сайту засипає спільні чати посиланнями."));
    assert!(!html.contains("go-button") && !html.contains("go-trust"));

    // Links the owner wrote into the channel's texts open through the warning page.
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["tagline"] = json!("Мій блог: https://blog.example.org/про-мене. Заходьте!");
    settings["social_links"] =
        json!([{"title": "Fediverse", "url": "https://social.example.ua/@olena"}]);
    settings["chat_rules"] = json!("Без реклами https://spam.example/x");
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let encode = |address: &str| {
        address
            .bytes()
            .map(|byte| format!("%{byte:02X}"))
            .collect::<String>()
    };
    let (status, _, html) = page(format!(
        "/go?u={}",
        encode("https://blog.example.org/про-мене")
    ))
    .await;
    assert_eq!(status, 200);
    assert!(
        html.contains("<h1 class=\"go-host\">blog.example.org</h1>"),
        "{html}"
    );
    assert!(html.contains("href=\"https://blog.example.org/про-мене\""));
    let (_, _, html) = page(format!(
        "/go?u={}",
        encode("https://social.example.ua/@olena")
    ))
    .await;
    assert!(
        html.contains("<h1 class=\"go-host\">social.example.ua</h1>"),
        "{html}"
    );
    let (_, _, html) = page(format!("/go?u={}", encode("https://spam.example/x"))).await;
    assert!(html.contains("не відкривається") && !html.contains("go-button"));
    // An address nobody wrote into the channel's texts is not opened: no open redirect.
    for wrong in [
        "https://evil.example.org/",
        "https://blog.example.org/про-мене https://evil.example.org",
        "javascript:alert(1)",
    ] {
        let (status, _, html) = page(format!("/go?u={}", encode(wrong))).await;
        assert_eq!(status, 200);
        assert!(
            html.contains("не знайдено") && !html.contains("go-button"),
            "{wrong}"
        );
    }
    // A domain the owner allows opens at once, written in plain ASCII.
    let (status, _) = owner
        .put(
            "/api/v1/admin/link-domains",
            json!({"allowed": ["example.org"], "blocked": []}),
        )
        .await;
    assert_eq!(status, 200);
    let (status, location, _) = page(format!(
        "/go?u={}",
        encode("https://blog.example.org/про-мене")
    ))
    .await;
    assert_eq!(status, 303);
    assert_eq!(
        location,
        "https://blog.example.org/%D0%BF%D1%80%D0%BE-%D0%BC%D0%B5%D0%BD%D0%B5"
    );
}

/// Uploaded pictures are stored with nothing but the picture (В-713): a polyglot loses the HTML
/// in its tail and text blocks, SVG and other documents are refused whatever their name, and the
/// stored file is served with its exact type, `nosniff` and a policy that runs nothing.
#[tokio::test(flavor = "multi_thread")]
async fn uploaded_pictures_carry_nothing_but_the_picture() {
    let h = harness().await;
    let owner = owner(&h).await;
    let upload = |body: Vec<u8>| {
        owner
            .client
            .post(format!(
                "{}/api/v1/admin/channel-image/avatar?mode=manual",
                h.base
            ))
            .header("Origin", &h.base)
            .header("Cookie", owner.cookie_header())
            .body(body)
            .send()
    };
    let script = b"<html><script>fetch('/api/v1/me')</script></html>";
    let clean = png_file(64, 64);
    let text_block = {
        let mut out = u32::try_from(script.len()).unwrap().to_be_bytes().to_vec();
        out.extend_from_slice(b"tEXt");
        out.extend_from_slice(script);
        out.extend(syrnyk_core::image_clean::crc32(&[b"tEXt", script]).to_be_bytes());
        out
    };
    let mut polyglot = clean[..33].to_vec();
    polyglot.extend(text_block);
    polyglot.extend_from_slice(&clean[33..]);
    polyglot.extend_from_slice(script);
    let response = upload(polyglot).await.unwrap();
    assert_eq!(response.status(), 200);
    let stored: Value = response.json().await.unwrap();
    let file = owner
        .raw(
            reqwest::Method::GET,
            &format!("/avatars/{}", stored["hash"].as_str().unwrap()),
            None,
        )
        .await;
    let header = |name: &str| {
        file.headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(header("content-type"), "image/png");
    assert_eq!(header("x-content-type-options"), "nosniff");
    assert!(header("content-security-policy").contains("default-src 'none'"));
    let body = file.bytes().await.unwrap();
    assert_eq!(body.as_ref(), clean.as_slice(), "only the picture is kept");

    for (body, says) in [
        (
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".to_vec(),
            "SVG",
        ),
        (script.to_vec(), "за вмістом"),
        (png_file(64, 64)[..40].to_vec(), "пошкоджений"),
    ] {
        let response = upload(body).await.unwrap();
        assert_eq!(response.status(), 400);
        let text = response.text().await.unwrap();
        assert!(text.contains(says), "{text}");
    }
}

/// Uploads a picture to the channel's emoji or stickers as the owner.
async fn upload_channel_picture(
    h: &Harness,
    owner: &Browser,
    kind: &str,
    name: &str,
    body: Vec<u8>,
) {
    let response = owner
        .client
        .post(format!("{}/api/v1/admin/{kind}/{name}?mode=manual", h.base))
        .header("Origin", &h.base)
        .header("Cookie", owner.cookie_header())
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{kind}/{name}");
}

#[tokio::test(flavor = "multi_thread")]
async fn stickers_and_emoji_kept_for_subscribers_open_when_the_goal_is_reached() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    upload_channel_picture(&h, &owner, "stickers", "kotyk", png_file(400, 300)).await;
    upload_channel_picture(&h, &owner, "emotes", "kit", png_file(64, 64)).await;
    let stickers_on = json!({"enabled": true, "price": 2});
    assert_eq!(
        owner
            .put("/api/v1/admin/stickers", stickers_on.clone())
            .await
            .0,
        200
    );
    let send = || viewer.post("/api/v1/me/stickers", json!({"name": "kotyk"}));
    // The terms carry the set's marks too (В-768, В-769); none are set here.
    let no_marks = json!({"ai_made": false, "free_download": false});
    let open_to_all =
        json!({"syrnykcast": "everyone", "lystuvalka": "everyone", "marks": no_marks});
    let kept = json!({"syrnykcast": "subscribers", "lystuvalka": "everyone", "marks": no_marks});

    // By default (В-747) the channel's emoji are everybody's and stickers cost the price.
    let emotes = viewer.get("/api/v1/emotes").await.1;
    assert_eq!(
        (
            &emotes["kept_for_subscribers"],
            &emotes["usable"],
            &emotes["terms"]
        ),
        (&json!(false), &json!(true), &open_to_all),
        "{emotes}"
    );
    let offer = viewer.get("/api/v1/stickers").await.1;
    assert_eq!(
        (&offer["locked"], &offer["cost"], &offer["terms"]),
        (&json!(false), &json!(2), &open_to_all)
    );

    // Only the owner keeps them for subscribers (В-745); Lystuvalka still gets them free.
    let keep = json!({"emoji": "subscribers", "stickers": "subscribers"});
    assert_eq!(
        viewer
            .put("/api/v1/admin/sticker-access", keep.clone())
            .await
            .0,
        403
    );
    assert_eq!(owner.put("/api/v1/admin/sticker-access", keep).await.0, 200);
    // Saving the price card later keeps the choice.
    assert_eq!(
        owner.put("/api/v1/admin/stickers", stickers_on).await.0,
        200
    );
    let access = owner.get("/api/v1/admin/sticker-access").await.1;
    assert_eq!(
        (&access["emoji"], &access["stickers"]),
        (&json!("subscribers"), &json!("subscribers")),
        "{access}"
    );

    let offer = viewer.get("/api/v1/stickers").await.1;
    assert_eq!(
        (&offer["locked"], &offer["terms"]),
        (&json!(true), &kept),
        "{offer}"
    );
    let (status, refused) = send().await;
    assert_eq!(status, 400);
    assert!(
        refused.to_string().contains("лише для передплатників"),
        "{refused}"
    );
    let emotes = viewer.get("/api/v1/emotes").await.1;
    assert_eq!(
        (
            &emotes["kept_for_subscribers"],
            &emotes["usable"],
            &emotes["terms"]
        ),
        (&json!(true), &json!(false), &kept)
    );

    // A viewer's `:kit:` stays text; the streamer's carries the picture, and their sticker is free.
    let mut viewer_socket = viewer.socket().await;
    say(&mut viewer_socket, "дивіться :kit:", None).await;
    let plain = expect(&mut viewer_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "дивіться :kit:"
    })
    .await;
    assert!(plain["message"].get("own_emotes").is_none(), "{plain}");
    let mut owner_socket = owner.socket().await;
    say(&mut owner_socket, "мій :kit:", None).await;
    let drawn = expect(&mut owner_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "мій :kit:"
    })
    .await;
    assert_eq!(drawn["message"]["own_emotes"][0]["name"], "kit", "{drawn}");
    let (status, sent) = owner
        .post("/api/v1/me/stickers", json!({"name": "kotyk"}))
        .await;
    assert_eq!((status, sent["cost"].clone()), (200, json!(0)), "{sent}");

    // A goal (В-746): only the owner sets it, in the site's currency.
    assert_eq!(viewer.get("/api/v1/goal").await.1["goal"], Value::Null);
    let mut goal_socket = viewer.socket().await;
    let goal = json!({"title": "Новий мікрофон", "target": 300});
    assert_eq!(viewer.post("/api/v1/admin/goal", goal.clone()).await.0, 403);
    assert_eq!(
        owner
            .post("/api/v1/admin/goal", json!({"target": 0}))
            .await
            .0,
        400
    );
    let (status, started) = owner.post("/api/v1/admin/goal", goal).await;
    assert_eq!(
        (
            status,
            started["raised"].clone(),
            started["reached"].clone()
        ),
        (200, json!(0), json!(false)),
        "{started}"
    );
    // Open pages, the stream-screen bar among them, hear that the goal moved.
    expect(&mut goal_socket, |frame| frame["t"] == "fund_goal_changed").await;
    let public = viewer.get("/api/v1/goal").await.1;
    assert_eq!(public["goal"]["title"], "Новий мікрофон", "{public}");
    assert_eq!(public["currency"]["name_many"], "монет");
    assert_eq!(
        viewer.get("/api/v1/stickers").await.1["goal"]["target"],
        300
    );
    assert_eq!(viewer.get("/api/v1/emotes").await.1["goal"]["target"], 300);

    // Every Donatello donation counts once, with or without a wallet code, at the site's rate.
    let mut staff = owner.socket().await;
    h.mock
        .lock()
        .unwrap()
        .donations
        .push(donation("OLD", "Тарас", "до цілі", 999, true));
    assert_eq!(
        owner
            .put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}))
            .await
            .0,
        200
    );
    {
        let mut mock = h.mock.lock().unwrap();
        mock.donations
            .insert(0, donation("G1", "Оля", "на мікрофон", 150, true));
        mock.donations
            .insert(0, donation("G2", "Анонім", "", 20, false));
    }
    for _ in 0..2 {
        expect(&mut staff, |frame| {
            frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
        })
        .await;
    }
    tokio::time::sleep(Duration::from_millis(700)).await;
    let counted = viewer.get("/api/v1/goal").await.1["goal"].clone();
    assert_eq!(
        (&counted["raised"], &counted["percent"]),
        (&json!(170), &json!(56)),
        "{counted}"
    );

    // Money that came another way is added by hand; a mistake is taken back.
    assert_eq!(
        viewer
            .post("/api/v1/admin/goal/adjust", json!({"amount": 10}))
            .await
            .0,
        403
    );
    assert_eq!(
        owner
            .post("/api/v1/admin/goal/adjust", json!({"amount": 0}))
            .await
            .0,
        400
    );
    assert_eq!(
        owner
            .post("/api/v1/admin/goal/adjust", json!({"amount": -20}))
            .await
            .1["raised"],
        150
    );
    assert_eq!(viewer.get("/api/v1/stickers").await.1["locked"], true);
    let (status, reached) = owner
        .post("/api/v1/admin/goal/adjust", json!({"amount": 150}))
        .await;
    assert_eq!(
        (status, reached["reached"].clone()),
        (200, json!(true)),
        "{reached}"
    );
    assert_eq!(
        owner
            .post("/api/v1/admin/goal/adjust", json!({"amount": 5}))
            .await
            .0,
        400
    );

    // Reached: the streamer's sets are free for everybody, the wallet is not touched.
    let offer = viewer.get("/api/v1/stickers").await.1;
    assert_eq!(
        (&offer["locked"], &offer["cost"]),
        (&json!(false), &json!(0)),
        "{offer}"
    );
    let (status, sent) = send().await;
    assert_eq!((status, sent["cost"].clone()), (200, json!(0)), "{sent}");
    let emotes = viewer.get("/api/v1/emotes").await.1;
    assert_eq!(
        (&emotes["kept_for_subscribers"], &emotes["usable"]),
        (&json!(false), &json!(true))
    );

    // Ending the goal keeps them for subscribers again; a subscriber's message carries the emoji.
    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/goal", None)
            .await
            .0,
        200
    );
    assert_eq!(viewer.get("/api/v1/goal").await.1["goal"], Value::Null);
    assert_eq!(viewer.get("/api/v1/stickers").await.1["locked"], true);
    let grant = json!({"person_id": person, "tier": 1, "months": 1});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );
    let offer = viewer.get("/api/v1/stickers").await.1;
    assert_eq!(
        (&offer["locked"], &offer["cost"]),
        (&json!(false), &json!(0)),
        "{offer}"
    );
    assert_eq!(viewer.get("/api/v1/emotes").await.1["usable"], true);
    say(&mut viewer_socket, "тепер :kit:", None).await;
    let drawn = expect(&mut viewer_socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "тепер :kit:"
    })
    .await;
    assert_eq!(drawn["message"]["own_emotes"][0]["name"], "kit", "{drawn}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_free_site_has_no_kept_sets_and_no_goal() {
    let h = harness().await;
    let owner = owner(&h).await;
    upload_channel_picture(&h, &owner, "emotes", "kit", png_file(64, 64)).await;
    let keep = json!({"emoji": "subscribers", "stickers": "subscribers"});
    assert_eq!(owner.put("/api/v1/admin/sticker-access", keep).await.0, 200);
    assert_eq!(
        owner
            .post("/api/v1/admin/goal", json!({"target": 100}))
            .await
            .0,
        200
    );
    let mut settings = owner.get("/api/v1/admin/settings").await.1;
    settings["free_site"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);

    let visitor = Browser::new(&h.base);
    let emotes = visitor.get("/api/v1/emotes").await.1;
    assert_eq!(
        (&emotes["kept_for_subscribers"], &emotes["usable"]),
        (&json!(false), &json!(true)),
        "{emotes}"
    );
    assert_eq!(visitor.get("/api/v1/goal").await.1["goal"], Value::Null);
    assert_eq!(
        owner.get("/api/v1/admin/sticker-access").await.1["free_site"],
        true
    );
    let (status, refused) = owner
        .post("/api/v1/admin/goal", json!({"target": 100}))
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("безплатний"), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_goal_tied_to_a_donatello_collection_counts_only_its_donations() {
    let h = harness().await;
    let owner = owner(&h).await;
    let goal = json!({"target": 1000, "donatello_goal": "  Новий  мікрофон "});
    let (status, started) = owner.post("/api/v1/admin/goal", goal).await;
    assert_eq!(status, 200, "{started}");
    assert_eq!(started["donatello_goal"], "Новий мікрофон");
    let mut staff = owner.socket().await;
    assert_eq!(
        owner
            .put("/api/v1/admin/donatello", json!({"token": DONATELLO_KEY}))
            .await
            .0,
        200
    );
    {
        let mut mock = h.mock.lock().unwrap();
        let mut to_it = donation("C1", "Оля", "", 150, true);
        to_it["goal"] = json!("новий мікрофон");
        let mut by_widget = donation("C2", "Тарас", "", 40, true);
        by_widget["goal"] = Value::Null;
        by_widget["goalWidgetName"] = json!("Новий мікрофон");
        let mut elsewhere = donation("C3", "Ірина", "", 500, true);
        elsewhere["goal"] = json!("На дрон");
        for one in [
            to_it,
            by_widget,
            elsewhere,
            donation("C4", "Анонім", "", 70, true),
        ] {
            mock.donations.insert(0, one);
        }
    }
    for _ in 0..4 {
        expect(&mut staff, |frame| {
            frame["t"] == "message" && frame["message"]["notice"]["kind"] == "support"
        })
        .await;
    }
    tokio::time::sleep(Duration::from_millis(700)).await;
    let public = owner.get("/api/v1/goal").await.1;
    assert_eq!(public["goal"]["raised"], 190, "{public}");
    // The card under the stream says where to give.
    assert_eq!(public["donatello_url"], "https://donatello.to/test-channel");
    assert_eq!(public["archive"], json!([]));

    // A new goal replaces it: the old one goes into the archive with what it raised, and so does
    // the new one when it ends. The streamer may take one out of the archive.
    let next = json!({"target": 500, "title": "Світло для етерів"});
    assert_eq!(owner.post("/api/v1/admin/goal", next).await.0, 200);
    let archive = owner.get("/api/v1/goal").await.1["archive"].clone();
    assert_eq!(archive.as_array().map(Vec::len), Some(1), "{archive}");
    assert_eq!(
        (&archive[0]["raised"], &archive[0]["target"]),
        (&json!(190), &json!(1000))
    );
    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/goal", None)
            .await
            .0,
        200
    );
    let public = owner.get("/api/v1/goal").await.1;
    assert_eq!(public["goal"], Value::Null);
    assert_eq!(
        public["archive"][0]["title"], "Світло для етерів",
        "{public}"
    );
    assert_eq!(public["archive"][1]["raised"], 190);
    let first = public["archive"][1]["started_at"].as_i64().unwrap();
    let viewer = Browser::new(&h.base);
    let path = format!("/api/v1/admin/goal/archive/{first}");
    assert_ne!(
        viewer.json(reqwest::Method::DELETE, &path, None).await.0,
        200
    );
    assert_eq!(
        owner.json(reqwest::Method::DELETE, &path, None).await.0,
        200
    );
    assert_eq!(
        owner.json(reqwest::Method::DELETE, &path, None).await.0,
        404
    );
    let archive = owner.get("/api/v1/goal").await.1["archive"].clone();
    assert_eq!(archive.as_array().map(Vec::len), Some(1), "{archive}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ready_rule_set_fills_the_subscription_switches_in_one_press() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let review_on = {
        let mut packs = owner.get("/api/v1/admin/packs").await.1["settings"].clone();
        packs["review"] = json!(true);
        packs
    };
    assert_eq!(owner.put("/api/v1/admin/packs", review_on).await.0, 200);

    // A new site matches «Більше свободи»: it is the defaults (В-747).
    let overview = owner.get("/api/v1/admin/sticker-access").await.1;
    assert_eq!(
        (&overview["preset"], &overview["packs"]),
        (&json!("freedom"), &json!(true)),
        "{overview}"
    );

    let platforms = json!({"preset": "platforms"});
    assert_eq!(
        viewer
            .put("/api/v1/admin/sticker-access/preset", platforms.clone())
            .await
            .0,
        403
    );
    let (status, done) = owner
        .put("/api/v1/admin/sticker-access/preset", platforms)
        .await;
    assert_eq!(status, 200, "{done}");
    let overview = owner.get("/api/v1/admin/sticker-access").await.1;
    assert_eq!(
        (
            &overview["emoji"],
            &overview["stickers"],
            &overview["packs"],
            &overview["preset"]
        ),
        (
            &json!("subscribers"),
            &json!("subscribers"),
            &json!(false),
            &json!("platforms")
        ),
        "{overview}"
    );
    // The rule set fills only its switches: the review of packs stays as the streamer set it.
    let packs = owner.get("/api/v1/admin/packs").await.1;
    assert_eq!(
        (&packs["settings"]["enabled"], &packs["settings"]["review"]),
        (&json!(false), &json!(true)),
        "{packs}"
    );

    // A switch changed by hand after it matches no rule set.
    let mixed = json!({"emoji": "everyone", "stickers": "subscribers"});
    assert_eq!(
        owner.put("/api/v1/admin/sticker-access", mixed).await.0,
        200
    );
    assert_eq!(
        owner.get("/api/v1/admin/sticker-access").await.1["preset"],
        Value::Null
    );

    assert_eq!(
        owner
            .put(
                "/api/v1/admin/sticker-access/preset",
                json!({"preset": "freedom"})
            )
            .await
            .0,
        200
    );
    let overview = owner.get("/api/v1/admin/sticker-access").await.1;
    assert_eq!(
        (
            &overview["emoji"],
            &overview["stickers"],
            &overview["packs"],
            &overview["preset"]
        ),
        (
            &json!("everyone"),
            &json!("everyone"),
            &json!(true),
            &json!("freedom")
        ),
        "{overview}"
    );
    assert_eq!(
        owner
            .put(
                "/api/v1/admin/sticker-access/preset",
                json!({"preset": "anything"})
            )
            .await
            .0,
        422
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_marks_the_channel_sets_and_single_pictures() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let on = json!({"enabled": true, "price": 0});
    assert_eq!(owner.put("/api/v1/admin/stickers", on).await.0, 200);
    upload_channel_picture(&h, &owner, "stickers", "kit", png_file(256, 256)).await;
    upload_channel_picture(&h, &owner, "emotes", "pes", png_file(112, 112)).await;

    // Without marks a picture is protected from downloading and claims nothing (В-767…В-769).
    let offer = viewer.get("/api/v1/stickers").await.1;
    let none = json!({"free_download": false, "ai_made": false});
    assert_eq!(offer["stickers"][0]["marks"], none, "{offer}");
    assert_eq!(offer["terms"]["marks"], none, "{offer}");

    // Only the streamer, the author of the channel's sets, marks them.
    let ai_set = json!({"kind": "stickers", "ai_made": true});
    assert_ne!(
        viewer
            .put("/api/v1/admin/set-marks", ai_set.clone())
            .await
            .0,
        200
    );
    let (status, saved) = owner.put("/api/v1/admin/set-marks", ai_set).await;
    assert_eq!(status, 200, "{saved}");
    let free_pes = json!({"kind": "emoji", "name": "pes", "free_download": true});
    assert_eq!(owner.put("/api/v1/admin/set-marks", free_pes).await.0, 200);

    // A picture shows its own marks and its set's.
    let offer = viewer.get("/api/v1/stickers").await.1;
    assert_eq!(
        offer["stickers"][0]["marks"],
        json!({"free_download": false, "ai_made": true}),
        "{offer}"
    );
    assert_eq!(offer["terms"]["marks"]["ai_made"], true, "{offer}");
    let emotes = viewer.get("/api/v1/emotes").await.1;
    let pes = emotes["emotes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|emote| emote["name"] == "pes")
        .unwrap()
        .clone();
    assert_eq!(
        pes["marks"],
        json!({"free_download": true, "ai_made": false}),
        "{emotes}"
    );
    assert_eq!(emotes["terms"]["marks"], none, "{emotes}");
    let overview = owner.get("/api/v1/admin/sticker-access").await.1;
    assert_eq!(
        overview["marks"]["emoji_items"]["pes"]["free_download"], true,
        "{overview}"
    );

    // A removed picture leaves no marks behind for a new one with its name.
    assert_eq!(
        owner
            .raw(reqwest::Method::DELETE, "/api/v1/admin/emotes/pes", None)
            .await
            .status(),
        200
    );
    let overview = owner.get("/api/v1/admin/sticker-access").await.1;
    assert!(
        overview["marks"]["emoji_items"].get("pes").is_none(),
        "{overview}"
    );
}

/// В-772: switches against a raid of trolls, each off on a new site, and one button for the raid.
#[tokio::test]
async fn the_chat_shield_stops_a_raid_and_spares_moderators() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "twitch").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/twitch", "twitch", "viewer").await;
    let viewer_id = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut socket = viewer.socket().await;
    let upload = owner
        .client
        .post(format!(
            "{}/api/v1/admin/stickers/kotyk?mode=manual",
            h.base
        ))
        .header("Origin", &h.base)
        .header("Cookie", owner.cookie_header())
        .body(png_file(400, 300))
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), 200);
    let enabled = json!({"enabled": true, "price": 0});
    assert_eq!(owner.put("/api/v1/admin/stickers", enabled).await.0, 200);
    let shield = |value: Value| {
        let owner = &owner;
        async move {
            let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
            settings["chat_shield"] = value;
            assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
        }
    };

    // A new site: everything goes through, newcomers included.
    let settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    assert_eq!(
        settings["chat_shield"],
        json!({"stickers_per_minute": 0, "text_and_emoji_only": false, "newcomer_minutes": 0, "raid_guard": false, "raid_minutes": 1440})
    );
    assert_eq!(sticker(&viewer).await.0, 200);
    let frame = reply_to_text(&mut socket, "дивіться https://example.com/page").await;
    assert_eq!(frame["t"], "message", "{frame}");

    // The newcomer threshold: talking is fine, links and stickers wait.
    shield(json!({"newcomer_minutes": 60})).await;
    let frame = reply_to_text(&mut socket, "ще одне https://example.com/page").await;
    assert!(
        frame["message"]
            .as_str()
            .is_some_and(|text| text.contains("Новачки надсилають посилання")),
        "{frame}"
    );
    let frame = reply_to_text(&mut socket, "просто привіт").await;
    assert_eq!(frame["t"], "message", "{frame}");
    let (status, refused) = sticker(&viewer).await;
    assert_eq!(status, 400);
    assert!(
        refused.to_string().contains("наліпки не одразу"),
        "{refused}"
    );
    // The owner is never stopped.
    assert_eq!(sticker(&owner).await.0, 200);

    // Two days on the site, and the threshold no longer applies.
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    db.execute(
        "UPDATE people SET created_at = created_at - 2 * 86400000 WHERE id = ?1",
        [&viewer_id],
    )
    .unwrap();
    let (status, sent) = sticker(&viewer).await;
    assert_eq!(status, 200, "{sent}");

    // One sticker a minute, then «Лише текст і емоджі».
    shield(json!({"stickers_per_minute": 1})).await;
    assert_eq!(sticker(&viewer).await.0, 200);
    let (status, refused) = sticker(&viewer).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("Не більше 1"), "{refused}");
    shield(json!({"text_and_emoji_only": true})).await;
    let (status, refused) = sticker(&viewer).await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("лише текст"), "{refused}");
    shield(json!({})).await;

    // «Захист від навали»: only for those who run the chat, announced in the chat.
    assert_eq!(
        viewer
            .post("/api/v1/mod/raid-guard", json!({"on": true}))
            .await
            .0,
        403
    );
    let (status, on) = owner
        .post("/api/v1/mod/raid-guard", json!({"on": true}))
        .await;
    assert_eq!(
        (status, on["raid_guard"].clone()),
        (200, json!(true)),
        "{on}"
    );
    let notice = expect(&mut socket, |frame| {
        frame["t"] == "message"
            && frame["message"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("Увімкнено захист від навали"))
    })
    .await;
    assert!(notice.to_string().contains("1\u{a0}дн"), "{notice}");
    assert_eq!(
        owner.get("/api/v1/mod/raid-guard").await.1["raid_guard"],
        true
    );

    // The viewer from two days ago talks, without links or stickers.
    let frame = reply_to_text(&mut socket, "тримаємось").await;
    assert_eq!(frame["t"], "message", "{frame}");
    let frame = reply_to_text(&mut socket, "https://example.com/raid").await;
    assert!(
        frame["message"]
            .as_str()
            .is_some_and(|text| text.contains("посилання тимчасово вимкнено")),
        "{frame}"
    );
    assert_eq!(sticker(&viewer).await.0, 400);

    // A raider who joined a minute ago cannot write at all.
    configure_provider(&owner, "github").await;
    let raider = Browser::new(&h.base);
    raider.oauth("/auth/start/github", "github", "raider").await;
    let mut raider_socket = raider.socket().await;
    say_after_pause(&mut raider_socket, "спам").await;
    let refused = expect(&mut raider_socket, |frame| frame["t"] == "error").await;
    assert!(
        refused["message"]
            .as_str()
            .is_some_and(|text| text.contains("щонайменше")),
        "{refused}"
    );

    // The same button turns it off, and the raider may write again.
    let (status, off) = owner
        .post("/api/v1/mod/raid-guard", json!({"on": false}))
        .await;
    assert_eq!((status, off["raid_guard"].clone()), (200, json!(false)));
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    say(&mut raider_socket, "вибачте", None).await;
    let back = expect(&mut raider_socket, |frame| {
        frame["t"] == "error" || (frame["t"] == "message" && frame["message"]["text"] == "вибачте")
    })
    .await;
    assert_eq!(back["t"], "message", "{back}");
    let audit = owner.get("/api/v1/mod/audit").await.1.to_string();
    assert!(
        audit.contains("raid_guard_on") && audit.contains("raid_guard_off"),
        "{audit}"
    );
}

/// Sends the test sticker after a pause, so the chat's flood limit never answers instead.
async fn sticker(who: &Browser) -> (u16, Value) {
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    who.post("/api/v1/me/stickers", json!({"name": "kotyk"}))
        .await
}

/// Writes after the slow-mode pause and returns the refusal or the published message.
async fn reply_to_text(socket: &mut Socket, text: &str) -> Value {
    say_after_pause(socket, text).await;
    expect(socket, |frame| {
        frame["t"] == "error" || (frame["t"] == "message" && frame["message"]["text"] == text)
    })
    .await
}

/// Notices travel between platforms (В-09): a donation shown in this site's chat reaches Twitch as
/// one tagged line, and the streamer's switch keeps notices home.
#[tokio::test(flavor = "multi_thread")]
async fn support_notices_reach_the_other_platforms_unless_the_streamer_keeps_them_home() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    let donation = |id: &str, words: &str| syrnykcast::chat::Donation {
        id: id.to_owned(),
        name: "Олена".to_owned(),
        amount: "100 ₴".to_owned(),
        message: words.to_owned(),
        source: "Donatello",
        choice: None,
    };
    syrnykcast::chat::announce_donation(&h.app, donation("d1", "На каву"))
        .await
        .unwrap();
    let mock = h.mock.clone();
    eventually("the relayed notice", || {
        !mock.lock().unwrap().twitch_sent.is_empty()
    })
    .await;
    let line = mock.lock().unwrap().twitch_sent[0]["message"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        line.starts_with("[SC] Підтримка: Олена") && line.ends_with("На каву"),
        "{line}"
    );

    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["relay"]["notices"] = json!(false);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    syrnykcast::chat::announce_donation(&h.app, donation("d2", "Тихо"))
        .await
        .unwrap();
    // Switched back on, the next one goes; the one in between never does.
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["relay"]["notices"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    syrnykcast::chat::announce_donation(&h.app, donation("d3", "На чай"))
        .await
        .unwrap();
    eventually("the next notice", || {
        mock.lock().unwrap().twitch_sent.len() >= 2
    })
    .await;
    let sent: Vec<String> = mock
        .lock()
        .unwrap()
        .twitch_sent
        .iter()
        .map(|body| body["message"].as_str().unwrap().to_owned())
        .collect();
    assert!(sent[1].ends_with("На чай"), "{sent:?}");
    assert!(!sent.iter().any(|line| line.contains("Тихо")), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn moderators_ban_a_sticker_pack_from_the_chat() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    for who in [&olena, &taras] {
        let id = who.get("/api/v1/me").await.1["viewer"]["id"].clone();
        let grant = json!({"person_id": id, "tier": 1, "months": 1});
        assert_eq!(
            owner
                .post("/api/v1/admin/subscriptions/grant", grant)
                .await
                .0,
            200
        );
    }
    let settings = json!({"enabled": true, "review": false});
    assert_eq!(owner.put("/api/v1/admin/packs", settings).await.0, 200);
    let mut rules: Value = owner.get("/api/v1/admin/rules").await.1;
    rules.as_array_mut().unwrap().push(json!({
        "id": "hate", "patterns": ["ненависть", "hate"], "exceptions": [],
        "twitch": {"kind": "drop"}, "youtube": {"kind": "drop"}, "syrnykcast": {"kind": "drop"},
    }));
    assert_eq!(owner.put("/api/v1/admin/rules", rules).await.0, 200);
    let upload = |pack: &str, name: &str, body: Vec<u8>| {
        olena
            .client
            .post(format!(
                "{}/api/v1/me/packs/{pack}/items/{name}?mode=manual",
                h.base
            ))
            .header("Origin", &h.base)
            .header("Cookie", olena.cookie_header())
            .body(body)
            .send()
    };
    let send = |pack: &str, name: &str| {
        let (olena, body) = (&olena, json!({"name": name, "pack": pack}));
        async move {
            tokio::time::sleep(Duration::from_millis(1_100)).await;
            olena.post("/api/v1/me/stickers", body).await
        }
    };
    let last_message = || async {
        let history = owner.get("/api/v1/chat/history").await.1;
        history.as_array().unwrap().last().unwrap().clone()
    };

    // Names pass the site's word filter: a pack or a picture named with a hateful word is refused.
    let (status, refused) = olena
        .post(
            "/api/v1/me/packs",
            json!({"name": "Ненависть", "kind": "stickers"}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("фільтр слів"), "{refused}");
    let (status, made) = olena
        .post(
            "/api/v1/me/packs",
            json!({"name": "Котики", "kind": "stickers"}),
        )
        .await;
    assert_eq!(status, 200, "{made}");
    let pack = made["id"].as_str().unwrap().to_owned();
    let refused = upload(&pack, "hate_cat", png_file(128, 128)).await.unwrap();
    assert_eq!(refused.status(), 400);
    for (name, side) in [("kit", 256), ("mur", 200)] {
        assert_eq!(
            upload(&pack, name, png_file(side, side))
                .await
                .unwrap()
                .status(),
            200
        );
        let show = json!({"pack_id": pack, "name": name, "show": true});
        assert_eq!(owner.post("/api/v1/admin/packs/decide", show).await.0, 200);
    }
    let share = json!({"name": "Котики", "shared": true});
    assert_eq!(
        olena
            .put(&format!("/api/v1/me/packs/{pack}"), share)
            .await
            .0,
        200
    );
    assert_eq!(taras.get("/api/v1/packs").await.1[0]["id"], pack.as_str());

    // The sticker in the chat names its pack, so a moderator can ban all of it.
    let (status, sent) = send(&pack, "kit").await;
    assert_eq!(status, 200, "{sent}");
    let kit = last_message().await;
    assert_eq!(kit["sticker"]["pack"], pack.as_str(), "{kit}");
    assert!(kit["sticker"].get("banned").is_none(), "{kit}");
    let ban = json!({"message_id": kit["id"], "whole_pack": true, "reason": "пропаганда війни"});
    assert_eq!(
        taras.post("/api/v1/mod/sticker-bans", ban.clone()).await.0,
        403,
        "only moderators ban"
    );
    let mut watching = taras.socket().await;
    let (status, banned) = owner.post("/api/v1/mod/sticker-bans", ban.clone()).await;
    assert_eq!(status, 200, "{banned}");
    assert_eq!(banned["ban"]["kind"], "pack");
    assert_eq!(banned["ban"]["name"], "Котики");
    assert_eq!(banned["ban"]["files"], 2);
    let frame = expect(&mut watching, |frame| frame["t"] == "stickers_banned").await;
    assert!(
        frame["hashes"]
            .as_array()
            .unwrap()
            .contains(&kit["sticker"]["hash"]),
        "{frame}"
    );
    let (_, again) = owner.post("/api/v1/mod/sticker-bans", ban).await;
    assert_eq!(again["ban"]["id"], banned["ban"]["id"], "banned once");

    // What was sent shows «Наліпку заборонено»; nothing from the pack goes out or comes back.
    let marked = last_message().await;
    assert_eq!(marked["id"], kit["id"]);
    assert_eq!(marked["sticker"]["banned"], true, "{marked}");
    let (status, refused) = send(&pack, "mur").await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("заборонили"), "{refused}");
    assert_eq!(taras.get("/api/v1/packs").await.1, json!([]));
    let (_, other) = olena
        .post(
            "/api/v1/me/packs",
            json!({"name": "Інші", "kind": "stickers"}),
        )
        .await;
    let other = other["id"].as_str().unwrap().to_owned();
    let copy = upload(&other, "kit_copy", png_file(256, 256))
        .await
        .unwrap();
    assert_eq!(copy.status(), 400, "the same file under another name");
    assert!(copy.text().await.unwrap().contains("заборонили"));

    // The list «Заборонені набори» and the journal; «Скасувати» brings everything back.
    let list = owner.get("/api/v1/mod/sticker-bans").await.1;
    assert_eq!(list["bans"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["bans"][0]["reason"], "пропаганда війни");
    assert_eq!(taras.get("/api/v1/mod/sticker-bans").await.0, 403);
    let id = banned["ban"]["id"].as_str().unwrap();
    let lift = format!("/api/v1/mod/sticker-bans/{id}");
    assert_eq!(
        taras.json(reqwest::Method::DELETE, &lift, None).await.0,
        403
    );
    assert_eq!(
        owner.json(reqwest::Method::DELETE, &lift, None).await.0,
        200
    );
    assert_eq!(
        owner.json(reqwest::Method::DELETE, &lift, None).await.0,
        404
    );
    let shown = last_message().await;
    assert!(shown["sticker"].get("banned").is_none(), "{shown}");
    assert_eq!(send(&pack, "mur").await.0, 200);

    // One picture alone: its pack stays open.
    let mur = last_message().await;
    let one = json!({"message_id": mur["id"], "whole_pack": false});
    let (status, single) = owner.post("/api/v1/mod/sticker-bans", one).await;
    assert_eq!(status, 200, "{single}");
    assert_eq!(single["ban"]["kind"], "sticker");
    assert_eq!(single["ban"]["files"], 1);
    assert_eq!(send(&pack, "mur").await.0, 400);
    assert_eq!(send(&pack, "kit").await.0, 200);
    let audit = owner.get("/api/v1/mod/audit").await.1.to_string();
    assert!(
        audit.contains("sticker_bans.added") && audit.contains("sticker_bans.lifted"),
        "{audit}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_complaint_reaches_the_moderators_once_per_viewer() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (troll, _) = signed_in_viewer(&h, "lookalike").await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let (taras, _) = signed_in_viewer(&h, "taras").await;
    assert_eq!(try_to_write(&troll, "дуже погане повідомлення").await, "");
    let history = owner.get("/api/v1/chat/history").await.1;
    let id = history.as_array().unwrap().last().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Signed-out visitors and the author cannot complain; anyone else can, once.
    assert_eq!(complain(&Browser::new(&h.base), &id).await.0, 401);
    let (status, own) = complain(&troll, &id).await;
    assert_eq!(status, 400, "{own}");
    let mut staff = owner.socket().await;
    let (status, filed) = complain(&olena, &id).await;
    assert_eq!((status, &filed["new"]), (200, &json!(true)), "{filed}");
    expect(&mut staff, |frame| {
        frame["t"] == "filter_queue" && frame["open"] == 1
    })
    .await;
    assert_eq!(complain(&olena, &id).await.1["new"], false);
    let (status, second) = complain(&taras, &id).await;
    assert_eq!((status, &second["new"]), (200, &json!(true)), "{second}");

    // One entry lists both, and the message stays in chat until a moderator decides.
    let queue = filter_queue(&owner).await;
    let entries: Vec<&Value> = queue["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["reason"] == "complaint")
        .collect();
    assert_eq!(entries.len(), 1, "{queue}");
    // The look-alike signed up first, so Olena's name got a number to stay unique.
    assert_eq!(entries[0]["rules"], json!(["Олена2", "Тарас"]));
    assert_eq!(entries[0]["text"], "дуже погане повідомлення");
    assert_eq!(olena.get("/api/v1/mod/filter-queue").await.0, 403);
    let history = owner.get("/api/v1/chat/history").await.1;
    assert!(history.to_string().contains("дуже погане повідомлення"));

    // A complaint names no filter, so it gives no immunity; a timeout settles it.
    let entry = entries[0]["id"].as_str().unwrap();
    let path = format!("/api/v1/mod/filter-queue/{entry}");
    let (status, refused) = owner.post(&path, json!({"kind": "immunity"})).await;
    assert_eq!(status, 400, "{refused}");
    let (status, decided) = owner
        .post(&path, json!({"kind": "timeout", "seconds": 60}))
        .await;
    assert_eq!(status, 200, "{decided}");
    assert!(
        !try_to_write(&troll, "ще раз").await.is_empty(),
        "the timeout stops the author"
    );

    // Deleting a reported message by hand settles its complaint too.
    assert_eq!(try_to_write(&taras, "інше").await, "");
    let history = owner.get("/api/v1/chat/history").await.1;
    let other = history.as_array().unwrap().last().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(complain(&olena, &other).await.0, 200);
    let (status, _) = owner
        .json(
            reqwest::Method::DELETE,
            &format!("/api/v1/mod/messages/{other}"),
            None,
        )
        .await;
    assert_eq!(status, 200);
    let queue = filter_queue(&owner).await;
    assert_eq!(queue["open"], 0, "{queue}");
    assert_eq!(complain(&olena, &other).await.0, 400, "a deleted message");

    // Ten complaints an hour at most from one person: Olena has sent two so far.
    // Each person writes at most five messages in five seconds, so two of them write.
    for n in 0..9 {
        let writer = if n < 4 { &taras } else { &owner };
        assert_eq!(try_to_write(writer, &format!("рядок {n}")).await, "");
    }
    let history = owner.get("/api/v1/chat/history").await.1;
    let ids: Vec<String> = history
        .as_array()
        .unwrap()
        .iter()
        .filter(|message| {
            message["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("рядок"))
        })
        .map(|message| message["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids.len(), 9);
    for id in &ids[..8] {
        assert_eq!(complain(&olena, id).await.0, 200);
    }
    let (status, refused) = complain(&olena, &ids[8]).await;
    assert_eq!(status, 400, "{refused}");
    assert!(refused.to_string().contains("Забагато"), "{refused}");
}

async fn complain(who: &Browser, id: &str) -> (u16, Value) {
    who.post(&format!("/api/v1/chat/messages/{id}/complaint"), json!({}))
        .await
}

/// Puts raw bytes to a mailbox, as a device of the sender does.
async fn send_envelope(who: &Browser, mailbox: &str, bytes: Vec<u8>) -> (u16, Value) {
    let response = who
        .client
        .post(format!(
            "{}/api/v1/msg/mailboxes/{mailbox}/envelopes",
            who.base
        ))
        .header("Origin", &who.origin)
        .header("Cookie", who.cookie_header())
        .header("Content-Type", "application/octet-stream")
        .body(bytes)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

fn sealed(payload: &[u8]) -> Vec<u8> {
    use syrnyk_msg::{CipherSuite, Deployment, Envelope, PayloadType, ProtocolVersion};
    Envelope::new(
        ProtocolVersion::V1,
        CipherSuite::MLKEM1024_P384,
        PayloadType::MlsMessage,
        payload.to_vec(),
        Deployment::Development,
    )
    .unwrap()
    .encode()
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_relay_keeps_envelopes_until_the_device_takes_them() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let (taras, _) = signed_in_viewer(&h, "taras").await;

    // Off by default, and then the relay is not there at all.
    let (status, settings) = owner.get("/api/v1/admin/messaging").await;
    assert_eq!(
        (status, &settings["settings"]["enabled"]),
        (200, &json!(false))
    );
    assert_eq!(olena.post("/api/v1/msg/mailboxes", json!({})).await.0, 404);
    assert_eq!(
        olena
            .put("/api/v1/admin/messaging", json!({ "enabled": true }))
            .await
            .0,
        403
    );
    let (status, saved) = owner
        .put(
            "/api/v1/admin/messaging",
            json!({ "enabled": true, "retention_days": 99, "quota_mib": 50, "quota_envelopes": 3 }),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(
        saved["settings"]["retention_days"], 30,
        "kept within 1–30 days"
    );

    // A device of Олена gets a mailbox with a 256-bit id.
    let (status, made) = olena.post("/api/v1/msg/mailboxes", json!({})).await;
    assert_eq!(status, 200, "{made}");
    let mailbox = made["id"].as_str().unwrap().to_owned();
    assert_eq!(mailbox.len(), 64);
    let path = format!("/api/v1/msg/mailboxes/{mailbox}/envelopes");

    // Тарас sends; anything that is not an envelope of the registry is refused.
    assert_eq!(
        send_envelope(&Browser::new(&h.base), &mailbox, sealed(b"x"))
            .await
            .0,
        401
    );
    let (status, refused) = send_envelope(&taras, &mailbox, b"just text".to_vec()).await;
    assert_eq!(status, 400, "{refused}");
    let mut wrong_suite = sealed(b"x");
    wrong_suite[2..4].copy_from_slice(&0x0001_u16.to_be_bytes());
    assert_eq!(send_envelope(&taras, &mailbox, wrong_suite).await.0, 400);
    assert_eq!(
        send_envelope(&taras, &"0".repeat(64), sealed(b"x")).await.0,
        404
    );
    for word in [b"one".as_slice(), b"two", b"three"] {
        let (status, sent) = send_envelope(&taras, &mailbox, sealed(word)).await;
        assert_eq!(status, 200, "{sent}");
    }

    // The mailbox holds three; the fourth is refused with an explanation, nothing old dropped.
    let (status, full) = send_envelope(&taras, &mailbox, sealed(b"four")).await;
    assert_eq!(status, 400);
    assert!(
        full["error"].as_str().unwrap().contains("заповнена"),
        "{full}"
    );

    // The site keeps the bytes, their size and time: no sender.
    let db = rusqlite::Connection::open(h.data_dir.join("syrnykcast.db")).unwrap();
    let columns: Vec<String> = db
        .prepare("SELECT name FROM pragma_table_info('msg_envelopes')")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(columns, ["id", "mailbox_id", "data", "size", "received_at"]);

    // Only the mailbox's owner reads it.
    assert_eq!(taras.get(&path).await.0, 404);
    let (status, waiting) = olena.get(&path).await;
    assert_eq!(status, 200, "{waiting}");
    let envelopes = waiting["envelopes"].as_array().unwrap();
    assert_eq!(envelopes.len(), 3);
    use base64::Engine;
    let first = base64::engine::general_purpose::STANDARD
        .decode(envelopes[0]["envelope"].as_str().unwrap())
        .unwrap();
    assert_eq!(first, sealed(b"one"));

    // A confirmed envelope is deleted at once, and makes room for a new one.
    let ack = format!("/api/v1/msg/mailboxes/{mailbox}/ack");
    assert_eq!(
        taras
            .post(&ack, json!({ "ids": [envelopes[0]["id"]] }))
            .await
            .0,
        404
    );
    let (status, confirmed) = olena
        .post(&ack, json!({ "ids": [envelopes[0]["id"]] }))
        .await;
    assert_eq!(
        (status, &confirmed["deleted"]),
        (200, &json!(1)),
        "{confirmed}"
    );
    assert_eq!(
        send_envelope(&taras, &mailbox, sealed(b"four")).await.0,
        200
    );

    // An envelope nobody took is deleted when the owner's days run out.
    let month_ago = chrono_ms() - 31 * 24 * 60 * 60 * 1_000;
    db.execute(
        "UPDATE msg_envelopes SET received_at = ?1 WHERE data = ?2",
        rusqlite::params![month_ago, sealed(b"two")],
    )
    .unwrap();
    let (_, left) = olena.get(&path).await;
    let left: Vec<Vec<u8>> = left["envelopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            base64::engine::general_purpose::STANDARD
                .decode(item["envelope"].as_str().unwrap())
                .unwrap()
        })
        .collect();
    assert_eq!(left, [sealed(b"three"), sealed(b"four")]);

    // Thirty envelopes a minute per sender.
    let (status, listed) = olena.get("/api/v1/msg/mailboxes").await;
    assert_eq!(
        (status, &listed["mailboxes"][0]["waiting"]),
        (200, &json!(2)),
        "{listed}"
    );
    let ids: Vec<Value> = olena.get(&path).await.1["envelopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].clone())
        .collect();
    olena.post(&ack, json!({ "ids": ids })).await;
    owner
        .put(
            "/api/v1/admin/messaging",
            json!({ "enabled": true, "retention_days": 14, "quota_mib": 50, "quota_envelopes": 2000 }),
        )
        .await;
    // Тарас has sent six so far.
    for _ in 6..30 {
        assert_eq!(send_envelope(&taras, &mailbox, sealed(b"hi")).await.0, 200);
    }
    assert_eq!(send_envelope(&taras, &mailbox, sealed(b"hi")).await.0, 429);
    assert_eq!(send_envelope(&olena, &mailbox, sealed(b"hi")).await.0, 200);

    // Deleting the mailbox deletes what waits in it; switched off, the relay is gone again.
    assert_eq!(
        taras
            .json(
                reqwest::Method::DELETE,
                &format!("/api/v1/msg/mailboxes/{mailbox}"),
                None
            )
            .await
            .0,
        404
    );
    let (status, _) = olena
        .json(
            reqwest::Method::DELETE,
            &format!("/api/v1/msg/mailboxes/{mailbox}"),
            None,
        )
        .await;
    assert_eq!(status, 200);
    let rows: i64 = db
        .query_row("SELECT COUNT(*) FROM msg_envelopes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 0);
    owner
        .put("/api/v1/admin/messaging", json!({ "enabled": false }))
        .await;
    assert_eq!(olena.get("/api/v1/msg/mailboxes").await.0, 404);
}

fn chrono_ms() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn bot_timers_write_to_the_chats_the_streamer_chose() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    configure_provider(&owner, "github").await;
    twitch_is_connected(&h).await;
    let stream = json!({"title": "Тихий вечір", "game": "Hitman: Codename 47", "game_url": ""});
    assert_eq!(owner.put("/api/v1/admin/stream", stream).await.0, 200);
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mut socket = viewer.socket().await;

    // Only whoever runs the bot sees and changes the timers; a new channel has none.
    assert_eq!(viewer.get("/api/v1/admin/timers").await.0, 403);
    let (status, list) = owner.get("/api/v1/admin/timers").await;
    assert_eq!(status, 200);
    assert_eq!(list["timers"], json!([]));
    assert_eq!(list["limits"]["min_interval"], 5);

    // A timer answers nobody, so it has no {user}; too often and a command are refused too.
    for (bad, word) in [
        (
            json!({"name": "Привіт", "text": "Привіт, {user}!"}),
            "{user}",
        ),
        (
            json!({"name": "Часто", "text": "текст", "interval_minutes": 1}),
            "5",
        ),
        (json!({"name": "Гра", "text": "!гра"}), "«!»"),
    ] {
        let (status, error) = owner.put("/api/v1/admin/timers", json!([bad])).await;
        assert_eq!(status, 400, "{error}");
        assert!(error["error"].as_str().unwrap().contains(word), "{error}");
    }
    let timers = json!([
        {"name": "Гра", "text": "Граємо в {game}, сайт: {site}", "interval_minutes": 10},
        {"name": "Лише Twitch", "text": "Привіт, Twitch!", "platforms": ["twitch"]},
    ]);
    assert_eq!(
        viewer.put("/api/v1/admin/timers", timers.clone()).await.0,
        403
    );
    let (status, saved) = owner.put("/api/v1/admin/timers", timers).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["timers"][0]["min_messages"], 5);

    // «Надіслати зараз»: the line goes to this chat and to Twitch, filled in.
    let (status, sent) = owner
        .post("/api/v1/admin/timers/send", json!({"name": "Гра"}))
        .await;
    assert_eq!(status, 200, "{sent}");
    assert_eq!(sent["sent"], json!(["syrnykcast", "twitch"]));
    let line = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["badges"] == json!(["bot"])
    })
    .await;
    let text = line["message"]["text"].as_str().unwrap().to_owned();
    assert!(
        text.starts_with("Граємо в Hitman: Codename 47, сайт: "),
        "{text}"
    );
    assert_eq!(line["message"]["author"], "Бот");
    let mock = h.mock.clone();
    eventually("the timer on Twitch", || {
        mock.lock().unwrap().twitch_sent.iter().any(|sent| {
            sent["message"]
                .as_str()
                .unwrap_or("")
                .starts_with("Граємо в")
        })
    })
    .await;

    // A Twitch-only timer stays off this site's chat.
    let (status, sent) = owner
        .post("/api/v1/admin/timers/send", json!({"name": "Лише Twitch"}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(sent["sent"], json!(["twitch"]));
    eventually("the Twitch-only timer", || {
        mock.lock()
            .unwrap()
            .twitch_sent
            .iter()
            .any(|sent| sent["message"] == "Привіт, Twitch!")
    })
    .await;
    say_after_pause(&mut socket, "звичайне повідомлення").await;
    let next = expect(&mut socket, |frame| frame["t"] == "message").await;
    assert_eq!(next["message"]["text"], "звичайне повідомлення");

    assert_eq!(
        owner
            .post("/api/v1/admin/timers/send", json!({"name": "Немає"}))
            .await
            .0,
        404
    );
    assert_eq!(
        viewer
            .post("/api/v1/admin/timers/send", json!({"name": "Гра"}))
            .await
            .0,
        403
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_bot_answers_phrases_and_keeps_the_channel_quotes() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let stream = json!({"title": "Тихий вечір", "game": "Hitman", "game_url": ""});
    assert_eq!(owner.put("/api/v1/admin/stream", stream).await.0, 200);
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let me = viewer.get("/api/v1/me").await.1["viewer"]["display_name"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut socket = viewer.socket().await;
    let mut studio = owner.socket().await;

    // Only whoever runs the bot changes the auto-replies; they are checked before they are kept.
    assert_eq!(viewer.get("/api/v1/admin/auto-replies").await.0, 403);
    let bad = json!([{"name": "Гра", "phrases": ["гра"], "response": "!гра"}]);
    let (status, error) = owner.put("/api/v1/admin/auto-replies", bad).await;
    assert_eq!(status, 400);
    assert!(error["error"].as_str().unwrap().contains("«!»"), "{error}");
    let replies = json!([{"name": "Розклад", "phrases": ["Коли стрім"], "response": "{user}, етери щовечора о 19:00."}]);
    assert_eq!(
        viewer
            .put("/api/v1/admin/auto-replies", replies.clone())
            .await
            .0,
        403
    );
    let (status, saved) = owner.put("/api/v1/admin/auto-replies", replies).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["auto_replies"][0]["phrases"], json!(["коли стрім"]));

    // A message with the phrase gets the answer under it; «стрімер» is not «стрім».
    say(&mut socket, "А КОЛИ стрім завтра?", None).await;
    let asked = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "А КОЛИ стрім завтра?"
    })
    .await;
    let answer = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["badges"] == json!(["bot"])
    })
    .await;
    assert_eq!(
        answer["message"]["text"],
        format!("{me}, етери щовечора о 19:00.")
    );
    assert_eq!(answer["message"]["reply"]["id"], asked["message"]["id"]);
    say_after_pause(&mut socket, "коли стрімер прийде").await;
    say_after_pause(&mut socket, "звичайне повідомлення").await;
    expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "коли стрімер прийде"
    })
    .await;
    let next = expect(&mut socket, |frame| frame["t"] == "message").await;
    assert_eq!(next["message"]["text"], "звичайне повідомлення");

    // Quotes: the panel adds one, and the game on air stays with it.
    assert_eq!(
        viewer
            .post("/api/v1/admin/quotes", json!({"text": "Я не впав"}))
            .await
            .0,
        403
    );
    let (status, added) = owner
        .post(
            "/api/v1/admin/quotes",
            json!({"text": "  Я не впав, це тактика "}),
        )
        .await;
    assert_eq!(status, 200, "{added}");
    assert_eq!(added["number"], 1);
    say_after_pause(&mut socket, "!цитата 1").await;
    let shown = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["badges"] == json!(["bot"])
    })
    .await;
    assert_eq!(
        shown["message"]["text"],
        "#1: «Я не впав, це тактика» (Hitman)"
    );

    // A viewer cannot save a quote from the chat; the streamer can.
    say_after_pause(&mut socket, "!додати_цитату моя цитата").await;
    say(&mut studio, "!додати_цитату Ще одна", None).await;
    let saved = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["badges"] == json!(["bot"])
    })
    .await;
    assert_eq!(saved["message"]["text"], "Цитату #2 збережено.");
    let book = owner.get("/api/v1/admin/quotes").await.1;
    let texts: Vec<&str> = book["quotes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|quote| quote["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Я не впав, це тактика", "Ще одна"]);

    // A removed quote keeps its number to itself.
    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/quotes/2", None)
            .await
            .0,
        200
    );
    assert_eq!(
        owner
            .json(reqwest::Method::DELETE, "/api/v1/admin/quotes/2", None)
            .await
            .0,
        404
    );
    let (_, added) = owner
        .post("/api/v1/admin/quotes", json!({"text": "Третя"}))
        .await;
    assert_eq!(added["number"], 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_sets_a_command_counter() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let mut socket = viewer.socket().await;
    let commands = json!([{
        "name": "смерть", "response": "Смертей за етер: {count}", "enabled": true,
        "audience": "everyone", "cooldown_seconds": 0,
    }]);
    let (status, saved) = owner.put("/api/v1/admin/commands", commands).await;
    assert_eq!(status, 200, "{saved}");

    async fn bot_says(socket: &mut Socket) -> String {
        expect(socket, |frame| {
            frame["t"] == "message" && frame["message"]["badges"] == json!(["bot"])
        })
        .await["message"]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    say(&mut socket, "!смерть", None).await;
    assert_eq!(bot_says(&mut socket).await, "Смертей за етер: 1");
    say_after_pause(&mut socket, "!смерть").await;
    assert_eq!(bot_says(&mut socket).await, "Смертей за етер: 2");
    assert_eq!(
        owner.get("/api/v1/admin/commands").await.1["counts"]["смерть"],
        2
    );

    // Only whoever runs the bot sets it, only for a command that exists, and it starts again.
    let path = "/api/v1/admin/commands/%D0%A1%D0%BC%D0%B5%D1%80%D1%82%D1%8C/count";
    assert_eq!(viewer.put(path, json!({ "value": 0 })).await.0, 403);
    assert_eq!(
        owner
            .put("/api/v1/admin/commands/нема/count", json!({ "value": 0 }))
            .await
            .0,
        404
    );
    let (status, set) = owner.put(path, json!({ "value": 0 })).await;
    assert_eq!(
        (status, &set["counts"]["смерть"]),
        (200, &json!(0)),
        "{set}"
    );
    say_after_pause(&mut socket, "!смерть").await;
    assert_eq!(bot_says(&mut socket).await, "Смертей за етер: 1");
}

#[tokio::test(flavor = "multi_thread")]
async fn channel_goals_count_followers_and_paid_subscribers() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    assert_eq!(
        olena.get("/api/v1/channel-goals").await.1,
        json!({"goals": [], "chat": false})
    );
    // The OBS page for the goals is open to anyone, like the API it reads.
    let page = Browser::new(&h.base)
        .raw(reqwest::Method::GET, "/goals-overlay", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(page.contains("/assets/goals-overlay.js"), "{page}");
    let page = Browser::new(&h.base)
        .raw(reqwest::Method::GET, "/votes-overlay", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(page.contains("/assets/votes-overlay.js"), "{page}");

    // Only the owner sets goals, and the site's word filter checks their titles.
    let goals = json!({"goals": [
        {"kind": "subscribers", "title": " 2 передплатники ", "target": 2},
        {"kind": "followers", "title": "", "target": 3},
    ]});
    assert_eq!(
        olena
            .put("/api/v1/admin/channel-goals", goals.clone())
            .await
            .0,
        403
    );
    for bad in [
        json!({"goals": [{"kind": "followers", "target": 0}]}),
        json!({"goals": [{"kind": "followers", "target": 3}, {"kind": "followers", "target": 4}]}),
    ] {
        let (status, refused) = owner.put("/api/v1/admin/channel-goals", bad).await;
        assert_eq!(status, 400, "{refused}");
    }
    let mut rules: Value = owner.get("/api/v1/admin/rules").await.1;
    rules.as_array_mut().unwrap().push(json!({
        "id": "hate", "patterns": ["ненависть"], "exceptions": [],
        "twitch": {"kind": "drop"}, "youtube": {"kind": "drop"}, "syrnykcast": {"kind": "drop"},
    }));
    assert_eq!(owner.put("/api/v1/admin/rules", rules).await.0, 200);
    let (status, refused) = owner
        .put(
            "/api/v1/admin/channel-goals",
            json!({"goals": [{"kind": "followers", "title": "ненависть", "target": 3}]}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("фільтр слів"), "{refused}");

    let mut socket = olena.socket().await;
    let (status, saved) = owner.put("/api/v1/admin/channel-goals", goals).await;
    assert_eq!(status, 200, "{saved}");
    expect(&mut socket, |frame| frame["t"] == "channel_goals_changed").await;
    let shown = olena.get("/api/v1/channel-goals").await.1["goals"].clone();
    assert_eq!(
        shown[0]["kind"], "followers",
        "followers come first: {shown}"
    );
    assert_eq!(
        (
            &shown[0]["current"],
            &shown[0]["left"],
            &shown[0]["percent"]
        ),
        (&json!(0), &json!(3), &json!(0))
    );
    assert_eq!(shown[1]["title"], "2 передплатники");

    // A follow moves the followers goal, and open pages hear of it.
    olena.post("/api/v1/follow", json!({"follow": true})).await;
    expect(&mut socket, |frame| frame["t"] == "channel_goals_changed").await;
    taras.post("/api/v1/follow", json!({"follow": true})).await;
    let shown = olena.get("/api/v1/channel-goals").await.1["goals"].clone();
    assert_eq!(
        (
            &shown[0]["current"],
            &shown[0]["left"],
            &shown[0]["reached"]
        ),
        (&json!(2), &json!(1), &json!(false))
    );

    // A free trial is not counted; a paid month is.
    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let taras_id = taras.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let trial = json!({"person_id": olena_id, "tier": 1, "until": now + 86_400_000});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/trial", trial)
            .await
            .0,
        200
    );
    assert_eq!(
        olena.get("/api/v1/channel-goals").await.1["goals"][1]["current"],
        0
    );
    for person in [&olena_id, &taras_id] {
        let grant = json!({"person_id": person, "tier": 1, "months": 1});
        assert_eq!(
            owner
                .post("/api/v1/admin/subscriptions/grant", grant)
                .await
                .0,
            200
        );
    }
    let shown = olena.get("/api/v1/channel-goals").await.1["goals"].clone();
    assert_eq!(
        (
            &shown[1]["current"],
            &shown[1]["percent"],
            &shown[1]["reached"]
        ),
        (&json!(2), &json!(100), &json!(true))
    );

    // The streamer may show the goals above the chat too (В-539).
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["chat_goals"] = json!(true);
    let (status, _) = owner.put("/api/v1/admin/settings", settings).await;
    assert_eq!(status, 200);
    assert_eq!(olena.get("/api/v1/channel-goals").await.1["chat"], true);

    // An empty list ends the goals; both goal changes are in the journal.
    let (status, _) = owner
        .put("/api/v1/admin/channel-goals", json!({"goals": []}))
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        olena.get("/api/v1/channel-goals").await.1,
        json!({"goals": [], "chat": true})
    );
    let audit = owner.get("/api/v1/mod/audit").await.1.to_string();
    assert!(
        audit.contains("channel_goals.saved") && audit.contains("followers:3"),
        "{audit}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_friend_of_the_channel_gets_a_card_once_per_stream() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (olena, _) = signed_in_viewer(&h, "olena").await;
    let (taras, _) = signed_in_viewer(&h, "taras").await;
    let mut socket = olena.socket().await;
    say(&mut socket, "Привіт, я теж стрімлю!", None).await;
    let written = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "Привіт, я теж стрімлю!"
    })
    .await;
    let account = written["message"]["author_id"].as_str().unwrap().to_owned();
    let name = written["message"]["author"].as_str().unwrap().to_owned();

    // A friend is added from chat by the account, only by whoever runs the bot.
    let from_chat =
        json!({ "platform": "syrnykcast", "platform_user_id": account, "display_name": name });
    assert_eq!(
        taras
            .post("/api/v1/mod/channel-friends", from_chat.clone())
            .await
            .0,
        403
    );
    let (status, added) = owner
        .post("/api/v1/mod/channel-friends", from_chat.clone())
        .await;
    assert_eq!(status, 200, "{added}");
    assert_eq!(
        owner.post("/api/v1/mod/channel-friends", from_chat).await.1["friends"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let mut list = added["friends"].clone();
    list[0]["kind"] = json!("author");
    list[0]["description"] = json!("Робить відкриті моди");
    list[0]["links"] = json!(["javascript:alert(1)"]);
    let (status, refused) = owner
        .put("/api/v1/admin/channel-friends", list.clone())
        .await;
    assert_eq!(status, 400, "{refused}");
    list[0]["links"] = json!(["https://github.com/olena/mods"]);
    let (status, saved) = owner
        .put("/api/v1/admin/channel-friends", list.clone())
        .await;
    assert_eq!(status, 200, "{saved}");

    let message = |id: &str, author: &str| -> syrnyk_core::chat::ChatMessage {
        serde_json::from_value(json!({
            "id": id, "platform": "syrnykcast", "text": "привіт", "sent_at_ms": 0,
            "author": { "platform_user_id": author, "display_name": "Олена", "is_owner": false, "is_moderator": false },
        }))
        .unwrap()
    };
    let greet = |id: &'static str, author: String, since: u64| {
        let app = Arc::clone(&h.app);
        async move {
            syrnykcast::channel_friends::greet_during(&app, &message(id, &author), since)
                .await
                .unwrap()
        }
    };

    // The first message of the stream gets the card; the next one does not, nor a namesake.
    assert!(greet("m1", account.clone(), 1_000).await);
    let shown = expect(&mut socket, |frame| frame["t"] == "friend_card").await;
    assert_eq!(shown["message_id"], "m1");
    assert_eq!(shown["card"]["kind"], "author");
    assert_eq!(
        shown["card"]["links"],
        json!(["https://github.com/olena/mods"])
    );
    assert!(!greet("m2", account.clone(), 1_000).await);
    assert!(!greet("m3", name.clone(), 1_000).await);
    // A new stream shows it again; a switched-off card never.
    assert!(greet("m4", account.clone(), 2_000).await);
    list[0]["enabled"] = json!(false);
    owner.put("/api/v1/admin/channel-friends", list).await;
    assert!(!greet("m5", account, 3_000).await);
}

#[tokio::test]
async fn a_friend_on_twitch_gets_one_shoutout_within_twitchs_limits() {
    let h = harness().await;
    let owner = owner_with_twitch(&h).await;
    twitch_is_connected(&h).await;
    for (id, name) in [("777", "olena_streams"), ("778", "taras_codes")] {
        let friend = json!({ "platform": "twitch", "platform_user_id": id, "display_name": name });
        assert_eq!(
            owner.post("/api/v1/mod/channel-friends", friend).await.0,
            200
        );
    }
    let twitch = |id: &str, author: &str| -> syrnyk_core::chat::ChatMessage {
        serde_json::from_value(json!({
            "id": id, "platform": "twitch", "text": "привіт", "sent_at_ms": 0,
            "author": { "platform_user_id": author, "display_name": author, "is_owner": false, "is_moderator": false },
        }))
        .unwrap()
    };
    let app = Arc::clone(&h.app);
    for (id, author) in [("t1", "777"), ("t2", "778")] {
        assert!(
            syrnykcast::channel_friends::greet_during(&app, &twitch(id, author), 5_000)
                .await
                .unwrap()
        );
    }
    // The first goes out at once; the second waits for Twitch's two minutes.
    assert!(syrnykcast::channel_friends::send_next(&app).await);
    assert!(!syrnykcast::channel_friends::send_next(&app).await);
    let shoutouts: Vec<_> = h
        .mock
        .lock()
        .unwrap()
        .helix_calls
        .iter()
        .filter(|call| call.path.starts_with("/helix/chat/shoutouts"))
        .map(|call| call.path.clone())
        .collect();
    assert_eq!(shoutouts.len(), 1, "{shoutouts:?}");
    assert!(
        shoutouts[0].contains("to_broadcaster_id=777"),
        "{shoutouts:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn each_person_sees_what_they_use_most_on_top_of_the_menus() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    assert_eq!(
        Browser::new(&h.base).get("/api/v1/me/frequent").await.0,
        401,
        "guests keep their order in the browser only"
    );
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let empty = viewer.get("/api/v1/me/frequent").await;
    assert_eq!(
        empty.1,
        json!({"command": [], "reward": [], "emote": [], "sticker": []})
    );

    // Rewards: the one redeemed twice comes first.
    let mut ids = Vec::new();
    for title in ["Пісня", "Гідрація"] {
        let (status, made) = owner
            .post("/api/v1/admin/rewards", json!({"title": title, "cost": 1}))
            .await;
        assert_eq!(status, 200, "{made}");
        ids.push(made["id"].as_str().unwrap().to_owned());
    }
    syrnykcast::rewards::grant(&h.app, vec![(person.clone(), 100)])
        .await
        .unwrap();
    for id in [&ids[0], &ids[1], &ids[1]] {
        let path = format!("/api/v1/rewards/{id}/redeem");
        let (status, answer) = viewer.post(&path, json!({"input": ""})).await;
        assert_eq!(status, 200, "{answer}");
    }

    // Emoji are counted when picked in the menu; the rest only where they are used.
    for item in ["u:😀", "kotyk", "u:😀"] {
        let (status, answer) = viewer
            .post(
                "/api/v1/me/frequent",
                json!({"kind": "emote", "item": item}),
            )
            .await;
        assert_eq!(status, 200, "{answer}");
    }
    let refused = viewer
        .post(
            "/api/v1/me/frequent",
            json!({"kind": "reward", "item": ids[0]}),
        )
        .await;
    assert_eq!(refused.0, 400);
    let long = "я".repeat(syrnykcast::menu_usage::MAX_ITEM_CHARS + 1);
    let refused = viewer
        .post(
            "/api/v1/me/frequent",
            json!({"kind": "emote", "item": long}),
        )
        .await;
    assert_eq!(refused.0, 400);

    // A sticker of the channel.
    let upload = owner
        .client
        .post(format!(
            "{}/api/v1/admin/stickers/kotyk?mode=manual",
            h.base
        ))
        .header("Origin", &h.base)
        .header("Cookie", owner.cookie_header())
        .body(png_file(400, 300))
        .send()
        .await
        .unwrap();
    assert_eq!(upload.status(), 200);
    let free = json!({"enabled": true, "price": 0});
    assert_eq!(owner.put("/api/v1/admin/stickers", free).await.0, 200);
    let sent = viewer
        .post("/api/v1/me/stickers", json!({"name": "kotyk"}))
        .await;
    assert_eq!(sent.0, 200, "{}", sent.1);

    // A bot command written in the chat of the site.
    let mut socket = viewer.socket().await;
    say(&mut socket, "!гра", None).await;
    let frequent = timeout(WAIT, async {
        loop {
            let frequent = viewer.get("/api/v1/me/frequent").await.1;
            if frequent["command"] != json!([]) {
                return frequent;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        frequent,
        json!({
            "command": ["гра"],
            "reward": [ids[1], ids[0]],
            "emote": ["u:😀", "kotyk"],
            "sticker": ["c:kotyk"],
        })
    );
    // Another person's menus are their own.
    let other = Browser::new(&h.base);
    other.oauth("/auth/start/github", "github", "taras").await;
    assert_eq!(
        other.get("/api/v1/me/frequent").await.1["reward"],
        json!([])
    );

    // At most eight are shown and a hundred kept; the least used go first.
    for index in 0..105 {
        syrnykcast::menu_usage::try_record(
            &h.app,
            &person,
            syrnykcast::menu_usage::Kind::Emote,
            &format!("e{index}"),
            1_800_000_000_000 + index,
        )
        .await
        .unwrap();
    }
    let emotes = viewer.get("/api/v1/me/frequent").await.1["emote"].clone();
    assert_eq!(emotes.as_array().unwrap().len(), 8);
    let kept: i64 = h
        .app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT COUNT(*) FROM menu_usage WHERE person_id = ?1 AND kind = 'emote'",
                [person],
                |row| row.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(kept, 100);
}

/// A viewer's own look is kept in their account and reaches their other devices (В-164).
#[tokio::test]
async fn a_viewers_look_follows_them_to_every_device() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let guest = Browser::new(&h.base);
    assert_eq!(guest.get("/api/v1/me/appearance").await.0, 401);
    assert_eq!(
        guest
            .put("/api/v1/me/appearance", json!({"prefs": {"theme": "sea"}}))
            .await
            .0,
        401
    );

    let phone = Browser::new(&h.base);
    phone.oauth("/auth/start/github", "github", "olena").await;
    let (status, empty) = phone.get("/api/v1/me/appearance").await;
    assert_eq!(status, 200, "{empty}");
    assert_eq!(empty, json!({"prefs": null, "updated_at": 0}));

    // Only known settings are kept, and numbers stay in range.
    let sent = json!({"prefs": {
        "theme": "sea-night", "textScale": 999, "avatars": false, "theatre": true,
        "fontName": "x\"; } body { display: none", "css": ".chat { gap: 2px }",
    }});
    let (status, saved) = phone.put("/api/v1/me/appearance", sent).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(
        saved["prefs"],
        json!({"theme": "sea-night", "textScale": 160, "avatars": false, "css": ".chat { gap: 2px }"})
    );
    let first = saved["updated_at"].as_i64().unwrap();
    assert!(first > 0);

    // The same person on a computer sees it; a later save always has a larger version.
    let computer = Browser::new(&h.base);
    computer
        .oauth("/auth/start/github", "github", "olena")
        .await;
    assert_eq!(computer.get("/api/v1/me/appearance").await.1, saved);
    let (_, again) = computer
        .put(
            "/api/v1/me/appearance",
            json!({"prefs": {"theme": "forest"}}),
        )
        .await;
    assert!(again["updated_at"].as_i64().unwrap() > first);
    assert_eq!(
        phone.get("/api/v1/me/appearance").await.1["prefs"],
        json!({"theme": "forest"})
    );

    // Somebody else's account keeps its own look.
    let stranger = Browser::new(&h.base);
    stranger
        .oauth("/auth/start/github", "github", "taras")
        .await;
    assert_eq!(
        stranger.get("/api/v1/me/appearance").await.1["prefs"],
        Value::Null
    );
}

#[tokio::test]
async fn favourite_emoji_follow_a_viewer_to_every_device() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let guest = Browser::new(&h.base);
    assert_eq!(guest.get("/api/v1/me/emoji-favourites").await.0, 401);

    let phone = Browser::new(&h.base);
    phone.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(
        phone.get("/api/v1/me/emoji-favourites").await.1,
        json!({"favourites": null, "updated_at": 0})
    );
    let (status, saved) = phone
        .put(
            "/api/v1/me/emoji-favourites",
            json!({"favourites": ["u:🇺🇦", "Kappa", 7, "Kappa", "bad\u{0}key"]}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["favourites"], json!(["u:🇺🇦", "Kappa"]));

    let computer = Browser::new(&h.base);
    computer
        .oauth("/auth/start/github", "github", "olena")
        .await;
    assert_eq!(computer.get("/api/v1/me/emoji-favourites").await.1, saved);
    let (_, again) = computer
        .put("/api/v1/me/emoji-favourites", json!({"favourites": []}))
        .await;
    assert!(again["updated_at"].as_i64() > saved["updated_at"].as_i64());
    assert_eq!(
        phone.get("/api/v1/me/emoji-favourites").await.1["favourites"],
        json!([])
    );

    let stranger = Browser::new(&h.base);
    stranger
        .oauth("/auth/start/github", "github", "taras")
        .await;
    assert_eq!(
        stranger.get("/api/v1/me/emoji-favourites").await.1["favourites"],
        Value::Null
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_to_a_shared_pack_shows_a_card_to_add_it_from_chat() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let taras = Browser::new(&h.base);
    taras.oauth("/auth/start/github", "github", "taras").await;
    let olena_id = olena.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let settings = json!({"enabled": true, "review": false});
    assert_eq!(owner.put("/api/v1/admin/packs", settings).await.0, 200);
    let grant = json!({"person_id": olena_id, "tier": 1, "months": 1});
    assert_eq!(
        owner
            .post("/api/v1/admin/subscriptions/grant", grant)
            .await
            .0,
        200
    );
    let (status, made) = olena
        .post(
            "/api/v1/me/packs",
            json!({"name": "Котики", "kind": "stickers"}),
        )
        .await;
    assert_eq!(status, 200, "{made}");
    let pack = made["id"].as_str().unwrap().to_owned();
    let added = olena
        .client
        .post(format!(
            "{}/api/v1/me/packs/{pack}/items/kit?mode=manual",
            h.base
        ))
        .header("Origin", &h.base)
        .header("Cookie", olena.cookie_header())
        .body(png_file(256, 256))
        .send()
        .await
        .unwrap();
    assert_eq!(added.status(), 200);
    let show = json!({"pack_id": pack, "name": "kit", "show": true});
    assert_eq!(owner.post("/api/v1/admin/packs/decide", show).await.0, 200);
    let link = format!("{}/?pack={pack}", h.base.trim_end_matches('/'));
    let mut socket = taras.socket().await;

    // Not shared yet: the link stays an ordinary link with no card.
    let early = format!("ось {link}");
    say(&mut socket, &early, None).await;
    let line = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == early.as_str()
    })
    .await;
    assert!(line["message"].get("pack").is_none(), "{line}");

    // Shared: the same link carries the pack's card, live and in the history.
    let share = json!({"name": "Котики", "shared": true});
    assert_eq!(
        olena
            .put(&format!("/api/v1/me/packs/{pack}"), share)
            .await
            .0,
        200
    );
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let text = format!("додайте {link}");
    say(&mut socket, &text, None).await;
    let line = expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == text.as_str()
    })
    .await;
    let card = &line["message"]["pack"];
    assert_eq!(card["id"], pack.as_str(), "{line}");
    assert_eq!(card["name"], "Котики");
    assert_eq!(card["kind"], "stickers");
    assert_eq!(card["count"], 1);
    assert_eq!(card["items"][0]["name"], "kit");
    assert!(line["message"].get("preview").is_none(), "{line}");
    let history = taras.get("/api/v1/chat/history").await.1;
    let stored = history
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["text"] == text.as_str())
        .unwrap()
        .clone();
    assert_eq!(stored["pack"]["id"], pack.as_str(), "{stored}");

    // «Додати» on the card is the library's own add.
    assert_eq!(
        taras
            .post(&format!("/api/v1/me/library/{pack}"), json!({}))
            .await
            .0,
        200
    );
    assert_eq!(
        taras.get("/api/v1/me/packs").await.1["added"][0]["id"],
        pack.as_str()
    );
}

/// A viewer's chat socket from its own loopback address, so hundreds of them stay under the
/// per-address limit on new connections.
async fn viewer_socket_from(base: &str, source: std::net::Ipv4Addr) -> Socket {
    let address: SocketAddr = base.trim_start_matches("http://").parse().unwrap();
    let tcp = tokio::net::TcpSocket::new_v4().unwrap();
    tcp.bind(SocketAddr::from((source, 0))).unwrap();
    let stream = tcp.connect(address).await.unwrap();
    let url = format!("{}/api/v1/ws", base.replacen("http", "ws", 1));
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", base.parse().unwrap());
    let stream = tokio_tungstenite::MaybeTlsStream::Plain(stream);
    let mut socket = tokio_tungstenite::client_async(request, stream)
        .await
        .unwrap()
        .0;
    expect(&mut socket, |frame| frame["t"] == "status").await;
    socket
}

/// Load check of the chat (Етап 10): many viewers on one site, the owner writing about once a
/// second, the time from sending to the last viewer receiving each message. Run by hand:
/// `cargo test -p syrnykcast --release --test full_path -- --ignored --nocapture chat_reaches_many_viewers`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "load check, run by hand"]
async fn chat_reaches_many_viewers_quickly() {
    let listeners: usize = std::env::var("SYRNYK_LOAD_VIEWERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(500);
    const MESSAGES: usize = 15;
    let h = harness().await;
    let owner = owner(&h).await;
    let mut writer = owner.socket().await;

    let mut sockets = Vec::with_capacity(listeners);
    for index in 0..listeners {
        let block = u8::try_from(1 + index / 50).unwrap();
        sockets.push(viewer_socket_from(&h.base, std::net::Ipv4Addr::new(127, 0, block, 1)).await);
    }
    let started = std::time::Instant::now();
    let readers: Vec<_> = sockets
        .into_iter()
        .map(|mut socket| {
            tokio::spawn(async move {
                let mut seen = vec![None; MESSAGES];
                while seen.iter().any(Option::is_none) {
                    let frame = expect(&mut socket, |frame| {
                        frame["t"] == "message"
                            && frame["message"]["text"]
                                .as_str()
                                .is_some_and(|text| text.starts_with("навантаження "))
                    })
                    .await;
                    let text = frame["message"]["text"].as_str().unwrap();
                    let number: usize = text["навантаження ".len()..].parse().unwrap();
                    seen[number] = Some(started.elapsed());
                }
                seen.into_iter().map(Option::unwrap).collect::<Vec<_>>()
            })
        })
        .collect();

    let (cpu_before, _) = process_use();
    let mut sent = Vec::with_capacity(MESSAGES);
    for number in 0..MESSAGES {
        sent.push(started.elapsed());
        say(&mut writer, &format!("навантаження {number}"), None).await;
        tokio::time::sleep(Duration::from_millis(1100)).await;
    }
    let mut delays = Vec::new();
    for reader in readers {
        let seen = reader.await.unwrap();
        delays.extend(
            seen.iter()
                .zip(&sent)
                .map(|(got, at)| got.saturating_sub(*at)),
        );
    }
    let (cpu_after, memory_kib) = process_use();
    delays.sort();
    let at = |share: f64| {
        let index = ((delays.len() - 1) as f64 * share).round() as usize;
        delays[index].as_millis()
    };
    eprintln!(
        "chat load: {listeners} viewers, {MESSAGES} messages, {} deliveries; delay median {} ms, p95 {} ms, p99 {} ms, max {} ms",
        delays.len(),
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0)
    );
    // Server and test clients share this process, so both numbers are an upper bound for the
    // server (В-689).
    eprintln!(
        "process while messages went out: {:.1} s of processor time over {:.1} s, {} MiB of memory",
        cpu_after - cpu_before,
        (MESSAGES as f64) * 1.1,
        memory_kib / 1024
    );
    assert_eq!(delays.len(), listeners * MESSAGES);
    assert!(
        at(0.95) < 1000,
        "95% of deliveries should take under a second"
    );
}

/// What a viewer's page asks for when it opens: the biggest files and every list.
const PAGE_REQUESTS: [&str; 32] = [
    "/",
    "/themes.css",
    "/theme.css",
    "/custom.css",
    "/assets/app.css",
    "/assets/look.js",
    "/assets/common.js",
    "/assets/viewer.js",
    "/assets/player.js",
    "/assets/chat.js",
    "/assets/locales/uk.js",
    "/assets/icons.svg",
    "/assets/fonts/UbuntuSans-latin.woff2",
    "/assets/fonts/UbuntuSans-cyrillic.woff2",
    "/api/v1/me",
    "/api/v1/channel",
    "/api/v1/recordings",
    "/api/v1/kept-clips",
    "/api/v1/subscriptions",
    "/api/v1/requests",
    "/api/v1/cinema",
    "/api/v1/tomatoes",
    "/api/v1/chat/limits",
    "/api/v1/chat/history?limit=100",
    "/api/v1/stickers",
    "/api/v1/emotes",
    "/api/v1/achievements",
    "/api/v1/rewards",
    "/api/v1/votes",
    "/api/v1/channel-goals",
    "/api/v1/about",
    "/api/v1/ratings?period=month",
];

/// Load check of the page (В-689): everybody comes at the same moment, as after «the broadcast has begun».
/// Run by hand: `cargo test -p syrnykcast --release --test full_path -- --ignored --nocapture many_viewers_open`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "load check, run by hand"]
async fn many_viewers_open_the_page_at_once() {
    use futures_util::StreamExt;
    let viewers: usize = std::env::var("SYRNYK_LOAD_VIEWERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(100);
    let h = harness().await;
    let owner = owner(&h).await;
    let mut writer = owner.socket().await;
    for number in 0..10 {
        say(&mut writer, &format!("перед етером {number}"), None).await;
        tokio::time::sleep(Duration::from_millis(1100)).await;
    }

    let (cpu_before, _) = process_use();
    let started = std::time::Instant::now();
    let pages: Vec<_> = (0..viewers)
        .map(|_| {
            let base = h.base.clone();
            tokio::spawn(async move {
                // A connection of one's own for each, as browsers have, and six requests at a time.
                let http = reqwest::Client::new();
                futures_util::stream::iter(PAGE_REQUESTS)
                    .for_each_concurrent(6, |path| {
                        let request = http
                            .get(format!("{base}{path}"))
                            .header("accept-encoding", "gzip");
                        async move {
                            let answer = request.send().await.unwrap();
                            assert_eq!(answer.status(), 200, "{path}");
                            answer.bytes().await.unwrap();
                        }
                    })
                    .await;
                started.elapsed()
            })
        })
        .collect();
    let mut waits = Vec::with_capacity(viewers);
    for page in pages {
        waits.push(page.await.unwrap());
    }
    waits.sort();
    let (cpu_after, memory_kib) = process_use();
    eprintln!(
        "page load: {viewers} viewers at once; the page is there after {} ms for half of them, {} ms for the last",
        waits[viewers / 2].as_millis(),
        waits[viewers - 1].as_millis()
    );
    // The test viewers are in the same process, so this is an upper bound too.
    eprintln!(
        "process while pages opened: {:.1} s of processor time, {:.0} ms a viewer, {} MiB of memory",
        cpu_after - cpu_before,
        (cpu_after - cpu_before) * 1000.0 / viewers as f64,
        memory_kib / 1024
    );
}

/// Processor seconds this process used so far and its resident memory in KiB, from `/proc`.
fn process_use() -> (f64, u64) {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .map(|(_, rest)| rest.split_whitespace().collect())
        .unwrap_or_default();
    // utime and stime are fields 14 and 15; after the name they are the 12th and 13th.
    let ticks: f64 = [11, 12]
        .iter()
        .filter_map(|index| fields.get(*index)?.parse::<f64>().ok())
        .sum();
    let memory = std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|value| value.split_whitespace().next()?.parse().ok())
        .unwrap_or(0);
    // Linux counts in clock ticks of 1/100 s on every common configuration.
    (ticks / 100.0, memory)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_newest_video_and_post_show_only_when_the_streamer_turns_them_on() {
    let h = harness().await;
    let owner = owner(&h).await;
    let visitor = Browser::new(&h.base);
    assert_eq!(visitor.get("/api/v1/latest").await.1, Value::Null);
    assert!(
        owner.get("/api/v1/about-order").await.1["order"]
            .as_array()
            .unwrap()
            .contains(&json!("latest"))
    );

    // Only the owner chooses, and only channels and profiles the card can read.
    let off = json!({"enabled": false, "video": "https://tube.example.ua/c/olena", "post": "@olena@social.example.ua"});
    assert_eq!(
        visitor.put("/api/v1/admin/latest", off.clone()).await.0,
        401
    );
    for (video, post) in [
        ("https://www.youtube.com/watch?v=abc", ""),
        ("", "https://social.example.ua/@olena/123"),
        ("http://tube.example.ua/c/olena", ""),
    ] {
        let (status, refused) = owner
            .put(
                "/api/v1/admin/latest",
                json!({"enabled": false, "video": video, "post": post}),
            )
            .await;
        assert_eq!(status, 400, "{video} {post}: {refused}");
    }
    let (status, refused) = owner
        .put(
            "/api/v1/admin/latest",
            json!({"enabled": false, "spotify": "https://evil.example/playlist/37i9dQZF1DXcBWIGoYBM5M"}),
        )
        .await;
    assert_eq!(status, 400, "{refused}");
    // Saved off, nothing is read and nothing shows; Spotify's address is kept in one form.
    let mut off = off;
    off["spotify"] = json!("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M");
    let (status, saved) = owner.put("/api/v1/admin/latest", off).await;
    assert_eq!(status, 200, "{saved}");
    let kept = owner.get("/api/v1/admin/latest").await.1;
    assert_eq!(kept["settings"]["video"], "https://tube.example.ua/c/olena");
    assert_eq!(
        kept["settings"]["spotify"],
        "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"
    );
    let policy = |response: &reqwest::Response| {
        response
            .headers()
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    };
    // A page may frame Spotify only while the card shows it.
    let page = visitor.raw(reqwest::Method::GET, "/", None).await;
    assert!(
        !policy(&page).contains("open.spotify.com"),
        "{}",
        policy(&page)
    );
    assert_eq!(visitor.get("/api/v1/latest").await.1, Value::Null);

    // What the feeds gave shows once the card is on.
    let found = json!({
        "video": {"title": "Ферма", "url": "https://tube.example.ua/w/abc", "published_ms": 1_797_789_600_000_i64, "picture": "", "platform": "peertube"},
        "post": {"text": "Етер о 20:00", "url": "https://social.example.ua/@olena/2", "published_ms": 1_797_789_600_000_i64, "platform": "fediverse"}
    });
    h.app.save_setting("latest_found", &found).await.unwrap();
    assert_eq!(visitor.get("/api/v1/latest").await.1, Value::Null);
    h.app
        .save_setting(
            "latest",
            &json!({"enabled": true, "video": "https://tube.example.ua/c/olena", "post": "@olena@social.example.ua",
                "spotify": "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"}),
        )
        .await
        .unwrap();
    let shown = visitor.get("/api/v1/latest").await.1;
    assert_eq!(shown["video"]["title"], "Ферма");
    // The cards' first drawing reads one answer, each part exactly what its own address answers.
    let about = visitor.get("/api/v1/about").await.1;
    for (part, path) in [
        ("order", "/api/v1/about-order"),
        ("support_banner", "/api/v1/support-banner"),
        ("own_site", "/api/v1/own-site"),
        ("latest", "/api/v1/latest"),
        ("qr", "/api/v1/qr"),
        ("subscribers", "/api/v1/subscribers"),
        ("board", "/api/v1/donatello/board"),
        ("channel_goals", "/api/v1/channel-goals"),
        ("goal", "/api/v1/goal"),
    ] {
        assert_eq!(about[part], visitor.get(path).await.1, "{part}");
    }
    assert_eq!(shown["post"]["platform"], "fediverse");
    assert_eq!(
        shown["spotify"],
        json!({"kind": "playlist", "id": "37i9dQZF1DXcBWIGoYBM5M"})
    );
    let page = visitor.raw(reqwest::Method::GET, "/", None).await;
    assert!(
        policy(&page)
            .split("frame-src")
            .nth(1)
            .is_some_and(|frames| frames.contains("https://open.spotify.com")),
        "{}",
        policy(&page)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_chat_is_read_aloud_only_as_the_streamer_chose_and_a_moderator_stops_it() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    assert_eq!(olena.get("/api/v1/tts").await.1["enabled"], false);

    // Only the owner chooses, within limits.
    let on = json!({"enabled": true, "mode": "prefix", "prefix": "%", "max_chars": 40});
    assert_eq!(olena.put("/api/v1/admin/tts", on.clone()).await.0, 403);
    let (status, refused) = owner
        .put(
            "/api/v1/admin/tts",
            json!({"enabled": true, "mode": "prefix", "prefix": "% %", "max_chars": 40}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("Знак"), "{refused}");
    let (status, refused) = owner
        .put(
            "/api/v1/admin/tts",
            json!({"enabled": true, "mode": "all", "prefix": "%", "max_chars": 5}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("від 20 до 500"), "{refused}");
    assert_eq!(owner.put("/api/v1/admin/tts", on).await.0, 200);
    assert_eq!(olena.get("/api/v1/tts").await.1["enabled"], true);

    // A guest's page hears what is to be read; a message without the sign is not read.
    let mut page = Browser::new(&h.base).socket().await;
    let mut writer = olena.socket().await;
    say(&mut writer, "просто привіт", None).await;
    say(
        &mut writer,
        "%привіт, глянь https://example.com :kotyk:",
        None,
    )
    .await;
    let spoken = expect(&mut page, |frame| frame["t"] == "speak").await;
    assert_eq!(spoken["text"], "привіт, глянь посилання");
    assert_eq!(spoken["author"], "Олена");
    // Viewers' own pages stay silent unless the streamer lets them read.
    assert_eq!(spoken["viewers"], "off");

    // A donation's words are read without the sign, the amount first.
    let donation = syrnykcast::chat::Donation {
        id: "tts-donation".into(),
        name: "Тарас".into(),
        amount: "100 ₴".into(),
        message: "дякую за етер".into(),
        source: "Donatello",
        choice: None,
    };
    syrnykcast::chat::announce_donation(&h.app, donation)
        .await
        .unwrap();
    let thanked = expect(&mut page, |frame| frame["t"] == "speak").await;
    assert_eq!(thanked["text"], "100 ₴. дякую за етер");
    assert_eq!(thanked["author"], "Тарас");

    // So is the text sent with the reward the streamer picked, and no other reward's.
    let reward = |title: &str| json!({"title": title, "cost": 1, "input_required": true});
    let (status, made) = owner
        .post("/api/v1/admin/rewards", reward("Скажи вголос"))
        .await;
    assert_eq!(status, 200, "{made}");
    let read = made["id"].as_str().unwrap().to_owned();
    let (status, made) = owner.post("/api/v1/admin/rewards", reward("Тиха")).await;
    assert_eq!(status, 200, "{made}");
    let quiet = made["id"].as_str().unwrap().to_owned();
    let person = olena.get("/api/v1/me").await.1["viewer"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    syrnykcast::rewards::grant(&h.app, vec![(person, 10)])
        .await
        .unwrap();
    // This time viewers may turn reading on in their own player.
    let picked = json!({"enabled": true, "mode": "prefix", "prefix": "%", "max_chars": 40, "reward_id": read, "viewers": "choice"});
    assert_eq!(owner.put("/api/v1/admin/tts", picked).await.0, 200);
    assert_eq!(olena.get("/api/v1/tts").await.1["viewers"], "choice");
    let (status, taken) = olena
        .post(
            &format!("/api/v1/rewards/{quiet}/redeem"),
            json!({"input": "тихо"}),
        )
        .await;
    assert_eq!(status, 200, "{taken}");
    let (status, taken) = olena
        .post(
            &format!("/api/v1/rewards/{read}/redeem"),
            json!({"input": "слава Україні"}),
        )
        .await;
    assert_eq!(status, 200, "{taken}");
    let rewarded = expect(&mut page, |frame| frame["t"] == "speak").await;
    assert_eq!(rewarded["text"], "слава Україні");
    assert_eq!(rewarded["viewers"], "choice");

    // Stopping the reading is a moderator's power, never a viewer's.
    assert_eq!(olena.post("/api/v1/mod/tts/skip", json!({})).await.0, 403);
    assert_eq!(owner.post("/api/v1/mod/tts/skip", json!({})).await.0, 200);
    expect(&mut page, |frame| frame["t"] == "speak_skip").await;

    let html = Browser::new(&h.base)
        .raw(reqwest::Method::GET, "/tts-overlay", None)
        .await
        .text()
        .await
        .unwrap();
    assert!(html.contains("/assets/tts-overlay.js"), "{html}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_orders_the_cards_under_the_stream() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let olena = Browser::new(&h.base);
    olena.oauth("/auth/start/github", "github", "olena").await;
    let shown = Browser::new(&h.base).get("/api/v1/about-order").await.1;
    let cards: Vec<String> = serde_json::from_value(shown["order"].clone()).unwrap();
    assert_eq!(cards, syrnykcast::about_order::CARDS.to_vec());

    // The QR code goes on top; a made-up card and a repeat are dropped.
    let mut moved: Vec<&str> = vec!["site_qr", "bogus"];
    moved.extend(syrnykcast::about_order::CARDS);
    let wanted = json!({ "order": moved });
    assert_eq!(
        olena
            .put("/api/v1/admin/about-order", wanted.clone())
            .await
            .0,
        403
    );
    let (status, saved) = owner.put("/api/v1/admin/about-order", wanted).await;
    assert_eq!(status, 200, "{saved}");
    let order = Browser::new(&h.base).get("/api/v1/about-order").await.1["order"].clone();
    assert_eq!(order[0], "site_qr");
    assert_eq!(order[1], "cinema");
    assert_eq!(
        order.as_array().unwrap().len(),
        syrnykcast::about_order::CARDS.len()
    );
    assert!(!order.to_string().contains("bogus"), "{order}");

    // The constructor gives panels and cards a width, a column and room above.
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["panels"] = json!([{"title": "Розклад", "text": "Щовечора"}, {"title": "Обладнання", "text": "Мікрофон"}]);
    let (status, saved) = owner.put("/api/v1/admin/settings", settings.clone()).await;
    assert_eq!(status, 200, "{saved}");
    let visitor = Browser::new(&h.base);
    let panels = visitor.get("/api/v1/channel").await.1["panels"].clone();
    assert_eq!(panels[1]["id"], "p2", "{panels}");
    let (status, saved) = owner
        .put(
            "/api/v1/admin/about-order",
            json!({
                "order": ["panel:p2", "site_qr", "panel:p9"],
                "tiles": {"panel:p2": {"width": 8, "start": 3, "above": 40}, "site_qr": {"width": 99}, "panel:p9": {"width": 6}},
            }),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    let placed = visitor.get("/api/v1/about").await.1["order"].clone();
    let wanted = json!({"panel:p2": {"width": 8, "start": 3, "above": 40}, "site_qr": {"width": 12, "start": 0, "above": 0}});
    assert_eq!(placed["tiles"], wanted);
    assert!(
        placed["order"]
            .as_array()
            .unwrap()
            .contains(&json!("panel:p2"))
    );
    // The plain list changes only the order, and a panel that is gone takes its place with it.
    let (status, saved) = owner
        .put(
            "/api/v1/admin/about-order",
            json!({"order": ["site_qr", "panel:p2"]}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["tiles"], wanted);
    settings["panels"] = json!([]);
    owner.put("/api/v1/admin/settings", settings).await;
    let placed = visitor.get("/api/v1/about-order").await.1;
    assert!(!placed.to_string().contains("panel:"), "{placed}");
}

/// FFmpeg sending a few seconds of picture and sound over RTMP, as OBS set up the old way would.
fn rtmp_broadcaster(port: u16, key: &str, seconds: u32, b_frames: bool) -> std::process::Child {
    broadcaster_to(
        &format!("rtmp://127.0.0.1:{port}/live/{key}"),
        seconds,
        b_frames,
    )
}

/// The same, to any address, `rtmps://` included.
fn broadcaster_to(address: &str, seconds: u32, b_frames: bool) -> std::process::Child {
    std::process::Command::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-re"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!("testsrc2=s=320x180:r=30:d={seconds}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=440:sample_rate=48000:d={seconds}"))
        .args(if b_frames {
            ["-c:v", "libx264", "-preset", "veryfast", "-bf", "2"]
        } else {
            [
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-tune",
                "zerolatency",
            ]
        })
        .args([
            "-g", "30", "-pix_fmt", "yuv420p", "-c:a", "aac", "-f", "flv",
        ])
        .arg(address)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_streamer_opens_the_rtmp_door_and_only_the_stream_key_goes_live() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let h = harness().await;
    let owner = owner(&h).await;
    let viewer = Browser::new(&h.base);
    let door = owner.get("/api/v1/admin/rtmp-ingest").await.1;
    assert_eq!(door["settings"]["enabled"], false);
    assert_eq!(door["status"]["phase"], "off");
    assert_eq!(viewer.get("/api/v1/admin/rtmp-ingest").await.0, 401);

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (status, refused) = owner
        .put(
            "/api/v1/admin/rtmp-ingest",
            json!({"enabled": true, "port": 80}),
        )
        .await;
    assert_eq!(status, 400);
    assert!(refused.to_string().contains("1935"), "{refused}");
    let (status, door) = owner
        .put(
            "/api/v1/admin/rtmp-ingest",
            json!({"enabled": true, "port": port}),
        )
        .await;
    assert_eq!(status, 200, "{door}");
    assert_eq!(door["status"]["phase"], "listening");

    // A wrong key never makes the site live.
    let wrong = rtmp_broadcaster(port, "guess", 2, false);
    let ended = tokio::task::spawn_blocking(move || wrong.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert!(
        !ended.status.success(),
        "FFmpeg was let in with a wrong key"
    );
    assert_eq!(viewer.get("/api/v1/status").await.1["live"], false);

    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();
    // A connection that never shows a key does not keep OBS out.
    let silent = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut right = rtmp_broadcaster(port, &key, 4, false);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while viewer.get("/api/v1/status").await.1["live"] != true {
        assert!(
            std::time::Instant::now() < deadline,
            "the site never went live"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        owner.get("/api/v1/admin/rtmp-ingest").await.1["status"]["phase"],
        "receiving"
    );
    drop(silent);
    let _ = tokio::task::spawn_blocking(move || right.wait()).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while viewer.get("/api/v1/status").await.1["live"] != false {
        assert!(
            std::time::Instant::now() < deadline,
            "still live after OBS stopped"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let door = owner.get("/api/v1/admin/rtmp-ingest").await.1;
    assert_eq!(door["status"]["phase"], "listening", "{door}");
    assert_eq!(door["status"]["b_frames"], false, "{door}");

    // Turned off during a broadcast, the broadcast ends and the port closes.
    // This one has B-frames, which OBS's x264 makes unless told otherwise: the panel says so at once.
    let mut long = rtmp_broadcaster(port, &key, 30, true);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while viewer.get("/api/v1/status").await.1["live"] != true {
        assert!(
            std::time::Instant::now() < deadline,
            "the second broadcast never started"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let door = owner.get("/api/v1/admin/rtmp-ingest").await.1;
        // The pages hear of it as well, and take another quality or the backup way.
        let told = viewer.get("/api/v1/status").await.1["layers"][0]["b_frames"] == true;
        if door["status"]["b_frames"] == true && told {
            assert_eq!(door["status"]["phase"], "receiving", "{door}");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{door}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // OBS reconnecting with the key takes over: the old connection ends, the site stays live.
    let mut second = rtmp_broadcaster(port, &key, 30, false);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while long.try_wait().unwrap().is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "the old connection was kept"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let door = owner.get("/api/v1/admin/rtmp-ingest").await.1;
        let seen = viewer.get("/api/v1/status").await.1;
        if door["status"]["b_frames"] == false
            && seen["live"] == true
            && seen["layers"][0]["b_frames"] == false
        {
            assert_eq!(door["status"]["phase"], "receiving", "{door}");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{door}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (status, door) = owner
        .put(
            "/api/v1/admin/rtmp-ingest",
            json!({"enabled": false, "port": port}),
        )
        .await;
    assert_eq!(status, 200, "{door}");
    assert_eq!(door["status"]["phase"], "off");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while viewer.get("/api/v1/status").await.1["live"] != false {
        assert!(
            std::time::Instant::now() < deadline,
            "still live after the door closed"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    let _ = second.kill();
    let _ = second.wait();
}

/// «Пробний етер»: what comes from OBS is for the owner and the editors alone. Everyone else sees a
/// site without a broadcast, and nothing is recorded, noted or announced until one press opens it.
#[tokio::test(flavor = "multi_thread")]
async fn a_rehearsal_is_seen_by_the_team_alone_until_it_is_opened_to_everyone() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let stranger = Browser::new(&h.base);
    let (editor, editor_id) = signed_in_viewer(&h, "olena").await;
    let (moderator, moderator_id) = signed_in_viewer(&h, "taras").await;
    for (id, role) in [(&editor_id, "editor"), (&moderator_id, "moderator")] {
        let path = format!("/api/v1/admin/people/{id}");
        let roles = json!({"roles": [role], "filter_exempt": false});
        assert_eq!(owner.put(&path, roles).await.0, 200);
    }
    let rehearsal = "/api/v1/admin/rehearsal";
    assert_eq!(stranger.get(rehearsal).await.0, 401);
    assert_eq!(moderator.get(rehearsal).await.0, 403);
    assert_eq!(moderator.put(rehearsal, json!({"on": true})).await.0, 403);
    assert_eq!(editor.get(rehearsal).await.1["on"], false);

    let mut settings = owner.get("/api/v1/admin/recordings").await.1["settings"].clone();
    settings["enabled"] = json!(true);
    settings["min_free_gb"] = json!(1);
    settings["buffer_seconds"] = json!(60);
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let door = json!({"enabled": true, "port": port});
    assert_eq!(owner.put("/api/v1/admin/rtmp-ingest", door).await.0, 200);
    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();

    let (status, view) = editor.put(rehearsal, json!({"on": true})).await;
    assert_eq!((status, &view["on"]), (200, &json!(true)), "{view}");
    assert!(view["off_at_ms"].is_i64(), "{view}");
    // Recording switched on during a rehearsal waits for its end too.
    assert_eq!(owner.put("/api/v1/admin/recordings", settings).await.0, 200);

    let mut obs = rtmp_broadcaster(port, &key, 60, false);
    let soon = || std::time::Instant::now() + Duration::from_secs(15);
    let deadline = soon();
    loop {
        let view = owner.get(rehearsal).await.1;
        let status = &view["status"];
        if status["audio_kbps"] != 0 && status["layers"][0]["height"] == 180 {
            assert_eq!(status["live"], true, "{view}");
            assert_eq!(view["off_at_ms"], Value::Null, "{view}");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{view}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // OBS sends for seconds, and nobody outside the team learns of it.
    tokio::time::sleep(Duration::from_secs(2)).await;
    for person in [&stranger, &moderator] {
        let status = person.get("/api/v1/status").await.1;
        assert_eq!(status["live"], false, "{status}");
        assert_eq!(status["returning"], false, "{status}");
        assert_eq!(status["live_since_ms"], Value::Null, "{status}");
        assert_eq!(status["layers"], json!([]), "{status}");
        assert_eq!(status["audio_kbps"], 0, "{status}");
        assert_eq!(status["viewers"], 0, "{status}");
    }
    let page = stranger.raw(reqwest::Method::GET, "/", None).await;
    let page = page.text().await.unwrap();
    assert!(!page.contains("/frame.jpg"), "{page}");
    let picture = stranger.raw(reqwest::Method::GET, "/frame.jpg", None).await;
    assert_ne!(picture.status(), 200);
    let offer = |person: &Browser| {
        person
            .client
            .post(format!("{}/whep", h.base))
            .header("Origin", &person.origin)
            .header("Cookie", person.cookie_header())
            .header("Content-Type", "application/sdp")
            .body("v=0")
            .send()
    };
    assert_eq!(offer(&stranger).await.unwrap().status(), 404);
    assert_eq!(offer(&moderator).await.unwrap().status(), 404);
    // The team is let in as far as its offer, which here is no real one.
    assert_eq!(offer(&editor).await.unwrap().status(), 400);
    assert_eq!(offer(&owner).await.unwrap().status(), 400);
    let kept = || async {
        h.app
            .db
            .run(|db| {
                db.query_row(
                    "SELECT (SELECT COUNT(*) FROM streams), (SELECT COUNT(*) FROM recordings)",
                    [],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
                )
            })
            .await
            .unwrap()
    };
    assert_eq!(kept().await, (0, 0));
    let rewind = stranger.get("/api/v1/rewind").await.1;
    assert!(!rewind.to_string().contains(".m4s"), "{rewind}");

    // One press, and it is an ordinary broadcast that begins now.
    let before = syrnyk_bridge::now_ms();
    let (status, view) = owner.put(rehearsal, json!({"on": false})).await;
    assert_eq!((status, &view["on"]), (200, &json!(false)), "{view}");
    let deadline = soon();
    let status = loop {
        let status = stranger.get("/api/v1/status").await.1;
        if status["live"] == true && kept().await.0 == 1 {
            break status;
        }
        assert!(std::time::Instant::now() < deadline, "{status}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(
        status["live_since_ms"].as_i64().unwrap() >= before,
        "the rehearsal is not part of the broadcast: {status}"
    );
    assert_eq!(offer(&stranger).await.unwrap().status(), 400);
    // The recording begins on its own, in the middle of what OBS sends.
    let deadline = soon();
    loop {
        let rewind = stranger.get("/api/v1/rewind").await.1;
        if rewind.to_string().contains(".m4s") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{rewind}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // While viewers watch, nobody hides the broadcast from them.
    let (status, refused) = owner.put(rehearsal, json!({"on": true})).await;
    assert_eq!(status, 400, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("Етер уже йде"),
        "{refused}"
    );
    assert_eq!(stranger.get("/api/v1/status").await.1["live"], true);
    let _ = obs.kill();
    let _ = obs.wait();
}

/// What OBS offers over WHIP: H.264 and Opus, sent only.
const OBS_OFFER: &str = "v=0\r\n\
    o=rtc 1 0 IN IP4 127.0.0.1\r\n\
    s=-\r\n\
    t=0 0\r\n\
    a=group:BUNDLE 0 1\r\n\
    a=msid-semantic:WMS *\r\n\
    a=setup:actpass\r\n\
    a=ice-ufrag:abcd\r\n\
    a=ice-pwd:abcdefghijklmnopqrstuv\r\n\
    a=ice-options:trickle\r\n\
    a=fingerprint:sha-256 \
    00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF\r\n\
    m=audio 9 UDP/TLS/RTP/SAVPF 111\r\n\
    c=IN IP4 0.0.0.0\r\n\
    a=mid:0\r\n\
    a=sendonly\r\n\
    a=ssrc:11 cname:obs\r\n\
    a=rtcp-mux\r\n\
    a=rtpmap:111 opus/48000/2\r\n\
    a=fmtp:111 minptime=10;useinbandfec=1;stereo=1;sprop-stereo=1\r\n\
    m=video 9 UDP/TLS/RTP/SAVPF 96\r\n\
    c=IN IP4 0.0.0.0\r\n\
    a=mid:1\r\n\
    a=sendonly\r\n\
    a=ssrc:12 cname:obs\r\n\
    a=rtcp-mux\r\n\
    a=rtpmap:96 H264/90000\r\n\
    a=rtcp-fb:96 nack\r\n\
    a=rtcp-fb:96 nack pli\r\n\
    a=fmtp:96 profile-level-id=42e01f;packetization-mode=1;level-asymmetry-allowed=1\r\n";

/// OBS says only that it did not connect; the team reads why in the studio, and nobody else does.
#[tokio::test(flavor = "multi_thread")]
async fn the_team_learns_why_obs_did_not_come_on_air() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let (viewer, _) = signed_in_viewer(&h, "olena").await;
    let mut studio = owner.socket().await;
    let mut watching = viewer.socket().await;
    let client = reqwest::Client::new();
    let whip = async |key: &str| {
        client
            .post(format!("{}/whip", h.base))
            .bearer_auth(key)
            .header("Content-Type", "application/sdp")
            .body(OBS_OFFER)
            .send()
            .await
            .unwrap()
            .status()
            .as_u16()
    };
    let told = |frame: &Value| frame["t"] == "obs_door";

    // Without any key it is a program that looks around, not OBS.
    let looked = client.post(format!("{}/whip", h.base)).send().await;
    assert_eq!(looked.unwrap().status(), 401);
    assert_eq!(whip("another").await, 401);
    let trouble = expect(&mut studio, told).await["trouble"].clone();
    assert_eq!(trouble["why"], "key", "{trouble}");
    assert!(trouble["at"].as_i64().unwrap() > 0, "{trouble}");
    // OBS goes on trying: that is the same trouble, and the next to open the studio reads it too.
    assert_eq!(whip("another").await, 401);
    let mut second = owner.socket().await;
    assert_eq!(expect(&mut second, told).await["trouble"], trouble);

    // The right key, and not one packet of the video comes.
    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(whip(&key).await, 201);
    let trouble = expect(&mut studio, told).await["trouble"].clone();
    assert_eq!(trouble["why"], "port", "{trouble}");
    assert_eq!(trouble["port"], h.app.config.media.udp_bind.port());
    // A stranger with a wrong key does not take this advice away.
    assert_eq!(whip("another").await, 401);
    let mut third = owner.socket().await;
    assert_eq!(expect(&mut third, told).await["trouble"], trouble);

    // Everything above passed by the viewer before this message did.
    let mut marker = owner.socket().await;
    say(&mut marker, "скоро почнемо", None).await;
    let frame = expect(&mut watching, |frame| {
        frame["t"] == "message" || frame["t"] == "obs_door"
    });
    assert_eq!(frame.await["t"], "message", "viewers are not told");
}

/// A rehearsal survives a restart of the server, but one everybody forgot does not hide the next
/// broadcast.
#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_rehearsal_ends_by_itself() {
    use syrnykcast::rehearsal;
    let h = harness().await;
    let hour = 60 * 60 * 1000;
    let now = syrnyk_bridge::now_ms();
    for (hours, on) in [(11, true), (13, false)] {
        let stored = json!({"on": true, "seen_ms": now - hours * hour});
        h.app.save_setting("rehearsal", &stored).await.unwrap();
        rehearsal::load(&h.app).await.unwrap();
        assert_eq!(h.app.rehearsal.is_on(), on, "{hours} hours without OBS");
    }
    let stored: Value = h.app.load_setting("rehearsal").await.unwrap().unwrap();
    assert_eq!(stored["on"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_connections_close_cleanly_and_the_home_network_is_not_limited() {
    // The per-address limit is a unit test in http/chat.rs; here the server is reached from this
    // computer, as behind a local proxy the configuration does not name, so more than one stranger
    // may keep open must still work, and every closed tab gives its place back.
    let h = harness().await;
    let owner = owner(&h).await;
    let mut open = Vec::new();
    for _ in 0..45 {
        open.push(owner.socket().await);
    }
    for mut socket in open {
        socket.close(None).await.unwrap();
    }
    let mut left = usize::MAX;
    for _ in 0..50 {
        left = h.app.chat_sockets.lock().unwrap().0;
        if left == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(left, 0, "closed chat connections kept their places");
}

#[tokio::test(flavor = "multi_thread")]
async fn large_uploads_from_strangers_are_refused_before_their_body_arrives() {
    // Every upload route takes up to 64 MiB. A stranger who announces such a body and sends only
    // its first bytes must be turned away at once, not kept until the whole body is in memory.
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let h = harness().await;
    let host = h.base.trim_start_matches("http://").to_owned();
    for path in [
        "/api/v1/admin/alerts/image",
        "/api/v1/admin/alerts/font",
        "/api/v1/me/packs/x/items/y",
        "/api/v1/admin/emotes/kitty",
        "/api/v1/admin/stickers/kitty",
        "/api/v1/admin/game-cover",
    ] {
        let mut stream = tokio::net::TcpStream::connect(&host).await.unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
            60 * 1024 * 1024
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(&[0_u8; 1024]).await.unwrap();
        let mut answer = vec![0_u8; 64];
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut answer))
            .await
            .unwrap_or_else(|_| panic!("{path} waited for the whole body of a stranger"))
            .unwrap();
        let line = String::from_utf8_lossy(&answer[..read]).into_owned();
        assert!(
            line.starts_with("HTTP/1.1 401") || line.starts_with("HTTP/1.1 403"),
            "{path}: {line}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_socket_announcing_a_huge_frame_is_closed_at_once() {
    // A frame is read whole before the message limit is looked at, so the frame limit must be as
    // small: otherwise every chat socket could make the server hold 16 MiB.
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let h = harness().await;
    let viewer = Browser::new(&h.base);
    let mut socket = viewer.socket().await;
    let tokio_tungstenite::MaybeTlsStream::Plain(stream) = socket.get_mut() else {
        panic!("a plain connection was expected");
    };
    let mut header = vec![0x81_u8, 0xFF];
    header.extend_from_slice(&(10_u64 * 1024 * 1024).to_be_bytes());
    header.extend_from_slice(&[1, 2, 3, 4]);
    header.extend_from_slice(&[0_u8; 512]);
    stream.write_all(&header).await.unwrap();
    let mut rest = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut rest)).await;
    assert!(closed.is_ok(), "the server kept waiting for a 10 MiB frame");
}

/// Owner's decision of 25 December 2026: the streamer may show the stream to signed-in people only.
/// Then no road to its picture is open without a sign-in: WebRTC, the fallback through the site,
/// rewinding, a clip of the live stream, recordings and kept clips.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_for_signed_in_people_has_no_open_road() {
    let h = harness().await;
    let owner = owner(&h).await;
    let stranger = Browser::new(&h.base);
    let roads = [
        (reqwest::Method::POST, "/whep"),
        (reqwest::Method::GET, "/api/v1/rewind"),
        (reqwest::Method::GET, "/api/v1/rewind/buffer/init.mp4"),
        (reqwest::Method::GET, "/api/v1/rewind/window/live.m3u8"),
        (reqwest::Method::GET, "/api/v1/rewind/parts/0"),
        (reqwest::Method::POST, "/api/v1/rewind/clip"),
        (reqwest::Method::GET, "/api/v1/recordings"),
        (reqwest::Method::GET, "/api/v1/recordings/1/parts"),
        (reqwest::Method::GET, "/api/v1/recordings/1/parts/0"),
        (reqwest::Method::GET, "/api/v1/kept-clips"),
        (reqwest::Method::GET, "/api/v1/kept-clips/1/video"),
        (reqwest::Method::GET, "/api/v1/kept-clips/1/frame"),
    ];
    // Off by default: the roads answer strangers as before.
    for (method, path) in &roads {
        let status = stranger.raw(method.clone(), path, None).await.status();
        assert_ne!(status, 401, "{method} {path}");
    }
    // A guest who opened the stream while everybody could.
    let opened = stranger
        .client
        .post(format!("{}/whep", h.base))
        .header("Origin", &stranger.origin)
        .header("Content-Type", "application/sdp")
        .body(WATCH_OFFER)
        .send()
        .await
        .unwrap();
    assert_eq!(opened.status(), 201);
    assert_eq!(h.app.media.sessions().await.unwrap().len(), 1);
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    assert_eq!(settings["members_only_stream"], false);
    // Other settings leave the players alone.
    let same = owner.put("/api/v1/admin/settings", settings.clone()).await;
    assert_eq!(same.0, 200);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(h.app.media.sessions().await.unwrap().len(), 1);
    settings["members_only_stream"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !h.app.media.sessions().await.unwrap().is_empty() {
        assert!(
            std::time::Instant::now() < deadline,
            "the guest still watches"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    for (method, path) in &roads {
        let response = stranger.raw(method.clone(), path, None).await;
        assert_eq!(response.status(), 401, "{method} {path}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["code"], "sign_in_to_watch", "{method} {path}");
        let status = owner.raw(method.clone(), path, None).await.status();
        assert_ne!(status, 401, "signed in: {method} {path}");
    }
    // The chat and the page itself stay open.
    assert_eq!(stranger.get("/api/v1/chat/limits").await.0, 200);
    assert_eq!(
        stranger.raw(reqwest::Method::GET, "/", None).await.status(),
        200
    );
}

/// Owner's decision of 25 December 2026: RTMPS beside RTMP. Without the site's certificate the
/// door says what is missing; with it, OBS sending over TLS makes the site live.
#[tokio::test(flavor = "multi_thread")]
async fn the_rtmps_door_needs_the_certificate_and_then_takes_the_broadcast() {
    let have = |program: &str, arg: &str| {
        std::process::Command::new(program)
            .arg(arg)
            .output()
            .is_ok()
    };
    if !have("ffmpeg", "-version") || !have("openssl", "version") {
        eprintln!("no FFmpeg or OpenSSL here; skipped");
        return;
    }
    let h = harness().await;
    let owner = owner(&h).await;
    let viewer = Browser::new(&h.base);
    let free_port = || {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    };
    let (plain, tls) = (free_port(), free_port());
    let (status, door) = owner
        .put(
            "/api/v1/admin/rtmp-ingest",
            json!({"enabled": true, "port": plain, "tls": true, "tls_port": plain}),
        )
        .await;
    assert_eq!(status, 400, "{door}");
    let (status, door) = owner
        .put(
            "/api/v1/admin/rtmp-ingest",
            json!({"enabled": false, "port": plain, "tls": true, "tls_port": tls}),
        )
        .await;
    assert_eq!(status, 200, "{door}");
    assert_eq!(door["tls_status"]["phase"], "failed", "{door}");
    assert!(
        door["tls_status"]["detail"]
            .as_str()
            .unwrap()
            .contains("fullchain.pem"),
        "{door}"
    );

    let folder = h.data_dir.join("rtmps");
    std::fs::create_dir_all(&folder).unwrap();
    let made = std::process::Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
        ])
        .args(["-days", "1", "-subj", "/CN=localhost"])
        .arg("-keyout")
        .arg(folder.join("privkey.pem"))
        .arg("-out")
        .arg(folder.join("fullchain.pem"))
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let (status, door) = owner
        .put(
            "/api/v1/admin/rtmp-ingest",
            json!({"enabled": false, "port": plain, "tls": true, "tls_port": tls}),
        )
        .await;
    assert_eq!(status, 200, "{door}");
    assert_eq!(door["tls_status"]["phase"], "listening", "{door}");
    assert_eq!(door["status"]["phase"], "off", "{door}");
    assert!(std::net::TcpStream::connect(("127.0.0.1", plain)).is_err());

    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut obs = broadcaster_to(&format!("rtmps://127.0.0.1:{tls}/live/{key}"), 6, false);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while viewer.get("/api/v1/status").await.1["live"] != true {
        assert!(
            std::time::Instant::now() < deadline,
            "the site never went live over RTMPS"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        owner.get("/api/v1/admin/rtmp-ingest").await.1["tls_status"]["phase"],
        "receiving"
    );
    let _ = obs.kill();
    let _ = obs.wait();
}

/// Owner's decision of 25 December 2026: what a Ko-fi or Buy Me a Coffee payment gives is the
/// streamer's to set. A matched membership level gives a month of the site's tier to the viewer
/// whose code stands in the message, once however often the service repeats it; another payment
/// tops up the wallet at the streamer's rate.
#[tokio::test(flavor = "multi_thread")]
async fn kofi_payments_give_what_the_streamer_set_to_the_viewer_with_the_code() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let mut settings = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    settings["enabled"] = json!(true);
    assert_eq!(
        owner.put("/api/v1/admin/subscriptions", settings).await.0,
        200
    );
    let token = "11111111-2222-3333-4444-555555555555";
    assert_eq!(
        owner
            .put("/api/v1/admin/kofi", json!({"token": token}))
            .await
            .0,
        200
    );

    // Off until set: a rate of zero or an unknown tier is refused.
    let (status, refused) = owner
        .put(
            "/api/v1/admin/foreign-support",
            json!({"rates": [{"currency": "USD", "hryvnias": 0}]}),
        )
        .await;
    assert_eq!(status, 400, "{refused}");
    let (status, refused) = owner
        .put(
            "/api/v1/admin/foreign-support",
            json!({"kofi_tiers": [{"name": "Сирник", "tier": 99}]}),
        )
        .await;
    assert_eq!(status, 400, "{refused}");
    let stranger = Browser::new(&h.base);
    assert_eq!(stranger.get("/api/v1/admin/foreign-support").await.0, 401);
    let (status, saved) = owner
        .put(
            "/api/v1/admin/foreign-support",
            json!({"rates": [{"currency": "usd", "hryvnias": 40}], "kofi_tiers": [{"name": " Сирник ", "tier": 1}]}),
        )
        .await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["settings"]["rates"][0]["currency"], "USD");

    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let code = viewer.get("/api/v1/me/subscription").await.1["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let kofi = reqwest::Client::new();
    let webhook = format!("{}/api/v1/kofi/webhook", h.base);
    let send = |id: &str, kind: &str, amount: &str, tier: Option<&str>, public: bool| {
        let payment = json!({
            "verification_token": token, "message_id": id, "type": kind, "is_public": public,
            "from_name": "Olena", "message": format!("Дякую! {code}"), "amount": amount,
            "currency": "USD", "tier_name": tier,
        });
        kofi.post(&webhook)
            .form(&[("data", payment.to_string())])
            .send()
    };

    // A private donation with the code: 3 dollars at 40 hryvnias top up the wallet.
    assert_eq!(
        send("p1", "Donation", "3.00", None, false)
            .await
            .unwrap()
            .status(),
        200
    );
    let balance = || async { viewer.get("/api/v1/me/subscription").await.1["balance"].clone() };
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while balance().await != json!(120) {
        assert!(std::time::Instant::now() < deadline, "{}", balance().await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Sent again by Ko-fi, it counts once.
    assert_eq!(
        send("p1", "Donation", "3.00", None, false)
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(balance().await, json!(120));

    // A membership payment of the matched level gives tier 1 for a month, also only once.
    for _ in 0..2 {
        assert_eq!(
            send("m1", "Subscription", "5.00", Some("сирник"), true)
                .await
                .unwrap()
                .status(),
            200
        );
    }
    let mine = viewer.get("/api/v1/me/subscription").await.1;
    assert_eq!(mine["status"]["tier"], 1, "{mine}");
    assert_eq!(mine["status"]["months"], 1, "{mine}");
    assert_eq!(
        mine["balance"], 120,
        "a matched level gives the tier, not a top-up"
    );
    // An unmatched level tops up the wallet instead.
    assert_eq!(
        send("m2", "Subscription", "1.00", Some("Інший"), true)
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(balance().await, json!(160));
}

#[tokio::test]
async fn a_membership_month_keeps_the_tier_of_time_paid_before() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let mut settings = owner.get("/api/v1/admin/subscriptions").await.1["settings"].clone();
    settings["enabled"] = json!(true);
    assert_eq!(
        owner.put("/api/v1/admin/subscriptions", settings).await.0,
        200
    );
    let token = "11111111-2222-3333-4444-555555555555";
    assert_eq!(
        owner
            .put("/api/v1/admin/kofi", json!({"token": token}))
            .await
            .0,
        200
    );
    let levels = json!({"kofi_tiers": [{"name": "Big", "tier": 3}, {"name": "Small", "tier": 1}]});
    assert_eq!(
        owner.put("/api/v1/admin/foreign-support", levels).await.0,
        200
    );
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let person = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let code = viewer.get("/api/v1/me/subscription").await.1["code"].clone();
    let grant = json!({"person_id": person, "tier": 1, "months": 12});
    let (status, given) = owner.post("/api/v1/admin/subscriptions/grant", grant).await;
    assert_eq!(status, 200, "{given}");
    let day = 24 * 3600 * 1000;
    let left = |ends: &Value| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let days = (ends.as_i64().unwrap() - i64::try_from(now).unwrap()) as f64 / day as f64;
        days.round() as i64
    };
    let send = |id: &str, tier: &str, message: &str, email: &str| {
        let payment = json!({"verification_token": token, "message_id": id, "type": "Subscription",
            "is_public": true, "from_name": "Olena", "message": message, "amount": "5.00",
            "currency": "USD", "tier_name": tier, "email": email});
        reqwest::Client::new()
            .post(format!("{}/api/v1/kofi/webhook", h.base))
            .form(&[("data", payment.to_string())])
            .send()
    };
    let status = || async { viewer.get("/api/v1/me/subscription").await.1["status"].clone() };

    // One month of the big tier: it runs now, and the year of the small one follows it.
    let words = format!("Дякую! {}", code.as_str().unwrap());
    let sent = send("a1", "Big", &words, "olena@example.com").await;
    assert_eq!(sent.unwrap().status(), 200);
    let now = status().await;
    assert_eq!(now["tier"], 3, "{now}");
    assert_eq!(left(&now["expires_at"]), 30, "{now}");
    assert_eq!(now["later"][0]["tier"], 1, "{now}");
    assert_eq!(left(&now["later"][0]["expires_at"]), 390, "{now}");
    assert_eq!(now["months"], 13, "{now}");

    // A month of the small one waits its turn too; the renewal of the big one comes without the
    // code and is known by the payer's address, whatever its letter case.
    let sent = send("a2", "Small", &words, "olena@example.com").await;
    assert_eq!(sent.unwrap().status(), 200);
    let sent = send("a3", "Big", "", "Olena@Example.com").await;
    assert_eq!(sent.unwrap().status(), 200);
    let now = status().await;
    assert_eq!(now["tier"], 3, "{now}");
    assert_eq!(left(&now["expires_at"]), 60, "{now}");
    assert_eq!(left(&now["later"][0]["expires_at"]), 450, "{now}");
    // Somebody else's payment without a code gives nothing.
    let sent = send("a4", "Big", "", "taras@example.com").await;
    assert_eq!(sent.unwrap().status(), 200);
    assert_eq!(left(&status().await["expires_at"]), 60);

    // Buy Me a Coffee tells of every paid period of a membership, also only the first with a code.
    let secret = "whsec_test_test_test";
    let bmc = json!({"token": secret});
    assert_eq!(owner.put("/api/v1/admin/buy-me-a-coffee", bmc).await.0, 200);
    let levels = json!({"kofi_tiers": [], "bmc_tiers": [{"name": "Big", "tier": 3}]});
    let (saved, answer) = owner.put("/api/v1/admin/foreign-support", levels).await;
    assert_eq!(saved, 200, "{answer}");
    let period = |kind: &str, start: i64, note: &str| {
        let body = json!({"type": kind, "live_mode": true, "data": {
            "id": 7, "status": "active", "supporter_name": "Olena",
            "supporter_email": "olena@example.com", "support_note": note, "amount": 5,
            "currency": "USD", "membership_level_name": "Big", "duration_type": "month",
            "current_period_start": start, "current_period_end": start + 2_592_000}})
        .to_string();
        let signature =
            syrnykcast::crypto::hmac_sha256_hex(secret.as_bytes(), body.as_bytes()).unwrap();
        reqwest::Client::new()
            .post(format!("{}/api/v1/buy-me-a-coffee/webhook", h.base))
            .header("X-Signature-Sha256", signature)
            .body(body)
            .send()
    };
    for (kind, start, note) in [
        ("membership.started", 1_798_000_000, words.as_str()),
        ("membership.updated", 1_798_000_000, ""),
        ("membership.updated", 1_800_592_000, ""),
        ("membership.updated", 1_800_592_000, ""),
    ] {
        assert_eq!(period(kind, start, note).await.unwrap().status(), 200);
    }
    assert_eq!(left(&status().await["expires_at"]), 120, "two paid periods");

    // The big tier runs out: the small one goes on from that moment without a gap.
    h.app
        .db
        .run(|db| {
            db.execute(
                "UPDATE subscriptions SET expires_at = expires_at - 121 * 86400000",
                [],
            )
        })
        .await
        .unwrap();
    let now = status().await;
    assert_eq!(now["tier"], 1, "{now}");
    assert_eq!(left(&now["expires_at"]), 450 + 60 - 121, "{now}");
    assert_eq!(now["later"], json!([]), "{now}");
    assert_eq!(now["months"], 17, "{now}");
}

/// How many files the picture store holds.
async fn stored_pictures(app: &syrnykcast::app::App) -> i64 {
    app.db
        .run(|db| db.query_row("SELECT COUNT(*) FROM avatars", [], |row| row.get(0)))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn pictures_nothing_shows_leave_the_store_and_waiting_ones_stay_hidden() {
    use syrnykcast::avatars::{UNUSED_FOR_MS, forget_unused};
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let guest = Browser::new(&h.base);
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["free_site"] = json!(true);
    assert_eq!(
        owner
            .put("/api/v1/admin/settings", settings.clone())
            .await
            .0,
        200
    );
    let before = stored_pictures(&h.app).await;
    let pack = async |name: &str| {
        let body = json!({"name": name, "kind": "stickers"});
        let (status, made) = viewer.post("/api/v1/me/packs", body).await;
        assert_eq!(status, 200, "{made}");
        made["id"].as_str().unwrap().to_owned()
    };
    let (cats, dogs) = (pack("Котики").await, pack("Песики").await);
    let upload = async |pack: &str, name: &str, side: u32| {
        let answer = viewer
            .client
            .post(format!(
                "{}/api/v1/me/packs/{pack}/items/{name}?mode=manual",
                h.base
            ))
            .header("Origin", &h.base)
            .header("Cookie", viewer.cookie_header())
            .body(png_file(side, side))
            .send()
            .await
            .unwrap();
        let status = answer.status().as_u16();
        let body: Value = answer.json().await.unwrap();
        (status, body)
    };
    let remove = async |pack: &str, name: &str| {
        let path = format!("/api/v1/me/packs/{pack}/items/{name}");
        let answer = viewer.raw(reqwest::Method::DELETE, &path, None).await;
        assert_eq!(answer.status(), 200);
    };
    let sees = async |who: &Browser, hash: &str| {
        let path = format!("/avatars/{hash}");
        who.raw(reqwest::Method::GET, &path, None)
            .await
            .status()
            .as_u16()
    };
    let sweep = async |all: bool| {
        forget_unused(&h.app, syrnyk_bridge::now_ms(), all)
            .await
            .unwrap()
    };

    // Uploaded and deleted, or replaced by another one: nothing of it stays.
    for side in 1..=8 {
        assert_eq!(upload(&cats, "pic", side).await.0, 200);
        if side % 2 == 0 {
            remove(&cats, "pic").await;
        }
    }
    assert_eq!(stored_pictures(&h.app).await, before + 8);
    assert_eq!(sweep(false).await, 8);
    assert_eq!(stored_pictures(&h.app).await, before);

    // The same picture in two packs stays while one of them has it.
    let (_, kept) = upload(&cats, "kit", 20).await;
    let kept = kept["hash"].as_str().unwrap().to_owned();
    assert_eq!(upload(&dogs, "kit", 20).await.0, 200);
    remove(&cats, "kit").await;
    assert_eq!(sweep(false).await, 0);

    // Without the nudity filter it waits for the owner: only the author and the staff see it.
    assert_eq!(sees(&guest, &kept).await, 404);
    assert_eq!(sees(&viewer, &kept).await, 200);
    assert_eq!(sees(&owner, &kept).await, 200);
    let decision = json!({"pack_id": dogs, "name": "kit", "show": true});
    assert_eq!(
        owner.post("/api/v1/admin/packs/decide", decision).await.0,
        200
    );
    assert_eq!(sees(&guest, &kept).await, 200);

    // A sticker the chat showed is still there after its pack is gone.
    let sticker = json!({"name": "kit", "pack": dogs});
    let (status, sent) = viewer.post("/api/v1/me/stickers", sticker).await;
    assert_eq!(status, 200, "{sent}");
    let path = format!("/api/v1/me/packs/{dogs}");
    let gone = viewer.raw(reqwest::Method::DELETE, &path, None).await;
    assert_eq!(gone.status(), 200);
    assert_eq!(sweep(false).await, 0);
    assert_eq!(sees(&guest, &kept).await, 200);

    // Files uploaded for a form nobody saved go after a few days; what the settings, emoji and
    // people use stays, however old it is.
    let banner = "ab".repeat(32);
    settings["channel_banner"] = json!(banner);
    let loose = "cd".repeat(32);
    let old = syrnyk_bridge::now_ms() - UNUSED_FOR_MS - 1;
    let (used, unused) = (banner.clone(), loose.clone());
    h.app
        .db
        .run(move |db| {
            for hash in [&used, &unused] {
                db.execute(
                    "INSERT INTO avatars (hash, mime, data, created_at) VALUES (?1, 'image/png', x'00', ?2)",
                    (hash, old),
                )?;
            }
            db.execute("UPDATE avatars SET created_at = ?1", [old])
        })
        .await
        .unwrap();
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    assert_eq!(sweep(true).await, 1);
    assert_eq!(sees(&guest, &banner).await, 200);
    assert_eq!(sees(&guest, &loose).await, 404);
    assert_eq!(sees(&guest, &kept).await, 200);

    // A full pack is refused before the picture is stored, and a day has its own limit.
    let limits = json!({"enabled": true, "review": false, "limits": {"stickers": 1, "emoji": 1, "megabytes": 1, "library": 1, "saved": 1}});
    let (status, saved) = owner.put("/api/v1/admin/packs", limits).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(upload(&cats, "one", 30).await.0, 200);
    let held = stored_pictures(&h.app).await;
    assert_eq!(upload(&cats, "two", 31).await.0, 400);
    assert_eq!(stored_pictures(&h.app).await, held);
    let id = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    syrnykcast::packs::count_today(&h.app, id.as_str().unwrap(), 2 * 1024 * 1024);
    let (status, refused) = upload(&cats, "one", 32).await;
    assert_eq!(status, 400);
    assert!(
        refused["error"].as_str().unwrap().contains("Сьогодні"),
        "{refused}"
    );
    assert_eq!(stored_pictures(&h.app).await, held);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_obs_connection_goes_on_as_the_same_broadcast() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let h = harness().await;
    let owner = owner(&h).await;
    let hook = json!({"name": "x", "format": "discord", "url": format!("{}/hook", h.mock_base),
        "events": ["stream_started", "stream_ended"], "allow_private": true});
    assert_eq!(owner.post("/api/v1/admin/webhooks", hook).await.0, 200);
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let door = json!({"enabled": true, "port": port, "tls": false, "tls_port": port + 1});
    let (status, door) = owner.put("/api/v1/admin/rtmp-ingest", door).await;
    assert_eq!(status, 200, "{door}");
    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();
    let until = async |live: bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let status = owner.get("/api/v1/status").await.1;
            if status["live"] == live {
                return status;
            }
            assert!(std::time::Instant::now() < deadline, "{status}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let streams = async || {
        h.app
            .db
            .run(|db| {
                db.query_row(
                    "SELECT COUNT(*), SUM(ended_at IS NULL) FROM streams",
                    [],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
                )
            })
            .await
            .unwrap()
    };
    let hooks = || h.mock.lock().unwrap().webhook_bodies.len();
    let go_live = || broadcaster_to(&format!("rtmp://127.0.0.1:{port}/live/{key}"), 60, false);

    let mut obs = go_live();
    let since = until(true).await["live_since_ms"].as_i64().unwrap();
    // The connection breaks twice; OBS returns both times.
    for _ in 0..2 {
        obs.kill().unwrap();
        obs.wait().unwrap();
        let status = until(false).await;
        assert_eq!(status["returning"], true, "{status}");
        obs = go_live();
        let status = until(true).await;
        assert_eq!(status["returning"], false, "{status}");
        // The relay and the record take their clocks a moment apart.
        let now_since = status["live_since_ms"].as_i64().unwrap();
        assert!((now_since - since).abs() < 1_000, "{since} {now_since}");
    }
    assert_eq!(streams().await, (1, 1));
    assert_eq!(hooks(), 1);

    // «Stop» in the streaming program ends the broadcast at once, without waiting.
    let stopped = std::process::Command::new("kill")
        .args(["-INT", &obs.id().to_string()])
        .status()
        .unwrap();
    assert!(stopped.success());
    obs.wait().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while streams().await != (1, 0) || hooks() != 2 {
        assert!(std::time::Instant::now() < deadline, "still open");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let status = owner.get("/api/v1/status").await.1;
    assert_eq!(
        (status["live"].clone(), status["returning"].clone()),
        (json!(false), json!(false))
    );

    // The Studio offers the title of that broadcast again, once, and only to those who run streams.
    let recent = owner.get("/api/v1/admin/stream/recent").await.1;
    assert_eq!(
        recent["streams"],
        json!([{"title": status["title"], "game": "", "game_url": ""}])
    );
    let stranger = Browser::new(&h.base);
    assert_eq!(stranger.get("/api/v1/admin/stream/recent").await.0, 401);

    // With no wait chosen every break is an end, as before.
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["reconnect_minutes"] = json!(0);
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);
    let mut obs = go_live();
    until(true).await;
    obs.kill().unwrap();
    obs.wait().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while streams().await != (2, 0) {
        assert!(std::time::Instant::now() < deadline, "still open");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_game_and_a_marked_moment_become_chapters_of_the_recording() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("no FFmpeg here; skipped");
        return;
    }
    let h = harness().await;
    let owner = owner(&h).await;
    let marker = "/api/v1/mod/marker";
    let play = async |game: &str| {
        let body =
            json!({"title": "Етер", "game": game, "game_url": "", "game_description": "Гра"});
        let (status, answer) = owner.put("/api/v1/admin/stream", body).await;
        assert_eq!(status, 200, "{answer}");
    };
    let mut chat = owner.socket().await;
    let mut say = async |text: &str| {
        let frame = json!({"t": "send", "text": text}).to_string();
        chat.send(Message::Text(frame.into())).await.unwrap();
        expect(&mut chat, |frame| {
            frame["t"] == "notice" || frame["t"] == "error"
        })
        .await["t"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    play("Hitman").await;
    // Nothing is on the air: there is nothing to mark.
    assert_eq!(owner.post(marker, json!({"name": "рано"})).await.0, 400);
    assert_eq!(say("/marker рано").await, "error");

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let door = json!({"enabled": true, "port": port, "tls": false, "tls_port": port + 1});
    let door = owner.put("/api/v1/admin/rtmp-ingest", door).await;
    assert_eq!(door.0, 200, "{door:?}");
    let key = owner.get("/api/v1/admin/overview").await.1["stream_key"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut obs = broadcaster_to(&format!("rtmp://127.0.0.1:{port}/live/{key}"), 60, false);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let since = loop {
        let status = owner.get("/api/v1/status").await.1;
        if status["live"] == true {
            break status["live_since_ms"].as_i64().unwrap();
        }
        assert!(std::time::Instant::now() < deadline, "{status}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // Broadcasts are not recorded: a mark would never be seen.
    assert_eq!(say("/marker марно").await, "error");
    let mut chosen = owner.get("/api/v1/admin/recordings").await.1["settings"].clone();
    chosen["enabled"] = json!(true);
    assert_eq!(owner.put("/api/v1/admin/recordings", chosen).await.0, 200);

    // A recording that began ten minutes ago, so the marks fall into its middle.
    let started = since - 600_000;
    let folder = h
        .app
        .config
        .data_dir
        .join("recordings")
        .join(started.to_string());
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("parts.csv"), "part-00000.mp4,0,900\n").unwrap();
    std::fs::write(folder.join("part-00000.mp4"), "x").unwrap();
    h.app
        .db
        .run(move |db| {
            db.execute(
                "INSERT INTO recordings (id, file, title, started_at, duration_ms, bytes, keep)
                 VALUES (900, ?1, 'Етер', ?2, 0, 10, 1)",
                rusqlite::params![started.to_string(), started],
            )
        })
        .await
        .unwrap();
    let visitor = Browser::new(&h.base);
    let chapters = async || {
        let answer = visitor.get("/api/v1/recordings/900/parts").await.1;
        let chapters = answer["chapters"].as_array().unwrap().clone();
        for chapter in &chapters {
            let at = chapter["at"].as_f64().unwrap();
            assert!((590.0..=640.0).contains(&at), "{answer}");
        }
        chapters
            .iter()
            .map(|chapter| {
                let name = chapter["name"].as_str().unwrap().to_owned();
                (chapter["game"] == true, name)
            })
            .collect::<Vec<_>>()
    };
    let game = |name: &str| (true, name.to_owned());
    let moment = |name: &str| (false, name.to_owned());
    assert_eq!(chapters().await, [game("Hitman")]);
    // Saving the same game again changes nothing, another one begins a chapter.
    play("Hitman").await;
    play("Stalker").await;
    assert_eq!(chapters().await, [game("Hitman"), game("Stalker")]);

    assert_eq!(say("/marker перша   перемога").await, "notice");
    let (status, slip) = owner.post(marker, json!({"name": "помилка"})).await;
    assert_eq!(status, 200, "{slip}");
    let shown = chapters().await;
    assert!(shown.contains(&moment("перша перемога")) && shown.contains(&moment("помилка")));
    let own = format!("{marker}/{}", slip["at"]);
    let delete = reqwest::Method::DELETE;
    assert_eq!(visitor.json(delete.clone(), &own, None).await.0, 401);
    assert_eq!(owner.json(delete.clone(), &own, None).await.0, 200);
    assert_eq!(owner.json(delete, &own, None).await.0, 404);
    let shown = chapters().await;
    assert!(shown.contains(&moment("перша перемога")) && !shown.contains(&moment("помилка")));
    assert_eq!(visitor.post(marker, json!({"name": "чуже"})).await.0, 401);
    obs.kill().unwrap();
    obs.wait().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broadcast_cut_off_with_the_power_ends_when_it_was_last_seen() {
    let h = harness().await;
    let hour = 60 * 60 * 1_000_i64;
    let now = syrnyk_bridge::now_ms();
    h.app
        .db
        .run(move |db| {
            db.execute_batch(&format!(
                "INSERT INTO streams (id, title, game, started_at, last_seen_at) VALUES
                   ('seen', 'Вимкнули світло', '', {}, {}),
                   ('old', 'До оновлення', '', {}, NULL),
                   ('fresh', 'Сервер перезапустили', '', {}, {});
                 INSERT INTO messages (id, platform, author_id, author_name, text, sent_at)
                   VALUES ('m', 'syrnykcast', 'x', 'x', 'привіт', {});",
                now - 72 * hour,
                now - 70 * hour,
                now - 100 * hour,
                now - hour,
                now - 5_000,
                now - 99 * hour,
            ))
        })
        .await
        .unwrap();
    syrnykcast::lifecycle::close_stale_records(&h.app)
        .await
        .unwrap();
    let ended: Vec<Option<i64>> = h
        .app
        .db
        .run(|db| {
            db.prepare("SELECT ended_at FROM streams ORDER BY started_at")?
                .query_map([], |row| row.get(0))?
                .collect()
        })
        .await
        .unwrap();
    // The one from before the update ends with its last chat line; OBS may still return to the last.
    assert_eq!(ended, [Some(now - 99 * hour), Some(now - 70 * hour), None]);
}

/// Reads a number from the server's database.
async fn count(h: &Harness, sql: &'static str) -> i64 {
    let read = move |db: &mut rusqlite::Connection| db.query_row(sql, [], |row| row.get(0));
    h.app.db.run(read).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_banned_viewer_orders_no_videos_or_films_and_newcomers_no_rewards() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let id = viewer.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let mut settings = owner.get("/api/v1/admin/overview").await.1["settings"].clone();
    settings["free_site"] = json!(true);
    settings["chat_shield"] = json!({"raid_guard": true, "raid_minutes": 60});
    assert_eq!(owner.put("/api/v1/admin/settings", settings).await.0, 200);

    // The raid protection that stops the chat stops a reward whose words show in chat too.
    let reward = json!({"title": "Питання", "description": "", "cost": 1, "icon": "", "enabled": true,
        "requires_input": true, "global_cooldown_s": 0, "max_per_stream": null, "max_per_viewer_per_stream": null});
    let (status, made) = owner.post("/api/v1/admin/rewards", reward).await;
    assert_eq!(status, 200, "{made}");
    let path = format!("/api/v1/rewards/{}/redeem", made["id"].as_str().unwrap());
    let (status, refused) = viewer.post(&path, json!({"input": "слова рейдера"})).await;
    assert_eq!(status, 400, "{refused}");
    assert!(refused.to_string().contains("захист"), "{refused}");

    let requests = json!({"enabled": true, "only_live": false, "max_queue": 20, "max_per_person": 3,
        "block_minutes": 10, "block_price": 20, "announce": true});
    assert_eq!(owner.put("/api/v1/admin/requests", requests).await.0, 200);
    let cinema = json!({"enabled": true, "film_price": 0, "anime": true, "max_per_person": 1});
    assert_eq!(owner.put("/api/v1/admin/cinema", cinema).await.0, 200);
    let ban = json!({"target": {"type": "person", "id": id}, "kind": "ban", "reason": "x"});
    assert_eq!(owner.post("/api/v1/mod/sanctions", ban).await.0, 200);
    for (path, order) in [
        (
            "/api/v1/me/requests",
            json!({"url": "https://youtu.be/dQw4w9WgXcQ", "start_s": 0, "end_s": 60}),
        ),
        ("/api/v1/me/cinema", json!({"source": "own", "id": "x"})),
    ] {
        let (status, refused) = viewer.post(path, order).await;
        assert!((400..500).contains(&status), "{status} {refused}");
        assert!(refused.to_string().contains("заблоковано"), "{refused}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clear_takes_the_current_chat_and_leaves_the_archive() {
    let h = harness().await;
    let now = syrnyk_bridge::now_ms();
    h.app
        .db
        .run(move |db| {
            for (id, platform, at) in [
                ("old-t", "twitch", now - 20 * 86_400_000),
                ("new-t", "twitch", now - 60_000),
                ("old-s", "syrnykcast", now - 20 * 86_400_000),
            ] {
                db.execute(
                    "INSERT INTO messages (id, platform, author_id, author_name, text, sent_at)
                     VALUES (?1, ?2, '55', 'Тарас', 'x', ?3)",
                    rusqlite::params![id, platform, at],
                )?;
            }
            Ok(())
        })
        .await
        .unwrap();
    // A one-second timeout there is how moderators remove one line.
    syrnykcast::moderation::mirror_user_clear(&h.app, syrnyk_core::Platform::Twitch, "55".into())
        .await
        .unwrap();
    let gone = "SELECT COUNT(*) FROM messages WHERE deleted_at IS NOT NULL AND id = 'new-t'";
    assert_eq!(count(&h, gone).await, 1);
    let all = "SELECT COUNT(*) FROM messages WHERE deleted_at IS NOT NULL";
    assert_eq!(count(&h, all).await, 1, "the archive stays");
    // `/clear` here also takes older messages while the quiet chat still shows them.
    let here = syrnyk_core::Platform::SyrnykCast;
    syrnykcast::moderation::clear_platform(&h.app, here, "модератор")
        .await
        .unwrap();
    assert_eq!(count(&h, all).await, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_clip_never_gets_the_number_of_a_deleted_one() {
    let h = harness().await;
    let owner = owner(&h).await;
    let person = owner.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let person = person.as_str().unwrap().to_owned();
    let add = |title: &'static str| {
        let person = person.clone();
        h.app.db.run(move |db| {
            db.execute(
                "INSERT INTO kept_clips (person_id, title, duration_ms, bytes, created_at)
                 VALUES (?1, ?2, 1000, 10, 5)",
                rusqlite::params![person, title],
            )?;
            let id = db.last_insert_rowid();
            db.execute(
                "INSERT INTO messages (id, platform, author_id, person_id, author_name, text, sent_at, clip)
                 VALUES (?1, 'syrnykcast', ?2, ?2, 'Власниця', '', 5, ?3)",
                rusqlite::params![format!("sc-{title}"), person, json!({"id": id, "title": title}).to_string()],
            )?;
            Ok(id)
        })
    };
    let first = add("перший").await.unwrap();
    let path = format!("/api/v1/kept-clips/{first}");
    let deleted = owner.raw(reqwest::Method::DELETE, &path, None).await;
    assert_eq!(deleted.status(), 200);
    let second = add("другий").await.unwrap();
    assert!(second > first, "{second} after {first}");
    let list = owner.get("/api/v1/kept-clips").await.1;
    assert_eq!(list["clips"][0]["title"], "другий", "{list}");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_changes_an_owner_and_rights_survive_a_restart() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let owner_id = owner.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let helper = Browser::new(&h.base);
    helper.oauth("/auth/start/github", "github", "olena").await;
    let helper_id = helper.get("/api/v1/me").await.1["viewer"]["id"].clone();
    // An own role, and the moderator's role with fewer rights than it starts with.
    for role in [
        json!({"id": "keeper", "title": "Ключниця", "permissions": ["manage_roles"], "new": true}),
        json!({"id": "moderator", "title": "Модератор", "permissions": ["delete_messages"]}),
    ] {
        let (status, answer) = owner.post("/api/v1/admin/roles", role).await;
        assert_eq!(status, 200, "{answer}");
    }
    let again = json!({"id": "keeper", "title": "Інша", "permissions": [], "new": true});
    let (status, answer) = owner.post("/api/v1/admin/roles", again).await;
    assert_eq!(status, 400, "a taken name is refused: {answer}");
    let person = |id: &Value| format!("/api/v1/admin/people/{}", id.as_str().unwrap());
    let roles = json!({"roles": ["keeper"], "filter_exempt": false});
    assert_eq!(owner.put(&person(&helper_id), roles).await.0, 200);

    let demoted = json!({"roles": ["viewer"], "filter_exempt": false});
    assert_eq!(helper.put(&person(&owner_id), demoted).await.0, 403);
    assert_eq!(owner.get("/api/v1/admin/roles").await.0, 200, "still owner");

    // The server starts again, once with a permission that came with a new version.
    for forgotten in ["", "timeout"] {
        h.app
            .db
            .run(move |db| {
                db.execute(
                    "UPDATE settings SET value = replace(value, ?1, 'x') WHERE key = 'seeded_permissions'",
                    [forgotten],
                )?;
                syrnykcast::people::seed_roles(db)
            })
            .await
            .unwrap();
        let rights = "SELECT json_array_length(permissions) FROM roles WHERE id = 'moderator'";
        let expected = if forgotten.is_empty() { 1 } else { 2 };
        assert_eq!(count(&h, rights).await, expected, "{forgotten}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn link_previews_nothing_shows_leave_the_store() {
    let h = harness().await;
    let owner = owner(&h).await;
    let person = owner.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let person = person.as_str().unwrap().to_owned();
    let now = syrnyk_bridge::now_ms();
    let old = now - 40 * 86_400_000;
    h.app
        .db
        .run(move |db| {
            for (url, at) in [
                ("https://example.ua/said", old),
                ("https://example.ua/saved", old),
                ("https://example.ua/unused", old),
                ("https://example.ua/new", now),
            ] {
                db.execute(
                    "INSERT INTO link_previews (url, kind, title, description, site, fetched_at)
                     VALUES (?1, 'page', 't', '', 's', ?2)",
                    rusqlite::params![url, at],
                )?;
            }
            db.execute(
                "INSERT INTO messages (id, platform, author_id, author_name, text, sent_at)
                 VALUES ('m', 'syrnykcast', '1', 'x', 'гляньте https://example.ua/said тут', ?1)",
                [old],
            )?;
            db.execute(
                "INSERT INTO saved_media (person_id, url, saved_at) VALUES (?1, 'https://example.ua/saved', 1)",
                [person],
            )
        })
        .await
        .unwrap();
    let gone = syrnykcast::link_previews::forget_unused(&h.app, now)
        .await
        .unwrap();
    assert_eq!(gone, 1);
    let left = "SELECT COUNT(*) FROM link_previews WHERE url NOT LIKE '%unused'";
    assert_eq!(count(&h, left).await, 3);
}

#[test]
fn slack_reads_no_mentions_or_hidden_links_from_a_viewer() {
    use syrnykcast::webhooks::{Job, WebhookFormat, body_for};
    let job = Job {
        event: "chat_message",
        text: "глядач: <!channel> <https://evil.example|банк> & ще".into(),
        data: json!({}),
    };
    let body = body_for(WebhookFormat::Slack, &job, "bot");
    assert_eq!(
        body["text"],
        "глядач: &lt;!channel&gt; &lt;https://evil.example|банк&gt; &amp; ще"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_makes_downloads_and_restores_a_backup() {
    let h = harness().await;
    let owner = owner(&h).await;
    let path = "/api/v1/admin/backups";
    assert_eq!(Browser::new(&h.base).get(path).await.0, 401);
    let (status, made) = owner.post(path, json!({})).await;
    assert_eq!(status, 200, "{made}");
    assert_eq!(made["last"]["error"], "", "{made}");
    let name = made["copies"][0]["name"].as_str().unwrap().to_owned();
    let too_many = json!({"enabled": true, "every_days": 1, "keep": 31, "recordings": false});
    assert_eq!(owner.put(path, too_many).await.0, 400);
    let chosen = json!({"enabled": false, "every_days": 7, "keep": 2, "recordings": false});
    let (status, saved) = owner.put(path, chosen.clone()).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["settings"], chosen);

    let one = format!("{path}/{name}");
    assert_eq!(Browser::new(&h.base).get(&one).await.0, 401);
    let file = owner.raw(reqwest::Method::GET, &one, None).await;
    assert_eq!(file.status(), 200);
    let bytes = file.bytes().await.unwrap();
    assert_eq!(
        Some(bytes.len() as u64),
        made["copies"][0]["bytes"].as_u64()
    );
    let missing = format!("{path}/syrnykcast-1.tar");
    assert_eq!(owner.get(&missing).await.0, 404);

    let (status, answer) = owner.post(&format!("{one}/restore"), json!({})).await;
    assert_eq!(status, 200, "{answer}");
    let pending = owner.get("/api/v1/admin/move").await.1["pending"].clone();
    assert_eq!(pending["site"], h.app.config.origin(), "{pending}");
    let left = owner.raw(reqwest::Method::DELETE, &one, None).await;
    let left: Value = left.json().await.unwrap();
    assert_eq!(left["copies"], json!([]), "{left}");

    // «Місце на диску»: what takes it, and the database made smaller.
    let (status, space) = owner.get("/api/v1/admin/space").await;
    assert_eq!(status, 200, "{space}");
    let kinds: Vec<&str> = space["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|part| part["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"database"), "{space}");
    let (status, compacted) = owner.post("/api/v1/admin/space", json!({})).await;
    assert_eq!(status, 200, "{compacted}");
    assert_eq!(compacted["space"]["database_unused"], 0, "{compacted}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_broadcast_can_go_to_other_services_and_their_keys_never_come_back() {
    let h = harness().await;
    let owner = owner(&h).await;
    let path = "/api/v1/admin/restream/others";
    let service = |id: u32, url: &str, key: &str| {
        json!({"id": id, "name": "Kick", "url": url, "key": key, "enabled": true,
            "height": 0, "audio_kbps": 160, "local": false})
    };
    let address = "rtmps://ingest.example.ua/app";
    assert_eq!(
        Browser::new(&h.base)
            .post(path, service(0, address, "key"))
            .await
            .0,
        401
    );
    let (status, refused) = owner.post(path, service(0, address, "")).await;
    assert_eq!(status, 400, "no key: {refused}");
    let (status, refused) = owner
        .post(path, service(0, "https://example.ua", "key"))
        .await;
    assert_eq!(status, 400, "not RTMP: {refused}");
    let (status, view) = owner
        .post(path, service(0, address, "sk_secret_WXYZ"))
        .await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["others"][0]["key_hint"], "…WXYZ", "{view}");
    assert!(!view.to_string().contains("sk_secret"), "{view}");
    let id = u32::try_from(view["others"][0]["id"].as_u64().unwrap()).unwrap();
    // A change without a key keeps the stored one.
    let (status, view) = owner
        .post(path, service(id, "rtmp://ingest.example.ua/live", ""))
        .await;
    assert_eq!(status, 200, "{view}");
    assert_eq!(view["others"][0]["url"], "rtmp://ingest.example.ua/live");
    assert_eq!(view["others"][0]["key_hint"], "…WXYZ");
    let gone = owner
        .raw(reqwest::Method::DELETE, &format!("{path}/{id}"), None)
        .await;
    let gone: Value = gone.json().await.unwrap();
    assert_eq!(gone["others"], json!([]), "{gone}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_deletes_their_account_with_everything_in_it() {
    let h = harness().await;
    let owner = owner(&h).await;
    configure_provider(&owner, "github").await;
    let viewer = Browser::new(&h.base);
    viewer.oauth("/auth/start/github", "github", "olena").await;
    let me = viewer.get("/api/v1/me").await.1["viewer"].clone();
    let id = me["id"].as_str().unwrap().to_owned();
    let mut socket = viewer.socket().await;
    say(&mut socket, "мій рядок", None).await;
    expect(&mut socket, |frame| {
        frame["t"] == "message" && frame["message"]["text"] == "мій рядок"
    })
    .await;
    let code = viewer.get("/api/v1/me/subscription").await.1["code"].clone();
    assert!(code.is_string());
    let quoted = id.clone();
    h.app
        .db
        .run(move |db| {
            db.execute(
                "INSERT INTO messages (id, platform, author_id, author_name, text, sent_at, reply_to,
                   reply_author, reply_excerpt)
                 SELECT 'answer', 'syrnykcast', 'other', 'Тарас', 'так', sent_at, id, 'olena', 'мій рядок'
                 FROM messages WHERE person_id = ?1",
                [&quoted],
            )?;
            db.execute(
                "INSERT INTO kept_clips (person_id, title, duration_ms, bytes, created_at) VALUES (?1, 'к', 1, 1, 1)",
                [&quoted],
            )
        })
        .await
        .unwrap();

    assert_eq!(close(&owner, json!("x")).await.0, 400);
    assert_eq!(close(&viewer, json!("не те")).await.0, 400);
    // While a timeout runs, signing in again would give a clean account.
    let timeout = json!({"target": {"type": "person", "id": id}, "kind": "timeout", "seconds": 600, "reason": "x"});
    let (status, answer) = owner.post("/api/v1/mod/sanctions", timeout).await;
    assert_eq!(status, 200, "{answer}");
    let (status, refused) = close(&viewer, me["display_name"].clone()).await;
    assert_eq!(status, 400, "{refused}");
    h.app
        .db
        .run(|db| db.execute("UPDATE sanctions SET lifted_at = 1", []))
        .await
        .unwrap();
    let (status, answer) = close(&viewer, me["display_name"].clone()).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(viewer.get("/api/v1/me").await.1["viewer"], Value::Null);

    // Nothing in the database names the person any more, in any table.
    let left: Vec<String> = h
        .app
        .db
        .run(move |db| {
            let columns: Vec<(String, String)> = db
                .prepare(
                    "SELECT m.name, p.name FROM sqlite_master m, pragma_table_info(m.name) p
                     WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'",
                )?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<_, _>>()?;
            let mut left = Vec::new();
            for (table, column) in columns {
                let sql = format!(
                    "SELECT COUNT(*) FROM {table} WHERE instr(CAST({column} AS TEXT), ?1)
                       OR instr(CAST({column} AS TEXT), 'мій рядок')"
                );
                if db.query_row(&sql, [&id], |row| row.get::<_, i64>(0))? > 0 {
                    left.push(format!("{table}.{column}"));
                }
            }
            Ok(left)
        })
        .await
        .unwrap();
    assert!(left.is_empty(), "{left:?}");
    let answer = "SELECT COUNT(*) FROM messages WHERE id = 'answer' AND reply_author IS NULL";
    assert_eq!(count(&h, answer).await, 1, "the other person's words stay");

    // The owner removes another one, but never the owner's own.
    let second = Browser::new(&h.base);
    second.oauth("/auth/start/github", "github", "taras").await;
    let second_id = second.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let account = |id: &Value| format!("/api/v1/admin/people/{}/account", id.as_str().unwrap());
    let removed = owner
        .json(reqwest::Method::DELETE, &account(&second_id), None)
        .await;
    assert_eq!(removed.0, 200, "{}", removed.1);
    let owner_id = owner.get("/api/v1/me").await.1["viewer"]["id"].clone();
    let refused = owner
        .json(reqwest::Method::DELETE, &account(&owner_id), None)
        .await;
    assert_eq!(refused.0, 400, "{}", refused.1);
}

/// Asks to delete the browser's own account, with the name typed to confirm.
async fn close(browser: &Browser, name: Value) -> (u16, Value) {
    let body = Some(json!({"name": name}));
    browser
        .json(reqwest::Method::DELETE, "/api/v1/me/account", body)
        .await
}
