//! Bans, timeouts and message removal across every connected platform.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use crate::people::Viewer;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use syrnyk_bridge::{ModerationCommand, now_ms};
use syrnyk_core::chat::Platform;
use syrnyk_core::roles::{BuiltinRole, Permission};

/// Longest timeout that can be given: 14 days, the Twitch maximum.
pub const MAX_TIMEOUT_SECONDS: u32 = 1_209_600;
const MAX_REASON_CHARS: usize = 300;

/// What is done to the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum SanctionKind {
    /// Permanent ban.
    Ban,
    /// Temporary mute.
    Timeout {
        /// Length.
        seconds: u32,
    },
}

/// Who is affected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Target {
    /// A SyrnykCast person with all linked accounts.
    Person {
        /// Person id.
        id: String,
    },
    /// One platform account.
    Account {
        /// Platform.
        platform: Platform,
        /// Account id.
        platform_user_id: String,
        /// Name at this moment.
        display_name: String,
    },
}

/// A moderation order.
#[derive(Debug, Clone)]
pub struct SanctionRequest {
    /// Target.
    pub target: Target,
    /// Ban or timeout.
    pub kind: SanctionKind,
    /// Explanation for the log.
    pub reason: String,
    /// Where it applies.
    pub platforms: Vec<Platform>,
}

/// Result on one platform, reported honestly to the moderator.
#[derive(Debug, Clone, Serialize)]
pub struct PlatformResult {
    /// Platform.
    pub platform: Platform,
    /// It worked.
    pub ok: bool,
    /// Explanation.
    pub detail: String,
}

/// Result of a moderation order.
#[derive(Debug, Clone, Serialize)]
pub struct SanctionOutcome {
    /// Sanction id, used to lift it.
    pub id: String,
    /// Per-platform results.
    pub results: Vec<PlatformResult>,
}

/// A row of the sanctions list.
#[derive(Debug, Clone, Serialize)]
pub struct SanctionView {
    /// Id.
    pub id: String,
    /// Name.
    pub display_name: String,
    /// `ban` or `timeout`.
    pub kind: String,
    /// Reason.
    pub reason: String,
    /// Origin: manual, filter or a platform.
    pub source: String,
    /// Who did it.
    pub created_by: String,
    /// When.
    pub created_at: i64,
    /// End of a timeout.
    pub expires_at: Option<i64>,
}

