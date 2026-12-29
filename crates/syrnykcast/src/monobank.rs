//! Donations to the streamer's own monobank jar (requirements В-626 and В-629, first slice).
//!
//! The owner makes a personal read-only token at api.monobank.ua, pastes it here and picks one of
//! the jars the token sees. The server keeps the token encrypted and reads the jar's statement once
//! a minute, the most monobank allows. Each new top-up becomes a «Підтримка» line in chat, like a
//! Donatello donation, tops up the wallet whose `SC-…` code the comment carries and counts towards
//! a running fundraising goal.
//!
//! The donor's name stays out: monobank shows it to the jar's owner, but the donor never chose to
//! show it on a stream, so the chat says «Анонім» and shows only the comment, which the donor wrote
//! for the streamer. After a pause the server reads what it missed, up to the 31 days monobank keeps,
//! and credits wallets and the goal from it without filling the chat with old lines.
//!
//! When the site is reachable over HTTPS, the server also asks monobank to push every movement to
//! a secret address on the site (`POST /personal/webhook`), so a top-up shows the same second; the
//! once-a-minute read stays as the fallback and the same movement never counts twice. monobank signs
//! nothing, so only the secret in the address tells its pushes from anyone else's, and it turns
//! the push off after three failed deliveries, so the server asks again after every start.
//!
//! The API (`docs/RESEARCH.md`): `GET /personal/client-info` lists the jars, and
//! `GET /personal/statement/{jar}/{from}` lists the jar's movements since `from` (Unix seconds),
//! with the token in the `X-Token` header. Both answer once a minute per token.
//!
//! The other way is a file with ready donations, for an owner who keeps the token away from the
//! server ([`crate::monobank_file`]). Only one of the two works at a time: with a file named in the
//! server's settings nothing here takes a token or contacts monobank.

use crate::app::{App, AppError};
use crate::donatello::{ANONYMOUS, MAX_MESSAGE_CHARS, shorten, without_code};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::NoticeChoice;
use thiserror::Error;
use tokio::task::JoinHandle;

/// Encrypted storage key of the token and the chosen jar.
const SECRET_KEY: &str = "monobank";
/// Settings key of the movements already counted.
const SEEN_KEY: &str = "monobank_seen";
/// Settings key of the moment up to which the statement was read, Unix seconds.
const READ_UP_TO_KEY: &str = "monobank_read_up_to";
/// Movement ids remembered, so none counts twice, even after a restart.
const SEEN_LIMIT: usize = 500;
/// The longest a statement reaches back, in seconds: monobank's 31 days less an hour of margin.
const LONGEST_HISTORY_S: i64 = 2_682_000 - 3_600;
/// Seconds read again before the last read, so a movement booked a moment late is not missed.
const OVERLAP_S: i64 = 120;
/// A top-up older than this when it is read is credited without a chat line.
pub(crate) const FRESH_MS: i64 = 10 * 60_000;
/// Longest pause between reads after errors.
const LONGEST_PAUSE: Duration = Duration::from_secs(600);
/// Longest token accepted; monobank's are 44 characters.
const MAX_TOKEN_CHARS: usize = 100;
/// The jars a token sees stay known this long, so picking one needs no second call.
const JARS_KEPT: Duration = Duration::from_secs(600);
/// monobank's code of the hryvnia.
pub(crate) const HRYVNIA: u16 = 980;
/// Where monobank pushes movements; the secret follows as the last part of the address.
pub const HOOK_PATH: &str = "/api/v1/monobank/hook";
/// Reads of the statement between two reads of the jar's total: about every five minutes.
const JAR_EVERY: u32 = 5;
/// Settings key of whether viewers see the jar's progress (В-629).
const JAR_SHOWN_KEY: &str = "monobank_jar_shown";

