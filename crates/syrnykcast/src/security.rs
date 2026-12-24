//! Second sign-in factor for the owner and reminders about expiring keys.
//!
//! Codes follow TOTP (RFC 6238) and work with Aegis and similar apps. The flow, a QR code plus a
//! secret created by the server and stored encrypted, follows the comments page of the owner's own
//! site.

use crate::app::{App, AppError};
use crate::crypto::{hash_password, random_bytes, random_token, secrets_equal, sha256_hex};
use crate::http::local::is_local;
use crate::webhooks::{Job, enqueue};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha1::Sha1;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use syrnyk_bridge::now_ms;
use url::Url;

const SECRET_KEY: &str = "owner_totp";
const PENDING_KEY: &str = "owner_totp_pending";
const TOKEN_SETTING: &str = "github_token_reminder";
const SECRET_BYTES: usize = 20;
const STEP_SECONDS: i64 = 30;
/// Codes one step old or ahead are accepted, to allow for clock differences.
const ALLOWED_DRIFT_STEPS: i64 = 1;
const DIGITS_MODULO: u32 = 1_000_000;
const PENDING_TTL_MS: i64 = 900_000;
const RECOVERY_CODES: usize = 10;
const RECOVERY_BYTES: usize = 5;
const MAX_FAILED_CODES: u32 = 8;
const LOCK_MS: i64 = 900_000;
const DAY_MS: i64 = 86_400_000;
/// Reminders begin this many days before a key expires.
const WARN_DAYS: i64 = 30;
/// From here the reminder is shown as urgent, as on the owner's site.
const URGENT_DAYS: i64 = 7;
const REMINDER_CHECK: Duration = Duration::from_secs(6 * 3_600);
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Counts wrong codes so a stolen password cannot be followed by guessing.
#[derive(Debug, Default)]
pub struct AttemptGuard {
    failures: u32,
    locked_until_ms: i64,
}

/// Result of checking a code at sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginCheck {
    /// The code is right and has now been used.
    Accepted,
    /// The code is wrong or was already used.
    Wrong,
    /// Too many wrong codes.
    Locked,
}

#[derive(Serialize, Deserialize)]
struct TotpState {
    secret: Vec<u8>,
    last_step: i64,
    recovery: Vec<String>,
    enabled_at_ms: i64,
}

#[derive(Serialize, Deserialize)]
struct PendingSecret {
    secret: Vec<u8>,
    created_ms: i64,
}

/// Encodes bytes as Base32 without padding, as authenticator apps expect.
#[must_use]
pub fn base32(bytes: &[u8]) -> String {
    let (mut out, mut buffer, mut bits) = (String::new(), 0_u32, 0_u32);
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(BASE32[((buffer >> bits) & 31) as usize]));
        }
        buffer &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(char::from(BASE32[((buffer << (5 - bits)) & 31) as usize]));
    }
    out
}

/// One-time password for a counter (RFC 4226), before reducing it to six digits.
fn hotp_value(key: &[u8], counter: u64) -> Option<u32> {
    let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(key).ok()?;
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(*digest.last()? & 0x0F);
    let part: [u8; 4] = digest.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(part) & 0x7FFF_FFFF)
}

/// The six-digit code for a time step.
#[must_use]
pub fn code_for_step(key: &[u8], step: i64) -> Option<String> {
    let counter = u64::try_from(step).ok()?;
    Some(format!("{:06}", hotp_value(key, counter)? % DIGITS_MODULO))
}

/// Time step of a moment.
#[must_use]
pub const fn step_at(unix_ms: i64) -> i64 {
    unix_ms.div_euclid(1_000) / STEP_SECONDS
}

/// Returns the matching step when the code is valid and newer than the last one used.
#[must_use]
pub fn matching_step(key: &[u8], code: &str, unix_ms: i64, last_step: i64) -> Option<i64> {
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let current = step_at(unix_ms);
    let mut found = None;
    // Every candidate is compared, so timing does not reveal which one matched.
    for step in (current - ALLOWED_DRIFT_STEPS)..=(current + ALLOWED_DRIFT_STEPS) {
        if code_for_step(key, step).is_some_and(|expected| secrets_equal(&expected, code))
            && step > last_step
        {
            found = Some(step);
        }
    }
    found
}

