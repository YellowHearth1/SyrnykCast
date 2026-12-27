//! What a Ko-fi or Buy Me a Coffee payment gives on the site (owner's decision of 25 December
//! 2026): the streamer sets both, the services only say what was paid.
//!
//! - A membership payment whose level the streamer matched to a tier of the site gives that tier
//!   for a month to the viewer whose subscription code (`SC-…`) stands in the payment's message.
//! - Any other payment tops up that viewer's wallet, at the streamer's rate of hryvnias for one
//!   dollar, euro or other currency, and counts towards a running fundraising goal, as a
//!   Donatello donation does.
//!
//! Without a code the payment is only a chat line; without a rate for its currency it tops up
//! nothing. A payment the service sends again gives nothing twice.

use crate::app::{App, AppError};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;

/// Where the streamer's choice is kept.
const KEY: &str = "foreign_support";
/// Most rates and most level matches per service.
const MAX_ENTRIES: usize = 20;
/// Longest level name the services allow is far shorter.
const MAX_NAME_CHARS: usize = 100;
/// Hryvnias for one unit: from a kopiyka to ten thousand.
const RATE_RANGE: std::ops::RangeInclusive<f64> = 0.01..=10_000.0;

/// The streamer's choice.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ForeignSupport {
    /// Hryvnias for one unit of each currency.
    pub rates: Vec<Rate>,
    /// Ko-fi membership tiers («tier_name») and the site's tiers they give.
    pub kofi_tiers: Vec<TierMatch>,
    /// Buy Me a Coffee membership levels («membership_level_name») and the site's tiers.
    pub bmc_tiers: Vec<TierMatch>,
    /// Patreon tiers (their titles) and the site's tiers; Patreon gives them to patrons who sign
    /// in to the site with Patreon, without a code (`patreon`).
    pub patreon_tiers: Vec<TierMatch>,
}

/// One currency's rate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rate {
    /// Three letters, as the services write it: `USD`, `EUR`.
    pub currency: String,
    /// Hryvnias for one unit.
    pub hryvnias: f64,
}

/// A membership level of a service and the site's tier it gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TierMatch {
    /// The level's name as the service sends it; compared without regard to case.
    pub name: String,
    /// The site's tier, from 1.
    pub tier: usize,
}

/// Why the choice was not saved; the text is for the streamer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// Not three Latin letters.
    #[error("Валюта — три латинські літери, як-от USD чи EUR.")]
    Currency,
    /// Zero, negative or absurd.
    #[error("Курс — від 0,01 до 10 000 гривень за одиницю валюти.")]
    Rate,
    /// An empty or overlong level name.
    #[error("Назва рівня — від 1 до 100 знаків, як на Ko-fi, Buy Me a Coffee чи Patreon.")]
    Name,
    /// No such tier on the site.
    #[error("На сайті немає такого рівня підписки.")]
    Tier,
    /// Too many lines.
    #[error("Щонайбільше 20 рядків у кожному списку.")]
    TooMany,
}

/// Which service a payment came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    /// Ko-fi.
    Kofi,
    /// Buy Me a Coffee.
    BuyMeACoffee,
    /// Patreon.
    Patreon,
}

impl Service {
    pub(crate) const fn actor(self) -> &'static str {
        match self {
            Self::Kofi => "Ko-fi",
            Self::BuyMeACoffee => "Buy Me a Coffee",
            Self::Patreon => "Patreon",
        }
    }
}

/// One payment as the service sent it.
#[derive(Debug, Clone, Copy)]
pub struct Paid<'a> {
    /// The service.
    pub service: Service,
    /// The payment's own id on the site, the same as its chat line's.
    pub id: &'a str,
    /// The supporter's message, where the code stands.
    pub message: &'a str,
    /// Digits with at most two decimals, as the service sent them.
    pub amount: &'a str,
    /// Three letters.
    pub currency: &'a str,
    /// The membership level of a membership payment.
    pub level: Option<&'a str>,
    /// Months a membership payment covers.
    pub months: u32,
    /// The payer's e-mail address, which the service sends with every payment. Only its keyed hash
    /// is kept, and only for memberships.
    pub payer: Option<&'a str>,
}