/// Reading monobank failed.
#[derive(Debug, Error)]
pub enum MonobankError {
    /// The text cannot be a monobank token.
    #[error("Це не схоже на токен monobank. Скопіюйте його ще раз з api.monobank.ua.")]
    BadToken,
    /// monobank refused the token.
    #[error(
        "monobank не прийняв токен. Перевірте, що скопійовано весь токен, або створіть новий на api.monobank.ua."
    )]
    Refused,
    /// The same request again within a minute.
    #[error("monobank відповідає на цей запит раз на хвилину. Спробуйте ще раз за хвилину.")]
    TooSoon,
    /// The chosen jar is not among the token's jars.
    #[error("Цієї банки немає серед банок вашого акаунта monobank. Виберіть банку зі списку.")]
    NoSuchJar,
    /// The donations come from a file, so there is no place for a token.
    #[error(
        "Донати monobank читаються з файлу, вказаного в налаштуваннях сервера, тож токен тут не потрібен. Щоб перейти на токен, приберіть рядок monobank_file з файлу налаштувань і перезапустіть сервер."
    )]
    FromFile,
    /// monobank answered in an unknown way.
    #[error(
        "monobank відповів не так, як очікувалося ({0}). Можливо, вони змінили API: напишіть про це розробникам SyrnykCast."
    )]
    Unexpected(String),
    /// monobank could not be reached.
    #[error("Не вдалося зв'язатися з api.monobank.ua. Перевірте інтернет і спробуйте за хвилину.")]
    Unreachable,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// A push to the hook address was refused.
#[derive(Debug, Error)]
pub enum HookError {
    /// No jar is connected, or the secret is not this site's: the address looks unknown.
    #[error("unknown address")]
    Unknown,
    /// Not a movement monobank sends.
    #[error("not a monobank movement")]
    Malformed,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

#[derive(Serialize, Deserialize)]
struct StoredKey {
    token: String,
    jar_id: String,
    jar_title: String,
    /// The secret last part of the hook address.
    #[serde(default)]
    hook: String,
}

impl fmt::Debug for StoredKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("StoredKey(<hidden>)")
    }
}

/// What the creator's panel shows about monobank.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct MonobankStatus {
    /// A token is saved and the last read worked.
    pub connected: bool,
    /// Title of the chosen jar.
    pub jar_title: String,
    /// Last successful read, Unix milliseconds.
    pub checked_at: i64,
    /// What went wrong last time, for the owner.
    pub error: String,
    /// monobank pushes each movement the same second.
    pub instant: bool,
    /// The file the donations come from; none when they come through the token.
    pub file: Option<FileStatus>,
}

/// What the creator's panel shows about the file with donations ([`crate::monobank_file`]).
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct FileStatus {
    /// The file's name without its folders: the panel may be open on a stream.
    pub name: String,
    /// When the other program last wrote it, Unix milliseconds.
    pub written_at: i64,
    /// Rows left out because something in them was wrong.
    pub skipped: usize,
}

/// One jar the token sees.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Jar {
    /// monobank's id of the jar.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Raised so far, whole units of its currency.
    pub balance: i64,
    /// The goal, whole units; none when the jar has none.
    pub goal: Option<i64>,
    /// The jar keeps hryvnias; only such a jar tops up wallets and the goal.
    pub hryvnias: bool,
    /// Where people top it up, `https://send.monobank.ua/jar/…`; none when monobank gave none.
    pub url: Option<String>,
}

/// The connected jar's progress as viewers see it (В-629).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct JarProgress {
    /// The jar's title.
    pub title: String,
    /// Raised so far, whole units of its currency.
    pub raised: i64,
    /// The goal, whole units; none when the jar has none.
    pub goal: Option<i64>,
    /// How far along, 0–100; none without a goal.
    pub percent: Option<u8>,
    /// Where people top it up.
    pub url: Option<String>,
    /// When monobank was last asked, Unix milliseconds.
    pub updated_at: i64,
    /// The jar keeps hryvnias, so a code in a comment tops up a wallet.
    #[serde(skip)]
    hryvnias: bool,
}