/// Address an authenticator app reads from the QR code.
#[must_use]
pub fn otpauth_uri(issuer: &str, account: &str, secret: &str) -> String {
    let mut url = match Url::parse("otpauth://totp/") {
        Ok(url) => url,
        Err(_) => return String::new(),
    };
    url.set_path(&format!("/{issuer}:{account}"));
    url.query_pairs_mut()
        .append_pair("secret", secret)
        .append_pair("issuer", issuer)
        .append_pair("algorithm", "SHA1")
        .append_pair("digits", "6")
        .append_pair("period", "30");
    url.into()
}

async fn load_state(app: &App) -> Result<Option<TotpState>, AppError> {
    app.load_secret(SECRET_KEY.to_owned()).await
}

/// True when the owner has a second factor.
pub async fn is_enabled(app: &App) -> Result<bool, AppError> {
    Ok(load_state(app).await?.is_some())
}

/// A public site stays locked until the owner sets up the second factor.
pub async fn must_enroll(app: &App) -> Result<bool, AppError> {
    Ok(!is_local(app) && !is_enabled(app).await?)
}

/// True when the owner may act from where this request came.
#[must_use]
pub fn owner_allowed_here(app: &App) -> bool {
    if is_local(app) {
        return true;
    }
    let site = app.site();
    site.owner_remote_access && address_allowed(&site.owner_networks, crate::http::current_client())
}

/// Days after which the owner is reminded to change their password.
pub const PASSWORD_REVIEW_DAYS: i64 = 365;
/// Days after which the owner is reminded to change the stream key.
pub const STREAM_KEY_REVIEW_DAYS: i64 = 180;
/// Days after which the owner is reminded to renew a platform's stream key used for relaying.
pub const RESTREAM_KEY_REVIEW_DAYS: i64 = 365;

/// How one secret stands in the planned review: when it last changed (or the site was set up,
/// when it never changed since), whole days since then and whether it is time to change it.
#[must_use]
pub fn key_age(
    changed_at: Option<i64>,
    set_up_at: i64,
    now: i64,
    review_days: i64,
) -> (i64, i64, bool) {
    let since = changed_at.unwrap_or(set_up_at);
    let days = (now - since).max(0) / DAY_MS;
    (since, days, days >= review_days)
}

/// Most networks in the owner's list of allowed addresses.
pub const MAX_OWNER_NETWORKS: usize = 20;

/// An empty list allows any address; otherwise the request's address must be in one of the
/// networks, and a request whose address is unknown is refused.
#[must_use]
pub fn address_allowed(networks: &[ipnet::IpNet], client: Option<std::net::IpAddr>) -> bool {
    if networks.is_empty() {
        return true;
    }
    client.is_some_and(|client| {
        let client = client.to_canonical();
        networks.iter().any(|network| network.contains(&client))
    })
}

/// Creates a new secret to be confirmed with a first code.
pub async fn begin_enrollment(app: &App, account: &str) -> Result<Value, AppError> {
    let secret = random_bytes::<SECRET_BYTES>()?.to_vec();
    let encoded = base32(&secret);
    app.save_secret(
        PENDING_KEY.to_owned(),
        &PendingSecret {
            secret,
            created_ms: now_ms(),
        },
    )
    .await?;
    let uri = otpauth_uri(&app.site().site_name, account, &encoded);
    Ok(json!({ "secret": encoded, "uri": uri, "qr": crate::qr::code(&uri) }))
}

fn new_recovery_code() -> Result<String, AppError> {
    let text = base32(&random_bytes::<RECOVERY_BYTES>()?);
    Ok(format!("{}-{}", &text[..4], &text[4..]))
}

fn recovery_hash(code: &str) -> String {
    sha256_hex(code.trim().to_ascii_uppercase().as_bytes())
}

