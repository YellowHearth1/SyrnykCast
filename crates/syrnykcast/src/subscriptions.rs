//! Subscriptions to the streamer, bought on the site from the viewer's
//! wallet ([`crate::wallet`]) or given by the streamer. See `syrnyk-core/src/subscriptions.rs`
//! for the rules and `docs/SUBSCRIPTIONS.md` for the whole picture.

use crate::app::{App, AppError};
use crate::wallet::{self, Change};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use syrnyk_bridge::now_ms;
use syrnyk_core::subscriptions::{
    self as rules, Active, Allowance, BuyError, PERIOD_MS, Quote, SettingsError,
    SubscriptionSettings,
};

const SETTINGS_KEY: &str = "subscriptions";

/// A person's subscription as their page shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Status {
    /// Tier number from 1.
    pub tier: usize,
    /// Tier name.
    pub tier_name: String,
    /// End of the paid time, Unix milliseconds.
    pub expires_at: i64,
    /// Months paid in all.
    pub months: u32,
    /// Badge step from 0.
    pub badge: usize,
    /// Request time left this period, seconds.
    pub request_seconds: i64,
    /// Films left this period.
    pub films: i64,
    /// A trial the streamer gave until a chosen day.
    pub trial: bool,
    /// Lower tiers already paid for, which follow when this one ends.
    pub later: Vec<Later>,
}

/// Paid time of a tier that has not begun yet.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Later {
    /// Tier number from 1.
    pub tier: usize,
    /// Tier name.
    pub tier_name: String,
    /// When it ends, Unix milliseconds.
    pub expires_at: i64,
}

/// One subscriber in the public list under the stream.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Subscriber {
    /// Name on the site.
    pub name: String,
    /// Tier number from 1.
    pub tier: usize,
    /// Tier name.
    pub tier_name: String,
    /// Months paid in all.
    pub months: u32,
    /// Badge step from 0.
    pub badge: usize,
}

/// What a donation with a code gave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Granted {
    /// Person who got the subscription.
    pub person_id: String,
    /// Their name on the site.
    pub name: String,
    /// Tier number from 1.
    pub tier: usize,
    /// Tier name.
    pub tier_name: String,
    /// Months paid in all, this one included.
    pub months: u32,
}

/// The subscription settings as the streamer saved them, for the panel that edits them.
///
/// # Errors
/// Fails when the database fails.
pub async fn stored_settings(app: &App) -> Result<SubscriptionSettings, AppError> {
    Ok(app.load_setting(SETTINGS_KEY).await?.unwrap_or_default())
}

/// The subscription settings as the site uses them: switched off on a free site (requirement
/// В-588), whatever was saved, so nothing can be bought, gifted or shown.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<SubscriptionSettings, AppError> {
    let mut settings = stored_settings(app).await?;
    if app.site().free_site {
        settings.enabled = false;
    }
    Ok(settings)
}

/// Checks and saves the settings.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    settings: SubscriptionSettings,
) -> Result<Result<SubscriptionSettings, SettingsError>, AppError> {
    let settings = match rules::normalize(settings) {
        Ok(settings) => settings,
        Err(error) => return Ok(Err(error)),
    };
    app.save_setting(SETTINGS_KEY, &settings).await?;
    app.audit(
        actor,
        "subscriptions.saved",
        "",
        &settings.enabled.to_string(),
    )
    .await?;
    Ok(Ok(settings))
}

/// What one tier gives each month; nothing for a tier that no longer exists.
fn allowance(settings: &SubscriptionSettings, tier: usize) -> Allowance {
    settings
        .tiers
        .get(tier.saturating_sub(1))
        .map(rules::Tier::allowance)
        .unwrap_or_default()
}

