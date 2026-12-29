//! QR codes the pages draw (В-580): the authenticator address of the owner's second factor, and
//! the public codes for the stream screen — the site itself and the channel's Donatello page. The
//! server only computes which squares are dark; `web/assets/qr-draw.js` draws them.

use crate::app::App;
use qrcode::{Color, QrCode};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

/// Codes of public addresses kept in memory: the site, Donatello, the envelope and the ones they
/// replaced since the start.
const KEPT_CODES: usize = 16;

/// The dark and light squares of the code for `text`, row by row, as `{ size, bits }` with `1` for
/// dark; `None` when the text is too long for a QR code.
#[must_use]
pub fn code(text: &str) -> Option<Value> {
    let code = QrCode::new(text.as_bytes()).ok()?;
    let bits: String = code
        .to_colors()
        .iter()
        .map(|color| if *color == Color::Dark { '1' } else { '0' })
        .collect();
    Some(json!({ "size": code.width(), "bits": bits }))
}

/// [`code`] for a public address, computed once: finding the best mask takes about a millisecond, and
/// every visitor's page asks for the same few codes. Never for a secret, which must not stay in memory.
pub(crate) fn public_code(url: &str) -> Option<Value> {
    static KEPT: LazyLock<Mutex<HashMap<String, Option<Value>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = kept.get(url) {
        return known.clone();
    }
    let value = code(url);
    if kept.len() >= KEPT_CODES {
        kept.clear();
    }
    kept.insert(url.to_owned(), value.clone());
    value
}

/// A code with its address and the short text printed under it: the address without `https://`.
pub(crate) fn labelled(url: &str) -> Option<Value> {
    let mut value = public_code(url)?;
    let label = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    value["url"] = json!(url);
    value["label"] = json!(label);
    Some(value)
}

/// The public codes: the site, and the Donatello page while Donatello is connected. Both
/// addresses are public already: the site's own and the page under the «Підтримати» button.
#[must_use]
pub fn public_codes(app: &App) -> Value {
    json!({
        "site": labelled(app.config.base_url.as_str()),
        "donatello": crate::donatello::page_url(app).and_then(|url| labelled(&url)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_has_a_square_of_bits() {
        let value = code("https://syrnyk.example/").unwrap();
        let size = value["size"].as_u64().unwrap();
        let bits = value["bits"].as_str().unwrap();
        assert!(size >= 21, "version 1 or more");
        assert_eq!(bits.len() as u64, size * size);
        assert!(bits.chars().all(|bit| bit == '0' || bit == '1'));
        // The finder pattern in the top left corner: a dark top row of seven squares.
        assert!(bits.starts_with("1111111"));
    }

    #[test]
    fn the_label_is_the_address_without_its_scheme() {
        let value = labelled("https://donatello.to/syrnyk").unwrap();
        assert_eq!(value["label"], "donatello.to/syrnyk");
        assert_eq!(value["url"], "https://donatello.to/syrnyk");
        assert_eq!(
            labelled("https://syrnyk.example/").unwrap()["label"],
            "syrnyk.example"
        );
    }

    #[test]
    fn text_too_long_for_a_code_gives_none() {
        assert!(code(&"a".repeat(8000)).is_none());
    }

    #[test]
    fn a_kept_code_is_the_code_of_its_own_address() {
        // More addresses than are kept, twice over, so some come from memory and some are new.
        for _ in 0..2 {
            for number in 0..KEPT_CODES + 3 {
                let url = format!("https://syrnyk.example/{number}");
                assert_eq!(public_code(&url), code(&url), "{url}");
                assert_eq!(public_code(&url), code(&url), "{url} again");
            }
        }
        assert!(public_code(&"b".repeat(8000)).is_none());
    }
}
