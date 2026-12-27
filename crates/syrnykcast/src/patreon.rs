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
//! donor can, and the pledge tops up no wallet. A paid charge gives a tier of the site instead, to
//! the person who signs in to the site with that Patreon account (owner's word of 27 December
//! 2026): the streamer matches Patreon's tiers to the site's in «Що дає платіж на сайті», by the
//! tier's title or, where Patreon sends no title, by its number, which the panel shows once a
//! charge came. Each charge gives a month once. A charge of a patron who has not signed in yet
//! waits for them for [`WAIT_DAYS`] days. Patreon pays in the currency of the creator's page,
//! which the owner names here.

use crate::app::{App, AppError};
use crate::donatello::{ANONYMOUS, MAX_NAME_CHARS, shorten};
use crate::foreign_support::{ForeignSupport, Service, tier_for};
use hmac::{Hmac, Mac};
use rusqlite::params;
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
/// Patreon's tiers the last charges named, for the streamer to match.
const SEEN_TIERS_KEY: &str = "patreon_seen_tiers";
/// How many of them the panel lists.
const MAX_SEEN_TIERS: usize = 20;
/// How long a charge waits for its patron to sign in with Patreon.
pub const WAIT_DAYS: i64 = 45;
const DAY_MS: i64 = 86_400_000;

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
    /// Patreon's tiers the last charges named, newest first.
    pub seen_tiers: Vec<SeenTier>,
}

/// One of Patreon's tiers as a charge named it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenTier {
    /// Patreon's number of the tier.
    pub id: String,
    /// Its title, when Patreon sent one.
    pub title: String,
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

/// The JSON:API document of a member event; only the fields a chat line and a tier need.
#[derive(Deserialize)]
struct Document {
    data: Member,
    #[serde(default)]
    included: Vec<Resource>,
}

#[derive(Deserialize)]
struct Member {
    id: String,
    #[serde(default)]
    attributes: Attributes,
    #[serde(default)]
    relationships: Relationships,
}

#[derive(Default, Deserialize)]
struct Relationships {
    #[serde(default)]
    user: Option<One>,
    #[serde(default)]
    currently_entitled_tiers: Option<Many>,
}

#[derive(Deserialize)]
struct One {
    #[serde(default)]
    data: Option<Reference>,
}

#[derive(Deserialize)]
struct Many {
    #[serde(default)]
    data: Vec<Reference>,
}

#[derive(Deserialize)]
struct Reference {
    id: String,
}

#[derive(Deserialize)]
struct Resource {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    attributes: serde_json::Value,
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
    #[serde(default)]
    last_charge_date: Option<String>,
    #[serde(default)]
    last_charge_status: Option<String>,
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
        seen_tiers: app.load_setting(SEEN_TIERS_KEY).await?.unwrap_or_default(),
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
    let announce = event == Some("members:pledge:create");
    if !announce && !matches!(event, Some("members:update" | "members:pledge:update")) {
        return Ok(Taken::Ignored);
    }
    let document: Document = serde_json::from_slice(body).map_err(|_| WebhookError::Malformed)?;
    give_tier(app, &document).await?;
    if !announce {
        return Ok(Taken::Ignored);
    }
    let member = &document.data;
    let attributes = &member.attributes;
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
    let start = attributes
        .pledge_relationship_start
        .as_deref()
        .unwrap_or("");
    let id = format!("pt-{}-{}", shorten(&member.id, 40), digits(start));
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

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// Patreon's tiers a member is entitled to: number and title, when the payload has one.
fn entitled_tiers(document: &Document) -> Vec<SeenTier> {
    let Some(tiers) = &document.data.relationships.currently_entitled_tiers else {
        return Vec::new();
    };
    tiers
        .data
        .iter()
        .take(MAX_SEEN_TIERS)
        .map(|tier| {
            let title = document
                .included
                .iter()
                .find(|resource| resource.kind == "tier" && resource.id == tier.id)
                .and_then(|resource| resource.attributes["title"].as_str())
                .unwrap_or("");
            SeenTier {
                id: shorten(&tier.id, 40),
                title: shorten(title, MAX_NAME_CHARS),
            }
        })
        .collect()
}

/// The highest tier of the site the streamer matched to any of these, by title or by number.
fn site_tier(choice: &ForeignSupport, tiers: &[SeenTier]) -> Option<usize> {
    tiers
        .iter()
        .filter_map(|tier| {
            let by_title = (!tier.title.trim().is_empty())
                .then(|| tier_for(choice, Service::Patreon, &tier.title))
                .flatten();
            by_title.or_else(|| tier_for(choice, Service::Patreon, &tier.id))
        })
        .max()
}

/// Remembers the tiers a charge named, newest first, so the streamer can match them.
async fn remember_tiers(app: &App, tiers: &[SeenTier]) -> Result<(), AppError> {
    if tiers.is_empty() {
        return Ok(());
    }
    let mut seen: Vec<SeenTier> = app.load_setting(SEEN_TIERS_KEY).await?.unwrap_or_default();
    let before = seen.clone();
    for tier in tiers.iter().rev() {
        seen.retain(|known| known.id != tier.id);
        seen.insert(0, tier.clone());
    }
    seen.truncate(MAX_SEEN_TIERS);
    if seen != before {
        app.save_setting(SEEN_TIERS_KEY, &seen).await?;
    }
    Ok(())
}

/// A paid charge gives the patron a month of the matched tier, or waits for them to sign in.
async fn give_tier(app: &App, document: &Document) -> Result<(), AppError> {
    let member = &document.data;
    let attributes = &member.attributes;
    let paid = attributes.patron_status.as_deref() == Some("active_patron")
        && attributes.last_charge_status.as_deref() == Some("Paid");
    let Some(charged) = attributes.last_charge_date.as_deref().filter(|_| paid) else {
        return Ok(());
    };
    let tiers = entitled_tiers(document);
    remember_tiers(app, &tiers).await?;
    // A free site has no subscriptions (requirement В-588).
    if app.site().free_site {
        return Ok(());
    }
    let Some(user) = member
        .relationships
        .user
        .as_ref()
        .and_then(|user| user.data.as_ref())
        .map(|user| shorten(&user.id, 40))
    else {
        return Ok(());
    };
    let choice = crate::foreign_support::settings(app).await?;
    let Some(tier) = site_tier(&choice, &tiers) else {
        return Ok(());
    };
    let charged = digits(charged);
    if charged.is_empty() {
        return Ok(());
    }
    let payment = format!("pt-tier-{}-{charged}", shorten(&member.id, 40));
    let stored_tier = i64::try_from(tier).unwrap_or(1);
    let now = now_ms();
    let person: Option<String> = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let person: Option<String> =
                rusqlite::OptionalExtension::optional(transaction.query_row(
                    "SELECT person_id FROM identities WHERE provider = 'patreon' AND subject = ?1",
                    [&user],
                    |row| row.get(0),
                ))?;
            let outcome = match person {
                Some(person) => {
                    let fresh = transaction.execute(
                        "INSERT OR IGNORE INTO foreign_payments (id, at) VALUES (?1, ?2)",
                        params![payment, now],
                    )? == 1;
                    fresh.then_some(person)
                }
                None => {
                    transaction.execute(
                        "DELETE FROM patreon_waiting WHERE at < ?1",
                        [now - WAIT_DAYS * DAY_MS],
                    )?;
                    transaction.execute(
                        "INSERT OR REPLACE INTO patreon_waiting (user_id, payment, tier, at)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![user, payment, stored_tier, now],
                    )?;
                    None
                }
            };
            transaction.commit()?;
            Ok(outcome)
        })
        .await?;
    if let Some(person) = person {
        grant_month(app, person, tier).await?;
    }
    Ok(())
}

