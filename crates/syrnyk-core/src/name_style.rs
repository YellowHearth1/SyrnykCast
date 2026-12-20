//! A subscriber's name style (В-525): a gradient of two to four colour zones
//! over the name, and an optional texture picture laid over it. The site keeps it apart from the
//! plain name colour and shows it only while the person's paid subscription lasts.

use serde::{Deserialize, Serialize};

/// Fewest and most colour zones.
pub const ZONES: std::ops::RangeInclusive<usize> = 2..=4;

/// The style as stored and sent to pages.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NameStyle {
    /// Colours from the start of the name to its end, `#rrggbb`.
    pub zones: Vec<String>,
    /// Hash of a picture laid over the letters, kept among the site's pictures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
}

fn is_colour(text: &str) -> bool {
    text.len() == 7
        && text.starts_with('#')
        && text[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

impl NameStyle {
    /// Two to four plain colours and, if any, a picture hash of the site's own form.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        ZONES.contains(&self.zones.len())
            && self.zones.iter().all(|zone| is_colour(zone))
            && self.texture.as_deref().is_none_or(is_hash)
    }

    /// No style at all: the plain name colour is used.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.zones.is_empty() && self.texture.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(zones: &[&str], texture: Option<&str>) -> NameStyle {
        NameStyle {
            zones: zones.iter().map(|zone| (*zone).to_owned()).collect(),
            texture: texture.map(str::to_owned),
        }
    }

    #[test]
    fn two_to_four_plain_colours_and_a_site_picture() {
        assert!(style(&["#ff0000", "#0000FF"], None).is_valid());
        assert!(
            style(
                &["#ff0000", "#00ff00", "#0000ff", "#ffffff"],
                Some(&"a".repeat(64))
            )
            .is_valid()
        );
        assert!(
            !style(&["#ff0000"], None).is_valid(),
            "one zone is a plain colour"
        );
        assert!(!style(&["#ff0000"; 5], None).is_valid());
        assert!(!style(&["red", "#00ff00"], None).is_valid());
        assert!(!style(&["#ff0000", "#00ff00); background:url(x)"], None).is_valid());
        assert!(!style(&["#ff0000", "#00ff00"], Some("../../secret")).is_valid());
        assert!(NameStyle::default().is_empty());
    }

    #[test]
    fn stored_text_reads_back() {
        let text = r##"{"zones":["#112233","#445566"],"texture":null}"##;
        let read: NameStyle = serde_json::from_str(text).unwrap();
        assert_eq!(read.zones.len(), 2);
        assert!(read.texture.is_none());
    }
}
