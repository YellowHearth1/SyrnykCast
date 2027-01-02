//! The streamer's tools: a card for each person, announcements and chat modes on every platform.

use super::{ApiError, ApiResult, Peer, client_ip, limit, require_permission};
use crate::app::{App, AppError};
use crate::chat;
use crate::chat_search;
use crate::linked::load_account;
use crate::moderation::{self, PlatformResult, Target};
use crate::people::{self, Viewer};
use crate::user_tools::{Links, Person, Rights, tools_for};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, PoisonError};
use syrnyk_bridge::{AccountKind, BridgeError, ChatModes, ModerationCommand};
use syrnyk_core::chat::{AuthorBadge, NoticeKind, Platform};
use syrnyk_core::relay::format_announcement;
use syrnyk_core::roles::{BuiltinRole, Permission};

const MAX_ANNOUNCEMENT_CHARS: usize = 500;
const MAX_REASON_CHARS: usize = 300;
const DEFAULT_WARNING: &str = "Будь ласка, дотримуйтесь правил чату.";
/// Actions of this kind a person may start per minute.
const ACTIONS_PER_MINUTE: usize = 30;
const MINUTE_MS: u64 = 60_000;

pub(super) fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/v1/mod/user", get(user_card))
        .route("/api/v1/mod/user/action", post(user_action))
        .route("/api/v1/mod/messages", get(search_messages))
        .route("/api/v1/mod/announce", post(announce))
        .route("/api/v1/mod/clear-chat", post(clear_chat))
        .route("/api/v1/mod/chat-modes", put(chat_modes))
        .route("/api/v1/mod/marker", post(mark_moment))
        .route("/api/v1/mod/marker/{at}", delete(unmark_moment))
        .route(
            "/api/v1/mod/raid-guard",
            get(raid_guard).post(set_raid_guard),
        )
}

/// A platform's refusal in words that say what to do.
pub(super) fn explain(error: &BridgeError) -> String {
    match error {
        BridgeError::Reauthorize => {
            "Підключіть цей акаунт ще раз на вкладці «Бот і платформи».".into()
        }
        BridgeError::Rejected { status, detail, .. }
            if matches!(status, 401 | 403) && detail.to_lowercase().contains("scope") =>
        {
            "Бракує нового дозволу. Підключіть акаунт ще раз на вкладці «Бот і платформи».".into()
        }
        BridgeError::Rejected { status: 403, .. } => {
            "Платформа не дозволила цю дію. Перевірте, чи бот є модератором каналу.".into()
        }
        other => other.to_string(),
    }
}

fn outcome(platform: Platform, result: Result<Option<String>, String>) -> PlatformResult {
    match result {
        Ok(note) => PlatformResult {
            platform,
            ok: true,
            detail: note.unwrap_or_else(|| "виконано".into()),
        },
        Err(detail) => PlatformResult {
            platform,
            ok: false,
            detail,
        },
    }
}

async fn on_platform(
    app: &App,
    platform: Platform,
    command: ModerationCommand,
) -> Result<Option<String>, String> {
    let bridge = app
        .current_bridge()
        .ok_or_else(|| "Платформу не підключено.".to_owned())?;
    bridge
        .moderate(platform, command)
        .await
        .map_err(|error| explain(&error))
}

fn rights_of(viewer: &Viewer) -> Rights {
    Rights {
        timeout: viewer.can(Permission::Timeout),
        ban: viewer.can(Permission::Ban),
        lift: viewer.can(Permission::LiftSanctions),
        roles: viewer.can(Permission::ManageRoles),
        stream: viewer.can(Permission::ManageStream),
    }
}

async fn scopes_of(app: &App, kind: AccountKind) -> Result<Option<Vec<String>>, AppError> {
    Ok(load_account(app, kind)
        .await?
        .map(|account| account.tokens.scopes))
}

