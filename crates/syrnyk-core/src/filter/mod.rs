//! Word filter with separate rules for every platform.
//!
//! The same message may be fine on the streamer's own site, masked on Twitch and dropped on
//! YouTube. Rules are data: the owner edits them, and [`RuleSet::default_rules`] is only a start.

pub mod names;
pub mod normalize;

use crate::chat::Platform;
use normalize::{Token, skeleton, tokenize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

/// Rules shipped with the program.
const DEFAULT_RULES: &str = include_str!("default_rules.toml");

/// What happens when a rule matches, ordered from mildest to strongest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum WordAction {
    /// The word is fine here.
    #[default]
    Allow,
    /// Keep the first and last letter: `к***п`.
    MaskEdges,
    /// Replace every letter: `*****`.
    MaskAll,
    /// Do not show or relay the message.
    Drop,
    /// Remove the message on the site where it was written.
    Delete,
    /// Remove it and mute the author for this many seconds.
    Timeout {
        /// Mute length.
        seconds: u32,
    },
    /// Remove it and ban the author.
    Ban,
}

/// One entry of the word list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordRule {
    /// Stable identifier.
    pub id: String,
    /// Words; `*` at the start or end matches any ending or beginning.
    pub patterns: Vec<String>,
    /// Exact spellings that stay allowed, such as surnames and place names.
    #[serde(default)]
    pub exceptions: Vec<String>,
    /// Action on Twitch.
    #[serde(default)]
    pub twitch: WordAction,
    /// Action on YouTube.
    #[serde(default)]
    pub youtube: WordAction,
    /// Action on the streamer's own site.
    #[serde(default)]
    pub syrnykcast: WordAction,
}

impl WordRule {
    /// The action this rule asks for on a platform.
    #[must_use]
    pub const fn action_for(&self, platform: Platform) -> WordAction {
        match platform {
            Platform::Twitch => self.twitch,
            Platform::YouTube => self.youtube,
            Platform::SyrnykCast => self.syrnykcast,
        }
    }
}

/// Why a rule list could not be loaded.
#[derive(Debug, Error)]
pub enum RuleError {
    /// The TOML text is invalid.
    #[error("invalid word rules: {0}")]
    Parse(#[from] toml::de::Error),
    /// A pattern contains nothing that can be matched.
    #[error("rule {0} has an empty pattern")]
    EmptyPattern(String),
}

#[derive(Deserialize)]
struct RuleFile {
    rule: Vec<WordRule>,
}

/// One matched word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Rule that matched.
    pub rule_id: String,
    /// Action for the platform that was checked.
    pub action: WordAction,
    /// Byte offset of the word.
    pub start: usize,
    /// Byte offset just past the word.
    pub end: usize,
}

/// Result of checking a message for one platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// Strongest action among all matches.
    pub action: WordAction,
    /// Text with masked words replaced.
    pub text: String,
    /// Every word that matched a rule with an action other than allow.
    pub hits: Vec<Hit>,
}

/// A compiled rule list.
#[derive(Debug, Clone, Default)]
pub struct RuleSet {
    rules: Vec<WordRule>,
    exact: HashMap<String, Vec<usize>>,
    prefixes: HashMap<String, Vec<usize>>,
    suffixes: HashMap<String, Vec<usize>>,
    fragments: Vec<(String, usize)>,
}

impl RuleSet {
    /// Compiles rules.
    ///
    /// # Errors
    /// Returns [`RuleError::EmptyPattern`] when a pattern has no letters or digits.
    pub fn new(rules: Vec<WordRule>) -> Result<Self, RuleError> {
        let mut set = Self {
            rules,
            ..Self::default()
        };
        for index in 0..set.rules.len() {
            let patterns = set.rules[index].patterns.clone();
            for pattern in patterns {
                set.add_pattern(index, &pattern)?;
            }
        }
        Ok(set)
    }

