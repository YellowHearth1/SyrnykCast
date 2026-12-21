//! The channel's own currency and every viewer's wallet of it.
//!
//! A viewer tops the wallet up with a Donatello donation that carries their personal code; the
//! hryvnias are exchanged for the channel's currency at the streamer's rate. Subscriptions and,
//! later, other services are bought from the wallet on the site. The streamer names the currency
//! (on the owner's channel: «Сирники»), so the site never shows real money as the price.
//!
//! The person is found by the code, never by the name in Donatello, which anybody can type.

use crate::rewards::{POINTS_ICONS, ukrainian_plural};
use serde::{Deserialize, Serialize};

/// What starts a personal code.
pub const CODE_PREFIX: &str = "SC-";
/// Letters of a code after the prefix; Crockford's alphabet without look-alike letters.
pub const CODE_LETTERS: usize = 6;
/// Alphabet of codes: no I, L, O, U, so nobody mixes them up when copying by hand.
pub const CODE_ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Longest name of the currency.
const MAX_NAME_CHARS: usize = 30;
/// Most units of the currency one hryvnia buys; more would make prices unreadably long.
const MAX_RATE: u32 = 1_000;
/// Highest price of one service; guards against a typo with extra zeros.
const MAX_SERVICE_PRICE: u32 = 100_000;
/// Longest bank transfer details, in characters.
pub const MAX_TRANSFER_CHARS: usize = 200;
/// Largest change the streamer makes by hand at once; guards against a typo with extra zeros.
pub const MAX_ADJUST: i64 = 1_000_000;

/// The channel's currency as the streamer names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurrencySettings {
    /// Name after 1, 21, 31…: «монета».
    pub name_one: String,
    /// Name after 2–4, 22–24…: «монети».
    pub name_few: String,
    /// Name after 0, 5–20, 25–30…: «монет».
    pub name_many: String,
    /// English name after 1.
    pub name_en_one: String,
    /// English name after any other number.
    pub name_en_other: String,
    /// Units of the currency one hryvnia of a donation buys.
    pub per_hryvnia: u32,
    /// Icon of the currency from the site's icon set.
    pub icon: String,
    /// Price of one sticker or GIF in chat.
    pub sticker_price: u32,
    /// Price of ten more minutes of video and music requests.
    pub minutes_price: u32,
    /// Price of one film ordered without a subscription's film.
    pub film_price: u32,
    /// Where viewers may also send money by bank transfer (a card number or an IBAN with the
    /// receiver's name), as the streamer writes it; empty shows no transfer (В-470). Such money is
    /// credited by hand: no bank tells the site about it.
    pub transfer_details: String,
}

impl Default for CurrencySettings {
    fn default() -> Self {
        Self {
            name_one: "монета".into(),
            name_few: "монети".into(),
            name_many: "монет".into(),
            name_en_one: "coin".into(),
            name_en_other: "coins".into(),
            per_hryvnia: 1,
            icon: "cake-variant-outline".into(),
            sticker_price: 2,
            minutes_price: 20,
            film_price: 300,
            transfer_details: String::new(),
        }
    }
}

impl CurrencySettings {
    /// «1 монета», «3 монети», «12 монет».
    #[must_use]
    pub fn amount(&self, count: i64) -> String {
        let name = ukrainian_plural(count, &self.name_one, &self.name_few, &self.name_many);
        format!("{count} {name}")
    }

    /// Units a donation of this many hryvnias puts into the wallet.
    #[must_use]
    pub fn credit_for(&self, hryvnias: u32) -> i64 {
        i64::from(hryvnias).saturating_mul(i64::from(self.per_hryvnia.max(1)))
    }
}

/// Why the currency settings cannot be saved; the text is for the streamer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CurrencyError {
    /// A name form is empty.
    #[error("Заповніть усі три форми назви, наприклад «сирник», «сирники», «сирників».")]
    Name,
    /// The rate is zero or too large.
    #[error("Курс має бути від 1 до {MAX_RATE} за одну гривню.")]
    Rate,
    /// A service costs more than any sensible price.
    #[error("Ціна послуги має бути від 0 до {MAX_SERVICE_PRICE}.")]
    Price,
}

/// Checks and tidies the currency settings before they are stored.
///
/// # Errors
/// Fails when a name is missing or the rate makes no sense.
pub fn normalize(mut settings: CurrencySettings) -> Result<CurrencySettings, CurrencyError> {
    let tidy = |name: &str| -> String { name.trim().chars().take(MAX_NAME_CHARS).collect() };
    settings.name_one = tidy(&settings.name_one);
    settings.name_few = tidy(&settings.name_few);
    settings.name_many = tidy(&settings.name_many);
    if [&settings.name_one, &settings.name_few, &settings.name_many]
        .iter()
        .any(|name| name.is_empty())
    {
        return Err(CurrencyError::Name);
    }
    let defaults = CurrencySettings::default();
    settings.name_en_one = tidy(&settings.name_en_one);
    if settings.name_en_one.is_empty() {
        settings.name_en_one = defaults.name_en_one;
    }
    settings.name_en_other = tidy(&settings.name_en_other);
    if settings.name_en_other.is_empty() {
        settings.name_en_other = defaults.name_en_other;
    }
    if !(1..=MAX_RATE).contains(&settings.per_hryvnia) {
        return Err(CurrencyError::Rate);
    }
    if [
        settings.sticker_price,
        settings.minutes_price,
        settings.film_price,
    ]
    .iter()
    .any(|price| *price > MAX_SERVICE_PRICE)
    {
        return Err(CurrencyError::Price);
    }
    if !POINTS_ICONS.contains(&settings.icon.as_str()) {
        settings.icon = defaults.icon;
    }
    settings.transfer_details = settings
        .transfer_details
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TRANSFER_CHARS)
        .collect();
    Ok(settings)
}