async fn current_links(app: &App) -> Result<Links, AppError> {
    let youtube_live = app
        .connections
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&Platform::YouTube)
        .is_some_and(|(connected, _)| *connected);
    Ok(Links {
        twitch_bot: scopes_of(app, AccountKind::TwitchBot).await?,
        twitch_channel: scopes_of(app, AccountKind::TwitchBroadcaster).await?,
        youtube_bot: load_account(app, AccountKind::YouTubeBot).await?.is_some(),
        youtube_live,
    })
}

#[derive(Deserialize)]
struct UserRef {
    platform: Platform,
    id: String,
}

struct Seen {
    name: String,
    handle: String,
    is_owner: bool,
    is_moderator: bool,
    is_vip: bool,
    first_ms: i64,
    last_ms: i64,
    messages: i64,
}

async fn seen_account(app: &App, platform: Platform, id: String) -> Result<Option<Seen>, AppError> {
    let name = platform.as_str();
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT author_name, author_handle, is_owner, is_moderator, author_badges, first_ms, last_ms, total FROM (
                   SELECT author_name, author_handle, is_owner, is_moderator, author_badges,
                     MIN(sent_at) OVER () AS first_ms, MAX(sent_at) OVER () AS last_ms, COUNT(*) OVER () AS total
                   FROM messages WHERE platform = ?1 AND author_id = ?2 AND notice IS NULL
                   ORDER BY sent_at DESC LIMIT 1)",
                (name, id),
                |row| {
                    let badges: String = row.get(4)?;
                    let badges: Vec<AuthorBadge> = serde_json::from_str(&badges).unwrap_or_default();
                    Ok(Seen {
                        name: row.get(0)?,
                        handle: row.get(1)?,
                        is_owner: row.get(2)?,
                        is_moderator: row.get(3)?,
                        is_vip: badges.contains(&AuthorBadge::Vip),
                        first_ms: row.get(5)?,
                        last_ms: row.get(6)?,
                        messages: row.get(7)?,
                    })
                },
            )
            .optional()
        })
        .await?)
}

/// The site profile behind an account, if the person linked one.
async fn profile_of(app: &App, platform: Platform, id: &str) -> Result<Option<Viewer>, AppError> {
    let person = if platform == Platform::SyrnykCast {
        Some(id.to_owned())
    } else {
        let (name, account) = (platform.as_str(), id.to_owned());
        app.db
            .run(move |db| {
                db.query_row(
                    "SELECT person_id FROM platform_links WHERE platform = ?1 AND platform_user_id = ?2",
                    (name, account),
                    |row| row.get(0),
                )
                .optional()
            })
            .await?
    };
    match person {
        Some(person) => people::viewer_by_id(app, person).await,
        None => Ok(None),
    }
}

/// Ids of the sanctions that currently apply to this account or its profile.
async fn active_sanctions(
    app: &App,
    platform: Platform,
    id: String,
    person: Option<String>,
) -> Result<Vec<String>, AppError> {
    let (name, now) = (platform.as_str(), syrnyk_bridge::now_ms());
    Ok(app
        .db
        .run(move |db| {
            let mut rows = db.prepare(
                "SELECT id FROM sanctions WHERE lifted_at IS NULL AND (expires_at IS NULL OR expires_at > ?1)
                 AND ((platform = ?2 AND platform_user_id = ?3) OR (?4 IS NOT NULL AND person_id = ?4))",
            )?;
            rows.query_map(params![now, name, id, person], |row| row.get(0))?
                .collect()
        })
        .await?)
}

fn target_of(reference: &UserRef, name: String) -> Target {
    if reference.platform == Platform::SyrnykCast {
        Target::Person {
            id: reference.id.clone(),
        }
    } else {
        Target::Account {
            platform: reference.platform,
            platform_user_id: reference.id.clone(),
            display_name: name,
        }
    }
}

fn has_role(profile: Option<&Viewer>, role: BuiltinRole) -> bool {
    profile.is_some_and(|viewer| viewer.roles.iter().any(|known| known == role.id()))
}