    fn add_pattern(&mut self, index: usize, pattern: &str) -> Result<(), RuleError> {
        let key = skeleton(pattern);
        if key.is_empty() {
            return Err(RuleError::EmptyPattern(self.rules[index].id.clone()));
        }
        match (pattern.starts_with('*'), pattern.ends_with('*')) {
            (true, true) => self.fragments.push((key, index)),
            (false, true) => self.prefixes.entry(key).or_default().push(index),
            (true, false) => self.suffixes.entry(key).or_default().push(index),
            (false, false) => self.exact.entry(key).or_default().push(index),
        }
        Ok(())
    }

    /// Parses rules from TOML with `[[rule]]` tables.
    ///
    /// # Errors
    /// Returns [`RuleError`] when the text or a pattern is invalid.
    pub fn from_toml(text: &str) -> Result<Self, RuleError> {
        let file: RuleFile = toml::from_str(text)?;
        Self::new(file.rule)
    }

    /// The list shipped with the program.
    ///
    /// # Errors
    /// Returns [`RuleError`] if the embedded list is broken, which a unit test rules out.
    pub fn default_rules() -> Result<Self, RuleError> {
        Self::from_toml(DEFAULT_RULES)
    }

    /// Rules in their original form, for the settings page.
    #[must_use]
    pub fn rules(&self) -> &[WordRule] {
        &self.rules
    }

    fn matching_rules(&self, token: &Token) -> Vec<usize> {
        let word = token.skeleton.as_str();
        let mut found: Vec<usize> = self.exact.get(word).cloned().unwrap_or_default();
        // Every split point is a character boundary, so both halves are valid slices.
        for position in word.char_indices().map(|(at, _)| at).chain([word.len()]) {
            if let Some(rules) = self.prefixes.get(&word[..position]) {
                found.extend(rules);
            }
            if let Some(rules) = self.suffixes.get(&word[position..]) {
                found.extend(rules);
            }
        }
        found.extend(
            self.fragments
                .iter()
                .filter(|(key, _)| word.contains(key))
                .map(|(_, i)| *i),
        );
        found.sort_unstable();
        found.dedup();
        found.retain(|&index| !is_exception(&self.rules[index], &token.lowered));
        found
    }

    /// Rules a display name breaks on one platform, including words run together with others.
    ///
    /// Names have no spaces: `strimerpidaras` or `smertxaxlam` hide a slur inside one word, so
    /// every `*` root of [`MIN_NAME_FRAGMENT_CHARS`] or more is also searched inside the whole name.
    /// Shorter roots (`хач`, `fag`) sit inside innocent names too often and still must stand as
    /// words of their own. A wrongly refused name only means the bot says «глядач» instead.
    #[must_use]
    pub fn name_hits(&self, name: &str, platform: Platform) -> Vec<String> {
        let tokens = tokenize(name);
        let mut found: Vec<usize> = tokens
            .iter()
            .flat_map(|token| self.matching_rules(token))
            .collect();
        let joined: String = tokens.iter().map(|token| token.skeleton.as_str()).collect();
        let lowered: String = tokens.iter().map(|token| token.lowered.as_str()).collect();
        // Only roots written with `*` are searched inside a name: exact words such as `жида`
        // are whole words on purpose, because their root is short.
        let keys = self
            .prefixes
            .iter()
            .chain(&self.suffixes)
            .map(|(key, rules)| (key.as_str(), rules.as_slice()))
            .chain(
                self.fragments
                    .iter()
                    .map(|(key, index)| (key.as_str(), std::slice::from_ref(index))),
            );
        for (key, rules) in keys {
            if key.chars().count() >= MIN_NAME_FRAGMENT_CHARS && joined.contains(key) {
                found.extend(
                    rules
                        .iter()
                        .copied()
                        .filter(|&index| !contains_exception(&self.rules[index], &lowered)),
                );
            }
        }
        found.sort_unstable();
        found.dedup();
        found
            .into_iter()
            .filter(|&index| self.rules[index].action_for(platform) != WordAction::Allow)
            .map(|index| self.rules[index].id.clone())
            .collect()
    }

