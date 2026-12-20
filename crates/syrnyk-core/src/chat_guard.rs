//! Keeps one chat message from breaking a page or the server (requirement В-701).
//!
//! Every message passes [`tame`] before it is stored, whatever platform it came from. Ordinary
//! text, accents, emoji with skin tones, families joined with ZWJ and flags stay as they are, and
//! every emoji of a message within the site's length limit is kept (В-710); only what no person
//! types survives in a bounded amount: stacks of combining marks («Zalgo»), graphemes glued from
//! dozens of code points, thousands of lines, and characters that flip the direction of the text
//! around them.

/// Most bytes of one message. The site allows up to 2000 characters; four bytes each for
/// emoji plus room for joined sequences fits easily, while a flood of long sequences does not.
pub const MAX_BYTES: usize = 16 * 1024;
/// Most combining marks on one letter. Ukrainian and most languages need one (an accent),
/// some two; «Zalgo» stacks dozens to draw over the neighbouring lines.
pub const MAX_MARKS_PER_LETTER: usize = 2;
/// Most code points in one grapheme. The longest emoji in Unicode, a family or a kiss with
/// skin tones, takes eleven; a «grapheme» glued from more is an attack on the text layout.
pub const MAX_CODE_POINTS_PER_GRAPHEME: usize = 12;
/// Most lines in one message; further line breaks become spaces.
pub const MAX_LINES: usize = 20;
/// Most emoji pictures in one message: emoji and the site's own `:code:` pictures together. It
/// equals the longest limit a site may set, so a message the site accepts keeps every emoji
/// (В-710); it only bounds a message that reached the server without a length check.
pub const MAX_EMOJI: usize = 2_000;

/// Removes what may break a page and keeps everything a person reads.
///
/// Taming again changes nothing. One pass can cut a grapheme at [`MAX_CODE_POINTS_PER_GRAPHEME`],
/// and the cut can let what follows join a different grapheme (half of a flag after a skin tone,
/// found by proptest), so passes repeat until the text stays the same. Each pass only removes or
/// replaces, so it settles after a few.
#[must_use]
pub fn tame(text: &str) -> String {
    let mut current = tame_once(text);
    for _ in 0..8 {
        let again = tame_once(&current);
        if again == current {
            break;
        }
        current = again;
    }
    current
}

fn tame_once(text: &str) -> String {
    let cleaned: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|&c| c == '\n' || !(c.is_control() || is_direction_control(c)))
        .collect();
    let mut out = String::with_capacity(cleaned.len().min(MAX_BYTES));
    let mut lines = 1;
    let mut emoji = 0;
    let mut rest = cleaned.as_str();
    while !rest.is_empty() {
        if let Some(code) = picture_code(rest) {
            rest = &rest[code.len()..];
            emoji += 1;
            if emoji <= MAX_EMOJI && !push_within(&mut out, code) {
                break;
            }
            continue;
        }
        let cluster = next_cluster(rest);
        rest = &rest[cluster.len()..];
        let tamed = tame_cluster(cluster);
        let piece = if tamed == "\n" {
            lines += 1;
            if lines > MAX_LINES { " " } else { "\n" }
        } else if is_pictograph(tamed.chars().next().unwrap_or(' ')) {
            emoji += 1;
            if emoji > MAX_EMOJI {
                continue;
            }
            tamed.as_str()
        } else {
            tamed.as_str()
        };
        if !push_within(&mut out, piece) {
            break;
        }
    }
    out
}

/// Appends `piece` unless the message would grow past [`MAX_BYTES`]; a grapheme is never cut.
fn push_within(out: &mut String, piece: &str) -> bool {
    if out.len() + piece.len() > MAX_BYTES {
        return false;
    }
    out.push_str(piece);
    true
}

/// One grapheme with at most [`MAX_MARKS_PER_LETTER`] combining marks and
/// [`MAX_CODE_POINTS_PER_GRAPHEME`] code points; a dangling joiner at the cut is dropped.
fn tame_cluster(cluster: &str) -> String {
    let mut marks = 0;
    let mut kept: Vec<char> = Vec::new();
    for c in cluster.chars() {
        if is_combining_mark(c) {
            marks += 1;
            if marks > MAX_MARKS_PER_LETTER {
                continue;
            }
        }
        if kept.len() == MAX_CODE_POINTS_PER_GRAPHEME {
            break;
        }
        kept.push(c);
    }
    while kept.last() == Some(&ZWJ) {
        kept.pop();
    }
    kept.into_iter().collect()
}

