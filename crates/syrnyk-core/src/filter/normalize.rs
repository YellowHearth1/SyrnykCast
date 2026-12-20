//! Turns chat text into comparable word skeletons.
//!
//! People dodge word filters with look-alike letters, digits, separators and repeated letters.
//! Every character is folded into a small class so `х0х0л`, `xoxol` and `хоооохол` compare equal,
//! while [`Token::start`] and [`Token::end`] still point into the original text for masking.

use unicode_normalization::char::{decompose_compatible, is_combining_mark};

/// A word found in chat text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Byte offset of the first character in the original text.
    pub start: usize,
    /// Byte offset just past the last character.
    pub end: usize,
    /// Folded form used for matching.
    pub skeleton: String,
    /// Lowercase original spelling, used for exceptions such as place names.
    pub lowered: String,
}

/// True for characters that render as nothing and only serve to hide a word.
#[must_use]
pub fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
        | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}'
        | '\u{FFA0}' | '\u{E0000}'..='\u{E0FFF}')
}

/// Maps one lowercase character to its look-alike class.
fn class_of(c: char) -> Option<char> {
    Some(match c {
        'а' | 'a' | '@' | '4' | 'α' => 'a',
        'б' | 'b' | '6' | 'β' => 'b',
        'в' | 'v' | 'w' => 'v',
        'г' | 'ґ' | 'g' => 'g',
        'д' | 'd' => 'd',
        'е' | 'є' | 'э' | 'e' | '3' | '€' => 'e',
        'ж' | 'з' | 'z' => 'z',
        'и' | 'і' | 'ы' | 'i' | 'j' | '1' | '!' | '|' | '¡' => 'i',
        'к' | 'k' | 'q' => 'k',
        'л' | 'l' => 'l',
        'м' | 'm' => 'm',
        'н' | 'n' => 'n',
        'о' | 'o' | '0' | 'ο' => 'o',
        'п' | 'р' | 'p' | 'r' => 'p',
        'с' | 'ц' | 'c' | 's' | '$' | '5' => 's',
        'т' | 't' | '7' | '+' => 't',
        'у' | 'ю' | 'u' | 'y' => 'u',
        'ф' | 'f' => 'f',
        'х' | 'x' | 'h' | 'һ' => 'h',
        'щ' => 'ш',
        other if other.is_alphanumeric() => other,
        _ => return None,
    })
}

/// Soft signs and apostrophes do not change which word was meant.
fn is_ignored_in_word(c: char) -> bool {
    matches!(c, 'ь' | 'ъ' | '\'' | '’' | 'ʼ' | '`' | '´') || is_invisible(c)
}

/// Characters people put between letters to hide a word.
fn is_joiner(c: char) -> bool {
    matches!(c, '-' | '_' | '.' | '*' | '~' | '·' | '•')
}

/// One visible character prepared for matching.
struct Folded {
    start: usize,
    end: usize,
    class: Option<char>,
    letter_like: bool,
    joiner: bool,
    lowered: String,
}

fn fold_text(text: &str) -> Vec<Folded> {
    let mut out = Vec::with_capacity(text.len());
    for (start, c) in text.char_indices() {
        let end = start + c.len_utf8();
        if is_ignored_in_word(c) {
            continue;
        }
        let mut decomposed = String::new();
        decompose_compatible(c, |part| {
            if !is_combining_mark(part) {
                decomposed.extend(part.to_lowercase());
            }
        });
        if decomposed.is_empty() {
            continue;
        }
        let lowered: String = c.to_lowercase().collect();
        for part in decomposed.chars() {
            out.push(Folded {
                start,
                end,
                class: class_of(part),
                letter_like: part.is_alphanumeric(),
                joiner: is_joiner(c),
                lowered: lowered.clone(),
            });
        }
    }
    out
}

fn push_class(skeleton: &mut String, class: char) {
    if !skeleton.ends_with(class) {
        skeleton.push(class);
    }
}

fn build_token(chars: &[&Folded]) -> Option<Token> {
    let first = chars.iter().position(|f| f.letter_like)?;
    let last = chars.iter().rposition(|f| f.letter_like)?;
    let core = &chars[first..=last];
    let mut skeleton = String::new();
    let mut lowered = String::new();
    let mut previous_start = None;
    for item in core {
        if let Some(class) = item.class {
            push_class(&mut skeleton, class);
        }
        if previous_start != Some(item.start) {
            lowered.push_str(&item.lowered);
            previous_start = Some(item.start);
        }
    }
    let start = core.first()?.start;
    let end = core.last()?.end;
    (!skeleton.is_empty()).then_some(Token {
        start,
        end,
        skeleton,
        lowered,
    })
}