impl JarProgress {
    fn of(jar: &Jar) -> Self {
        let percent = jar.goal.map(|goal| {
            u8::try_from((jar.balance.clamp(0, goal) * 100) / goal.max(1)).unwrap_or(100)
        });
        Self {
            title: jar.title.clone(),
            raised: jar.balance,
            goal: jar.goal,
            percent,
            url: jar.url.clone(),
            updated_at: now_ms(),
            hryvnias: jar.hryvnias,
        }
    }
}

/// The running reader and what it last saw.
#[derive(Default)]
pub struct MonobankState {
    status: Mutex<Option<MonobankStatus>>,
    task: Mutex<Option<JoinHandle<()>>>,
    /// The jars of the token last looked at, with when, so picking one needs no second call.
    jars: Mutex<Option<(String, Vec<Jar>, Instant)>>,
    /// Movements already counted, shared by the reader and the hook.
    seen: Mutex<VecDeque<String>>,
    /// The connected jar's last known progress.
    progress: Mutex<Option<JarProgress>>,
}

impl MonobankState {
    pub(crate) fn set_status(&self, status: Option<MonobankStatus>) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }

    pub(crate) fn update(&self, change: impl FnOnce(&mut MonobankStatus)) {
        if let Some(status) = self
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            change(status);
        }
    }

    pub(crate) fn replace_task(&self, task: Option<JoinHandle<()>>) {
        let old = std::mem::replace(
            &mut *self.task.lock().unwrap_or_else(PoisonError::into_inner),
            task,
        );
        if let Some(old) = old {
            old.abort();
        }
    }
}

