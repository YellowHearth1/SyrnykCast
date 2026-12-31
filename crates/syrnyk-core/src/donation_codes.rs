//! Codes a viewer writes in the comment of a jar top-up to choose what happens on stream: a GIF, a
//! sound, a video or an answer in the running poll (В-578, В-629).
//!
//! The choice itself cannot stand in the comment: links are cut out of it, a YouTube video's id
//! tells capital letters from small ones while the comment comes in small letters only, and names
//! are too long for its 160 characters. So the site keeps the choice and gives out a code of eight
//! characters, `zmgwkwyq`: `zm`, five characters of a number and one check character. The code is a
//! word of its own anywhere in the comment. The check character catches any single wrong character
//! and any two neighbours changed over, so a typo never starts something else.

use crate::media_requests::{MAX_INSTANT_S, MIN_FRAGMENT_S};
use serde::{Deserialize, Serialize};

/// What every code starts with.
pub const PREFIX: &str = "zm";
/// Characters of a code, all of them.
pub const CODE_CHARS: usize = 8;
/// Characters of the number inside.
const NUMBER_CHARS: usize = 5;
/// Characters of codes: no i, l, o, 0 and 1, which are easy to mix up when a code is typed by hand.
const ALPHABET: &[u8; 31] = b"23456789abcdefghjkmnpqrstuvwxyz";
/// How many different codes there are.
pub const CODES: u32 = 31_u32.pow(5);
/// Longest comment of a jar top-up, characters.
pub const COMMENT_CHARS: usize = 160;
/// Codes looked at in one comment; more cannot fit in it.
const MAX_CODES: usize = COMMENT_CHARS / CODE_CHARS;
/// Highest sum a kind may ask for, hryvnias; guards against a typo with extra zeros.
pub const MAX_LEAST: u32 = 100_000;
/// Sounds the streamer may offer.
pub const MAX_SOUNDS: usize = 60;
/// Longest name of a sound.
pub const MAX_SOUND_NAME_CHARS: usize = 40;
/// Longest address of the jar.
const MAX_JAR_URL_CHARS: usize = 100;

/// What a code stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A picture from the channel's own stickers, still or animated.
    Gif,
    /// A sound from the streamer's list.
    Sound,
    /// An answer in the running poll.
    Vote,
    /// A piece of a YouTube video.
    Video,
}

impl Kind {
    /// The name kept in the database.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Gif => "gif",
            Self::Sound => "sound",
            Self::Vote => "vote",
            Self::Video => "video",
        }
    }

    /// The kind with this name.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Gif, Self::Sound, Self::Vote, Self::Video]
            .into_iter()
            .find(|kind| kind.key() == key)
    }
}

/// Whether viewers may choose one kind, and from what sum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KindRule {
    /// Viewers may choose it.
    pub on: bool,
    /// Smallest top-up that starts it, hryvnias; a smaller one stays an ordinary donation.
    pub least: u32,
}

impl Default for KindRule {
    fn default() -> Self {
        Self {
            on: true,
            least: 20,
        }
    }
}

/// What the streamer lets viewers choose with a jar top-up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChoiceSettings {
    /// The whole feature; off until the streamer turns it on.
    pub enabled: bool,
    /// GIFs.
    pub gif: KindRule,
    /// Sounds.
    pub sound: KindRule,
    /// Votes in the running poll.
    pub vote: KindRule,
    /// Pieces of YouTube videos.
    pub video: KindRule,
    /// Longest piece of a video, seconds.
    pub video_max_s: i64,
    /// Names of the channel's stickers viewers may not choose here.
    pub hidden_gifs: Vec<String>,
    /// The jar's address for a site that does not learn it from monobank itself; empty for none.
    pub jar_url: String,
}

impl Default for ChoiceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            gif: KindRule::default(),
            sound: KindRule::default(),
            vote: KindRule::default(),
            // A video needs the queue of requests, which is off on a new site.
            video: KindRule {
                on: false,
                least: 50,
            },
            video_max_s: 60,
            hidden_gifs: Vec::new(),
            jar_url: String::new(),
        }
    }
}

