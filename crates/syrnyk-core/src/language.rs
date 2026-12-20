//! Finds chat messages written in muscovite without touching Ukrainian or Belarusian.
//!
//! The check looks at one message and says nothing about its author. It works in three steps:
//!
//! 1. Letters. The muscovite language has no `і ї є ґ ў`, Ukrainian has no `ы э ё ъ`, Belarusian
//!    has no `и щ ъ`. A message with letters from both "not Ukrainian" and "not Belarusian" sets
//!    is muscovite.
//! 2. Very common muscovite words that do not exist in this spelling in Ukrainian or Belarusian.
//! 3. A letter-triplet model ([`TRIGRAMS`]) that compares how muscovite, Ukrainian and Belarusian
//!    a message looks. It only decides together with the first two steps, and a message that
//!    could be Ukrainian needs much stronger evidence than one that could only be Belarusian.
//!
//! Short messages are left alone because the languages share too many words. The thresholds were
//! chosen on Tatoeba sentences that the model never saw: see `examples/train_language.rs`.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Fewer Cyrillic words than this are never judged.
const MIN_WORDS: usize = 3;
/// Fewer Cyrillic letters than this are never judged.
const MIN_LETTERS: usize = 12;
/// Distinctive words needed when nothing else decides.
const MIN_DISTINCTIVE_WORDS: usize = 2;
/// Per-triplet lead of muscovite over the closest other language when the message could be
/// Belarusian (it has `ы э ё` but no `и щ ъ`).
const LEAD_NOT_UKRAINIAN: f64 = 0.5;
/// Lead when the message could be Ukrainian and has at least one distinctive muscovite word.
const LEAD_WITH_WORD: f64 = 0.2;
/// Lead when the message could be Ukrainian and has no distinctive muscovite word.
const LEAD_ALONE: f64 = 1.2;
/// Additive smoothing for triplets the model has seen rarely or never.
const SMOOTHING: f64 = 0.5;

/// Triplet counts for Ukrainian, Belarusian and muscovite, built from open data.
/// Licence and sources are in the file's header.
pub const TRIGRAMS: &str = include_str!("language_trigrams.tsv");

/// Very common words that do not exist in this spelling in Ukrainian or Belarusian.
const DISTINCTIVE_WORDS: &[&str] = &[
    "что",
    "чтобы",
    "это",
    "эта",
    "этот",
    "эти",
    "как",
    "когда",
    "почему",
    "зачем",
    "сейчас",
    "очень",
    "только",
    "ещё",
    "еще",
    "кто",
    "где",
    "здесь",
    "тоже",
    "меня",
    "тебя",
    "него",
    "нее",
    "неё",
    "будет",
    "можно",
    "нужно",
    "хорошо",
    "спасибо",
    "привет",
    "пожалуйста",
    "вообще",
    "конечно",
    "сегодня",
    "вчера",
    "чего",
    "такой",
    "какой",
    "который",
    "потому",
    "ничего",
    "всегда",
    "теперь",
    "сколько",
    "нет",
    "пока",
    "снова",
    "лучше",
    "его",
    "она",
    "они",
    "если",
    "или",
    "даже",
    "был",
    "сказал",
    "блин",
    "чё",
    "надо",
    "вот",
];

/// Letter triplets with a log-probability for each language.
#[derive(Debug, Clone)]
pub struct TrigramModel {
    scores: HashMap<[char; 3], [f64; 3]>,
    unseen: [f64; 3],
}