/// Gives the person a fresh allowance when a new paid month of their run has begun:
/// minutes and the film never pile up, however many months were paid ahead.
pub(crate) fn refresh_allowance(
    db: &rusqlite::Connection,
    settings: &SubscriptionSettings,
    person_id: &str,
    now: i64,
) -> rusqlite::Result<()> {
    begin_later(db, settings, person_id, now)?;
    let row: Option<(i64, i64, i64)> = db
        .query_row(
            "SELECT tier, run_started_at, quota_block FROM subscriptions WHERE person_id = ?1 AND expires_at > ?2",
            params![person_id, now],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((tier, started, block)) = row else {
        return Ok(());
    };
    let current = (now - started).max(0) / PERIOD_MS;
    if current > block {
        let fresh = allowance(settings, usize::try_from(tier).unwrap_or(1));
        db.execute(
            "UPDATE subscriptions SET request_seconds = ?2, films = ?3, quota_block = ?4, updated_at = ?5 WHERE person_id = ?1",
            params![person_id, fresh.seconds, fresh.films, current, now],
        )?;
    }
    Ok(())
}

/// One thing the streamer did to a person's subscription, from the site's journal.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct JournalEntry {
    /// When, Unix milliseconds.
    pub at: i64,
    /// Who did it.
    pub actor: String,
    /// `granted`, `trial`, `revoked` or `note`.
    pub action: String,
    /// `tier:months` for a grant, `tier:until` for a trial, the words for a note.
    pub detail: String,
}

/// Longest note to a grant, in characters.
pub const MAX_NOTE_CHARS: usize = 200;

/// The streamer's note to what they just gave, kept in the journal beside it.
///
/// # Errors
/// Fails when the database fails.
pub async fn note(app: &App, actor: &str, person_id: &str, note: &str) -> Result<(), AppError> {
    let note: String = note
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_NOTE_CHARS)
        .collect();
    if note.is_empty() {
        return Ok(());
    }
    app.audit(actor, "subscription.note", person_id, &note)
        .await
}

/// The last 20 things the streamer did to this person's subscription, newest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn journal(app: &App, person_id: String) -> Result<Vec<JournalEntry>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT at, actor, action, detail FROM audit
                 WHERE target = ?1 AND action IN ('subscription.granted', 'subscription.trial', 'subscription.revoked', 'subscription.note')
                 ORDER BY at DESC, rowid DESC LIMIT 20",
            )?;
            let rows = statement.query_map([&person_id], |row| {
                let action: String = row.get(2)?;
                Ok(JournalEntry {
                    at: row.get(0)?,
                    actor: row.get(1)?,
                    action: action.trim_start_matches("subscription.").to_owned(),
                    detail: row.get(3)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()
        })
        .await?)
}

