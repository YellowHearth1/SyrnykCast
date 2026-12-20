//! Owner security settings: password, second factor and key reminders.
//!
//! The password and the second factor change only on the computer running the server, even when
//! the owner may otherwise sign in through the public address. Someone holding a stolen session
//! there therefore cannot lock the owner out or weaken the sign-in.

use super::admin::store_settings;
use super::auth::{check_new_password, new_password_hash, owner_credentials, password_matches};
use super::local::is_local;
use super::{
    ApiError, ApiResult, Peer, client_ip, limit, read_cookie, require_owner_session, session_cookie,
};
use crate::app::App;
use crate::crypto::sha256_hex;
use crate::security::{self, LoginCheck};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const MINUTE_MS: u64 = 60_000;

/// The owner's session, accepted only through the server's own computer.
async fn require_local_owner(app: &App, headers: &HeaderMap) -> ApiResult<crate::people::Viewer> {
    let owner = require_owner_session(app, headers).await?;
    if is_local(app) {
        Ok(owner)
    } else {
        Err(ApiError::LocalOnly)
    }
}

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/admin/security", get(overview))
        .route("/api/v1/admin/security/totp/start", post(start))
        .route("/api/v1/admin/security/totp/confirm", post(confirm))
        .route("/api/v1/admin/security/totp/disable", post(disable))
        .route("/api/v1/admin/security/remote", put(set_remote_access))
        .route("/api/v1/admin/security/networks", put(set_networks))
        .route("/api/v1/admin/security/password", post(change_password))
        .route(
            "/api/v1/admin/security/github-token",
            post(save_token).delete(remove_token),
        )
        .route("/api/v1/admin/security/sessions", get(sessions))
        .route("/api/v1/admin/security/keys", get(key_review))
        .route("/api/v1/admin/security/sessions/{id}", delete(end_session))
}

/// Owner sign-ins the panel lists.
const LOGINS_SHOWN: u32 = 20;
/// Hex characters of a session's public id.
const SESSION_ID_CHARS: usize = 16;

/// A session's id for the panel: derived from the stored hash, so it opens nothing by itself.
fn session_id(token_hash: &str) -> String {
    sha256_hex(token_hash.as_bytes())[..SESSION_ID_CHARS].to_owned()
}

fn current_hash(app: &App, headers: &HeaderMap) -> String {
    read_cookie(headers, session_cookie(app))
        .map(|token| sha256_hex(token.as_bytes()))
        .unwrap_or_default()
}

/// The owner's open sessions and the latest owner sign-ins with where they came from.
async fn sessions(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_owner_session(&app, &headers).await?;
    let current = current_hash(&app, &headers);
    let now = syrnyk_bridge::now_ms();
    let (open, logins) = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT token_hash, created_at, expires_at FROM sessions
                 WHERE person_id = ?1 AND expires_at > ?2 ORDER BY created_at DESC",
            )?;
            let open = statement
                .query_map(rusqlite::params![owner.id, now], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let mut statement = db.prepare(
                "SELECT at, target FROM audit WHERE action = 'owner_login' ORDER BY id DESC LIMIT ?1",
            )?;
            let logins = statement
                .query_map([LOGINS_SHOWN], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((open, logins))
        })
        .await?;
    let open: Vec<Value> = open
        .into_iter()
        .map(|(hash, created, expires)| {
            json!({ "id": session_id(&hash), "created_at": created, "expires_at": expires, "current": hash == current })
        })
        .collect();
    let logins: Vec<Value> = logins
        .into_iter()
        .map(|(at, place)| json!({ "at": at, "place": place }))
        .collect();
    Ok(Json(json!({ "sessions": open, "logins": logins })))
}

/// The planned review of the owner's password and stream keys (Етап 9б): when each last changed,
/// taken from the audit log, and which are due for a change. No secret leaves the server.
async fn key_review(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner_session(&app, &headers).await?;
    Ok(Json(json!({ "keys": reviewed_keys(&app).await? })))
}

