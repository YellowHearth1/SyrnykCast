//! Browser notifications about the stream (owner request В-422).
//!
//! A follower presses the bell next to «Стежити»; the browser asks for permission and hands the site
//! an address at its push service with two keys. When a stream starts, the site encrypts a short
//! notice for each such browser and posts it there (`push_crypto`). Only followers get it,
//! unfollowing removes their browsers, and nothing else is ever sent this way.
//!
//! The addresses come from browsers, so the site posts only to the known push services of the
//! browser makers (list from <https://github.com/pushpad/known-push-services>) and only through the
//! guarded client. Apps get the same notices through UnifiedPush (`app`).

pub mod app;

use crate::app::{App, AppError};
use crate::crypto::{CryptoError, sha256_hex};
use crate::push_crypto::{self, AUTH_SECRET_BYTES, PUBLIC_KEY_BYTES, Vapid};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use futures_util::StreamExt;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use syrnyk_bridge::now_ms;
use thiserror::Error;
use url::Url;

/// Settings key of [`PushSettings`].
const SETTINGS_KEY: &str = "push";
/// Settings key of the last [`PushReport`].
const REPORT_KEY: &str = "push_report";
/// Settings key of the time the last stream was announced.
const LAST_LIVE_KEY: &str = "push_last_live_ms";
/// Secret key of the site's signing key.
const VAPID_KEY: &str = "push_vapid";
/// Push services of Chrome and other Chromium browsers, Firefox, Edge and Safari.
const PUSH_HOSTS: &[&str] = &[
    "fcm.googleapis.com",
    "android.googleapis.com",
    "updates.push.services.mozilla.com",
];
/// Push services that use many host names under one domain (Edge, Safari).
const PUSH_HOST_SUFFIXES: &[&str] = &[".notify.windows.com", ".push.apple.com"];
/// Browsers' push addresses are a few hundred characters long.
const MAX_ENDPOINT_CHARS: usize = 1024;
/// Browsers kept per person: a phone, a computer or two. A new one replaces the oldest.
const MAX_BROWSERS_PER_PERSON: i64 = 5;
/// Browsers kept in total, so nobody can fill the database with made-up subscriptions.
const MAX_BROWSERS: i64 = 50_000;
/// A stream that restarts within half an hour (a dropped connection) is not announced again.
const QUIET_AFTER_ANNOUNCE_MS: i64 = 30 * 60_000;
/// A notice that waited two hours at the push service is no longer worth showing.
const NOTICE_TTL_S: u32 = 2 * 3600;
/// Posts in flight at once.
const PARALLEL_POSTS: usize = 8;
/// A browser that fails this many announcements in a row is forgotten.
const FAILURES_BEFORE_REMOVAL: i64 = 10;
/// Longest title and text of a notice, in characters.
const MAX_TITLE_CHARS: usize = 80;
const MAX_TEXT_CHARS: usize = 240;

/// The streamer's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PushSettings {
    /// Followers may turn on notifications and get one when a stream starts.
    pub enabled: bool,
    /// Apps may subscribe through UnifiedPush.
    pub apps: bool,
}

impl Default for PushSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            apps: true,
        }
    }
}

/// How the last sending went, for the streamer's panel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushReport {
    /// When it was sent.
    pub at_ms: i64,
    /// Accepted by the push services.
    pub sent: usize,
    /// Browsers that no longer exist and were forgotten.
    pub removed: usize,
    /// Refused or not answered.
    pub failed: usize,
    /// The first problem, in plain words; empty when there was none.
    pub problem: String,
}

/// A browser's subscription as the Push API gives it (`PushSubscription.toJSON()`).
#[derive(Debug, Clone, Deserialize)]
pub struct NewSubscription {
    /// Address at the browser's push service.
    pub endpoint: String,
    /// The browser's keys.
    pub keys: SubscriptionKeys,
    /// Language of the notices: `uk` or `en`; empty keeps the language of `replaces`.
    #[serde(default)]
    pub lang: String,
    /// The address this one replaces, when the browser renewed its subscription by itself.
    #[serde(default)]
    pub replaces: String,
}