/// Splits text into word tokens, including joined forms such as `х.о.х.о.л` and `х о х о л`.
#[must_use]
pub fn tokenize(text: &str) -> Vec<Token> {
    let folded = fold_text(text);
    let mut tokens = Vec::new();
    let mut singles: Vec<&Folded> = Vec::new();
    let mut index = 0;
    while index < folded.len() {
        if folded[index].class.is_none() && !folded[index].joiner {
            index += 1;
            continue;
        }
        let begin = index;
        while index < folded.len() && (folded[index].class.is_some() || folded[index].joiner) {
            index += 1;
        }
        let run: Vec<&Folded> = folded[begin..index].iter().collect();
        collect_run_tokens(&run, &mut tokens, &mut singles, text);
    }
    flush_singles(&mut singles, &mut tokens);
    tokens
}

/// Adds the parts of one unbroken run and, when it contains joiners, the joined word.
fn collect_run_tokens<'a>(
    run: &[&'a Folded],
    tokens: &mut Vec<Token>,
    singles: &mut Vec<&'a Folded>,
    text: &str,
) {
    let parts: Vec<&[&Folded]> = run.split(|f| f.joiner).filter(|p| !p.is_empty()).collect();
    for part in &parts {
        if let Some(token) = build_token(part) {
            tokens.push(token);
        }
    }
    if parts.len() > 1 {
        let joined: Vec<&Folded> = run.iter().copied().filter(|f| !f.joiner).collect();
        tokens.extend(build_token(&joined));
    }
    let is_single_letter = parts.len() == 1 && parts[0].len() == 1 && parts[0][0].letter_like;
    let adjacent = singles
        .last()
        .is_none_or(|last| only_spaces_between(text, last.end, run[0].start));
    if is_single_letter && adjacent {
        singles.push(parts[0][0]);
    } else {
        flush_singles(singles, tokens);
        if is_single_letter {
            singles.push(parts[0][0]);
        }
    }
}

fn only_spaces_between(text: &str, from: usize, to: usize) -> bool {
    text.get(from..to)
        .is_some_and(|gap| gap.chars().count() <= 3 && gap.chars().all(char::is_whitespace))
}

/// Spaced-out words need at least this many letters; shorter runs are ordinary initials.
const MIN_SPACED_LETTERS: usize = 3;

fn flush_singles(singles: &mut Vec<&Folded>, tokens: &mut Vec<Token>) {
    if singles.len() >= MIN_SPACED_LETTERS {
        tokens.extend(build_token(singles));
    }
    singles.clear();
}

/// Folds a whole string into one skeleton, ignoring everything that is not a letter or digit.
#[must_use]
pub fn skeleton(text: &str) -> String {
    let mut out = String::new();
    for item in fold_text(text) {
        if item.letter_like
            && let Some(class) = item.class
        {
            push_class(&mut out, class);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skeletons(text: &str) -> Vec<String> {
        tokenize(text).into_iter().map(|t| t.skeleton).collect()
    }

    #[test]
    fn disguises_fold_to_the_same_skeleton() {
        let plain = skeleton("кацап");
        for variant in [
            "КАЦАП",
            "кaцaп",
            "к4цап",
            "кааацап",
            "ка\u{200B}цап",
            "ｋａｃａｐ",
        ] {
            assert_eq!(skeleton(variant), plain, "{variant}");
        }
    }

    #[test]
    fn soft_sign_and_apostrophe_do_not_matter() {
        assert_eq!(skeleton("москаль"), skeleton("москал"));
        assert_eq!(skeleton("м'ята"), skeleton("мята"));
    }

    #[test]
    fn spaced_and_dotted_words_are_joined() {
        let joined = skeleton("слово");
        assert!(skeletons("с л о в о").contains(&joined));
        assert!(skeletons("с.л.о.в.о").contains(&joined));
        assert!(skeletons("сл-ово").contains(&joined));
    }

    #[test]
    fn punctuation_next_to_a_word_stays_outside_it() {
        let text = "кацап!!!";
        let token = &tokenize(text)[0];
        assert_eq!(&text[token.start..token.end], "кацап");
    }

    #[test]
    fn words_glued_by_a_dot_are_still_seen_separately() {
        assert!(skeletons("привіт.кацап").contains(&skeleton("кацап")));
    }
}
