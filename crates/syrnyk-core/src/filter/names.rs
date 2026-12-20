//! Whether the bot may write a person's name on another platform (requirement В-692).
//!
//! The bot thanks followers by their full name, but a name built to carry a slur must never be
//! posted by the bot's account: Twitch and YouTube ban accounts that post hateful words, whoever
//! chose them. The check uses a fixed list shipped with the program (`name_rules.toml`), which
//! the streamer cannot switch off, and then the channel's own word rules. Matching folds
//! look-alike letters, digits, invisible characters, separators and repeated letters
//! ([`super::normalize`]) and searches long roots inside run-together names
//! ([`RuleSet::name_hits`]). Only the rule id leaves this module, never the word itself, so logs
//! and the studio can say why a name was hidden without repeating it.

use super::RuleSet;
use crate::chat::Platform;
use crate::relay::sanitize_for_relay;
use serde::Serialize;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

/// The fixed list, compiled once. A unit test proves the embedded file parses, so the empty
/// fallback is never used.
static BUILT_IN: LazyLock<RuleSet> =
    LazyLock::new(|| RuleSet::from_toml(include_str!("name_rules.toml")).unwrap_or_default());

/// Neo-Nazi number codes. Digits run together with letters in names, so they are searched
/// inside the whole name; `88` alone is left out because it is a common year of birth.
const HATE_NUMBERS: [&str; 1] = ["1488"];

/// Rule id reported for [`HATE_NUMBERS`], the same category as the Nazi words in the list.
const HATE_NUMBER_RULE: &str = "nazi";

/// Why a name is not written out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HiddenName {
    /// Nothing readable is left once invisible and control characters are removed.
    Empty,
    /// A word from the fixed list; `rule` is its category, such as `racial`.
    BuiltIn {
        /// Category of the word.
        rule: String,
    },
    /// A word from the channel's own word rules; `rule` is the rule's id.
    Channel {
        /// Id of the channel's rule.
        rule: String,
    },
}

/// The name as the bot may write it on `destination`, or why it may not.
///
/// # Errors
/// Returns [`HiddenName`] when the name is empty or breaks the fixed list or the channel's rules.
pub fn check_name(
    raw: &str,
    destination: Platform,
    channel: &RuleSet,
) -> Result<String, HiddenName> {
    let name = sanitize_for_relay(raw);
    if name.trim().is_empty() {
        return Err(HiddenName::Empty);
    }
    if let Some(rule) = first_hit(&BUILT_IN, &name, destination).or_else(|| hate_number(&name)) {
        return Err(HiddenName::BuiltIn { rule });
    }
    if let Some(rule) = first_hit(channel, &name, destination) {
        return Err(HiddenName::Channel { rule });
    }
    Ok(name)
}

/// The first rule a name breaks on a platform, as a word of its own or inside the name.
fn first_hit(rules: &RuleSet, name: &str, destination: Platform) -> Option<String> {
    rules
        .check(name, destination)
        .hits
        .into_iter()
        .map(|hit| hit.rule_id)
        .next()
        .or_else(|| rules.name_hits(name, destination).into_iter().next())
}

