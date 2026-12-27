//! A Fluxer community for subscribers only (requirement В-632).
//!
//! The streamer adds a bot to their Fluxer community and gives it the right to make invites and
//! to manage roles, then names the community, the channel invites lead to and the «Subscriber»
//! role. A subscriber presses «Get an invite» on the site and gets a one-time invite that runs out
//! within a day: Fluxer has no OAuth scope that adds a person to a community, so an invite is the
//! only way in. A person who signed in to the site with Fluxer gets the role once they are in the
//! community, and loses it when the subscription ends. Nobody is removed: the subscribers' channels
//! simply disappear for them. Without a Fluxer sign-in the server cannot tell who joined, so no
//! role is given.
//!
//! The roles are checked again every few minutes and after every start, so a subscription that
//! ended while the site was off loses its role as soon as the site is back.
//!
//! The API (docs.fluxer.app): the bot's token goes in `Authorization: Bot <token>`;
//! `GET /v1/guilds/{g}/members/@me` and `GET /v1/guilds/{g}/roles` tell what the bot may do,
//! `POST /v1/channels/{c}/invites` makes an invite, and
//! `PUT`/`DELETE /v1/guilds/{g}/members/{u}/roles/{r}` give and take a role; a person who is not in
//! the community answers 404 `UNKNOWN_MEMBER`. Only the official Fluxer is served for now: separate
//! Fluxer servers have no federation yet, and the role needs the same server the site signs in with.

use crate::app::{App, AppError};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use syrnyk_bridge::now_ms;
use thiserror::Error;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// Encrypted storage key of the bot's token and the chosen community.
const SECRET_KEY: &str = "fluxer_community";
/// Fluxer's permission to make invites.
const CREATE_INSTANT_INVITE: u64 = 1;
/// Fluxer's permission that allows everything.
const ADMINISTRATOR: u64 = 1 << 3;
/// Fluxer's permission to give and take roles.
const MANAGE_ROLES: u64 = 1 << 28;
/// How long an invite stays valid, in seconds: a day, well within Fluxer's limit of a week.
pub const INVITE_SECONDS: i64 = 24 * 60 * 60;
/// Longest token accepted.
const MAX_TOKEN_CHARS: usize = 200;
/// Longest id accepted; Fluxer's ids are numbers of up to 20 digits.
const MAX_ID_CHARS: usize = 24;

/// Talking to Fluxer failed, or the setup is not usable.
#[derive(Debug, Error)]
pub enum FluxerError {
    /// The text cannot be a bot token.
    #[error("Це не схоже на токен бота Fluxer. Скопіюйте його ще раз зі сторінки застосунку.")]
    BadToken,
    /// An id is not a Fluxer id.
    #[error(
        "Номери спільноти, каналу й ролі складаються лише з цифр. Скопіюйте їх ще раз у Fluxer."
    )]
    BadId,
    /// Fluxer refused the token.
    #[error(
        "Fluxer не прийняв токен бота. Перевірте, що скопійовано весь токен, або створіть новий."
    )]
    Refused,
    /// The bot is not in the community.
    #[error(
        "Бота немає в цій спільноті, або номер спільноти інший. Додайте бота за посиланням зі сторінки застосунку."
    )]
    NotInCommunity,
    /// No community is connected.
    #[error("Спільноту Fluxer ще не підключено.")]
    NotConnected,
    /// The person has no running subscription.
    #[error("Запрошення до спільноти отримують передплатники каналу.")]
    NotSubscriber,
    /// Fluxer refused to make an invite.
    #[error(
        "Fluxer не дав зробити запрошення: у бота немає права запрошувати в цей канал. Власник сайту може це виправити."
    )]
    NoInvite,
    /// Fluxer answered in an unknown way.
    #[error(
        "Fluxer відповів не так, як очікувалося ({0}). Можливо, вони змінили API: напишіть про це розробникам SyrnykCast."
    )]
    Unexpected(String),
    /// Fluxer could not be reached.
    #[error("Не вдалося зв'язатися з Fluxer. Спробуйте за хвилину.")]
    Unreachable,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for FluxerError {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredKey {
    token: String,
    guild_id: String,
    channel_id: String,
    role_id: String,
}

impl fmt::Debug for StoredKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoredKey")
            .field("guild_id", &self.guild_id)
            .field("channel_id", &self.channel_id)
            .field("role_id", &self.role_id)
            .finish_non_exhaustive()
    }
}