/// Where a subscription came from: a signed-in follower's browser or an app through UnifiedPush.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Browser,
    App,
}

impl Source {
    /// The table that holds this kind of subscription; a fixed name, never text from outside.
    const fn table(self) -> &'static str {
        match self {
            Self::Browser => "push_subscriptions",
            Self::App => "push_app_subscriptions",
        }
    }
}

/// The browser's keys, base64url.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionKeys {
    /// P-256 public key.
    pub p256dh: String,
    /// Authentication secret.
    pub auth: String,
}

/// What is stored, encrypted, for one browser.
#[derive(Serialize, Deserialize)]
struct Stored {
    endpoint: String,
    keys: SubscriptionKeys,
}

/// Why a browser could not be added.
#[derive(Debug, Error)]
pub enum PushError {
    /// Notifications are switched off on this site.
    #[error("Сповіщення про етери на цьому сайті вимкнено.")]
    Disabled,
    /// Only followers get notifications.
    #[error("Спершу натисніть «Стежити».")]
    NotFollowing,
    /// The address is not at a known push service.
    #[error("Цей браузер дав адресу невідомого сервісу сповіщень.")]
    UnknownService,
    /// The keys are broken.
    #[error("Браузер дав пошкоджені ключі сповіщень. Спробуйте ще раз.")]
    BadKeys,
    /// Too many browsers on the site.
    #[error("На сайті вже забагато браузерів зі сповіщеннями.")]
    Full,
    /// The app sent back a wrong or old confirmation code.
    #[error("Код підтвердження не підходить або застарів. Увімкніть сповіщення ще раз.")]
    WrongCode,
    /// The distributor did not take the confirmation code.
    #[error(
        "Розповсюджувач сповіщень не прийняв повідомлення. Перевірте його в застосунку UnifiedPush."
    )]
    Unreachable,
    /// Something inside the server failed.
    #[error(transparent)]
    Internal(#[from] AppError),
}

/// The streamer's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<PushSettings, AppError> {
    Ok(app.load_setting(SETTINGS_KEY).await?.unwrap_or_default())
}

/// Stores the streamer's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn save_settings(app: &App, value: PushSettings) -> Result<(), AppError> {
    app.save_setting(SETTINGS_KEY, &value).await
}

/// How the last sending went; `None` before the first one.
///
/// # Errors
/// Fails when the database fails.
pub async fn last_report(app: &App) -> Result<Option<PushReport>, AppError> {
    app.load_setting(REPORT_KEY).await
}

/// Browsers that will get the next notice.
///
/// # Errors
/// Fails when the database fails.
pub async fn browsers(app: &App) -> Result<i64, AppError> {
    Ok(app
        .db
        .run(|db| {
            db.query_row(
                "SELECT COUNT(*) FROM push_subscriptions s
                 JOIN follows f ON f.person_id = s.person_id AND f.active = 1",
                [],
                |row| row.get(0),
            )
        })
        .await?)
}

/// The site's signing key, created on first use.
async fn vapid(app: &App) -> Result<Vapid, AppError> {
    // Two first visitors at once must not create two keys: the second would replace the key the
    // first browser subscribed with.
    static CREATING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _creating = CREATING.lock().await;
    let stored: Option<String> = app.load_secret(VAPID_KEY.to_owned()).await?;
    let pkcs8 = match stored.and_then(|text| URL_SAFE_NO_PAD.decode(text).ok()) {
        Some(bytes) => bytes,
        None => {
            let bytes = Vapid::generate().map_err(|_| CryptoError::Random)?;
            app.save_secret(VAPID_KEY.to_owned(), &URL_SAFE_NO_PAD.encode(&bytes))
                .await?;
            bytes
        }
    };
    // A stored key that does not load was damaged; it is not replaced silently, because every
    // browser subscribed with it.
    Vapid::from_pkcs8(&pkcs8).map_err(|_| CryptoError::Sealed.into())
}

/// The public key browsers subscribe with.
///
/// # Errors
/// Fails when the key cannot be read or created.
pub async fn public_key(app: &App) -> Result<String, AppError> {
    Ok(vapid(app).await?.public_key())
}