    /// Checks a text for one platform and masks what the rules ask to mask.
    #[must_use]
    pub fn check(&self, text: &str, platform: Platform) -> Verdict {
        let mut hits = Vec::new();
        for token in tokenize(text) {
            for index in self.matching_rules(&token) {
                let rule = &self.rules[index];
                let action = rule.action_for(platform);
                if action != WordAction::Allow {
                    hits.push(Hit {
                        rule_id: rule.id.clone(),
                        action,
                        start: token.start,
                        end: token.end,
                    });
                }
            }
        }
        let action = hits.iter().map(|hit| hit.action).max().unwrap_or_default();
        Verdict {
            action,
            text: apply_masks(text, &hits),
            hits,
        }
    }
}

/// Shortest folded root searched inside a run-together name.
pub const MIN_NAME_FRAGMENT_CHARS: usize = 4;

/// True when a name contains one of the rule's exceptions, such as `москаленко`.
fn contains_exception(rule: &WordRule, lowered: &str) -> bool {
    rule.exceptions.iter().any(|exception| {
        let exception = exception.to_lowercase();
        let stem = exception.trim_end_matches('*');
        !stem.is_empty() && lowered.contains(stem)
    })
}

/// Exceptions compare the real spelling, so `нігерії` stays allowed while `нігери` does not,
/// even though both fold to the same skeleton.
fn is_exception(rule: &WordRule, lowered: &str) -> bool {
    rule.exceptions.iter().any(|exception| {
        let exception = exception.to_lowercase();
        exception
            .strip_suffix('*')
            .map_or(lowered == exception, |prefix| lowered.starts_with(prefix))
    })
}

fn mask_word(word: &str, action: WordAction) -> String {
    let letters: Vec<char> = word.chars().collect();
    match action {
        WordAction::MaskEdges if letters.len() > 3 => {
            let middle = "*".repeat(letters.len() - 2);
            format!("{}{middle}{}", letters[0], letters[letters.len() - 1])
        }
        WordAction::MaskEdges if letters.len() > 1 => {
            format!("{}{}", letters[0], "*".repeat(letters.len() - 1))
        }
        _ => "*".repeat(letters.len()),
    }
}