/// What the owner's panel shows.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct CommunityStatus {
    /// A token is saved.
    pub connected: bool,
    /// The community's number.
    pub guild_id: String,
    /// The channel invites lead to.
    pub channel_id: String,
    /// The role subscribers get.
    pub role_id: String,
    /// What the bot still lacks, in plain words; empty when all is ready.
    pub problems: Vec<String>,
    /// People who have the role now.
    pub with_role: u32,
    /// When the roles were last checked, Unix milliseconds.
    pub synced_at: i64,
    /// The last error of the role check, if any.
    pub error: String,
}

/// The running role keeper.
#[derive(Default)]
pub struct FluxerState {
    status: Mutex<Option<CommunityStatus>>,
    task: Mutex<Option<JoinHandle<()>>>,
    /// Wakes the role keeper before its next turn.
    wake: Notify,
}

impl FluxerState {
    fn update(&self, change: impl FnOnce(&mut CommunityStatus)) {
        if let Some(status) = self
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            change(status);
        }
    }

    fn replace_task(&self, task: Option<JoinHandle<()>>) {
        let old = std::mem::replace(
            &mut *self.task.lock().unwrap_or_else(PoisonError::into_inner),
            task,
        );
        if let Some(old) = old {
            old.abort();
        }
    }
}

/// One role of the community.
#[derive(Debug, Clone, Deserialize)]
struct Role {
    id: String,
    #[serde(default)]
    position: i64,
    #[serde(default, deserialize_with = "permissions")]
    permissions: u64,
}

/// Fluxer sends permissions as a decimal string; a number is taken too.
fn permissions<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<u64, D::Error> {
    let value = Value::deserialize(reader)?;
    Ok(match value {
        Value::String(text) => text.parse().unwrap_or(0),
        Value::Number(number) => number.as_u64().unwrap_or(0),
        _ => 0,
    })
}

/// What the bot lacks to make invites and give `role_id`, in plain words. `everyone` is the role
/// at position 0, which every member has.
fn problems_of(roles: &[Role], bot_roles: &[String], role_id: &str) -> Vec<String> {
    let mine: Vec<&Role> = roles
        .iter()
        .filter(|role| role.position == 0 || bot_roles.contains(&role.id))
        .collect();
    let allowed = mine.iter().fold(0, |all, role| all | role.permissions);
    let admin = allowed & ADMINISTRATOR != 0;
    let mut problems = Vec::new();
    if !admin && allowed & CREATE_INSTANT_INVITE == 0 {
        problems.push(
            "Бот не може запрошувати: дайте його ролі право «Створювати запрошення».".to_owned(),
        );
    }
    if !admin && allowed & MANAGE_ROLES == 0 {
        problems
            .push("Бот не може видавати ролі: дайте його ролі право «Керувати ролями».".to_owned());
    }
    match roles.iter().find(|role| role.id == role_id) {
        None => problems.push(
            "Такої ролі в спільноті немає. Скопіюйте номер ролі «Передплатник» ще раз.".to_owned(),
        ),
        Some(target) if target.position == 0 => problems
            .push("Це роль усіх учасників. Створіть окрему роль для передплатників.".to_owned()),
        Some(target) => {
            let highest = mine.iter().map(|role| role.position).max().unwrap_or(0);
            if highest <= target.position {
                problems.push(
                    "Роль бота стоїть нижче за роль передплатників: у налаштуваннях ролей Fluxer перетягніть роль бота вище."
                        .to_owned(),
                );
            }
        }
    }
    problems
}