impl ChoiceSettings {
    /// The rule of one kind.
    #[must_use]
    pub const fn rule(&self, kind: Kind) -> KindRule {
        match kind {
            Kind::Gif => self.gif,
            Kind::Sound => self.sound,
            Kind::Vote => self.vote,
            Kind::Video => self.video,
        }
    }
}

/// Why settings were refused; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// A sum out of range.
    #[error("Найменша сума має бути від 1 до {MAX_LEAST} грн.")]
    Least,
    /// A length out of range.
    #[error("Уривок відео має тривати від {MIN_FRAGMENT_S} до {MAX_INSTANT_S} секунд.")]
    Length,
    /// Not a jar's address.
    #[error(
        "Посилання має бути адресою вашої банки, наприклад https://send.monobank.ua/jar/AbCdEf123."
    )]
    Jar,
}

/// Checks the streamer's settings and tidies them.
///
/// # Errors
/// Refuses a sum or a length out of range and an address that is not a jar's.
pub fn normalize(mut settings: ChoiceSettings) -> Result<ChoiceSettings, SettingsError> {
    for kind in [Kind::Gif, Kind::Sound, Kind::Vote, Kind::Video] {
        if !(1..=MAX_LEAST).contains(&settings.rule(kind).least) {
            return Err(SettingsError::Least);
        }
    }
    if !(MIN_FRAGMENT_S..=MAX_INSTANT_S).contains(&settings.video_max_s) {
        return Err(SettingsError::Length);
    }
    settings.jar_url = match settings.jar_url.trim() {
        "" => String::new(),
        address => jar_address(address).ok_or(SettingsError::Jar)?,
    };
    settings.hidden_gifs.sort_unstable();
    settings.hidden_gifs.dedup();
    Ok(settings)
}

/// The jar's page from what the streamer pasted: only monobank's own address with a plain id, so
/// the button under the stream can never lead anywhere else.
#[must_use]
pub fn jar_address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.len() > MAX_JAR_URL_CHARS {
        return None;
    }
    let rest = text
        .strip_prefix("https://")
        .unwrap_or(text)
        .strip_prefix("send.monobank.ua/jar/")?;
    let id = rest.split(['?', '#']).next()?.trim_end_matches('/');
    (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .then(|| format!("https://send.monobank.ua/jar/{id}"))
}

/// The name of a sound as viewers read it: one line, no control characters, not too long. `None`
/// when nothing is left.
#[must_use]
pub fn sound_name(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let name: String = words
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_SOUND_NAME_CHARS)
        .collect();
    (!name.is_empty()).then_some(name)
}

/// Where a character stands in the alphabet.
fn value(character: u8) -> Option<usize> {
    ALPHABET.iter().position(|known| *known == character)
}

/// The check character of a number: its characters times 2, 3, 4… added up, modulo 31. As 31 is a
/// prime number, one changed character or two changed over always give another sum.
fn check_character(number: &[u8]) -> Option<u8> {
    let mut sum = 0;
    for (index, character) in number.iter().enumerate() {
        sum += (index + 2) * value(*character)?;
    }
    Some(ALPHABET[sum % ALPHABET.len()])
}

/// The code of a number; numbers from [`CODES`] up start over.
#[must_use]
pub fn code_of(number: u32) -> String {
    let mut left = number % CODES;
    let mut signs = [ALPHABET[0]; NUMBER_CHARS];
    for sign in signs.iter_mut().rev() {
        *sign = ALPHABET[(left % 31) as usize];
        left /= 31;
    }
    let check = check_character(&signs).unwrap_or(ALPHABET[0]);
    PREFIX
        .bytes()
        .chain(signs)
        .chain([check])
        .map(char::from)
        .collect()
}

/// A letter of the Ukrainian keyboard that looks the same as a Latin one, read as that one: a
/// comment typed by hand may mix the two.
const fn latin(character: char) -> char {
    match character {
        'а' => 'a',
        'е' => 'e',
        'к' => 'k',
        'м' => 'm',
        'р' => 'p',
        'с' => 'c',
        'т' => 't',
        'у' => 'y',
        'х' => 'x',
        other => other,
    }
}