impl TrigramModel {
    /// Reads a table of `triplet<TAB>uk<TAB>be<TAB>ru` counts; `#` starts a comment line.
    #[must_use]
    pub fn parse(table: &str) -> Self {
        let mut counts: Vec<([char; 3], [u64; 3])> = Vec::new();
        for line in table.lines() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            let Some(key) = parts.next().and_then(triplet_key) else {
                continue;
            };
            let mut row = [0_u64; 3];
            for slot in &mut row {
                *slot = parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            }
            counts.push((key, row));
        }
        let mut totals = [0_u64; 3];
        for (_, row) in &counts {
            for (total, count) in totals.iter_mut().zip(row) {
                *total += count;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let vocabulary = (counts.len() + 1) as f64;
        #[allow(clippy::cast_precision_loss)]
        let denominators = totals.map(|total| SMOOTHING.mul_add(vocabulary, total as f64));
        let unseen = denominators.map(|denominator| (SMOOTHING / denominator).ln());
        let scores = counts
            .into_iter()
            .map(|(key, row)| {
                let mut score = [0.0; 3];
                for index in 0..3 {
                    #[allow(clippy::cast_precision_loss)]
                    let count = row[index] as f64;
                    score[index] = ((count + SMOOTHING) / denominators[index]).ln();
                }
                (key, score)
            })
            .collect();
        Self { scores, unseen }
    }

    /// How much more muscovite than the closest other language the words look, per triplet.
    /// Zero when there is nothing to judge.
    #[must_use]
    pub fn russian_lead(&self, words: &[String]) -> f64 {
        let mut sums = [0.0_f64; 3];
        let mut seen = 0_u32;
        for word in words {
            for key in word_triplets(word) {
                let score = self.scores.get(&key).unwrap_or(&self.unseen);
                for (sum, value) in sums.iter_mut().zip(score) {
                    *sum += value;
                }
                seen += 1;
            }
        }
        if seen == 0 {
            return 0.0;
        }
        let russian = sums[2];
        let other = sums[0].max(sums[1]);
        (russian - other) / f64::from(seen)
    }
}

static MODEL: LazyLock<TrigramModel> = LazyLock::new(|| TrigramModel::parse(TRIGRAMS));

fn triplet_key(text: &str) -> Option<[char; 3]> {
    let mut chars = text.chars();
    let key = [chars.next()?, chars.next()?, chars.next()?];
    chars.next().is_none().then_some(key)
}

fn is_cyrillic(c: char) -> bool {
    matches!(c, '\u{0400}'..='\u{04FF}')
}

const fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | 'ʼ')
}

/// The Cyrillic words of a message in lower case, with one kind of apostrophe and no stress marks.
#[must_use]
pub fn cyrillic_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('\u{0301}', "")
        .split(|c: char| !is_cyrillic(c) && !is_apostrophe(c))
        .filter(|word| word.chars().any(is_cyrillic))
        .map(|word| {
            word.chars()
                .map(|c| if is_apostrophe(c) { '\'' } else { c })
                .collect()
        })
        .collect()
}

/// Letter triplets of one word with a space on each side: ` ці`, `ціх`, `іх `.
pub fn word_triplets(word: &str) -> impl Iterator<Item = [char; 3]> + '_ {
    let padded: Vec<char> = std::iter::once(' ')
        .chain(word.chars())
        .chain(std::iter::once(' '))
        .collect();
    (0..padded.len().saturating_sub(2))
        .map(move |start| [padded[start], padded[start + 1], padded[start + 2]])
}

/// True when the message is confidently muscovite.
#[must_use]
pub fn is_russian(text: &str) -> bool {
    is_russian_with(&MODEL, text)
}

