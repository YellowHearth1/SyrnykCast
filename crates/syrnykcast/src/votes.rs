//! Polls and predictions on the stream (В-473 and В-474). The rules are in
//! `syrnyk-core/src/votes.rs`; this module keeps them in the database, moves channel points and
//! announces in chat.
//!
//! Deadlines survive restarts (the site is often not running around the clock):
//! a poll or a betting window that ran out while the server was off is closed on the next start,
//! and any read of the current state closes what is due, so nothing waits for a timer that died.

use crate::app::{App, AppError, ServerEvent};
use crate::crypto::random_id;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use std::sync::Arc;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::NoticeKind;
use syrnyk_core::rewards::ukrainian_plural;
use syrnyk_core::votes::{
    self as rules, Bet, DraftError, MAX_BET, MAX_EXTRA_VOTES, PollDraft, PredictionDraft,
};

/// How long finished results stay on the page, milliseconds.
const RESULTS_SHOWN_MS: i64 = 2 * 60 * 1000;
const SECOND_MS: i64 = 1000;

/// One answer of a poll with its count.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Answer {
    /// Text.
    pub text: String,
    /// Votes: free, bought with points and given with donations.
    pub votes: i64,
    /// How many of them came with donations.
    pub donated: i64,
    /// Whole percent of all votes.
    pub percent: u8,
}

/// A poll as pages show it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PollView {
    /// Id.
    pub id: String,
    /// Question.
    pub question: String,
    /// Answers with counts.
    pub answers: Vec<Answer>,
    /// Points one extra vote costs; 0 when only the free vote counts.
    pub extra_vote_cost: i64,
    /// That price with the streamer's name of the points, such as «10 нано-сирників».
    pub extra_vote_text: String,
    /// When it ends, Unix milliseconds.
    pub ends_at: i64,
    /// Results are final.
    pub ended: bool,
    /// The answer the viewer gave their free vote to.
    pub my_vote: Option<usize>,
    /// Votes the viewer bought.
    pub my_extra_votes: i64,
}

/// One outcome of a prediction with what was bet on it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Outcome {
    /// Text.
    pub text: String,
    /// Points bet on it.
    pub points: i64,
    /// People who bet on it.
    pub people: i64,
}

/// A prediction as pages show it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PredictionView {
    /// Id.
    pub id: String,
    /// What people bet on.
    pub title: String,
    /// Outcomes with bets.
    pub outcomes: Vec<Outcome>,
    /// `open`, `locked`, `resolved` or `canceled`.
    pub state: String,
    /// When bets stop, Unix milliseconds.
    pub locks_at: i64,
    /// The winning outcome, once resolved.
    pub winner: Option<usize>,
    /// The viewer's bet: outcome and points.
    pub my_bet: Option<(usize, i64)>,
}

