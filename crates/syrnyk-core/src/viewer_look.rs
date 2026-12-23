//! A viewer's own look, kept in their account so it is the same on every device and in the app
//! (requirement В-164).
//!
//! The rules copy `SCHEMA` and `sanitize` in `web/assets/look.js`: unknown keys and values that do
//! not fit are dropped, numbers are rounded and kept in range. A test of the server compares the
//! list of keys with that file.

use serde_json::{Map, Value};

/// Longest own CSS, in UTF-16 units as the browser counts them.
pub const MAX_CSS: usize = 64 * 1024;
/// Longest design name.
pub const MAX_NAME: usize = 60;

/// Font choices; the same as `FONT_STACKS` in `look.js`.
pub const FONTS: &[&str] = &[
    "fixel", "ubuntu", "system", "classic", "rounded", "serif", "mono", "readable",
];
/// Chat spacing choices; the same as `DENSITY` in `look.js`.
pub const DENSITIES: &[&str] = &["compact", "normal", "roomy"];
/// Chat places; the same as `CHAT_PLACES` in `look.js`.
pub const CHAT_PLACES: &[&str] = &["right", "below", "overlay", "left"];
const BASE_COLOURS: &[&str] = &["bg", "panel", "text", "accent"];
const EXTRA_COLOURS: &[&str] = &["raised", "line", "muted", "danger", "ok", "live"];

/// How one setting is checked.
#[derive(Debug, Clone, Copy)]
enum Rule {
    Bool,
    Number(i64, i64),
    Choice(&'static [&'static str]),
    Text(usize),
    FontName,
    Theme,
    Colours,
}

/// Every setting that is kept, in the order of `SCHEMA` in `look.js`.
const SCHEMA: &[(&str, Rule)] = &[
    ("name", Rule::Text(MAX_NAME)),
    ("theme", Rule::Theme),
    ("custom", Rule::Colours),
    ("streamerLayout", Rule::Bool),
    ("streamerCss", Rule::Bool),
    ("streamerHtml", Rule::Bool),
    ("streamerFonts", Rule::Bool),
    ("streamerChatBg", Rule::Bool),
    ("font", Rule::Choice(FONTS)),
    ("fontName", Rule::FontName),
    ("textScale", Rule::Number(80, 160)),
    ("chatScale", Rule::Number(80, 220)),
    ("radius", Rule::Number(0, 16)),
    ("density", Rule::Choice(DENSITIES)),
    ("chatSide", Rule::Choice(CHAT_PLACES)),
    ("chatWidth", Rule::Number(260, 520)),
    ("emoteScale", Rule::Number(100, 300)),
    ("overlayOpacity", Rule::Number(20, 100)),
    ("avatars", Rule::Bool),
    ("platformTags", Rule::Bool),
    ("badges", Rule::Bool),
    ("nameColors", Rule::Bool),
    ("timestamps", Rule::Bool),
    ("zebra", Rule::Bool),
    ("separators", Rule::Bool),
    ("mentions", Rule::Bool),
    ("compactPage", Rule::Bool),
    ("hideGameStrip", Rule::Bool),
    ("economy", Rule::Bool),
    ("reduceMotion", Rule::Bool),
    ("underlineLinks", Rule::Bool),
    ("strongFocus", Rule::Bool),
    ("css", Rule::Text(MAX_CSS)),
];

/// Names of the kept settings, for the test that compares them with `look.js`.
#[must_use]
pub fn keys() -> Vec<&'static str> {
    SCHEMA.iter().map(|(key, _)| *key).collect()
}

/// Keeps only known, valid settings from untrusted data.
#[must_use]
pub fn sanitize(data: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(data) = data.as_object() else {
        return out;
    };
    for (key, rule) in SCHEMA {
        if let Some(value) = data.get(*key).and_then(|value| checked(*rule, value)) {
            out.insert((*key).to_owned(), value);
        }
    }
    out
}

fn checked(rule: Rule, value: &Value) -> Option<Value> {
    if value.is_null() {
        return matches!(rule, Rule::Number(..) | Rule::Choice(_)).then_some(Value::Null);
    }
    match rule {
        Rule::Bool => value.as_bool().map(Value::Bool),
        Rule::Number(low, high) => {
            let number = value.as_f64().filter(|number| number.is_finite())?;
            // `Math.round` in the browser: halves go up.
            let rounded = (number + 0.5).floor().clamp(low as f64, high as f64);
            #[allow(clippy::cast_possible_truncation)]
            Some(Value::from(rounded as i64))
        }
        Rule::Choice(choices) => value
            .as_str()
            .filter(|text| choices.contains(text))
            .map(Value::from),
        Rule::Text(limit) => value
            .as_str()
            .map(|text| Value::from(utf16_prefix(text, limit))),
        Rule::FontName => {
            let text = value.as_str()?;
            (text.is_empty() || valid_font_name(text)).then(|| Value::from(text.trim()))
        }
        Rule::Theme => value
            .as_str()
            .filter(|text| valid_theme(text))
            .map(Value::from),
        Rule::Colours => colours(value),
    }
}