async fn user_card(
    State(app): State<Arc<App>>,
    Query(reference): Query<UserRef>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    let seen = seen_account(&app, reference.platform, reference.id.clone()).await?;
    let profile = profile_of(&app, reference.platform, &reference.id).await?;
    let name = seen
        .as_ref()
        .map(|seen| seen.name.clone())
        .or_else(|| profile.as_ref().map(|person| person.display_name.clone()))
        .ok_or(ApiError::NotFound)?;
    let sanctions = active_sanctions(
        &app,
        reference.platform,
        reference.id.clone(),
        profile.as_ref().map(|person| person.id.clone()),
    )
    .await?;
    let target = target_of(&reference, name.clone());
    let site_owner = has_role(profile.as_ref(), BuiltinRole::Owner);
    let person = Person {
        is_owner: site_owner || seen.as_ref().is_some_and(|seen| seen.is_owner),
        is_moderator: seen.as_ref().is_some_and(|seen| seen.is_moderator),
        is_vip: seen.as_ref().is_some_and(|seen| seen.is_vip),
        sanctioned: !sanctions.is_empty(),
        protected: !moderation::may_target(&app, &actor, &target).await?,
        has_profile: profile.is_some(),
        site_moderator: has_role(profile.as_ref(), BuiltinRole::Moderator),
        site_vip: has_role(profile.as_ref(), BuiltinRole::Vip),
    };
    let links = current_links(&app).await?;
    // Only those who can change the points see how many there are.
    let points = match &profile {
        Some(person) if actor.can(Permission::ManageRewards) => {
            Some(crate::rewards::balance(&app, &person.id).await?)
        }
        _ => None,
    };
    let accounts = match &profile {
        Some(person) => people::identities(&app, person.id.clone()).await?,
        None => Vec::new(),
    };
    Ok(Json(json!({
        "platform": reference.platform,
        "id": reference.id,
        "name": name,
        "handle": seen.as_ref().map(|seen| seen.handle.clone()).unwrap_or_default(),
        "first_seen_ms": seen.as_ref().map(|seen| seen.first_ms),
        "last_seen_ms": seen.as_ref().map(|seen| seen.last_ms),
        "messages": seen.as_ref().map_or(0, |seen| seen.messages),
        "is_owner": person.is_owner,
        "is_moderator": person.is_moderator,
        "is_vip": person.is_vip,
        "sanctioned": person.sanctioned,
        "profile": profile.as_ref().map(|person| json!({
            "id": person.id, "name": person.display_name, "roles": person.roles, "avatar": person.avatar,
        })),
        "accounts": accounts,
        "points": points,
        "tools": tools_for(reference.platform, person, rights_of(&actor), &links),
    })))
}

#[derive(Deserialize)]
struct MessagesQuery {
    /// Words that a message or its author's name must have.
    #[serde(default)]
    q: String,
    /// With `author`: only messages of this account.
    platform: Option<Platform>,
    author: Option<String>,
    /// Where an earlier answer stopped.
    before: Option<String>,
}

/// Searches of this kind a person may start per minute.
const SEARCHES_PER_MINUTE: usize = 60;

/// Search in the kept chat: the Studio's «Пошук у чаті» and the messages in a person's card.
async fn search_messages(
    State(app): State<Arc<App>>,
    Query(query): Query<MessagesQuery>,
    peer: Peer,
    headers: HeaderMap,
) -> ApiResult<Json<chat_search::Page>> {
    require_permission(&app, &headers, Permission::DeleteMessages).await?;
    limit(
        &app,
        "chat-search",
        client_ip(&app, &headers, peer.0),
        SEARCHES_PER_MINUTE,
        MINUTE_MS,
    )?;
    let search = chat_search::Search::new(&query.q, query.platform.zip(query.author));
    if search.is_empty() {
        return Err(ApiError::BadRequest("Напишіть, що шукати.".into()));
    }
    Ok(Json(
        chat_search::find(&app, search, query.before.as_deref()).await?,
    ))
}

#[derive(Deserialize)]
struct ActionBody {
    platform: Platform,
    id: String,
    /// Where the action takes effect; differs from `platform` for roles on this site.
    on: Platform,
    action: String,
    #[serde(default)]
    reason: String,
}

