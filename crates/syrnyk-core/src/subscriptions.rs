//! Subscriptions to the streamer, bought on the site from the viewer's
//! wallet of the channel's currency (see [`crate::wallet`]).
//!
//! Every tier lasts [`PERIOD_DAYS`] days a month, gives minutes of video and music requests (or a
//! film), and makes points come faster. Months may be paid ahead, but each month gets only its own
//! allowance (В-426). A dearer tier may be bought while a cheaper one runs: the days
//! already paid are lifted to it for the difference in price. Months add up into a badge that goes
//! from common to rare.

use serde::{Deserialize, Serialize};

/// Days one payment lasts.
pub const PERIOD_DAYS: u32 = 30;
/// Length of one paid month, milliseconds.
pub const PERIOD_MS: i64 = PERIOD_DAYS as i64 * 86_400_000;
/// Most months one purchase pays for.
pub const MAX_MONTHS: u32 = 12;
/// Most months that may be paid ahead in all; guards against a typo with an extra digit.
pub const MAX_AHEAD_MONTHS: i64 = 36;
/// Months at which the badge changes, from common to rare.
pub const BADGE_MONTHS: [u32; 8] = [1, 2, 3, 6, 9, 12, 18, 24];
/// Longest tier name.
const MAX_NAME_CHARS: usize = 32;
/// Highest price accepted, in the channel's currency.
const MAX_PRICE: u32 = 100_000;
/// Most request minutes a tier can give per period.
const MAX_MINUTES: u32 = 600;
/// Points multiplier range, percent: no tier slows points down, none breaks the balance.
const MULTIPLIER_RANGE: std::ops::RangeInclusive<u16> = 100..=300;

/// One tier of subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tier {
    /// Shown name, «Рівень 1».
    pub name: String,
    /// Price of one month in the channel's currency.
    pub price: u32,
    /// Minutes of video and music requests per period.
    pub request_minutes: u32,
    /// The subscriber may order one film per period instead of the minutes.
    pub film: bool,
    /// Points for watching, percent of the usual: 120 means a fifth more.
    pub points_percent: u16,
    /// Stickers and GIFs from the menu are open to this tier.
    pub stickers: bool,
}

impl Default for Tier {
    fn default() -> Self {
        Self {
            name: String::new(),
            price: 50,
            request_minutes: 10,
            film: false,
            points_percent: 120,
            stickers: true,
        }
    }
}

/// How subscriptions work on the channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubscriptionSettings {
    /// The «Підписатися» button is shown and subscriptions can be bought.
    pub enabled: bool,
    /// Tiers from the cheapest.
    pub tiers: Vec<Tier>,
    /// Pictures the streamer chose for the badge steps (stored hashes), replacing the drawn ones.
    pub badge_images: Vec<Option<String>>,
}

impl Default for SubscriptionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            tiers: default_tiers(),
            badge_images: vec![None; BADGE_MONTHS.len()],
        }
    }
}

/// Default prices: 50, 100 and 300 (hryvnias at the default rate of one).
#[must_use]
pub fn default_tiers() -> Vec<Tier> {
    vec![
        Tier {
            name: "Рівень 1".into(),
            price: 50,
            request_minutes: 10,
            film: false,
            points_percent: 120,
            stickers: true,
        },
        Tier {
            name: "Рівень 2".into(),
            price: 100,
            request_minutes: 30,
            film: false,
            points_percent: 140,
            stickers: true,
        },
        Tier {
            name: "Рівень 3".into(),
            price: 300,
            request_minutes: 60,
            film: true,
            points_percent: 200,
            stickers: true,
        },
    ]
}

/// Why settings cannot be saved; the text is for the streamer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// No tiers, or more than three.
    #[error("Має бути від одного до трьох рівнів підписки.")]
    TierCount,
    /// A tier costs nothing or too much.
    #[error("Ціна рівня «{0}» має бути від 1 до {MAX_PRICE}.")]
    Price(String),
    /// Two tiers cost the same, or a higher tier is cheaper.
    #[error("Кожен наступний рівень має коштувати більше за попередній.")]
    Order,
}

