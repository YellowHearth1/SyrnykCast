//! Moderation commands typed in the site's chat, as on Twitch: `/ban`, `/timeout`, `/unban`,
//! `/untimeout`, `/mod`, `/unmod`, `/vip` and `/unvip` followed by a name, and `/clear`, `/slow`
//! and `/slowoff` for the site's chat itself; `/marker` marks a moment of the broadcast.
//!
//! A command is never posted to the chat. The name is looked up among the people who wrote in the
//! chat during the last week, on the site or on another platform; when it fits nobody or more than
//! one person, the command does nothing and says so. The same rules as the person's card apply:
//! the actor needs the right permission, and the owner and other moderators cannot be punished
//! this way. Roles are given only to people with an account on this site.

use crate::app::{App, AppError};
use crate::moderation::{self, SanctionKind, SanctionRequest, Target};
use crate::people::Viewer;
use rusqlite::params;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::Platform;
use syrnyk_core::roles::{BuiltinRole, Permission};

/// How far back the chat is searched for the name.
const LOOKBACK_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// A timeout without a length, as on Twitch: ten minutes.
const DEFAULT_TIMEOUT_SECONDS: u32 = 600;

/// What the command did, for the person who typed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// It worked: a short report.
    Done(String),
    /// It did nothing: why.
    Refused(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Ban,
    Timeout,
    Unban,
    Mod,
    Unmod,
    Vip,
    Unvip,
    Clear,
    Slow,
    SlowOff,
    Marker,
}

/// Slow mode without a length, as on Twitch: thirty seconds.
const DEFAULT_SLOW_SECONDS: u32 = 30;

impl Command {
    fn parse(word: &str) -> Option<Self> {
        Some(match word.to_lowercase().as_str() {
            "/ban" => Self::Ban,
            "/timeout" => Self::Timeout,
            "/unban" | "/untimeout" => Self::Unban,
            "/mod" => Self::Mod,
            "/unmod" => Self::Unmod,
            "/vip" => Self::Vip,
            "/unvip" => Self::Unvip,
            "/clear" => Self::Clear,
            "/slow" => Self::Slow,
            "/slowoff" => Self::SlowOff,
            "/marker" => Self::Marker,
            _ => return None,
        })
    }

    fn permission(self) -> Permission {
        match self {
            Self::Ban | Self::Clear => Permission::Ban,
            Self::Timeout => Permission::Timeout,
            Self::Slow | Self::SlowOff => Permission::ManageBot,
            Self::Marker => Permission::ManageStream,
            Self::Unban => Permission::LiftSanctions,
            Self::Mod | Self::Unmod | Self::Vip | Self::Unvip => Permission::ManageRoles,
        }
    }

    fn usage(self) -> &'static str {
        match self {
            Self::Ban => "/ban ім'я [причина]",
            Self::Timeout => "/timeout ім'я [секунди або 10m, 1h, 1d] [причина]",
            Self::Unban => "/unban ім'я",
            Self::Mod => "/mod ім'я",
            Self::Unmod => "/unmod ім'я",
            Self::Vip => "/vip ім'я",
            Self::Unvip => "/unvip ім'я",
            Self::Clear => "/clear",
            Self::Slow => "/slow [секунди]",
            Self::SlowOff => "/slowoff",
            Self::Marker => "/marker [назва]",
        }
    }
}

/// Reads a timeout length: plain seconds or a number with `s`, `m`, `h` or `d`.
fn parse_length(word: &str) -> Option<u32> {
    let word = word.to_lowercase();
    let (number, unit) = match word.char_indices().last()? {
        (index, 's') => (&word[..index], 1),
        (index, 'm') => (&word[..index], 60),
        (index, 'h') => (&word[..index], 3600),
        (index, 'd') => (&word[..index], 86_400),
        _ => (word.as_str(), 1),
    };
    let value: u32 = number.parse().ok()?;
    value.checked_mul(unit).filter(|seconds| *seconds > 0)
}