/// The person's current subscription, if it has not run out.
///
/// # Errors
/// Fails when the database fails.
pub async fn status(app: &App, person_id: String) -> Result<Option<Status>, AppError> {
    // A free site has no subscriptions at all, even ones bought before it became free.
    if app.site().free_site {
        return Ok(None);
    }
    let settings = settings(app).await?;
    let now = now_ms();
    let shared = settings.clone();
    let (row, later) = app
        .db
        .run(move |db| {
            refresh_allowance(db, &shared, &person_id, now)?;
            let later: Vec<(i64, i64)> = db
                .prepare("SELECT tier, ms FROM subscription_later WHERE person_id = ?1 ORDER BY tier DESC")?
                .query_map([&person_id], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<_, _>>()?;
            let row = db.query_row(
                "SELECT tier, expires_at, months, request_seconds, films, trial FROM subscriptions WHERE person_id = ?1 AND expires_at > ?2",
                params![person_id, now],
                |row| Ok((row.get::<_, i64>(0)?, row.get(1)?, row.get::<_, i64>(2)?, row.get(3)?, row.get(4)?, row.get::<_, bool>(5)?)),
            )
            .optional()?;
            Ok((row, later))
        })
        .await?;
    Ok(row.map(
        |(tier, expires_at, months, request_seconds, films, trial)| {
            let tier = usize::try_from(tier).unwrap_or(1);
            let months = u32::try_from(months).unwrap_or(0);
            let mut end = expires_at;
            let later = later
                .iter()
                .map(|(tier, ms)| {
                    end += ms;
                    let tier = usize::try_from(*tier).unwrap_or(1);
                    Later {
                        tier,
                        tier_name: tier_name(&settings, tier),
                        expires_at: end,
                    }
                })
                .collect();
            Status {
                later,
                tier,
                tier_name: tier_name(&settings, tier),
                expires_at,
                months,
                badge: rules::badge_step(months),
                request_seconds,
                films,
                trial,
            }
        },
    ))
}

fn tier_name(settings: &SubscriptionSettings, tier: usize) -> String {
    settings
        .tiers
        .get(tier.saturating_sub(1))
        .map_or_else(|| format!("Рівень {tier}"), |found| found.name.clone())
}

/// The running subscription with what is left of this month.
struct Running {
    tier: usize,
    expires_at: i64,
    left: Allowance,
}

fn running(db: &Connection, person_id: &str, now: i64) -> rusqlite::Result<Option<Running>> {
    db.query_row(
        "SELECT tier, expires_at, request_seconds, films FROM subscriptions WHERE person_id = ?1 AND expires_at > ?2",
        params![person_id, now],
        |row| {
            Ok(Running {
                tier: usize::try_from(row.get::<_, i64>(0)?).unwrap_or(1),
                expires_at: row.get(1)?,
                left: Allowance {
                    seconds: row.get(2)?,
                    films: row.get(3)?,
                },
            })
        },
    )
    .optional()
}

/// Adds `months` of `tier` to the person's subscription inside the caller's transaction. A new run
/// starts with a full month's allowance; a change of tier keeps what was used this month.
/// Returns the months paid in all.
fn extend(
    db: &Connection,
    settings: &SubscriptionSettings,
    person_id: &str,
    tier: usize,
    months: u32,
    now: i64,
) -> rusqlite::Result<i64> {
    let added = i64::from(months);
    let stored_tier = i64::try_from(tier).unwrap_or(1);
    match running(db, person_id, now)? {
        Some(current) => {
            let left = if current.tier == tier {
                current.left
            } else {
                rules::allowance_after_change(
                    allowance(settings, current.tier),
                    current.left,
                    allowance(settings, tier),
                )
            };
            db.execute(
                "UPDATE subscriptions SET tier = ?2, expires_at = ?3, months = months + ?4, request_seconds = ?5,
                   films = ?6, updated_at = ?7, trial = trial AND ?4 = 0 WHERE person_id = ?1",
                params![person_id, stored_tier, current.expires_at + added * PERIOD_MS, added, left.seconds, left.films, now],
            )?;
        }
        None => {
            let fresh = allowance(settings, tier);
            db.execute(
                "INSERT INTO subscriptions (person_id, tier, expires_at, months, request_seconds, films, run_started_at, quota_block, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?7)
                 ON CONFLICT(person_id) DO UPDATE SET tier = ?2, expires_at = ?3, months = months + ?4,
                   request_seconds = ?5, films = ?6, run_started_at = ?7, quota_block = 0, updated_at = ?7, trial = 0",
                params![person_id, stored_tier, now + added * PERIOD_MS, added, fresh.seconds, fresh.films, now],
            )?;
        }
    }
    db.query_row(
        "SELECT months FROM subscriptions WHERE person_id = ?1",
        [person_id],
        |row| row.get(0),
    )
}

/// Paid time of the next tier begins this long before the running one ends, so that nobody is
/// without a subscription for a minute between the two.
const LATER_EARLY_MS: i64 = 90_000;
/// How often subscriptions that are about to end are looked at.
const LATER_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// Lets paid time that waited begin once the tier before it has run out.
fn begin_later(
    db: &Connection,
    settings: &SubscriptionSettings,
    person_id: &str,
    now: i64,
) -> rusqlite::Result<()> {
    loop {
        let next: Option<(i64, i64, i64)> = db
            .query_row(
                "SELECT l.tier, l.ms, s.expires_at FROM subscription_later l
                 JOIN subscriptions s ON s.person_id = l.person_id
                 WHERE l.person_id = ?1 AND s.expires_at <= ?2 ORDER BY l.tier DESC LIMIT 1",
                params![person_id, now + LATER_EARLY_MS],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((tier, ms, began)) = next else {
            return Ok(());
        };
        let fresh = allowance(settings, usize::try_from(tier).unwrap_or(1));
        db.execute(
            "UPDATE subscriptions SET tier = ?2, expires_at = ?3, request_seconds = ?4, films = ?5,
               run_started_at = ?6, quota_block = 0, updated_at = ?7, trial = 0 WHERE person_id = ?1",
            params![person_id, tier, began + ms, fresh.seconds, fresh.films, began, now],
        )?;
        db.execute(
            "DELETE FROM subscription_later WHERE person_id = ?1 AND tier = ?2",
            params![person_id, tier],
        )?;
    }
}

/// Begins the paid time that waits, for people nobody asks about at that moment.
///
/// # Errors
/// Fails when the database fails.
pub async fn begin_all_later(app: &App, now: i64) -> Result<(), AppError> {
    let settings = settings(app).await?;
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            let people: Vec<String> = transaction
                .prepare(
                    "SELECT DISTINCT l.person_id FROM subscription_later l
                     JOIN subscriptions s ON s.person_id = l.person_id WHERE s.expires_at <= ?1",
                )?
                .query_map([now + LATER_EARLY_MS], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            for person in people {
                begin_later(&transaction, &settings, &person, now)?;
            }
            transaction.commit()
        })
        .await?;
    Ok(())
}

/// Looks every minute whether paid time that waits should begin.
pub fn spawn_later(app: std::sync::Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(LATER_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if let Err(error) = begin_all_later(&app, now_ms()).await {
                tracing::warn!(%error, "subscriptions paid ahead could not begin");
            }
        }
    })
}

