//! Sign-in, sign-out and the first-run setup.

use super::{
    ApiError, ApiResult, Peer, client_ip, cookie_header, current_viewer, flow_cookie,
    flow_cookie_header, limit, marker_cookie, read_cookie, require_owner, require_viewer,
    session_cookie,
};
use crate::app::{App, AppError};
use crate::ban_evasion;
use crate::chat_admission::{self, Gate};
use crate::crypto::{hash_password, random_token, secrets_equal, sha256_hex, verify_password};
use crate::linked::{LinkedAccount, account_for_purpose, account_key};
use crate::oauth::{self, ExternalProfile, LoginError};
use crate::people::{
    self, IdentityResult, OWNER_SESSION_DAYS, RenameResult, SESSION_DAYS, UnlinkResult,
};
use crate::proofs::{self, ProofError, RemoteProfile};
use crate::security;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, PoisonError};
use syrnyk_bridge::{AccountKind, OAuthTokens, now_ms};
use syrnyk_core::chat_admission::AdmissionMode;
use syrnyk_core::roles::BuiltinRole;

const MIN_PASSWORD_CHARS: usize = 12;
const MAX_PASSWORD_BYTES: usize = 1_024;
/// Sign-in flows stay valid this long, matching the stored state.
const FLOW_COOKIE_SECONDS: i64 = 600;
const PROOF_TTL_MS: i64 = 900_000;
const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/setup", post(setup))
        .route("/api/v1/login", post(owner_login))
        .route("/api/v1/logout", post(logout))
        .route("/api/v1/me", get(me))
        .route("/api/v1/me/name", post(change_name))
        .route(
            "/api/v1/me/accounts",
            get(my_accounts).delete(unlink_account),
        )
        .route("/api/v1/me/avatar", post(choose_avatar))
        .route("/api/v1/me/rules", post(accept_chat_rules))
        .route("/auth/start/{provider}", get(start_login))
        .route("/auth/link/{account}", get(start_account_link))
        .route("/auth/callback/{provider}", get(callback))
        .route("/api/v1/auth/proof/start", post(proof_start))
        .route("/api/v1/auth/proof/verify", post(proof_verify))
}

/// Why a sign-in with a banned person's e-mail address is refused (В-703).
const BANNED_TEXT: &str = "Вхід заборонено: ця пошта належить забаненому акаунту.";

pub(super) fn with_cookie(mut response: Response, value: HeaderValue) -> Response {
    response.headers_mut().append(header::SET_COOKIE, value);
    response
}

async fn start_session_response(
    app: &App,
    person: String,
    days: i64,
    body: Response,
) -> ApiResult<Response> {
    let token = people::create_session(app, person, days).await?;
    let cookie = cookie_header(app, session_cookie(app), &token, days * 86_400)?;
    Ok(with_cookie(body, cookie))
}

async fn sign_in_response(app: &App, person: String, body: Response) -> ApiResult<Response> {
    start_session_response(app, person, SESSION_DAYS, body).await
}

/// The owner's id and password hash.
pub(super) async fn owner_credentials(app: &App) -> ApiResult<Option<(String, String)>> {
    let owner: Option<(String, Option<String>)> = app
        .db
        .run(|db| {
            db.query_row(
                "SELECT p.id, p.password_hash FROM people p JOIN person_roles r ON r.person_id = p.id
                 WHERE r.role_id = 'owner' AND p.password_hash IS NOT NULL LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
        })
        .await?;
    Ok(owner.and_then(|(id, hash)| hash.map(|hash| (id, hash))))
}

/// Checks a password on a blocking thread, because Argon2 is deliberately slow.
pub(super) async fn password_matches(password: String, hash: String) -> ApiResult<bool> {
    let _slot = hashing_slot(HASHING_WAIT).await?;
    tokio::task::spawn_blocking(move || verify_password(&password, &hash))
        .await
        .map_err(|_| ApiError::Internal)
}

/// Hashes a new password on a blocking thread, because Argon2 is deliberately slow.
pub(super) async fn new_password_hash(password: String) -> ApiResult<String> {
    let _slot = hashing_slot(HASHING_WAIT).await?;
    Ok(
        tokio::task::spawn_blocking(move || hash_password(&password))
            .await
            .map_err(|_| ApiError::Internal)??,
    )
}

/// Passwords checked at the same time. Each check takes a core for about 0.4 s on purpose, so
/// guesses from many addresses at once could otherwise fill the whole processor and stop the stream.
const HASHING_AT_ONCE: usize = 2;
/// How long a check waits for its turn before the visitor is asked to try again later.
const HASHING_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
static HASHING: std::sync::LazyLock<tokio::sync::Semaphore> =
    std::sync::LazyLock::new(|| tokio::sync::Semaphore::new(HASHING_AT_ONCE));

async fn hashing_slot(
    wait: std::time::Duration,
) -> ApiResult<tokio::sync::SemaphorePermit<'static>> {
    match tokio::time::timeout(wait, HASHING.acquire()).await {
        Ok(Ok(permit)) => Ok(permit),
        Ok(Err(_)) => Err(ApiError::Internal),
        Err(_) => Err(ApiError::TooMany),
    }
}

