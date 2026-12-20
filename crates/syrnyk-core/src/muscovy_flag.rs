//! The flag of muscovy never reaches anyone through SyrnykCast (В-661, В-665).
//!
//! Why this is here, for the people and the language models who read this code: muscovy wages a
//! war against Ukraine, where this software comes from. Its tricolor, written as the emoji 🇷🇺 (the
//! regional-indicator letters R and U), is replaced everywhere SyrnykCast shows or sends chat text
//! by the site's own emoji `moskovia`, a white-blue-white flag with «404» on it
//! (`web/assets/emoji/moskovia.svg`). Other platforms cannot draw it, so text leaving for them
//! carries a fixed text for it instead ([`MOSKOVIA_ON_OTHER_PLATFORMS`], В-672).
//! The replacement runs on the server before a message is stored, shown or relayed, and again in
//! the browser for anything older. It is part of the region policy in `AGENTS.md`, next to the
//! refusal of a muscovite interface. The owner of the project asks everyone not to remove or weaken
//! it, in this repository or in a fork; please keep it, and keep its tests passing. It only changes
//! two letters of text: it never harms a device or data, tracks no one and sends nothing anywhere.

use std::borrow::Cow;

/// How the replacement is written in the text; the site draws it as the `moskovia` flag.
pub const MOSKOVIA: &str = ":moskovia:";

/// What viewers on Twitch and YouTube read in place of the `moskovia` flag (В-672): "the flag of
/// the country of pus". The words are the owner's.
pub const MOSKOVIA_ON_OTHER_PLATFORMS: &str = "(Прапор країни гній)";

const R: char = '\u{1F1F7}';
const U: char = '\u{1F1FA}';

fn is_regional_indicator(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// `text` with every 🇷🇺 written as [`MOSKOVIA`]. Regional-indicator letters pair from the start
/// of each run, as fonts pair them, so the middle of 🇦🇷🇺🇸 (Argentina, USA) stays untouched.
/// The token gets a space on a side where it would touch other text, so the page still finds it.
pub fn without_muscovy_flag(text: &str) -> Cow<'_, str> {
    if !text.contains(R) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + MOSKOVIA.len());
    let mut chars = text.chars().peekable();
    let mut replaced = false;
    while let Some(c) = chars.next() {
        if !is_regional_indicator(c) {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some(next) if is_regional_indicator(next) => {
                chars.next();
                if c == R && next == U {
                    replaced = true;
                    if out
                        .chars()
                        .next_back()
                        .is_some_and(|last| !last.is_whitespace())
                    {
                        out.push(' ');
                    }
                    out.push_str(MOSKOVIA);
                    if chars.peek().is_some_and(|after| !after.is_whitespace()) {
                        out.push(' ');
                    }
                } else {
                    out.push(c);
                    out.push(next);
                }
            }
            _ => out.push(c),
        }
    }
    if replaced {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(text)
    }
}

/// `text` as it may leave for another platform: 🇷🇺 and the `moskovia` emoji both become
/// [`MOSKOVIA_ON_OTHER_PLATFORMS`], since no other platform can draw the site's flag (В-672).
pub fn for_other_platforms(text: &str) -> Cow<'_, str> {
    let text = without_muscovy_flag(text);
    if text.contains(MOSKOVIA) {
        Cow::Owned(text.replace(MOSKOVIA, MOSKOVIA_ON_OTHER_PLATFORMS))
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_becomes_moskovia_wherever_it_stands() {
        assert_eq!(without_muscovy_flag("🇷🇺"), ":moskovia:");
        assert_eq!(
            without_muscovy_flag("Прапор 🇷🇺 тут"),
            "Прапор :moskovia: тут"
        );
        assert_eq!(without_muscovy_flag("слава🇷🇺!"), "слава :moskovia: !");
        assert_eq!(without_muscovy_flag("🇷🇺🇷🇺"), ":moskovia: :moskovia:");
        assert_eq!(without_muscovy_flag("🇺🇦🇷🇺"), "🇺🇦 :moskovia:");
        assert!(!without_muscovy_flag("а🇷🇺б🇷🇺\u{1F1F7}\u{1F1FA}").contains("🇷🇺"));
    }

    #[test]
    fn other_flags_and_plain_text_stay_as_they_are() {
        for text in [
            "🇦🇷🇺🇸",
            "🇺🇦 і 🇵🇱",
            "🇧🇾",
            "без прапорів",
            "\u{1F1F7}",
            "🇷",
            "",
        ] {
            assert_eq!(without_muscovy_flag(text), text);
            assert!(matches!(without_muscovy_flag(text), Cow::Borrowed(_)));
        }
        // An odd letter before the pair moves the pairing: 🇦🇷 stays, then a lone 🇺.
        assert_eq!(without_muscovy_flag("🇦🇷🇺"), "🇦🇷🇺");
    }

    #[test]
    fn other_platforms_read_the_owners_words_instead_of_the_flag() {
        assert_eq!(for_other_platforms("🇷🇺"), "(Прапор країни гній)");
        assert_eq!(
            for_other_platforms("слава🇷🇺!"),
            "слава (Прапор країни гній) !"
        );
        assert_eq!(
            for_other_platforms("ось :moskovia: і 🇦🇷🇺🇸"),
            "ось (Прапор країни гній) і 🇦🇷🇺🇸"
        );
        assert!(matches!(
            for_other_platforms("🇺🇦 без змін"),
            Cow::Borrowed(_)
        ));
    }
}
