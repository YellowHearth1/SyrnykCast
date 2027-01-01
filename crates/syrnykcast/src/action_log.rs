//! «Журнал дій»: who changed what on the site. Every action of the owner and the moderators has
//! long been written down (`App::audit`); this reads it back with names in place of ids.
//!
//! The owner sees everything. Someone who may ban sees what was done to the chat and its people,
//! not the keys, the money and the settings.

use crate::app::{App, AppError};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Rows one answer holds at most.
pub const MAX_ROWS: usize = 200;
/// Rows read at once while looking for those of one kind.
const PART: usize = 1_000;
/// Rows one request looks through at most.
const LOOKED_AT_MOST: usize = 50_000;

/// What an action is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    /// The chat and the people in it.
    Moderation,
    /// Roles and accounts.
    People,
    /// Sign-ins, keys, connected programs and copies of the site.
    Security,
    /// Donations, the wallet, points and subscriptions.
    Money,
    /// Everything else.
    Settings,
}

/// Which group an action belongs to. A new action nobody sorted is a setting, so that only the
/// owner sees it.
#[must_use]
pub fn group(action: &str) -> Group {
    let starts = |prefixes: &[&str]| prefixes.iter().any(|prefix| action.starts_with(prefix));
    match action {
        "ban"
        | "timeout"
        | "lift"
        | "unban"
        | "warn"
        | "shoutout"
        | "delete_message"
        | "delete_all_messages"
        | "language_allow"
        | "language_disallow"
        | "clear_chat"
        | "chat_modes"
        | "raid_guard_on"
        | "raid_guard_off"
        | "announcement"
        | "moment_marked"
        | "tts_skipped"
        | "request_removed"
        | "request_skipped"
        | "chat_admission" => Group::Moderation,
        "person_updated" | "person_signed_out" | "account_deleted" | "chat_account_linked" => {
            Group::People
        }
        "password_changed"
        | "github_token_checked"
        | "stream_key_rotated"
        | "requests.player_key"
        | "account_unlinked"
        | "account_linked_with_code" => Group::Security,
        _ if starts(&["filter_", "ban_evasion_", "sticker_bans."]) => Group::Moderation,
        _ if starts(&["role_", "add_", "remove_", "achievement_"]) => Group::People,
        _ if starts(&[
            "owner_",
            "2fa_",
            "recovery_",
            "app_token.",
            "provider_",
            "webhook_",
            "backup",
            "site.",
            "restream_key_",
        ]) =>
        {
            Group::Security
        }
        _ if starts(&[
            "wallet.",
            "currency.",
            "points.",
            "subscription",
            "goal.",
            "monobank_",
            "privat",
            "donatello_",
            "donation_",
            "kofi_",
            "buy_me_a_coffee_",
            "patreon_",
            "foreign_support",
        ]) =>
        {
            Group::Money
        }
        _ => Group::Settings,
    }
}

/// One line of the log.
#[derive(Debug, Serialize)]
pub struct Entry {
    /// Number of the line; `before` takes it to go on.
    pub id: i64,
    /// Who did it: a name, `owner`, `system`, or empty.
    pub actor: String,
    /// What was done.
    pub action: String,
    /// What it is about.
    pub group: Group,
    /// To what or whom, as it was written down.
    pub target: String,
    /// The same as people know it: a name instead of an id, or empty when nothing says it better.
    pub about: String,
    /// More about it, as it was written down.
    pub detail: String,
    /// The same for people: the reason of a ban instead of the answers of the platforms.
    pub note: String,
    /// When, Unix milliseconds.
    pub at: i64,
}

/// Which lines to read.
#[derive(Debug, Default)]
pub struct Asked {
    /// Only lines of this group.
    pub group: Option<Group>,
    /// Only lines older than this one.
    pub before: Option<i64>,
    /// How many, at most [`MAX_ROWS`].
    pub limit: usize,
}

/// 32 hexadecimal characters that only the database understands.
fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn one(db: &Connection, sql: &str, key: &str) -> rusqlite::Result<Option<String>> {
    db.prepare_cached(sql)?
        .query_row([key], |row| row.get(0))
        .optional()
}

fn person_name(db: &Connection, id: &str) -> rusqlite::Result<Option<String>> {
    one(db, "SELECT display_name FROM people WHERE id = ?1", id)
}