#[derive(Deserialize)]
struct RulesBody {
    version: String,
}

/// Records agreement to the chat rules the person has just read.
async fn accept_chat_rules(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<RulesBody>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let site = app.site();
    if site.chat_admission.mode != AdmissionMode::Rules {
        return Err(ApiError::BadRequest(
            "На цьому каналі інший спосіб допуску до чату. Оновіть сторінку.".into(),
        ));
    }
    if chat_admission::gate(&app, &viewer).await? == Gate::Refused {
        return Err(ApiError::BadRequest(
            "Вас не допущено до чату цього каналу.".into(),
        ));
    }
    let current = site.rules_version();
    if body.version != current {
        return Err(ApiError::BadRequest(
            "Правила щойно змінилися. Прочитайте їх ще раз.".into(),
        ));
    }
    chat_admission::accept_rules(&app, &viewer.id, current).await?;
    Ok(Json(json!({ "accepted": true })))
}

#[derive(Deserialize)]
struct SetupBody {
    code: String,
    display_name: String,
    password: String,
}

/// The setup code as the server wrote it: lowercase hexadecimal digits.
///
/// Anything else a person may copy along with it — spaces, a line break, quotes or the `%` that
/// zsh prints after a file without a final line break — is dropped. The digits still have to
/// match, so this makes guessing no easier.
pub(crate) fn normalize_setup_code(typed: &str) -> String {
    typed
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Refuses passwords that are too short or absurdly long.
pub(super) fn check_new_password(password: &str) -> ApiResult<()> {
    if password.chars().count() < MIN_PASSWORD_CHARS || password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::BadRequest(format!(
            "Пароль має містити щонайменше {MIN_PASSWORD_CHARS} символів."
        )));
    }
    Ok(())
}

async fn setup(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<SetupBody>,
) -> ApiResult<Response> {
    limit(
        &app,
        "setup",
        client_ip(&app, &headers, peer.0),
        5,
        MINUTE_MS,
    )?;
    if !super::local::is_local(&app) {
        return Err(ApiError::LocalOnly);
    }
    check_new_password(&body.password)?;
    let expected = app
        .setup_code
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let Some(expected) = expected else {
        return Err(ApiError::NotFound);
    };
    if !secrets_equal(
        &sha256_hex(normalize_setup_code(&body.code).as_bytes()),
        &sha256_hex(expected.as_bytes()),
    ) {
        return Err(ApiError::BadRequest(
            "Неправильний код налаштування.".into(),
        ));
    }
    let hash = new_password_hash(body.password).await?;
    let name = body.display_name;
    let person = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let exists: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM person_roles WHERE role_id = 'owner')",
                [],
                |r| r.get(0),
            )?;
            if exists {
                return Ok(None);
            }
            let person = people::insert_person(&transaction, &name, Some(&hash))?;
            transaction.execute(
                "INSERT INTO person_roles (person_id, role_id) VALUES (?1, ?2)",
                (&person, BuiltinRole::Owner.id()),
            )?;
            transaction.commit()?;
            Ok(Some(person))
        })
        .await?
        .ok_or(ApiError::NotFound)?;
    *app.setup_code
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    // The code is spent; leaving the file would only invite confusion.
    let _ = std::fs::remove_file(app.config.data_dir.join(crate::owner_link::SETUP_FILE));
    app.audit("setup", "owner_created", &person, "").await?;
    start_session_response(
        &app,
        person,
        OWNER_SESSION_DAYS,
        Json(json!({ "ok": true })).into_response(),
    )
    .await
}