/// Turns the second factor on after a correct first code. Returns one-time recovery codes.
pub async fn confirm_enrollment(app: &App, code: &str) -> Result<Option<Vec<String>>, AppError> {
    let _guard = app.second_factor.lock().await;
    let pending: Option<PendingSecret> = app.load_secret(PENDING_KEY.to_owned()).await?;
    let Some(pending) = pending.filter(|pending| now_ms() - pending.created_ms < PENDING_TTL_MS)
    else {
        return Ok(None);
    };
    let Some(step) = matching_step(&pending.secret, code.trim(), now_ms(), -1) else {
        return Ok(None);
    };
    let codes = (0..RECOVERY_CODES)
        .map(|_| new_recovery_code())
        .collect::<Result<Vec<_>, _>>()?;
    let state = TotpState {
        secret: pending.secret,
        last_step: step,
        recovery: codes.iter().map(|code| recovery_hash(code)).collect(),
        enabled_at_ms: now_ms(),
    };
    app.save_secret(SECRET_KEY.to_owned(), &state).await?;
    app.delete_secret(PENDING_KEY.to_owned()).await?;
    Ok(Some(codes))
}

/// Checks a code or a recovery code, spending it when it is right.
pub async fn verify_login(app: &App, code: &str) -> Result<LoginCheck, AppError> {
    let mut guard = app.second_factor.lock().await;
    let now = now_ms();
    if guard.locked_until_ms > now {
        return Ok(LoginCheck::Locked);
    }
    let Some(mut state) = load_state(app).await? else {
        return Ok(LoginCheck::Wrong);
    };
    let code = code.trim();
    let accepted = if let Some(step) = matching_step(&state.secret, code, now, state.last_step) {
        state.last_step = step;
        true
    } else {
        let hash = recovery_hash(code);
        let position = state
            .recovery
            .iter()
            .position(|stored| secrets_equal(stored, &hash));
        position.map(|index| state.recovery.remove(index)).is_some()
    };
    if accepted {
        app.save_secret(SECRET_KEY.to_owned(), &state).await?;
        *guard = AttemptGuard::default();
        return Ok(LoginCheck::Accepted);
    }
    guard.failures += 1;
    if guard.failures >= MAX_FAILED_CODES {
        *guard = AttemptGuard {
            failures: 0,
            locked_until_ms: now + LOCK_MS,
        };
        return Ok(LoginCheck::Locked);
    }
    Ok(LoginCheck::Wrong)
}

/// Removes the second factor.
pub async fn disable(app: &App) -> Result<(), AppError> {
    app.delete_secret(SECRET_KEY.to_owned()).await?;
    app.delete_secret(PENDING_KEY.to_owned()).await
}

/// Recovery codes still unused.
pub async fn recovery_left(app: &App) -> Result<usize, AppError> {
    Ok(load_state(app)
        .await?
        .map_or(0, |state| state.recovery.len()))
}

/// Emergency reset from the machine itself, for a lost phone and lost recovery codes.
///
/// # Errors
/// Fails when the database cannot be changed.
pub fn reset_offline(data_dir: &Path) -> rusqlite::Result<()> {
    let db = Connection::open(data_dir.join("syrnykcast.db"))?;
    db.execute(
        "DELETE FROM secrets WHERE key IN (?1, ?2)",
        (SECRET_KEY, PENDING_KEY),
    )?;
    db.execute("DELETE FROM sessions WHERE person_id IN (SELECT person_id FROM person_roles WHERE role_id = 'owner')", [])?;
    Ok(())
}

