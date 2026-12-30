//! Chapters of recordings, as on Twitch: one by itself wherever the game changed, and one wherever
//! the streamer or an editor marked a moment (`/marker` in the chat, a button in the Studio).
//!
//! A mark holds a moment and a few words, not a recording: a recording is a stretch of time, and
//! whatever was marked within it becomes its chapters. The marks go with the recordings.

use crate::app::{App, AppError};
use crate::recordings;
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;
use tokio::sync::Mutex;

const SETTING: &str = "recording_marks";
/// Marks kept at most; the oldest go first.
const KEPT: usize = 2_000;
/// Marks one recording may show, so a finger stuck on the button does not fill the page.
const SHOWN: usize = 200;
/// Characters of a mark's name.
pub const NAME_CHARS: usize = 100;
/// A game named this soon is the one the recording began with, in seconds.
const BEGINNING: f64 = 5.0;
/// The moment is over by the time somebody has marked it.
const BEFORE_MS: i64 = 10_000;
/// A broadcast may begin this long before its recording (the recording was switched on later), and
/// marks this young wait for their recording to be finished and listed.
const NEAR_MS: i64 = 48 * 60 * 60 * 1_000;

/// One marked moment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Mark {
    /// Unix milliseconds.
    at: i64,
    /// The game that began; otherwise somebody marked the moment.
    #[serde(default)]
    game: bool,
    /// The game or the name; empty without one.
    name: String,
}

/// A chapter of a recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Chapter {
    /// Seconds from the recording's start.
    pub at: f64,
    /// A game began here.
    pub game: bool,
    /// The game or the name given to the moment; may be empty.
    pub name: String,
}

/// One change of the list at a time.
static TURN: Mutex<()> = Mutex::const_new(());

async fn marks(app: &App) -> Result<Vec<Mark>, AppError> {
    Ok(app.load_setting(SETTING).await?.unwrap_or_default())
}

/// Leaves out the marks no recording needs; those made after `since` still wait for theirs.
fn needed(marks: Vec<Mark>, recordings: &[(i64, i64)], since: i64) -> Vec<Mark> {
    let mut marks: Vec<Mark> = marks
        .into_iter()
        .filter(|mark| {
            mark.at > since
                || recordings
                    .iter()
                    .any(|(start, end)| (start - NEAR_MS..=*end).contains(&mark.at))
        })
        .collect();
    marks.sort_by_key(|mark| mark.at);
    let extra = marks.len().saturating_sub(KEPT);
    marks.drain(..extra);
    marks
}

async fn store(app: &App, marks: Vec<Mark>) -> Result<(), AppError> {
    let stretches: Vec<(i64, i64)> = recordings::list(app)
        .await?
        .iter()
        // The length of a recording cut short by a power cut is not known.
        .map(|recording| {
            let length = match recording.duration_ms {
                0 => NEAR_MS,
                known => known,
            };
            (recording.started_at, recording.started_at + length)
        })
        .collect();
    let now = now_ms();
    let since = app.broadcast.now().map_or(now, |(started, _)| started) - NEAR_MS;
    app.save_setting(SETTING, &needed(marks, &stretches, since))
        .await
}

/// Notes the game of a running broadcast when it differs from the one noted last. Called when a
/// broadcast begins and whenever the game may have changed, with recordings off too: they can be
/// switched on in the middle of a broadcast. A broadcast goes on without its chapter when the
/// database fails.
pub async fn note_game(app: &App, began: bool) {
    if let Err(error) = try_note_game(app, began).await {
        tracing::warn!(%error, "the recording's chapter was not noted");
    }
}

async fn try_note_game(app: &App, began: bool) -> Result<(), AppError> {
    if !began && app.broadcast.now().is_none() {
        return Ok(());
    }
    let name = app.site().game_title.clone();
    let _turn = TURN.lock().await;
    let mut marks = marks(app).await?;
    let last = marks.iter().rev().find(|mark| mark.game);
    if !began && last.is_some_and(|mark| mark.name == name) {
        return Ok(());
    }
    marks.push(Mark {
        at: now_ms(),
        game: true,
        name,
    });
    store(app, marks).await
}

/// Why a moment was not marked; the text is for whoever asked.
#[derive(Debug, thiserror::Error)]
pub enum MarkError {
    /// Nothing is on the air.
    #[error("Зараз немає етеру: позначити можна лише момент, який іде.")]
    NotLive,
    /// Broadcasts are not recorded.
    #[error(
        "Записи етерів вимкнено, тож розділу не буде де показати. Їх вмикають у «Трансляція» → «Записи етерів»."
    )]
    NotRecorded,
    /// Internal failure.
    #[error(transparent)]
    Internal(#[from] AppError),
}

/// One line without control characters, as long as a chapter's name may be.
fn cleaned(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words
        .join(" ")
        .chars()
        .filter(|character| !character.is_control())
        .take(NAME_CHARS)
        .collect()
}

/// Marks the moment that has just passed and returns it.
///
/// # Errors
/// [`MarkError`] when nothing is being recorded.
pub async fn mark(app: &App, name: &str) -> Result<i64, MarkError> {
    let Some((started, _)) = app.broadcast.now() else {
        return Err(MarkError::NotLive);
    };
    if !recordings::settings(app).await?.enabled {
        return Err(MarkError::NotRecorded);
    }
    let _turn = TURN.lock().await;
    let mut marks = marks(app).await?;
    let mut at = (now_ms() - BEFORE_MS).max(started);
    // The moment is also the mark's name for taking it back.
    while marks.iter().any(|mark| mark.at == at) {
        at += 1;
    }
    marks.push(Mark {
        at,
        game: false,
        name: cleaned(name),
    });
    store(app, marks).await?;
    Ok(at)
}