/// The person a membership payment belongs to: by the code in its words, or, since the code
/// stands only in the first one, by the payer known from it.
async fn person_of(app: &App, paid: &Paid<'_>) -> Result<Option<String>, AppError> {
    let code = syrnyk_core::wallet::find_code(paid.message);
    let payer = crate::ban_evasion::email_hash(app, paid.payer)
        .await?
        .map(|hash| format!("{}:{hash}", paid.service.actor()));
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            use rusqlite::OptionalExtension;
            let by_code: Option<String> = match code {
                Some(code) => db
                    .query_row(
                        "SELECT person_id FROM wallet_codes WHERE code = ?1",
                        [&code],
                        |row| row.get(0),
                    )
                    .optional()?,
                None => None,
            };
            let Some(payer) = payer else {
                return Ok(by_code);
            };
            if let Some(person) = by_code {
                db.execute(
                    "INSERT INTO foreign_payers (payer, person_id, at) VALUES (?1, ?2, ?3)
                     ON CONFLICT(payer) DO UPDATE SET person_id = ?2, at = ?3",
                    params![payer, person, now],
                )?;
                return Ok(Some(person));
            }
            db.query_row(
                "SELECT person_id FROM foreign_payers WHERE payer = ?1",
                [&payer],
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

/// The streamer's choice; nothing set until they set it.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<ForeignSupport, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Checks and saves the choice.
///
/// # Errors
/// `Ok(Err)` says what to fix; `Err` when the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    mut choice: ForeignSupport,
) -> Result<Result<ForeignSupport, SettingsError>, AppError> {
    let tiers = crate::subscriptions::stored_settings(app)
        .await?
        .tiers
        .len();
    if let Err(error) = normalize(&mut choice, tiers) {
        return Ok(Err(error));
    }
    app.save_setting(KEY, &choice).await?;
    app.audit(
        actor,
        "foreign_support_saved",
        "",
        &format!(
            "{} {} {} {}",
            choice.rates.len(),
            choice.kofi_tiers.len(),
            choice.bmc_tiers.len(),
            choice.patreon_tiers.len()
        ),
    )
    .await?;
    Ok(Ok(choice))
}

fn normalize(choice: &mut ForeignSupport, tiers: usize) -> Result<(), SettingsError> {
    if choice.rates.len() > MAX_ENTRIES
        || choice.kofi_tiers.len() > MAX_ENTRIES
        || choice.bmc_tiers.len() > MAX_ENTRIES
        || choice.patreon_tiers.len() > MAX_ENTRIES
    {
        return Err(SettingsError::TooMany);
    }
    for rate in &mut choice.rates {
        rate.currency = rate.currency.trim().to_ascii_uppercase();
        if rate.currency.len() != 3 || !rate.currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(SettingsError::Currency);
        }
        if !rate.hryvnias.is_finite() || !RATE_RANGE.contains(&rate.hryvnias) {
            return Err(SettingsError::Rate);
        }
    }
    for list in [
        &mut choice.kofi_tiers,
        &mut choice.bmc_tiers,
        &mut choice.patreon_tiers,
    ] {
        for level in list.iter_mut() {
            level.name = level.name.trim().to_owned();
            let length = level.name.chars().count();
            if length == 0 || length > MAX_NAME_CHARS {
                return Err(SettingsError::Name);
            }
            if level.tier == 0 || level.tier > tiers {
                return Err(SettingsError::Tier);
            }
        }
    }
    Ok(())
}

/// Whole hryvnias a payment is worth at the streamer's rate; `None` without a rate.
fn hryvnias(choice: &ForeignSupport, amount: &str, currency: &str) -> Option<u32> {
    let rate = choice
        .rates
        .iter()
        .find(|rate| rate.currency.eq_ignore_ascii_case(currency.trim()))?;
    let amount: f64 = amount.trim().parse().ok()?;
    let value = (amount * rate.hryvnias).floor();
    (value.is_finite() && value >= 1.0 && value <= f64::from(u32::MAX))
        // The bounds were checked just above.
        .then(|| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let whole = value as u32;
            whole
        })
}