/// The name of whom an action was about and the note beside it.
fn in_words(
    db: &Connection,
    action: &str,
    target: &str,
    detail: &str,
) -> rusqlite::Result<(String, String)> {
    // The platforms' answers are written down as JSON; they are for a closer look, not for reading.
    let plain = if detail.starts_with(['[', '{']) {
        ""
    } else {
        detail
    };
    let punished = |id: &str| {
        db.prepare_cached("SELECT display_name, reason FROM sanctions WHERE id = ?1")?
            .query_row([id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()
    };
    if matches!(action, "ban" | "timeout" | "lift" | "delete_all_messages") {
        return Ok(punished(target)?.unwrap_or_default());
    }
    if action == "delete_message" {
        let author = one(db, "SELECT author_name FROM messages WHERE id = ?1", target)?;
        return Ok((author.unwrap_or_default(), plain.to_owned()));
    }
    if action == "role_saved" {
        let title = one(db, "SELECT title FROM roles WHERE id = ?1", target)?;
        return Ok((title.unwrap_or_default(), plain.to_owned()));
    }
    // `platform:account`, and `person:achievement`.
    if let Some((first, second)) = target.split_once(':') {
        let name = if is_id(first) {
            person_name(db, first)?
        } else if first == "syrnykcast" {
            person_name(db, second)?
        } else if matches!(first, "twitch" | "youtube") {
            db.prepare_cached(
                "SELECT author_name FROM messages WHERE platform = ?1 AND author_id = ?2
                 ORDER BY sent_at DESC LIMIT 1",
            )?
            .query_row(params![first, second], |row| row.get(0))
            .optional()?
        } else {
            Some(second.to_owned())
        };
        return Ok((name.unwrap_or_default(), plain.to_owned()));
    }
    let about = if is_id(target) {
        person_name(db, target)?.unwrap_or_default()
    } else {
        target.to_owned()
    };
    Ok((about, plain.to_owned()))
}

fn read(db: &Connection, asked: &Asked) -> rusqlite::Result<Vec<Entry>> {
    let wanted = asked.limit.clamp(1, MAX_ROWS);
    let mut before = asked.before.unwrap_or(i64::MAX);
    let mut found = Vec::new();
    let mut looked = 0;
    while found.len() < wanted && looked < LOOKED_AT_MOST {
        let rows: Vec<(i64, String, String, String, String, i64)> = db
            .prepare_cached(&format!(
                "SELECT id, actor, action, target, detail, at FROM audit WHERE id < ?1
                 ORDER BY id DESC LIMIT {PART}"
            ))?
            .query_map([before], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let Some(last) = rows.last() else { break };
        before = last.0;
        looked += rows.len();
        for (id, actor, action, target, detail, at) in rows {
            let group = group(&action);
            if asked.group.is_some_and(|wanted| wanted != group) {
                continue;
            }
            let (about, note) = in_words(db, &action, &target, &detail)?;
            found.push(Entry {
                id,
                actor,
                action,
                group,
                target,
                about,
                detail,
                note,
                at,
            });
            if found.len() == wanted {
                break;
            }
        }
    }
    Ok(found)
}

/// Lines of the log, the newest first.
///
/// # Errors
/// Fails on database errors.
pub async fn list(app: &App, asked: Asked) -> Result<Vec<Entry>, AppError> {
    Ok(app.db.read(move |db| read(db, &asked)).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moderator_is_shown_the_chat_and_not_the_keys_and_the_money() {
        for action in [
            "ban",
            "lift",
            "filter_ban",
            "ban_evasion_release",
            "sticker_bans.added",
        ] {
            assert_eq!(group(action), Group::Moderation, "{action}");
        }
        for action in ["person_updated", "role_given", "add_site_moderator"] {
            assert_eq!(group(action), Group::People, "{action}");
        }
        for action in [
            "owner_login",
            "2fa_disabled",
            "app_token.create",
            "backup.restore",
        ] {
            assert_eq!(group(action), Group::Security, "{action}");
        }
        for action in [
            "wallet.adjusted",
            "subscription.granted",
            "subscriptions.saved",
        ] {
            assert_eq!(group(action), Group::Money, "{action}");
        }
        assert_eq!(group("something_new"), Group::Settings);
    }

    #[test]
    fn only_an_id_is_hidden() {
        assert!(is_id("0123456789abcdef0123456789abcdef"));
        assert!(!is_id("сирник"));
        assert!(!is_id("moderator"));
    }
}