/// Takes a marked moment back. False when there is none.
///
/// # Errors
/// Fails when the database fails.
pub async fn unmark(app: &App, at: i64) -> Result<bool, AppError> {
    let _turn = TURN.lock().await;
    let mut marks = marks(app).await?;
    let before = marks.len();
    marks.retain(|mark| mark.game || mark.at != at);
    let found = marks.len() < before;
    if found {
        store(app, marks).await?;
    }
    Ok(found)
}

/// The chapters of a recording that began at `started_at` and lasts `length` seconds.
///
/// # Errors
/// Fails when the database fails.
pub async fn of_recording(
    app: &App,
    started_at: i64,
    length: f64,
) -> Result<Vec<Chapter>, AppError> {
    Ok(chapters(&marks(app).await?, started_at, length))
}

fn chapters(marks: &[Mark], started_at: i64, length: f64) -> Vec<Chapter> {
    let mut found: Vec<Chapter> = Vec::new();
    let mut game: Option<&str> = None;
    for mark in marks.iter().filter(|mark| mark.at > started_at - NEAR_MS) {
        let at = (mark.at - started_at) as f64 / 1000.0;
        if at >= length || found.len() == SHOWN {
            break;
        }
        let mut chapter = Chapter {
            at: at.max(0.0),
            game: mark.game,
            name: mark.name.clone(),
        };
        if mark.game && at < BEGINNING {
            // Whatever was played when the recording began is its first chapter.
            chapter.at = 0.0;
            game = Some(&mark.name);
            found.retain(|chapter| !chapter.game);
            found.insert(0, chapter);
            continue;
        }
        if at < 0.0 {
            continue;
        }
        if mark.game && game == Some(&mark.name) {
            continue;
        }
        if mark.game {
            game = Some(&mark.name);
        }
        found.push(chapter);
    }
    // One game from beginning to end divides nothing.
    if found.len() == 1 && found[0].game && found[0].at == 0.0 {
        found.clear();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: i64 = 1_800_000_000_000;

    fn mark(second: i64, game: bool, name: &str) -> Mark {
        Mark {
            at: START + second * 1_000,
            game,
            name: name.into(),
        }
    }

    fn shown(marks: &[Mark], length: f64) -> Vec<(f64, bool, String)> {
        chapters(marks, START, length)
            .into_iter()
            .map(|chapter| (chapter.at, chapter.game, chapter.name))
            .collect()
    }

    #[test]
    fn a_new_game_and_a_marked_moment_begin_a_chapter() {
        let marks = [
            mark(-90_000, true, "Давня"),
            mark(-3, true, "Hitman"),
            mark(600, false, "перша перемога"),
            mark(700, true, "Hitman"),
            mark(1_200, true, ""),
            mark(1_800, true, "Stalker"),
            mark(4_000, false, "після запису"),
        ];
        assert_eq!(
            shown(&marks, 3_600.0),
            [
                (0.0, true, "Hitman".into()),
                (600.0, false, "перша перемога".into()),
                (1_200.0, true, String::new()),
                (1_800.0, true, "Stalker".into()),
            ]
        );
    }

    #[test]
    fn a_recording_of_one_game_has_no_chapters_and_a_lone_moment_is_one() {
        assert_eq!(shown(&[mark(-3, true, "Hitman")], 3_600.0), []);
        assert_eq!(shown(&[], 3_600.0), []);
        assert_eq!(
            shown(&[mark(30, false, "")], 3_600.0),
            [(30.0, false, String::new())]
        );
        // Recordings were switched on after the game had begun.
        assert_eq!(
            shown(&[mark(900, true, "Stalker")], 3_600.0),
            [(900.0, true, "Stalker".into())]
        );
        assert_eq!(
            shown(
                &[
                    mark(1, true, "Hitman"),
                    mark(2, true, ""),
                    mark(900, true, "Stalker")
                ],
                3_600.0
            ),
            [(0.0, true, String::new()), (900.0, true, "Stalker".into())]
        );
        let many: Vec<Mark> = (0..500).map(|second| mark(second, false, "x")).collect();
        assert_eq!(shown(&many, 3_600.0).len(), SHOWN);
    }

    #[test]
    fn marks_go_with_their_recordings() {
        let now = START + 100 * NEAR_MS;
        let recordings = [(START, START + 3_600_000)];
        let kept = needed(
            vec![
                mark(1_200, false, "у записі"),
                mark(10_000, false, "запису вже немає"),
                Mark {
                    at: now - 5_000,
                    ..mark(0, false, "щойно")
                },
                mark(-5, true, "гра на початку"),
            ],
            &recordings,
            now - NEAR_MS,
        );
        let names: Vec<&str> = kept.iter().map(|mark| mark.name.as_str()).collect();
        assert_eq!(names, ["гра на початку", "у записі", "щойно"]);
        let many = (0..5_000).map(|second| mark(second % 3_600, false, "x"));
        assert_eq!(needed(many.collect(), &recordings, now).len(), KEPT);
    }

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(cleaned("  перша \n перемога\u{7} "), "перша перемога");
        assert_eq!(cleaned(&"ї".repeat(500)).chars().count(), NAME_CHARS);
    }
}