/// Why an action was refused; the text is for the person who tried.
#[derive(Debug, thiserror::Error)]
pub enum VoteError {
    /// The draft is wrong.
    #[error(transparent)]
    Draft(#[from] DraftError),
    /// One poll or prediction at a time.
    #[error("Попереднє ще триває. Завершіть його, щоб почати нове.")]
    Busy,
    /// Nothing runs now.
    #[error("Зараз нічого не триває.")]
    Nothing,
    /// Time is up.
    #[error("Час вийшов.")]
    Closed,
    /// No such answer or outcome.
    #[error("Такого варіанта немає.")]
    Choice,
    /// The free vote is used and extra votes are off.
    #[error("Ви вже проголосували.")]
    Voted,
    /// Not enough points.
    #[error("Не вистачає балів: потрібно {cost}, а у вас {balance}.")]
    NotEnough {
        /// What it costs, as people read it.
        cost: String,
        /// What the person has, as people read it.
        balance: String,
    },
    /// A bet on another outcome.
    #[error("Ви вже поставили на інший варіант. Додати можна лише до своєї ставки.")]
    OtherOutcome,
    /// A wrong amount.
    #[error("Ставка — від 1 до 1 000 000 балів, голосів за раз — до 100.")]
    Amount,
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for VoteError {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

fn counted(count: i64, one: &str, few: &str, many: &str) -> String {
    format!("{count} {}", ukrainian_plural(count, one, few, many))
}

/// Points as people read them, with the streamer's name of the points.
async fn points_text(app: &App, amount: i64) -> String {
    match crate::rewards::points_settings(app).await {
        Ok(settings) => settings.amount(amount),
        Err(_) => amount.to_string(),
    }
}

async fn announce(app: &App, text: &str) -> Result<(), AppError> {
    crate::chat::publish_site_notice(app, &app.site().bot_name, text, NoticeKind::Other).await
}

/// Takes points from a person inside a transaction; `Err` holds their balance when it is short.
fn take_points(db: &Connection, person_id: &str, amount: i64) -> rusqlite::Result<Result<(), i64>> {
    let changed = db.execute(
        "UPDATE people SET points = points - ?2 WHERE id = ?1 AND points >= ?2",
        params![person_id, amount],
    )?;
    if changed == 1 {
        return Ok(Ok(()));
    }
    let balance: i64 = db
        .query_row(
            "SELECT points FROM people WHERE id = ?1",
            [person_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    Ok(Err(balance))
}

fn choices(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

// ---- Polls ----------------------------------------------------------------------------------

struct PollRow {
    id: String,
    question: String,
    options: Vec<String>,
    extra_vote_cost: i64,
    ends_at: i64,
    ended: bool,
    ended_at: Option<i64>,
}

fn latest_poll(db: &Connection) -> rusqlite::Result<Option<PollRow>> {
    db.query_row(
        "SELECT id, question, options, extra_vote_cost, ends_at, ended_at FROM polls ORDER BY started_at DESC LIMIT 1",
        [],
        |row| {
            let ended_at: Option<i64> = row.get(5)?;
            Ok(PollRow {
                id: row.get(0)?,
                question: row.get(1)?,
                options: choices(&row.get::<_, String>(2)?),
                extra_vote_cost: row.get(3)?,
                ends_at: row.get(4)?,
                ended: ended_at.is_some(),
                ended_at,
            })
        },
    )
    .optional()
}

/// Votes of each answer, those given with donations included.
fn poll_counts(db: &Connection, poll: &PollRow) -> rusqlite::Result<Vec<i64>> {
    let mut counts = count_by_option(
        db,
        "SELECT option, SUM(votes) FROM poll_votes WHERE poll_id = ?1 GROUP BY option",
        poll,
    )?;
    for (count, donated) in counts.iter_mut().zip(donated_counts(db, poll)?) {
        *count += donated;
    }
    Ok(counts)
}

/// Votes of each answer that came with donations.
fn donated_counts(db: &Connection, poll: &PollRow) -> rusqlite::Result<Vec<i64>> {
    count_by_option(
        db,
        "SELECT option, COUNT(*) FROM poll_donations WHERE poll_id = ?1 GROUP BY option",
        poll,
    )
}

fn count_by_option(db: &Connection, sql: &str, poll: &PollRow) -> rusqlite::Result<Vec<i64>> {
    let mut counts = vec![0_i64; poll.options.len()];
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([&poll.id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (option, votes) = row?;
        if let Some(slot) = usize::try_from(option)
            .ok()
            .and_then(|index| counts.get_mut(index))
        {
            *slot = votes;
        }
    }
    Ok(counts)
}

fn poll_view(db: &Connection, poll: &PollRow, viewer: Option<&str>) -> rusqlite::Result<PollView> {
    let counts = poll_counts(db, poll)?;
    let donated = donated_counts(db, poll)?;
    let percents = rules::percents(&counts);
    let (my_vote, my_extra_votes) = match viewer {
        Some(person) => {
            let free: Option<i64> = db
                .query_row(
                    "SELECT option FROM poll_votes WHERE poll_id = ?1 AND person_id = ?2 AND free = 1",
                    [&poll.id, person],
                    |row| row.get(0),
                )
                .optional()?;
            let extra: i64 = db.query_row(
                "SELECT COALESCE(SUM(votes), 0) FROM poll_votes WHERE poll_id = ?1 AND person_id = ?2 AND free = 0",
                [&poll.id, person],
                |row| row.get(0),
            )?;
            (free.and_then(|option| usize::try_from(option).ok()), extra)
        }
        None => (None, 0),
    };
    Ok(PollView {
        id: poll.id.clone(),
        question: poll.question.clone(),
        answers: poll
            .options
            .iter()
            .zip(counts.iter().zip(donated).zip(percents))
            .map(|(text, ((votes, donated), percent))| Answer {
                text: text.clone(),
                votes: *votes,
                donated,
                percent,
            })
            .collect(),
        extra_vote_cost: poll.extra_vote_cost,
        extra_vote_text: String::new(),
        ends_at: poll.ends_at,
        ended: poll.ended,
        my_vote,
        my_extra_votes,
    })
}

/// Starts a poll.
///
/// # Errors
/// Refuses a wrong draft or while another poll runs.
pub async fn start_poll(app: &Arc<App>, actor: &str, draft: PollDraft) -> Result<(), VoteError> {
    settle(app).await?;
    let draft = rules::check_poll(draft)?;
    let id = random_id().map_err(AppError::from)?;
    let now = now_ms();
    let ends_at = now + i64::from(draft.duration_seconds) * SECOND_MS;
    let actor_name = actor.to_owned();
    let stored = draft.clone();
    let started = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            if latest_poll(&transaction)?.is_some_and(|poll| !poll.ended) {
                return Ok(false);
            }
            transaction.execute(
                "INSERT INTO polls (id, question, options, extra_vote_cost, started_at, ends_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    stored.question,
                    serde_json::to_string(&stored.options).unwrap_or_default(),
                    stored.extra_vote_cost,
                    now,
                    ends_at,
                    actor_name
                ],
            )?;
            transaction.commit()?;
            Ok(true)
        })
        .await?;
    if !started {
        return Err(VoteError::Busy);
    }
    schedule(app, ends_at);
    let answers = draft
        .options
        .iter()
        .enumerate()
        .map(|(index, option)| format!("{}) {option}", index + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let extra = if draft.extra_vote_cost > 0 {
        format!(
            " Додатковий голос — {}.",
            points_text(app, i64::from(draft.extra_vote_cost)).await
        )
    } else {
        String::new()
    };
    announce(
        app,
        &format!(
            "Голосування: {} Варіанти: {answers}. Голосуйте на сайті{}.{extra}",
            draft.question,
            minutes_left(draft.duration_seconds)
        ),
    )
    .await?;
    app.publish(ServerEvent::VotesChanged);
    Ok(())
}

fn minutes_left(seconds: u32) -> String {
    if seconds < 60 {
        format!(
            " протягом {}",
            counted(i64::from(seconds), "секунди", "секунд", "секунд")
        )
    } else {
        let minutes = i64::from(seconds.div_ceil(60));
        format!(
            " протягом {}",
            counted(minutes, "хвилини", "хвилин", "хвилин")
        )
    }
}

/// Votes in the running poll: `count` votes for one answer, the first of them free when the
/// person has not used the free vote yet, the rest bought with points.
///
/// # Errors
/// Refuses after the end, a wrong answer, a used free vote without extra votes, or too few points.
pub async fn vote(
    app: &App,
    person_id: String,
    option: usize,
    count: u32,
) -> Result<(), VoteError> {
    if count == 0 || count > MAX_EXTRA_VOTES + 1 {
        return Err(VoteError::Amount);
    }
    let now = now_ms();
    let outcome = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let Some(poll) = latest_poll(&transaction)?.filter(|poll| !poll.ended) else {
                return Ok(Err(VoteError::Nothing));
            };
            if now >= poll.ends_at {
                return Ok(Err(VoteError::Closed));
            }
            if option >= poll.options.len() {
                return Ok(Err(VoteError::Choice));
            }
            let used_free: bool = transaction
                .query_row(
                    "SELECT 1 FROM poll_votes WHERE poll_id = ?1 AND person_id = ?2 AND free = 1",
                    [&poll.id, &person_id],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            let paid = i64::from(count) - i64::from(!used_free);
            if paid > 0 && poll.extra_vote_cost == 0 {
                return Ok(Err(VoteError::Voted));
            }
            let cost = paid * poll.extra_vote_cost;
            if cost > 0
                && let Err(balance) = take_points(&transaction, &person_id, cost)?
            {
                return Ok(Err(VoteError::NotEnough {
                    cost: cost.to_string(),
                    balance: balance.to_string(),
                }));
            }
            let stored_option = i64::try_from(option).unwrap_or(0);
            if !used_free {
                transaction.execute(
                    "INSERT INTO poll_votes (poll_id, person_id, option, free, votes, points_spent, at) VALUES (?1, ?2, ?3, 1, 1, 0, ?4)",
                    params![poll.id, person_id, stored_option, now],
                )?;
            }
            if paid > 0 {
                transaction.execute(
                    "INSERT INTO poll_votes (poll_id, person_id, option, free, votes, points_spent, at) VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6)",
                    params![poll.id, person_id, stored_option, paid, cost, now],
                )?;
            }
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await?;
    match outcome {
        Err(VoteError::NotEnough { cost, balance }) => Err(VoteError::NotEnough {
            cost: points_text(app, cost.parse().unwrap_or(0)).await,
            balance: points_text(app, balance.parse().unwrap_or(0)).await,
        }),
        other => {
            other?;
            app.publish(ServerEvent::VotesChanged);
            Ok(())
        }
    }
}

/// The poll a donation can vote in now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenPoll {
    /// Id.
    pub id: String,
    /// Question.
    pub question: String,
    /// Answers.
    pub options: Vec<String>,
    /// When it ends, Unix milliseconds.
    pub ends_at: i64,
}

/// The running poll, none when there is none or its time is up.
pub(crate) fn open_poll(db: &Connection, now: i64) -> rusqlite::Result<Option<OpenPoll>> {
    Ok(latest_poll(db)?
        .filter(|poll| !poll.ended && now < poll.ends_at)
        .map(|poll| OpenPoll {
            id: poll.id,
            question: poll.question,
            options: poll.options,
            ends_at: poll.ends_at,
        }))
}

/// One vote that came with a donation: one donation gives one vote whatever its sum, and the same
/// donation sent twice still counts once.
///
/// # Errors
/// Refuses when that poll does not run any more or has no such answer.
pub(crate) async fn vote_with_donation(
    app: &App,
    donation_id: String,
    poll_id: String,
    option: usize,
) -> Result<(), VoteError> {
    let now = now_ms();
    app.db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let Some(poll) = open_poll(&transaction, now)?.filter(|poll| poll.id == poll_id) else {
                return Ok(Err(VoteError::Closed));
            };
            if option >= poll.options.len() {
                return Ok(Err(VoteError::Choice));
            }
            transaction.execute(
                "INSERT OR IGNORE INTO poll_donations (donation_id, poll_id, option, at) VALUES (?1, ?2, ?3, ?4)",
                params![donation_id, poll_id, i64::try_from(option).unwrap_or(0), now],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await??;
    app.publish(ServerEvent::VotesChanged);
    Ok(())
}

/// Ends the running poll now and announces the result.
///
/// # Errors
/// Refuses when no poll runs.
pub async fn end_poll(app: &App) -> Result<(), VoteError> {
    if close_poll(app, None).await? {
        Ok(())
    } else {
        Err(VoteError::Nothing)
    }
}

/// Closes the running poll — any time, or only when due with `due_at` — and announces the
/// result once. Returns whether it closed one.
async fn close_poll(app: &App, due_at: Option<i64>) -> Result<bool, AppError> {
    let now = now_ms();
    let closed = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let Some(poll) = latest_poll(&transaction)?.filter(|poll| !poll.ended) else {
                return Ok(None);
            };
            if due_at.is_some_and(|now| now < poll.ends_at) {
                return Ok(None);
            }
            transaction.execute(
                "UPDATE polls SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
                params![poll.id, now],
            )?;
            let counts = poll_counts(&transaction, &poll)?;
            transaction.commit()?;
            Ok(Some((poll.question, poll.options, counts)))
        })
        .await?;
    let Some((question, options, counts)) = closed else {
        return Ok(false);
    };
    announce(app, &poll_result(&question, &options, &counts)).await?;
    app.publish(ServerEvent::VotesChanged);
    Ok(true)
}

fn poll_result(question: &str, options: &[String], counts: &[i64]) -> String {
    let total: i64 = counts.iter().sum();
    let best = counts.iter().copied().max().unwrap_or(0);
    if total == 0 {
        return format!("Голосування «{question}» завершено: ніхто не проголосував.");
    }
    let leaders: Vec<&String> = options
        .iter()
        .zip(counts)
        .filter(|(_, count)| **count == best)
        .map(|(option, _)| option)
        .collect();
    let percent = rules::percents(counts)
        .into_iter()
        .zip(counts)
        .find(|(_, count)| **count == best)
        .map_or(0, |(percent, _)| percent);
    let votes = counted(best, "голос", "голоси", "голосів");
    if leaders.len() > 1 {
        let names = leaders
            .iter()
            .map(|name| format!("«{name}»"))
            .collect::<Vec<_>>()
            .join(" і ");
        format!("Голосування «{question}» завершено: нічия між {names}, по {votes}.")
    } else {
        format!(
            "Голосування «{question}» завершено: переміг варіант «{}» — {votes}, {percent} %.",
            leaders[0]
        )
    }
}

// ---- Predictions ----------------------------------------------------------------------------

struct PredictionRow {
    id: String,
    title: String,
    outcomes: Vec<String>,
    state: String,
    locks_at: i64,
    winner: Option<usize>,
    finished_at: Option<i64>,
}

fn latest_prediction(db: &Connection) -> rusqlite::Result<Option<PredictionRow>> {
    db.query_row(
        "SELECT id, title, outcomes, state, locks_at, winner, finished_at FROM predictions ORDER BY opened_at DESC LIMIT 1",
        [],
        |row| {
            Ok(PredictionRow {
                id: row.get(0)?,
                title: row.get(1)?,
                outcomes: choices(&row.get::<_, String>(2)?),
                state: row.get(3)?,
                locks_at: row.get(4)?,
                winner: row
                    .get::<_, Option<i64>>(5)?
                    .and_then(|winner| usize::try_from(winner).ok()),
                finished_at: row.get(6)?,
            })
        },
    )
    .optional()
}

fn bets(db: &Connection, prediction_id: &str) -> rusqlite::Result<Vec<Bet>> {
    let mut statement = db.prepare(
        "SELECT person_id, outcome, amount FROM prediction_bets WHERE prediction_id = ?1 ORDER BY rowid",
    )?;
    let rows = statement.query_map([prediction_id], |row| {
        Ok(Bet {
            person_id: row.get(0)?,
            outcome: usize::try_from(row.get::<_, i64>(1)?).unwrap_or(usize::MAX),
            amount: row.get(2)?,
        })
    })?;
    rows.collect()
}

fn prediction_view(
    db: &Connection,
    prediction: &PredictionRow,
    viewer: Option<&str>,
) -> rusqlite::Result<PredictionView> {
    let all = bets(db, &prediction.id)?;
    let outcomes = prediction
        .outcomes
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let on_it: Vec<&Bet> = all.iter().filter(|bet| bet.outcome == index).collect();
            Outcome {
                text: text.clone(),
                points: on_it.iter().map(|bet| bet.amount).sum(),
                people: i64::try_from(on_it.len()).unwrap_or(i64::MAX),
            }
        })
        .collect();
    let my_bet = viewer.and_then(|person| {
        all.iter()
            .find(|bet| bet.person_id == person)
            .map(|bet| (bet.outcome, bet.amount))
    });
    Ok(PredictionView {
        id: prediction.id.clone(),
        title: prediction.title.clone(),
        outcomes,
        state: prediction.state.clone(),
        locks_at: prediction.locks_at,
        winner: prediction.winner,
        my_bet,
    })
}

/// Opens a prediction.
///
/// # Errors
/// Refuses a wrong draft or while another prediction is not resolved.
pub async fn start_prediction(
    app: &Arc<App>,
    actor: &str,
    draft: PredictionDraft,
) -> Result<(), VoteError> {
    settle(app).await?;
    let draft = rules::check_prediction(draft)?;
    let id = random_id().map_err(AppError::from)?;
    let now = now_ms();
    let locks_at = now + i64::from(draft.window_seconds) * SECOND_MS;
    let actor_name = actor.to_owned();
    let stored = draft.clone();
    let started = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            if latest_prediction(&transaction)?
                .is_some_and(|prediction| matches!(prediction.state.as_str(), "open" | "locked"))
            {
                return Ok(false);
            }
            transaction.execute(
                "INSERT INTO predictions (id, title, outcomes, state, opened_at, locks_at, created_by)
                 VALUES (?1, ?2, ?3, 'open', ?4, ?5, ?6)",
                params![
                    id,
                    stored.title,
                    serde_json::to_string(&stored.outcomes).unwrap_or_default(),
                    now,
                    locks_at,
                    actor_name
                ],
            )?;
            transaction.commit()?;
            Ok(true)
        })
        .await?;
    if !started {
        return Err(VoteError::Busy);
    }
    schedule(app, locks_at);
    let outcomes = draft
        .outcomes
        .iter()
        .map(|outcome| format!("«{outcome}»"))
        .collect::<Vec<_>>()
        .join(" або ");
    announce(
        app,
        &format!(
            "Ставки: {} Варіанти: {outcomes}. Ставте бали на сайті{}. Бали тих, хто програє, порівну поділять переможці.",
            draft.title,
            minutes_left(draft.window_seconds)
        ),
    )
    .await?;
    app.publish(ServerEvent::VotesChanged);
    Ok(())
}

/// Bets points on an outcome of the open prediction; a second bet adds to the first, on the same
/// outcome only.
///
/// # Errors
/// Refuses after the window, a wrong outcome or amount, another outcome, or too few points.
pub async fn bet(
    app: &App,
    person_id: String,
    outcome: usize,
    amount: i64,
) -> Result<(), VoteError> {
    if !(1..=MAX_BET).contains(&amount) {
        return Err(VoteError::Amount);
    }
    let now = now_ms();
    let result = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let Some(prediction) = latest_prediction(&transaction)? else {
                return Ok(Err(VoteError::Nothing));
            };
            if prediction.state == "locked" || (prediction.state == "open" && now >= prediction.locks_at) {
                return Ok(Err(VoteError::Closed));
            }
            if prediction.state != "open" {
                return Ok(Err(VoteError::Nothing));
            }
            if outcome >= prediction.outcomes.len() {
                return Ok(Err(VoteError::Choice));
            }
            let existing: Option<(i64, i64)> = transaction
                .query_row(
                    "SELECT outcome, amount FROM prediction_bets WHERE prediction_id = ?1 AND person_id = ?2",
                    [&prediction.id, &person_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let stored_outcome = i64::try_from(outcome).unwrap_or(0);
            if let Some((chosen, total)) = existing {
                if chosen != stored_outcome {
                    return Ok(Err(VoteError::OtherOutcome));
                }
                if total.saturating_add(amount) > MAX_BET {
                    return Ok(Err(VoteError::Amount));
                }
            }
            if let Err(balance) = take_points(&transaction, &person_id, amount)? {
                return Ok(Err(VoteError::NotEnough {
                    cost: amount.to_string(),
                    balance: balance.to_string(),
                }));
            }
            transaction.execute(
                "INSERT INTO prediction_bets (prediction_id, person_id, outcome, amount) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(prediction_id, person_id) DO UPDATE SET amount = amount + ?4",
                params![prediction.id, person_id, stored_outcome, amount],
            )?;
            transaction.commit()?;
            Ok(Ok(()))
        })
        .await?;
    match result {
        Err(VoteError::NotEnough { cost, balance }) => Err(VoteError::NotEnough {
            cost: points_text(app, cost.parse().unwrap_or(0)).await,
            balance: points_text(app, balance.parse().unwrap_or(0)).await,
        }),
        other => {
            other?;
            app.publish(ServerEvent::VotesChanged);
            Ok(())
        }
    }
}

/// Stops taking bets now.
///
/// # Errors
/// Refuses when no prediction is open.
pub async fn lock_prediction(app: &App) -> Result<(), VoteError> {
    if lock_due(app, None).await? {
        Ok(())
    } else {
        Err(VoteError::Nothing)
    }
}

/// Stops taking bets — any time, or only when due with `due_at` — and announces it once.
async fn lock_due(app: &App, due_at: Option<i64>) -> Result<bool, AppError> {
    let locked = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let Some(prediction) =
                latest_prediction(&transaction)?.filter(|prediction| prediction.state == "open")
            else {
                return Ok(None);
            };
            if due_at.is_some_and(|now| now < prediction.locks_at) {
                return Ok(None);
            }
            transaction.execute(
                "UPDATE predictions SET state = 'locked' WHERE id = ?1 AND state = 'open'",
                [&prediction.id],
            )?;
            let all = bets(&transaction, &prediction.id)?;
            transaction.commit()?;
            Ok(Some((prediction.title, all)))
        })
        .await?;
    let Some((title, all)) = locked else {
        return Ok(false);
    };
    let points: i64 = all.iter().map(|bet| bet.amount).sum();
    let people = i64::try_from(all.len()).unwrap_or(i64::MAX);
    announce(
        app,
        &format!(
            "Ставки на «{title}» прийнято: {} поставили {}. Чекаємо на результат!",
            counted(people, "людина", "людини", "людей"),
            points_text(app, points).await
        ),
    )
    .await?;
    app.publish(ServerEvent::VotesChanged);
    Ok(true)
}