/// Finds a number code even when its digits are full-width or split by separators.
fn hate_number(name: &str) -> Option<String> {
    let digits: String = name
        .nfkc()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '_' | '.' | '·'))
        .collect();
    HATE_NUMBERS
        .iter()
        .any(|code| digits.contains(code))
        .then(|| HATE_NUMBER_RULE.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden(name: &str) -> Option<HiddenName> {
        check_name(name, Platform::Twitch, &RuleSet::default()).err()
    }

    #[test]
    fn the_built_in_list_parses_and_is_not_empty() {
        let rules = RuleSet::from_toml(include_str!("name_rules.toml")).unwrap();
        assert!(rules.rules().len() >= 6);
        assert_eq!(BUILT_IN.rules().len(), rules.rules().len());
    }

    #[test]
    fn disguised_slurs_in_names_are_hidden_without_channel_rules() {
        for name in [
            "nigger",
            "N1gg3r",
            "n.i.g.g.e.r",
            "n i g g e r",
            "n_i_g_g_e_r",
            "n-i-g-g-a",
            "niiiiggggaaaa",
            "nі\u{200B}gger",
            "ｎｉｇｇｅｒ",
            "ⓝⓘⓖⓖⓔⓡ",
            "xX_NiggerSlayer_Xx",
            "нігер_2007",
            "НИГГА",
            "хохол",
            "x0x0l_hunter",
            "SmertXaxlam",
            "khokhly_go_home",
            "StrimerPidaras",
            "p1d0r",
            "п1дор",
            "f4gg0t",
            "fag",
            "tranny",
            "chink",
            "жид",
            "zhidovka",
            "chernozhopy",
            "retarded_gamer",
            "kys",
            "KillYourself",
            "Hitler_fan",
            "h1tl3r",
            "SiegHeil",
            "Gamer1488",
            "gamer_14_88",
            "gamer１４８８",
        ] {
            assert!(
                matches!(hidden(name), Some(HiddenName::BuiltIn { .. })),
                "{name} must be hidden"
            );
        }
    }

    #[test]
    fn the_reason_names_the_category_not_the_word() {
        assert_eq!(
            hidden("N1gg3r"),
            Some(HiddenName::BuiltIn {
                rule: "racial".into()
            })
        );
        assert_eq!(
            hidden("Gamer1488"),
            Some(HiddenName::BuiltIn {
                rule: "nazi".into()
            })
        );
        assert_eq!(hidden("\u{200B}\u{2060} "), Some(HiddenName::Empty));
    }

    #[test]
    fn ordinary_names_are_written_in_full() {
        // The Scunthorpe problem: letters of a slur inside an innocent name.
        for name in [
            "Scunthorpe",
            "Olena",
            "Олена",
            "GoldenFox7",
            "NightOwl",
            "Nigel_88",
            "Nigeria_fan",
            "Moskalenko",
            "Хачатурян",
            "Жидачів_UA",
            "Zidane",
            "Raccoon_King",
            "SpicyNoodle",
            "Duke_Nukem",
            "Son_of_Odin",
            "Сонечко",
            "Книголюб",
            "Kniga_reader",
            "Spiderman",
            "Pedersen",
            "Педикюр_студія",
            "Фаготист",
            "Hancock",
            "Snickers",
            "cirno_touhou",
            "Gamer1999",
            "Player_2008",
            "Retardant_Lab",
            "хохолок",
            "Kazakh_Steppe",
            "Montenegro_Ivan",
            "Negroni",
            "СонячнийПромінь",
            "Nazim",
            "Bandera_UA",
        ] {
            assert_eq!(
                check_name(name, Platform::Twitch, &RuleSet::default()).as_deref(),
                Ok(name),
                "{name} is an ordinary name"
            );
        }
    }

    #[test]
    fn the_channel_rules_are_checked_too() {
        let channel = RuleSet::default_rules().unwrap();
        assert_eq!(
            check_name("moskal_watcher", Platform::Twitch, &channel),
            Err(HiddenName::Channel {
                rule: "national-mild".into()
            })
        );
        assert_eq!(
            check_name("moskal_watcher", Platform::YouTube, &channel).as_deref(),
            Ok("moskal_watcher"),
            "allowed on YouTube by the owner's rules"
        );
        // The starter list once had the root `нігг*`, which folds to `nig` and caught «night».
        for name in ["NightOwl", "Nigel", "night_rider", "Ніггер_не_пройде"] {
            let verdict = check_name(name, Platform::Twitch, &channel);
            assert_eq!(
                verdict.is_ok(),
                name != "Ніггер_не_пройде",
                "{name}: {verdict:?}"
            );
        }
    }
}
