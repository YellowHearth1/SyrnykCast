//! Linking a Twitch or YouTube chat account to a site profile with a code typed in that chat
//! (stage 5є). Signing in through Google gives a site profile but says nothing about the YouTube
//! channel a viewer writes from, and a viewer may sign in with GitHub and chat on Twitch; so the
//! site shows the signed-in person a short code, they write `!код <code>` in the platform's chat,
//! and the bot ties that chat account to their profile. From then on their lines there carry the
//! profile: its badges, its name colour, and the site's sanctions reach that account too.
//!
//! A code lives ten minutes in memory, serves once and belongs to one person; asking again
//! replaces it. The message with the code is a command: it is answered in its own chat and never
//! passed to the other chats.

use crate::app::{App, AppError};
use std::collections::HashMap;
use std::sync::PoisonError;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::{ChatMessage, Platform};

/// How long a code serves, milliseconds.
pub const LIFETIME_MS: i64 = 10 * 60 * 1000;
/// Letters of a code after its prefix: no 0/O or 1/I to mix up.
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Length of a code after its prefix.
const CODE_LETTERS: usize = 6;
/// What every code starts with.
pub const PREFIX: &str = "SC-";
/// Codes waiting at once for the whole site; the oldest go first.
const MAX_WAITING: usize = 1_000;

/// Codes waiting to be typed in a chat: code → (person, expiry).
#[derive(Debug, Default)]
pub struct Codes {
    waiting: HashMap<String, (String, i64)>,
}

impl Codes {
    fn sweep(&mut self, now: i64) {
        self.waiting.retain(|_, (_, until)| *until > now);
        while self.waiting.len() >= MAX_WAITING {
            let Some(oldest) = self
                .waiting
                .iter()
                .min_by_key(|(_, (_, until))| *until)
                .map(|(code, _)| code.clone())
            else {
                break;
            };
            self.waiting.remove(&oldest);
        }
    }
}

/// Gives `person` a fresh code, replacing any they had.
///
/// # Errors
/// Fails when the system has no randomness.
pub fn issue(app: &App, person: &str) -> Result<String, AppError> {
    let bytes = crate::crypto::random_bytes::<CODE_LETTERS>().map_err(AppError::from)?;
    let letters: String = bytes
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
        .collect();
    let code = format!("{PREFIX}{letters}");
    let now = now_ms();
    let mut codes = app
        .link_codes
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    codes.sweep(now);
    codes.waiting.retain(|_, (owner, _)| owner != person);
    codes
        .waiting
        .insert(code.clone(), (person.to_owned(), now + LIFETIME_MS));
    Ok(code)
}

/// The code a chat line offers, when the line is the command `!код <code>` (or `!code`).
#[must_use]
pub fn offered_code(text: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    let name = words.next()?.to_lowercase();
    if !matches!(name.as_str(), "!код" | "!code") {
        return None;
    }
    let code = words.next()?.to_uppercase();
    (words.next().is_none() && code.starts_with(PREFIX)).then_some(code)
}

/// Takes a waiting code: the person it was made for, once.
fn take(app: &App, code: &str) -> Option<String> {
    let now = now_ms();
    let mut codes = app
        .link_codes
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    codes.sweep(now);
    codes.waiting.remove(code).map(|(person, _)| person)
}

/// Answers `!код` in Twitch's or YouTube's chat; true when the line was one.
///
/// # Errors
/// Fails when the database fails.
pub async fn on_platform(app: &App, message: &ChatMessage) -> Result<bool, AppError> {
    if !matches!(message.platform, Platform::Twitch | Platform::YouTube) {
        return Ok(false);
    }
    let Some(code) = offered_code(&message.text) else {
        return Ok(false);
    };
    let key = format!("command:{}:код", message.platform.as_str());
    let account = message.author.platform_user_id.clone();
    let words = match take(app, &code) {
        None => {
            "Такого коду немає або він застарів. Візьміть новий на сайті: «Мій акаунт» → «Прив'язати чат»."
        }
        Some(person) => {
            link(app, message.platform, account, person).await?;
            "Готово: цей акаунт чату тепер прив'язано до профілю на сайті."
        }
    };
    crate::commands::deliver(app, message, words, &key).await
}

async fn link(
    app: &App,
    platform: Platform,
    account: String,
    person: String,
) -> Result<(), AppError> {
    let name = platform.as_str();
    app.db
        .run(move |db| {
            db.execute(
                "INSERT OR REPLACE INTO platform_links (platform, platform_user_id, person_id)
                 VALUES (?1, ?2, ?3)",
                (name, &account, &person),
            )?;
            Ok(())
        })
        .await?;
    app.audit("system", "chat_account_linked", name, "").await
}

/// The chat accounts tied to `person` by a code, as (platform, how many).
///
/// # Errors
/// Fails when the database fails.
pub async fn linked(app: &App, person: &str) -> Result<Vec<(String, u64)>, AppError> {
    let person = person.to_owned();
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT platform, COUNT(*) FROM platform_links WHERE person_id = ?1
                 AND platform IN ('twitch', 'youtube')
                 AND NOT EXISTS (SELECT 1 FROM identities i WHERE i.person_id = platform_links.person_id
                                 AND i.provider = platform_links.platform
                                 AND i.subject = platform_links.platform_user_id)
                 GROUP BY platform ORDER BY platform",
            )?;
            let rows = statement
                .query_map([person], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows
                .into_iter()
                .map(|(platform, count)| (platform, u64::try_from(count).unwrap_or(0)))
                .collect())
        })
        .await?)
}

/// Unties the chat accounts of `platform` that `person` linked by a code; accounts they sign in
/// with stay, since signing in links them anew.
///
/// # Errors
/// Fails when the database fails.
pub async fn unlink(app: &App, person: &str, platform: Platform) -> Result<(), AppError> {
    let person = person.to_owned();
    let name = platform.as_str();
    app.db
        .run(move |db| {
            db.execute(
                "DELETE FROM platform_links WHERE person_id = ?1 AND platform = ?2
                 AND NOT EXISTS (SELECT 1 FROM identities i WHERE i.person_id = platform_links.person_id
                                 AND i.provider = platform_links.platform
                                 AND i.subject = platform_links.platform_user_id)",
                (&person, name),
            )?;
            Ok(())
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_code_command_offers_a_code() {
        assert_eq!(offered_code("!код SC-7K2Q9F"), Some("SC-7K2Q9F".into()));
        assert_eq!(
            offered_code("  !CODE   sc-7k2q9f "),
            Some("SC-7K2Q9F".into())
        );
        assert_eq!(offered_code("!код"), None);
        assert_eq!(offered_code("!код 7K2Q9F"), None);
        assert_eq!(offered_code("!код SC-7K2Q9F дякую"), None);
        assert_eq!(offered_code("SC-7K2Q9F"), None);
        assert_eq!(offered_code("мій !код SC-7K2Q9F"), None);
    }

    #[test]
    fn old_codes_go_and_the_list_never_grows_past_its_limit() {
        let mut codes = Codes::default();
        codes.waiting.insert("SC-OLD".into(), ("a".into(), 5));
        codes.sweep(10);
        assert!(codes.waiting.is_empty());
        for index in 0..MAX_WAITING {
            codes.waiting.insert(
                format!("SC-{index}"),
                ("p".into(), 100 + i64::try_from(index).unwrap_or(0)),
            );
        }
        codes.sweep(10);
        assert_eq!(codes.waiting.len(), MAX_WAITING - 1);
        assert!(!codes.waiting.contains_key("SC-0"), "the oldest goes first");
    }
}
