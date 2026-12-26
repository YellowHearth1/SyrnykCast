//! New patrons from Patreon (requirement В-691, owner's decision of 25 December 2026: `md-5` only
//! if it does nothing without a connected Patreon): Patreon's webhook sends each new pledge to the
//! site, and it shows in chat as a «Підтримка» line, the same way as a Ko-fi or Buy Me a Coffee
//! payment.
//!
//! Patreon signs each request: `X-Patreon-Signature` is the hex HMAC-MD5 of the raw body with the
//! webhook's secret, the only signature Patreon offers. The owner pastes that secret here, the
//! server keeps it encrypted, and a request with another signature is refused; until then the
//! address answers «not found» and nothing is computed. Updates, deletions and events of posts are
//! taken without a chat line, so the service does not retry them.
//!
//! A pledge carries no message, so a patron cannot write a subscription code the way a Ko-fi
//! donor can: the pledge tops up no wallet and gives no tier of the site. Patreon pays in the
//! currency of the creator's page, which the owner names here.

use crate::app::{App, AppError};
use crate::donatello::{ANONYMOUS, MAX_NAME_CHARS, shorten};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use std::fmt;
use syrnyk_bridge::now_ms;
use thiserror::Error;

/// Where the secret and the page's currency are kept (encrypted).
const SECRET_KEY: &str = "patreon_webhook";
/// When the last pledge arrived, Unix milliseconds.
const LAST_AT_KEY: &str = "patreon_last_at";
/// A webhook secret far longer than this is not one.
const MAX_SECRET_CHARS: usize = 200;
/// The header that carries the signature.
pub const SIGNATURE_HEADER: &str = "x-patreon-signature";
/// The header that names the event.
pub const EVENT_HEADER: &str = "x-patreon-event";
/// The webhook's path on the site.
pub const WEBHOOK_PATH: &str = "/api/v1/patreon/webhook";

/// The webhook's secret and the currency of the creator's page, kept encrypted.
#[derive(Serialize, Deserialize)]
struct Stored {
    secret: String,
    currency: String,
}

impl fmt::Debug for Stored {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Stored(<hidden>, {})", self.currency)
    }
}

/// What the panel shows: whether the secret is saved, the address, the currency, the last pledge.
#[derive(Debug, Serialize)]
pub struct Setup {
    /// The secret is saved and pledges are taken.
    pub enabled: bool,
    /// The address for Patreon's webhook field.
    pub url: String,
    /// The currency of the creator's page, three letters; empty while not connected.
    pub currency: String,
    /// The last pledge that came, Unix milliseconds; 0 when none came yet.
    pub last_at: i64,
}

/// Why a secret was not saved.
#[derive(Debug, Error)]
pub enum SecretError {
    /// The text cannot be a webhook secret.
    #[error("Це не схоже на секрет вебхука Patreon. Скопіюйте його ще раз зі сторінки вебхуків.")]
    Bad,
    /// Not three Latin letters.
    #[error("Валюта сторінки Patreon — три латинські літери, як-от USD чи EUR.")]
    Currency,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// Why a webhook request was not taken.
#[derive(Debug, Error)]
pub enum WebhookError {
    /// No secret is saved, so the service is not connected.
    #[error("Patreon is not connected")]
    Off,
    /// The signature is missing or wrong.
    #[error("wrong signature")]
    WrongSignature,
    /// The body is not the service's.
    #[error("not a Patreon request")]
    Malformed,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// What happened to a request that was taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    /// A new pledge went to chat.
    Announced,
    /// Another kind of event, which is not shown.
    Ignored,
}

/// The JSON:API document of a member event; only the fields a chat line needs.
#[derive(Deserialize)]
struct Document {
    data: Member,
}

#[derive(Deserialize)]
struct Member {
    id: String,
    #[serde(default)]
    attributes: Attributes,
}

#[derive(Default, Deserialize)]
struct Attributes {
    #[serde(default)]
    full_name: Option<String>,
    #[serde(default)]
    currently_entitled_amount_cents: Option<u64>,
    #[serde(default)]
    patron_status: Option<String>,
    #[serde(default)]
    pledge_relationship_start: Option<String>,
}

/// The panel's view; `origin` is the site's own address.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn setup(app: &App, origin: &str) -> Result<Setup, AppError> {
    let stored = app.load_secret::<Stored>(SECRET_KEY.into()).await?;
    Ok(Setup {
        enabled: stored.is_some(),
        url: format!("{origin}{WEBHOOK_PATH}"),
        currency: stored.map(|stored| stored.currency).unwrap_or_default(),
        last_at: app.load_setting(LAST_AT_KEY).await?.unwrap_or(0),
    })
}

