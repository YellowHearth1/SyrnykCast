//! Stream notifications for apps through UnifiedPush (requirement В-456).
//!
//! UnifiedPush lets a phone get notifications without Google: the person picks a distributor app
//! (ntfy, NextPush and others), and our app asks it for an address. The message format is the same
//! Web Push as for browsers (RFC 8291 encryption, RFC 8292 signature), see
//! <https://unifiedpush.org/developers/spec/android/>. The app keeps its followed channels on the
//! device, without an account, so a subscription here needs no sign-in.
//!
//! Distributors run on any server, so the address may be at any public HTTPS host. To keep anyone
//! from making the site post to addresses that are not theirs, a new address first gets only a
//! code; the app sends the code back, and only then does the address get stream notices.

use super::{
    NewSubscription, PushError, Source, Stored, Target, decode_keys, notice_language, settings,
    vapid,
};
use crate::app::{App, AppError};
use crate::crypto::{random_id, sha256_hex};
use crate::push_crypto;
use rusqlite::{OptionalExtension, params};
use serde_json::json;
use subtle::ConstantTimeEq;
use syrnyk_bridge::now_ms;
use url::Url;

/// UnifiedPush endpoints are at most 1000 bytes (spec AND_3.1.0).
const MAX_ENDPOINT_BYTES: usize = 1000;
/// App subscriptions kept in total, so nobody can fill the database with made-up ones.
const MAX_APPS: i64 = 20_000;
/// A code that was not sent back within a day is forgotten with its address.
const CONFIRM_WITHIN_MS: i64 = 24 * 3600 * 1000;

/// Checks an address an app gave: any public HTTPS host, since distributors run anywhere.
pub(super) fn check_endpoint(app: &App, text: &str) -> Result<Url, PushError> {
    if text.len() > MAX_ENDPOINT_BYTES {
        return Err(PushError::UnknownService);
    }
    let url = Url::parse(text).map_err(|_| PushError::UnknownService)?;
    if !app.endpoints.allow_local_instances {
        crate::netguard::check_public_url(&url).map_err(|_| PushError::UnknownService)?;
    }
    Ok(url)
}

/// Adds an app's address and sends it a confirmation code. An address that is already confirmed
/// with the same keys stays confirmed and gets no new code.
///
/// # Errors
/// Refuses when notifications for apps are off, the address or keys are broken, or the site has
/// too many app subscriptions.
pub async fn subscribe(app: &App, subscription: NewSubscription) -> Result<(), PushError> {
    let settings = settings(app).await?;
    if !settings.enabled || !settings.apps {
        return Err(PushError::Disabled);
    }
    check_endpoint(app, &subscription.endpoint)?;
    let (public, secret) = decode_keys(&subscription.keys)?;
    push_crypto::encrypt(b"", &public, &secret).map_err(|_| PushError::BadKeys)?;
    let id = sha256_hex(subscription.endpoint.as_bytes());
    let stored = Stored {
        endpoint: subscription.endpoint,
        keys: subscription.keys,
    };
    let plain = serde_json::to_vec(&stored).map_err(AppError::from)?;
    let sealed = app
        .secrets
        .seal(&format!("push:{id}"), &plain)
        .map_err(AppError::from)?;
    // The same address with the same keys stays confirmed: nothing to send again.
    if let Some(old) = confirmed_sealed(app, id.clone()).await?
        && app
            .secrets
            .open(&format!("push:{id}"), &old)
            .ok()
            .as_deref()
            == Some(plain.as_slice())
    {
        return Ok(());
    }
    let code = random_id().map_err(AppError::from)?;
    let code_hash = sha256_hex(code.as_bytes());
    let lang = notice_language(&subscription.lang);
    let now = now_ms();
    let row_id = id.clone();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            transaction.execute(
                "DELETE FROM push_app_subscriptions WHERE confirmed = 0 AND created_at < ?1",
                [now - CONFIRM_WITHIN_MS],
            )?;
            let total: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM push_app_subscriptions WHERE id <> ?1",
                [&row_id],
                |row| row.get(0),
            )?;
            if total >= MAX_APPS {
                return Ok(Err(PushError::Full));
            }
            transaction.execute(
                "INSERT INTO push_app_subscriptions (id, sealed, lang, code_hash, confirmed, created_at)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5)
                 ON CONFLICT(id) DO UPDATE SET sealed = excluded.sealed, lang = excluded.lang,
                   code_hash = excluded.code_hash, confirmed = 0, created_at = excluded.created_at,
                   failures = 0",
                params![row_id, sealed, lang, code_hash, now],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await
        .map_err(AppError::from)??;
    send_code(app, id, lang, &code).await
}