/// What monobank pushes to the hook.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Push {
    #[serde(rename = "type")]
    kind: String,
    data: PushData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushData {
    account: String,
    statement_item: Movement,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientInfo {
    #[serde(default)]
    jars: Vec<RawJar>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawJar {
    id: String,
    #[serde(default)]
    send_id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    currency_code: u16,
    #[serde(default)]
    balance: i64,
    #[serde(default)]
    goal: Option<i64>,
}

/// One movement of the jar's statement.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Movement {
    id: String,
    /// Unix seconds.
    time: i64,
    /// Kopiyky; a top-up is positive.
    amount: i64,
    #[serde(default)]
    currency_code: u16,
    #[serde(default)]
    comment: String,
}

/// Where monobank stands, or `None` when no token is saved and no file is named.
#[must_use]
pub fn status(app: &App) -> Option<MonobankStatus> {
    app.monobank
        .status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// The jars `token` sees, newest answer kept for picking one.
///
/// # Errors
/// Fails when the token is malformed or refused, monobank answers in an unknown way, or the
/// donations come from a file.
pub async fn jars(app: &App, token: &str) -> Result<Vec<Jar>, MonobankError> {
    refuse_beside_file(app)?;
    let token = clean_token(token)?;
    let answer = get(app, &token, "/personal/client-info").await?;
    let info: ClientInfo = serde_json::from_value(answer)
        .map_err(|error| MonobankError::Unexpected(format!("client-info: {error}")))?;
    let jars: Vec<Jar> = info
        .jars
        .into_iter()
        .map(|jar| Jar {
            id: jar.id,
            title: shorten(&jar.title, 80),
            balance: jar.balance / 100,
            goal: jar.goal.filter(|goal| *goal > 0).map(|goal| goal / 100),
            hryvnias: jar.currency_code == HRYVNIA,
            url: send_url(&jar.send_id),
        })
        .collect();
    *app.monobank
        .jars
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some((token, jars.clone(), Instant::now()));
    Ok(jars)
}

/// Saves the token and the chosen jar and starts reading it. Top-ups made before this moment are
/// not announced.
///
/// # Errors
/// Fails when the token is refused, the jar is not the token's, or the donations come from a file.
pub async fn connect(
    app: &Arc<App>,
    token: &str,
    jar_id: &str,
    actor: &str,
) -> Result<MonobankStatus, MonobankError> {
    refuse_beside_file(app)?;
    let token = clean_token(token)?;
    let known = app
        .monobank
        .jars
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .filter(|(seen, _, at)| *seen == token && at.elapsed() < JARS_KEPT)
        .map(|(_, jars, _)| jars.clone());
    let jars = match known {
        Some(jars) => jars,
        None => jars(app, &token).await?,
    };
    let jar = jars
        .into_iter()
        .find(|jar| jar.id == jar_id)
        .ok_or(MonobankError::NoSuchJar)?;
    *app.monobank
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(JarProgress::of(&jar));
    let stored = StoredKey {
        token,
        jar_id: jar.id,
        jar_title: jar.title.clone(),
        hook: crate::crypto::random_id().map_err(AppError::from)?,
    };
    app.save_setting(READ_UP_TO_KEY, &(now_ms() / 1000)).await?;
    app.save_setting(SEEN_KEY, &Vec::<String>::new()).await?;
    app.monobank
        .seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    app.save_secret(SECRET_KEY.into(), &stored).await?;
    app.audit(actor, "monobank_connected", &jar.title, "")
        .await?;
    let status = MonobankStatus {
        connected: true,
        jar_title: jar.title,
        checked_at: now_ms(),
        error: String::new(),
        instant: false,
        file: None,
    };
    app.monobank.set_status(Some(status.clone()));
    let task = tokio::spawn(watch(Arc::clone(app), stored));
    app.monobank.replace_task(Some(task));
    Ok(status)
}

/// Only one way of reading donations works at a time, and the file in the server's settings wins.
fn refuse_beside_file(app: &App) -> Result<(), MonobankError> {
    if app.config.monobank_file.is_some() {
        return Err(MonobankError::FromFile);
    }
    Ok(())
}

/// Forgets a token saved before, when the donations come from a file; tells whether there was one.
/// monobank stops pushing to the hook address by itself after three refusals.
///
/// # Errors
/// Fails when the database fails.
pub(crate) async fn forget_token(app: &App) -> Result<bool, AppError> {
    let removed = app
        .db
        .run(|db| db.execute("DELETE FROM secrets WHERE key = ?1", [SECRET_KEY]))
        .await?
        > 0;
    if removed {
        app.audit("system", "monobank_token_removed", "", "")
            .await?;
    }
    Ok(removed)
}

/// Forgets the token and stops reading.
///
/// # Errors
/// Fails when the database cannot be written, or the donations come from a file, which only the
/// server's settings file turns off.
pub async fn disconnect(app: &App, actor: &str) -> Result<(), MonobankError> {
    refuse_beside_file(app)?;
    app.monobank.replace_task(None);
    app.monobank.set_status(None);
    *app.monobank
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    app.delete_secret(SECRET_KEY.into()).await?;
    app.audit(actor, "monobank_disconnected", "", "").await?;
    Ok(())
}

/// Starts reading at server start when a file is named or a token is saved; the reader first
/// catches up.
///
/// # Errors
/// Fails when the stored token cannot be read.
pub async fn resume(app: &Arc<App>) -> Result<(), AppError> {
    if let Some(path) = &app.config.monobank_file {
        return crate::monobank_file::resume(app, path).await;
    }
    crate::monobank_file::forget(app).await?;
    let Some(stored) = app.load_secret::<StoredKey>(SECRET_KEY.into()).await? else {
        return Ok(());
    };
    let seen: Vec<String> = app.load_setting(SEEN_KEY).await?.unwrap_or_default();
    *app.monobank
        .seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = seen.into();
    app.monobank.set_status(Some(MonobankStatus {
        jar_title: stored.jar_title.clone(),
        ..MonobankStatus::default()
    }));
    let task = tokio::spawn(watch(Arc::clone(app), stored));
    app.monobank.replace_task(Some(task));
    Ok(())
}

/// Asks monobank to push movements to the site, then reads the jar until the token is removed or
/// replaced.
async fn watch(app: Arc<App>, stored: StoredKey) {
    let instant = match set_hook(&app, &stored).await {
        Ok(set) => set,
        Err(error) => {
            tracing::warn!(%error, "monobank would not push movements; reading once a minute");
            false
        }
    };
    app.monobank.update(|status| status.instant = instant);
    let every = app.endpoints.monobank_poll;
    let mut pause = every;
    // After a start the total is unknown until read, so it is read with the first statement.
    let known = app
        .monobank
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some();
    let mut until_jar = if known { JAR_EVERY } else { 1 };
    loop {
        // monobank answers each request once a minute, and connecting has just asked for the jars.
        tokio::time::sleep(pause).await;
        until_jar = until_jar.saturating_sub(1);
        if until_jar == 0 {
            until_jar = JAR_EVERY;
            if let Err(error) = refresh_progress(&app, &stored).await {
                tracing::warn!(%error, "the monobank jar's total could not be read");
            }
        }
        match check(&app, &stored).await {
            Ok(()) => {
                pause = every;
                app.monobank.update(|status| {
                    status.connected = true;
                    status.checked_at = now_ms();
                    status.error.clear();
                });
            }
            Err(error) => {
                tracing::warn!(%error, "monobank read failed");
                pause = (pause * 2).min(LONGEST_PAUSE);
                let text = error.to_string();
                app.monobank.update(|status| {
                    status.connected = false;
                    status.error = text;
                });
            }
        }
    }
}

/// Reads the jar's total again and tells open pages when it moved.
async fn refresh_progress(app: &App, stored: &StoredKey) -> Result<(), MonobankError> {
    let jar = jars(app, &stored.token)
        .await?
        .into_iter()
        .find(|jar| jar.id == stored.jar_id)
        .ok_or(MonobankError::NoSuchJar)?;
    let fresh = JarProgress::of(&jar);
    let changed = {
        let mut progress = app
            .monobank
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let changed = progress
            .as_ref()
            .is_none_or(|old| (old.raised, old.goal) != (fresh.raised, fresh.goal));
        *progress = Some(fresh);
        changed
    };
    if changed {
        app.publish(crate::app::ServerEvent::FundGoalChanged);
    }
    Ok(())
}

/// The connected jar's progress for viewers: none without a jar, before its first read, or while
/// the streamer keeps it hidden.
///
/// # Errors
/// Fails when the setting cannot be read.
pub async fn public_progress(app: &App) -> Result<Option<JarProgress>, AppError> {
    if !jar_shown(app).await? {
        return Ok(None);
    }
    Ok(app
        .monobank
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone())
}

/// The connected jar for the window of choices (В-578).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JarPage {
    /// Its title, empty when it is not known.
    pub title: String,
    /// Where people top it up; none when only the streamer knows it.
    pub url: Option<String>,
}

/// The connected jar; none without one, and for a jar that does not keep hryvnias, since the least
/// sums are in hryvnias.
pub(crate) fn jar_page(app: &App) -> Option<JarPage> {
    let status = status(app)?;
    let progress = app
        .monobank
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    match progress.as_ref() {
        Some(jar) if !jar.hryvnias => None,
        Some(jar) => Some(JarPage {
            title: jar.title.clone(),
            url: jar.url.clone(),
        }),
        None => Some(JarPage {
            title: status.jar_title,
            url: None,
        }),
    }
}

/// Where viewers top up their wallets through the jar: a jar in hryvnias with a page of its own,
/// whether or not its progress is shown.
#[must_use]
pub fn top_up_url(app: &App) -> Option<String> {
    app.monobank
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .filter(|progress| progress.hryvnias)
        .and_then(|progress| progress.url.clone())
}

/// Whether viewers see the jar's progress; on until the streamer turns it off.
///
/// # Errors
/// Fails when the setting cannot be read.
pub async fn jar_shown(app: &App) -> Result<bool, AppError> {
    Ok(app.load_setting(JAR_SHOWN_KEY).await?.unwrap_or(true))
}

/// Shows or hides the jar's progress.
///
/// # Errors
/// Fails when the setting cannot be written.
pub async fn show_jar(app: &App, shown: bool) -> Result<(), AppError> {
    app.save_setting(JAR_SHOWN_KEY, &shown).await?;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    Ok(())
}

/// The address where people top the jar up; only monobank's own, from an id of plain letters.
fn send_url(send_id: &str) -> Option<String> {
    let id = send_id.trim();
    let plain = id
        .strip_prefix("jar/")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()));
    plain.then(|| format!("https://send.monobank.ua/{id}"))
}

