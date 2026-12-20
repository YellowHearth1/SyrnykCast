//! Keeping a banned person from coming back through another account (В-702…В-704).
//!
//! Two signs are compared, and nothing else: the browser marker, a random number the site hands a
//! browser in a cookie at its first sign-in there, and the verified e-mail address a sign-in
//! service reports. Both are stored only as HMAC hashes under the server's own secret
//! `identity_pepper`, so the database holds neither the marker nor the address. IP addresses and
//! browser fingerprints are never used.
//!
//! - The same verified e-mail address as a banned person: the sign-in is refused
//!   ([`banned_by_email`], called from `people::resolve_identity`).
//! - Another account signs in from a banned person's browser: it is banned at once and the staff
//!   get a notice with «Це інша людина — розблокувати» ([`check_browser`]). The owner and the
//!   moderators are never banned this way: they test from shared browsers, so they only get the
//!   notice. A pair the staff released is never banned again.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::{CryptoError, hmac_sha256_hex, random_bytes, random_id};
use crate::moderation::{self, SanctionKind, SanctionRequest, Target};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::Platform;
use syrnyk_core::roles::Permission;

/// Name of the secret every hash is keyed with.
const PEPPER_KEY: &str = "identity_pepper";
/// Random bytes in a browser marker: 128 bits, so two browsers do not draw the same one by chance.
const MARKER_BYTES: usize = 16;
/// Fresh markers drawn at most when the first ones are already taken.
const MARKER_ATTEMPTS: usize = 4;
/// How long a browser keeps its marker: 400 days, the longest lifetime browsers allow a cookie.
pub const MARKER_COOKIE_SECONDS: i64 = 400 * 86_400;

/// Two first sign-ins at once must not each create a different pepper.
static PEPPER_LOCK: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));

/// The server's secret for these hashes, created on first use and kept encrypted.
async fn pepper(app: &App) -> Result<Vec<u8>, AppError> {
    let _guard = PEPPER_LOCK.lock().await;
    if let Some(stored) = app.load_secret::<Vec<u8>>(PEPPER_KEY.into()).await? {
        return Ok(stored);
    }
    let fresh = random_bytes::<32>()?.to_vec();
    app.save_secret(PEPPER_KEY.into(), &fresh).await?;
    Ok(fresh)
}

/// Hashes one sign; the kind keeps a marker and an address from ever producing the same hash.
fn keyed_hash(pepper: &[u8], kind: &str, value: &str) -> Result<String, CryptoError> {
    hmac_sha256_hex(pepper, format!("{kind}:{value}").as_bytes())
}

/// The form of an address that is hashed: trimmed and in lower case, so `Olena@Example.ua ` and
/// `olena@example.ua` count as one address.
#[must_use]
pub fn normalize_email(address: &str) -> Option<String> {
    let address = address.trim().to_lowercase();
    let (local, domain) = address.split_once('@')?;
    (!local.is_empty() && domain.contains('.')).then_some(address)
}

/// The stored hash of a verified e-mail address, or `None` when there is no usable address.
///
/// # Errors
/// Fails when the pepper cannot be read or created.
pub async fn email_hash(app: &App, verified: Option<&str>) -> Result<Option<String>, AppError> {
    let Some(address) = verified.and_then(normalize_email) else {
        return Ok(None);
    };
    let pepper = pepper(app).await?;
    Ok(Some(keyed_hash(&pepper, "email", &address)?))
}

/// True when the person has a ban in force, on the site or on one of their linked accounts.
/// Timeouts do not count: they end by themselves.
pub(crate) fn is_banned(db: &Connection, person: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sanctions s WHERE s.kind = 'ban' AND s.lifted_at IS NULL
           AND (s.person_id = ?1 OR EXISTS (SELECT 1 FROM platform_links l WHERE l.person_id = ?1
             AND l.platform = s.platform AND l.platform_user_id = s.platform_user_id)))",
        [person],
        |row| row.get(0),
    )
}