/// Ends the prediction with the winning outcome and pays the winners (`rules::payout`).
///
/// # Errors
/// Refuses when nothing is open or locked, or the outcome does not exist.
pub async fn resolve(app: &App, winner: usize) -> Result<(), VoteError> {
    finish(app, Some(winner)).await
}

/// Cancels the prediction and gives everybody their points back.
///
/// # Errors
/// Refuses when nothing is open or locked.
pub async fn cancel(app: &App) -> Result<(), VoteError> {
    finish(app, None).await
}

async fn finish(app: &App, winner: Option<usize>) -> Result<(), VoteError> {
    let now = now_ms();
    let result = app
        .db
        .run(move |db| {
            let transaction = Transaction::new(db, TransactionBehavior::Immediate)?;
            let Some(prediction) = latest_prediction(&transaction)?
                .filter(|prediction| matches!(prediction.state.as_str(), "open" | "locked"))
            else {
                return Ok(Err(VoteError::Nothing));
            };
            if winner.is_some_and(|winner| winner >= prediction.outcomes.len()) {
                return Ok(Err(VoteError::Choice));
            }
            let all = bets(&transaction, &prediction.id)?;
            let paid = match winner {
                Some(winner) => rules::payout(&all, winner),
                None => rules::Payout {
                    payments: all
                        .iter()
                        .map(|bet| (bet.person_id.clone(), bet.amount))
                        .collect(),
                    winners: 0,
                    share: 0,
                    refunded: true,
                },
            };
            {
                let mut give =
                    transaction.prepare("UPDATE people SET points = points + ?2 WHERE id = ?1")?;
                for (person, amount) in &paid.payments {
                    give.execute(params![person, amount])?;
                }
            }
            let state = if winner.is_some() {
                "resolved"
            } else {
                "canceled"
            };
            transaction.execute(
                "UPDATE predictions SET state = ?2, winner = ?3, finished_at = ?4 WHERE id = ?1",
                params![
                    prediction.id,
                    state,
                    winner.and_then(|winner| i64::try_from(winner).ok()),
                    now
                ],
            )?;
            transaction.commit()?;
            Ok(Ok((prediction.title, prediction.outcomes, paid)))
        })
        .await?;
    let (title, outcomes, paid) = result?;
    let text = match winner {
        None => format!("Ставки на «{title}» скасовано, бали повернуто всім."),
        Some(_) if paid.refunded => format!(
            "«{title}»: переміг варіант «{}». Ніхто його не вгадав, тож бали повернуто всім.",
            winner
                .and_then(|index| outcomes.get(index))
                .map_or("", String::as_str)
        ),
        Some(index) => {
            // Worded without a verb that would need the winners' number or gender.
            let share = if paid.share > 0 {
                format!(
                    ", і до кожної виграшної ставки додано {}",
                    points_text(app, paid.share).await
                )
            } else {
                String::new()
            };
            format!(
                "«{title}»: переміг варіант «{}». Переможців: {}. Ставки повернуто{share}.",
                outcomes.get(index).map_or("", String::as_str),
                paid.winners
            )
        }
    };
    announce(app, &text).await?;
    app.publish(ServerEvent::VotesChanged);
    Ok(())
}