/// Asks monobank to push every movement to the site's hook address. Only a site reachable over
/// HTTPS can be pushed to; otherwise the reader alone keeps up. Returns whether pushes are set.
async fn set_hook(app: &App, stored: &StoredKey) -> Result<bool, MonobankError> {
    let origin = app.config.origin();
    if stored.hook.is_empty()
        || !(origin.starts_with("https://") || app.endpoints.monobank_hook_anywhere)
    {
        return Ok(false);
    }
    let url = format!("{origin}{HOOK_PATH}/{}", stored.hook);
    let response = app
        .http
        .post(format!("{}/personal/webhook", app.endpoints.monobank_api))
        .header("X-Token", &stored.token)
        .json(&serde_json::json!({ "webHookUrl": url }))
        .send()
        .await
        .map_err(|_| MonobankError::Unreachable)?;
    match response.status().as_u16() {
        200..=299 => Ok(true),
        401 | 403 => Err(MonobankError::Refused),
        429 => Err(MonobankError::TooSoon),
        other => Err(MonobankError::Unexpected(format!("webhook: {other}"))),
    }
}

/// Whether `secret` is the hook address's secret of the connected jar. monobank checks the
/// address with a plain request before it pushes anything.
///
/// # Errors
/// Fails when the stored token cannot be read.
pub async fn hook_known(app: &App, secret: &str) -> Result<bool, AppError> {
    Ok(app
        .load_secret::<StoredKey>(SECRET_KEY.into())
        .await?
        .is_some_and(|stored| {
            !stored.hook.is_empty() && crate::crypto::secrets_equal(secret, &stored.hook)
        }))
}

