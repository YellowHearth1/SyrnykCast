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

/// The actions of a group that the log knows, each found by one step through the index: a site's log
/// has a hundred thousand lines and a few dozen kinds of them.
fn actions_of(db: &Connection, wanted: Group) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare_cached(
        "WITH RECURSIVE known(action) AS (
           SELECT MIN(action) FROM audit
           UNION ALL SELECT (SELECT MIN(action) FROM audit WHERE action > known.action) FROM known
             WHERE known.action IS NOT NULL)
         SELECT action FROM known WHERE action IS NOT NULL",
    )?;
    let known = statement.query_map([], |row| row.get::<_, String>(0))?;
    known
        .filter(|action| {
            action
                .as_ref()
                .map_or(true, |action| group(action) == wanted)
        })
        .collect()
}

/// Numbers of the lines to show, the newest first. For a group the newest of each of its actions
/// are put together: a sign-in from a year ago is found at once under a year of deleted messages.
fn numbers(db: &Connection, asked: &Asked) -> rusqlite::Result<Vec<i64>> {
    let wanted = asked.limit.clamp(1, MAX_ROWS);
    let before = asked.before.unwrap_or(i64::MAX);
    let limit = i64::try_from(wanted).unwrap_or(i64::MAX);
    let Some(group) = asked.group else {
        return db
            .prepare_cached("SELECT id FROM audit WHERE id < ?1 ORDER BY id DESC LIMIT ?2")?
            .query_map([before, limit], |row| row.get(0))?
            .collect();
    };
    let mut found: Vec<i64> = Vec::new();
    let mut statement = db.prepare_cached(
        "SELECT id FROM audit WHERE action = ?1 AND id < ?2 ORDER BY id DESC LIMIT ?3",
    )?;
    for action in actions_of(db, group)? {
        let rows = statement.query_map(params![action, before, limit], |row| row.get(0))?;
        for id in rows {
            found.push(id?);
        }
    }
    found.sort_unstable_by(|a, b| b.cmp(a));
    found.truncate(wanted);
    Ok(found)
}

fn read(db: &Connection, asked: &Asked) -> rusqlite::Result<Vec<Entry>> {
    let mut statement =
        db.prepare_cached("SELECT actor, action, target, detail, at FROM audit WHERE id = ?1")?;
    numbers(db, asked)?
        .into_iter()
        .map(|id| {
            let (actor, action, target, detail, at): (String, String, String, String, i64) =
                statement.query_row([id], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                })?;
            let (about, note) = in_words(db, &action, &target, &detail)?;
            Ok(Entry {
                id,
                actor,
                group: group(&action),
                action,
                target,
                about,
                detail,
                note,
                at,
            })
        })
        .collect()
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
    fn a_rare_kind_is_found_under_everything_written_after_it() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE audit (id INTEGER PRIMARY KEY, actor TEXT, action TEXT, target TEXT, detail TEXT, at INTEGER);
             CREATE INDEX audit_action ON audit(action);
             CREATE TABLE sanctions (id TEXT, display_name TEXT, reason TEXT);
             CREATE TABLE messages (id TEXT, author_name TEXT);
             INSERT INTO audit (actor, action, target, detail, at) VALUES
               ('Олена', 'password_changed', '', '', 1), ('Олена', 'backup.made', '', '', 2), ('Олена', 'owner_login', 'local', '', 3);
             WITH RECURSIVE n(i) AS (SELECT 4 UNION ALL SELECT i + 1 FROM n WHERE i < 60000)
               INSERT INTO audit (actor, action, target, detail, at)
               SELECT 'Марко', CASE i % 3 WHEN 0 THEN 'ban' ELSE 'delete_message' END, '', '', i FROM n;",
        )
        .unwrap();
        let ask = |group, before, limit| {
            let asked = Asked {
                group,
                before,
                limit,
            };
            let times = read(&db, &asked).unwrap().into_iter().map(|entry| entry.at);
            times.collect::<Vec<_>>()
        };
        let keys = Some(Group::Security);
        assert_eq!(ask(keys, None, 2), [3, 2]);
        assert_eq!(ask(keys, Some(2), 2), [1]);
        assert!(ask(Some(Group::Money), None, 50).is_empty());
        // Two actions of one group keep their order in time, page after page.
        assert_eq!(
            ask(Some(Group::Moderation), None, 3),
            [60_000, 59_999, 59_998]
        );
        assert_eq!(ask(Some(Group::Moderation), Some(6), 50), [5, 4]);
        assert_eq!(ask(None, Some(5), 2), [4, 3]);
    }

    #[test]
    fn only_an_id_is_hidden() {
        assert!(is_id("0123456789abcdef0123456789abcdef"));
        assert!(!is_id("сирник"));
        assert!(!is_id("moderator"));
    }
}
