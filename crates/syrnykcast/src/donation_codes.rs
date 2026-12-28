//! What a viewer chooses for a jar top-up with a code in its comment (В-578, В-629): a GIF from the
//! channel's stickers, a sound from the streamer's list, an answer in the running poll or a piece of
//! a YouTube video. The codes themselves are in `syrnyk-core/src/donation_codes.rs`.
//!
//! The money never depends on the choice: a donation is counted first, and a wrong, used or expired
//! code only leaves it an ordinary one. Nothing is guessed, no file is taken from a viewer, and a
//! video goes through the queue of requests with all its checks, once when it is chosen and once
//! more when the donation comes. The panel shows what became of the last codes.

use crate::app::{App, AppError};
use crate::media_requests::{self as requests, FromDonation, Refusal};
use crate::people::Viewer;
use crate::votes::VoteError;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;
use syrnyk_core::alerts::Sound;
use syrnyk_core::chat::NoticeChoice;
use syrnyk_core::donation_codes::{
    self as rules, COMMENT_CHARS, ChoiceSettings, Comment, Kind, MAX_SOUNDS, SettingsError,
};
use syrnyk_core::media_requests::{MIN_FRAGMENT_S, format_time, fragment};

/// Settings key of [`ChoiceSettings`].
const KEY: &str = "donation_choice";
/// Settings key of the last codes and what became of them.
const LAST_KEY: &str = "donation_choice_last";
/// How many of them the panel shows.
const LAST_SHOWN: usize = 20;
/// How long a video's code works.
const VIDEO_CODE_MS: i64 = 24 * 60 * 60 * 1000;
/// How long an expired code is remembered, so that the panel can say it expired.
const REMEMBER_EXPIRED_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Codes for videos one person may have at once without using them.
const MAX_WAITING_VIDEOS: i64 = 10;
/// Tries to find a number nobody has; 28.6 million numbers make even a second one rare.
const TRIES: usize = 20;

/// Why a choice was refused; the text is for the person who made it.
#[derive(Debug, thiserror::Error)]
pub enum ChoiceError {
    /// The streamer has not opened this choice.
    #[error("Зараз на цьому каналі не можна вибрати відео для донату.")]
    Off,
    /// The piece is longer than the streamer allows.
    #[error("Уривок може тривати до {0}.")]
    TooLong(String),
    /// Too many codes without a donation.
    #[error(
        "У вас уже {MAX_WAITING_VIDEOS} кодів, якими ви ще не скористалися. Кожен діє добу: скористайтеся одним із них або зачекайте."
    )]
    TooManyCodes,
    /// The queue of requests refuses the video.
    #[error(transparent)]
    Video(Refusal),
    /// Wrong settings.
    #[error(transparent)]
    Settings(#[from] SettingsError),
    /// A sound without a name.
    #[error("Дайте звукові назву: її побачать глядачі.")]
    SoundName,
    /// No sound chosen, or it is not in the library.
    #[error("Виберіть звук із бібліотеки або завантажте свій.")]
    Sound,
    /// The list is full.
    #[error("Звуків може бути до {MAX_SOUNDS}. Приберіть зайвий, щоб додати новий.")]
    TooManySounds,
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for ChoiceError {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

impl From<Refusal> for ChoiceError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::App(error) => Self::App(error),
            other => Self::Video(other),
        }
    }
}

/// A GIF viewers can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GifChoice {
    /// Its code; empty while the choice is off.
    pub code: String,
    /// The sticker's name.
    pub name: String,
    /// Content hash of the picture.
    pub hash: String,
    /// The picture moves.
    pub animated: bool,
    /// Viewers may choose it here.
    pub shown: bool,
}

/// A sound viewers can choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SoundChoice {
    /// Its code.
    pub code: String,
    /// Name for viewers.
    pub title: String,
    /// What plays.
    pub sound: Sound,
}

/// An answer of the running poll.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnswerChoice {
    /// Its code.
    pub code: String,
    /// Text.
    pub text: String,
}

