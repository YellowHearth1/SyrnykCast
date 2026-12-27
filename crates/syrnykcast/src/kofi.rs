//! Donations from Ko-fi (requirement В-691): Ko-fi's webhook sends each donation and each
//! membership payment to the site the moment it is made, and it shows in chat as a «Підтримка» line
//! with the same alert relay as a Donatello donation. A membership payment shows the same way.
//!
//! Ko-fi signs nothing; it puts the verification token from its «Webhooks» page into every
//! request. The owner pastes that token here, the server keeps it encrypted, and a request without
//! the same token is refused. Shop orders and commissions are not support for the stream and are
//! taken without a chat line, so Ko-fi does not retry them.
//!
//! Ko-fi pays in dollars, euros and other currencies, never in hryvnias: a payment tops up a
//! viewer's wallet or gives a tier only as the streamer set in `foreign_support`.

use crate::app::{App, AppError};
use crate::donatello::{ANONYMOUS, MAX_MESSAGE_CHARS, MAX_NAME_CHARS, shorten, without_code};
use serde::{Deserialize, Serialize};
use std::fmt;
use syrnyk_bridge::now_ms;
use thiserror::Error;

/// Where the verification token is kept (encrypted).
const TOKEN_SECRET_KEY: &str = "kofi_token";
/// When the last donation arrived, Unix milliseconds.
const LAST_AT_KEY: &str = "kofi_last_at";
/// Ko-fi's tokens are a UUID; anything far longer is not one.
const MAX_TOKEN_CHARS: usize = 100;
/// Ko-fi's message ids are a UUID too.
const MAX_MESSAGE_ID_CHARS: usize = 64;
/// The webhook's path on the site.
pub const WEBHOOK_PATH: &str = "/api/v1/kofi/webhook";

/// The verification token, kept encrypted.
#[derive(Serialize, Deserialize)]
struct StoredToken {
    token: String,
}

impl fmt::Debug for StoredToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("StoredToken(<hidden>)")
    }
}

/// What the panel shows: whether the token is saved, the address for Ko-fi, the last donation.
#[derive(Debug, Serialize)]
pub struct Setup {
    /// The token is saved and donations are taken.
    pub enabled: bool,
    /// The address for Ko-fi's «Webhook URL» field.
    pub url: String,
    /// The last donation that came, Unix milliseconds; 0 when none came yet.
    pub last_at: i64,
}

/// Why a token was not saved.
#[derive(Debug, Error)]
pub enum TokenError {
    /// The text cannot be a Ko-fi token.
    #[error(
        "Це не схоже на токен Ko-fi. Скопіюйте «Verification Token» ще раз зі сторінки Webhooks на Ko-fi."
    )]
    Bad,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// Why a webhook request was not taken.
#[derive(Debug, Error)]
pub enum WebhookError {
    /// No token is saved, so Ko-fi is not connected.
    #[error("Ko-fi is not connected")]
    Off,
    /// The request does not carry the saved token.
    #[error("wrong token")]
    WrongToken,
    /// The body is not Ko-fi's.
    #[error("not a Ko-fi request")]
    Malformed,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// What happened to a request that was taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    /// A donation or membership payment went to chat.
    Announced,
    /// A shop order or a commission, which is not shown.
    Ignored,
}

/// One payment as Ko-fi sends it, JSON in the form field `data`.
#[derive(Deserialize)]
struct Payment {
    verification_token: String,
    message_id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    is_public: bool,
    #[serde(default)]
    from_name: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    amount: String,
    #[serde(default)]
    currency: String,
    /// The membership tier of a membership payment.
    #[serde(default)]
    tier_name: Option<String>,
    /// The payer's address, to know them again next month.
    #[serde(default)]
    email: Option<String>,
}

impl fmt::Debug for Payment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Payment")
            .field("message_id", &self.message_id)
            .field("type", &self.kind)
            .finish_non_exhaustive()
    }
}

/// The panel's view; `origin` is the site's own address.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn setup(app: &App, origin: &str) -> Result<Setup, AppError> {
    Ok(Setup {
        enabled: app
            .load_secret::<StoredToken>(TOKEN_SECRET_KEY.into())
            .await?
            .is_some(),
        url: format!("{origin}{WEBHOOK_PATH}"),
        last_at: app.load_setting(LAST_AT_KEY).await?.unwrap_or(0),
    })
}

/// Saves the verification token the owner copied from Ko-fi; it replaces any earlier one.
///
/// # Errors
/// [`TokenError::Bad`] when the text cannot be a token, or a database failure.
pub async fn connect(app: &App, actor: &str, token: &str) -> Result<(), TokenError> {
    let token = token.trim();
    if token.is_empty()
        || token.chars().count() > MAX_TOKEN_CHARS
        || !token.chars().all(|c| c.is_ascii_graphic())
    {
        return Err(TokenError::Bad);
    }
    app.save_secret(
        TOKEN_SECRET_KEY.into(),
        &StoredToken {
            token: token.to_owned(),
        },
    )
    .await?;
    app.audit(actor, "kofi_connect", "", "").await?;
    Ok(())
}

/// Forgets the token; Ko-fi's requests are refused from then on.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn disconnect(app: &App, actor: &str) -> Result<(), AppError> {
    app.delete_secret(TOKEN_SECRET_KEY.into()).await?;
    app.audit(actor, "kofi_disconnect", "", "").await
}