/// True for the push services of the browser makers.
#[must_use]
pub fn is_push_service(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    PUSH_HOSTS.contains(&host.as_str())
        || PUSH_HOST_SUFFIXES
            .iter()
            .any(|suffix| host.ends_with(suffix) && host.len() > suffix.len())
}

/// Checks an address a browser gave.
fn check_endpoint(app: &App, text: &str) -> Result<Url, PushError> {
    if text.chars().count() > MAX_ENDPOINT_CHARS {
        return Err(PushError::UnknownService);
    }
    let url = Url::parse(text).map_err(|_| PushError::UnknownService)?;
    if app.endpoints.allow_local_instances {
        return Ok(url);
    }
    crate::netguard::check_public_url(&url).map_err(|_| PushError::UnknownService)?;
    match url.host_str() {
        Some(host) if is_push_service(host) => Ok(url),
        _ => Err(PushError::UnknownService),
    }
}

fn decode_keys(keys: &SubscriptionKeys) -> Result<(Vec<u8>, Vec<u8>), PushError> {
    let public = URL_SAFE_NO_PAD
        .decode(keys.p256dh.trim_end_matches('='))
        .map_err(|_| PushError::BadKeys)?;
    let secret = URL_SAFE_NO_PAD
        .decode(keys.auth.trim_end_matches('='))
        .map_err(|_| PushError::BadKeys)?;
    if public.len() != PUBLIC_KEY_BYTES || secret.len() != AUTH_SECRET_BYTES {
        return Err(PushError::BadKeys);
    }
    Ok((public, secret))
}

/// Only Ukrainian and English notices exist; anything else gets Ukrainian.
fn notice_language(lang: &str) -> &'static str {
    if lang == "en" { "en" } else { "uk" }
}

/// Adds a follower's browser, or moves it to them if someone else used it before.
///
/// # Errors
/// Refuses when notifications are off, the person does not follow, the address or keys are not a
/// browser's, or the site has too many browsers.
pub async fn subscribe(
    app: &App,
    person: &str,
    subscription: NewSubscription,
) -> Result<(), PushError> {
    if !settings(app).await?.enabled {
        return Err(PushError::Disabled);
    }
    check_endpoint(app, &subscription.endpoint)?;
    let (public, secret) = decode_keys(&subscription.keys)?;
    // Encrypting a test message proves the key is a point on the curve before it is stored.
    push_crypto::encrypt(b"", &public, &secret).map_err(|_| PushError::BadKeys)?;
    let id = sha256_hex(subscription.endpoint.as_bytes());
    let stored = Stored {
        endpoint: subscription.endpoint,
        keys: subscription.keys,
    };
    let sealed = app
        .secrets
        .seal(
            &format!("push:{id}"),
            &serde_json::to_vec(&stored).map_err(AppError::from)?,
        )
        .map_err(AppError::from)?;
    let person = person.to_owned();
    let lang = subscription.lang;
    let replaced = (!subscription.replaces.is_empty())
        .then(|| sha256_hex(subscription.replaces.as_bytes()))
        .filter(|old| *old != id);
    let now = now_ms();
    app.db
        .run(move |db| {
            // One transaction: the limits are checked against what is written.
            let db = db.transaction()?;
            let following = db
                .query_row(
                    "SELECT active FROM follows WHERE person_id = ?1",
                    [&person],
                    |row| row.get::<_, bool>(0),
                )
                .optional()?
                .unwrap_or(false);
            if !following {
                return Ok(Err(PushError::NotFollowing));
            }
            let total: i64 = db.query_row(
                "SELECT COUNT(*) FROM push_subscriptions WHERE id <> ?1",
                [&id],
                |row| row.get(0),
            )?;
            if total >= MAX_BROWSERS {
                return Ok(Err(PushError::Full));
            }
            let mut lang = lang;
            if let Some(old) = replaced {
                let old_lang: Option<String> = db
                    .query_row(
                        "SELECT lang FROM push_subscriptions WHERE id = ?1 AND person_id = ?2",
                        params![old, person],
                        |row| row.get(0),
                    )
                    .optional()?;
                if lang.is_empty() {
                    lang = old_lang.unwrap_or_default();
                }
                db.execute(
                    "DELETE FROM push_subscriptions WHERE id = ?1 AND person_id = ?2",
                    params![old, person],
                )?;
            }
            let lang = notice_language(&lang);
            db.execute(
                "INSERT INTO push_subscriptions (id, person_id, sealed, lang, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET person_id = excluded.person_id,
                   sealed = excluded.sealed, lang = excluded.lang, failures = 0",
                params![id, person, sealed, lang, now],
            )?;
            db.execute(
                "DELETE FROM push_subscriptions WHERE person_id = ?1 AND id NOT IN (
                   SELECT id FROM push_subscriptions WHERE person_id = ?1
                   ORDER BY created_at DESC, id LIMIT ?2)",
                params![person, MAX_BROWSERS_PER_PERSON],
            )?;
            db.commit()?;
            Ok(Ok(()))
        })
        .await
        .map_err(AppError::from)?
}

