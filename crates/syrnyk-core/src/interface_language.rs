//! Decides whether a browser, a system or an app is set to a muscovite interface (В-648…В-650).
//!
//! muscovy is waging a war against Ukraine, and SyrnykCast serves no muscovite interface: a request
//! whose language list names muscovite in any form is refused. The rule looks only at the language
//! tags the browser or the system announces, never at a person, an address or a message.
//!
//! Belarusian must never be taken for muscovite: `be`, `be-BY`, `be-tarask` and `be-Latn` pass,
//! while `ru-BY` (muscovite as used in Belarus) is refused. Only the primary subtag decides.

/// The primary language subtag of muscovite (BCP 47; ISO 639-1).
const RUSSIAN: &str = "ru";

/// Whether one language tag is muscovite: `ru`, `ru-RU`, `ru-UA`, `ru_RU.UTF-8`, `RU` and the like.
///
/// Accepts both BCP 47 tags (`ru-RU`, browsers) and POSIX locale names (`ru_RU.UTF-8@euro`,
/// Linux). `rue` (Rusyn) and every other language pass.
pub fn is_russian_tag(tag: &str) -> bool {
    tag.trim()
        .split(['-', '_', '.', '@'])
        .next()
        .is_some_and(|primary| primary.eq_ignore_ascii_case(RUSSIAN))
}

/// Whether any tag of a list is muscovite, as with `navigator.languages` or a system's `LANGUAGE`.
pub fn any_russian<'a>(tags: impl IntoIterator<Item = &'a str>) -> bool {
    tags.into_iter().any(is_russian_tag)
}

/// Whether an `Accept-Language` header names muscovite in any form.
///
/// Every entry counts, not only the first: `uk, ru;q=0.5` is refused. An entry with `q=0` means
/// "not acceptable" (RFC 9110, section 12.4.2), so `uk, ru;q=0` passes. An empty or malformed
/// header passes.
pub fn accept_language_is_russian(header: &str) -> bool {
    header.split(',').any(|entry| {
        let mut parts = entry.split(';');
        let tag = parts.next().unwrap_or_default();
        is_russian_tag(tag) && !parts.any(is_zero_weight)
    })
}

/// Whether a parameter of an `Accept-Language` entry is `q=0` (`q=0`, `q=0.0`, `q=0.000`).
fn is_zero_weight(parameter: &str) -> bool {
    let Some((name, value)) = parameter.split_once('=') else {
        return false;
    };
    name.trim().eq_ignore_ascii_case("q")
        && value
            .trim()
            .parse::<f32>()
            .is_ok_and(|weight| weight <= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_tags_in_any_form_are_russian() {
        for tag in [
            "ru",
            "RU",
            "ru-RU",
            "ru-UA",
            "ru-BY",
            "ru-KZ",
            "ru_RU",
            "ru_RU.UTF-8",
            "ru_UA.utf8@euro",
            " ru-ru ",
        ] {
            assert!(is_russian_tag(tag), "{tag} must be muscovite");
        }
    }

    #[test]
    fn belarusian_ukrainian_and_others_are_not_russian() {
        for tag in [
            "be",
            "be-BY",
            "be-tarask",
            "be-Latn",
            "be_BY.UTF-8",
            "be_BY@latin",
            "uk",
            "uk-UA",
            "uk_UA.UTF-8",
            "en",
            "en-US",
            "pl",
            "rue",
            "rue-UA",
            "",
            "*",
            "C",
            "POSIX",
        ] {
            assert!(!is_russian_tag(tag), "{tag} must not be muscovite");
        }
    }

    #[test]
    fn a_list_is_russian_when_any_tag_is() {
        assert!(any_russian(["uk-UA", "en-US", "ru"]));
        assert!(any_russian(["ru-BY"]));
        assert!(!any_russian(["be-BY", "uk", "en"]));
        assert!(!any_russian([]));
    }

    #[test]
    fn accept_language_refuses_russian_anywhere_in_the_list() {
        for header in [
            "ru-RU",
            "ru",
            "ru-BY",
            "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7",
            "uk-UA,uk;q=0.9,ru;q=0.8",
            "en-US, ru;q=0.1",
            "be-BY,ru-RU;q=0.5",
            "RU-ru",
        ] {
            assert!(
                accept_language_is_russian(header),
                "{header} must be refused"
            );
        }
    }

    #[test]
    fn accept_language_passes_belarusian_ukrainian_and_the_rest() {
        for header in [
            "",
            "be-BY",
            "be",
            "be-tarask,be;q=0.9",
            "be-Latn",
            "uk-UA,uk;q=0.9,en-US;q=0.8,en;q=0.7",
            "uk",
            "en",
            "en-US,en;q=0.5",
            "pl-PL,pl;q=0.9",
            "*",
            "rue-UA",
            ";;;,,,",
        ] {
            assert!(!accept_language_is_russian(header), "{header} must pass");
        }
    }

    #[test]
    fn russian_marked_not_acceptable_passes() {
        assert!(!accept_language_is_russian("uk, ru;q=0"));
        assert!(!accept_language_is_russian("uk, ru;q=0.000"));
        assert!(!accept_language_is_russian("uk, ru; Q = 0.0"));
        assert!(accept_language_is_russian("uk, ru;q=0.001"));
        assert!(accept_language_is_russian("uk, ru;q=abc"));
    }
}