/// Linked accounts of a person: `(platform, account id)`.
fn accounts_of(
    db: &rusqlite::Connection,
    person_id: &str,
) -> rusqlite::Result<Vec<(Platform, String)>> {
    let mut statement =
        db.prepare("SELECT platform, platform_user_id FROM platform_links WHERE person_id = ?1")?;
    let rows = statement.query_map([person_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut accounts = Vec::new();
    for row in rows {
        let (platform, account) = row?;
        if let Some(platform) = Platform::parse(&platform) {
            accounts.push((platform, account));
        }
    }
    Ok(accounts)
}

/// Explains why a person may not write, or returns `None`.
pub async fn block_reason(app: &App, person_id: &str) -> Result<Option<String>, AppError> {
    let person_id = person_id.to_owned();
    let now = now_ms();
    let found: Option<(String, Option<i64>)> = app
        .db
        .run(move |db| {
            db.query_row(
                // Asked for every message, so it goes by the indexes of both kinds of sanctions.
                "SELECT s.kind, s.expires_at FROM sanctions s
                 WHERE s.lifted_at IS NULL AND (s.expires_at IS NULL OR s.expires_at > ?2)
                   AND (s.person_id = ?1 OR (s.platform, s.platform_user_id) IN (
                     SELECT platform, platform_user_id FROM platform_links WHERE person_id = ?1))
                 ORDER BY s.expires_at IS NULL DESC, s.expires_at DESC LIMIT 1",
                params![person_id, now],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
        })
        .await?;
    Ok(
        found.map(|(kind, expires_at)| match (kind.as_str(), expires_at) {
            ("timeout", Some(end)) => {
                let minutes = (end - now).max(0) / 60_000 + 1;
                format!("Вам тимчасово заборонено писати. Залишилось приблизно {minutes} хв.")
            }
            _ => "Вас заблоковано в цьому чаті.".to_owned(),
        }),
    )
}

fn command_for(kind: SanctionKind, account: &str, reason: &str) -> ModerationCommand {
    ModerationCommand::Ban {
        platform_user_id: account.to_owned(),
        seconds: match kind {
            SanctionKind::Ban => None,
            SanctionKind::Timeout { seconds } => Some(seconds),
        },
        reason: reason.to_owned(),
    }
}

async fn person_behind(app: &App, target: &Target) -> Result<Option<String>, AppError> {
    let (platform, account) = match target {
        Target::Person { id } => return Ok(Some(id.clone())),
        Target::Account {
            platform: Platform::SyrnykCast,
            platform_user_id,
            ..
        } => return Ok(Some(platform_user_id.clone())),
        Target::Account {
            platform,
            platform_user_id,
            ..
        } => (platform.as_str(), platform_user_id.clone()),
    };
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT person_id FROM platform_links WHERE platform = ?1 AND platform_user_id = ?2",
                (platform, account),
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

/// Refuses actions against people the actor must not touch, however they are addressed.
pub async fn may_target(app: &App, actor: &Viewer, target: &Target) -> Result<bool, AppError> {
    let Some(person_id) = person_behind(app, target).await? else {
        return Ok(true);
    };
    if person_id == actor.id {
        return Ok(false);
    }
    let Some(person) = crate::people::viewer_by_id(app, person_id).await? else {
        return Ok(!matches!(target, Target::Person { .. }));
    };
    if person
        .roles
        .iter()
        .any(|role| role == BuiltinRole::Owner.id())
    {
        return Ok(false);
    }
    Ok(actor.is_owner() || !(person.can(Permission::Ban) || person.can(Permission::Timeout)))
}

/// True while an account from another platform is banned or timed out here.
pub async fn account_is_sanctioned(
    app: &App,
    platform: Platform,
    account: String,
) -> Result<bool, AppError> {
    let name = platform.as_str();
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT EXISTS(
                   SELECT 1 FROM sanctions s
                   WHERE s.lifted_at IS NULL AND (s.expires_at IS NULL OR s.expires_at > ?3)
                     AND ((s.platform = ?1 AND s.platform_user_id = ?2) OR s.person_id = (
                       SELECT person_id FROM platform_links WHERE platform = ?1 AND platform_user_id = ?2)))",
                params![name, account, now],
                |row| row.get(0),
            )
        })
        .await?)
}

