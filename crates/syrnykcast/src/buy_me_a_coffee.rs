//! Donations from Buy Me a Coffee (requirement В-691): its webhook sends each one-time donation,
//! each new membership and each new monthly donation to the site, and it shows in chat as a
//! «Підтримка» line, the same way as a Donatello or Ko-fi donation.
//!
//! Buy Me a Coffee signs each request: `X-Signature-Sha256` is the hex HMAC-SHA256 of the raw body
//! with the webhook's signing secret. The owner pastes that secret here, the server keeps it
//! encrypted, and a request with another signature is refused. Refunds, renewals, cancellations,
//! shop purchases, commissions and wishlist payments are taken without a chat line, so the service
//! does not retry them.
//!
//! The service pays in dollars and other currencies, never in hryvnias, so a donation does not top
//! up a viewer's wallet or a fundraising goal: both count hryvnias, and a rate is the owner's
//! decision.

use crate::app::{App, AppError};
use crate::donatello::{ANONYMOUS, MAX_MESSAGE_CHARS, MAX_NAME_CHARS, shorten};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;
use syrnyk_bridge::now_ms;
use thiserror::Error;

/// Where the signing secret is kept (encrypted).
const SECRET_KEY: &str = "buy_me_a_coffee_secret";
/// When the last donation arrived, Unix milliseconds.
const LAST_AT_KEY: &str = "buy_me_a_coffee_last_at";
/// A signing secret far longer than this is not one.
const MAX_SECRET_CHARS: usize = 200;
/// The header that carries the signature.
pub const SIGNATURE_HEADER: &str = "x-signature-sha256";
/// The webhook's path on the site.
pub const WEBHOOK_PATH: &str = "/api/v1/buy-me-a-coffee/webhook";

/// The signing secret, kept encrypted.
#[derive(Serialize, Deserialize)]
struct StoredSecret {
    secret: String,
}

impl fmt::Debug for StoredSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("StoredSecret(<hidden>)")
    }
}

/// What the panel shows: whether the secret is saved, the address, the last donation.
#[derive(Debug, Serialize)]
pub struct Setup {
    /// The secret is saved and donations are taken.
    pub enabled: bool,
    /// The address for the service's «Webhook URL» field.
    pub url: String,
    /// The last donation that came, Unix milliseconds; 0 when none came yet.
    pub last_at: i64,
}

/// Why a secret was not saved.
#[derive(Debug, Error)]
pub enum SecretError {
    /// The text cannot be a signing secret.
    #[error(
        "Це не схоже на ключ підпису Buy Me a Coffee. Скопіюйте «Secret» ще раз зі сторінки вебхука."
    )]
    Bad,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// Why a webhook request was not taken.
#[derive(Debug, Error)]
pub enum WebhookError {
    /// No secret is saved, so the service is not connected.
    #[error("Buy Me a Coffee is not connected")]
    Off,
    /// The signature is missing or wrong.
    #[error("wrong signature")]
    WrongSignature,
    /// The body is not the service's.
    #[error("not a Buy Me a Coffee request")]
    Malformed,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// What happened to a request that was taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    /// A donation, membership or monthly donation went to chat.
    Announced,
    /// Another kind of event, which is not shown.
    Ignored,
}

/// The envelope of every event.
#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    data: Payment,
}

/// The fields of `data` that a chat line needs; the rest is left alone.
#[derive(Deserialize)]
struct Payment {
    id: u64,
    #[serde(default)]
    supporter_name: Option<String>,
    #[serde(default)]
    support_note: Option<String>,
    /// `true` or `"true"`: the service sends both.
    #[serde(default)]
    note_hidden: Value,
    #[serde(default)]
    amount: Value,
    #[serde(default)]
    currency: String,
    /// The membership level of a membership.
    #[serde(default)]
    membership_level_name: Option<String>,
    /// The payer's address, to know them again next month.
    #[serde(default)]
    supporter_email: Option<String>,
    /// `month` or `year`.
    #[serde(default)]
    duration_type: Option<String>,
    /// Start of the paid period, Unix seconds, as a number or in quotes.
    #[serde(default)]
    current_period_start: Option<serde_json::Value>,
    /// `active` while it is paid.
    #[serde(default)]
    status: Option<String>,
}

/// The panel's view; `origin` is the site's own address.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn setup(app: &App, origin: &str) -> Result<Setup, AppError> {
    Ok(Setup {
        enabled: app
            .load_secret::<StoredSecret>(SECRET_KEY.into())
            .await?
            .is_some(),
        url: format!("{origin}{WEBHOOK_PATH}"),
        last_at: app.load_setting(LAST_AT_KEY).await?.unwrap_or(0),
    })
}

/// Saves the signing secret the owner copied from the webhook's page; it replaces any earlier one.
///
/// # Errors
/// [`SecretError::Bad`] when the text cannot be a secret, or a database failure.
pub async fn connect(app: &App, actor: &str, secret: &str) -> Result<(), SecretError> {
    let secret = secret.trim();
    if secret.is_empty()
        || secret.chars().count() > MAX_SECRET_CHARS
        || !secret.chars().all(|c| c.is_ascii_graphic())
    {
        return Err(SecretError::Bad);
    }
    app.save_secret(
        SECRET_KEY.into(),
        &StoredSecret {
            secret: secret.to_owned(),
        },
    )
    .await?;
    app.audit(actor, "buy_me_a_coffee_connect", "", "").await?;
    Ok(())
}

/// Forgets the secret; the service's requests are refused from then on.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn disconnect(app: &App, actor: &str) -> Result<(), AppError> {
    app.delete_secret(SECRET_KEY.into()).await?;
    app.audit(actor, "buy_me_a_coffee_disconnect", "", "").await
}