// ---- Deadlines and the current state --------------------------------------------------------

/// Closes everything that is due: a poll past its end, bets past their window.
///
/// # Errors
/// Fails when the database fails.
pub async fn settle(app: &App) -> Result<(), AppError> {
    let now = now_ms();
    close_poll(app, Some(now)).await?;
    lock_due(app, Some(now)).await?;
    Ok(())
}

/// Wakes up at `at_ms` to close what is due then.
fn schedule(app: &Arc<App>, at_ms: i64) {
    let app = Arc::clone(app);
    tokio::spawn(async move {
        let wait = u64::try_from((at_ms - now_ms()).max(0)).unwrap_or(0);
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        if let Err(error) = settle(&app).await {
            tracing::warn!(%error, "a poll or a prediction could not be closed on time");
        }
    });
}

/// On start: closes what ran out while the server was off and waits for what still runs.
///
/// # Errors
/// Fails when the database fails.
pub async fn resume(app: &Arc<App>) -> Result<(), AppError> {
    settle(app).await?;
    let pending = app
        .db
        .run(|db| {
            let poll = latest_poll(db)?
                .filter(|poll| !poll.ended)
                .map(|poll| poll.ends_at);
            let prediction = latest_prediction(db)?
                .filter(|prediction| prediction.state == "open")
                .map(|prediction| prediction.locks_at);
            Ok((poll, prediction))
        })
        .await?;
    for at in [pending.0, pending.1].into_iter().flatten() {
        schedule(app, at);
    }
    Ok(())
}

