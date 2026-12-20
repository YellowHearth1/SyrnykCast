//! Reads `<meta>` tags from a page of a site the streamer pointed at.
//!
//! The text found here is never inserted as markup: it leaves the server as JSON and browsers show
//! it through `textContent`.

/// Longest character reference looked for, counting `&` and `;`.
const MAX_REFERENCE_BYTES: usize = 12;

/// Attributes of a `<meta>` tag.
type Attributes = Vec<(String, String)>;

/// `content` of the first `<meta>` tag whose attribute has the wanted value.
#[must_use]
pub fn meta_content(page: &str, attribute: &str, wanted: &str) -> Option<String> {
    let mut rest = page;
    while let Some(start) = find_meta(rest) {
        let (attributes, after) = read_attributes(&rest[start + "<meta".len()..])?;
        rest = after;
        let value = |name: &str| {
            attributes
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        if value(attribute) == Some(wanted) {
            return value("content").map(str::to_owned);
        }
    }
    None
}

fn find_meta(page: &str) -> Option<usize> {
    page.match_indices('<').map(|(at, _)| at).find(|at| {
        page.get(at + 1..at + 5)
            .is_some_and(|name| name.eq_ignore_ascii_case("meta"))
            && page[at + 5..].starts_with(|c: char| c.is_ascii_whitespace() || c == '/')
    })
}

/// Reads attributes up to the end of the tag and returns them with the remaining input.
fn read_attributes(source: &str) -> Option<(Attributes, &str)> {
    let mut rest = source;
    let mut attributes = Vec::new();
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('>') {
            return Some((attributes, after));
        }
        if let Some(after) = rest.strip_prefix('/') {
            rest = after;
            continue;
        }
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(rest.len());
        if end == 0 {
            rest = rest.get(1..)?;
            continue;
        }
        let key = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let Some(after_equals) = rest.strip_prefix('=') else {
            attributes.push((key, String::new()));
            continue;
        };
        let (value, after) = read_value(after_equals.trim_start())?;
        attributes.push((key, decode_entities(value)));
        rest = after;
    }
}

fn read_value(source: &str) -> Option<(&str, &str)> {
    for quote in ['"', '\''] {
        if let Some(body) = source.strip_prefix(quote) {
            let end = body.find(quote)?;
            return Some((&body[..end], &body[end + 1..]));
        }
    }
    let end = source
        .find(|c: char| c.is_ascii_whitespace() || c == '>')
        .unwrap_or(source.len());
    Some((&source[..end], &source[end..]))
}

/// Replaces the character references that occur in ordinary pages.
#[must_use]
pub fn decode_entities(source: &str) -> String {
    let mut decoded = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        // Byte search: the window may end inside a multi-byte character.
        let window = &rest.as_bytes()[1..MAX_REFERENCE_BYTES.min(rest.len())];
        let replacement = window
            .iter()
            .position(|byte| *byte == b';')
            .and_then(|end| {
                let character = decode_reference(rest.get(1..=end)?)?;
                Some((character, end + 2))
            });
        if let Some((character, used)) = replacement {
            decoded.push(character);
            rest = &rest[used..];
        } else {
            decoded.push('&');
            rest = &rest[1..];
        }
    }
    decoded.push_str(rest);
    decoded
}

fn decode_reference(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => return None,
    })
}

/// Joins whitespace and removes control characters.
#[must_use]
pub fn clean_text(source: &str) -> String {
    source
        .split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn meta_tags_are_found_in_any_form() {
        let page = r#"<head><META content="Гра &#039;про зорі&#039;" property=og:description />
            <metadata><meta name='description' content="Інше"></head>"#;
        assert_eq!(
            meta_content(page, "property", "og:description").as_deref(),
            Some("Гра 'про зорі'")
        );
        assert_eq!(
            meta_content(page, "name", "description").as_deref(),
            Some("Інше")
        );
        assert_eq!(meta_content(page, "name", "author"), None);
    }

    #[test]
    fn broken_pages_never_panic() {
        for page in [
            "<",
            "<meta",
            "<meta a=\"",
            "<meta =>",
            "<metaé",
            "<meta é=é>",
            "é<",
        ] {
            let _ = meta_content(page, "name", "description");
        }
    }

    #[test]
    fn references_are_decoded_next_to_any_text() {
        assert_eq!(
            decode_entities("a &unknown; b & c &#39;"),
            "a &unknown; b & c '"
        );
        assert_eq!(decode_entities("&amp;ґанок &#x27;їжак"), "&ґанок 'їжак");
        assert_eq!(decode_entities("&#xFFFFFFFF;"), "&#xFFFFFFFF;");
    }
}