fn apply_masks(text: &str, hits: &[Hit]) -> String {
    let mut spans: Vec<&Hit> = hits
        .iter()
        .filter(|hit| hit.action != WordAction::Allow)
        .collect();
    // Wider spans win, so a spaced-out word is covered as one piece.
    spans.sort_by_key(|hit| {
        (
            hit.start,
            std::cmp::Reverse(hit.end),
            std::cmp::Reverse(hit.action),
        )
    });
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for hit in spans {
        if hit.start < cursor {
            continue;
        }
        out.push_str(&text[cursor..hit.start]);
        out.push_str(&mask_word(&text[hit.start..hit.end], hit.action));
        cursor = hit.end;
    }
    out.push_str(&text[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn rules() -> RuleSet {
        RuleSet::default_rules().unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn owner_examples_are_masked_only_on_twitch() {
        let set = rules();
        for word in ["москаль", "кацап"] {
            let twitch = set.check(word, Platform::Twitch);
            assert_eq!(twitch.action, WordAction::MaskEdges, "{word}");
            assert!(twitch.text.contains('*'), "{word}");
            assert!(!twitch.text.contains(word));
            assert_eq!(set.check(word, Platform::YouTube).action, WordAction::Allow);
            assert_eq!(
                set.check(word, Platform::SyrnykCast).action,
                WordAction::Allow
            );
        }
        assert_eq!(set.check("кацап", Platform::Twitch).text, "к***п");
    }

    #[test]
    fn slurs_and_urging_self_harm_are_deleted_on_every_platform() {
        // Twitch and YouTube forbid both in chat (docs/PLATFORM_RULES.md), so masking is not
        // enough: the message goes and the streamer decides about the author.
        let set = rules();
        for word in [
            "хохол",
            "нігер",
            "підар",
            "хохли",
            "нігери",
            "підарас",
            "retard",
            "kys",
            "вбийся",
            "повісься",
        ] {
            for platform in Platform::ALL {
                let verdict = set.check(&format!("ось {word} тут"), platform);
                assert_eq!(verdict.action, WordAction::Delete, "{word} on {platform:?}");
            }
        }
        for text in [
            "kyiv kyivstar keys",
            "вбивця в грі",
            "повісь картину",
            "Хохолок",
        ] {
            assert_eq!(
                set.check(text, Platform::Twitch).action,
                WordAction::Allow,
                "{text}"
            );
        }
    }

    #[test]
    fn disguised_spellings_are_caught() {
        let set = rules();
        for text in [
            "х0х0л",
            "xoxol",
            "к а ц а п",
            "к.а.ц.а.п",
            "КАЦААААП",
            "кa\u{200D}цaп",
            "n1gger",
            "p1dor",
        ] {
            let verdict = set.check(text, Platform::Twitch);
            assert_ne!(verdict.action, WordAction::Allow, "{text}");
        }
    }

    #[test]
    fn innocent_words_stay_untouched() {
        let set = rules();
        for text in [
            "Нігерія грає сьогодні",
            "у Нігерії спекотно",
            "Москаленко виграв матч",
            "пан Москалюк прийшов",
            "педикюр у салоні",
            "у пташки гарний хохолок",
            "місто Жидачів",
            "подарунок для глядача",
            "книга на столі",
            "good night, Nigel",
            "NightOwl у чаті",
        ] {
            let verdict = set.check(text, Platform::Twitch);
            assert_eq!(
                verdict.action,
                WordAction::Allow,
                "{text}: {:?}",
                verdict.hits
            );
            assert_eq!(verdict.text, text);
        }
    }

    #[test]
    fn local_actions_are_ordered_by_strength() {
        let set = RuleSet::from_toml(
            r#"
            [[rule]]
            id = "a"
            patterns = ["спам"]
            syrnykcast = { kind = "timeout", seconds = 600 }
            [[rule]]
            id = "b"
            patterns = ["реклама"]
            syrnykcast = { kind = "ban" }
            "#,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            set.check("спам", Platform::SyrnykCast).action,
            WordAction::Timeout { seconds: 600 }
        );
        assert_eq!(
            set.check("спам реклама", Platform::SyrnykCast).action,
            WordAction::Ban
        );
    }

    #[test]
    fn empty_pattern_is_refused() {
        let rule = WordRule {
            id: "x".into(),
            patterns: vec!["***".into()],
            exceptions: vec![],
            twitch: WordAction::Drop,
            youtube: WordAction::Allow,
            syrnykcast: WordAction::Allow,
        };
        assert!(matches!(
            RuleSet::new(vec![rule]),
            Err(RuleError::EmptyPattern(_))
        ));
    }

    proptest! {
        #[test]
        fn checking_any_text_never_panics_and_keeps_clean_text(text in "\\PC{0,200}") {
            let set = rules();
            for platform in Platform::ALL {
                let verdict = set.check(&text, platform);
                if verdict.hits.is_empty() {
                    prop_assert_eq!(verdict.text, text.clone());
                }
            }
        }
    }

    #[test]
    fn slurs_run_together_in_names_are_found() {
        let rules = RuleSet::default_rules().unwrap();
        for name in [
            "smertxaxlam",
            "SmertXaxlam",
            "strimerpidaras",
            "StrimerPidaras_2026",
            "x0x0l_hunter",
            "смертьхахлам",
            "niggerslayer",
        ] {
            assert!(
                !rules.name_hits(name, Platform::Twitch).is_empty(),
                "{name} must not reach Twitch"
            );
        }
        for name in [
            "GoldenFox7",
            "Moskalenko",
            "Москаленко_Олена",
            "Zidane",
            "Хачатурян",
            "Nigeria_fan",
            "cirno_touhou",
        ] {
            assert!(
                rules.name_hits(name, Platform::Twitch).is_empty(),
                "{name} is an ordinary name"
            );
        }
        assert!(
            rules
                .name_hits("moskal_watcher", Platform::YouTube)
                .is_empty(),
            "allowed on YouTube by the owner's rules"
        );
        assert!(
            !rules
                .name_hits("moskal_watcher", Platform::Twitch)
                .is_empty()
        );
    }
}