/// Checks and tidies the settings before they are stored.
///
/// # Errors
/// Fails when the tiers make no sense.
pub fn normalize(
    mut settings: SubscriptionSettings,
) -> Result<SubscriptionSettings, SettingsError> {
    if settings.tiers.is_empty() || settings.tiers.len() > 3 {
        return Err(SettingsError::TierCount);
    }
    for (index, tier) in settings.tiers.iter_mut().enumerate() {
        tier.name = tier.name.trim().chars().take(MAX_NAME_CHARS).collect();
        if tier.name.is_empty() {
            tier.name = format!("Рівень {}", index + 1);
        }
        if !(1..=MAX_PRICE).contains(&tier.price) {
            return Err(SettingsError::Price(tier.name.clone()));
        }
        tier.request_minutes = tier.request_minutes.min(MAX_MINUTES);
        tier.points_percent = tier
            .points_percent
            .clamp(*MULTIPLIER_RANGE.start(), *MULTIPLIER_RANGE.end());
    }
    if settings
        .tiers
        .windows(2)
        .any(|pair| pair[1].price <= pair[0].price)
    {
        return Err(SettingsError::Order);
    }
    settings.badge_images.resize(BADGE_MONTHS.len(), None);
    for image in &mut settings.badge_images {
        if image
            .as_deref()
            .is_some_and(|hash| hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            *image = None;
        }
    }
    Ok(settings)
}

impl Tier {
    /// What the tier gives each month: request seconds and films.
    #[must_use]
    pub fn allowance(&self) -> Allowance {
        Allowance {
            seconds: i64::from(self.request_minutes) * 60,
            films: i64::from(self.film),
        }
    }
}

/// Requests a subscriber may still make this month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Allowance {
    /// Seconds of video and music.
    pub seconds: i64,
    /// Films.
    pub films: i64,
}

/// The allowance left after moving to another tier in the middle of a month: what the new tier
/// gives minus what was already used, so changing tiers never refills a spent month for free.
#[must_use]
pub fn allowance_after_change(old: Allowance, left: Allowance, new: Allowance) -> Allowance {
    let used_seconds = (old.seconds - left.seconds).max(0);
    let used_films = (old.films - left.films).max(0);
    Allowance {
        seconds: (new.seconds - used_seconds).max(0),
        films: (new.films - used_films).max(0),
    }
}

/// The subscription someone has now, as far as the price of a change depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Active {
    /// Tier number from 1.
    pub tier: usize,
    /// Paid time left, milliseconds.
    pub left_ms: i64,
}

/// What a purchase does and costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quote {
    /// Tier after the purchase, from 1.
    pub tier: usize,
    /// Months added.
    pub months: u32,
    /// Part of the cost that lifts the time already paid to the dearer tier.
    pub upgrade_cost: i64,
    /// Everything to pay, in the channel's currency.
    pub cost: i64,
}

/// Why a purchase cannot be made; the text is for the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BuyError {
    /// No such tier.
    #[error("Такого рівня підписки немає.")]
    UnknownTier,
    /// Zero months without a tier change, or too many at once.
    #[error("Можна оплатити від 1 до {MAX_MONTHS} місяців за раз.")]
    Months,
    /// A cheaper tier while a dearer one runs.
    #[error("У вас уже вищий рівень. Продовжте його або дочекайтеся, поки він закінчиться.")]
    Lower,
    /// Too much time paid ahead.
    #[error("Наперед можна оплатити не більше ніж {MAX_AHEAD_MONTHS} місяців.")]
    TooFarAhead,
}

/// What buying `months` of `tier` costs with the `active` subscription. A dearer tier lifts the
/// time already paid for the difference in price, rounded up; `months` may then be 0.
///
/// # Errors
/// Refuses an unknown tier, a cheaper tier while a dearer one runs, and a wrong number of months.
pub fn quote(
    tiers: &[Tier],
    active: Option<Active>,
    tier: usize,
    months: u32,
) -> Result<Quote, BuyError> {
    let plan = tier
        .checked_sub(1)
        .and_then(|index| tiers.get(index))
        .ok_or(BuyError::UnknownTier)?;
    let left_ms = active.map_or(0, |current| current.left_ms.max(0));
    let upgrade_cost = match active {
        Some(current) if current.tier > tier => return Err(BuyError::Lower),
        Some(current) if current.tier < tier => {
            let old_price = current
                .tier
                .checked_sub(1)
                .and_then(|index| tiers.get(index))
                .map_or(0, |old| old.price);
            let difference = i64::from(plan.price.saturating_sub(old_price));
            // Rounded up, so a few minutes left never make a dearer tier free.
            (difference.saturating_mul(left_ms) + PERIOD_MS - 1) / PERIOD_MS
        }
        _ => 0,
    };
    let upgrading = active.is_some_and(|current| current.tier < tier);
    if months > MAX_MONTHS || (months == 0 && !upgrading) {
        return Err(BuyError::Months);
    }
    if left_ms + i64::from(months) * PERIOD_MS > MAX_AHEAD_MONTHS * PERIOD_MS {
        return Err(BuyError::TooFarAhead);
    }
    Ok(Quote {
        tier,
        months,
        upgrade_cost,
        cost: upgrade_cost + i64::from(plan.price) * i64::from(months),
    })
}