/// Saves the webhook's secret and the page's currency; they replace any earlier ones.
///
/// # Errors
/// [`SecretError::Bad`] or [`SecretError::Currency`], or a database failure.
pub async fn connect(
    app: &App,
    actor: &str,
    secret: &str,
    currency: &str,
) -> Result<(), SecretError> {
    let secret = secret.trim();
    if secret.is_empty()
        || secret.chars().count() > MAX_SECRET_CHARS
        || !secret.chars().all(|c| c.is_ascii_graphic())
    {
        return Err(SecretError::Bad);
    }
    let currency = currency.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(SecretError::Currency);
    }
    app.save_secret(
        SECRET_KEY.into(),
        &Stored {
            secret: secret.to_owned(),
            currency,
        },
    )
    .await?;
    app.audit(actor, "patreon_connect", "", "").await?;
    Ok(())
}

/// Forgets the secret; the service's requests are refused from then on.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn disconnect(app: &App, actor: &str) -> Result<(), AppError> {
    app.delete_secret(SECRET_KEY.into()).await?;
    app.audit(actor, "patreon_disconnect", "", "").await
}

/// The hex HMAC-MD5 Patreon puts in [`SIGNATURE_HEADER`].
fn signature_of(secret: &str, body: &[u8]) -> Option<String> {
    let mut mac = <Hmac<md5::Md5> as hmac::KeyInit>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(body);
    Some(hex::encode(mac.finalize().into_bytes()))
}

/// Takes one signed event from the service's webhook.
///
/// # Errors
/// [`WebhookError::Off`], [`WebhookError::WrongSignature`], [`WebhookError::Malformed`], or a
/// database failure.
pub async fn receive(
    app: &App,
    event: Option<&str>,
    signature: Option<&str>,
    body: &[u8],
) -> Result<Taken, WebhookError> {
    let Some(stored) = app.load_secret::<Stored>(SECRET_KEY.into()).await? else {
        return Err(WebhookError::Off);
    };
    let expected = signature_of(&stored.secret, body).ok_or(WebhookError::WrongSignature)?;
    let given = signature.unwrap_or("").trim().to_ascii_lowercase();
    if !crate::crypto::secrets_equal(&given, &expected) {
        return Err(WebhookError::WrongSignature);
    }
    if event != Some("members:pledge:create") {
        return Ok(Taken::Ignored);
    }
    let document: Document = serde_json::from_slice(body).map_err(|_| WebhookError::Malformed)?;
    let member = document.data;
    let attributes = member.attributes;
    let cents = attributes.currently_entitled_amount_cents.unwrap_or(0);
    if cents == 0 || attributes.patron_status.as_deref() == Some("declined_patron") {
        return Ok(Taken::Ignored);
    }
    let amount = crate::kofi::amount_text(
        &format!("{}.{:02}", cents / 100, cents % 100),
        &stored.currency,
    )
    .ok_or(WebhookError::Malformed)?;
    let name = shorten(
        attributes.full_name.as_deref().unwrap_or(""),
        MAX_NAME_CHARS,
    );
    // The same member pledging again later is a new line; Patreon retrying the same one is not.
    let start = attributes.pledge_relationship_start.unwrap_or_default();
    let id = format!(
        "pt-{}-{}",
        shorten(&member.id, 40),
        start
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    );
    crate::chat::announce_donation(
        app,
        crate::chat::Donation {
            id,
            name: if name.is_empty() {
                ANONYMOUS.to_owned()
            } else {
                name
            },
            amount,
            message: String::new(),
            source: "Patreon",
        },
    )
    .await?;
    app.save_setting(LAST_AT_KEY, &now_ms()).await?;
    Ok(Taken::Announced)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_is_patreons_hex_hmac_md5() {
        // RFC 2202, test case 2.
        assert_eq!(
            signature_of("Jefe", b"what do ya want for nothing?").unwrap(),
            "750c783e6ab0b503eaa86e310a5db738"
        );
    }

    #[test]
    fn the_secret_never_shows_in_debug_output() {
        let shown = format!(
            "{:?}",
            Stored {
                secret: "webhook-secret".into(),
                currency: "USD".into()
            }
        );
        assert!(!shown.contains("webhook-secret"));
    }
}