/// Adds `months` that came from outside the site's own prices (a membership, a gift of the
/// streamer) inside the caller's transaction. Time paid before keeps its tier: the higher tier runs
/// first and the rest of the lower one follows it. Returns the months paid in all.
fn give(
    db: &Connection,
    settings: &SubscriptionSettings,
    person_id: &str,
    tier: usize,
    months: u32,
    now: i64,
) -> rusqlite::Result<i64> {
    let Some(current) = running(db, person_id, now)? else {
        return extend(db, settings, person_id, tier, months, now);
    };
    if months == 0 || current.tier == tier {
        return extend(db, settings, person_id, tier, months, now);
    }
    let trial: bool = db.query_row(
        "SELECT trial FROM subscriptions WHERE person_id = ?1",
        [person_id],
        |row| row.get(0),
    )?;
    let added = i64::from(months) * PERIOD_MS;
    let (waits, ms) = if tier > current.tier {
        (current.tier, current.expires_at - now)
    } else {
        (tier, added)
    };
    // What is left of a free trial does not wait: it was a look at the site, not paid time.
    if tier < current.tier || !trial {
        db.execute(
            "INSERT INTO subscription_later (person_id, tier, ms) VALUES (?1, ?2, ?3)
             ON CONFLICT(person_id, tier) DO UPDATE SET ms = ms + excluded.ms",
            params![person_id, i64::try_from(waits).unwrap_or(1), ms],
        )?;
    }
    if tier > current.tier {
        let fresh = allowance(settings, tier);
        db.execute(
            "UPDATE subscriptions SET tier = ?2, expires_at = ?3, request_seconds = ?4, films = ?5,
               run_started_at = ?6, quota_block = 0, updated_at = ?6, trial = 0 WHERE person_id = ?1",
            params![
                person_id,
                i64::try_from(tier).unwrap_or(1),
                now + added,
                fresh.seconds,
                fresh.films,
                now
            ],
        )?;
    }
    db.query_row(
        "UPDATE subscriptions SET months = months + ?2 WHERE person_id = ?1 RETURNING months",
        params![person_id, months],
        |row| row.get(0),
    )
}

/// What the person's subscription is now, for the price of a change.
fn active(db: &Connection, person_id: &str, now: i64) -> rusqlite::Result<Option<Active>> {
    Ok(running(db, person_id, now)?.map(|current| Active {
        tier: current.tier,
        left_ms: current.expires_at - now,
    }))
}

/// Why a viewer's purchase did not go through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Subscriptions are switched off.
    Off,
    /// The rules refuse it.
    Rules(BuyError),
    /// The wallet holds less than the cost.
    NotEnough {
        /// Price of the purchase.
        cost: i64,
        /// What the wallet holds.
        balance: i64,
    },
}

