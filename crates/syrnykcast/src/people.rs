//! People, identities, sessions and roles.

use crate::app::{App, AppError};
use crate::crypto::{random_id, random_token, sha256_hex};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashSet;
use syrnyk_bridge::now_ms;
use syrnyk_core::identity::{clean_display_name, display_name_key};
use syrnyk_core::roles::{BuiltinRole, Permission};

/// Session lifetime.
pub const SESSION_DAYS: i64 = 30;
/// The owner signs in again every day: this session can change everything.
pub const OWNER_SESSION_DAYS: i64 = 1;
const DAY_MS: i64 = 86_400_000;
/// Numbered name variants tried when a name is taken.
const NAME_ATTEMPTS: usize = 100;
/// Free variants offered when a wanted name is taken.
const NAME_SUGGESTIONS: usize = 3;

/// The signed-in person behind a request.
#[derive(Debug, Clone, Serialize)]
pub struct Viewer {
    /// Person id.
    pub id: String,
    /// Name in chat.
    pub display_name: String,
    /// Role identifiers.
    pub roles: Vec<String>,
    /// Allowed actions.
    pub permissions: HashSet<Permission>,
    /// May write words the filter would stop.
    pub filter_exempt: bool,
    /// Hash of the chosen picture.
    pub avatar: Option<String>,
}

impl Viewer {
    /// True when the person may perform an action.
    #[must_use]
    pub fn can(&self, permission: Permission) -> bool {
        self.permissions.contains(&permission)
    }

    /// True for the server owner.
    #[must_use]
    pub fn is_owner(&self) -> bool {
        self.roles
            .iter()
            .any(|role| role == BuiltinRole::Owner.id())
    }
}

/// The permissions this site has already given to its built-in roles.
const SEEDED_SETTING: &str = "seeded_permissions";

/// Creates missing built-in roles. The rights of the others stay as the streamer set them; only a
/// permission that came with a new version is added to the roles that have it from the start.
pub fn seed_roles(db: &Connection) -> rusqlite::Result<()> {
    use rusqlite::OptionalExtension;
    let seeded: Option<Vec<String>> = db
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [SEEDED_SETTING],
            |row| row.get::<_, String>(0),
        )
        .optional()?
        .and_then(|text| serde_json::from_str(&text).ok());
    let name = |permission: &Permission| {
        serde_json::to_value(permission)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    // The owner has every permission there is.
    let all: Vec<String> = BuiltinRole::Owner.permissions().iter().map(name).collect();
    for role in BuiltinRole::ALL {
        let own = role.permissions().iter().map(name);
        if let Some(seeded) = seeded.as_ref().filter(|_| role != BuiltinRole::Owner) {
            let stored: Option<String> = db
                .query_row(
                    "SELECT permissions FROM roles WHERE id = ?1",
                    [role.id()],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(stored) = stored {
                let mut rights: Vec<String> = serde_json::from_str(&stored).unwrap_or_default();
                let before = rights.len();
                rights.extend(own.filter(|right| !seeded.contains(right)));
                if rights.len() > before {
                    db.execute(
                        "UPDATE roles SET permissions = ?2 WHERE id = ?1",
                        (role.id(), serde_json::json!(rights).to_string()),
                    )?;
                }
                continue;
            }
        }
        let permissions = serde_json::to_string(role.permissions()).unwrap_or_else(|_| "[]".into());
        db.execute(
            "INSERT INTO roles (id, title, permissions, builtin) VALUES (?1, ?2, ?3, 1)
             ON CONFLICT(id) DO UPDATE SET permissions = excluded.permissions",
            (role.id(), role.title(), permissions),
        )?;
    }
    db.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (SEEDED_SETTING, serde_json::json!(all).to_string()),
    )?;
    Ok(())
}

/// Numbers written after a taken name, smallest first (В-702).
///
/// Only the digits 2, 8 and 9 are used: 0, 1 and 3–7 pass for the letters о, і, е/з, а, s, б and
/// т, so «Олена3» would look like another name instead of a numbered one. Look-alike names stay
/// refused either way (`display_name_key`); this only keeps the offered names readable.
fn name_numbers() -> impl Iterator<Item = String> {
    (2_u32..).map(|number| number.to_string()).filter(|number| {
        number
            .bytes()
            .all(|digit| matches!(digit, b'2' | b'8' | b'9'))
    })
}

fn name_is_taken(db: &Connection, key: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM people WHERE name_key = ?1)",
        [key],
        |row| row.get(0),
    )
}