/// A word that is a code, or was meant to be one.
enum Word {
    Code(String),
    Typo,
}

/// Reads one word. Only a word of exactly eight characters of the alphabet after `zm` is taken for
/// a code with a typo; everything else is somebody's own word.
fn read_word(word: &str) -> Option<Word> {
    if word.chars().count() != CODE_CHARS {
        return None;
    }
    let plain: String = word
        .chars()
        .flat_map(char::to_lowercase)
        .map(latin)
        .collect();
    let number = plain.strip_prefix(PREFIX)?.as_bytes();
    if !number.iter().all(|byte| value(*byte).is_some()) {
        return None;
    }
    let (signs, check) = number.split_at_checked(NUMBER_CHARS)?;
    if check_character(signs) == check.first().copied() {
        Some(Word::Code(plain))
    } else {
        Some(Word::Typo)
    }
}

/// What stood in a comment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comment {
    /// Codes in the order they stand, each once.
    pub codes: Vec<String>,
    /// Words that look like a code but have a typo.
    pub typos: usize,
    /// The donor's own words, without the codes.
    pub text: String,
}

/// Takes the codes out of a comment. A code is a word of its own: marks around it do not matter, but
/// inside a link or an address it does not count.
#[must_use]
pub fn read(comment: &str) -> Comment {
    let mut found = Comment::default();
    let mut words: Vec<String> = Vec::new();
    for token in comment.split_whitespace() {
        if token.contains(['/', '@', '=', '_']) {
            words.push(token.to_owned());
            continue;
        }
        let mut kept = String::new();
        let mut had_code = false;
        let mut rest = token;
        while !rest.is_empty() {
            let inside = rest.chars().next().is_some_and(char::is_alphanumeric);
            let end = rest
                .find(|c: char| c.is_alphanumeric() != inside)
                .unwrap_or(rest.len());
            let (part, after) = rest.split_at(end);
            rest = after;
            match read_word(part) {
                Some(Word::Code(code)) => {
                    had_code = true;
                    if found.codes.len() < MAX_CODES && !found.codes.contains(&code) {
                        found.codes.push(code);
                    }
                }
                Some(Word::Typo) => {
                    had_code = true;
                    found.typos += 1;
                }
                None => kept.push_str(part),
            }
        }
        if !had_code {
            words.push(token.to_owned());
        } else if kept.chars().any(char::is_alphanumeric) {
            words.push(
                kept.trim_matches(|c: char| ",;:+-–—|.".contains(c))
                    .to_owned(),
            );
        }
    }
    found.text = words.join(" ");
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_code_has_eight_characters_and_reads_back() {
        for number in [0, 1, 30, 31, 12_345, 9_876_543, CODES - 1] {
            let code = code_of(number);
            assert_eq!(code.len(), CODE_CHARS);
            assert!(code.starts_with(PREFIX));
            assert_eq!(read(&code).codes, [code]);
        }
        assert_eq!(code_of(CODES + 7), code_of(7));
        // The description the owner approved shows these.
        for code in ["zmgwkwyq", "zmkuxrpk", "zmn2vj4k", "zm3nezg2"] {
            assert_eq!(read(code).codes, [code]);
        }
    }

    #[test]
    fn every_single_typo_and_swap_is_caught() {
        for number in (0..CODES).step_by(99_991) {
            let code = code_of(number);
            let signs: Vec<char> = code.chars().collect();
            for place in PREFIX.len()..CODE_CHARS {
                for other in ALPHABET.iter().map(|byte| char::from(*byte)) {
                    if other == signs[place] {
                        continue;
                    }
                    let mut wrong = signs.clone();
                    wrong[place] = other;
                    let wrong: String = wrong.iter().collect();
                    let seen = read(&wrong);
                    assert!(seen.codes.is_empty(), "{code} -> {wrong}");
                    assert_eq!((seen.typos, seen.text.as_str()), (1, ""));
                }
                for second in place + 1..CODE_CHARS {
                    if signs[second] == signs[place] {
                        continue;
                    }
                    let mut wrong = signs.clone();
                    wrong.swap(place, second);
                    let wrong: String = wrong.iter().collect();
                    assert!(read(&wrong).codes.is_empty(), "{code} -> {wrong}");
                }
            }
        }
    }

    #[test]
    fn codes_are_taken_out_of_the_words() {
        let seen = read("zmgwkwyq гарного етеру");
        assert_eq!(seen.codes, ["zmgwkwyq"]);
        assert_eq!(seen.text, "гарного етеру");
        let seen = read("привіт усім zmkuxrpk");
        assert_eq!((seen.codes.len(), seen.text.as_str()), (1, "привіт усім"));
        let seen = read(" zmgwkwyq   zmkuxrpk з днем народження ");
        assert_eq!(seen.codes, ["zmgwkwyq", "zmkuxrpk"]);
        assert_eq!(seen.text, "з днем народження");
        // The same code twice is one choice, and marks around it go with it.
        let seen = read("(zmgwkwyq), zmgwkwyq+zmkuxrpk! ура");
        assert_eq!(seen.codes, ["zmgwkwyq", "zmkuxrpk"]);
        assert_eq!(seen.text, "ура");
        assert_eq!(read("zmgwkwyq,привіт").text, "привіт");
        // A typo starts nothing and is not shown either.
        let seen = read("zmgwkwy7 гарного етеру");
        assert_eq!((seen.codes.len(), seen.typos), (0, 1));
        assert_eq!(seen.text, "гарного етеру");
    }

    #[test]
    fn capitals_and_look_alike_letters_are_read() {
        assert_eq!(read("ZMGWKWYQ").codes, ["zmgwkwyq"]);
        // «м», «к», «у» of the Ukrainian keyboard.
        assert_eq!(read("zмgwкwуq").codes, ["zmgwkwyq"]);
        assert_eq!(read("ZМKUХRPК").codes, ["zmkuxrpk"]);
    }

    #[test]
    fn other_words_stay_as_they_are() {
        for words in [
            "гарного етеру",
            "",
            "SC-7F3K9Q дякую",
            "zm",
            "zmgwkwy",
            "zmgwkwyqq",
            "xzmgwkwyq",
            "https://example.com/zmgwkwyq",
            "zmgwkwyq@example.com",
            "zmieniam świat",
            "а-б в.г, д!",
        ] {
            let seen = read(words);
            assert_eq!(
                seen,
                Comment {
                    text: words.to_owned(),
                    ..Comment::default()
                },
                "{words}"
            );
        }
    }

    #[test]
    fn long_comments_do_not_grow_the_list() {
        let many: Vec<String> = (0..500).map(code_of).collect();
        assert_eq!(read(&many.join(" ")).codes.len(), MAX_CODES);
        assert_eq!(read(&many.join(" ")).text, "");
        assert_eq!(read(&"я".repeat(100_000)).text.chars().count(), 100_000);
    }

    #[test]
    fn settings_are_checked() {
        let fine = normalize(ChoiceSettings {
            jar_url: " https://send.monobank.ua/jar/AbC123?utm=1 ".into(),
            hidden_gifs: vec!["b".into(), "a".into(), "b".into()],
            ..ChoiceSettings::default()
        })
        .unwrap();
        assert_eq!(fine.jar_url, "https://send.monobank.ua/jar/AbC123");
        assert_eq!(fine.hidden_gifs, ["a", "b"]);
        assert!(!fine.enabled && !fine.video.on);
        for address in [
            "https://example.com/jar/AbC123",
            "https://send.monobank.ua/AbC123",
            "https://send.monobank.ua/jar/",
            "https://send.monobank.ua/jar/a b",
            "http://send.monobank.ua/jar/AbC123",
            "javascript:alert(1)",
        ] {
            assert_eq!(
                normalize(ChoiceSettings {
                    jar_url: address.into(),
                    ..ChoiceSettings::default()
                }),
                Err(SettingsError::Jar),
                "{address}"
            );
        }
        for least in [0, MAX_LEAST + 1] {
            assert_eq!(
                normalize(ChoiceSettings {
                    vote: KindRule { on: false, least },
                    ..ChoiceSettings::default()
                }),
                Err(SettingsError::Least)
            );
        }
        for video_max_s in [0, MIN_FRAGMENT_S - 1, MAX_INSTANT_S + 1] {
            assert_eq!(
                normalize(ChoiceSettings {
                    video_max_s,
                    ..ChoiceSettings::default()
                }),
                Err(SettingsError::Length)
            );
        }
    }

    #[test]
    fn a_sound_has_a_name_of_one_line() {
        assert_eq!(sound_name("  Оплески \n залу ").unwrap(), "Оплески залу");
        assert_eq!(sound_name(&"я".repeat(90)).unwrap().chars().count(), 40);
        assert_eq!(sound_name(" \t\u{0} "), None);
    }

    /// What must hold for a comment from anyone; the fuzz target `donation_text` checks the same.
    fn check_comment(comment: &str) -> Result<(), TestCaseError> {
        let found = read(comment);
        prop_assert!(found.codes.len() <= MAX_CODES);
        for (index, code) in found.codes.iter().enumerate() {
            prop_assert_eq!(read(code).codes, [code.clone()]);
            prop_assert!(!found.codes[..index].contains(code), "a code twice");
        }
        let again = read(&found.text);
        prop_assert!(again.codes.is_empty(), "a code is left in the words");
        prop_assert_eq!(again.typos, 0);
        prop_assert_eq!(again.text, found.text, "reading twice changes the words");
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(3000))]

        #[test]
        fn any_comment_gives_its_codes_once_and_clean_words(comment in any::<String>()) {
            check_comment(&comment)?;
        }

        #[test]
        fn codes_among_marks_and_look_alikes_are_all_taken_out(
            parts in proptest::collection::vec(prop_oneof![
                (0..CODES).prop_map(code_of),
                (0..CODES).prop_map(|number| code_of(number).to_uppercase()),
                (0..CODES).prop_map(|number| code_of(number).replace('m', "м").replace('k', "к")),
                "[zm2-9a-z]{0,9}",
                "[ ,;:+|./@=_\\-–—!жʼ'ßİŉ\u{301}\u{200d}]{0,3}",
            ], 0..30)
        ) {
            check_comment(&parts.concat())?;
        }

        #[test]
        fn one_wrong_character_or_two_changed_over_never_make_another_code(
            number in 0..CODES,
            place in PREFIX.len()..CODE_CHARS,
            other in 0..ALPHABET.len(),
        ) {
            let code = code_of(number);
            let mut wrong = code.clone().into_bytes();
            wrong[place] = ALPHABET[other];
            let mut swapped = code.clone().into_bytes();
            swapped.swap(place, (place + 1).min(CODE_CHARS - 1));
            for changed in [wrong, swapped] {
                let changed = String::from_utf8(changed).unwrap();
                if changed != code {
                    let found = read(&changed);
                    prop_assert_eq!((found.codes.len(), found.typos), (0, 1), "{}", changed);
                }
            }
        }

        #[test]
        fn a_jar_address_leads_only_to_the_bank(text in "(https://)?send.monobank.ua/jar/[a-zA-Z0-9/?#.@:]{0,20}") {
            if let Some(address) = jar_address(&text) {
                let id = address.strip_prefix("https://send.monobank.ua/jar/").unwrap();
                prop_assert!(!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()));
                prop_assert_eq!(jar_address(&address), Some(address));
            }
        }

        #[test]
        fn a_sound_name_is_one_short_line(text in any::<String>()) {
            if let Some(name) = sound_name(&text) {
                prop_assert!(name.chars().count() <= MAX_SOUND_NAME_CHARS);
                prop_assert!(!name.chars().any(char::is_control));
            }
        }
    }
}