/// The stored subscription of a confirmed address, if there is one.
async fn confirmed_sealed(app: &App, id: String) -> Result<Option<Vec<u8>>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT sealed FROM push_app_subscriptions WHERE id = ?1 AND confirmed = 1",
                [id],
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

/// Posts the confirmation code to a new address. The app answers with [`confirm`].
async fn send_code(app: &App, id: String, lang: &str, code: &str) -> Result<(), PushError> {
    let target = load_target(app, id, false).await?;
    let Some(target) = target else {
        return Ok(());
    };
    let message =
        json!({ "kind": "confirm", "code": code, "site": app.config.origin(), "lang": lang })
            .to_string()
            .into_bytes();
    let vapid = vapid(app).await?;
    match super::post(app, &vapid, &target, &message).await {
        super::Delivery::Sent => Ok(()),
        _ => Err(PushError::Unreachable),
    }
}

async fn load_target(app: &App, id: String, confirmed: bool) -> Result<Option<Target>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT id, lang, sealed FROM push_app_subscriptions WHERE id = ?1 AND confirmed = ?2",
                params![id, confirmed],
                |row| {
                    Ok(Target {
                        id: row.get(0)?,
                        lang: row.get(1)?,
                        sealed: row.get(2)?,
                        source: Source::App,
                    })
                },
            )
            .optional()
        })
        .await?)
}

/// Confirms an address with the code the site sent to it.
///
/// # Errors
/// Refuses a wrong or old code.
pub async fn confirm(app: &App, endpoint: &str, code: &str) -> Result<(), PushError> {
    let id = sha256_hex(endpoint.as_bytes());
    let given = sha256_hex(code.as_bytes());
    let now = now_ms();
    let confirmed = app
        .db
        .run(move |db| {
            let stored: Option<(String, i64)> = db
                .query_row(
                    "SELECT code_hash, created_at FROM push_app_subscriptions WHERE id = ?1 AND confirmed = 0",
                    [&id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((expected, created)) = stored else {
                return Ok(false);
            };
            if now - created > CONFIRM_WITHIN_MS
                || !bool::from(expected.as_bytes().ct_eq(given.as_bytes()))
            {
                return Ok(false);
            }
            db.execute(
                "UPDATE push_app_subscriptions SET confirmed = 1, code_hash = '' WHERE id = ?1",
                [&id],
            )?;
            Ok(true)
        })
        .await
        .map_err(AppError::from)?;
    if confirmed {
        Ok(())
    } else {
        Err(PushError::WrongCode)
    }
}

/// Removes an app's address; whoever knows the address may remove it.
///
/// # Errors
/// Fails when the database fails.
pub async fn unsubscribe(app: &App, endpoint: &str) -> Result<(), AppError> {
    let id = sha256_hex(endpoint.as_bytes());
    app.db
        .run(move |db| {
            db.execute("DELETE FROM push_app_subscriptions WHERE id = ?1", [id])
                .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Confirmed app addresses, for the streamer's panel.
///
/// # Errors
/// Fails when the database fails.
pub async fn count(app: &App) -> Result<i64, AppError> {
    Ok(app
        .db
        .run(|db| {
            db.query_row(
                "SELECT COUNT(*) FROM push_app_subscriptions WHERE confirmed = 1",
                [],
                |row| row.get(0),
            )
        })
        .await?)
}

/// Every confirmed app address, for a stream notice.
pub(super) async fn targets(app: &App) -> Result<Vec<Target>, AppError> {
    Ok(app
        .db
        .run(|db| {
            let mut statement = db.prepare(
                "SELECT id, lang, sealed FROM push_app_subscriptions WHERE confirmed = 1",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(Target {
                    id: row.get(0)?,
                    lang: row.get(1)?,
                    sealed: row.get(2)?,
                    source: Source::App,
                })
            })?;
            rows.collect()
        })
        .await?)
}