async fn set_site_role(
    app: &App,
    actor: &Viewer,
    profile: Option<Viewer>,
    role: BuiltinRole,
    grant: bool,
) -> Result<Option<String>, String> {
    let person = profile.ok_or_else(|| "У цієї людини немає профілю на сайті.".to_owned())?;
    if !actor.can(Permission::ManageRoles) {
        return Err("Немає права змінювати ролі.".into());
    }
    if person.is_owner() {
        return Err("Роль власника змінювати не можна.".into());
    }
    let (id, role_id) = (person.id.clone(), role.id());
    app.db
        .run(move |db| {
            if grant {
                db.execute(
                    "INSERT OR IGNORE INTO person_roles (person_id, role_id) VALUES (?1, ?2)",
                    (id, role_id),
                )
            } else {
                db.execute(
                    "DELETE FROM person_roles WHERE person_id = ?1 AND role_id = ?2",
                    (id, role_id),
                )
            }
            .map(|_| ())
        })
        .await
        .map_err(|_| "Не вдалося змінити роль.".to_owned())?;
    crate::sessions::changed(app, &person.id);
    Ok(None)
}

fn needs(actor: &Viewer, permission: Permission) -> Result<(), String> {
    if actor.can(permission) {
        Ok(())
    } else {
        Err("У вас немає такого права.".into())
    }
}

/// Tells the other places that the streamer recommends a Twitch channel.
async fn share_channel(app: &App, actor: &Viewer, name: &str) {
    let text = format!("Рекомендуємо канал {name} на Twitch");
    if let Err(error) =
        chat::publish_site_notice(app, &actor.display_name, &text, NoticeKind::Announcement).await
    {
        tracing::warn!(%error, "could not show a shoutout on the site");
    }
    if let Some(line) = format_announcement(&text, Platform::YouTube, &app.word_rules()) {
        // YouTube has no shoutouts; if this line fails, the Twitch shoutout still stands.
        let _ = on_platform(
            app,
            Platform::YouTube,
            ModerationCommand::Announce { text: line },
        )
        .await;
    }
}

async fn run_action(
    app: &App,
    actor: &Viewer,
    body: &ActionBody,
) -> Result<Option<String>, String> {
    let account = body.id.clone();
    let reference = UserRef {
        platform: body.platform,
        id: body.id.clone(),
    };
    let seen = seen_account(app, body.platform, body.id.clone())
        .await
        .map_err(|_| "Не вдалося прочитати дані.".to_owned())?;
    let name = seen
        .as_ref()
        .map_or_else(String::new, |seen| seen.name.clone());
    let profile = profile_of(app, body.platform, &body.id)
        .await
        .map_err(|_| "Не вдалося прочитати дані.".to_owned())?;
    let platform_action = body.on != Platform::SyrnykCast && body.on == body.platform;
    let command = match body.action.as_str() {
        "warn" if platform_action => {
            needs(actor, Permission::Timeout)?;
            let target = target_of(&reference, name.clone());
            if !moderation::may_target(app, actor, &target)
                .await
                .unwrap_or(false)
            {
                return Err("Цю особу не можна попередити.".into());
            }
            let reason: String = body.reason.trim().chars().take(MAX_REASON_CHARS).collect();
            ModerationCommand::Warn {
                platform_user_id: account,
                reason: if reason.is_empty() {
                    DEFAULT_WARNING.to_owned()
                } else {
                    reason
                },
            }
        }
        "add_moderator" if platform_action => {
            needs(actor, Permission::ManageRoles)?;
            ModerationCommand::AddModerator {
                platform_user_id: account,
            }
        }
        "remove_moderator" if platform_action => {
            needs(actor, Permission::ManageRoles)?;
            ModerationCommand::RemoveModerator {
                platform_user_id: account,
            }
        }
        "add_vip" if body.on == Platform::Twitch && platform_action => {
            needs(actor, Permission::ManageRoles)?;
            ModerationCommand::AddVip {
                platform_user_id: account,
            }
        }
        "remove_vip" if body.on == Platform::Twitch && platform_action => {
            needs(actor, Permission::ManageRoles)?;
            ModerationCommand::RemoveVip {
                platform_user_id: account,
            }
        }
        "shoutout" if body.on == Platform::Twitch && platform_action => {
            needs(actor, Permission::ManageStream)?;
            let result = on_platform(
                app,
                Platform::Twitch,
                ModerationCommand::Shoutout {
                    platform_user_id: account,
                },
            )
            .await?;
            share_channel(app, actor, &name).await;
            return Ok(result);
        }
        "unban" => {
            needs(actor, Permission::LiftSanctions)?;
            let person = profile.as_ref().map(|person| person.id.clone());
            let ids = active_sanctions(app, body.platform, account, person)
                .await
                .map_err(|_| "Не вдалося прочитати покарання.".to_owned())?;
            for id in ids {
                moderation::lift(app, &actor.display_name, id)
                    .await
                    .map_err(|_| "Не вдалося зняти покарання.".to_owned())?;
            }
            return Ok(None);
        }
        "add_site_moderator" | "remove_site_moderator" => {
            let grant = body.action.starts_with("add");
            return set_site_role(app, actor, profile, BuiltinRole::Moderator, grant).await;
        }
        "add_site_vip" | "remove_site_vip" => {
            let grant = body.action.starts_with("add");
            return set_site_role(app, actor, profile, BuiltinRole::Vip, grant).await;
        }
        _ => return Err("Ця дія тут недоступна.".into()),
    };
    on_platform(app, body.on, command).await
}