/// Takes one request from Ko-fi's webhook: a form with one field, `data`, holding JSON.
///
/// # Errors
/// [`WebhookError::Off`], [`WebhookError::WrongToken`], [`WebhookError::Malformed`], or a
/// database failure.
pub async fn receive(app: &App, body: &[u8]) -> Result<Taken, WebhookError> {
    let Some(stored) = app
        .load_secret::<StoredToken>(TOKEN_SECRET_KEY.into())
        .await?
    else {
        return Err(WebhookError::Off);
    };
    let payment = parse(body)?;
    if !crate::crypto::secrets_equal(payment.verification_token.trim(), &stored.token) {
        return Err(WebhookError::WrongToken);
    }
    let id = payment.message_id.trim();
    if id.is_empty()
        || id.chars().count() > MAX_MESSAGE_ID_CHARS
        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(WebhookError::Malformed);
    }
    if !matches!(payment.kind.as_str(), "Donation" | "Subscription") {
        return Ok(Taken::Ignored);
    }
    let (name, words) = if payment.is_public {
        (
            shorten(payment.from_name.as_deref().unwrap_or(""), MAX_NAME_CHARS),
            shorten(
                &without_code(payment.message.as_deref().unwrap_or("")),
                MAX_MESSAGE_CHARS,
            ),
        )
    } else {
        (String::new(), String::new())
    };
    let amount = amount_text(&payment.amount, &payment.currency).ok_or(WebhookError::Malformed)?;
    let paid_id = format!("kf-{id}");
    crate::foreign_support::credit(
        app,
        crate::foreign_support::Paid {
            service: crate::foreign_support::Service::Kofi,
            id: &paid_id,
            // The code counts even in a private payment, whose words stay out of the chat.
            message: payment.message.as_deref().unwrap_or(""),
            amount: &payment.amount,
            currency: &payment.currency,
            level: (payment.kind == "Subscription")
                .then_some(payment.tier_name.as_deref())
                .flatten(),
            months: 1,
            payer: payment.email.as_deref(),
        },
    )
    .await?;
    crate::chat::announce_donation(
        app,
        crate::chat::Donation {
            id: format!("kf-{id}"),
            name: if name.is_empty() {
                ANONYMOUS.to_owned()
            } else {
                name
            },
            amount,
            message: words,
            source: "Ko-fi",
        },
    )
    .await?;
    app.save_setting(LAST_AT_KEY, &now_ms()).await?;
    Ok(Taken::Announced)
}

fn parse(body: &[u8]) -> Result<Payment, WebhookError> {
    let data = url::form_urlencoded::parse(body)
        .find(|(name, _)| name == "data")
        .map(|(_, value)| value)
        .ok_or(WebhookError::Malformed)?;
    serde_json::from_str(&data).map_err(|_| WebhookError::Malformed)
}

/// The amount as people read it, `3.00 $` or `5 €`, so programs read it back like a Donatello
/// amount. `None` when it is not a plain positive number or the currency is not a three-letter
/// code, which Ko-fi never sends.
pub(crate) fn amount_text(amount: &str, currency: &str) -> Option<String> {
    let amount = amount.trim();
    let (whole, cents) = amount.split_once('.').unwrap_or((amount, ""));
    let digits = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || whole.len() > 9 || !digits(whole) || cents.len() > 2 || !digits(cents) {
        return None;
    }
    let currency = currency.trim().to_ascii_uppercase();
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    let sign = match currency.as_str() {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "PLN" => "zł",
        other => other,
    };
    // A no-break space keeps the number and the sign on one line.
    Some(format!("{amount}\u{a0}{sign}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(json: &str) -> Vec<u8> {
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair("data", json)
            .finish()
            .into_bytes()
    }

    #[test]
    fn a_payment_is_read_from_the_data_field() {
        let payment = parse(&form(
            r#"{"verification_token":"t","message_id":"a-1","type":"Donation","is_public":true,
                "from_name":"Ann","message":"Hi","amount":"3.00","currency":"USD"}"#,
        ))
        .unwrap();
        assert_eq!(payment.kind, "Donation");
        assert_eq!(payment.from_name.as_deref(), Some("Ann"));
        assert!(matches!(
            parse(b"data=not-json"),
            Err(WebhookError::Malformed)
        ));
        assert!(matches!(parse(b"other=1"), Err(WebhookError::Malformed)));
    }

    #[test]
    fn amounts_read_as_people_write_them() {
        assert_eq!(amount_text("3.00", "usd").unwrap(), "3.00\u{a0}$");
        assert_eq!(amount_text("5", "EUR").unwrap(), "5\u{a0}€");
        assert_eq!(amount_text("10", "SEK").unwrap(), "10\u{a0}SEK");
        for (amount, read) in [("3.00", 3.0), ("5", 5.0)] {
            let shown = amount_text(amount, "GBP").unwrap();
            assert_eq!(syrnyk_core::amount::parse(&shown).unwrap().value, read);
        }
        assert!(amount_text("-1", "USD").is_none());
        assert!(amount_text("1.234", "USD").is_none());
        assert!(amount_text("", "USD").is_none());
        assert!(amount_text("1", "<b>").is_none());
    }

    #[test]
    fn the_token_never_shows_in_debug_output() {
        let shown = format!(
            "{:?}",
            StoredToken {
                token: "secret-token".into()
            }
        );
        assert!(!shown.contains("secret-token"));
        let payment = parse(&form(
            r#"{"verification_token":"secret-token","message_id":"a","type":"Donation"}"#,
        ))
        .unwrap();
        assert!(!format!("{payment:?}").contains("secret-token"));
    }
}