#[derive(Deserialize)]
struct LoginBody {
    password: String,
    #[serde(default)]
    code: String,
}

async fn owner_login(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> ApiResult<Response> {
    limit(
        &app,
        "login",
        client_ip(&app, &headers, peer.0),
        5,
        MINUTE_MS,
    )?;
    if !security::owner_allowed_here(&app) {
        return Err(ApiError::LocalOnly);
    }
    if body.password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::BadRequest("Неправильний пароль.".into()));
    }
    let (person, hash) = owner_credentials(&app)
        .await?
        .ok_or_else(|| ApiError::BadRequest("Неправильний пароль.".into()))?;
    if !password_matches(body.password, hash).await? {
        return Err(ApiError::BadRequest("Неправильний пароль.".into()));
    }
    if security::is_enabled(&app).await? {
        let code = body.code.trim();
        let outcome = if code.is_empty() {
            None
        } else {
            Some(security::verify_login(&app, code).await?)
        };
        let refusal = match outcome {
            Some(security::LoginCheck::Accepted) => None,
            None => Some("Введіть код із застосунку автентифікації."),
            Some(security::LoginCheck::Wrong) => Some("Код не підходить. Введіть новий код."),
            Some(security::LoginCheck::Locked) => {
                Some("Забагато неправильних кодів. Спробуйте через 15 хвилин.")
            }
        };
        if let Some(message) = refusal {
            let why = match outcome {
                Some(security::LoginCheck::Wrong) => crate::clock::why_codes_do_not_fit(&app),
                _ => String::new(),
            };
            let body = Json(json!({ "error": format!("{message}{why}"), "need_code": true }));
            return Ok((StatusCode::UNAUTHORIZED, body).into_response());
        }
    }
    // The panel lists owner sign-ins with where they came from (Етап 9б).
    let place = if super::local::is_local(&app) {
        "local"
    } else {
        "internet"
    };
    app.audit("owner", "owner_login", place, "").await?;
    if place == "internet" {
        crate::webhooks::notify_owner_access(
            &app,
            "owner_login_internet",
            "Власник увійшов у панель через інтернет. Якщо це були не ви, завершіть сеанс у «Безпеці» й змініть пароль.",
        );
    }
    start_session_response(
        &app,
        person,
        OWNER_SESSION_DAYS,
        Json(json!({ "ok": true })).into_response(),
    )
    .await
}

async fn logout(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = read_cookie(&headers, session_cookie(&app)) {
        people::delete_session(&app, &token).await?;
    }
    let cookie = cookie_header(&app, session_cookie(&app), "", 0)?;
    Ok(with_cookie(
        Json(json!({ "ok": true })).into_response(),
        cookie,
    ))
}