/// The personal code in a donation message, if there is one: `SC-7F3K9Q`, in any case, with or
/// without the dash, anywhere in the text.
#[must_use]
pub fn find_code(message: &str) -> Option<String> {
    let upper = message.to_uppercase();
    let letters = |text: &str| {
        text.bytes()
            .take_while(|b| CODE_ALPHABET.contains(b))
            .count()
    };
    let mut rest = upper.as_str();
    while let Some(start) = rest.find("SC") {
        let after = &rest[start + 2..];
        let body = after
            .strip_prefix('-')
            .or_else(|| after.strip_prefix(' '))
            .unwrap_or(after);
        let found = letters(body);
        if found == CODE_LETTERS
            && !body[found..]
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphanumeric())
        {
            return Some(format!("{CODE_PREFIX}{}", &body[..CODE_LETTERS]));
        }
        rest = after;
    }
    None
}

/// Turns random bytes into a code.
#[must_use]
pub fn code_from(random: &[u8; CODE_LETTERS]) -> String {
    let letters: String = random
        .iter()
        .map(|byte| CODE_ALPHABET[usize::from(*byte) % CODE_ALPHABET.len()] as char)
        .collect();
    format!("{CODE_PREFIX}{letters}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_found_however_they_are_written() {
        assert_eq!(find_code("Дякую! SC-7F3K9Q"), Some("SC-7F3K9Q".into()));
        assert_eq!(find_code("sc-7f3k9q на підписку"), Some("SC-7F3K9Q".into()));
        assert_eq!(find_code("код sc 7f3k9q"), Some("SC-7F3K9Q".into()));
        assert_eq!(find_code("SC7F3K9Q"), Some("SC-7F3K9Q".into()));
        for wrong in ["SC-7F3K", "SC-7F3K9QX", "SC-7F3KIL", "без коду", "SCSC-"] {
            assert_eq!(find_code(wrong), None, "{wrong}");
        }
        let code = code_from(&[0, 31, 32, 255, 10, 20]);
        assert_eq!(find_code(&code), Some(code.clone()));
    }

    #[test]
    fn hryvnias_become_the_channels_currency_at_the_rate() {
        let mut currency = CurrencySettings::default();
        assert_eq!(currency.credit_for(50), 50);
        currency.per_hryvnia = 10;
        assert_eq!(currency.credit_for(37), 370);
        currency.per_hryvnia = 0;
        assert_eq!(
            currency.credit_for(5),
            5,
            "a broken rate never wipes a donation out"
        );
    }

    #[test]
    fn the_streamer_names_the_currency() {
        let named = normalize(CurrencySettings {
            name_one: " сирник ".into(),
            name_few: "сирники".into(),
            name_many: "сирників".into(),
            name_en_one: String::new(),
            name_en_other: String::new(),
            per_hryvnia: 1,
            icon: "not-an-icon".into(),
            ..CurrencySettings::default()
        })
        .expect("valid names");
        assert_eq!(named.amount(1), "1 сирник");
        assert_eq!(named.amount(3), "3 сирники");
        assert_eq!(named.amount(50), "50 сирників");
        assert_eq!(named.name_en_other, "coins");
        assert_eq!(named.icon, CurrencySettings::default().icon);
        let missing = CurrencySettings {
            name_few: " ".into(),
            ..CurrencySettings::default()
        };
        assert_eq!(normalize(missing), Err(CurrencyError::Name));
        let free = CurrencySettings {
            per_hryvnia: 0,
            ..CurrencySettings::default()
        };
        assert_eq!(normalize(free), Err(CurrencyError::Rate));
    }

    #[test]
    fn transfer_details_are_one_tidy_line() {
        let tidy = normalize(CurrencySettings {
            transfer_details: "  Картка 0000 0000\n0000 0000,\tотримувач  Олена ".into(),
            ..CurrencySettings::default()
        })
        .expect("valid");
        assert_eq!(
            tidy.transfer_details,
            "Картка 0000 0000 0000 0000, отримувач Олена"
        );
        let long = normalize(CurrencySettings {
            transfer_details: "я".repeat(MAX_TRANSFER_CHARS + 50),
            ..CurrencySettings::default()
        })
        .expect("valid");
        assert_eq!(long.transfer_details.chars().count(), MAX_TRANSFER_CHARS);
    }
}