/// The site's tier a membership level gives, if the streamer matched it.
pub(crate) fn tier_for(choice: &ForeignSupport, service: Service, level: &str) -> Option<usize> {
    let list = match service {
        Service::Kofi => &choice.kofi_tiers,
        Service::BuyMeACoffee => &choice.bmc_tiers,
        Service::Patreon => &choice.patreon_tiers,
    };
    let level = level.trim().to_lowercase();
    list.iter()
        .find(|entry| entry.name.to_lowercase() == level)
        .map(|entry| entry.tier)
}

/// Gives what the payment is worth on the site: the paid months of the matched tier, or a top-up.
///
/// # Errors
/// Fails when the database fails.
pub async fn credit(app: &App, paid: Paid<'_>) -> Result<(), AppError> {
    // A free site has no currency or subscriptions (requirement В-588).
    if app.site().free_site {
        return Ok(());
    }
    let choice = settings(app).await?;
    if let Some(tier) = paid
        .level
        .and_then(|level| tier_for(&choice, paid.service, level))
        && let Some(person) = person_of(app, &paid).await?
    {
        let granted = crate::subscriptions::grant_paid(
            app,
            paid.service.actor(),
            paid.id.to_owned(),
            person,
            tier,
            paid.months,
        );
        if let Err(error) = granted.await? {
            tracing::warn!(%error, "a membership payment could not give its tier");
        }
        return Ok(());
    }
    let Some(hryvnias) = hryvnias(&choice, paid.amount, paid.currency) else {
        return Ok(());
    };
    crate::fund_goal::count_donation(app, paid.id.to_owned(), hryvnias, "").await?;
    crate::wallet::credit_donation(app, paid.id.to_owned(), paid.message, hryvnias).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice() -> ForeignSupport {
        ForeignSupport {
            rates: vec![Rate {
                currency: " usd".into(),
                hryvnias: 41.5,
            }],
            kofi_tiers: vec![TierMatch {
                name: " Сирник ".into(),
                tier: 1,
            }],
            bmc_tiers: Vec::new(),
            patreon_tiers: Vec::new(),
        }
    }

    #[test]
    fn the_streamers_rates_and_levels_are_checked() {
        let mut ok = choice();
        assert_eq!(normalize(&mut ok, 2), Ok(()));
        assert_eq!(ok.rates[0].currency, "USD");
        assert_eq!(ok.kofi_tiers[0].name, "Сирник");
        let mut bad = choice();
        bad.rates[0].hryvnias = 0.0;
        assert_eq!(normalize(&mut bad, 2), Err(SettingsError::Rate));
        let mut bad = choice();
        bad.rates[0].currency = "грн".into();
        assert_eq!(normalize(&mut bad, 2), Err(SettingsError::Currency));
        let mut bad = choice();
        bad.kofi_tiers[0].tier = 3;
        assert_eq!(normalize(&mut bad, 2), Err(SettingsError::Tier));
    }

    #[test]
    fn a_payment_is_worth_whole_hryvnias_at_the_rate() {
        let mut set = choice();
        normalize(&mut set, 2).unwrap_or_default();
        assert_eq!(hryvnias(&set, "3.00", "USD"), Some(124));
        assert_eq!(hryvnias(&set, "3", "usd"), Some(124));
        assert_eq!(hryvnias(&set, "5", "EUR"), None, "no rate, no top-up");
        assert_eq!(hryvnias(&set, "0.01", "USD"), None, "less than a hryvnia");
        assert_eq!(tier_for(&set, Service::Kofi, "сирник"), Some(1));
        assert_eq!(tier_for(&set, Service::BuyMeACoffee, "Сирник"), None);
    }
}