/// The poll and prediction pages show: running ones, and finished ones for two minutes after.
///
/// # Errors
/// Fails when the database fails.
pub async fn current(
    app: &App,
    viewer: Option<String>,
) -> Result<(Option<PollView>, Option<PredictionView>), AppError> {
    settle(app).await?;
    let now = now_ms();
    let (mut poll, prediction) = app
        .db
        .run(move |db| {
            let poll = match latest_poll(db)? {
                Some(poll)
                    if poll
                        .ended_at
                        .is_none_or(|ended| now - ended < RESULTS_SHOWN_MS) =>
                {
                    Some(poll_view(db, &poll, viewer.as_deref())?)
                }
                _ => None,
            };
            let prediction = match latest_prediction(db)? {
                Some(prediction)
                    if prediction
                        .finished_at
                        .is_none_or(|finished| now - finished < RESULTS_SHOWN_MS) =>
                {
                    Some(prediction_view(db, &prediction, viewer.as_deref())?)
                }
                _ => None,
            };
            Ok((poll, prediction))
        })
        .await?;
    if let Some(poll) = &mut poll {
        poll.extra_vote_text = points_text(app, poll.extra_vote_cost).await;
    }
    Ok((poll, prediction))
}

/// Settings key of where pages show the running poll and prediction (В-636).
const PLACE_KEY: &str = "votes_place";

/// Where the viewer's page shows the running poll and prediction (В-636). The bar for OBS is a
/// separate address the streamer adds or not, so it is not here.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Place {
    /// Above the chat, on the site and in the studio.
    pub above_chat: bool,
    /// Over the video, while the chat is out of sight (hidden, or the video on the whole screen).
    pub over_video: bool,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            above_chat: true,
            over_video: true,
        }
    }
}

/// Where pages show the choice; both places until the streamer chooses.
///
/// # Errors
/// Fails when the database fails.
pub async fn place(app: &App) -> Result<Place, AppError> {
    Ok(app.load_setting(PLACE_KEY).await?.unwrap_or_default())
}

/// Saves where pages show the choice and tells open pages to draw it again.
///
/// # Errors
/// Fails when the database fails.
pub async fn save_place(app: &App, actor: &str, place: Place) -> Result<(), AppError> {
    app.save_setting(PLACE_KEY, &place).await?;
    app.publish(ServerEvent::VotesChanged);
    app.audit(actor, "votes_place_saved", "", "").await
}