async fn user_action(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<ActionBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::DeleteMessages).await?;
    limit(
        &app,
        "mod_tools",
        client_ip(&app, &headers, peer.0),
        ACTIONS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let result = run_action(&app, &actor, &body).await;
    if result.is_ok() {
        let target = format!("{}:{}", body.platform.as_str(), body.id);
        app.audit(&actor.display_name, &body.action, &target, "")
            .await?;
    }
    Ok(Json(json!({ "result": outcome(body.on, result) })))
}

#[derive(Deserialize)]
struct AnnounceBody {
    text: String,
    platforms: Vec<Platform>,
}

async fn announce(
    State(app): State<Arc<App>>,
    peer: Peer,
    headers: HeaderMap,
    Json(body): Json<AnnounceBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageStream).await?;
    limit(
        &app,
        "mod_tools",
        client_ip(&app, &headers, peer.0),
        ACTIONS_PER_MINUTE,
        MINUTE_MS,
    )?;
    let text = body.text.trim();
    if text.is_empty() || text.chars().count() > MAX_ANNOUNCEMENT_CHARS {
        return Err(ApiError::BadRequest(format!(
            "Оголошення має містити від 1 до {MAX_ANNOUNCEMENT_CHARS} символів."
        )));
    }
    let rules = app.word_rules();
    let mut results = Vec::new();
    for platform in body.platforms {
        let result = if platform == Platform::SyrnykCast {
            chat::publish_site_notice(&app, &actor.display_name, text, NoticeKind::Announcement)
                .await
                .map(|()| None)
                .map_err(|_| "Не вдалося опублікувати.".to_owned())
        } else if let Some(line) = format_announcement(text, platform, &rules) {
            on_platform(&app, platform, ModerationCommand::Announce { text: line }).await
        } else {
            Err("Текст не пройшов фільтр слів цієї платформи.".into())
        };
        results.push(outcome(platform, result));
    }
    app.audit(&actor.display_name, "announcement", "chat", "")
        .await?;
    Ok(Json(json!({ "results": results })))
}

#[derive(Deserialize)]
struct ClearBody {
    platforms: Vec<Platform>,
}