/// Each secret in the review with its age, oldest rules first: the password, the stream key and the
/// relaying keys that are set.
async fn reviewed_keys(app: &App) -> ApiResult<Vec<Value>> {
    let rows = app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT action, target, MAX(at) FROM audit WHERE action IN
                 ('owner_created', 'password_changed', 'stream_key_rotated',
                  'restream_key_saved', 'restream_key_removed')
                 GROUP BY action, target",
            )?;
            statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .await?;
    let last = |action: &str, target: Option<&str>| {
        rows.iter()
            .filter(|(name, place, _)| {
                name == action && target.is_none_or(|target| place == target)
            })
            .map(|(_, _, at)| *at)
            .max()
    };
    let now = syrnyk_bridge::now_ms();
    let set_up = last("owner_created", None).unwrap_or(now);
    let entry = |kind: &str, changed: Option<i64>, days: i64| {
        let (since, age, due) = security::key_age(changed, set_up, now, days);
        json!({ "kind": kind, "since": since, "changed": changed.is_some(), "days": age, "review_days": days, "due": due })
    };
    let mut keys = vec![
        entry(
            "password",
            last("password_changed", None),
            security::PASSWORD_REVIEW_DAYS,
        ),
        entry(
            "stream_key",
            last("stream_key_rotated", None),
            security::STREAM_KEY_REVIEW_DAYS,
        ),
    ];
    for platform in ["twitch", "youtube"] {
        let saved = last("restream_key_saved", Some(platform));
        let removed = last("restream_key_removed", Some(platform));
        if saved.is_some_and(|saved| removed.is_none_or(|removed| saved > removed)) {
            keys.push(entry(
                &format!("restream_{platform}"),
                saved,
                security::RESTREAM_KEY_REVIEW_DAYS,
            ));
        }
    }
    Ok(keys)
}

