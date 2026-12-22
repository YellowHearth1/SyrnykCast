//! A tomato thrown at the streamer for the channel's currency (requirement В-581).
//!
//! On the viewer's page, not through OBS: a viewer aims at a spot of the video, pays the price
//! from the wallet, and every open page shows the splat on that spot with the thrower's name. The
//! spot travels as thousandths of the picture's width and height, so it lands on the same place
//! whatever the size of each viewer's player. Throws happen during a stream only, a person throws
//! at most once in a few seconds, and on a free site (requirement В-588) a throw costs nothing.

use crate::app::{App, AppError, ServerEvent};
use crate::wallet::{self, Change};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use syrnyk_bridge::now_ms;

/// Settings key.
const KEY: &str = "tomatoes";
/// The wallet's history names the change by this kind.
const WALLET_KIND: &str = "tomato";
/// Highest price, in the channel's currency.
const MAX_PRICE: u32 = 10_000;
/// Shortest and longest pause between two throws of one person, in seconds.
const PAUSE_RANGE: std::ops::RangeInclusive<u32> = 1..=600;
/// Positions are thousandths of the picture.
const SCALE: u16 = 1000;

/// When each person last threw, Unix milliseconds. Person ids are unique across sites, so one
/// map serves every site in the process.
static LAST_THROW: LazyLock<Mutex<HashMap<String, i64>>> = LazyLock::new(Mutex::default);

/// What the streamer chose.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct TomatoSettings {
    /// Whether viewers may throw.
    pub enabled: bool,
    /// What one throw costs, in the channel's currency; 0 is free.
    pub price: u32,
    /// The shortest pause between two throws of one person, in seconds.
    pub pause_seconds: u32,
}

impl Default for TomatoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            price: 1,
            pause_seconds: 10,
        }
    }
}

/// Why the settings were not saved; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// The price is out of range.
    #[error("Ціна помідора — від 0 до 10 000.")]
    Price,
    /// The pause is out of range.
    #[error("Пауза між кидками — від 1 до 600 секунд.")]
    Pause,
}

/// Why a throw did not happen; the text is for the viewer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ThrowRefusal {
    /// The streamer has not turned tomatoes on.
    #[error("Стример не вмикав помідори.")]
    Closed,
    /// Nobody is live.
    #[error("Кидати помідори можна лише під час етеру.")]
    Offline,
    /// The person may not write in the chat now.
    #[error("{0}")]
    Blocked(String),
    /// The same person threw a moment ago.
    #[error("Наступний помідор — за {0} с.")]
    TooSoon(i64),
    /// The wallet holds less than the price.
    #[error("Не вистачає: помідор коштує {price}, а в гаманці {balance}.")]
    Poor {
        /// The price, in words.
        price: String,
        /// What the wallet holds, in words.
        balance: String,
    },
}

/// One throw, as every page draws it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Throw {
    /// Who threw it.
    pub name: String,
    /// Thousandths of the picture's width, from the left.
    pub x: u16,
    /// Thousandths of the picture's height, from the top.
    pub y: u16,
}

/// The streamer's choice; tomatoes are off until they turn them on.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<TomatoSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Checks and saves the streamer's choice, and tells open pages.
///
/// # Errors
/// `Ok(Err)` says what to fix; `Err` when the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    settings: TomatoSettings,
) -> Result<Result<(), SettingsError>, AppError> {
    if settings.price > MAX_PRICE {
        return Ok(Err(SettingsError::Price));
    }
    if !PAUSE_RANGE.contains(&settings.pause_seconds) {
        return Ok(Err(SettingsError::Pause));
    }
    app.save_setting(KEY, &settings).await?;
    app.publish(ServerEvent::TomatoesChanged);
    app.audit(actor, "tomatoes_saved", "", "").await?;
    Ok(Ok(()))
}

/// What one throw costs: nothing on a free site, which takes no money.
#[must_use]
pub fn price(app: &App, settings: TomatoSettings) -> i64 {
    if app.site().free_site {
        0
    } else {
        i64::from(settings.price)
    }
}

/// Throws a tomato at `x`, `y` (thousandths of the picture) for the person, while `live`.
/// Takes the price from the wallet and shows the splat on every open page.
///
/// # Errors
/// `Ok(Err)` when the throw is refused; `Err` when the database fails.
pub async fn throw(
    app: &App,
    person_id: &str,
    name: &str,
    x: u16,
    y: u16,
    live: bool,
) -> Result<Result<Throw, ThrowRefusal>, AppError> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Ok(Err(ThrowRefusal::Closed));
    }
    if !live {
        return Ok(Err(ThrowRefusal::Offline));
    }
    if let Some(reason) = crate::moderation::block_reason(app, person_id).await? {
        return Ok(Err(ThrowRefusal::Blocked(reason)));
    }
    let now = now_ms();
    let pause_ms = i64::from(settings.pause_seconds) * 1000;
    {
        let mut last = LAST_THROW.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = last.get(person_id)
            && now - at < pause_ms
        {
            let left = (pause_ms - (now - at) + 999) / 1000;
            return Ok(Err(ThrowRefusal::TooSoon(left)));
        }
        // Held before the payment, so two quick presses cannot both pay.
        last.insert(person_id.to_owned(), now);
    }
    let cost = price(app, settings);
    if cost > 0 {
        let person = person_id.to_owned();
        let paid = app
            .db
            .run(move |db| {
                let transaction = db.transaction()?;
                let change = Change {
                    person_id: &person,
                    amount: -cost,
                    kind: WALLET_KIND,
                    reference: "",
                    detail: json!({}),
                };
                if let Err(balance) = wallet::apply(&transaction, &change, now)? {
                    return Ok(Err(balance));
                }
                transaction.commit()?;
                Ok(Ok(()))
            })
            .await?;
        if let Err(balance) = paid {
            // A throw that did not happen does not make the person wait.
            LAST_THROW
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(person_id);
            let currency = wallet::settings(app).await?;
            return Ok(Err(ThrowRefusal::Poor {
                price: currency.amount(cost),
                balance: currency.amount(balance),
            }));
        }
    }
    let thrown = Throw {
        name: name.to_owned(),
        x: x.min(SCALE),
        y: y.min(SCALE),
    };
    app.publish(ServerEvent::Tomato {
        throw: thrown.clone(),
    });
    Ok(Ok(thrown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tomatoes_are_off_by_default_and_cost_one() {
        let settings = TomatoSettings::default();
        assert!(!settings.enabled);
        assert_eq!((settings.price, settings.pause_seconds), (1, 10));
    }
}