async fn clear_chat(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<ClearBody>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::Ban).await?;
    let mut results = Vec::new();
    for platform in body.platforms {
        let result = if platform == Platform::SyrnykCast {
            moderation::clear_platform(&app, Platform::SyrnykCast, &actor.display_name)
                .await
                .map(|()| None)
                .map_err(|_| "Не вдалося очистити чат.".to_owned())
        } else {
            on_platform(&app, platform, ModerationCommand::ClearChat).await
        };
        results.push(outcome(platform, result));
    }
    app.audit(&actor.display_name, "clear_chat", "chat", "")
        .await?;
    Ok(Json(json!({ "results": results })))
}

async fn chat_modes(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(modes): Json<ChatModes>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageBot).await?;
    let mut results = Vec::new();
    if let Some(seconds) = modes.slow_seconds {
        let mut settings = (*app.site()).clone();
        settings.slow_mode_seconds = seconds;
        settings.sanitize();
        app.save_setting("site", &settings).await?;
        super::admin::store_settings(&app, settings);
        results.push(outcome(Platform::SyrnykCast, Ok(None)));
    }
    let result = on_platform(
        &app,
        Platform::Twitch,
        ModerationCommand::SetChatModes(modes),
    )
    .await;
    results.push(outcome(Platform::Twitch, result));
    results.push(outcome(
        Platform::YouTube,
        Err("YouTube не дає змінювати режими чату через API.".into()),
    ));
    app.audit(&actor.display_name, "chat_modes", "chat", "")
        .await?;
    Ok(Json(json!({ "results": results })))
}

#[derive(Deserialize)]
struct Moment {
    #[serde(default)]
    name: String,
}

/// Marks the moment on the air: it becomes a chapter of the recording.
async fn mark_moment(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(moment): Json<Moment>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageStream).await?;
    let at = crate::chapters::mark(&app, &moment.name)
        .await
        .map_err(|error| match error {
            crate::chapters::MarkError::Internal(error) => ApiError::from(error),
            refused => ApiError::BadRequest(refused.to_string()),
        })?;
    app.audit(&actor.display_name, "moment_marked", "stream", "")
        .await?;
    Ok(Json(json!({ "at": at })))
}

async fn unmark_moment(
    State(app): State<Arc<App>>,
    Path(at): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageStream).await?;
    if crate::chapters::unmark(&app, at).await? {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError::NotFound)
    }
}

#[derive(Deserialize)]
struct RaidGuard {
    on: bool,
}

/// Whether «Захист від навали» is on (В-772), for the button in the Studio.
async fn raid_guard(State(app): State<Arc<App>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    require_permission(&app, &headers, Permission::ManageBot).await?;
    let shield = app.site().chat_shield;
    Ok(Json(
        json!({ "raid_guard": shield.raid_guard, "raid_minutes": shield.raid_minutes }),
    ))
}

/// One press turns «Захист від навали» on or off (В-772). The chat learns about it from the bot,
/// so people who suddenly cannot post know why.
async fn set_raid_guard(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(body): Json<RaidGuard>,
) -> ApiResult<Json<Value>> {
    let actor = require_permission(&app, &headers, Permission::ManageBot).await?;
    let mut settings = (*app.site()).clone();
    let changed = settings.chat_shield.raid_guard != body.on;
    settings.chat_shield.raid_guard = body.on;
    settings.sanitize();
    let minutes = settings.chat_shield.raid_minutes;
    if changed {
        app.save_setting("site", &settings).await?;
        super::admin::store_settings(&app, settings);
        app.audit(
            &actor.display_name,
            if body.on {
                "raid_guard_on"
            } else {
                "raid_guard_off"
            },
            "chat",
            "",
        )
        .await?;
        let text = if body.on {
            format!(
                "Увімкнено захист від навали: пишуть лише ті, хто на сайті щонайменше {}, а наліпки й посилання тимчасово вимкнено.",
                syrnyk_core::chat_shield::duration_text(minutes.into())
            )
        } else {
            "Захист від навали вимкнено: чат працює, як звичайно.".to_owned()
        };
        chat::publish_site_notice(&app, &app.site().bot_name, &text, NoticeKind::Other).await?;
    }
    Ok(Json(
        json!({ "raid_guard": body.on, "raid_minutes": minutes }),
    ))
}