/// [`is_russian`] with another triplet model, for checking a freshly built table.
#[must_use]
pub fn is_russian_with(model: &TrigramModel, text: &str) -> bool {
    let words = cyrillic_words(text);
    let letters: usize = words
        .iter()
        .map(|word| word.chars().filter(|c| is_cyrillic(*c)).count())
        .sum();
    if words.len() < MIN_WORDS || letters < MIN_LETTERS {
        return false;
    }
    let has = |set: &str| {
        words
            .iter()
            .any(|word| word.chars().any(|c| set.contains(c)))
    };
    // These letters and an apostrophe inside a word never occur in muscovite writing.
    let other_language_words = words
        .iter()
        .filter(|word| word.chars().any(|c| "іїєґў'".contains(c)))
        .count();
    let distinctive = words
        .iter()
        .filter(|word| DISTINCTIVE_WORDS.contains(&word.as_str()))
        .count();
    if other_language_words > 0 {
        // A quoted word must not excuse a whole muscovite sentence, nor the reverse.
        return distinctive >= MIN_DISTINCTIVE_WORDS.max(other_language_words * 3);
    }
    let not_ukrainian = has("ыэёъ");
    let not_belarusian = has("ищъ");
    if (not_ukrainian && not_belarusian) || distinctive >= MIN_DISTINCTIVE_WORDS {
        return true;
    }
    let lead = model.russian_lead(&words);
    if not_ukrainian {
        // Either muscovite or Belarusian: the triplets tell them apart well.
        return lead >= LEAD_NOT_UKRAINIAN;
    }
    // Could be Ukrainian, which shares most triplets with muscovite.
    (distinctive >= 1 && lead >= LEAD_WITH_WORD) || lead >= LEAD_ALONE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_sentences_are_found() {
        for text in [
            "привет всем как дела сегодня",
            "что это вообще такое было",
            "я не понимаю зачем ты это сделал",
            "мы вышли из дома очень рано",
            "съешь этих мягких булок",
        ] {
            assert!(is_russian(text), "{text}");
        }
    }

    #[test]
    fn ukrainian_is_never_flagged() {
        for text in [
            "привіт усім як справи сьогодні",
            "що це взагалі таке було",
            "дякую за трансляцію, було цікаво",
            "так добре вийшло на цьому рівні",
            "мені подобається ця гра дуже",
            "він пішов додому рано вранці",
            "там така ситуація склалася",
            "пан директор прийшов на роботу",
            "сім'я знову разом вдома",
        ] {
            assert!(!is_russian(text), "{text}");
        }
    }

    #[test]
    fn belarusian_is_never_flagged() {
        for text in [
            "прывітанне ўсім як справы сёння",
            "што гэта наогул такое было",
            "дзякуй за трансляцыю было цікава",
            "мы выйшлі з дому вельмі рана",
            "жыве беларусь і будзе жыць",
            "я не разумею навошта ты гэта зрабіў",
            "гэтая гульня мне вельмі падабаецца",
        ] {
            assert!(!is_russian(text), "{text}");
        }
    }

    #[test]
    fn short_messages_and_other_scripts_are_left_alone() {
        for text in [
            "да",
            "привет",
            "ну как",
            "gg wp nice stream today",
            "так, добре",
            "123 456",
        ] {
            assert!(!is_russian(text), "{text}");
        }
    }

    #[test]
    fn russian_without_telltale_letters_is_found_by_its_letter_triplets() {
        // None of these has both a "not Ukrainian" and a "not Belarusian" letter, and the old
        // word list alone let them through.
        for text in [
            "Ты новый секретарь?",
            "Я должна вас отпустить.",
            "Сколько стоит пакет чернослива?",
            "Мне не нравится, как она пахнет.",
            "Постарайтесь не волноваться сегодня вечером.",
            "давай быстрее заходи в игру",
        ] {
            assert!(is_russian(text), "{text}");
        }
    }

    #[test]
    fn everyday_ukrainian_and_belarusian_chat_stays_untouched() {
        for text in [
            "Я вас представлю.",
            "Гидке каченя стало прекрасним лебедем.",
            "Посади он там дерево.",
            "У тебе спущене колесо.",
            "Вас ужалила комаха?",
            "Я люблю сосиски.",
            "го в доту після стріму",
            "лол, ну ти даєш",
            "Ты хацеў расказаць мне пра свабоду?",
            "Злучаныя Штаты мяжуюць з Канадай.",
            "Распаўсюджвайце эсперанта сярод сяброў!",
            "Добры вечар, як справы ў чаце?",
        ] {
            assert!(!is_russian(text), "{text}");
        }
    }

    #[test]
    fn the_triplet_table_loads() {
        let model = TrigramModel::parse(TRIGRAMS);
        assert!(model.scores.len() > 10_000);
        let words = cyrillic_words("Что это было вообще такое");
        assert!(model.russian_lead(&words) > 0.0);
        let words = cyrillic_words("Що це взагалі таке було");
        assert!(model.russian_lead(&words) < 0.0);
    }

    #[test]
    fn a_single_foreign_letter_does_not_hide_a_russian_sentence() {
        assert!(is_russian("что это такое і почему сейчас"));
        assert!(!is_russian("цитата «что это» і далі моя думка українською"));
    }
}