/// What buying `months` of `tier` would cost the person now, and what their wallet holds.
///
/// # Errors
/// Fails when the database fails.
pub async fn quote(
    app: &App,
    person_id: String,
    tier: usize,
    months: u32,
) -> Result<(Result<Quote, BuyError>, i64), AppError> {
    let settings = settings(app).await?;
    let now = now_ms();
    let current = app
        .db
        .run(move |db| active(db, &person_id, now).map(|found| (found, person_id)))
        .await?;
    let (found, person_id) = current;
    let balance = wallet::balance(app, person_id).await?;
    Ok((rules::quote(&settings.tiers, found, tier, months), balance))
}

/// Buys `months` of `tier` from the person's wallet, all in one transaction: the price is checked
/// against the subscription as it is at that moment, so two quick presses never pay twice for the
/// same change.
///
/// # Errors
/// Fails when the database fails.
pub async fn buy(
    app: &App,
    person_id: String,
    tier: usize,
    months: u32,
) -> Result<Result<Granted, Refusal>, AppError> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Ok(Err(Refusal::Off));
    }
    let now = now_ms();
    let shared = settings.clone();
    let result = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            refresh_allowance(&transaction, &shared, &person_id, now)?;
            let current = active(&transaction, &person_id, now)?;
            let quote = match rules::quote(&shared.tiers, current, tier, months) {
                Ok(quote) => quote,
                Err(error) => return Ok(Err(Refusal::Rules(error))),
            };
            let change = Change {
                person_id: &person_id,
                amount: -quote.cost,
                kind: "subscription",
                reference: "",
                detail: json!({ "tier": quote.tier, "months": quote.months, "upgrade": quote.upgrade_cost > 0 }),
            };
            if let Err(balance) = wallet::apply(&transaction, &change, now)? {
                return Ok(Err(Refusal::NotEnough { cost: quote.cost, balance }));
            }
            let total = extend(&transaction, &shared, &person_id, quote.tier, quote.months, now)?;
            let name: String = transaction.query_row(
                "SELECT display_name FROM people WHERE id = ?1",
                [&person_id],
                |row| row.get(0),
            )?;
            transaction.commit()?;
            Ok(Ok((person_id, name, quote.tier, total)))
        })
        .await?;
    let (person_id, name, tier, months) = match result {
        Ok(done) => done,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let granted = Granted {
        person_id,
        name,
        tier,
        tier_name: tier_name(&settings, tier),
        months: u32::try_from(months).unwrap_or(1),
    };
    app.publish(crate::app::ServerEvent::ChannelGoalsChanged);
    crate::chat::announce_subscription(app, &granted).await?;
    Ok(Ok(granted))
}

/// Months a gift gives.
pub const GIFT_MONTHS: u32 = 1;

/// Why a gift did not go through; the text is for the giver.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GiftRefusal {
    /// Subscriptions are switched off.
    #[error("Підписки на цьому каналі зараз вимкнені.")]
    Off,
    /// Gifts happen live only (В-433, В-434), so nobody stocks them up.
    #[error("Подарувати підписку можна лише під час етеру.")]
    Offline,
    /// The giver chose themselves.
    #[error("Собі підписку купують у вікні «Підписатися», а подарувати можна іншій людині.")]
    ToSelf,
    /// No such person or tier.
    #[error("Такої людини чи такого рівня немає.")]
    Unknown,
    /// The person already has another tier running.
    #[error(
        "У цієї людини вже інший рівень підписки. Подарувати можна той самий рівень або людині без підписки."
    )]
    OtherTier,
    /// The person has paid too far ahead already.
    #[error("У цієї людини підписку вже оплачено надовго вперед.")]
    TooFarAhead,
    /// The giver's wallet holds less than the price; amounts as the giver reads them.
    #[error("Не вистачає: подарунок коштує {cost}, а в гаманці {balance}.")]
    NotEnough {
        /// Price of the gift.
        cost: String,
        /// What the wallet holds.
        balance: String,
    },
}

/// What a gift came to, for the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gift {
    /// Who paid.
    pub giver_id: String,
    /// Their name on the site.
    pub giver_name: String,
    /// Who received it, by name.
    pub recipient_name: String,
    /// Tier name.
    pub tier_name: String,
}