/// Takes one signed event from the service's webhook.
///
/// # Errors
/// [`WebhookError::Off`], [`WebhookError::WrongSignature`], [`WebhookError::Malformed`], or a
/// database failure.
pub async fn receive(
    app: &App,
    signature: Option<&str>,
    body: &[u8],
) -> Result<Taken, WebhookError> {
    let Some(stored) = app.load_secret::<StoredSecret>(SECRET_KEY.into()).await? else {
        return Err(WebhookError::Off);
    };
    let expected = crate::crypto::hmac_sha256_hex(stored.secret.as_bytes(), body)
        .map_err(|error| WebhookError::App(error.into()))?;
    let given = signature.unwrap_or("").trim().to_ascii_lowercase();
    if !crate::crypto::secrets_equal(&given, &expected) {
        return Err(WebhookError::WrongSignature);
    }
    let event: Event = serde_json::from_slice(body).map_err(|_| WebhookError::Malformed)?;
    // One id per kind: a payment and a membership may share a number.
    let prefix = match event.kind.as_str() {
        "donation.created" => "d",
        "membership.started" | "membership.updated" => "m",
        "recurring_donation.started" => "r",
        _ => return Ok(Taken::Ignored),
    };
    let payment = event.data;
    let hidden = matches!(&payment.note_hidden, Value::Bool(true))
        || payment.note_hidden.as_str() == Some("true");
    let name = shorten(
        payment.supporter_name.as_deref().unwrap_or(""),
        MAX_NAME_CHARS,
    );
    let words = if hidden {
        String::new()
    } else {
        shorten(
            &crate::donatello::without_code(payment.support_note.as_deref().unwrap_or("")),
            MAX_MESSAGE_CHARS,
        )
    };
    let amount = amount_of(&payment.amount)
        .and_then(|amount| crate::kofi::amount_text(&amount, &payment.currency))
        .ok_or(WebhookError::Malformed)?;
    // A membership keeps its number for years, so each paid period is a payment of its own.
    let period = payment.current_period_start.as_ref().and_then(|start| {
        start
            .as_i64()
            .or_else(|| start.as_str()?.trim().parse().ok())
    });
    let paid_id = match period {
        Some(start) if prefix == "m" => format!("bm-m-{}-{start}", payment.id),
        _ => format!("bm-{prefix}-{}", payment.id),
    };
    let renewal = event.kind == "membership.updated";
    if renewal && (period.is_none() || payment.status.as_deref() != Some("active")) {
        return Ok(Taken::Ignored);
    }
    if let Some(digits) = amount_of(&payment.amount) {
        crate::foreign_support::credit(
            app,
            crate::foreign_support::Paid {
                service: crate::foreign_support::Service::BuyMeACoffee,
                id: &paid_id,
                message: payment.support_note.as_deref().unwrap_or(""),
                amount: &digits,
                currency: &payment.currency,
                level: (prefix == "m")
                    .then_some(payment.membership_level_name.as_deref())
                    .flatten(),
                months: if payment.duration_type.as_deref() == Some("year") {
                    12
                } else {
                    1
                },
                payer: payment.supporter_email.as_deref(),
            },
        )
        .await?;
    }
    if renewal {
        // The chat hears of new supporters, not of every change of a membership.
        app.save_setting(LAST_AT_KEY, &now_ms()).await?;
        return Ok(Taken::Ignored);
    }
    crate::chat::announce_donation(
        app,
        crate::chat::Donation {
            id: format!("bm-{prefix}-{}", payment.id),
            name: if name.is_empty() {
                ANONYMOUS.to_owned()
            } else {
                name
            },
            amount,
            message: words,
            source: "Buy Me a Coffee",
        },
    )
    .await?;
    app.save_setting(LAST_AT_KEY, &now_ms()).await?;
    Ok(Taken::Announced)
}

/// The amount as digits with at most two decimals: `5`, `3.50`.
fn amount_of(amount: &Value) -> Option<String> {
    match amount {
        Value::Number(number) if number.is_u64() => Some(number.to_string()),
        Value::Number(number) => {
            let value = number.as_f64()?;
            (value.is_finite() && value >= 0.0).then(|| format!("{value:.2}"))
        }
        Value::String(text) => Some(text.trim().to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn amounts_are_digits_with_two_decimals_at_most() {
        assert_eq!(amount_of(&json!(5)).unwrap(), "5");
        assert_eq!(amount_of(&json!(3.5)).unwrap(), "3.50");
        assert_eq!(amount_of(&json!("4.00")).unwrap(), "4.00");
        assert!(amount_of(&json!(-1.5)).is_none());
        assert!(amount_of(&json!(null)).is_none());
    }

    #[test]
    fn an_event_is_read_with_the_fields_it_needs() {
        let event: Event = serde_json::from_value(json!({
            "event_id": 1, "type": "donation.created", "live_mode": true, "created": 1, "attempt": 1,
            "data": {"id": 7, "supporter_name": "Alex", "support_note": "Дякую", "note_hidden": "false",
                     "amount": 5, "currency": "USD", "message": "Alex bought 1 coffee"}
        }))
        .unwrap();
        assert_eq!(event.kind, "donation.created");
        assert_eq!(event.data.id, 7);
        assert_eq!(event.data.support_note.as_deref(), Some("Дякую"));
    }

    #[test]
    fn the_secret_never_shows_in_debug_output() {
        let shown = format!(
            "{:?}",
            StoredSecret {
                secret: "signing-secret".into()
            }
        );
        assert!(!shown.contains("signing-secret"));
    }
}