/// Applies a sanction everywhere it was requested and reports each platform.
pub async fn apply(
    app: &App,
    actor: &str,
    request: SanctionRequest,
    source: &str,
) -> Result<SanctionOutcome, AppError> {
    let id = random_id()?;
    let reason: String = request.reason.chars().take(MAX_REASON_CHARS).collect();
    let now = now_ms();
    let (kind_name, expires_at) = match request.kind {
        SanctionKind::Ban => ("ban", None),
        SanctionKind::Timeout { seconds } => {
            let seconds = seconds.clamp(1, MAX_TIMEOUT_SECONDS);
            ("timeout", Some(now + i64::from(seconds) * 1_000))
        }
    };
    let row_target = request.target.clone();
    let row = (
        id.clone(),
        kind_name,
        reason.clone(),
        source.to_owned(),
        actor.to_owned(),
    );
    let accounts = app
        .db
        .run(move |db| {
            let (person, platform, account, name, mut accounts) = match &row_target {
                Target::Person { id: person } => {
                    let name: String = db.query_row("SELECT display_name FROM people WHERE id = ?1", [person], |r| r.get(0))?;
                    (Some(person.clone()), None, None, name, accounts_of(db, person)?)
                }
                Target::Account { platform, platform_user_id, display_name } => {
                    let linked: Option<String> = db
                        .query_row(
                            "SELECT person_id FROM platform_links WHERE platform = ?1 AND platform_user_id = ?2",
                            (platform.as_str(), platform_user_id),
                            |r| r.get(0),
                        )
                        .optional()?;
                    let mut accounts = vec![(*platform, platform_user_id.clone())];
                    if let Some(person) = &linked {
                        accounts.extend(accounts_of(db, person)?);
                        accounts.sort();
                        accounts.dedup();
                    }
                    (linked, Some(platform.as_str()), Some(platform_user_id.clone()), display_name.clone(), accounts)
                }
            };
            accounts.retain(|(platform, _)| *platform != Platform::SyrnykCast);
            db.execute(
                "INSERT INTO sanctions (id, person_id, platform, platform_user_id, display_name, kind, reason, source,
                 created_by, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![row.0, person, platform, account, name, row.1, row.2, row.3, row.4, now, expires_at],
            )?;
            Ok(accounts)
        })
        .await?;
    let mut results = Vec::new();
    if request.platforms.contains(&Platform::SyrnykCast) {
        results.push(PlatformResult {
            platform: Platform::SyrnykCast,
            ok: true,
            detail: "застосовано".into(),
        });
    }
    for platform in [Platform::Twitch, Platform::YouTube] {
        if !request.platforms.contains(&platform) {
            continue;
        }
        let account = accounts
            .iter()
            .find(|(owner, _)| *owner == platform)
            .map(|(_, account)| account.clone());
        results.push(apply_on_platform(app, &id, platform, account, request.kind, &reason).await?);
    }
    clear_from_view(app, &request.target).await?;
    let summary = serde_json::to_string(&results)?;
    app.audit(actor, kind_name, &id, &summary).await?;
    crate::webhooks::notify_moderation(app, kind_name, &reason);
    Ok(SanctionOutcome { id, results })
}

async fn apply_on_platform(
    app: &App,
    sanction: &str,
    platform: Platform,
    account: Option<String>,
    kind: SanctionKind,
    reason: &str,
) -> Result<PlatformResult, AppError> {
    let outcome = match (account, app.current_bridge()) {
        (None, _) => Err("немає зв'язаного акаунта на цій платформі".to_owned()),
        (_, None) => Err("платформу не підключено".to_owned()),
        (Some(account), Some(bridge)) => bridge
            .moderate(platform, command_for(kind, &account, reason))
            .await
            .map_err(|error| error.to_string()),
    };
    let (ok, detail, external) = match outcome {
        Ok(external) => (true, "застосовано".to_owned(), external),
        Err(detail) => (false, detail, None),
    };
    let row = (
        sanction.to_owned(),
        platform.as_str(),
        ok,
        detail.clone(),
        external,
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT OR REPLACE INTO sanction_results (sanction_id, platform, ok, detail, external_id) VALUES (?1, ?2, ?3, ?4, ?5)",
                row,
            )
            .map(|_| ())
        })
        .await?;
    Ok(PlatformResult {
        platform,
        ok,
        detail,
    })
}

async fn clear_from_view(app: &App, target: &Target) -> Result<(), AppError> {
    let target = target.clone();
    let now = now_ms();
    let (person_id, author_id) = match target {
        Target::Person { id } => (Some(id), None),
        Target::Account {
            platform_user_id, ..
        } => (None, Some(platform_user_id)),
    };
    let (person, author) = (person_id.clone(), author_id.clone());
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE messages SET deleted_at = ?1, deleted_by = 'sanction'
                 WHERE deleted_at IS NULL AND sent_at > ?1 - 3600000 AND (person_id = ?2 OR author_id = ?3)",
                params![now, person, author],
            )
            .map(|_| ())
        })
        .await?;
    app.publish(ServerEvent::UserCleared {
        person_id,
        author_id,
    });
    Ok(())
}