/// What viewers can choose now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offer {
    /// The jar's title, may be empty.
    pub title: String,
    /// Where people top it up.
    pub url: String,
    /// Longest comment, characters.
    pub comment_chars: usize,
    /// GIFs; none when there are none to choose.
    pub gif: Option<ListOffer<GifChoice>>,
    /// Sounds.
    pub sound: Option<ListOffer<SoundChoice>>,
    /// The running poll.
    pub vote: Option<VoteOffer>,
    /// Pieces of videos.
    pub video: Option<VideoOffer>,
}

/// Things of one kind to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListOffer<T> {
    /// Smallest top-up that starts it, hryvnias.
    pub least: u32,
    /// The things.
    pub items: Vec<T>,
}

/// The running poll with a code for each answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoteOffer {
    /// Smallest top-up that votes, hryvnias.
    pub least: u32,
    /// Question.
    pub question: String,
    /// When it ends, Unix milliseconds.
    pub ends_at: i64,
    /// Answers.
    pub items: Vec<AnswerChoice>,
}

/// What a video may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct VideoOffer {
    /// Smallest top-up that orders it, hryvnias.
    pub least: u32,
    /// Shortest piece, seconds.
    pub min_s: i64,
    /// Longest piece, seconds.
    pub max_s: i64,
    /// Requests are taken during the stream only, and it is not running.
    pub waits_for_stream: bool,
}

/// A code for a piece of a video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VideoCode {
    /// The code.
    pub code: String,
    /// Title of the video.
    pub title: String,
    /// Where the piece starts, seconds.
    pub start_s: i64,
    /// Its length, seconds.
    pub seconds: i64,
    /// Until when the code works, Unix milliseconds.
    pub expires_at: i64,
}

/// One code of a donation and what became of it, for the streamer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outcome {
    /// When, Unix milliseconds.
    pub at: i64,
    /// What it stood for; none when the site does not know the code.
    pub kind: Option<Kind>,
    /// Name of the GIF, sound, answer or video.
    pub title: String,
    /// It worked.
    pub ok: bool,
    /// Why it did not.
    pub reason: String,
}

/// A donation whose comment is read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Paid<'a> {
    /// The donation's id on the site: whatever it starts, it starts once.
    pub id: &'a str,
    /// When it was paid, Unix milliseconds.
    pub at: i64,
    /// Its sum in whole hryvnias; none for a jar in another currency.
    pub hryvnias: Option<u32>,
    /// It gets an alert; an old one is only counted.
    pub alerted: bool,
}

/// What a code starts.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Act {
    Picture(String),
    Sound(Sound),
    Vote { poll: String, option: usize },
    Video(Video),
}

/// A piece of a video somebody chose.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Video {
    code: String,
    video_id: String,
    start_s: i64,
    seconds: i64,
    person: String,
}

/// One code read against the database: what it would start, or why it starts nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Planned {
    kind: Option<Kind>,
    title: String,
    act: Result<Act, String>,
}

/// A stored code.
struct Stored {
    code: String,
    kind: Kind,
    target: String,
    title: String,
    start: i64,
    seconds: i64,
    person: Option<String>,
    expires_at: Option<i64>,
    used_by: Option<String>,
}

/// The streamer's settings.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn settings(app: &App) -> Result<ChoiceSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Checks and saves the settings.
///
/// # Errors
/// Fails on a wrong value or when the settings cannot be written.
pub async fn save_settings(
    app: &App,
    actor: &str,
    settings: ChoiceSettings,
) -> Result<ChoiceSettings, ChoiceError> {
    let settings = rules::normalize(settings)?;
    app.save_setting(KEY, &settings).await?;
    app.audit(
        actor,
        "donation_choice_saved",
        "",
        if settings.enabled { "on" } else { "off" },
    )
    .await?;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    Ok(settings)
}

/// What became of the last codes, newest first.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn last(app: &App) -> Result<Vec<Outcome>, AppError> {
    Ok(app.load_setting(LAST_KEY).await?.unwrap_or_default())
}