const ZWJ: char = '\u{200D}';

/// The first grapheme of `text`: a character with the marks, joiners and modifiers that belong
/// to it, or a pair of regional indicators (a flag). Simpler than Unicode's full rules, but it
/// never parts what [`tame`] must keep whole.
fn next_cluster(text: &str) -> &str {
    let mut chars = text.char_indices();
    let Some((_, first)) = chars.next() else {
        return text;
    };
    // A line break stands alone: a mark or a joiner glued to it on either side must not hide it
    // from the line count (found by fuzzing, В-714).
    if first == '\n' {
        return &text[..1];
    }
    let mut previous = first;
    let mut regional = usize::from(is_regional(first));
    for (index, c) in chars {
        let joins = c != '\n'
            && (previous == ZWJ || is_attached(c) || (is_regional(c) && regional % 2 == 1));
        if !joins {
            return &text[..index];
        }
        if is_regional(c) {
            regional += 1;
        }
        previous = c;
    }
    text
}

/// A site's own picture written as `:code:`, at the start of `text`.
fn picture_code(text: &str) -> Option<&str> {
    let body = text.strip_prefix(':')?;
    let end = body.find(':')?;
    let name = &body[..end];
    let valid = (2..=32).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    valid.then(|| &text[..end + 2])
}

/// Characters that change the direction of the text around them (bidirectional controls).
/// They make a message read differently from what it says, so they never reach a page.
#[must_use]
pub fn is_direction_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A combining diacritical mark: it is drawn on top of the letter before it.
#[must_use]
pub fn is_combining_mark(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036F}' | '\u{0483}'..='\u{0489}' | '\u{1AB0}'..='\u{1AFF}'
        | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

/// A code point that belongs to the character before it: a combining mark, a joiner, a variation
/// selector, a skin tone or a tag of a subdivision flag.
#[must_use]
pub fn is_attached(c: char) -> bool {
    is_combining_mark(c)
        || matches!(c, ZWJ | '\u{FE00}'..='\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}')
}