/// Gives one month of `tier` to another person from the giver's wallet, while the stream is
/// `live` only (В-433, В-434). The person gets the same tier extended, or a new
/// subscription; a different running tier is left alone, so a gift never doubles as a cheap upgrade.
///
/// # Errors
/// Fails when the database fails.
pub async fn gift(
    app: &App,
    giver_id: String,
    recipient_id: String,
    tier: usize,
    live: bool,
) -> Result<Result<Gift, GiftRefusal>, AppError> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Ok(Err(GiftRefusal::Off));
    }
    if !live {
        return Ok(Err(GiftRefusal::Offline));
    }
    if giver_id == recipient_id {
        return Ok(Err(GiftRefusal::ToSelf));
    }
    let now = now_ms();
    let shared = settings.clone();
    let result = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let name = |person: &str| -> rusqlite::Result<Option<String>> {
                transaction
                    .query_row(
                        "SELECT display_name FROM people WHERE id = ?1",
                        [person],
                        |row| row.get(0),
                    )
                    .optional()
            };
            let (Some(giver_name), Some(recipient_name)) = (name(&giver_id)?, name(&recipient_id)?)
            else {
                return Ok(Err(GiftRefusal::Unknown));
            };
            refresh_allowance(&transaction, &shared, &recipient_id, now)?;
            let current = active(&transaction, &recipient_id, now)?;
            if current.is_some_and(|running| running.tier != tier) {
                return Ok(Err(GiftRefusal::OtherTier));
            }
            let quote = match rules::quote(&shared.tiers, current, tier, GIFT_MONTHS) {
                Ok(quote) => quote,
                Err(BuyError::TooFarAhead) => return Ok(Err(GiftRefusal::TooFarAhead)),
                Err(_) => return Ok(Err(GiftRefusal::Unknown)),
            };
            let change = Change {
                person_id: &giver_id,
                amount: -quote.cost,
                kind: "gift",
                reference: "",
                detail: json!({ "tier": tier, "months": GIFT_MONTHS, "to": recipient_name }),
            };
            if let Err(balance) = wallet::apply(&transaction, &change, now)? {
                return Ok(Ok(Err((quote.cost, balance))));
            }
            extend(&transaction, &shared, &recipient_id, tier, GIFT_MONTHS, now)?;
            transaction.commit()?;
            Ok(Ok(Ok((giver_id, giver_name, recipient_name))))
        })
        .await?;
    let (giver_id, giver_name, recipient_name) = match result {
        Ok(Ok(done)) => done,
        Ok(Err((cost, balance))) => {
            let currency = wallet::settings(app).await?;
            return Ok(Err(GiftRefusal::NotEnough {
                cost: currency.amount(cost),
                balance: currency.amount(balance),
            }));
        }
        Err(refusal) => return Ok(Err(refusal)),
    };
    let gift = Gift {
        giver_id,
        giver_name,
        recipient_name,
        tier_name: tier_name(&settings, tier),
    };
    app.publish(crate::app::ServerEvent::ChannelGoalsChanged);
    crate::chat::announce_gift(app, &gift).await?;
    Ok(Ok(gift))
}

/// Why the streamer's change was refused; the text is for the streamer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GrantError {
    /// No such tier.
    #[error("Такого рівня підписки немає.")]
    UnknownTier,
    /// Nothing to change: no months and no running subscription.
    #[error("У людини немає підписки: видайте хоча б один місяць.")]
    NothingToChange,
    /// Too many months.
    #[error("Можна видати від 0 до {max} місяців за раз.", max = rules::MAX_MONTHS)]
    Months,
    /// No such person.
    #[error("Такої людини немає.")]
    Unknown,
    /// The site is free and has no subscriptions.
    #[error("Сайт безплатний: підписок на ньому немає.")]
    FreeSite,
    /// A trial is for people without a subscription.
    #[error("У людини вже є підписка: пробна потрібна лише тим, хто ще не підписаний.")]
    AlreadySubscribed,
    /// The last day of a trial is in the past or too far ahead.
    #[error("Пробна підписка закінчується від завтра до {MAX_TRIAL_DAYS} днів наперед.")]
    TrialEnd,
}