/// Free variants of a name: the name itself first, then numbered ones.
fn free_variants(
    db: &Connection,
    base: &str,
    attempts: usize,
    wanted: usize,
) -> rusqlite::Result<Vec<(String, String)>> {
    let base: String = base.chars().take(26).collect();
    let candidates = std::iter::once(base.clone())
        .chain(name_numbers().map(|number| format!("{base}{number}")))
        .take(attempts);
    let mut free = Vec::new();
    for candidate in candidates {
        let key = display_name_key(&candidate);
        if !name_is_taken(db, &key)? && free.iter().all(|(_, other)| *other != key) {
            free.push((candidate, key));
            if free.len() == wanted {
                break;
            }
        }
    }
    Ok(free)
}

fn free_name(db: &Connection, wanted: &str) -> rusqlite::Result<(String, String)> {
    let base = clean_display_name(wanted).unwrap_or_else(|_| "Глядач".to_owned());
    if let Some(found) = free_variants(db, &base, NAME_ATTEMPTS, 1)?.pop() {
        return Ok(found);
    }
    let suffix: String = random_id()
        .map_err(|_| rusqlite::Error::InvalidQuery)?
        .chars()
        .take(8)
        .collect();
    let candidate = format!("Глядач-{suffix}");
    let key = display_name_key(&candidate);
    Ok((candidate, key))
}

/// Inserts a person with a free, non-confusable name.
pub fn insert_person(
    db: &Connection,
    wanted_name: &str,
    password_hash: Option<&str>,
) -> rusqlite::Result<String> {
    let id = random_id().map_err(|_| rusqlite::Error::InvalidQuery)?;
    let (name, key) = free_name(db, wanted_name)?;
    db.execute(
        "INSERT INTO people (id, display_name, name_key, password_hash, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, name, key, password_hash, now_ms()],
    )?;
    Ok(id)
}

/// Outcome of attaching an external identity.
#[derive(Debug, PartialEq, Eq)]
pub enum IdentityResult {
    /// The person to sign in.
    Person(String),
    /// The identity already belongs to somebody else.
    OwnedByAnother,
    /// The identity is linked to the owner, who signs in only with the password.
    OwnerUsesPassword,
    /// The provider's verified e-mail address belongs to a banned person (В-703).
    Banned,
}

/// Finds the person for a verified identity, creating one when needed.
///
/// With `link_to` the identity is added to that person, and is refused if someone else has it.
/// `email_hash` is the hash of the verified address the provider gave (`ban_evasion::email_hash`).
#[allow(clippy::too_many_arguments)]
pub async fn resolve_identity(
    app: &App,
    provider: String,
    subject: String,
    handle: String,
    suggested_name: String,
    avatar_url: String,
    link_to: Option<String>,
    email_hash: Option<String>,
) -> Result<IdentityResult, AppError> {
    let result = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let existing: Option<String> = transaction
                .query_row(
                    "SELECT person_id FROM identities WHERE provider = ?1 AND subject = ?2",
                    (&provider, &subject),
                    |row| row.get(0),
                )
                .optional()?;
            // The same verified address as a banned person: whoever it is, they stay out. A banned
            // person may still sign in to their own account, to read or to delete it.
            let known_person = existing.clone().or_else(|| link_to.clone());
            if let Some(hash) = &email_hash
                && crate::ban_evasion::banned_by_email(&transaction, hash, known_person.as_deref())?
            {
                return Ok(IdentityResult::Banned);
            }
            let outcome = match (existing, link_to) {
                (Some(owner), Some(wanted)) if owner != wanted => IdentityResult::OwnedByAnother,
                // A stolen external account must never open the administrator's session.
                (Some(owner), None) if is_owner(&transaction, &owner)? => IdentityResult::OwnerUsesPassword,
                (Some(owner), _) => {
                    transaction.execute(
                        "UPDATE identities SET handle = ?1, avatar_url = ?2, email_hash = COALESCE(?5, email_hash)
                         WHERE provider = ?3 AND subject = ?4",
                        (&handle, &avatar_url, &provider, &subject, &email_hash),
                    )?;
                    IdentityResult::Person(owner)
                }
                (None, link_to) => {
                    let person = match link_to {
                        Some(person) => person,
                        None => insert_person(&transaction, &suggested_name, None)?,
                    };
                    transaction.execute(
                        "INSERT INTO identities (provider, subject, person_id, handle, avatar_url, created_at, email_hash)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![provider, subject, person, handle, avatar_url, now_ms(), email_hash],
                    )?;
                    if provider == "twitch" {
                        transaction.execute(
                            "INSERT OR REPLACE INTO platform_links (platform, platform_user_id, person_id) VALUES ('twitch', ?1, ?2)",
                            (&subject, &person),
                        )?;
                    }
                    IdentityResult::Person(person)
                }
            };
            transaction.commit()?;
            Ok(outcome)
        })
        .await?;
    Ok(result)
}