/// A movement monobank pushed to the hook address: counted at once when it is a new top-up of the
/// connected jar. Movements of the owner's other accounts are dropped unread.
///
/// # Errors
/// [`HookError::Unknown`] for an address that is not the connected jar's, [`HookError::Malformed`]
/// for anything but a movement.
pub async fn receive_hook(app: &App, secret: &str, body: &[u8]) -> Result<(), HookError> {
    let Some(stored) = app.load_secret::<StoredKey>(SECRET_KEY.into()).await? else {
        return Err(HookError::Unknown);
    };
    if stored.hook.is_empty() || !crate::crypto::secrets_equal(secret, &stored.hook) {
        return Err(HookError::Unknown);
    }
    let push: Push = serde_json::from_slice(body).map_err(|_| HookError::Malformed)?;
    if push.kind != "StatementItem" || push.data.account != stored.jar_id {
        return Ok(());
    }
    take(app, &push.data.statement_item).await?;
    Ok(())
}

/// Counts a top-up once, whether the reader or the hook brought it: a fresh one with a chat line,
/// an old one only into wallets and the goal.
///
/// The money is counted first and the top-up noted as seen after that: counting twice does
/// nothing, while a top-up noted too early would be lost if the server stopped in between.
async fn take(app: &App, movement: &Movement) -> Result<(), AppError> {
    let seen = || {
        app.monobank
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    };
    if movement.amount <= 0 || seen().contains(&movement.id) {
        return Ok(());
    }
    let comment = crate::donation_codes::read(app, &movement.comment).await?;
    let hryvnias = movement.currency_code == HRYVNIA;
    // Only a top-up in hryvnias counts, since the rate is set per hryvnia.
    if hryvnias {
        credit(app, &movement.id, movement.amount, &comment.text).await?;
    }
    let remembered = {
        let mut seen = seen();
        // The hook and the reader may bring it at the same moment.
        if seen.contains(&movement.id) {
            return Ok(());
        }
        seen.push_back(movement.id.clone());
        while seen.len() > SEEN_LIMIT {
            seen.pop_front();
        }
        Vec::from(seen.clone())
    };
    app.save_setting(SEEN_KEY, &remembered).await?;
    let fresh = now_ms().saturating_sub(movement.time.saturating_mul(1000)) <= FRESH_MS;
    let choice = start_choice(
        app,
        &movement.id,
        movement.time,
        hryvnias.then_some(movement.amount),
        fresh,
        &comment,
    )
    .await;
    if fresh {
        let words = shorten(&without_code(&comment.text), MAX_MESSAGE_CHARS);
        announce(
            app,
            &movement.id,
            movement.amount,
            movement.currency_code,
            words,
            choice,
        )
        .await?;
    }
    Ok(())
}