/// True when an identity of a banned person other than `person` has this e-mail hash.
pub(crate) fn banned_by_email(
    db: &Connection,
    email_hash: &str,
    person: Option<&str>,
) -> rusqlite::Result<bool> {
    let mut statement =
        db.prepare("SELECT DISTINCT person_id FROM identities WHERE email_hash = ?1")?;
    let owners = statement
        .query_map([email_hash], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for owner in owners {
        if Some(owner.as_str()) != person && is_banned(db, &owner)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A browser marker as the cookie carries it: 32 lowercase hexadecimal digits.
fn parse_marker(value: &str) -> Option<&str> {
    let well_formed = value.len() == MARKER_BYTES * 2
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    well_formed.then_some(value)
}

/// Stores the first candidate whose hash nobody has yet; `None` when every one was taken.
fn claim_marker(
    db: &Connection,
    candidates: Vec<(String, String)>,
    now: i64,
) -> rusqlite::Result<Option<(String, String)>> {
    for (value, hash) in candidates {
        let added = db.execute(
            "INSERT OR IGNORE INTO browser_markers (marker_hash, created_at) VALUES (?1, ?2)",
            params![hash, now],
        )?;
        if added == 1 {
            return Ok(Some((value, hash)));
        }
    }
    Ok(None)
}

/// Records that the person signed in from this browser and returns a banned person who used it
/// before and whom the staff have not settled with this person yet.
fn link_browser(
    db: &mut Connection,
    marker_hash: &str,
    person: &str,
    now: i64,
) -> rusqlite::Result<Option<String>> {
    let transaction = db.transaction()?;
    // A browser that kept its cookie after the database was moved or restored is known again.
    transaction.execute(
        "INSERT OR IGNORE INTO browser_markers (marker_hash, created_at) VALUES (?1, ?2)",
        params![marker_hash, now],
    )?;
    transaction.execute(
        "INSERT INTO person_markers (marker_hash, person_id, last_seen) VALUES (?1, ?2, ?3)
         ON CONFLICT(marker_hash, person_id) DO UPDATE SET last_seen = excluded.last_seen",
        params![marker_hash, person, now],
    )?;
    let mut found = None;
    if !is_banned(&transaction, person)? {
        let others: Vec<String> = {
            let mut statement = transaction.prepare(
                "SELECT person_id FROM person_markers WHERE marker_hash = ?1 AND person_id != ?2
                 ORDER BY last_seen DESC",
            )?;
            statement
                .query_map(params![marker_hash, person], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        for other in others {
            if is_banned(&transaction, &other)? && !pair_settled(&transaction, person, &other)? {
                found = Some(other);
                break;
            }
        }
    }
    transaction.commit()?;
    Ok(found)
}

/// True when a notice about this pair is still open, was released, or its ban was lifted.
fn pair_settled(db: &Connection, person: &str, banned: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM ban_evasion_notices n LEFT JOIN sanctions s ON s.id = n.sanction_id
         WHERE n.person_id = ?1 AND n.banned_person_id = ?2
           AND (n.decision IS NULL OR n.decision = 'release' OR s.lifted_at IS NOT NULL))",
        params![person, banned],
        |row| row.get(0),
    )
}

/// The marker to hand to the browser after a sign-in, when it had none yet.
#[derive(Debug, Default)]
pub struct BrowserCheck {
    /// The new cookie value.
    pub new_marker: Option<String>,
}

/// Remembers the browser a person signed in from and acts when a banned person used it before.
///
/// `cookie` is the marker the browser sent, if any. A browser without a valid one gets a new,
/// unique marker, returned in [`BrowserCheck::new_marker`] for the cookie.
///
/// # Errors
/// Fails on database or cryptography errors.
pub async fn check_browser(
    app: &App,
    person: &str,
    cookie: Option<&str>,
) -> Result<BrowserCheck, AppError> {
    let pepper = pepper(app).await?;
    let now = now_ms();
    let mut check = BrowserCheck::default();
    let marker_hash = if let Some(known) = cookie.and_then(parse_marker) {
        keyed_hash(&pepper, "marker", known)?
    } else {
        let mut candidates = Vec::with_capacity(MARKER_ATTEMPTS);
        for _ in 0..MARKER_ATTEMPTS {
            let value = hex::encode(random_bytes::<MARKER_BYTES>()?);
            let hash = keyed_hash(&pepper, "marker", &value)?;
            candidates.push((value, hash));
        }
        let claimed = app
            .db
            .run(move |db| claim_marker(db, candidates, now))
            .await?;
        let (value, hash) = claimed.ok_or(CryptoError::Random)?;
        check.new_marker = Some(value);
        hash
    };
    let owner = person.to_owned();
    let banned = app
        .db
        .run(move |db| link_browser(db, &marker_hash, &owner, now))
        .await?;
    if let Some(banned) = banned {
        report(app, person, &banned).await?;
    }
    Ok(check)
}

/// Bans the account (unless it belongs to staff) and puts a notice in the staff queue.
async fn report(app: &App, person: &str, banned: &str) -> Result<(), AppError> {
    let staff = crate::people::viewer_by_id(app, person.to_owned())
        .await?
        .is_some_and(|viewer| viewer.is_owner() || viewer.can(Permission::DeleteMessages));
    let sanction = if staff {
        None
    } else {
        let lookup = banned.to_owned();
        let banned_name: String = app
            .db
            .run(move |db| {
                db.query_row(
                    "SELECT display_name FROM people WHERE id = ?1",
                    [lookup],
                    |row| row.get(0),
                )
            })
            .await?;
        let request = SanctionRequest {
            target: Target::Person {
                id: person.to_owned(),
            },
            kind: SanctionKind::Ban,
            reason: format!("Схоже на обхід бана: той самий браузер, що й у «{banned_name}»"),
            // Only on this site: the staff decide whether the other platforms follow.
            platforms: vec![Platform::SyrnykCast],
        };
        let bot = app.site().bot_name.clone();
        Some(
            moderation::apply(app, &bot, request, "browser_marker")
                .await?
                .id,
        )
    };
    let id = random_id()?;
    let row = (id, person.to_owned(), banned.to_owned(), sanction, now_ms());
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO ban_evasion_notices (id, person_id, banned_person_id, sanction_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![row.0, row.1, row.2, row.3, row.4],
            )
            .map(|_| ())
        })
        .await?;
    publish_queue(app).await
}

/// A row of the staff queue «Схоже на обхід бана».
#[derive(Debug, Clone, Serialize)]
pub struct NoticeView {
    /// Notice id.
    pub id: String,
    /// The account that signed in.
    pub person_id: String,
    /// Its name.
    pub person_name: String,
    /// The banned person it resembles.
    pub banned_person_id: String,
    /// Their name.
    pub banned_name: String,
    /// The account was banned automatically; false when it belongs to staff.
    pub auto_banned: bool,
    /// The automatic ban is still in force.
    pub ban_active: bool,
    /// When, Unix milliseconds.
    pub created_at: i64,
    /// `keep` or `release` once decided.
    pub decision: Option<String>,
    /// Who decided.
    pub decided_by: String,
}

/// Notices, newest first; only the open ones unless `all`.
///
/// # Errors
/// Fails on database errors.
pub async fn list(app: &App, all: bool) -> Result<Vec<NoticeView>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT n.id, n.person_id, p.display_name, n.banned_person_id, b.display_name,
                        n.sanction_id IS NOT NULL, s.lifted_at IS NULL AND s.id IS NOT NULL,
                        n.created_at, n.decision, n.decided_by
                 FROM ban_evasion_notices n
                 JOIN people p ON p.id = n.person_id
                 JOIN people b ON b.id = n.banned_person_id
                 LEFT JOIN sanctions s ON s.id = n.sanction_id
                 WHERE ?1 OR n.decision IS NULL
                 ORDER BY n.created_at DESC LIMIT 200",
            )?;
            statement
                .query_map([all], |row| {
                    Ok(NoticeView {
                        id: row.get(0)?,
                        person_id: row.get(1)?,
                        person_name: row.get(2)?,
                        banned_person_id: row.get(3)?,
                        banned_name: row.get(4)?,
                        auto_banned: row.get(5)?,
                        ban_active: row.get(6)?,
                        created_at: row.get(7)?,
                        decision: row.get(8)?,
                        decided_by: row.get(9)?,
                    })
                })?
                .collect()
        })
        .await?)
}