/// Hides every message of the target from the site chat and its history, not only the last hour
/// that every sanction already clears (В-772: «delete all of a person's messages together with the
/// ban»). An account target matches only that platform's account. Returns how many were hidden.
pub async fn clear_history(app: &App, target: &Target) -> Result<usize, AppError> {
    let now = now_ms();
    let (person_id, account) = match target.clone() {
        Target::Person { id } => (Some(id), None),
        Target::Account {
            platform,
            platform_user_id,
            ..
        } => (None, Some((platform.as_str(), platform_user_id))),
    };
    let author_id = account.as_ref().map(|(_, id)| id.clone());
    let person = person_id.clone();
    let hidden = app
        .db
        .run(move |db| {
            let (platform, author) = account.unzip();
            db.execute(
                "UPDATE messages SET deleted_at = ?1, deleted_by = 'sanction'
                 WHERE deleted_at IS NULL AND (person_id = ?2 OR (platform = ?3 AND author_id = ?4))",
                params![now, person, platform, author],
            )
        })
        .await?;
    app.publish(ServerEvent::UserCleared {
        person_id,
        author_id,
    });
    Ok(hidden)
}

/// Lifts a sanction on every platform where it was applied.
pub async fn lift(
    app: &App,
    actor: &str,
    id: String,
) -> Result<Option<Vec<PlatformResult>>, AppError> {
    let lookup = id.clone();
    let now = now_ms();
    let actor_name = actor.to_owned();
    type Applied = Vec<(Platform, Option<String>, String)>;
    let applied: Option<Applied> = app
        .db
        .run(move |db| {
            let changed = db.execute(
                "UPDATE sanctions SET lifted_at = ?1, lifted_by = ?2 WHERE id = ?3 AND lifted_at IS NULL",
                params![now, actor_name, lookup],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            let (person, platform, account): (Option<String>, Option<String>, Option<String>) = db.query_row(
                "SELECT person_id, platform, platform_user_id FROM sanctions WHERE id = ?1",
                [&lookup],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let mut accounts = person.as_deref().map_or(Ok(Vec::new()), |person| accounts_of(db, person))?;
            if let (Some(platform), Some(account)) = (platform.as_deref().and_then(Platform::parse), account) {
                accounts.push((platform, account));
            }
            let mut statement =
                db.prepare("SELECT platform, external_id FROM sanction_results WHERE sanction_id = ?1 AND ok = 1")?;
            let rows = statement.query_map([&lookup], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))?;
            let mut applied = Vec::new();
            for row in rows {
                let (platform, external) = row?;
                let Some(platform) = Platform::parse(&platform) else { continue };
                if let Some((_, account)) = accounts.iter().find(|(owner, _)| *owner == platform) {
                    applied.push((platform, external, account.clone()));
                }
            }
            Ok(Some(applied))
        })
        .await?;
    let Some(applied) = applied else {
        return Ok(None);
    };
    let mut results = vec![PlatformResult {
        platform: Platform::SyrnykCast,
        ok: true,
        detail: "знято".into(),
    }];
    for (platform, external_id, account) in applied {
        let outcome = match app.current_bridge() {
            None => Err("платформу не підключено".to_owned()),
            Some(bridge) => bridge
                .moderate(
                    platform,
                    ModerationCommand::Unban {
                        platform_user_id: account,
                        external_id,
                    },
                )
                .await
                .map(|_| ())
                .map_err(|error| error.to_string()),
        };
        results.push(match outcome {
            Ok(()) => PlatformResult {
                platform,
                ok: true,
                detail: "знято".into(),
            },
            Err(detail) => PlatformResult {
                platform,
                ok: false,
                detail,
            },
        });
    }
    app.audit(actor, "lift", &id, &serde_json::to_string(&results)?)
        .await?;
    Ok(Some(results))
}

/// Active sanctions, newest first.
pub async fn active(app: &App) -> Result<Vec<SanctionView>, AppError> {
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT id, display_name, kind, reason, source, created_by, created_at, expires_at FROM sanctions
                 WHERE lifted_at IS NULL AND (expires_at IS NULL OR expires_at > ?1) ORDER BY created_at DESC LIMIT 500",
            )?;
            let rows = statement.query_map([now], |row| {
                Ok(SanctionView {
                    id: row.get(0)?,
                    display_name: row.get(1)?,
                    kind: row.get(2)?,
                    reason: row.get(3)?,
                    source: row.get(4)?,
                    created_by: row.get(5)?,
                    created_at: row.get(6)?,
                    expires_at: row.get(7)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// Deletes a message here and, when possible, where it was written.
pub async fn delete_message(
    app: &App,
    actor: &str,
    id: String,
) -> Result<Option<String>, AppError> {
    let lookup = id.clone();
    let by = actor.to_owned();
    let now = now_ms();
    let found: Option<(String, Option<String>, Option<String>)> = app
        .db
        .run(move |db| {
            let found = db
                .query_row(
                    "SELECT platform, platform_message_id, clip FROM messages WHERE id = ?1",
                    [&lookup],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            if found.is_some() {
                db.execute(
                    "UPDATE messages SET deleted_at = ?1, deleted_by = ?2 WHERE id = ?3",
                    params![now, by, lookup],
                )?;
            }
            Ok(found)
        })
        .await?;
    let Some((platform, platform_message_id, clip)) = found else {
        return Ok(None);
    };
    app.publish(ServerEvent::Deleted { id: id.clone() });
    // A deleted card takes its kept clip with it (docs/CLIPS.md: a moderator may delete a clip).
    if let Some(card) =
        clip.and_then(|clip| serde_json::from_str::<syrnyk_core::chat::ClipCard>(&clip).ok())
    {
        crate::recordings::kept::discard(app, card.id).await?;
    }
    app.audit(actor, "delete_message", &id, "").await?;
    let mut note = "видалено".to_owned();
    if let (Some(platform), Some(platform_message_id)) =
        (Platform::parse(&platform), platform_message_id)
        && platform != Platform::SyrnykCast
    {
        note = match app.current_bridge() {
            Some(bridge) => match bridge
                .moderate(
                    platform,
                    ModerationCommand::DeleteMessage {
                        platform_message_id,
                    },
                )
                .await
            {
                Ok(_) => "видалено всюди".to_owned(),
                Err(error) => format!("видалено тут, але не на платформі: {error}"),
            },
            None => "видалено тут, платформу не підключено".to_owned(),
        };
    }
    Ok(Some(note))
}

/// Applies a deletion made by moderators on another platform.
pub async fn mirror_deletion(
    app: &App,
    platform: Platform,
    platform_message_id: String,
) -> Result<(), AppError> {
    let now = now_ms();
    let name = platform.as_str();
    let id: Option<String> = app
        .db
        .run(move |db| {
            let id = db
                .query_row(
                    "SELECT id FROM messages WHERE platform = ?1 AND platform_message_id = ?2",
                    (name, &platform_message_id),
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = &id {
                db.execute(
                    "UPDATE messages SET deleted_at = ?1, deleted_by = ?2 WHERE id = ?3",
                    params![now, name, id],
                )?;
            }
            Ok::<Option<String>, rusqlite::Error>(id)
        })
        .await?;
    if let Some(id) = id {
        app.publish(ServerEvent::Deleted { id });
    }
    Ok(())
}

/// Carries a ban made on Twitch or YouTube over to this site.
pub async fn mirror_platform_ban(
    app: &App,
    platform: Platform,
    platform_user_id: String,
    display_name: String,
    reason: String,
    until_ms: Option<i64>,
) -> Result<(), AppError> {
    if !app.site().sync_platform_bans {
        return Ok(());
    }
    let kind = match until_ms {
        Some(until) => {
            let seconds =
                u32::try_from(((until - now_ms()) / 1_000).max(1)).unwrap_or(MAX_TIMEOUT_SECONDS);
            SanctionKind::Timeout { seconds }
        }
        None => SanctionKind::Ban,
    };
    let reason = if reason.is_empty() {
        format!("Заблоковано на {}", platform.as_str())
    } else {
        reason
    };
    let target = Target::Account {
        platform,
        platform_user_id,
        display_name,
    };
    let request = SanctionRequest {
        target,
        kind,
        reason,
        platforms: vec![Platform::SyrnykCast],
    };
    apply(app, platform.as_str(), request, platform.as_str())
        .await
        .map(|_| ())
}

/// Lifts sanctions that came from a platform when that platform lifts them.
pub async fn mirror_platform_unban(
    app: &App,
    platform: Platform,
    platform_user_id: String,
) -> Result<(), AppError> {
    let name = platform.as_str();
    let now = now_ms();
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE sanctions SET lifted_at = ?1, lifted_by = ?2
                 WHERE platform = ?2 AND platform_user_id = ?3 AND source = ?2 AND lifted_at IS NULL",
                params![now, name, platform_user_id],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// How far back a clear reaches when no longer broadcast runs. What was said before stays in the
/// archive of its broadcast.
const CLEAR_REACHES_MS: i64 = 24 * 60 * 60 * 1000;

/// Marks messages of the current chat as deleted: those of the running broadcast and of the last
/// day; with `shown` also the older ones the chat still shows when it is quiet.
async fn mark_deleted(
    app: &App,
    platform: Platform,
    author: Option<String>,
    by: String,
    shown: bool,
) -> Result<(), AppError> {
    let (name, now) = (platform.as_str(), now_ms());
    let broadcast = crate::lifecycle::public_status(app)
        .live_since_ms
        .and_then(|at| i64::try_from(at).ok())
        .unwrap_or(now);
    let since = broadcast.min(now - CLEAR_REACHES_MS);
    let history = if shown {
        i64::from(crate::chat::MAX_HISTORY)
    } else {
        0
    };
    // `+platform` keeps SQLite from going through everything ever written on the platform: a clear
    // reaches one day back. Raids bring hundreds of clears in a row, so one person's goes by theirs.
    app.db
        .run(move |db| {
            if let Some(author) = author {
                db.execute(
                    "UPDATE messages SET deleted_at = ?1, deleted_by = ?2
                     WHERE platform = ?3 AND author_id = ?4 AND sent_at >= ?5 AND deleted_at IS NULL",
                    params![now, by, name, author, since],
                )?;
                return Ok(());
            }
            db.execute(
                "UPDATE messages SET deleted_at = ?1, deleted_by = ?2
                 WHERE +platform = ?3 AND deleted_at IS NULL AND (sent_at >= ?4 OR id IN
                     (SELECT id FROM messages ORDER BY sent_at DESC, id DESC LIMIT ?5))",
                params![now, by, name, since, history],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Removes the current chat's messages written on one platform from this site.
pub async fn clear_platform(app: &App, platform: Platform, by: &str) -> Result<(), AppError> {
    mark_deleted(
        app,
        platform,
        None,
        by.to_owned(),
        platform == Platform::SyrnykCast,
    )
    .await?;
    app.publish(ServerEvent::PlatformCleared { platform });
    Ok(())
}

/// Applies a clear of one person's messages made on another platform.
pub async fn mirror_user_clear(
    app: &App,
    platform: Platform,
    platform_user_id: String,
) -> Result<(), AppError> {
    mark_deleted(
        app,
        platform,
        Some(platform_user_id.clone()),
        platform.as_str().to_owned(),
        false,
    )
    .await?;
    app.publish(ServerEvent::UserCleared {
        person_id: None,
        author_id: Some(platform_user_id),
    });
    Ok(())
}