/// Starts what the codes in the comment of a counted donation stand for (В-578); `kopiyky` is none
/// for a jar in another currency. Returns what the alert shows.
pub(crate) async fn start_choice(
    app: &App,
    id: &str,
    at_s: i64,
    kopiyky: Option<i64>,
    alerted: bool,
    comment: &syrnyk_core::donation_codes::Comment,
) -> Option<NoticeChoice> {
    let paid = crate::donation_codes::Paid {
        id: &format!("mono-{id}"),
        at: at_s.saturating_mul(1000),
        hryvnias: kopiyky.and_then(|kopiyky| u32::try_from(kopiyky / 100).ok()),
        alerted,
    };
    crate::donation_codes::start(app, paid, comment).await
}

/// Counts the top-ups not seen before, oldest first.
async fn check(app: &App, stored: &StoredKey) -> Result<(), MonobankError> {
    let now_s = now_ms() / 1000;
    let read_up_to: i64 = app.load_setting(READ_UP_TO_KEY).await?.unwrap_or(now_s);
    let from = (read_up_to - OVERLAP_S).max(now_s - LONGEST_HISTORY_S);
    let path = format!("/personal/statement/{}/{from}", stored.jar_id);
    let answer = get(app, &stored.token, &path).await?;
    let mut movements: Vec<Movement> = serde_json::from_value(answer)
        .map_err(|error| MonobankError::Unexpected(format!("statement: {error}")))?;
    movements.sort_by_key(|movement| movement.time);
    for movement in &movements {
        take(app, movement).await?;
    }
    app.save_setting(READ_UP_TO_KEY, &now_s).await?;
    Ok(())
}

/// Counts a donation of `kopiyky` towards a running goal and tops up the wallet whose code
/// `words` carry. Doing it again for the same `id` changes nothing.
///
/// # Errors
/// Fails when the database fails.
pub(crate) async fn credit(app: &App, id: &str, kopiyky: i64, words: &str) -> Result<(), AppError> {
    if app.site().free_site {
        return Ok(());
    }
    let Ok(hryvnias) = u32::try_from(kopiyky / 100) else {
        return Ok(());
    };
    let reference = format!("mono-{id}");
    crate::fund_goal::count_donation(app, reference.clone(), hryvnias, "").await?;
    crate::wallet::credit_donation(app, reference, words, hryvnias).await?;
    Ok(())
}

