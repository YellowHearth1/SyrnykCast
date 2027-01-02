//! Search in the kept chat for moderators: by words, by a name, or everything one account wrote.
//!
//! SQLite compares only Latin letters without regard to case, so the words are compared here. The
//! chat is read from the newest message back in parts, each on the connection that only reads, and
//! one request looks through a limited number of messages: a chat of a million messages neither
//! holds up the site nor makes the moderator wait, they press «Шукати давніше» instead.

use crate::app::{App, AppError};
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, params_from_iter};
use serde::Serialize;
use std::sync::Arc;
use syrnyk_core::chat::Platform;

/// Messages one answer holds.
const FOUND_PER_PAGE: usize = 30;
/// Messages read at once.
const PART: usize = 2_000;
/// Messages one request looks through at most.
const LOOKED_PER_PAGE: usize = 40_000;
/// The longest search, in characters.
pub const MAX_QUERY_CHARS: usize = 100;

/// A message as the search shows it: enough to recognise it and to open its author's card.
#[derive(Debug, Serialize)]
pub struct Found {
    /// Unified id, which also deletes it.
    pub id: String,
    /// Where it was written.
    pub platform: Platform,
    /// The author's account there.
    pub author_id: String,
    /// The author's name at that time.
    pub author: String,
    /// The author's profile on the site, when there is one.
    pub person_id: Option<String>,
    /// What was written.
    pub text: String,
    /// Kept from ordinary viewers.
    pub hidden: bool,
    /// When, Unix milliseconds.
    pub sent_at_ms: i64,
}

/// Messages found, the newest first, and where to go on from.
#[derive(Debug, Serialize)]
pub struct Page {
    /// At most [`FOUND_PER_PAGE`].
    pub messages: Vec<Found>,
    /// Given back as `before` to look further; `None` when the whole chat was looked through.
    pub next: Option<String>,
    /// The time of the oldest message looked at, Unix milliseconds.
    pub until_ms: Option<i64>,
}

/// What to look for. Empty words match everything.
#[derive(Debug, Default)]
pub struct Search {
    words: Vec<String>,
    account: Option<(Platform, String)>,
}

/// The place in the chat a search stopped at: the time of a message and its row, because several
/// may have come in the same millisecond.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place(i64, i64);

impl Place {
    const NEWEST: Self = Self(i64::MAX, i64::MAX);

    fn parse(text: &str) -> Option<Self> {
        let (at, row) = text.split_once('.')?;
        Some(Self(at.parse().ok()?, row.parse().ok()?))
    }

    fn write(self) -> String {
        format!("{}.{}", self.0, self.1)
    }
}

/// Letters compared without regard to case, and every apostrophe as the plain one.
fn fold(text: &str) -> String {
    text.to_lowercase().replace(['’', 'ʼ', '`', '‘'], "'")
}

impl Search {
    /// Every word of `query` has to be in a message or in its author's name, in any order; with
    /// `account`, only messages of that account count.
    #[must_use]
    pub fn new(query: &str, account: Option<(Platform, String)>) -> Self {
        let query: String = query.chars().take(MAX_QUERY_CHARS).collect();
        Self {
            words: fold(&query).split_whitespace().map(str::to_owned).collect(),
            account,
        }
    }

    /// Nothing was asked for.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.account.is_none()
    }

    fn matches(&self, name: &str, handle: &str, text: &str) -> bool {
        if self.words.is_empty() {
            return true;
        }
        let whole = fold(&format!("{name}\n{handle}\n{text}"));
        self.words.iter().all(|word| whole.contains(word))
    }
}

/// One part of the chat looked through on the blocking thread.
struct Part {
    found: Vec<Found>,
    /// The last message looked at; `None` when there was none.
    stopped: Option<Place>,
    looked: usize,
}

