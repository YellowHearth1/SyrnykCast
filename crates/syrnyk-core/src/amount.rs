//! Amounts as the platforms write them («5,00 €», «$5.00», «12 345 ₴», «100 bits») read back into a
//! number and a currency, so a program such as RustTheater can play a bigger video for a bigger
//! donation (requirements В-621 and В-622).
//!
//! Platforms send only a display string for Super Chats, charity and Donatello donations, written
//! for the viewer's locale. This reads the common shapes; anything it cannot read gives `None`, and
//! the event still arrives, only without a number.

use serde::Serialize;

/// An amount with its currency.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Amount {
    /// The number in whole units: 5.5 for five euros fifty.
    pub value: f64,
    /// ISO 4217 code such as `UAH` or `EUR`, or `BITS` for Twitch bits.
    pub currency: String,
}

/// Signs and words, longest first, so `CA$` is found before `$`.
const SIGNS: [(&str, &str); 19] = [
    ("CA$", "CAD"),
    ("NZ$", "NZD"),
    ("HK$", "HKD"),
    ("MX$", "MXN"),
    ("A$", "AUD"),
    ("R$", "BRL"),
    ("bits", "BITS"),
    ("bit", "BITS"),
    ("грн", "UAH"),
    ("zł", "PLN"),
    ("Kč", "CZK"),
    ("₴", "UAH"),
    ("$", "USD"),
    ("€", "EUR"),
    ("£", "GBP"),
    ("₹", "INR"),
    ("¥", "JPY"),
    ("₩", "KRW"),
    ("₺", "TRY"),
];

/// Reads an amount, or `None` when the text holds no number or no known currency.
#[must_use]
pub fn parse(display: &str) -> Option<Amount> {
    let currency = currency_of(display)?;
    let value = number_of(display)?;
    Some(Amount { value, currency })
}

fn currency_of(display: &str) -> Option<String> {
    // A three-letter code written out, as in «UAH 100.00» or «5.00 USD».
    let code = display
        .split(|c: char| !c.is_ascii_alphabetic())
        .find(|word| word.len() == 3 && word.chars().all(|c| c.is_ascii_uppercase()));
    if let Some(code) = code {
        return Some(code.to_owned());
    }
    let lower = display.to_lowercase();
    SIGNS
        .iter()
        .find(|(sign, _)| lower.contains(&sign.to_lowercase()))
        .map(|(_, code)| (*code).to_owned())
}

/// The first number in the text. Spaces, non-breaking and thin spaces and apostrophes group
/// thousands; of `.` and `,`, the last one followed by one or two digits is the decimal point.
fn number_of(display: &str) -> Option<f64> {
    let start = display.find(|c: char| c.is_ascii_digit())?;
    let part: String = display[start..]
        .chars()
        .take_while(|c| {
            c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '\u{a0}' | '\u{202f}' | '\'')
        })
        .filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\''))
        .collect();
    let part = part.trim_end_matches(['.', ',']);
    let decimal = part
        .rfind(['.', ','])
        .filter(|&index| (1..=2).contains(&(part.len() - index - 1)));
    let digits: String = match decimal {
        Some(index) => {
            let whole: String = part[..index].chars().filter(char::is_ascii_digit).collect();
            format!("{whole}.{}", &part[index + 1..])
        }
        None => part.chars().filter(char::is_ascii_digit).collect(),
    };
    digits.parse().ok().filter(|value: &f64| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn amount(value: f64, currency: &str) -> Option<Amount> {
        Some(Amount {
            value,
            currency: currency.into(),
        })
    }

    #[test]
    fn the_shapes_platforms_write_are_read() {
        for (display, expected) in [
            ("12\u{a0}345\u{a0}₴", amount(12_345.0, "UAH")),
            ("$5.00", amount(5.0, "USD")),
            ("5,00\u{a0}€", amount(5.0, "EUR")),
            ("CA$10.50", amount(10.5, "CAD")),
            ("1,234.56 USD", amount(1_234.56, "USD")),
            ("1.234,56 €", amount(1_234.56, "EUR")),
            ("UAH 100.00", amount(100.0, "UAH")),
            ("100 bits", amount(100.0, "BITS")),
            ("250 грн", amount(250.0, "UAH")),
            ("1\u{202f}000 zł", amount(1_000.0, "PLN")),
            ("¥500", amount(500.0, "JPY")),
            ("1,000 ₴", amount(1_000.0, "UAH")),
        ] {
            assert_eq!(parse(display), expected, "{display}");
        }
    }

    #[test]
    fn text_without_a_number_or_a_currency_gives_nothing() {
        for display in ["", "€", "100", "Подарунок"] {
            assert_eq!(parse(display), None, "{display}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(3000))]

        #[test]
        fn any_text_gives_a_sum_or_nothing(text in any::<String>(), sum in "[0-9 .,'\u{a0}\u{202f}]{0,400}[₴$€a-zA-Z ]{0,5}") {
            for text in [text, sum] {
                if let Some(found) = parse(&text) {
                    prop_assert!(found.value.is_finite() && found.value >= 0.0);
                }
            }
        }

        #[test]
        fn a_sum_written_the_usual_way_is_read_exactly(whole in 0..10_000_000_u32, part in 0..100_u32) {
            let exact = f64::from(whole) + f64::from(part) / 100.0;
            for text in [
                format!("{whole},{part:02} ₴"),
                format!("UAH {whole}.{part:02}"),
                format!("{} {:03},{part:02} грн", whole / 1000, whole % 1000),
            ] {
                let found = parse(&text).unwrap();
                prop_assert!((found.value - exact).abs() < 0.001, "{} gave {}", text, found.value);
            }
        }
    }
}