/// The «Підтримка» line of a donation, which the alerts in OBS show too.
///
/// # Errors
/// Fails when the message cannot be stored.
pub(crate) async fn announce(
    app: &App,
    id: &str,
    kopiyky: i64,
    currency: u16,
    message: String,
    choice: Option<NoticeChoice>,
) -> Result<(), AppError> {
    crate::chat::announce_donation(
        app,
        crate::chat::Donation {
            id: format!("mono-{id}"),
            name: ANONYMOUS.to_owned(),
            amount: amount_text(kopiyky, currency),
            message,
            source: "monobank",
            choice,
        },
    )
    .await
}

/// The amount as people read it: `150 ₴`, `150,50 ₴`.
fn amount_text(kopiyky: i64, currency: u16) -> String {
    let whole = kopiyky / 100;
    let part = kopiyky % 100;
    let sign = match currency {
        HRYVNIA => "₴",
        840 => "$",
        978 => "€",
        _ => "",
    };
    let number = if part == 0 {
        whole.to_string()
    } else {
        format!("{whole},{part:02}")
    };
    if sign.is_empty() {
        number
    } else {
        // A no-break space keeps the number and the sign on one line.
        format!("{number}\u{a0}{sign}")
    }
}

fn clean_token(token: &str) -> Result<String, MonobankError> {
    let token = token.trim();
    if token.is_empty()
        || token.chars().count() > MAX_TOKEN_CHARS
        || !token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(MonobankError::BadToken);
    }
    Ok(token.to_owned())
}

async fn get(app: &App, token: &str, path: &str) -> Result<Value, MonobankError> {
    let response = app
        .http
        .get(format!("{}{path}", app.endpoints.monobank_api))
        .header("X-Token", token)
        .send()
        .await
        .map_err(|_| MonobankError::Unreachable)?;
    let status = response.status().as_u16();
    let answer: Value = crate::netguard::read_json(response)
        .await
        .unwrap_or_default();
    match status {
        200..=299 => Ok(answer),
        401 | 403 => Err(MonobankError::Refused),
        429 => Err(MonobankError::TooSoon),
        other => Err(MonobankError::Unexpected(format!(
            "{}: {other}",
            path.split('/').nth(2).unwrap_or("?")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_like_money() {
        assert_eq!(amount_text(15_000, HRYVNIA), "150\u{a0}₴");
        assert_eq!(amount_text(15_050, HRYVNIA), "150,50\u{a0}₴");
        assert_eq!(amount_text(500, 840), "5\u{a0}$");
        assert_eq!(amount_text(705, 999), "7,05");
    }

    #[test]
    fn only_monobanks_own_jar_address_is_offered() {
        assert_eq!(
            send_url("jar/9FbQmB2xk"),
            Some("https://send.monobank.ua/jar/9FbQmB2xk".into())
        );
        assert_eq!(send_url(""), None);
        assert_eq!(send_url("jar/"), None);
        assert_eq!(send_url("jar/../evil"), None);
        assert_eq!(send_url("https://elsewhere.example/jar/x"), None);
    }

    #[test]
    fn progress_counts_towards_the_goal_and_stops_at_it() {
        let jar = |balance, goal| Jar {
            id: "j".into(),
            title: "На дрон".into(),
            balance,
            goal,
            hryvnias: true,
            url: None,
        };
        assert_eq!(JarProgress::of(&jar(1500, Some(10_000))).percent, Some(15));
        assert_eq!(
            JarProgress::of(&jar(12_000, Some(10_000))).percent,
            Some(100)
        );
        assert_eq!(JarProgress::of(&jar(1500, None)).percent, None);
    }

    #[test]
    fn only_a_token_shaped_text_is_taken() {
        assert!(clean_token("  uAbC-12_xyz  ").is_ok());
        assert!(clean_token("").is_err());
        assert!(clean_token("з пробілом токен").is_err());
        assert!(clean_token(&"a".repeat(MAX_TOKEN_CHARS + 1)).is_err());
    }
}