/// The panel's view, or `None` when nothing is saved.
#[must_use]
pub fn status(app: &App) -> Option<CommunityStatus> {
    app.fluxer
        .status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Checks the token and the community, saves them and starts keeping the roles. The setup is
/// saved even when the bot still lacks a right, so the owner fixes it in Fluxer and checks again.
///
/// # Errors
/// Fails when the token is refused, the bot is not in the community or an id is malformed.
pub async fn connect(
    app: &Arc<App>,
    token: Option<&str>,
    guild_id: &str,
    channel_id: &str,
    role_id: &str,
    actor: &str,
) -> Result<CommunityStatus, FluxerError> {
    let token = match token.map(str::trim).filter(|token| !token.is_empty()) {
        Some(token) => clean_token(token)?,
        None => {
            app.load_secret::<StoredKey>(SECRET_KEY.into())
                .await?
                .ok_or(FluxerError::BadToken)?
                .token
        }
    };
    let stored = StoredKey {
        token,
        guild_id: clean_id(guild_id)?,
        channel_id: clean_id(channel_id)?,
        role_id: clean_id(role_id)?,
    };
    let problems = check(app, &stored).await?;
    app.save_secret(SECRET_KEY.into(), &stored).await?;
    app.audit(actor, "fluxer_community_connected", &stored.guild_id, "")
        .await?;
    let status = CommunityStatus {
        connected: true,
        guild_id: stored.guild_id.clone(),
        channel_id: stored.channel_id.clone(),
        role_id: stored.role_id.clone(),
        problems,
        with_role: with_role(app).await?,
        ..CommunityStatus::default()
    };
    *app.fluxer
        .status
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(status.clone());
    let task = tokio::spawn(keep_roles(Arc::clone(app), stored));
    app.fluxer.replace_task(Some(task));
    Ok(status)
}

/// Forgets the bot. The roles already given stay in Fluxer: the streamer removes the role there.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn disconnect(app: &App, actor: &str) -> Result<(), AppError> {
    app.fluxer.replace_task(None);
    *app.fluxer
        .status
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    app.delete_secret(SECRET_KEY.into()).await?;
    app.db
        .run(|db| db.execute("DELETE FROM fluxer_roles", []).map(|_| ()))
        .await?;
    app.audit(actor, "fluxer_community_disconnected", "", "")
        .await
}

/// Takes the subscribers' role from a person whose account is being deleted; nothing would remind of
/// it afterwards. A failure is only logged: the account must go in any case.
pub async fn release(app: &App, person_id: &str) {
    let person = person_id.to_owned();
    let given: Result<Option<String>, _> = app
        .db
        .run(move |db| {
            rusqlite::OptionalExtension::optional(db.query_row(
                "SELECT user_id FROM fluxer_roles WHERE person_id = ?1",
                [person],
                |row| row.get(0),
            ))
        })
        .await;
    let (Ok(Some(user)), Ok(Some(stored))) =
        (given, app.load_secret::<StoredKey>(SECRET_KEY.into()).await)
    else {
        return;
    };
    if let Err(error) = role(app, &stored, &user, reqwest::Method::DELETE).await {
        tracing::warn!(%error, "the Fluxer role of a deleted account was not taken away");
    }
}

/// Starts keeping the roles at server start when a bot is saved; the first turn catches up with
/// subscriptions that ended or began while the site was off.
///
/// # Errors
/// Fails when the stored token cannot be read.
pub async fn resume(app: &Arc<App>) -> Result<(), AppError> {
    let Some(stored) = app.load_secret::<StoredKey>(SECRET_KEY.into()).await? else {
        return Ok(());
    };
    *app.fluxer
        .status
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(CommunityStatus {
        connected: true,
        guild_id: stored.guild_id.clone(),
        channel_id: stored.channel_id.clone(),
        role_id: stored.role_id.clone(),
        with_role: with_role(app).await?,
        ..CommunityStatus::default()
    });
    let task = tokio::spawn(keep_roles(Arc::clone(app), stored));
    app.fluxer.replace_task(Some(task));
    Ok(())
}