/// The button «Поповнити банку» with a window of choices: the jar's title and address. None while
/// the choice is off, no jar is connected, its address is unknown, or the site is free.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn jar(app: &App) -> Result<Option<(String, String)>, AppError> {
    let settings = settings(app).await?;
    Ok(open_jar(app, &settings))
}

fn open_jar(app: &App, settings: &ChoiceSettings) -> Option<(String, String)> {
    if !settings.enabled || app.site().free_site {
        return None;
    }
    let page = crate::monobank::jar_page(app)?;
    let url = page
        .url
        .or_else(|| (!settings.jar_url.is_empty()).then(|| settings.jar_url.clone()))?;
    Some((page.title, url))
}

/// Everything viewers can choose now, with the codes; none while there is no window of choices.
///
/// # Errors
/// Fails when the database fails.
pub async fn offer(app: &App) -> Result<Option<Offer>, AppError> {
    let settings = settings(app).await?;
    let Some((title, url)) = open_jar(app, &settings) else {
        return Ok(None);
    };
    let video = if settings.video.on {
        let queue = requests::settings(app).await?;
        queue.enabled.then(|| VideoOffer {
            least: settings.video.least,
            min_s: MIN_FRAGMENT_S,
            max_s: settings.video_max_s,
            waits_for_stream: queue.only_live && !crate::lifecycle::public_status(app).live,
        })
    } else {
        None
    };
    let now = now_ms();
    let (gifs, sounds, vote) = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            forget_old(&transaction, now)?;
            let gifs = if settings.gif.on {
                let mut gifs = gifs(&transaction, &settings, now)?;
                gifs.retain(|gif| gif.shown);
                Some(ListOffer {
                    least: settings.gif.least,
                    items: gifs,
                })
            } else {
                None
            };
            let sounds = if settings.sound.on {
                Some(ListOffer {
                    least: settings.sound.least,
                    items: sounds(&transaction)?,
                })
            } else {
                None
            };
            let vote = if settings.vote.on {
                poll_offer(&transaction, settings.vote.least, now)?
            } else {
                None
            };
            transaction.commit()?;
            Ok((gifs, sounds, vote))
        })
        .await?;
    Ok(Some(Offer {
        title,
        url,
        comment_chars: COMMENT_CHARS,
        gif: gifs.filter(|list| !list.items.is_empty()),
        sound: sounds.filter(|list| !list.items.is_empty()),
        vote,
        video,
    }))
}

/// The stickers and sounds as the streamer's panel lists them.
///
/// # Errors
/// Fails when the database fails.
pub async fn library(app: &App) -> Result<(Vec<GifChoice>, Vec<SoundChoice>), AppError> {
    let settings = settings(app).await?;
    let now = now_ms();
    Ok(app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let lists = (gifs(&transaction, &settings, now)?, sounds(&transaction)?);
            transaction.commit()?;
            Ok(lists)
        })
        .await?)
}

/// A code nobody has yet.
fn free_code(db: &Connection) -> rusqlite::Result<String> {
    for _ in 0..TRIES {
        let random = crate::crypto::random_bytes::<4>()
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let code = rules::code_of(u32::from_le_bytes(random) % rules::CODES);
        let taken: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM donation_codes WHERE code = ?1)",
            [&code],
            |row| row.get(0),
        )?;
        if !taken {
            return Ok(code);
        }
    }
    Err(rusqlite::Error::QueryReturnedNoRows)
}

/// Codes that expired long ago go; used ones stay as long, so the panel can tell the two apart.
fn forget_old(db: &Connection, now: i64) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM donation_codes WHERE expires_at IS NOT NULL AND expires_at < ?1",
        [now - REMEMBER_EXPIRED_MS],
    )
    .map(|_| ())
}