/// Runs the command in `text`, or returns `None` when the text is not one of these commands and
/// should be posted as usual.
///
/// # Errors
/// Fails when the database fails.
pub async fn run(app: &App, actor: &Viewer, text: &str) -> Result<Option<Answer>, AppError> {
    let mut words = text.split_whitespace();
    let Some(command) = words.next().and_then(Command::parse) else {
        return Ok(None);
    };
    if !actor.can(command.permission()) {
        return Ok(Some(Answer::Refused(
            "Ця команда лише для тих, кому стример дав таке право.".into(),
        )));
    }
    if actor.is_owner()
        && (!crate::security::owner_allowed_here(app) || crate::security::must_enroll(app).await?)
    {
        return Ok(Some(Answer::Refused(
            "Власник керує каналом звідси лише з дозволеним входом через інтернет і двофакторним входом.".into(),
        )));
    }
    match command {
        Command::Clear => {
            moderation::clear_platform(app, Platform::SyrnykCast, &actor.display_name).await?;
            app.audit(&actor.display_name, "clear_chat", "chat", "command")
                .await?;
            return Ok(Some(Answer::Done(
                "Чат сайту очищено. Twitch і YouTube очищаються в Студії.".into(),
            )));
        }
        Command::Slow | Command::SlowOff => {
            let seconds = if command == Command::Slow {
                match words.next() {
                    None => DEFAULT_SLOW_SECONDS,
                    Some(word) => match parse_length(word) {
                        Some(seconds) => seconds,
                        None => {
                            return Ok(Some(Answer::Refused(format!(
                                "Напишіть так: {}",
                                command.usage()
                            ))));
                        }
                    },
                }
            } else {
                0
            };
            let mut settings = (*app.site()).clone();
            settings.slow_mode_seconds = seconds;
            settings.sanitize();
            let applied = settings.slow_mode_seconds;
            app.save_setting("site", &settings).await?;
            *app.settings
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = std::sync::Arc::new(settings);
            app.audit(&actor.display_name, "chat_modes", "chat", "command")
                .await?;
            return Ok(Some(Answer::Done(if applied == 0 {
                "Повільний режим чату сайту вимкнено.".into()
            } else {
                format!("Повільний режим чату сайту: одне повідомлення на {applied} с.")
            })));
        }
        Command::Marker => {
            let name = words.collect::<Vec<_>>().join(" ");
            return Ok(Some(match crate::chapters::mark(app, &name).await {
                Ok(_) => {
                    app.audit(&actor.display_name, "moment_marked", "stream", "command")
                        .await?;
                    Answer::Done("Момент позначено: у записі тут почнеться розділ.".into())
                }
                Err(crate::chapters::MarkError::Internal(error)) => return Err(error),
                Err(refused) => Answer::Refused(refused.to_string()),
            }));
        }
        _ => {}
    }
    let Some(name) = words.next().map(|name| name.trim_start_matches('@')) else {
        return Ok(Some(Answer::Refused(format!(
            "Напишіть так: {}",
            command.usage()
        ))));
    };
    let target = match find(app, name).await? {
        Ok(target) => target,
        Err(refusal) => return Ok(Some(Answer::Refused(refusal))),
    };
    let answer = match command {
        Command::Ban | Command::Timeout => punish(app, actor, command, name, target, words).await?,
        Command::Unban => forgive(app, actor, name, &target).await?,
        Command::Mod | Command::Vip => set_role(app, actor, command, name, &target, true).await?,
        Command::Unmod | Command::Unvip => {
            set_role(app, actor, command, name, &target, false).await?
        }
        // Answered above, before a name is read.
        Command::Clear | Command::Slow | Command::SlowOff | Command::Marker => {
            Answer::Refused(command.usage().into())
        }
    };
    Ok(Some(answer))
}

/// The one person or account that wrote under this name during the last week.
async fn find(app: &App, name: &str) -> Result<Result<Target, String>, AppError> {
    let wanted = name.to_lowercase();
    let since = now_ms() - LOOKBACK_MS;
    let authors: Vec<(Option<String>, String, String, String, String)> = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT person_id, platform, author_id, author_name, author_handle FROM messages
                 WHERE sent_at > ?1
                 GROUP BY person_id, platform, author_id ORDER BY MAX(sent_at) DESC LIMIT 5000",
            )?;
            statement
                .query_map(params![since], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
        })
        .await?;
    let mut found: Vec<Target> = Vec::new();
    for (person, platform, account, display, handle) in authors {
        if display.to_lowercase() != wanted && handle.to_lowercase() != wanted {
            continue;
        }
        let target = match person {
            Some(id) => Target::Person { id },
            None => {
                let Some(platform) = Platform::parse(&platform) else {
                    continue;
                };
                Target::Account {
                    platform,
                    platform_user_id: account,
                    display_name: display,
                }
            }
        };
        if !found.contains(&target) {
            found.push(target);
        }
    }
    Ok(match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!(
            "За тиждень у чаті не писав ніхто на ім'я «{name}». Відкрийте картку людини, натиснувши на її ім'я."
        )),
        _ => Err(format!(
            "На ім'я «{name}» писали кілька людей. Відкрийте картку потрібної, натиснувши на її ім'я в чаті."
        )),
    })
}