async fn grant_month(app: &App, person: String, tier: usize) -> Result<(), AppError> {
    if let Err(error) =
        crate::subscriptions::grant(app, Service::Patreon.actor(), person, tier, 1).await?
    {
        tracing::warn!(%error, "a Patreon charge could not give its tier");
    }
    Ok(())
}

/// Gives a person who just signed in with Patreon the charge that waited for them, once.
///
/// # Errors
/// Fails when the database fails.
pub async fn claim(app: &App, user_id: String, person: String) -> Result<(), AppError> {
    if app.site().free_site {
        return Ok(());
    }
    let now = now_ms();
    let tier: Option<i64> = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let waiting: Option<(String, i64)> =
                rusqlite::OptionalExtension::optional(transaction.query_row(
                    "SELECT payment, tier FROM patreon_waiting WHERE user_id = ?1 AND at >= ?2",
                    params![user_id, now - WAIT_DAYS * DAY_MS],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                ))?;
            transaction.execute("DELETE FROM patreon_waiting WHERE user_id = ?1", [&user_id])?;
            let tier = match waiting {
                Some((payment, tier)) => (transaction.execute(
                    "INSERT OR IGNORE INTO foreign_payments (id, at) VALUES (?1, ?2)",
                    params![payment, now],
                )? == 1)
                    .then_some(tier),
                None => None,
            };
            transaction.commit()?;
            Ok(tier)
        })
        .await?;
    if let Some(tier) = tier.and_then(|tier| usize::try_from(tier).ok()) {
        grant_month(app, person, tier).await?;
    }
    Ok(())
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
    fn a_tier_is_matched_by_title_first_then_by_number_and_the_highest_wins() {
        let choice = ForeignSupport {
            patreon_tiers: vec![
                crate::foreign_support::TierMatch {
                    name: "Сирник".into(),
                    tier: 1,
                },
                crate::foreign_support::TierMatch {
                    name: "556".into(),
                    tier: 2,
                },
            ],
            ..ForeignSupport::default()
        };
        let tier = |id: &str, title: &str| SeenTier {
            id: id.into(),
            title: title.into(),
        };
        assert_eq!(site_tier(&choice, &[tier("1", "сирник")]), Some(1));
        assert_eq!(site_tier(&choice, &[tier("556", "")]), Some(2));
        assert_eq!(
            site_tier(&choice, &[tier("556", "Інший")]),
            Some(2),
            "an unmatched title falls back to the number"
        );
        assert_eq!(
            site_tier(&choice, &[tier("1", "сирник"), tier("556", "")]),
            Some(2)
        );
        assert_eq!(site_tier(&choice, &[tier("9", "Інший")]), None);
        assert_eq!(site_tier(&choice, &[]), None);
    }

    #[test]
    fn the_tiers_come_from_the_relationships_and_their_titles_from_included() {
        let document: Document = serde_json::from_value(serde_json::json!({
            "data": {"id": "m", "type": "member", "attributes": {},
                "relationships": {"currently_entitled_tiers": {"data": [{"id": "5", "type": "tier"}, {"id": "6", "type": "tier"}]}}},
            "included": [{"id": "6", "type": "tier", "attributes": {"title": "Сирник"}},
                {"id": "5", "type": "user", "attributes": {"title": "not a tier"}}]
        }))
        .unwrap();
        assert_eq!(
            entitled_tiers(&document),
            vec![
                SeenTier {
                    id: "5".into(),
                    title: String::new()
                },
                SeenTier {
                    id: "6".into(),
                    title: "Сирник".into()
                }
            ]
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