/// Ends one of the owner's other sessions, from any address: closing a stolen session must not
/// wait until the owner reaches the server's computer. The current one ends with «Вийти».
async fn end_session(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let owner = require_owner_session(&app, &headers).await?;
    let current = current_hash(&app, &headers);
    if session_id(&current) == id {
        return Err(ApiError::BadRequest(
            "Це ваш поточний сеанс. Щоб завершити його, натисніть «Вийти».".into(),
        ));
    }
    let person = owner.id.clone();
    let ended = app
        .db
        .run(move |db| {
            let hashes = db
                .prepare("SELECT token_hash FROM sessions WHERE person_id = ?1")?
                .query_map([&person], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            let Some(hash) = hashes.into_iter().find(|hash| session_id(hash) == id) else {
                return Ok(false);
            };
            db.execute(
                "DELETE FROM sessions WHERE person_id = ?1 AND token_hash = ?2",
                (person, hash),
            )
            .map(|changed| changed > 0)
        })
        .await?;
    if !ended {
        return Err(ApiError::NotFound);
    }
    app.audit(&owner.display_name, "owner_session_ended", "", "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn overview(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_owner_session(&app, &headers).await?;
    Ok(Json(json!({
        "enabled": security::is_enabled(&app).await?,
        "must_enroll": security::must_enroll(&app).await?,
        "local": is_local(&app),
        "local_url": app.config.local_url(),
        "remote_access": app.site().owner_remote_access,
        "networks": app.site().owner_networks,
        "keys_due": reviewed_keys(&app).await?.iter().filter(|key| key["due"] == true).count(),
        "recovery_left": security::recovery_left(&app).await?,
        "github": security::github_reminder(&app).await?,
    })))
}

async fn start(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let owner = require_local_owner(&app, &headers).await?;
    if security::is_enabled(&app).await? {
        return Err(ApiError::BadRequest(
            "Двофакторний вхід уже ввімкнено.".into(),
        ));
    }
    Ok(Json(
        security::begin_enrollment(&app, &owner.display_name).await?,
    ))
}

/// Signs out every other browser of the owner.
async fn end_other_sessions(app: &App, headers: &HeaderMap, person: String) -> ApiResult<()> {
    let current = current_hash(app, headers);
    app.db
        .run(move |db| {
            db.execute(
                "DELETE FROM sessions WHERE person_id = ?1 AND token_hash <> ?2",
                (person, current),
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

async fn save_remote_access(app: &App, enabled: bool) -> ApiResult<()> {
    let mut settings = (*app.site()).clone();
    settings.owner_remote_access = enabled;
    app.save_setting("site", &settings).await?;
    store_settings(app, settings);
    Ok(())
}

#[derive(Deserialize)]
struct NetworksBody {
    networks: Vec<String>,
}

/// One entry of the owner's list: a network such as `203.0.113.0/24` or a single address.
fn parse_network(entry: &str) -> Option<ipnet::IpNet> {
    let entry = entry.trim();
    entry
        .parse::<ipnet::IpNet>()
        .ok()
        .or_else(|| {
            entry
                .parse::<std::net::IpAddr>()
                .ok()
                .map(|ip| ipnet::IpNet::from(ip.to_canonical()))
        })
        .map(|network| network.trunc())
}

/// Sets the addresses the owner may sign in from through the public address. Changes only on the
/// server itself, so a stolen session can neither widen the list nor lock the owner out.
async fn set_networks(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<NetworksBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_local_owner(&app, &headers).await?;
    let mut networks: Vec<ipnet::IpNet> = Vec::new();
    for entry in body
        .networks
        .iter()
        .filter(|entry| !entry.trim().is_empty())
    {
        let Some(network) = parse_network(entry) else {
            let shown: String = entry.trim().chars().take(60).collect();
            return Err(ApiError::BadRequest(format!(
                "«{shown}» не схоже на адресу чи мережу. Приклади: 203.0.113.7 або 203.0.113.0/24."
            )));
        };
        if !networks.contains(&network) {
            networks.push(network);
        }
    }
    if networks.len() > security::MAX_OWNER_NETWORKS {
        return Err(ApiError::BadRequest(format!(
            "Можна вказати щонайбільше {} адрес чи мереж.",
            security::MAX_OWNER_NETWORKS
        )));
    }
    let mut settings = (*app.site()).clone();
    settings.owner_networks.clone_from(&networks);
    app.save_setting("site", &settings).await?;
    store_settings(&app, settings);
    // Moderators read the audit log too, so it keeps only how many entries there are, never the
    // owner's own addresses.
    app.audit(
        &owner.display_name,
        "owner_networks_changed",
        "owner",
        &networks.len().to_string(),
    )
    .await?;
    crate::webhooks::notify_owner_access(
        &app,
        "owner_networks_changed",
        if networks.is_empty() {
            "Власник прибрав список дозволених адрес: вхід через інтернет можливий з будь-якої адреси."
        } else {
            "Власник змінив список адрес, з яких можна входити в панель через інтернет."
        },
    );
    Ok(Json(json!({ "networks": networks })))
}

#[derive(Deserialize)]
struct RemoteBody {
    enabled: bool,
}

/// Turning remote access on is possible only on the server itself and only with the second
/// factor. Turning it off works from anywhere, so a lost phone can be answered at once.
async fn set_remote_access(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<RemoteBody>,
) -> ApiResult<Json<Value>> {
    let owner = require_owner_session(&app, &headers).await?;
    if body.enabled {
        if !is_local(&app) {
            return Err(ApiError::LocalOnly);
        }
        if !security::is_enabled(&app).await? {
            return Err(ApiError::BadRequest(
                "Спершу ввімкніть двофакторний вхід.".into(),
            ));
        }
    }
    save_remote_access(&app, body.enabled).await?;
    if !body.enabled {
        end_other_sessions(&app, &headers, owner.id.clone()).await?;
    }
    let action = if body.enabled {
        "owner_remote_on"
    } else {
        "owner_remote_off"
    };
    app.audit(&owner.display_name, action, "owner", "").await?;
    crate::webhooks::notify_owner_access(
        &app,
        action,
        if body.enabled {
            "Вхід власника через інтернет дозволено."
        } else {
            "Вхід власника через інтернет закрито."
        },
    );
    Ok(Json(json!({ "remote_access": body.enabled })))
}

#[derive(Deserialize)]
struct CodeBody {
    code: String,
}

async fn confirm(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<CodeBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "totp",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let owner = require_local_owner(&app, &headers).await?;
    if security::is_enabled(&app).await? {
        return Err(ApiError::BadRequest(
            "Двофакторний вхід уже ввімкнено.".into(),
        ));
    }
    let codes = security::confirm_enrollment(&app, &body.code)
        .await?
        .ok_or_else(|| {
            ApiError::BadRequest(
                "Код не підходить. Перевірте час на телефоні й спробуйте новий код.".into(),
            )
        })?;
    // Other browsers signed in with the password alone must sign in again.
    end_other_sessions(&app, &headers, owner.id.clone()).await?;
    app.audit(&owner.display_name, "2fa_enabled", "owner", "")
        .await?;
    Ok(Json(json!({ "recovery_codes": codes })))
}

#[derive(Deserialize)]
struct DisableBody {
    password: String,
    code: String,
}

async fn disable(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<DisableBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "totp",
        client_ip(&app, &headers, peer.0),
        10,
        MINUTE_MS,
    )?;
    let owner = require_local_owner(&app, &headers).await?;
    let (_, hash) = owner_credentials(&app).await?.ok_or(ApiError::Forbidden)?;
    if !password_matches(body.password, hash).await? {
        return Err(ApiError::BadRequest("Неправильний пароль.".into()));
    }
    if security::verify_login(&app, &body.code).await? != LoginCheck::Accepted {
        return Err(ApiError::BadRequest("Код не підходить.".into()));
    }
    security::disable(&app).await?;
    // Remote sign-in is allowed only together with the second factor.
    if app.site().owner_remote_access {
        save_remote_access(&app, false).await?;
    }
    app.audit(&owner.display_name, "2fa_disabled", "owner", "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct PasswordBody {
    current_password: String,
    new_password: String,
    #[serde(default)]
    code: String,
}

/// Replaces the owner's password. Needs the old password and, when it is on, the second factor.
async fn change_password(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<PasswordBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "password",
        client_ip(&app, &headers, peer.0),
        5,
        MINUTE_MS,
    )?;
    let owner = require_local_owner(&app, &headers).await?;
    check_new_password(&body.new_password)?;
    let (person, hash) = owner_credentials(&app).await?.ok_or(ApiError::Forbidden)?;
    if !password_matches(body.current_password, hash).await? {
        return Err(ApiError::BadRequest("Неправильний поточний пароль.".into()));
    }
    if security::is_enabled(&app).await?
        && security::verify_login(&app, &body.code).await? != LoginCheck::Accepted
    {
        return Err(ApiError::BadRequest("Код не підходить.".into()));
    }
    let new_hash = new_password_hash(body.new_password).await?;
    let id = person.clone();
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE people SET password_hash = ?1 WHERE id = ?2",
                (new_hash, id),
            )
            .map(|_| ())
        })
        .await?;
    // Whoever knew the old password must not stay signed in elsewhere.
    end_other_sessions(&app, &headers, person).await?;
    app.audit(&owner.display_name, "password_changed", "owner", "")
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct TokenBody {
    token: String,
}

async fn save_token(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<TokenBody>,
) -> ApiResult<Json<Value>> {
    limit(
        &app,
        "github_token",
        client_ip(&app, &headers, peer.0),
        6,
        MINUTE_MS,
    )?;
    let owner = super::require_owner(&app, &headers).await?;
    security::remember_github_token(&app, &body.token)
        .await?
        .map_err(|message| ApiError::BadRequest(message.to_owned()))?;
    app.audit(&owner.display_name, "github_token_checked", "owner", "")
        .await?;
    Ok(Json(security::github_reminder(&app).await?))
}

async fn remove_token(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    super::require_owner(&app, &headers).await?;
    security::forget_github_token(&app).await?;
    Ok(Json(json!({ "ok": true })))
}