/// Why the owner's password could not be replaced from this computer.
#[derive(Debug, thiserror::Error)]
pub enum PasswordResetError {
    /// The first-run setup has not happened yet.
    #[error("власника ще не створено: відкрийте /setup на цьому комп'ютері")]
    NoOwner,
    /// A new password could not be made.
    #[error(transparent)]
    Crypto(#[from] crate::crypto::CryptoError),
    /// The database failed.
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
}

/// Replaces a forgotten owner password with a random one and returns it. Run on the server itself.
///
/// The program invents the password, so nothing has to be typed where others may see it. All owner
/// sessions end, and the owner changes it after signing in.
///
/// # Errors
/// Fails when there is no owner yet or the database cannot be changed.
pub fn reset_password_offline(data_dir: &Path) -> Result<String, PasswordResetError> {
    let password = random_token()?;
    let hash = hash_password(&password)?;
    let mut db = Connection::open(data_dir.join("syrnykcast.db"))?;
    let transaction = db.transaction()?;
    let changed = transaction.execute(
        "UPDATE people SET password_hash = ?1 WHERE password_hash IS NOT NULL AND id IN
         (SELECT person_id FROM person_roles WHERE role_id = 'owner')",
        [&hash],
    )?;
    if changed == 0 {
        return Err(PasswordResetError::NoOwner);
    }
    transaction.execute(
        "DELETE FROM sessions WHERE person_id IN
         (SELECT person_id FROM person_roles WHERE role_id = 'owner')",
        [],
    )?;
    transaction.commit()?;
    Ok(password)
}

/// Session length a setup script gets when it asks for none.
pub const SCRIPT_SESSION_MINUTES: i64 = 15;
/// Longest session a setup script may ask for: enough for one service, short if it leaks.
pub const SCRIPT_SESSION_MAX_MINUTES: i64 = 60;
const MINUTE_MS: i64 = 60_000;
/// How long to wait while the running server writes to the database.
const OFFLINE_BUSY_WAIT: Duration = Duration::from_secs(5);

/// Opens a short owner session for a setup script that runs on the server itself and returns the
/// cookie value. Errors are those of a password reset.
///
/// Whoever can run this already controls the database, as with `reset-password`. The session only
/// lets the script do through the local door what the owner would click in the panel (save and
/// check sign-in keys), and the script ends it when it finishes. The life is clamped to
/// 1…[`SCRIPT_SESSION_MAX_MINUTES`] minutes.
///
/// # Errors
/// Fails when there is no owner yet, or on randomness and database errors.
pub fn owner_session_offline(data_dir: &Path, minutes: i64) -> Result<String, PasswordResetError> {
    let token = random_token()?;
    let db = Connection::open(data_dir.join("syrnykcast.db"))?;
    db.busy_timeout(OFFLINE_BUSY_WAIT)?;
    let owner: Option<String> = db
        .query_row(
            "SELECT person_id FROM person_roles WHERE role_id = 'owner' ORDER BY person_id LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let owner = owner.ok_or(PasswordResetError::NoOwner)?;
    let now = now_ms();
    let life = minutes.clamp(1, SCRIPT_SESSION_MAX_MINUTES) * MINUTE_MS;
    db.execute(
        "INSERT INTO sessions (token_hash, person_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
        (sha256_hex(token.as_bytes()), owner, now, now + life),
    )?;
    Ok(token)
}

/// What is remembered about the owner's GitHub token. The token itself is not kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenReminder {
    /// GitHub account.
    pub login: String,
    /// Expiry, when the token has one.
    pub expires_at_ms: Option<i64>,
    /// When it was checked.
    pub checked_at_ms: i64,
}

/// Parses GitHub's `2026-12-31 23:59:59 UTC` or `2026-12-31 23:59:59 +0200`.
#[must_use]
pub fn parse_github_expiry(text: &str) -> Option<i64> {
    let mut parts = text.split_whitespace();
    let (date, time, zone) = (parts.next()?, parts.next()?, parts.next()?);
    let utc = syrnyk_bridge::twitch::timestamp_ms(&format!("{date}T{time}Z"))?;
    let offset_minutes = match zone {
        "UTC" | "GMT" => 0,
        _ => {
            let sign = match zone.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let digits = zone.get(1..5)?;
            sign * (digits.get(..2)?.parse::<i64>().ok()? * 60
                + digits.get(2..)?.parse::<i64>().ok()?)
        }
    };
    Some(utc - offset_minutes * 60_000)
}

/// Urgency of a key: `none`, `ok`, `warn`, `urgent` or `expired`.
#[must_use]
pub fn reminder_level(expires_at_ms: Option<i64>, now_ms: i64) -> (&'static str, Option<i64>) {
    let Some(expires) = expires_at_ms else {
        return ("none", None);
    };
    let days = (expires - now_ms).div_euclid(DAY_MS);
    let level = if expires <= now_ms {
        "expired"
    } else if days < URGENT_DAYS {
        "urgent"
    } else if days < WARN_DAYS {
        "warn"
    } else {
        "ok"
    };
    (level, Some(days))
}

fn looks_like_github_token(token: &str) -> bool {
    let known = token.starts_with("github_pat_")
        || ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"]
            .iter()
            .any(|prefix| token.starts_with(prefix));
    known
        && (20..=255).contains(&token.len())
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Checks a token once, keeps its owner and expiry, and forgets the token.
pub async fn remember_github_token(
    app: &App,
    token: &str,
) -> Result<Result<TokenReminder, &'static str>, AppError> {
    let token = token.trim();
    if !looks_like_github_token(token) {
        return Ok(Err("Це не схоже на токен GitHub."));
    }
    let request = app
        .http
        .get(format!("{}/user", app.endpoints.github_api))
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await;
    let Ok(response) = request else {
        return Ok(Err("GitHub зараз не відповідає."));
    };
    if !response.status().is_success() {
        return Ok(Err("GitHub не прийняв цей токен."));
    }
    let expires_at_ms = response
        .headers()
        .get("github-authentication-token-expiration")
        .and_then(|value| value.to_str().ok())
        .and_then(parse_github_expiry);
    let user: Value = crate::netguard::read_json(response)
        .await
        .unwrap_or_default();
    let reminder = TokenReminder {
        login: user["login"].as_str().unwrap_or_default().to_owned(),
        expires_at_ms,
        checked_at_ms: now_ms(),
    };
    app.save_setting(TOKEN_SETTING, &reminder).await?;
    Ok(Ok(reminder))
}

/// Forgets the reminder.
pub async fn forget_github_token(app: &App) -> Result<(), AppError> {
    app.db
        .run(|db| {
            db.execute("DELETE FROM settings WHERE key = ?1", [TOKEN_SETTING])
                .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Reminder data for the settings page.
pub async fn github_reminder(app: &App) -> Result<Value, AppError> {
    let Some(reminder) = app.load_setting::<TokenReminder>(TOKEN_SETTING).await? else {
        return Ok(Value::Null);
    };
    let (level, days_left) = reminder_level(reminder.expires_at_ms, now_ms());
    Ok(
        json!({ "login": reminder.login, "expires_at_ms": reminder.expires_at_ms, "level": level, "days_left": days_left }),
    )
}

/// Sends one reminder a day through webhooks while a key is about to expire.
pub async fn run_reminders(app: Arc<App>) {
    let mut tick = tokio::time::interval(REMINDER_CHECK);
    let mut last_day = None;
    loop {
        tick.tick().await;
        let Ok(Some(reminder)) = app.load_setting::<TokenReminder>(TOKEN_SETTING).await else {
            continue;
        };
        let now = now_ms();
        let (level, days) = reminder_level(reminder.expires_at_ms, now);
        let today = now.div_euclid(DAY_MS);
        if matches!(level, "warn" | "urgent" | "expired") && last_day != Some(today) {
            last_day = Some(today);
            let text = match days {
                Some(days) if days >= 0 => format!(
                    "Токен GitHub для {} закінчиться через {days} дн. Оновіть його в налаштуваннях безпеки.",
                    reminder.login
                ),
                _ => format!(
                    "Токен GitHub для {} уже закінчився. Оновіть його в налаштуваннях безпеки.",
                    reminder.login
                ),
            };
            enqueue(
                &app,
                Job {
                    event: "security_reminder",
                    text,
                    data: json!({ "level": level, "days_left": days }),
                },
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const RFC_KEY: &[u8] = b"12345678901234567890";

    #[test]
    fn a_key_is_due_for_change_after_its_review_period() {
        let day = DAY_MS;
        let set_up = 10 * day;
        assert_eq!(
            key_age(None, set_up, set_up + 179 * day, 180),
            (set_up, 179, false)
        );
        assert_eq!(
            key_age(None, set_up, set_up + 180 * day, 180),
            (set_up, 180, true)
        );
        let changed = set_up + 100 * day;
        assert_eq!(
            key_age(Some(changed), set_up, changed + day, 180),
            (changed, 1, false)
        );
        assert_eq!(
            key_age(Some(changed), set_up, changed - day, 180).1,
            0,
            "a clock behind counts no days"
        );
    }

    #[test]
    fn the_owners_address_list_allows_only_its_networks() {
        let networks: Vec<ipnet::IpNet> = vec!["192.0.2.0/24".parse().unwrap()];
        let inside = "192.0.2.10".parse().ok();
        let mapped = "::ffff:192.0.2.10".parse().ok();
        let outside = "198.51.100.1".parse().ok();
        assert!(
            address_allowed(&[], outside),
            "an empty list allows any address"
        );
        assert!(address_allowed(&networks, inside));
        assert!(address_allowed(&networks, mapped));
        assert!(!address_allowed(&networks, outside));
        assert!(
            !address_allowed(&networks, None),
            "an unknown address is refused"
        );
    }

    #[test]
    fn hotp_matches_rfc_4226_appendix_d() {
        let expected = [
            755_224, 287_082, 359_152, 969_429, 338_314, 254_676, 287_922, 162_583, 399_871,
            520_489,
        ];
        for (counter, value) in expected.into_iter().enumerate() {
            assert_eq!(
                hotp_value(RFC_KEY, counter as u64).unwrap() % DIGITS_MODULO,
                value
            );
        }
    }

    #[test]
    fn totp_matches_rfc_6238_appendix_b() {
        // The RFC lists eight digits; the last six are what a six-digit code uses.
        for (seconds, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
        ] {
            assert_eq!(
                code_for_step(RFC_KEY, step_at(seconds * 1_000)).unwrap(),
                code
            );
        }
    }

    #[test]
    fn base32_matches_rfc_4648() {
        for (input, output) in [
            ("", ""),
            ("f", "MY"),
            ("fo", "MZXQ"),
            ("foo", "MZXW6"),
            ("foob", "MZXW6YQ"),
            ("fooba", "MZXW6YTB"),
            ("foobar", "MZXW6YTBOI"),
        ] {
            assert_eq!(base32(input.as_bytes()), output);
        }
    }

    #[test]
    fn codes_work_once_and_only_near_their_time() {
        let now = 1_794_996_433_000;
        let step = step_at(now);
        let code = code_for_step(RFC_KEY, step).unwrap();
        assert_eq!(matching_step(RFC_KEY, &code, now, step - 5), Some(step));
        assert_eq!(
            matching_step(RFC_KEY, &code, now, step),
            None,
            "a used code must not work again"
        );
        assert_eq!(
            matching_step(RFC_KEY, &code, now + 300_000, 0),
            None,
            "an old code must expire"
        );
        let previous = code_for_step(RFC_KEY, step - 1).unwrap();
        assert_eq!(matching_step(RFC_KEY, &previous, now, 0), Some(step - 1));
        for bad in ["", "12345", "1234567", "abcdef", "١٢٣٤٥٦"] {
            assert_eq!(matching_step(RFC_KEY, bad, now, 0), None, "{bad}");
        }
    }

    #[test]
    fn github_expiry_formats_are_understood() {
        // date -u -d '2026-12-31 23:59:59 UTC' +%s gives 1798761599.
        assert_eq!(
            parse_github_expiry("2026-12-31 23:59:59 UTC"),
            Some(1_798_761_599_000)
        );
        assert_eq!(
            parse_github_expiry("2027-01-01 01:59:59 +0200"),
            Some(1_798_761_599_000)
        );
        assert_eq!(parse_github_expiry("nonsense"), None);
    }

    #[test]
    fn reminders_get_more_urgent() {
        let now = 1_000 * DAY_MS;
        assert_eq!(reminder_level(None, now).0, "none");
        assert_eq!(reminder_level(Some(now + 60 * DAY_MS), now).0, "ok");
        assert_eq!(
            reminder_level(Some(now + 20 * DAY_MS), now),
            ("warn", Some(20))
        );
        assert_eq!(reminder_level(Some(now + 3 * DAY_MS), now).0, "urgent");
        assert_eq!(reminder_level(Some(now - 1), now).0, "expired");
    }

    #[test]
    fn only_real_token_shapes_are_sent_to_github() {
        assert!(looks_like_github_token("github_pat_11ABCDEFG0abcdefghijkl"));
        assert!(!looks_like_github_token("password123456789012345"));
        assert!(!looks_like_github_token("ghp_short"));
        assert!(!looks_like_github_token(
            "ghp_aaaaaaaaaaaaaaaaaaaa\nEvil: 1"
        ));
    }

    #[test]
    fn authenticator_address_and_qr_are_valid() {
        let uri = otpauth_uri("Сирник Каст", "Олена", "MZXW6YTB");
        let parsed = Url::parse(&uri).unwrap();
        assert_eq!(parsed.scheme(), "otpauth");
        assert!(
            parsed
                .query_pairs()
                .any(|(key, value)| key == "secret" && value == "MZXW6YTB")
        );
        let qr = crate::qr::code(&uri).unwrap();
        let size = qr["size"].as_u64().unwrap() as usize;
        assert_eq!(qr["bits"].as_str().unwrap().len(), size * size);
    }
}