async fn punish<'a>(
    app: &App,
    actor: &Viewer,
    command: Command,
    name: &str,
    target: Target,
    mut words: impl Iterator<Item = &'a str>,
) -> Result<Answer, AppError> {
    if !moderation::may_target(app, actor, &target).await? {
        return Ok(Answer::Refused(format!(
            "«{name}» не можна покарати: це ви самі, власник чи інший модератор."
        )));
    }
    let mut rest: Vec<&str> = Vec::new();
    let kind = if command == Command::Timeout {
        let first = words.next();
        let seconds = match first.and_then(parse_length) {
            Some(seconds) => seconds,
            None => {
                rest.extend(first);
                DEFAULT_TIMEOUT_SECONDS
            }
        };
        SanctionKind::Timeout { seconds }
    } else {
        SanctionKind::Ban
    };
    rest.extend(words);
    let reason = if rest.is_empty() {
        "Рішення модератора".to_owned()
    } else {
        rest.join(" ")
    };
    let request = SanctionRequest {
        target,
        kind,
        reason,
        platforms: Platform::ALL.to_vec(),
    };
    let outcome = moderation::apply(app, &actor.display_name, request, "command").await?;
    let failed: Vec<&str> = outcome
        .results
        .iter()
        .filter(|result| !result.ok)
        .map(|result| result.platform.as_str())
        .collect();
    let done = match kind {
        SanctionKind::Ban => format!("«{name}» забанено."),
        SanctionKind::Timeout { seconds } => format!("«{name}» мовчить {seconds} с."),
    };
    Ok(Answer::Done(if failed.is_empty() {
        done
    } else {
        format!("{done} Не вдалося на: {}.", failed.join(", "))
    }))
}

async fn forgive(
    app: &App,
    actor: &Viewer,
    name: &str,
    target: &Target,
) -> Result<Answer, AppError> {
    let now = now_ms();
    let (person, platform, account) = match target {
        Target::Person { id } => (Some(id.clone()), None, None),
        Target::Account {
            platform,
            platform_user_id,
            ..
        } => (
            None,
            Some(platform.as_str()),
            Some(platform_user_id.clone()),
        ),
    };
    let ids: Vec<String> = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT id FROM sanctions WHERE lifted_at IS NULL
                   AND (expires_at IS NULL OR expires_at > ?1)
                   AND (person_id = ?2 OR (platform = ?3 AND platform_user_id = ?4))",
            )?;
            statement
                .query_map(params![now, person, platform, account], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()
        })
        .await?;
    if ids.is_empty() {
        return Ok(Answer::Refused(format!(
            "«{name}» не має ні бану, ні таймауту."
        )));
    }
    for id in ids {
        moderation::lift(app, &actor.display_name, id).await?;
    }
    Ok(Answer::Done(format!("З «{name}» знято бан чи таймаут.")))
}

async fn set_role(
    app: &App,
    actor: &Viewer,
    command: Command,
    name: &str,
    target: &Target,
    give: bool,
) -> Result<Answer, AppError> {
    let Target::Person { id } = target else {
        return Ok(Answer::Refused(format!(
            "«{name}» пише з іншої платформи й не має облікового запису на сайті. Роль на Twitch змінюється в картці людини."
        )));
    };
    if *id == actor.id {
        return Ok(Answer::Refused("Свою роль так не змінити.".into()));
    }
    let role = if matches!(command, Command::Mod | Command::Unmod) {
        BuiltinRole::Moderator
    } else {
        BuiltinRole::Vip
    };
    let person = id.clone();
    let owner = BuiltinRole::Owner.id();
    let changed = app
        .db
        .run(move |db| {
            let is_owner = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM person_roles WHERE person_id = ?1 AND role_id = ?2)",
                    params![person, owner],
                    |row| row.get::<_, bool>(0),
                )?;
            if is_owner {
                return Ok(None);
            }
            let rows = if give {
                db.execute(
                    "INSERT OR IGNORE INTO person_roles (person_id, role_id) SELECT ?1, id FROM roles WHERE id = ?2",
                    params![person, role.id()],
                )?
            } else {
                db.execute(
                    "DELETE FROM person_roles WHERE person_id = ?1 AND role_id = ?2",
                    params![person, role.id()],
                )?
            };
            Ok(Some(rows > 0))
        })
        .await?;
    let title = if role == BuiltinRole::Moderator {
        "модератор"
    } else {
        "VIP"
    };
    Ok(match changed {
        None => Answer::Refused("Роль власника так не змінити.".into()),
        Some(false) if give => Answer::Refused(format!("«{name}» уже {title}.")),
        Some(false) => Answer::Refused(format!("«{name}» і так не {title}.")),
        Some(true) => {
            crate::sessions::changed(app, id);
            let action = if give { "role_given" } else { "role_taken" };
            app.audit(&actor.display_name, action, id, role.id())
                .await?;
            Answer::Done(if give {
                format!("«{name}» тепер {title}.")
            } else {
                format!("«{name}» більше не {title}.")
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_commands_are_commands() {
        assert_eq!(Command::parse("/BAN"), Some(Command::Ban));
        assert_eq!(Command::parse("/untimeout"), Some(Command::Unban));
        assert_eq!(Command::parse("/me"), None);
        assert_eq!(Command::parse("ban"), None);
    }

    #[test]
    fn a_timeout_length_reads_like_on_twitch() {
        assert_eq!(parse_length("90"), Some(90));
        assert_eq!(parse_length("10m"), Some(600));
        assert_eq!(parse_length("2H"), Some(7200));
        assert_eq!(parse_length("1d"), Some(86_400));
        assert_eq!(parse_length("0"), None);
        assert_eq!(parse_length("спам"), None);
        assert_eq!(parse_length("99999999d"), None);
    }
}