/// Which badge step a subscriber has reached after this many months, from 0 (the first month).
#[must_use]
pub fn badge_step(months: u32) -> usize {
    BADGE_MONTHS
        .iter()
        .rposition(|&step| months >= step)
        .unwrap_or(0)
}

/// Points for an interval with the subscriber's multiplier.
#[must_use]
pub fn boosted(points: i64, percent: u16) -> i64 {
    points.saturating_mul(i64::from(percent)) / 100
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn badges_go_from_common_to_rare_with_the_months() {
        assert_eq!(badge_step(0), 0);
        assert_eq!(badge_step(1), 0);
        assert_eq!(badge_step(5), 2);
        assert_eq!(badge_step(12), 5);
        assert_eq!(badge_step(40), BADGE_MONTHS.len() - 1);
    }

    #[test]
    fn tiers_are_checked_and_points_grow_moderately() {
        let mut settings = SubscriptionSettings::default();
        assert!(normalize(settings.clone()).is_ok());
        settings.tiers[1].price = 50;
        assert_eq!(normalize(settings.clone()), Err(SettingsError::Order));
        settings.tiers[1].price = 100;
        settings.tiers[2].points_percent = 900;
        assert_eq!(normalize(settings).unwrap().tiers[2].points_percent, 300);
        assert_eq!(boosted(10, 120), 12);
        assert_eq!(boosted(15, 140), 21);
        assert_eq!(boosted(10, 200), 20);
    }

    #[test]
    fn months_are_bought_ahead_and_a_dearer_tier_lifts_the_time_left() {
        let tiers = default_tiers();
        let fresh = quote(&tiers, None, 1, 2).unwrap();
        assert_eq!((fresh.cost, fresh.upgrade_cost), (100, 0));
        assert_eq!(quote(&tiers, None, 3, 12).unwrap().cost, 3_600);
        assert_eq!(quote(&tiers, None, 1, 0), Err(BuyError::Months));
        assert_eq!(quote(&tiers, None, 1, 13), Err(BuyError::Months));
        assert_eq!(quote(&tiers, None, 4, 1), Err(BuyError::UnknownTier));
        assert_eq!(quote(&tiers, None, 0, 1), Err(BuyError::UnknownTier));

        // Half a month of tier 1 left: lifting it to tier 2 costs half of the 50 difference.
        let half = Some(Active {
            tier: 1,
            left_ms: PERIOD_MS / 2,
        });
        let lift = quote(&tiers, half, 2, 0).unwrap();
        assert_eq!((lift.cost, lift.upgrade_cost, lift.months), (25, 25, 0));
        assert_eq!(quote(&tiers, half, 2, 1).unwrap().cost, 125);
        // The same tier only extends; a cheaper one is refused while a dearer one runs.
        assert_eq!(quote(&tiers, half, 1, 1).unwrap().cost, 50);
        assert_eq!(quote(&tiers, half, 1, 0), Err(BuyError::Months));
        let dear = Some(Active {
            tier: 3,
            left_ms: PERIOD_MS,
        });
        assert_eq!(quote(&tiers, dear, 1, 1), Err(BuyError::Lower));
        // A minute left still costs at least one unit to lift.
        let minute = Some(Active {
            tier: 1,
            left_ms: 60_000,
        });
        assert_eq!(quote(&tiers, minute, 3, 0).unwrap().cost, 1);
        // Never more than three years ahead.
        let long = Some(Active {
            tier: 1,
            left_ms: 30 * PERIOD_MS,
        });
        assert!(quote(&tiers, long, 1, 6).is_ok());
        assert_eq!(quote(&tiers, long, 1, 7), Err(BuyError::TooFarAhead));
    }

    #[test]
    fn changing_tiers_never_refills_a_spent_month() {
        let tiers = default_tiers();
        let used_half = Allowance {
            seconds: 300,
            films: 0,
        };
        let after = allowance_after_change(tiers[0].allowance(), used_half, tiers[2].allowance());
        assert_eq!(
            after,
            Allowance {
                seconds: 3_300,
                films: 1
            }
        );
        let film_used = Allowance {
            seconds: 3_600,
            films: 0,
        };
        let down = allowance_after_change(tiers[2].allowance(), film_used, tiers[1].allowance());
        assert_eq!(
            down,
            Allowance {
                seconds: 1_800,
                films: 0
            }
        );
    }
}