/// Asks the role keeper to look now, for example after a subscriber says they joined.
pub fn sync_soon(app: &App) {
    app.fluxer.wake.notify_one();
}

/// Whether subscribers can ask for an invite.
#[must_use]
pub fn offered(app: &App) -> bool {
    status(app).is_some_and(|status| status.connected)
}

/// A one-time invite for `person_id`, with whether they signed in with Fluxer and so will get
/// the role.
///
/// # Errors
/// Fails when nothing is connected, the person is not a subscriber or Fluxer refuses.
pub async fn invite(app: &App, person_id: &str) -> Result<Value, FluxerError> {
    let stored = app
        .load_secret::<StoredKey>(SECRET_KEY.into())
        .await?
        .ok_or(FluxerError::NotConnected)?;
    if crate::subscriptions::status(app, person_id.to_owned())
        .await?
        .is_none()
    {
        return Err(FluxerError::NotSubscriber);
    }
    let body =
        json!({ "max_uses": 1, "max_age": INVITE_SECONDS, "unique": true, "temporary": false });
    let answer = call(
        app,
        &stored.token,
        reqwest::Method::POST,
        &format!("/v1/channels/{}/invites", stored.channel_id),
        Some(&body),
    )
    .await;
    let answer = match answer {
        Ok(answer) => answer,
        Err(FluxerError::NotInCommunity) => return Err(FluxerError::NoInvite),
        Err(other) => return Err(other),
    };
    let code = answer["code"]
        .as_str()
        .filter(|code| {
            !code.is_empty()
                && code
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .ok_or_else(|| FluxerError::Unexpected("invite".into()))?;
    let linked = fluxer_user(app, person_id).await?.is_some();
    sync_soon(app);
    Ok(json!({
        "url": format!("{}/{code}", app.endpoints.fluxer_invite.trim_end_matches('/')),
        "expires_at": now_ms() + INVITE_SECONDS * 1000,
        "linked": linked,
    }))
}

/// How many people have the role now.
async fn with_role(app: &App) -> Result<u32, AppError> {
    Ok(app
        .db
        .run(|db| db.query_row("SELECT COUNT(*) FROM fluxer_roles", [], |row| row.get(0)))
        .await?)
}

/// The beginning of the sign-in ids of people who signed in with this Fluxer server.
fn subject_prefix(app: &App) -> String {
    let host = url::Url::parse(&app.endpoints.fluxer_api)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    format!("{host}:")
}

/// The person's Fluxer user id, when they signed in with Fluxer.
async fn fluxer_user(app: &App, person_id: &str) -> Result<Option<String>, AppError> {
    let prefix = subject_prefix(app);
    let person_id = person_id.to_owned();
    let subjects: Vec<String> = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT subject FROM identities WHERE provider = 'fluxer' AND person_id = ?1",
            )?;
            let rows = statement.query_map([person_id], |row| row.get(0))?;
            rows.collect()
        })
        .await?;
    Ok(subjects
        .into_iter()
        .find_map(|subject| subject.strip_prefix(&prefix).map(str::to_owned)))
}

/// Gives the role to subscribers in the community and takes it from those whose subscription
/// ended, until the bot is removed or replaced.
async fn keep_roles(app: Arc<App>, stored: StoredKey) {
    loop {
        match sync(&app, &stored).await {
            Ok(count) => app.fluxer.update(|status| {
                status.with_role = count;
                status.synced_at = now_ms();
                status.error.clear();
            }),
            Err(error) => {
                tracing::warn!(%error, "Fluxer roles could not be checked");
                let text = error.to_string();
                app.fluxer.update(|status| status.error = text);
            }
        }
        tokio::select! {
            () = tokio::time::sleep(app.endpoints.fluxer_sync) => {}
            () = app.fluxer.wake.notified() => {}
        }
    }
}