fn is_owner(db: &Connection, person: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM person_roles WHERE person_id = ?1 AND role_id = 'owner')",
        [person],
        |row| row.get(0),
    )
}

/// One external account attached to a person.
#[derive(Debug, Clone, Serialize)]
pub struct LinkedIdentity {
    /// Provider name.
    pub provider: String,
    /// Permanent id.
    pub subject: String,
    /// Handle shown to people.
    pub handle: String,
    /// A picture can be taken from this account.
    pub has_avatar: bool,
}

/// External accounts of a person.
pub async fn identities(app: &App, person: String) -> Result<Vec<LinkedIdentity>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT provider, subject, handle, avatar_url FROM identities WHERE person_id = ?1 ORDER BY created_at",
            )?;
            let rows = statement.query_map([person], |row| {
                Ok(LinkedIdentity {
                    provider: row.get(0)?,
                    subject: row.get(1)?,
                    handle: row.get(2)?,
                    has_avatar: !row.get::<_, String>(3)?.is_empty(),
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// Picture address of one of the person's own accounts.
pub async fn identity_avatar(
    app: &App,
    person: String,
    provider: String,
    subject: String,
) -> Result<Option<String>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT avatar_url FROM identities WHERE person_id = ?1 AND provider = ?2 AND subject = ?3",
                (person, provider, subject),
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

/// Sets or clears the picture shown next to a person.
pub async fn set_avatar(app: &App, person: String, hash: Option<String>) -> Result<(), AppError> {
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE people SET avatar_hash = ?1 WHERE id = ?2",
                (hash, person),
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Result of removing a linked account.
#[derive(Debug, PartialEq, Eq)]
pub enum UnlinkResult {
    /// It was removed.
    Done,
    /// It was the only way to sign in.
    LastSignIn,
    /// No such account.
    Missing,
}

/// Removes a linked account while keeping a way to sign in.
pub async fn unlink_identity(
    app: &App,
    person: String,
    provider: String,
    subject: String,
) -> Result<UnlinkResult, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let (count, has_password): (i64, bool) = transaction.query_row(
                "SELECT (SELECT COUNT(*) FROM identities WHERE person_id = ?1),
                        (SELECT password_hash IS NOT NULL FROM people WHERE id = ?1)",
                [&person],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            if count <= 1 && !has_password {
                return Ok(UnlinkResult::LastSignIn);
            }
            let removed = transaction.execute(
                "DELETE FROM identities WHERE person_id = ?1 AND provider = ?2 AND subject = ?3",
                (&person, &provider, &subject),
            )?;
            if provider == "twitch" {
                transaction.execute(
                    "DELETE FROM platform_links WHERE platform = 'twitch' AND platform_user_id = ?1 AND person_id = ?2",
                    (&subject, &person),
                )?;
            }
            transaction.commit()?;
            Ok(if removed == 0 { UnlinkResult::Missing } else { UnlinkResult::Done })
        })
        .await?)
}

/// Creates a session and returns the secret cookie value.
pub async fn create_session(app: &App, person_id: String, days: i64) -> Result<String, AppError> {
    let token = random_token()?;
    let hash = sha256_hex(token.as_bytes());
    let now = now_ms();
    app.db
        .run(move |db| {
            db.execute("DELETE FROM sessions WHERE expires_at < ?1", [now])?;
            db.execute(
                "INSERT INTO sessions (token_hash, person_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
                params![hash, person_id, now, now + days * DAY_MS],
            )
            .map(|_| ())
        })
        .await?;
    Ok(token)
}

/// Ends a session.
pub async fn delete_session(app: &App, token: &str) -> Result<(), AppError> {
    let hash = sha256_hex(token.as_bytes());
    let person: Option<String> = app
        .db
        .run(move |db| {
            db.query_row(
                "DELETE FROM sessions WHERE token_hash = ?1 RETURNING person_id",
                [hash],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    // Other tabs of the same browser came with the same session.
    if let Some(person) = person {
        crate::sessions::changed(app, &person);
    }
    Ok(())
}

/// Loads a person with roles and permissions.
pub fn load_viewer(db: &Connection, person_id: &str) -> rusqlite::Result<Option<Viewer>> {
    let person = db
        .query_row(
            "SELECT display_name, filter_exempt, avatar_hash FROM people WHERE id = ?1",
            [person_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((display_name, filter_exempt, avatar)) = person else {
        return Ok(None);
    };
    let mut statement = db.prepare(
        "SELECT r.id, r.permissions FROM roles r JOIN person_roles p ON p.role_id = r.id WHERE p.person_id = ?1",
    )?;
    let rows = statement.query_map([person_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut roles = Vec::new();
    let mut permissions = HashSet::new();
    for row in rows {
        let (role, granted) = row?;
        roles.push(role);
        permissions.extend(serde_json::from_str::<Vec<Permission>>(&granted).unwrap_or_default());
    }
    Ok(Some(Viewer {
        id: person_id.to_owned(),
        display_name,
        roles,
        permissions,
        filter_exempt,
        avatar,
    }))
}

/// Finds the person for a session cookie.
pub async fn viewer_for_session(app: &App, token: &str) -> Result<Option<Viewer>, AppError> {
    viewer_for_hash(app, sha256_hex(token.as_bytes())).await
}

/// Finds the person for the stored hash of a session, for connections that outlive one request.
pub async fn viewer_for_hash(app: &App, hash: String) -> Result<Option<Viewer>, AppError> {
    let viewer = app
        .db
        .run(move |db| {
            let person: Option<String> = db
                .query_row(
                    "SELECT person_id FROM sessions WHERE token_hash = ?1 AND expires_at > ?2",
                    (hash, now_ms()),
                    |row| row.get(0),
                )
                .optional()?;
            person.map_or(Ok(None), |person| load_viewer(db, &person))
        })
        .await?;
    Ok(viewer)
}

/// Loads a person by id.
pub async fn viewer_by_id(app: &App, person_id: String) -> Result<Option<Viewer>, AppError> {
    Ok(app.db.run(move |db| load_viewer(db, &person_id)).await?)
}

/// True once an owner account exists.
pub async fn owner_exists(app: &App) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM person_roles WHERE role_id = 'owner')",
                [],
                |row| row.get(0),
            )
        })
        .await?)
}

/// Most renames a person may make in a day: each one is announced in chat, so the limit keeps the
/// chat from filling with them.
pub const RENAMES_PER_DAY: i64 = 3;

/// Why a rename was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum RenameResult {
    /// The name was saved; the earlier name is given when it differs.
    Done {
        /// The new name.
        name: String,
        /// The name before, when the person really changed it.
        old: Option<String>,
    },
    /// The name is invalid.
    Invalid,
    /// Someone has this or a look-alike name; free numbered variants are offered instead.
    Taken {
        /// Up to three free variants.
        suggestions: Vec<String>,
    },
    /// [`RENAMES_PER_DAY`] renames already today.
    TooOften,
}

/// Changes a display name while protecting everybody else's.
pub async fn rename(
    app: &App,
    person_id: String,
    wanted: String,
) -> Result<RenameResult, AppError> {
    let Ok(name) = clean_display_name(&wanted) else {
        return Ok(RenameResult::Invalid);
    };
    let key = display_name_key(&name);
    let result = app
        .db
        .run(move |db| {
            let holder: Option<String> = db
                .query_row("SELECT id FROM people WHERE name_key = ?1", [&key], |row| {
                    row.get(0)
                })
                .optional()?;
            if holder.is_some_and(|holder| holder != person_id) {
                let suggestions = free_variants(db, &name, NAME_ATTEMPTS, NAME_SUGGESTIONS)?
                    .into_iter()
                    .map(|(variant, _)| variant)
                    .collect();
                return Ok(RenameResult::Taken { suggestions });
            }
            let current: String = db.query_row(
                "SELECT display_name FROM people WHERE id = ?1",
                [&person_id],
                |row| row.get(0),
            )?;
            if current == name {
                return Ok(RenameResult::Done { name, old: None });
            }
            let now = now_ms();
            let recent: i64 = db.query_row(
                "SELECT COUNT(*) FROM name_history WHERE person_id = ?1 AND changed_at > ?2",
                (&person_id, now - DAY_MS),
                |row| row.get(0),
            )?;
            if recent >= RENAMES_PER_DAY {
                return Ok(RenameResult::TooOften);
            }
            let transaction = db.transaction()?;
            transaction.execute(
                "UPDATE people SET display_name = ?1, name_key = ?2 WHERE id = ?3",
                (&name, &key, &person_id),
            )?;
            transaction.execute(
                "INSERT INTO name_history (person_id, old_name, new_name, changed_at) VALUES (?1, ?2, ?3, ?4)",
                (&person_id, &current, &name, now),
            )?;
            transaction.commit()?;
            Ok(RenameResult::Done {
                name,
                old: Some(current),
            })
        })
        .await?;
    Ok(result)
}

/// A name a person had before.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EarlierName {
    /// The name.
    pub name: String,
    /// When it was replaced, Unix milliseconds.
    pub until: i64,
}

/// Most earlier names a profile lists.
pub const EARLIER_NAMES_SHOWN: i64 = 10;