/// Longest trial, days: past a month the streamer gives whole months instead.
pub const MAX_TRIAL_DAYS: i64 = 31;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Gives a person without a subscription the `tier` until `until` (Unix milliseconds, the end of
/// the day the streamer chose), for free: a trial that ends by itself (requirement В-585). It
/// counts no paid month; the `trial` mark tells it apart until months are bought or given.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn grant_trial(
    app: &App,
    actor: &str,
    person_id: String,
    tier: usize,
    until: i64,
) -> Result<Result<(), GrantError>, AppError> {
    if app.site().free_site {
        return Ok(Err(GrantError::FreeSite));
    }
    let settings = settings(app).await?;
    if tier == 0 || tier > settings.tiers.len() {
        return Ok(Err(GrantError::UnknownTier));
    }
    let now = now_ms();
    if until <= now || until > now + MAX_TRIAL_DAYS * DAY_MS {
        return Ok(Err(GrantError::TrialEnd));
    }
    let fresh = allowance(&settings, tier);
    let stored_tier = i64::try_from(tier).unwrap_or(1);
    let person = person_id.clone();
    let result = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let known = transaction
                .query_row("SELECT 1 FROM people WHERE id = ?1", [&person], |_| Ok(()))
                .optional()?
                .is_some();
            if !known {
                return Ok(Err(GrantError::Unknown));
            }
            if running(&transaction, &person, now)?.is_some() {
                return Ok(Err(GrantError::AlreadySubscribed));
            }
            transaction.execute(
                "INSERT INTO subscriptions (person_id, tier, expires_at, months, request_seconds, films, run_started_at, quota_block, updated_at, trial)
                 VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, 0, ?6, 1)
                 ON CONFLICT(person_id) DO UPDATE SET tier = ?2, expires_at = ?3, request_seconds = ?4, films = ?5,
                   run_started_at = ?6, quota_block = 0, updated_at = ?6, trial = 1",
                params![person, stored_tier, until, fresh.seconds, fresh.films, now],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await?;
    if let Err(error) = result {
        return Ok(Err(error));
    }
    app.audit(
        actor,
        "subscription.trial",
        &person_id,
        &format!("{tier}:{until}"),
    )
    .await?;
    Ok(Ok(()))
}

/// Gives `months` of `tier` for free, or with 0 months moves a running subscription to another
/// tier, higher or lower. Months of another tier do not change the time paid before ([`give`]).
/// A tool for the streamer.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn grant(
    app: &App,
    actor: &str,
    person_id: String,
    tier: usize,
    months: u32,
) -> Result<Result<Granted, GrantError>, AppError> {
    let granted = grant_for(app, actor, None, person_id, tier, months).await?;
    // Without a payment there is nothing that could have been counted before.
    Ok(granted.map(|granted| granted.unwrap_or_default()))
}

/// Gives the months a payment on another service is worth, once for each payment: noting the
/// payment and giving the months is one step, so a failure in between loses neither. `Ok(None)`
/// when the payment gave its months before.
///
/// # Errors
/// Returns why the months cannot be given, or fails when the database fails.
pub async fn grant_paid(
    app: &App,
    service: &str,
    payment: String,
    person_id: String,
    tier: usize,
    months: u32,
) -> Result<Result<Option<Granted>, GrantError>, AppError> {
    grant_for(app, service, Some(payment), person_id, tier, months).await
}