/// One turn of the role keeper; the number of people with the role after it.
async fn sync(app: &App, stored: &StoredKey) -> Result<u32, FluxerError> {
    let prefix = subject_prefix(app);
    let now = now_ms();
    let free = app.site().free_site;
    let (wanted, given): (HashMap<String, String>, HashMap<String, String>) = app
        .db
        .run(move |db| {
            let mut wanted = HashMap::new();
            if !free {
                let mut statement = db.prepare(
                    "SELECT s.person_id, i.subject FROM subscriptions s
                     JOIN identities i ON i.person_id = s.person_id AND i.provider = 'fluxer'
                     WHERE s.expires_at > ?1",
                )?;
                let rows = statement.query_map(params![now], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?;
                for row in rows {
                    let (person, subject) = row?;
                    if let Some(user) = subject.strip_prefix(&prefix) {
                        wanted.insert(person, user.to_owned());
                    }
                }
            }
            let mut statement = db.prepare("SELECT person_id, user_id FROM fluxer_roles")?;
            let given = statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<HashMap<String, String>, _>>()?;
            Ok((wanted, given))
        })
        .await?;
    for (person, user) in &given {
        if wanted.get(person) == Some(user) {
            continue;
        }
        match role(app, stored, user, reqwest::Method::DELETE).await {
            Ok(()) | Err(FluxerError::NotInCommunity) => {
                let person = person.clone();
                app.db
                    .run(move |db| {
                        db.execute("DELETE FROM fluxer_roles WHERE person_id = ?1", [person])
                            .map(|_| ())
                    })
                    .await?;
            }
            Err(error) => return Err(error),
        }
    }
    for (person, user) in &wanted {
        if given.get(person) == Some(user) {
            continue;
        }
        match role(app, stored, user, reqwest::Method::PUT).await {
            Ok(()) => {
                let (person, user) = (person.clone(), user.clone());
                app.db
                    .run(move |db| {
                        db.execute(
                            "INSERT OR REPLACE INTO fluxer_roles (person_id, user_id, given_at) VALUES (?1, ?2, ?3)",
                            params![person, user, now_ms()],
                        )
                        .map(|_| ())
                    })
                    .await?;
            }
            // Not in the community yet: they get the role once they join.
            Err(FluxerError::NotInCommunity) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(with_role(app).await?)
}

/// Gives (`PUT`) or takes (`DELETE`) the subscribers' role.
async fn role(
    app: &App,
    stored: &StoredKey,
    user: &str,
    method: reqwest::Method,
) -> Result<(), FluxerError> {
    if clean_id(user).is_err() {
        return Err(FluxerError::NotInCommunity);
    }
    call(
        app,
        &stored.token,
        method,
        &format!(
            "/v1/guilds/{}/members/{user}/roles/{}",
            stored.guild_id, stored.role_id
        ),
        None,
    )
    .await
    .map(|_| ())
}

/// What the bot lacks in the community.
async fn check(app: &App, stored: &StoredKey) -> Result<Vec<String>, FluxerError> {
    let me = call(
        app,
        &stored.token,
        reqwest::Method::GET,
        &format!("/v1/guilds/{}/members/@me", stored.guild_id),
        None,
    )
    .await?;
    let bot_roles: Vec<String> = me["roles"]
        .as_array()
        .map(|roles| {
            roles
                .iter()
                .filter_map(|role| role.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let roles = call(
        app,
        &stored.token,
        reqwest::Method::GET,
        &format!("/v1/guilds/{}/roles", stored.guild_id),
        None,
    )
    .await?;
    let roles: Vec<Role> =
        serde_json::from_value(roles).map_err(|_| FluxerError::Unexpected("roles".into()))?;
    Ok(problems_of(&roles, &bot_roles, &stored.role_id))
}

fn clean_token(token: &str) -> Result<String, FluxerError> {
    let token = token.trim();
    let token = token.strip_prefix("Bot ").unwrap_or(token);
    if token.is_empty()
        || token.chars().count() > MAX_TOKEN_CHARS
        || !token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(FluxerError::BadToken);
    }
    Ok(token.to_owned())
}

fn clean_id(id: &str) -> Result<String, FluxerError> {
    let id = id.trim();
    if id.is_empty() || id.len() > MAX_ID_CHARS || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(FluxerError::BadId);
    }
    Ok(id.to_owned())
}

async fn call(
    app: &App,
    token: &str,
    method: reqwest::Method,
    path: &str,
    body: Option<&Value>,
) -> Result<Value, FluxerError> {
    let mut request = app
        .http
        .request(
            method,
            format!("{}{path}", app.endpoints.fluxer_api.trim_end_matches('/')),
        )
        .header("Authorization", format!("Bot {token}"))
        .header(
            "User-Agent",
            concat!("SyrnykCast/", env!("CARGO_PKG_VERSION")),
        );
    if let Some(body) = body {
        request = request.json(body);
    }
    let response = request.send().await.map_err(|_| FluxerError::Unreachable)?;
    let status = response.status().as_u16();
    let answer: Value = crate::netguard::read_json(response)
        .await
        .unwrap_or_default();
    match status {
        200..=299 => Ok(answer),
        401 => Err(FluxerError::Refused),
        403 if path.ends_with("/invites") => Err(FluxerError::NoInvite),
        404 => Err(FluxerError::NotInCommunity),
        other => Err(FluxerError::Unexpected(format!(
            "{other} {}",
            answer["code"].as_str().unwrap_or_default()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(id: &str, position: i64, permissions: u64) -> Role {
        Role {
            id: id.into(),
            position,
            permissions,
        }
    }

    #[test]
    fn the_bot_needs_both_rights_and_a_higher_role() {
        let roles = [
            role("1", 0, 0),
            role("2", 1, 0),
            role("3", 2, CREATE_INSTANT_INVITE | MANAGE_ROLES),
        ];
        assert!(problems_of(&roles, &["3".into()], "2").is_empty());
        // Below the subscribers' role.
        assert_eq!(problems_of(&roles, &["3".into()], "3").len(), 1);
        // No rights at all, and no role above.
        assert_eq!(problems_of(&roles, &[], "2").len(), 3);
        // An administrator may do everything, but still not above itself.
        let admin = [
            role("1", 0, 0),
            role("2", 1, 0),
            role("4", 5, ADMINISTRATOR),
        ];
        assert!(problems_of(&admin, &["4".into()], "2").is_empty());
        assert_eq!(
            problems_of(&admin, &["4".into()], "1").len(),
            1,
            "everyone's role"
        );
        assert_eq!(
            problems_of(&admin, &["4".into()], "9").len(),
            1,
            "no such role"
        );
    }

    #[test]
    fn permissions_come_as_text_or_numbers() {
        let roles: Vec<Role> = serde_json::from_value(json!([
            {"id": "1", "position": 0, "permissions": "268435457"},
            {"id": "2", "position": 1, "permissions": 1024},
        ]))
        .unwrap();
        assert_eq!(roles[0].permissions, MANAGE_ROLES | CREATE_INSTANT_INVITE);
        assert_eq!(roles[1].permissions, 1024);
    }

    #[test]
    fn only_digits_make_an_id_and_tokens_lose_their_prefix() {
        assert_eq!(clean_id(" 1234 ").unwrap(), "1234");
        assert!(clean_id("12a").is_err());
        assert!(clean_id("../1").is_err());
        assert_eq!(clean_token("Bot abc.DEF-1").unwrap(), "abc.DEF-1");
        assert!(clean_token("abc def").is_err());
    }
}