/// Half of a flag.
#[must_use]
pub fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// A character drawn as an emoji picture.
fn is_pictograph(c: char) -> bool {
    matches!(c,
        '\u{1F000}'..='\u{1FAFF}' | '\u{2600}'..='\u{27BF}' | '\u{2300}'..='\u{23FF}'
        | '\u{2B00}'..='\u{2BFF}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_cut_grapheme_does_not_join_the_next_one_on_a_second_pass() {
        // Found by proptest: the cut at the code point limit left half of a flag that a second
        // pass joined to the next one.
        let text = " \u{1F3FB}\u{FE0F}\u{200D}_\u{1F3FB}\u{300}\u{200D}\u{1F44D}\u{200D}\u{1F1E6}\u{1F3FB}\u{1F1E6}\u{1F1FA}";
        let once = tame(text);
        assert_eq!(tame(&once), once);
    }

    #[test]
    fn ordinary_text_and_emoji_stay_as_they_are() {
        for text in [
            "Привіт, як справи? Ґанок, їжак, Євген.",
            "Наголос: ви\u{301}раз, і й як и\u{306}",
            "👨🏻\u{200D}👩🏻\u{200D}👧🏻\u{200D}👦🏻 сім'я, 🇺🇦 прапор, ❤\u{FE0F} серце, 👍🏽",
            "שלום עולם and مرحبا",
            "рядок\nдругий рядок",
            ":moskovia: і :belarus: — свої картинки",
        ] {
            assert_eq!(tame(text), text);
        }
    }

    #[test]
    fn zalgo_keeps_two_marks_per_letter() {
        let zalgo: String = "Привіт"
            .chars()
            .flat_map(|c| {
                std::iter::once(c)
                    .chain("\u{30D}\u{30E}\u{304}\u{305}\u{33F}\u{311}\u{306}".chars())
            })
            .collect();
        let tamed = tame(&zalgo);
        assert_eq!(tamed.chars().filter(|&c| is_combining_mark(c)).count(), 12);
        let letters: String = tamed.chars().filter(|&c| !is_combining_mark(c)).collect();
        assert_eq!(letters, "Привіт");
    }

    #[test]
    fn a_glued_grapheme_is_cut_without_a_dangling_joiner() {
        let glued = format!("a{}", "\u{200D}a".repeat(50));
        let tamed = tame(&glued);
        assert!(tamed.chars().count() <= MAX_CODE_POINTS_PER_GRAPHEME);
        assert!(!tamed.ends_with(ZWJ));
    }

    #[test]
    fn floods_are_bounded() {
        let thousand = "😀".repeat(1000);
        assert_eq!(tame(&thousand), thousand, "a thousand emoji stay whole");
        let smiles = tame(&"😀".repeat(2500));
        assert_eq!(smiles.chars().count(), MAX_EMOJI);
        let pictures = tame(&":ab:".repeat(2500));
        assert_eq!(pictures.matches(":ab:").count(), MAX_EMOJI);
        let lines = tame(&"рядок\n".repeat(5000));
        assert_eq!(lines.matches('\n').count(), MAX_LINES - 1);
        let solid = tame(&"ж".repeat(20_000));
        assert!(solid.len() <= MAX_BYTES && solid.chars().all(|c| c == 'ж'));
        let flags = tame(&"🇺🇦".repeat(5000));
        assert_eq!(flags.chars().count() % 2, 0, "a flag is never halved");
    }

    #[test]
    fn direction_controls_go_and_joiners_stay() {
        let mixed = "оплата \u{202E}txt.exe\u{202C} і \u{2067}שלום\u{2069}, ❤\u{FE0F}, 👩\u{200D}💻\u{200F}";
        assert_eq!(
            tame(mixed),
            "оплата txt.exe і שלום, ❤\u{FE0F}, 👩\u{200D}💻"
        );
        assert_eq!(tame("a\u{0}b\r\nc\u{7}"), "ab\nc");
    }

    #[test]
    fn a_mark_on_a_line_break_does_not_hide_it() {
        let lines = tame(&"рядок\n\u{FE0F}".repeat(100));
        assert_eq!(lines.matches('\n').count(), MAX_LINES - 1);
        let lines = tame(&"\n\u{301}\u{200D}".repeat(100));
        assert_eq!(lines.matches('\n').count(), MAX_LINES - 1);
    }

    /// Text built from what [`tame`] treats specially: marks, joiners, skin tones, halves of
    /// flags, `:code:` pictures, line breaks, controls and direction controls.
    fn tricky_text() -> impl Strategy<Value = String> {
        "[aж :b_\n\r\u{0}\u{7}\u{300}\u{301}\u{200D}\u{FE0F}\u{1F3FB}\u{1F1E6}\u{1F1FA}\u{202E}\u{2066}😀👍\u{E0067}]{0,400}"
    }

    /// What every tamed message holds to, whatever came in (В-714 fuzzing, В-701 limits).
    fn check_tamed(input: &str) -> Result<(), TestCaseError> {
        let tamed = tame(input);
        prop_assert!(tamed.len() <= MAX_BYTES);
        prop_assert!(tamed.matches('\n').count() < MAX_LINES);
        prop_assert!(
            tamed
                .chars()
                .all(|c| c == '\n' || !(c.is_control() || is_direction_control(c))),
            "{tamed:?}"
        );
        let mut marks = 0;
        for c in tamed.chars() {
            marks = if is_combining_mark(c) { marks + 1 } else { 0 };
            prop_assert!(marks <= MAX_MARKS_PER_LETTER, "{tamed:?}");
        }
        prop_assert_eq!(tame(&tamed), tamed, "taming twice changes the message");
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(3000))]

        #[test]
        fn tricky_text_is_tamed(text in tricky_text()) {
            check_tamed(&text)?;
        }

        #[test]
        fn any_text_is_tamed(text in any::<String>()) {
            check_tamed(&text)?;
        }

        /// Plain short text without controls or pictures is never touched.
        #[test]
        fn plain_text_stays(text in "[a-zA-Zа-яїієґ0-9 ,.!?'\n]{0,300}") {
            prop_assume!(text.matches('\n').count() < MAX_LINES);
            prop_assert_eq!(tame(&text), text);
        }
    }
}
