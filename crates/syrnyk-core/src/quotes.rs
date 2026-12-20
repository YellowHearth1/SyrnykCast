//! Quotes of the channel (В-03, В-15): memorable lines the team saves, and the bot shows on
//! `!цитата` (a random one) or `!цитата 12` (that one). A quote keeps its number for good, so a
//! number said on stream still finds it after others are removed.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Most quotes one channel keeps.
pub const MAX_QUOTES: usize = 1_000;
/// Longest quote.
pub const MAX_TEXT_CHARS: usize = 300;
/// What `{quote}` says while there are none.
pub const NONE_YET: &str = "Цитат ще немає.";

/// One saved quote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    /// Its number, from 1, never reused.
    pub number: u32,
    /// The words.
    pub text: String,
    /// Who saved it.
    pub added_by: String,
    /// The game on air when it was saved; empty when none was chosen.
    #[serde(default)]
    pub game: String,
    /// When it was saved.
    pub added_at_ms: u64,
}

/// Why a quote cannot be saved; the text is for whoever tried.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum QuoteError {
    /// Nothing to save.
    #[error("Напишіть текст цитати після команди.")]
    Empty,
    /// Too long.
    #[error("Цитата довша за {MAX_TEXT_CHARS} знаків.")]
    TooLong,
    /// The list is full.
    #[error("Можна мати щонайбільше {MAX_QUOTES} цитат.")]
    TooMany,
}

/// All quotes of the channel, with the number the next one gets.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    /// Quotes, oldest first.
    pub quotes: Vec<Quote>,
    /// Highest number ever given; the next quote gets one more.
    pub last_number: u32,
}

impl Book {
    /// Adds a quote with the next number and returns that number.
    ///
    /// # Errors
    /// An empty or long text, or a full list.
    pub fn add(
        &mut self,
        text: &str,
        added_by: &str,
        game: &str,
        now_ms: u64,
    ) -> Result<u32, QuoteError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(QuoteError::Empty);
        }
        if text.chars().count() > MAX_TEXT_CHARS {
            return Err(QuoteError::TooLong);
        }
        if self.quotes.len() >= MAX_QUOTES {
            return Err(QuoteError::TooMany);
        }
        self.last_number += 1;
        self.quotes.push(Quote {
            number: self.last_number,
            text: text.to_owned(),
            added_by: added_by.to_owned(),
            game: game.to_owned(),
            added_at_ms: now_ms,
        });
        Ok(self.last_number)
    }

    /// Removes the quote with this number. False when there is none.
    pub fn remove(&mut self, number: u32) -> bool {
        let before = self.quotes.len();
        self.quotes.retain(|quote| quote.number != number);
        self.quotes.len() != before
    }
}

/// How a quote reads in the chat: `#12: «Текст» (Hitman)`.
#[must_use]
pub fn line(quote: &Quote) -> String {
    if quote.game.is_empty() {
        format!("#{}: «{}»", quote.number, quote.text)
    } else {
        format!("#{}: «{}» ({})", quote.number, quote.text, quote.game)
    }
}

/// What `{quote}` stands for: the quote whose number follows the command, or one picked by
/// `random` when no number does.
#[must_use]
pub fn answer(list: &[Quote], args: &str, random: u64) -> String {
    if let Ok(number) = args.trim().trim_start_matches('#').parse::<u32>() {
        return list
            .iter()
            .find(|quote| quote.number == number)
            .map_or_else(|| format!("Цитати #{number} немає."), line);
    }
    let Some(len) = u64::try_from(list.len()).ok().filter(|len| *len > 0) else {
        return NONE_YET.to_owned();
    };
    let index = usize::try_from(random % len).unwrap_or(0);
    line(&list[index])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn numbers_stay_with_their_quotes() {
        let mut book = Book::default();
        assert_eq!(answer(&book.quotes, "", 7), NONE_YET);
        assert_eq!(
            book.add("  Я не впав, це тактика ", "Олена", "Hitman", 1),
            Ok(1)
        );
        assert_eq!(book.add("Ще одна", "Тарас", "", 2), Ok(2));
        assert_eq!(book.add(" ", "Тарас", "", 3), Err(QuoteError::Empty));
        assert_eq!(
            book.add(&"а".repeat(MAX_TEXT_CHARS + 1), "Тарас", "", 3),
            Err(QuoteError::TooLong)
        );
        assert_eq!(
            answer(&book.quotes, "1", 0),
            "#1: «Я не впав, це тактика» (Hitman)"
        );
        assert_eq!(answer(&book.quotes, "#2", 0), "#2: «Ще одна»");
        assert_eq!(answer(&book.quotes, "9", 0), "Цитати #9 немає.");
        assert_eq!(answer(&book.quotes, "", 3), "#2: «Ще одна»");
        // A removed quote leaves a gap; the next one does not take its number.
        assert!(book.remove(2));
        assert!(!book.remove(2));
        assert_eq!(book.add("Третя", "Олена", "", 4), Ok(3));
        assert_eq!(answer(&book.quotes, "2", 0), "Цитати #2 немає.");
    }

    #[test]
    fn a_full_list_takes_no_more() {
        let mut book = Book::default();
        for _ in 0..MAX_QUOTES {
            book.add("x", "Олена", "", 0).unwrap();
        }
        assert_eq!(book.add("ще", "Олена", "", 0), Err(QuoteError::TooMany));
    }
}