/// Removes one of a person's browsers.
///
/// # Errors
/// Fails when the database fails.
pub async fn unsubscribe(app: &App, person: &str, endpoint: &str) -> Result<(), AppError> {
    let id = sha256_hex(endpoint.as_bytes());
    let person = person.to_owned();
    app.db
        .run(move |db| {
            db.execute(
                "DELETE FROM push_subscriptions WHERE id = ?1 AND person_id = ?2",
                params![id, person],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Removes all of a person's browsers, when they stop following.
///
/// # Errors
/// Fails when the database fails.
pub async fn forget_person(app: &App, person: &str) -> Result<(), AppError> {
    let person = person.to_owned();
    app.db
        .run(move |db| {
            db.execute(
                "DELETE FROM push_subscriptions WHERE person_id = ?1",
                [person],
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Cuts text to `limit` characters, ending with an ellipsis when it was longer.
fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(limit - 1).collect();
    short.push('…');
    short
}

/// The notice about a started stream, in the browser's language.
fn live_notice(app: &App, lang: &str) -> Vec<u8> {
    let site = app.site();
    let mut text = match (lang, site.stream_title.trim()) {
        ("en", "") => "Live now".to_owned(),
        ("en", title) => format!("Live now: {title}"),
        (_, "") => "Почався етер".to_owned(),
        (_, title) => format!("Почався етер: {title}"),
    };
    if !site.game_title.trim().is_empty() {
        text.push_str(" · ");
        text.push_str(site.game_title.trim());
    }
    notice(app, &site.site_name, &text, "live")
}

/// A notice as the service worker (`web/sw.js`) reads it.
fn notice(app: &App, title: &str, text: &str, tag: &str) -> Vec<u8> {
    let icon = app
        .site()
        .channel_avatar
        .as_ref()
        .map(|hash| format!("/avatars/{hash}"));
    // `site` lets an app that follows several channels tell whose notice it is.
    json!({
        "title": shorten(title, MAX_TITLE_CHARS),
        "body": shorten(text, MAX_TEXT_CHARS),
        "tag": tag,
        "url": "/",
        "icon": icon,
        "site": app.config.origin(),
    })
    .to_string()
    .into_bytes()
}

/// One browser or app to send to.
struct Target {
    id: String,
    lang: String,
    sealed: Vec<u8>,
    source: Source,
}

/// What a push service answered.
enum Delivery {
    Sent,
    /// The browser unsubscribed or was reset; it is forgotten.
    Gone,
    Failed(String),
}

async fn targets(app: &App, person: Option<String>) -> Result<Vec<Target>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT s.id, s.lang, s.sealed FROM push_subscriptions s
                 JOIN follows f ON f.person_id = s.person_id AND f.active = 1
                 WHERE ?1 IS NULL OR s.person_id = ?1",
            )?;
            let rows = statement.query_map([person], |row| {
                Ok(Target {
                    id: row.get(0)?,
                    lang: row.get(1)?,
                    sealed: row.get(2)?,
                    source: Source::Browser,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// Requests to browsers' addresses go through the guarded client unless a test allows local hosts.
fn client(app: &App) -> &reqwest::Client {
    if app.endpoints.allow_local_instances {
        &app.http
    } else {
        app.guarded.inner()
    }
}

/// Posts one encrypted notice.
async fn deliver(
    app: &App,
    vapid: &Vapid,
    target: Target,
    message: Arc<[u8]>,
) -> (Target, Delivery) {
    let delivery = post(app, vapid, &target, &message).await;
    (target, delivery)
}

/// Encrypts, signs and posts a notice to one browser's push service or app's distributor.
async fn post(app: &App, vapid: &Vapid, target: &Target, message: &[u8]) -> Delivery {
    let Ok(plain) = app
        .secrets
        .open(&format!("push:{}", target.id), &target.sealed)
    else {
        return Delivery::Gone;
    };
    let Ok(stored) = serde_json::from_slice::<Stored>(&plain) else {
        return Delivery::Gone;
    };
    let checked = match target.source {
        Source::Browser => check_endpoint(app, &stored.endpoint),
        Source::App => app::check_endpoint(app, &stored.endpoint),
    };
    let Ok(endpoint) = checked else {
        return Delivery::Gone;
    };
    let Ok((public, secret)) = decode_keys(&stored.keys) else {
        return Delivery::Gone;
    };
    let Ok(body) = push_crypto::encrypt(message, &public, &secret) else {
        return Delivery::Gone;
    };
    let contact = app.config.origin();
    let Ok(authorization) = vapid.authorization(&endpoint, &contact, now_s()) else {
        return Delivery::Failed("не вдалося підписати сповіщення".into());
    };
    let response = client(app)
        .post(endpoint)
        .header("Authorization", authorization)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("TTL", NOTICE_TTL_S.to_string())
        // A newer notice replaces one the push service still holds for an offline browser.
        .header("Topic", "live")
        .body(body)
        .send()
        .await;
    match response {
        Ok(response) if response.status().is_success() => Delivery::Sent,
        Ok(response) if matches!(response.status().as_u16(), 404 | 410) => Delivery::Gone,
        Ok(response) => Delivery::Failed(service_problem(response.status().as_u16())),
        Err(_) => Delivery::Failed("сервіс сповіщень не відповів".into()),
    }
}

/// A push service's refusal in plain words.
fn service_problem(status: u16) -> String {
    match status {
        400 => "сервіс сповіщень не прийняв повідомлення (400)".into(),
        401 | 403 => "сервіс сповіщень не прийняв підпис сайту (ключ змінився?)".into(),
        413 => "повідомлення задовге для сервісу сповіщень".into(),
        429 => "сервіс сповіщень просить надсилати рідше (429)".into(),
        other => format!("сервіс сповіщень відповів кодом {other}"),
    }
}

fn now_s() -> u64 {
    u64::try_from(now_ms() / 1000).unwrap_or(0)
}

/// Sends `make(lang)` to the targets and records the outcome.
async fn send(
    app: &App,
    targets: Vec<Target>,
    make: impl Fn(&str) -> Vec<u8>,
) -> Result<PushReport, AppError> {
    let vapid = vapid(app).await?;
    // Owned messages: a borrowed slice here makes the spawned future fail the `Send` check.
    let ukrainian: Arc<[u8]> = make("uk").into();
    let english: Arc<[u8]> = make("en").into();
    let jobs: Vec<(Target, Arc<[u8]>)> = targets
        .into_iter()
        .map(|target| {
            let message = if notice_language(&target.lang) == "en" {
                Arc::clone(&english)
            } else {
                Arc::clone(&ukrainian)
            };
            (target, message)
        })
        .collect();
    let results: Vec<(Target, Delivery)> = futures_util::stream::iter(jobs)
        .map(|(target, message)| deliver(app, &vapid, target, message))
        .buffer_unordered(PARALLEL_POSTS)
        .collect()
        .await;
    let mut report = PushReport {
        at_ms: now_ms(),
        ..PushReport::default()
    };
    let mut sent = Vec::new();
    let mut gone = Vec::new();
    let mut failed = Vec::new();
    for (target, delivery) in results {
        let entry = (target.source, target.id);
        match delivery {
            Delivery::Sent => sent.push(entry),
            Delivery::Gone => gone.push(entry),
            Delivery::Failed(problem) => {
                if report.problem.is_empty() {
                    report.problem = problem;
                }
                failed.push(entry);
            }
        }
    }
    report.sent = sent.len();
    report.removed = gone.len();
    report.failed = failed.len();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            for (source, id) in &sent {
                let table = source.table();
                transaction.execute(
                    &format!("UPDATE {table} SET failures = 0 WHERE id = ?1"),
                    [id],
                )?;
            }
            for (source, id) in &gone {
                let table = source.table();
                transaction.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
            }
            for (source, id) in &failed {
                let table = source.table();
                transaction.execute(
                    &format!("UPDATE {table} SET failures = failures + 1 WHERE id = ?1"),
                    [id],
                )?;
            }
            for source in [Source::Browser, Source::App] {
                let table = source.table();
                transaction.execute(
                    &format!("DELETE FROM {table} WHERE failures >= ?1"),
                    [FAILURES_BEFORE_REMOVAL],
                )?;
            }
            transaction.commit()
        })
        .await?;
    app.save_setting(REPORT_KEY, &report).await?;
    Ok(report)
}

/// Tells followers' browsers that the stream started, unless it was announced within the last
/// half hour. Returns `None` when nothing was sent.
///
/// # Errors
/// Fails when the database or the signing key fails.
pub async fn announce_live(app: &App) -> Result<Option<PushReport>, AppError> {
    if !settings(app).await?.enabled {
        return Ok(None);
    }
    let now = now_ms();
    let last: Option<i64> = app.load_setting(LAST_LIVE_KEY).await?;
    if last.is_some_and(|last| now - last < QUIET_AFTER_ANNOUNCE_MS) {
        return Ok(None);
    }
    app.save_setting(LAST_LIVE_KEY, &now).await?;
    let settings = settings(app).await?;
    let mut targets = targets(app, None).await?;
    if settings.apps {
        targets.extend(app::targets(app).await?);
    }
    if targets.is_empty() {
        return Ok(None);
    }
    send(app, targets, |lang| live_notice(app, lang))
        .await
        .map(Some)
}

/// Starts [`announce_live`] in the background.
pub fn spawn_announce_live(app: &Arc<App>) {
    let app = Arc::clone(app);
    tokio::spawn(async move {
        if let Err(error) = announce_live(&app).await {
            tracing::warn!(%error, "could not send browser notifications");
        }
    });
}

/// Sends a test notice to one person's own browsers, so the streamer can see it arrive.
///
/// # Errors
/// Fails when the database or the signing key fails.
pub async fn send_test(app: &App, person: &str) -> Result<PushReport, AppError> {
    let targets = targets(app, Some(person.to_owned())).await?;
    if targets.is_empty() {
        return Ok(PushReport::default());
    }
    let site_name = app.site().site_name.clone();
    send(app, targets, |lang| {
        let text = if lang == "en" {
            "Test: this is how the stream notice will look."
        } else {
            "Перевірка: так виглядатиме сповіщення про етер."
        };
        notice(app, &site_name, text, "test")
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_browser_makers_push_services_are_reached() {
        for host in [
            "fcm.googleapis.com",
            "updates.push.services.mozilla.com",
            "wns2-par02p.notify.windows.com",
            "web.push.apple.com",
            "FCM.googleapis.com.",
        ] {
            assert!(is_push_service(host), "{host}");
        }
        for host in [
            "notify.windows.com",
            "evil-push.apple.com.example",
            "push.apple.com",
            "example.com",
            "googleapis.com",
            "fcm.googleapis.com.evil.example",
        ] {
            assert!(!is_push_service(host), "{host}");
        }
    }

    #[test]
    fn notices_are_short_and_in_two_languages_only() {
        assert_eq!(notice_language("en"), "en");
        assert_eq!(notice_language("ru"), "uk");
        assert_eq!(notice_language(""), "uk");
        assert_eq!(shorten("абв", 3), "абв");
        assert_eq!(shorten("абвг", 3), "аб…");
    }
}