fn look_through(
    db: &Connection,
    search: &Search,
    from: Place,
    wanted: usize,
) -> rusqlite::Result<Part> {
    let mut values: Vec<SqlValue> = vec![from.0.into(), from.1.into()];
    let mut only = "";
    if let Some((platform, author)) = &search.account {
        only = "AND platform = ?3 AND author_id = ?4";
        values.push(platform.as_str().to_owned().into());
        values.push(author.clone().into());
    }
    let mut statement = db.prepare_cached(&format!(
        "SELECT sent_at, rowid, platform, author_name, author_handle, text, id, author_id, person_id, hidden
         FROM messages WHERE (sent_at, rowid) < (?1, ?2) AND deleted_at IS NULL AND notice IS NULL {only}
         ORDER BY sent_at DESC, rowid DESC LIMIT {PART}"
    ))?;
    let mut rows = statement.query(params_from_iter(values))?;
    let mut part = Part {
        found: Vec::new(),
        stopped: None,
        looked: 0,
    };
    while part.found.len() < wanted
        && let Some(row) = rows.next()?
    {
        let sent_at_ms = row.get(0)?;
        part.stopped = Some(Place(sent_at_ms, row.get(1)?));
        part.looked += 1;
        // A platform this version does not know was written by a newer one.
        let Some(platform) = Platform::parse(&row.get::<_, String>(2)?) else {
            continue;
        };
        let (author, text): (String, String) = (row.get(3)?, row.get(5)?);
        let handle: Option<String> = row.get(4)?;
        if search.matches(&author, handle.as_deref().unwrap_or_default(), &text) {
            part.found.push(Found {
                id: row.get(6)?,
                platform,
                author_id: row.get(7)?,
                author,
                person_id: row.get(8)?,
                text,
                hidden: row.get(9)?,
                sent_at_ms,
            });
        }
    }
    Ok(part)
}

/// Looks through the chat from the newest message, or from where an earlier answer stopped.
/// Deleted messages and channel events are not among the answers.
///
/// # Errors
/// Fails on database errors.
pub async fn find(app: &App, search: Search, before: Option<&str>) -> Result<Page, AppError> {
    let search = Arc::new(search);
    let mut place = before.and_then(Place::parse).unwrap_or(Place::NEWEST);
    let mut page = Page {
        messages: Vec::new(),
        next: None,
        until_ms: None,
    };
    let mut looked = 0;
    loop {
        let wanted = FOUND_PER_PAGE - page.messages.len();
        let asked = Arc::clone(&search);
        let part = app
            .db
            .read(move |db| look_through(db, &asked, place, wanted))
            .await?;
        page.messages.extend(part.found);
        looked += part.looked;
        if let Some(stopped) = part.stopped {
            place = stopped;
            page.until_ms = Some(stopped.0);
        }
        let full = page.messages.len() >= FOUND_PER_PAGE;
        if !full && part.looked < PART {
            return Ok(page);
        }
        if full || looked >= LOOKED_PER_PAGE {
            page.next = Some(place.write());
            return Ok(page);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_match_in_any_case_and_order_and_in_the_name() {
        let search = Search::new("  КРИПТА олена ", None);
        assert!(search.matches("Олена", "", "купуйте крипту… Крипта!"));
        assert!(!search.matches("Тарас", "", "крипта"));
        assert!(Search::new("п'ять", None).matches("", "", "П’ЯТЬ хвилин"));
        assert!(Search::new("sofia_ua", None).matches("Софія", "Sofia_UA", "привіт"));
        assert!(Search::new("", None).is_empty());
        assert!(!Search::new("", Some((Platform::Twitch, "1".into()))).is_empty());
    }

    #[test]
    fn a_place_reads_back_and_nonsense_does_not() {
        let place = Place(1_767_225_600_000, 42);
        assert_eq!(Place::parse(&place.write()), Some(place));
        for wrong in [
            "",
            "1",
            "1.",
            ".2",
            "a.b",
            "1.2.3",
            "99999999999999999999.1",
        ] {
            assert_eq!(Place::parse(wrong), None, "{wrong}");
        }
    }
}