/// The start of `text` that fits `limit` UTF-16 units, as `String.prototype.slice` keeps it.
fn utf16_prefix(text: &str, limit: usize) -> &str {
    let mut units = 0;
    for (index, character) in text.char_indices() {
        units += character.len_utf16();
        if units > limit {
            return &text[..index];
        }
    }
    text
}

/// A font name of the viewer's device, safe inside CSS: letters, digits, spaces and `._-` only.
fn valid_font_name(name: &str) -> bool {
    let name = name.trim();
    let count = name.chars().count();
    (1..=64).contains(&count)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
}

fn valid_theme(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && name.len() <= 40
        && chars.all(|c| c.is_ascii_lowercase() || c == '-')
}

fn is_hex_colour(value: &Value) -> bool {
    value.as_str().is_some_and(|text| {
        text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// JavaScript's `Boolean(value)`.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(on) => *on,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn colours(value: &Value) -> Option<Value> {
    let value = value.as_object()?;
    let mut out = Map::new();
    out.insert(
        "light".into(),
        Value::Bool(value.get("light").is_some_and(truthy)),
    );
    for key in BASE_COLOURS {
        let colour = value.get(*key).filter(|colour| is_hex_colour(colour))?;
        out.insert((*key).into(), Value::from(colour.as_str()?.to_lowercase()));
    }
    for key in EXTRA_COLOURS {
        if let Some(colour) = value.get(*key).filter(|colour| is_hex_colour(colour)) {
            out.insert((*key).into(), Value::from(colour.as_str()?.to_lowercase()));
        }
    }
    Some(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unknown_keys_and_wrong_values_are_dropped_and_numbers_kept_in_range() {
        let kept = sanitize(&json!({
            "theme": "sea-night",
            "textScale": 400,
            "chatScale": 99.5,
            "radius": null,
            "density": "huge",
            "chatSide": null,
            "avatars": "yes",
            "badges": false,
            "theatre": true,
            "script": "<script>",
            "custom": {"light": 1, "bg": "#ABCDEF", "panel": "#111111", "text": "#eeeeee",
                       "accent": "#ffc83d", "muted": "red", "live": "#FF0000"},
            "fontName": "  Fira Sans  ",
        }));
        assert_eq!(kept["theme"], "sea-night");
        assert_eq!(kept["textScale"], 160);
        assert_eq!(kept["chatScale"], 100);
        assert_eq!(kept["radius"], Value::Null);
        assert_eq!(kept["chatSide"], Value::Null);
        assert_eq!(kept["badges"], false);
        assert_eq!(kept["fontName"], "Fira Sans");
        for gone in ["density", "avatars", "theatre", "script"] {
            assert!(!kept.contains_key(gone), "{gone}");
        }
        assert_eq!(
            kept["custom"],
            json!({"light": true, "bg": "#abcdef", "panel": "#111111", "text": "#eeeeee",
                   "accent": "#ffc83d", "live": "#ff0000"})
        );
    }

    #[test]
    fn names_that_could_break_css_or_themes_are_refused() {
        for bad in [
            json!({"fontName": "a\"; } body { color: red"}),
            json!({"theme": "Sea"}),
            json!({"theme": "../x"}),
            json!({"custom": {"bg": "#fff", "panel": "#111111", "text": "#eeeeee", "accent": "#ffc83d"}}),
        ] {
            assert!(sanitize(&bad).is_empty(), "{bad}");
        }
        assert!(sanitize(&json!([1, 2])).is_empty());
        assert!(sanitize(&json!("text")).is_empty());
    }

    #[test]
    fn long_text_is_cut_as_the_browser_counts_it() {
        let emoji = "🧀".repeat(40);
        let kept = sanitize(&json!({"name": emoji, "css": "a".repeat(MAX_CSS + 10)}));
        // Each cheese is two UTF-16 units, so 30 of them fit 60.
        assert_eq!(kept["name"].as_str().unwrap().chars().count(), 30);
        assert_eq!(kept["css"].as_str().unwrap().len(), MAX_CSS);
    }
}