/// Every sticker of the channel but the banned ones, each with its code. A code belongs to the
/// sticker's name and never changes, so a printed list stays right when the picture is replaced.
fn gifs(db: &Connection, settings: &ChoiceSettings, now: i64) -> rusqlite::Result<Vec<GifChoice>> {
    let mut gifs = {
        let mut statement = db.prepare(
            "SELECT s.name, s.hash, s.animated, COALESCE(c.code, '') FROM stickers s
             LEFT JOIN donation_codes c ON c.kind = 'gif' AND c.target = s.name
             WHERE s.hash NOT IN (SELECT hash FROM sticker_ban_files)
             ORDER BY lower(s.name)",
        )?;
        statement
            .query_map([], |row| {
                let name: String = row.get(0)?;
                Ok(GifChoice {
                    shown: settings.hidden_gifs.binary_search(&name).is_err(),
                    name,
                    hash: row.get(1)?,
                    animated: row.get(2)?,
                    code: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    if settings.enabled && settings.gif.on {
        for gif in gifs.iter_mut().filter(|gif| gif.code.is_empty()) {
            gif.code = free_code(db)?;
            db.execute(
                "INSERT INTO donation_codes (code, kind, target, created_at) VALUES (?1, 'gif', ?2, ?3)",
                params![gif.code, gif.name, now],
            )?;
        }
    }
    Ok(gifs)
}

/// The streamer's sounds in the order they were added.
fn sounds(db: &Connection) -> rusqlite::Result<Vec<SoundChoice>> {
    let mut statement = db.prepare(
        "SELECT code, title, target FROM donation_codes WHERE kind = 'sound' ORDER BY created_at, rowid",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(code, title, target)| {
            Some(SoundChoice {
                code,
                title,
                sound: serde_json::from_str(&target).ok()?,
            })
        })
        .collect())
}

/// The running poll with a code for each answer.
fn poll_offer(db: &Connection, least: u32, now: i64) -> rusqlite::Result<Option<VoteOffer>> {
    let Some(poll) = crate::votes::open_poll(db, now)? else {
        return Ok(None);
    };
    let mut items = Vec::with_capacity(poll.options.len());
    for (option, text) in (0_i64..).zip(poll.options) {
        let known: Option<String> = db
            .query_row(
                "SELECT code FROM donation_codes WHERE kind = 'vote' AND target = ?1 AND start = ?2",
                params![poll.id, option],
                |row| row.get(0),
            )
            .optional()?;
        let code = match known {
            Some(code) => code,
            None => {
                let code = free_code(db)?;
                db.execute(
                    "INSERT INTO donation_codes (code, kind, target, title, start, created_at, expires_at)
                     VALUES (?1, 'vote', ?2, ?3, ?4, ?5, ?6)",
                    params![code, poll.id, text, option, now, poll.ends_at],
                )?;
                code
            }
        };
        items.push(AnswerChoice { code, text });
    }
    Ok(Some(VoteOffer {
        least,
        question: poll.question,
        ends_at: poll.ends_at,
        items,
    }))
}

/// Adds a sound to the streamer's list and gives it a code that stays.
///
/// # Errors
/// Refuses a sound without a name, one that is not in the library, and a full list.
pub async fn add_sound(
    app: &App,
    actor: &str,
    title: &str,
    sound: Sound,
) -> Result<SoundChoice, ChoiceError> {
    let title = rules::sound_name(title).ok_or(ChoiceError::SoundName)?;
    let sound = syrnyk_core::alerts::checked_sound(sound).map_err(|_| ChoiceError::Sound)?;
    if sound == Sound::None {
        return Err(ChoiceError::Sound);
    }
    let target = serde_json::to_string(&sound).map_err(AppError::from)?;
    let now = now_ms();
    let name = title.clone();
    let code = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let count: i64 = transaction.query_row(
                "SELECT COUNT(*) FROM donation_codes WHERE kind = 'sound'",
                [],
                |row| row.get(0),
            )?;
            if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_SOUNDS {
                return Ok(None);
            }
            let code = free_code(&transaction)?;
            transaction.execute(
                "INSERT INTO donation_codes (code, kind, target, title, created_at) VALUES (?1, 'sound', ?2, ?3, ?4)",
                params![code, target, name, now],
            )?;
            transaction.commit()?;
            Ok(Some(code))
        })
        .await?
        .ok_or(ChoiceError::TooManySounds)?;
    app.audit(actor, "donation_sound_added", &title, "").await?;
    Ok(SoundChoice { code, title, sound })
}

/// Takes a sound off the list; its code stops working. Returns `false` for an unknown one.
///
/// # Errors
/// Fails when the database fails.
pub async fn remove_sound(app: &App, actor: &str, code: String) -> Result<bool, AppError> {
    let title: Option<String> = app
        .db
        .run(move |db| {
            db.query_row(
                "DELETE FROM donation_codes WHERE code = ?1 AND kind = 'sound' RETURNING title",
                [&code],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    if let Some(title) = &title {
        app.audit(actor, "donation_sound_removed", title, "")
            .await?;
    }
    Ok(title.is_some())
}

/// A code for a piece of a video the viewer chose. It works once, for a day; asking for the same
/// piece again gives the same code.
///
/// # Errors
/// Refuses while the choice is off, a wrong link or length, a person who may not order videos, and
/// too many codes without a donation.
pub async fn choose_video(
    app: &App,
    viewer: &Viewer,
    link: &str,
    start_s: i64,
    end_s: i64,
) -> Result<VideoCode, ChoiceError> {
    let settings = settings(app).await?;
    if !settings.video.on || open_jar(app, &settings).is_none() {
        return Err(ChoiceError::Off);
    }
    let queue = requests::open_for(app, Some(&viewer.id)).await?;
    let piece = fragment(start_s, end_s).map_err(Refusal::from)?;
    if piece.seconds() > settings.video_max_s {
        return Err(ChoiceError::TooLong(format_time(settings.video_max_s)));
    }
    let found = requests::preview(app, link).await?;
    let person = viewer.id.clone();
    let now = now_ms();
    let title = if found.title.is_empty() {
        found.video_id.clone()
    } else {
        found.title
    };
    app.db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            if let Err(refusal) = requests::room(&transaction, &queue, Some(&person))? {
                return Ok(Err(refusal.into()));
            }
            forget_old(&transaction, now)?;
            let same: Option<(String, i64)> = transaction
                .query_row(
                    "SELECT code, expires_at FROM donation_codes WHERE kind = 'video' AND person_id = ?1
                       AND target = ?2 AND start = ?3 AND seconds = ?4 AND used_by IS NULL AND expires_at > ?5",
                    params![person, found.video_id, piece.start_s, piece.seconds(), now + VIDEO_CODE_MS / 2],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let (code, expires_at) = if let Some(same) = same {
                same
            } else {
                let waiting: i64 = transaction.query_row(
                    "SELECT COUNT(*) FROM donation_codes WHERE kind = 'video' AND person_id = ?1
                       AND used_by IS NULL AND expires_at > ?2",
                    params![person, now],
                    |row| row.get(0),
                )?;
                if waiting >= MAX_WAITING_VIDEOS {
                    return Ok(Err(ChoiceError::TooManyCodes));
                }
                let code = free_code(&transaction)?;
                let expires_at = now + VIDEO_CODE_MS;
                transaction.execute(
                    "INSERT INTO donation_codes (code, kind, target, title, start, seconds, person_id, created_at, expires_at)
                     VALUES (?1, 'video', ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![code, found.video_id, title, piece.start_s, piece.seconds(), person, now, expires_at],
                )?;
                (code, expires_at)
            };
            transaction.commit()?;
            Ok(Ok(VideoCode {
                code,
                title,
                start_s: piece.start_s,
                seconds: piece.seconds(),
                expires_at,
            }))
        })
        .await?
}

/// Reads the comment of a donation. While the choice is off the words stay as they came.
///
/// # Errors
/// Fails when the settings cannot be read.
pub(crate) async fn read(app: &App, comment: &str) -> Result<Comment, AppError> {
    if !app.site().free_site && settings(app).await?.enabled {
        return Ok(rules::read(comment));
    }
    Ok(Comment {
        text: comment.to_owned(),
        ..Comment::default()
    })
}

/// Starts what the codes of a counted donation stand for and returns what its alert shows. A
/// failure here is only noted: the donation itself is already counted and gets its ordinary line.
pub(crate) async fn start(app: &App, paid: Paid<'_>, comment: &Comment) -> Option<NoticeChoice> {
    if comment.codes.is_empty() && comment.typos == 0 {
        return None;
    }
    match try_start(app, paid, comment).await {
        Ok(choice) => choice,
        Err(error) => {
            tracing::warn!(%error, "the choice of a donation could not be started");
            None
        }
    }
}

async fn try_start(
    app: &App,
    paid: Paid<'_>,
    comment: &Comment,
) -> Result<Option<NoticeChoice>, AppError> {
    let mut choice = NoticeChoice::default();
    let mut outcomes = Vec::new();
    let mut video_plays = false;
    for planned in plan(app, paid, comment).await? {
        let done = match planned.act {
            Err(reason) => Err(reason),
            Ok(Act::Picture(hash)) => {
                choice.picture = Some(hash);
                Ok(())
            }
            Ok(Act::Sound(_)) if video_plays => Err(BESIDE_VIDEO.to_owned()),
            Ok(Act::Sound(sound)) => {
                choice.sound = Some(sound);
                Ok(())
            }
            Ok(Act::Vote { poll, option }) => {
                match crate::votes::vote_with_donation(app, paid.id.to_owned(), poll, option).await
                {
                    Ok(()) => Ok(()),
                    Err(VoteError::App(error)) => return Err(error),
                    Err(_) => Err(VOTE_OVER.to_owned()),
                }
            }
            Ok(Act::Video(video)) => {
                let done = order_video(app, paid, video).await?;
                video_plays = done.is_ok();
                done
            }
        };
        outcomes.push(Outcome {
            at: now_ms(),
            kind: planned.kind,
            title: planned.title,
            ok: done.is_ok(),
            reason: done.err().unwrap_or_default(),
        });
    }
    remember(app, outcomes).await?;
    Ok((choice != NoticeChoice::default()).then_some(choice))
}

/// What a comment with this sum would start, without starting anything: the check in the panel.
///
/// # Errors
/// Fails when the database fails.
pub async fn try_comment(
    app: &App,
    comment: &str,
    hryvnias: u32,
) -> Result<(String, Vec<Outcome>), AppError> {
    let comment = read(app, comment).await?;
    let now = now_ms();
    let paid = Paid {
        id: "",
        at: now,
        hryvnias: Some(hryvnias),
        alerted: true,
    };
    let mut video_plays = false;
    let mut outcomes = Vec::new();
    for planned in plan(app, paid, &comment).await? {
        let done = match planned.act {
            Err(reason) => Err(reason),
            Ok(Act::Sound(_)) if video_plays => Err(BESIDE_VIDEO.to_owned()),
            Ok(Act::Video(video)) => {
                let ready = match requests::open_for(app, Some(&video.person)).await {
                    Ok(queue) => {
                        let person = video.person;
                        app.db
                            .run(move |db| requests::room(db, &queue, Some(&person)))
                            .await?
                    }
                    Err(refusal) => Err(refusal),
                };
                match ready {
                    Ok(()) => {
                        video_plays = true;
                        Ok(())
                    }
                    Err(Refusal::App(error)) => return Err(error),
                    Err(refusal) => Err(crate::donatello_media::reason(&refusal)),
                }
            }
            Ok(_) => Ok(()),
        };
        outcomes.push(Outcome {
            at: now,
            kind: planned.kind,
            title: planned.title,
            ok: done.is_ok(),
            reason: done.err().unwrap_or_default(),
        });
    }
    Ok((comment.text, outcomes))
}

const VOTE_OVER: &str = "це голосування вже завершено";
const BESIDE_VIDEO: &str = "відео грає зі своїм звуком, тож звук поруч не вмикається";

/// Reads the codes of a comment against the database, a video first: whether it plays decides about
/// the sound beside it. A donation starts one thing of each kind, the first that can be started.
async fn plan(app: &App, paid: Paid<'_>, comment: &Comment) -> Result<Vec<Planned>, AppError> {
    let settings = settings(app).await?;
    let codes = comment.codes.clone();
    let (at, hryvnias, alerted) = (paid.at, paid.hryvnias, paid.alerted);
    let donation = paid.id.to_owned();
    let mut planned: Vec<Planned> = app
        .db
        .run(move |db| {
            let now = now_ms();
            let mut started: Vec<Kind> = Vec::new();
            let mut planned = Vec::with_capacity(codes.len());
            for code in &codes {
                let Some(stored) = find(db, code)? else {
                    planned.push(Planned {
                        kind: None,
                        title: String::new(),
                        act: Err("такого коду сайт не видавав, або його вже прибрано".to_owned()),
                    });
                    continue;
                };
                let kind = stored.kind;
                let rule = settings.rule(kind);
                let title = title_of(&stored);
                let act = if !rule.on {
                    Err("цей вибір вимкнено".to_owned())
                } else if started.contains(&kind) {
                    Err(match kind {
                        Kind::Gif => "один донат показує один GIF",
                        Kind::Sound => "один донат вмикає один звук",
                        Kind::Vote => "один донат дає один голос",
                        Kind::Video => "один донат ставить одне відео",
                    }
                    .to_owned())
                } else {
                    match hryvnias {
                        None => Err("банка не в гривнях".to_owned()),
                        Some(sum) if sum < rule.least => {
                            Err(format!("сума менша за {} ₴", rule.least))
                        }
                        Some(_) => act_of(db, &settings, stored, &donation, (at, now), alerted)?,
                    }
                };
                if act.is_ok() {
                    started.push(kind);
                }
                planned.push(Planned {
                    kind: Some(kind),
                    title,
                    act,
                });
            }
            Ok(planned)
        })
        .await?;
    planned.sort_by_key(|one| one.kind != Some(Kind::Video));
    planned.extend((0..comment.typos.min(3)).map(|_| Planned {
        kind: None,
        title: String::new(),
        act: Err("код із помилкою".to_owned()),
    }));
    Ok(planned)
}

fn find(db: &Connection, code: &str) -> rusqlite::Result<Option<Stored>> {
    Ok(db
        .query_row(
            "SELECT code, kind, target, title, start, seconds, person_id, expires_at, used_by
             FROM donation_codes WHERE code = ?1",
            [code],
            |row| {
                Ok(
                    Kind::from_key(&row.get::<_, String>(1)?).map(|kind| Stored {
                        code: row.get(0).unwrap_or_default(),
                        kind,
                        target: row.get(2).unwrap_or_default(),
                        title: row.get(3).unwrap_or_default(),
                        start: row.get(4).unwrap_or_default(),
                        seconds: row.get(5).unwrap_or_default(),
                        person: row.get(6).unwrap_or_default(),
                        expires_at: row.get(7).unwrap_or_default(),
                        used_by: row.get(8).unwrap_or_default(),
                    }),
                )
            },
        )
        .optional()?
        .flatten())
}

fn title_of(stored: &Stored) -> String {
    match stored.kind {
        Kind::Gif => stored.target.clone(),
        _ => stored.title.clone(),
    }
}

/// What a known code of an open kind starts. `at` is when the donation was paid and `now` when it is
/// read: a video's code is good if it was paid for in time, a vote only while the poll runs.
fn act_of(
    db: &Connection,
    settings: &ChoiceSettings,
    stored: Stored,
    donation: &str,
    (at, now): (i64, i64),
    alerted: bool,
) -> rusqlite::Result<Result<Act, String>> {
    let late = || Err("донат прийшов із запізненням, тож сповіщення вже немає".to_owned());
    Ok(match stored.kind {
        Kind::Gif | Kind::Sound if !alerted => late(),
        Kind::Gif => {
            let hash: Option<String> = db
                .query_row(
                    "SELECT hash FROM stickers WHERE name = ?1",
                    [&stored.target],
                    |row| row.get(0),
                )
                .optional()?;
            match hash {
                Some(hash) if crate::sticker_bans::banned(db, &hash, None)? => {
                    Err("цю картинку заборонили модератори".to_owned())
                }
                Some(hash) if settings.hidden_gifs.binary_search(&stored.target).is_err() => {
                    Ok(Act::Picture(hash))
                }
                _ => Err("цього GIF більше немає серед вибору".to_owned()),
            }
        }
        Kind::Sound => serde_json::from_str(&stored.target)
            .map(Act::Sound)
            .map_err(|_| "цього звуку більше немає".to_owned()),
        Kind::Vote => match crate::votes::open_poll(db, now)? {
            Some(poll) if poll.id == stored.target => Ok(Act::Vote {
                poll: poll.id,
                option: usize::try_from(stored.start).unwrap_or(usize::MAX),
            }),
            _ => Err(VOTE_OVER.to_owned()),
        },
        Kind::Video => {
            if stored
                .used_by
                .as_deref()
                .is_some_and(|used| used != donation)
            {
                Err("цей код уже спрацював".to_owned())
            } else if stored.expires_at.is_some_and(|until| until < at) {
                Err("минула доба, відколи код видано".to_owned())
            } else if let Some(person) = stored.person {
                Ok(Act::Video(Video {
                    code: stored.code,
                    video_id: stored.target,
                    start_s: stored.start,
                    seconds: stored.seconds.min(settings.video_max_s),
                    person,
                }))
            } else {
                Err("цей код нікому не належить".to_owned())
            }
        }
    })
}

/// Puts the chosen video in the queue. The code is taken first, so two donations sent at the same
/// moment cannot use it twice, and given back when the queue refuses: the viewer may send another.
async fn order_video(
    app: &App,
    paid: Paid<'_>,
    video: Video,
) -> Result<Result<(), String>, AppError> {
    let (code, donation, person) = (video.code.clone(), paid.id.to_owned(), video.person.clone());
    let name: Option<String> = app
        .db
        .run(move |db| {
            let taken = db.execute(
                "UPDATE donation_codes SET used_by = ?2 WHERE code = ?1 AND (used_by IS NULL OR used_by = ?2)",
                [&code, &donation],
            )?;
            if taken == 0 {
                return Ok(None);
            }
            db.query_row(
                "SELECT display_name FROM people WHERE id = ?1",
                [&person],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    let Some(name) = name else {
        return Ok(Err("цей код уже спрацював".to_owned()));
    };
    let link = format!("https://www.youtube.com/watch?v={}", video.video_id);
    let order = FromDonation {
        donation_id: paid.id.to_owned(),
        person_id: Some(video.person),
        person_name: crate::chat::donor_name(app, name),
        start_s: video.start_s,
        seconds: video.seconds,
    };
    let refused = match requests::order_from_donation(app, &link, order).await {
        // `None`: this donation ordered it before.
        Ok(_) => return Ok(Ok(())),
        Err(refusal) => refusal,
    };
    let (code, donation) = (video.code, paid.id.to_owned());
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE donation_codes SET used_by = NULL WHERE code = ?1 AND used_by = ?2",
                [&code, &donation],
            )
        })
        .await?;
    match refused {
        Refusal::App(error) => Err(error),
        refusal => Ok(Err(crate::donatello_media::reason(&refusal))),
    }
}

/// Keeps the last codes for the panel.
async fn remember(app: &App, mut outcomes: Vec<Outcome>) -> Result<(), AppError> {
    outcomes.reverse();
    outcomes.extend(last(app).await?);
    outcomes.truncate(LAST_SHOWN);
    app.save_setting(LAST_KEY, &outcomes).await
}