/// Notices nobody has decided on.
///
/// # Errors
/// Fails on database errors.
pub async fn open_count(app: &App) -> Result<u32, AppError> {
    Ok(app
        .db
        .run(|db| {
            db.query_row(
                "SELECT COUNT(*) FROM ban_evasion_notices WHERE decision IS NULL",
                [],
                |row| row.get(0),
            )
        })
        .await?)
}

async fn publish_queue(app: &App) -> Result<(), AppError> {
    app.publish(ServerEvent::BanEvasion {
        open: open_count(app).await?,
    });
    Ok(())
}

/// What the staff decided about a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// «Залишити бан».
    Keep,
    /// «Це інша людина — розблокувати»: the ban is lifted and the pair is never banned again.
    Release,
}

/// Records a decision about an open notice; `false` when there is no such open notice.
///
/// # Errors
/// Fails on database errors or when lifting the ban fails.
pub async fn decide(
    app: &App,
    actor: &str,
    id: String,
    decision: Decision,
) -> Result<bool, AppError> {
    let word = match decision {
        Decision::Keep => "keep",
        Decision::Release => "release",
    };
    let row = (id.clone(), word, actor.to_owned(), now_ms());
    let sanction: Option<Option<String>> = app
        .db
        .run(move |db| {
            let changed = db.execute(
                "UPDATE ban_evasion_notices SET decision = ?2, decided_by = ?3, decided_at = ?4
                 WHERE id = ?1 AND decision IS NULL",
                params![row.0, row.1, row.2, row.3],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            db.query_row(
                "SELECT sanction_id FROM ban_evasion_notices WHERE id = ?1",
                [&row.0],
                |found| found.get(0),
            )
            .optional()
        })
        .await?;
    let Some(sanction) = sanction else {
        return Ok(false);
    };
    if decision == Decision::Release
        && let Some(sanction) = sanction
    {
        moderation::lift(app, actor, sanction).await?;
    }
    app.audit(actor, &format!("ban_evasion_{word}"), &id, "")
        .await?;
    publish_queue(app).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_differing_only_in_case_and_spaces_are_one() {
        assert_eq!(
            normalize_email(" Olena@Example.UA "),
            normalize_email("olena@example.ua")
        );
        assert_eq!(normalize_email("not an address"), None);
        assert_eq!(normalize_email("@example.ua"), None);
    }

    #[test]
    fn a_marker_and_an_address_never_share_a_hash() {
        let pepper = [7_u8; 32];
        let value = "0123456789abcdef0123456789abcdef";
        assert_ne!(
            keyed_hash(&pepper, "marker", value).unwrap(),
            keyed_hash(&pepper, "email", value).unwrap()
        );
        assert_ne!(
            keyed_hash(&pepper, "marker", value).unwrap(),
            keyed_hash(&[8_u8; 32], "marker", value).unwrap(),
            "another server's secret gives another hash"
        );
    }

    #[test]
    fn only_well_formed_markers_are_read() {
        assert!(parse_marker("0123456789abcdef0123456789abcdef").is_some());
        assert!(parse_marker("0123456789ABCDEF0123456789ABCDEF").is_none());
        assert!(parse_marker("short").is_none());
        assert!(parse_marker("0123456789abcdef0123456789abcdeg").is_none());
    }

    #[test]
    fn a_taken_marker_is_replaced_by_the_next_one() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE browser_markers (marker_hash TEXT PRIMARY KEY, created_at INTEGER NOT NULL);
             INSERT INTO browser_markers VALUES ('taken', 1);",
        )
        .unwrap();
        let candidates = vec![
            ("first".to_owned(), "taken".to_owned()),
            ("second".to_owned(), "free".to_owned()),
        ];
        assert_eq!(
            claim_marker(&db, candidates, 2).unwrap(),
            Some(("second".to_owned(), "free".to_owned()))
        );
        let all_taken = vec![("again".to_owned(), "free".to_owned())];
        assert_eq!(claim_marker(&db, all_taken, 3).unwrap(), None);
    }
}