async fn grant_for(
    app: &App,
    actor: &str,
    payment: Option<String>,
    person_id: String,
    tier: usize,
    months: u32,
) -> Result<Result<Option<Granted>, GrantError>, AppError> {
    if app.site().free_site {
        return Ok(Err(GrantError::FreeSite));
    }
    let settings = settings(app).await?;
    if tier == 0 || tier > settings.tiers.len() {
        return Ok(Err(GrantError::UnknownTier));
    }
    if months > rules::MAX_MONTHS {
        return Ok(Err(GrantError::Months));
    }
    let now = now_ms();
    let shared = settings.clone();
    let person = person_id.clone();
    let result = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let name: Option<String> = transaction
                .query_row(
                    "SELECT display_name FROM people WHERE id = ?1",
                    [&person],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(name) = name else {
                return Ok(Err(GrantError::Unknown));
            };
            if let Some(payment) = payment
                && transaction.execute(
                    "INSERT OR IGNORE INTO foreign_payments (id, at) VALUES (?1, ?2)",
                    params![payment, now],
                )? == 0
            {
                return Ok(Ok(None));
            }
            refresh_allowance(&transaction, &shared, &person, now)?;
            if months == 0 && running(&transaction, &person, now)?.is_none() {
                return Ok(Err(GrantError::NothingToChange));
            }
            let total = give(&transaction, &shared, &person, tier, months, now)?;
            transaction.commit()?;
            Ok(Ok(Some((name, total))))
        })
        .await?;
    let (name, total) = match result {
        Ok(Some(done)) => done,
        Ok(None) => return Ok(Ok(None)),
        Err(error) => return Ok(Err(error)),
    };
    app.audit(
        actor,
        "subscription.granted",
        &person_id,
        &format!("{tier}:{months}"),
    )
    .await?;
    let granted = Granted {
        person_id,
        name,
        tier,
        tier_name: tier_name(&settings, tier),
        months: u32::try_from(total).unwrap_or(1),
    };
    app.publish(crate::app::ServerEvent::ChannelGoalsChanged);
    crate::chat::announce_subscription(app, &granted).await?;
    Ok(Ok(Some(granted)))
}

/// Ends the person's subscription now. The months stay counted; the wallet is not refunded, the
/// streamer adds to it by hand when that is fair.
///
/// # Errors
/// Fails when the database fails.
pub async fn revoke(app: &App, actor: &str, person_id: String) -> Result<bool, AppError> {
    let now = now_ms();
    let person = person_id.clone();
    let ended = app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM subscription_later WHERE person_id = ?1",
                [&person],
            )?;
            db.execute(
                "UPDATE subscriptions SET expires_at = ?2, request_seconds = 0, films = 0, updated_at = ?2
                 WHERE person_id = ?1 AND expires_at > ?2",
                params![person, now],
            )
        })
        .await?;
    if ended > 0 {
        app.audit(actor, "subscription.revoked", &person_id, "")
            .await?;
        app.publish(crate::app::ServerEvent::ChannelGoalsChanged);
    }
    Ok(ended > 0)
}

/// Active subscribers for the list under the stream, highest tier and longest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn subscribers(app: &App) -> Result<Vec<Subscriber>, AppError> {
    let settings = settings(app).await?;
    let now = now_ms();
    let rows: Vec<(String, i64, i64)> = app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT p.display_name, s.tier, s.months FROM subscriptions s JOIN people p ON p.id = s.person_id
                 WHERE s.expires_at > ?1 ORDER BY s.tier DESC, s.months DESC, p.display_name LIMIT 200",
            )?;
            let rows = statement.query_map([now], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            rows.collect()
        })
        .await?;
    Ok(rows
        .into_iter()
        .map(|(name, tier, months)| {
            let tier = usize::try_from(tier).unwrap_or(1);
            let months = u32::try_from(months).unwrap_or(0);
            Subscriber {
                name,
                tier,
                tier_name: tier_name(&settings, tier),
                months,
                badge: rules::badge_step(months),
            }
        })
        .collect())
}

/// Points multiplier of every active subscriber, percent.
///
/// # Errors
/// Fails when the database fails.
pub async fn multipliers(app: &App) -> Result<HashMap<String, u16>, AppError> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Ok(HashMap::new());
    }
    let now = now_ms();
    let rows: Vec<(String, i64)> = app
        .db
        .run(move |db| {
            let mut statement =
                db.prepare("SELECT person_id, tier FROM subscriptions WHERE expires_at > ?1")?;
            let rows = statement.query_map([now], |row| Ok((row.get(0)?, row.get(1)?)))?;
            rows.collect()
        })
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(person, tier)| {
            let index = usize::try_from(tier).ok()?.checked_sub(1)?;
            Some((person, settings.tiers.get(index)?.points_percent))
        })
        .collect())
}