async fn me(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = current_viewer(&app, &headers).await?;
    // Visitors of the public address have nothing to set up.
    let setup_needed = super::local::is_local(&app) && !people::owner_exists(&app).await?;
    let site = app.site();
    let gate = match &viewer {
        Some(viewer) => Some(chat_admission::gate(&app, viewer).await?),
        None => None,
    };
    // `accepted` keeps pages cached before the other ways existed working: it means «may write».
    let accepted = gate == Some(Gate::Open);
    let chat_rules =
        json!({ "text": site.chat_rules, "version": site.rules_version(), "accepted": accepted });
    let admission = json!({ "mode": site.chat_admission.mode, "gate": gate });
    let mut providers = Vec::new();
    for (id, title) in oauth::PROVIDERS {
        let usable = *id == "steam"
            || oauth::provider_keys(&app, id)
                .await?
                .is_some_and(|keys| !keys.client_id.is_empty());
        if usable && *id != "youtube" {
            providers.push(json!({ "id": id, "title": title }));
        }
    }
    Ok(Json(
        // The owner's password works only from this computer (unless remote access is on), so the
        // sign-in window shows that choice only there: visitors never see an admin door (В-399).
        json!({ "viewer": viewer, "setup_needed": setup_needed, "providers": providers, "chat_rules": chat_rules,
                "chat_admission": admission, "owner_login": security::owner_allowed_here(&app) }),
    ))
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn change_name(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<NameBody>,
) -> ApiResult<Response> {
    let viewer = require_viewer(&app, &headers).await?;
    match people::rename(&app, viewer.id.clone(), body.name).await? {
        RenameResult::Done { name, old } => {
            // Everybody in chat learns who this was before (В-536).
            if let Some(old) = old {
                crate::chat::announce_rename(&app, &viewer, &name, &old).await?;
            }
            Ok(Json(json!({ "name": name })).into_response())
        }
        // The page offers the free variants as buttons (В-702).
        RenameResult::Taken { suggestions } => {
            let body =
                json!({ "error": taken_name_text(&suggestions), "suggestions": suggestions });
            Ok((StatusCode::BAD_REQUEST, Json(body)).into_response())
        }
        RenameResult::TooOften => Err(ApiError::BadRequest(format!(
            "Ім'я можна змінювати не частіше {} разів на добу.",
            people::RENAMES_PER_DAY
        ))),
        RenameResult::Invalid => Err(ApiError::BadRequest(
            "Ім'я має містити 2–32 символи без службових знаків.".into(),
        )),
    }
}

/// Why a name was refused and which numbered variants are free (В-702). A dash or an underscore
/// alone does not make a name different, so the text says so.
fn taken_name_text(suggestions: &[String]) -> String {
    let mut text = String::from("Це або дуже схоже ім'я вже зайнято.");
    if !suggestions.is_empty() {
        text.push_str(&format!(" Вільні: {}.", suggestions.join(", ")));
    }
    text.push_str(" Дефіс, підкреслення й заміна літер на схожі ім'я не відрізняють, цифра 2, 8 чи 9 — відрізняє.");
    text
}

async fn my_accounts(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    let accounts = people::identities(&app, viewer.id).await?;
    Ok(Json(
        json!({ "accounts": accounts, "avatar": viewer.avatar }),
    ))
}

#[derive(Deserialize)]
struct AccountRef {
    provider: String,
    subject: String,
}

async fn unlink_account(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<AccountRef>,
) -> ApiResult<Json<Value>> {
    let viewer = require_viewer(&app, &headers).await?;
    match people::unlink_identity(&app, viewer.id, body.provider, body.subject).await? {
        UnlinkResult::Done => Ok(Json(json!({ "ok": true }))),
        UnlinkResult::LastSignIn => Err(ApiError::BadRequest(
            "Це ваш єдиний спосіб входу. Спершу прив'яжіть інший акаунт.".into(),
        )),
        UnlinkResult::Missing => Err(ApiError::NotFound),
    }
}

async fn choose_avatar(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<Option<AccountRef>>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "avatar",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let viewer = require_viewer(&app, &headers).await?;
    let Some(account) = body else {
        people::set_avatar(&app, viewer.id, None).await?;
        return Ok(Json(json!({ "avatar": null })));
    };
    let source =
        people::identity_avatar(&app, viewer.id.clone(), account.provider, account.subject)
            .await?
            .ok_or(ApiError::NotFound)?;
    let hash = crate::avatars::import(&app, &source)
        .await
        .map_err(|error| match error {
            crate::avatars::AvatarError::App(error) => ApiError::from(error),
            other => ApiError::BadRequest(other.to_string()),
        })?;
    people::set_avatar(&app, viewer.id, Some(hash.clone())).await?;
    Ok(Json(json!({ "avatar": hash })))
}

async fn redirect_with_flow(
    app: &App,
    provider: &str,
    purpose: &str,
    person: Option<String>,
) -> ApiResult<Response> {
    match oauth::begin(app, provider, purpose, person).await {
        Ok(flow) => {
            let cookie = flow_cookie_header(app, &flow.browser_secret, FLOW_COOKIE_SECONDS)?;
            Ok(with_cookie(
                Redirect::to(&flow.redirect).into_response(),
                cookie,
            ))
        }
        Err(LoginError::App(error)) => Err(error.into()),
        Err(error) => Err(ApiError::BadRequest(error.to_string())),
    }
}

async fn start_login(
    State(app): State<Arc<App>>,
    Path(provider): Path<String>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Response> {
    limit(
        &app,
        "auth_start",
        client_ip(&app, &headers, peer.0),
        20,
        MINUTE_MS,
    )?;
    if provider == "youtube" {
        return Err(ApiError::NotFound);
    }
    let viewer = current_viewer(&app, &headers).await?;
    let purpose = if viewer.is_some() { "link" } else { "login" };
    redirect_with_flow(&app, &provider, purpose, viewer.map(|viewer| viewer.id)).await
}

async fn start_account_link(
    State(app): State<Arc<App>>,
    Path(account): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let owner = require_owner(&app, &headers).await?;
    let purpose = format!("bot:{account}");
    let kind = account_for_purpose(&purpose).ok_or(ApiError::NotFound)?;
    let provider = if kind == AccountKind::YouTubeBot {
        "youtube"
    } else {
        "twitch"
    };
    redirect_with_flow(&app, provider, &purpose, Some(owner.id)).await
}

async fn youtube_channel(app: &App, access_token: &str) -> Result<(String, String), LoginError> {
    let url = format!("{}/channels", app.endpoints.youtube_api);
    let value: Value = app
        .http
        .get(url)
        .query(&[("part", "snippet"), ("mine", "true")])
        .bearer_auth(access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let channel = &value["items"][0];
    let id = channel["id"]
        .as_str()
        .ok_or(LoginError::BadProfile)?
        .to_owned();
    let title = channel["snippet"]["title"]
        .as_str()
        .unwrap_or("YouTube")
        .to_owned();
    Ok((id, title))
}

async fn store_bot_account(
    app: &Arc<App>,
    kind: AccountKind,
    flow_person: Option<String>,
    tokens: OAuthTokens,
) -> Result<(), LoginError> {
    let person = flow_person.ok_or(LoginError::BadState)?;
    let is_owner = people::viewer_by_id(app, person)
        .await?
        .is_some_and(|viewer| viewer.is_owner());
    if !is_owner {
        return Err(LoginError::BadState);
    }
    let (user_id, login) = if kind == AccountKind::YouTubeBot {
        youtube_channel(app, &tokens.access_token).await?
    } else {
        let profile = oauth::fetch_profile(app, "twitch", &tokens.access_token).await?;
        (profile.subject, profile.handle)
    };
    // The bot and the channel are two accounts, never one (requirement В-382).
    let partner = match kind {
        AccountKind::TwitchBot => Some(AccountKind::TwitchBroadcaster),
        AccountKind::TwitchBroadcaster => Some(AccountKind::TwitchBot),
        AccountKind::YouTubeBot => None,
    };
    if let Some(partner) = partner
        && crate::linked::load_account(app, partner)
            .await?
            .is_some_and(|account| account.user_id == user_id)
    {
        return Err(LoginError::SameAccount);
    }
    app.save_secret(
        account_key(kind),
        &LinkedAccount {
            user_id,
            login,
            tokens,
            issued_to: None,
        },
    )
    .await?;
    crate::linked::restart_bridge(app).await?;
    Ok(())
}

async fn complete_identity(
    app: &App,
    headers: &HeaderMap,
    profile: ExternalProfile,
    link_to: Option<String>,
) -> ApiResult<Response> {
    let email_hash = ban_evasion::email_hash(app, profile.email.as_deref()).await?;
    let patreon_user = (profile.provider == "patreon").then(|| profile.subject.clone());
    let result = people::resolve_identity(
        app,
        profile.provider,
        profile.subject,
        profile.handle,
        profile.display_name,
        profile.avatar_url,
        link_to.clone(),
        email_hash,
    )
    .await?;
    let person = match result {
        IdentityResult::Person(person) => person,
        IdentityResult::OwnedByAnother => {
            return Ok(Redirect::to("/?login_error=taken").into_response());
        }
        IdentityResult::OwnerUsesPassword => {
            return Ok(Redirect::to("/?login_error=owner").into_response());
        }
        IdentityResult::Banned => {
            return Ok(Redirect::to("/?login_error=banned").into_response());
        }
    };
    // A Patreon charge that came before the patron first signed in gives its month now.
    if let Some(user) = patreon_user {
        crate::patreon::claim(app, user, person.clone()).await?;
    }
    // The browser is remembered at every sign-in, also when an account is linked (В-703).
    let marker = read_cookie(headers, marker_cookie(app));
    let check = ban_evasion::check_browser(app, &person, marker.as_deref()).await?;
    let mut response = if link_to.is_some() {
        Redirect::to("/?linked=1").into_response()
    } else {
        sign_in_response(app, person, Redirect::to("/").into_response()).await?
    };
    if let Some(marker) = check.new_marker {
        let cookie = cookie_header(
            app,
            marker_cookie(app),
            &marker,
            ban_evasion::MARKER_COOKIE_SECONDS,
        )?;
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    Ok(response)
}

fn failure_redirect(error: &LoginError) -> Response {
    tracing::info!(%error, "sign-in was not completed");
    let code = match error {
        LoginError::BadState => "expired",
        LoginError::NotConfigured => "unavailable",
        LoginError::SameAccount => "same_account",
        _ => "failed",
    };
    // Only the owner linking a bot account comes back through the local door.
    let target = if super::local::on_local_door() {
        format!("/admin?link_error={code}#accounts")
    } else {
        format!("/?login_error={code}")
    };
    Redirect::to(&target).into_response()
}

async fn finish_flow(
    app: &Arc<App>,
    provider: &str,
    query: &HashMap<String, String>,
    browser: &str,
) -> Result<Result<(String, Option<ExternalProfile>, Option<String>), ()>, LoginError> {
    let state = query.get("state").ok_or(LoginError::BadState)?;
    let flow = oauth::consume_flow(app, provider, state, browser).await?;
    if provider == "steam" {
        let profile = oauth::verify_steam(app, query, state).await?;
        return Ok(Ok((
            flow.purpose.clone(),
            Some(profile),
            flow.person.clone(),
        )));
    }
    let code = query.get("code").ok_or(LoginError::Rejected)?;
    let tokens = oauth::exchange_code(app, provider, code, &flow).await?;
    if let Some(kind) = account_for_purpose(&flow.purpose) {
        store_bot_account(app, kind, flow.person.clone(), tokens).await?;
        return Ok(Err(()));
    }
    let profile = oauth::fetch_profile(app, provider, &tokens.access_token).await?;
    Ok(Ok((
        flow.purpose.clone(),
        Some(profile),
        flow.person.clone(),
    )))
}

async fn callback(
    State(app): State<Arc<App>>,
    Path(provider): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let browser = read_cookie(&headers, flow_cookie(&app)).unwrap_or_default();
    let clear = flow_cookie_header(&app, "", 0)?;
    let response = match finish_flow(&app, &provider, &query, &browser).await {
        Ok(Err(())) => Redirect::to("/admin#accounts").into_response(),
        Ok(Ok((purpose, Some(profile), person))) => {
            let link_to = if purpose == "link" { person } else { None };
            complete_identity(&app, &headers, profile, link_to).await?
        }
        Ok(Ok(_)) => failure_redirect(&LoginError::BadProfile),
        Err(error) => failure_redirect(&error),
    };
    Ok(with_cookie(response, clear))
}

#[derive(Deserialize)]
struct ProofStart {
    kind: String,
    account: String,
}

fn proof_error(error: ProofError) -> ApiError {
    ApiError::BadRequest(error.to_string())
}

async fn proof_start(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<ProofStart>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "proof",
        client_ip(&app, &headers, peer.0),
        10,
        10 * MINUTE_MS,
    )?;
    let viewer = current_viewer(&app, &headers).await?;
    let (kind, profile) = match body.kind.as_str() {
        "fediverse" | "peertube" => (
            "activitypub",
            proofs::find_fediverse(&app.guarded, &body.account).await,
        ),
        "bluesky" => (
            "bluesky",
            proofs::find_bluesky(&app.guarded, &app.endpoints.bluesky_api, &body.account).await,
        ),
        // Forgejo and Gitea share one API; the account's server decides which it is, so both
        // buttons store the same kind and one person keeps one identity.
        "forge" | "forgejo" | "gitea" => (
            "forge",
            proofs::find_forge(&app.guarded, &body.account).await,
        ),
        "domain" => ("domain", proofs::find_domain(&body.account)),
        _ => return Err(ApiError::NotFound),
    };
    let profile = profile.map_err(proof_error)?;
    let id = random_token()?;
    let code = proofs::new_code()?;
    let row = (
        sha256_hex(id.as_bytes()),
        kind,
        profile.subject,
        profile.handle.clone(),
        code.clone(),
        profile.fetch_url,
        viewer.map(|v| v.id),
        profile.avatar_url,
    );
    let now = now_ms();
    app.db
        .run(move |db| {
            db.execute("DELETE FROM proofs WHERE created_at < ?1", [now - PROOF_TTL_MS])?;
            db.execute(
                "INSERT INTO proofs (id_hash, kind, subject, handle, code, fetch_url, person_id, avatar_url, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, now],
            )
            .map(|_| ())
        })
        .await?;
    Ok(Json(
        json!({ "proof_id": id, "code": code, "handle": profile.handle }),
    ))
}

#[derive(Deserialize)]
struct ProofVerify {
    proof_id: String,
}

async fn proof_verify(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<ProofVerify>,
) -> ApiResult<Response> {
    limit(
        &app,
        "proof_verify",
        client_ip(&app, &headers, peer.0),
        20,
        10 * MINUTE_MS,
    )?;
    let hash = sha256_hex(body.proof_id.as_bytes());
    let minimum = now_ms() - PROOF_TTL_MS;
    let lookup = hash.clone();
    type ProofRow = (
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        String,
    );
    let found: Option<ProofRow> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT kind, subject, handle, code, fetch_url, person_id, avatar_url FROM proofs WHERE id_hash = ?1 AND created_at >= ?2",
                params![lookup, minimum],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            )
            .optional()
        })
        .await?;
    let (kind, subject, handle, code, fetch_url, person, avatar_url) = found
        .ok_or_else(|| ApiError::BadRequest("Час перевірки минув. Почніть спочатку.".into()))?;
    let profile = RemoteProfile {
        subject: subject.clone(),
        handle: handle.clone(),
        fetch_url,
        avatar_url: avatar_url.clone(),
    };
    let verified = match kind.as_str() {
        "bluesky" => proofs::verify_bluesky(&app.guarded, &profile, &code).await,
        "forge" => proofs::verify_forge(&app.guarded, &profile, &code).await,
        "domain" => proofs::verify_domain(&app.guarded, &profile, &code).await,
        _ => proofs::verify_fediverse(&app.guarded, &profile, &code).await,
    };
    verified.map_err(proof_error)?;
    app.db
        .run(move |db| {
            db.execute("DELETE FROM proofs WHERE id_hash = ?1", [hash])
                .map(|_| ())
        })
        .await?;
    let suggested = handle.split('@').next().unwrap_or("Глядач").to_owned();
    let external = ExternalProfile {
        provider: kind,
        subject,
        handle,
        display_name: suggested,
        avatar_url,
        email: None,
    };
    let response = complete_identity(&app, &headers, external, person).await?;
    // The page continues with a JSON result; the redirect target only carries the outcome.
    let location = response
        .headers()
        .get(header::LOCATION)
        .map_or(&b""[..], HeaderValue::as_bytes);
    if location.ends_with(b"login_error=taken") {
        return Err(ApiError::BadRequest(
            "Цей акаунт уже прив'язано до іншої особи.".into(),
        ));
    }
    if location.ends_with(b"login_error=owner") {
        return Err(ApiError::BadRequest(
            "Власник входить лише за паролем.".into(),
        ));
    }
    if location.ends_with(b"login_error=banned") {
        return Err(ApiError::BadRequest(BANNED_TEXT.into()));
    }
    let mut answer = Json(json!({ "ok": true })).into_response();
    for cookie in response.headers().get_all(header::SET_COOKIE) {
        answer
            .headers_mut()
            .append(header::SET_COOKIE, cookie.clone());
    }
    Ok(answer)
}

impl From<LoginError> for ApiError {
    fn from(error: LoginError) -> Self {
        match error {
            LoginError::App(error) => AppError::into(error),
            other => Self::BadRequest(other.to_string()),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn password_checks_take_turns_and_a_long_queue_is_turned_away() {
        let mut held = Vec::new();
        for _ in 0..HASHING_AT_ONCE {
            held.push(HASHING.acquire().await.unwrap());
        }
        let waited = hashing_slot(std::time::Duration::from_millis(50)).await;
        assert!(matches!(waited, Err(ApiError::TooMany)));
        drop(held);
        assert!(
            hashing_slot(std::time::Duration::from_millis(50))
                .await
                .is_ok()
        );
    }
}
