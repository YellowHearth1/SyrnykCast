//! Who may write in the site's chat (requirements В-611…В-616).
//!
//! The streamer chooses the way in `SiteSettings::chat_admission`; the rules for answers and
//! tests are in [`syrnyk_core::chat_admission`]. This module keeps one row per person in
//! `chat_admission`: how they went through, whether they are waiting, let in, declined or kept
//! out. Moderators decide on the waiting ones in the same queue next to the chat and in the
//! studio. The owner and moderators never pass admission.
//!
//! Whoever was let in stays in when the streamer picks another way, until the streamer asks
//! everyone to pass again (the epoch). Agreement to the rules is the exception: it is given to a
//! text, so a changed text is agreed to again, as on Twitch.

use crate::app::{App, AppError, ServerEvent};
use crate::people::Viewer;
use crate::settings::SiteSettings;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;
use syrnyk_core::chat_admission::{
    self as rules, AdmissionMode, Answer, AnswerError, KeptAnswer, QuizFailure,
};
use syrnyk_core::roles::Permission;
use thiserror::Error;

/// Most rows the moderators' list shows at once.
const LIST_LIMIT: u32 = 200;

/// Where a person stands with the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum Gate {
    /// May write.
    Open,
    /// Has to pass the current way first.
    Needed,
    /// Waits for a moderator.
    Pending,
    /// A moderator declined; the person may try again.
    Rejected,
    /// The test was failed; it may be taken again from `retry_at`.
    Failed {
        /// Unix milliseconds.
        retry_at: i64,
    },
    /// Kept out until a moderator decides otherwise.
    Refused,
}

/// What the stored row says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Pending,
    Admitted,
    Rejected,
    Failed,
    Refused,
}

impl Status {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Admitted => "admitted",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
            Self::Refused => "refused",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "pending" => Self::Pending,
            "admitted" => Self::Admitted,
            "rejected" => Self::Rejected,
            "failed" => Self::Failed,
            "refused" => Self::Refused,
            _ => return None,
        })
    }
}

struct Row {
    status: Status,
    epoch: u32,
    rules_version: String,
    submitted_at: i64,
}

/// Owner and moderators write without passing admission.
#[must_use]
pub fn exempt(viewer: &Viewer) -> bool {
    viewer.is_owner() || viewer.can(Permission::DeleteMessages)
}

async fn load(app: &App, person_id: &str) -> Result<Option<Row>, AppError> {
    let id = person_id.to_owned();
    let found: Option<(String, u32, String, i64)> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT status, epoch, rules_version, submitted_at FROM chat_admission WHERE person_id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
        })
        .await?;
    Ok(
        found.and_then(|(status, epoch, rules_version, submitted_at)| {
            Some(Row {
                status: Status::parse(&status)?,
                epoch,
                rules_version,
                submitted_at,
            })
        }),
    )
}

/// The plain rules: agreement lives in `people.rules_version`, as before the other ways existed.
async fn agreed_to_rules(app: &App, person_id: &str, current: &str) -> Result<bool, AppError> {
    let id = person_id.to_owned();
    let agreed: Option<String> = app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT rules_version FROM people WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()
        })
        .await?;
    Ok(agreed.as_deref() == Some(current))
}

/// Where the person stands under the way the streamer chose now.
///
/// # Errors
/// Fails when the database cannot be read.
pub async fn gate(app: &App, viewer: &Viewer) -> Result<Gate, AppError> {
    if exempt(viewer) {
        return Ok(Gate::Open);
    }
    let site = app.site();
    let row = load(app, &viewer.id).await?;
    if row
        .as_ref()
        .is_some_and(|row| row.status == Status::Refused)
    {
        return Ok(Gate::Refused);
    }
    let rules_version = site.rules_version();
    Ok(match site.chat_admission.mode {
        AdmissionMode::Rules if rules_version.is_empty() => Gate::Open,
        AdmissionMode::Rules => {
            if agreed_to_rules(app, &viewer.id, &rules_version).await? {
                Gate::Open
            } else {
                Gate::Needed
            }
        }
        AdmissionMode::RulePoints if rules_version.is_empty() => Gate::Open,
        AdmissionMode::RulePoints => match row {
            Some(row) if row.rules_version == rules_version => match row.status {
                Status::Admitted => Gate::Open,
                Status::Pending => Gate::Pending,
                Status::Rejected => Gate::Rejected,
                Status::Failed | Status::Refused => Gate::Needed,
            },
            _ => Gate::Needed,
        },
        AdmissionMode::Form | AdmissionMode::Quiz => match row {
            None => Gate::Needed,
            Some(row) => match row.status {
                Status::Admitted if row.epoch == site.chat_admission.epoch => Gate::Open,
                Status::Pending => Gate::Pending,
                Status::Rejected => Gate::Rejected,
                // The pause is the one set now, so shortening it helps those already waiting.
                Status::Failed if site.chat_admission.mode == AdmissionMode::Quiz => Gate::Failed {
                    retry_at: row.submitted_at
                        + i64::from(site.chat_admission.retry_minutes) * 60_000,
                },
                Status::Admitted | Status::Failed | Status::Refused => Gate::Needed,
            },
        },
    })
}

/// What the chat says to a person who may not write yet.
#[must_use]
pub fn refusal_text(gate: Gate, mode: AdmissionMode) -> String {
    match gate {
        Gate::Open => String::new(),
        Gate::Needed if mode == AdmissionMode::Rules => {
            "Спершу прочитайте правила чату й натисніть «Погоджуюся».".into()
        }
        Gate::Needed => {
            "Щоб писати в чат, спершу пройдіть допуск: натисніть на поле повідомлення.".into()
        }
        Gate::Pending => "Вашу заявку в чат ще розглядають модератори.".into(),
        Gate::Rejected => "Модератори відхилили заявку. Її можна надіслати знову.".into(),
        Gate::Failed { retry_at } => {
            let minutes = (retry_at - now_ms()).max(0) / 60_000 + 1;
            format!("Тест не пройдено. Спробувати знову можна приблизно через {minutes} хв.")
        }
        Gate::Refused => "Вас не допущено до чату цього каналу.".into(),
    }
}

/// Fingerprint of what the person answers or agrees to now; a submission made for an older one
/// is refused, so nobody is let in by answers to questions that were since changed.
#[must_use]
pub fn content_version(site: &SiteSettings) -> String {
    let admission = &site.chat_admission;
    let content = serde_json::json!([
        admission.mode,
        site.rules_version(),
        admission.form,
        admission.quiz,
        admission.allowed_mistakes,
    ]);
    crate::crypto::sha256_hex(content.to_string().as_bytes())[..16].to_owned()
}

/// What a viewer sends.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Submission {
    /// [`content_version`] the person saw.
    pub version: String,
    /// Answers to the form or the test, in order.
    pub answers: Vec<Answer>,
    /// One box per rule point, in order.
    pub agreed: Vec<bool>,
}

/// What came of a submission.
#[derive(Debug, Clone, Serialize)]
pub struct Submitted {
    /// Where the person stands now.
    pub gate: Gate,
    /// Wrong answers in the test.
    pub mistakes: usize,
}

/// Why a submission was not taken.
#[derive(Debug, Error)]
pub enum SubmitError {
    /// Nothing to pass.
    #[error("Ви вже можете писати в чат.")]
    AlreadyIn,
    /// A request already waits.
    #[error("Заявку вже надіслано, її розглядають модератори.")]
    AlreadyPending,
    /// Kept out by a moderator or by the test.
    #[error("Вас не допущено до чату цього каналу.")]
    Refused,
    /// The pause after a failed test is not over.
    #[error("Спробувати знову можна приблизно через {0} хв.")]
    TooSoon(i64),
    /// The plain rules have their own button.
    #[error("На цьому каналі досить погодитися з правилами. Оновіть сторінку.")]
    PlainRules,
    /// The answers do not fit the questions.
    #[error(transparent)]
    Answers(#[from] AnswerError),
    /// Internal failure.
    #[error("Не вдалося зберегти відповідь.")]
    Internal(#[from] AppError),
}

/// A row as it is written.
struct Record {
    mode: AdmissionMode,
    status: Status,
    rules_version: String,
    answers: Vec<KeptAnswer>,
    declined: Vec<String>,
    mistakes: usize,
}

async fn store(app: &App, person_id: &str, record: Record) -> Result<(), AppError> {
    let epoch = app.site().chat_admission.epoch;
    let answers = serde_json::to_string(&record.answers)?;
    let declined = serde_json::to_string(&record.declined)?;
    let row = (
        person_id.to_owned(),
        record.mode.as_str(),
        record.status.as_str(),
        epoch,
        record.rules_version,
        answers,
        declined,
        i64::try_from(record.mistakes).unwrap_or(i64::MAX),
        now_ms(),
    );
    app.db
        .run(move |db| {
            db.execute(
                "INSERT INTO chat_admission (person_id, mode, status, epoch, rules_version, answers, declined, mistakes, submitted_at, decided_at, decided_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, '')
                 ON CONFLICT(person_id) DO UPDATE SET mode = ?2, status = ?3, epoch = ?4, rules_version = ?5, answers = ?6,
                   declined = ?7, mistakes = ?8, submitted_at = ?9, decided_at = NULL, decided_by = ''",
                row,
            )
            .map(|_| ())
        })
        .await?;
    Ok(())
}

/// Records agreement to the plain rules, in both places that remember it.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn accept_rules(app: &App, person_id: &str, version: String) -> Result<(), AppError> {
    let id = person_id.to_owned();
    let agreed = version.clone();
    app.db
        .run(move |db| {
            db.execute(
                "UPDATE people SET rules_version = ?1 WHERE id = ?2",
                (agreed, id),
            )
            .map(|_| ())
        })
        .await?;
    let record = Record {
        mode: AdmissionMode::Rules,
        status: Status::Admitted,
        rules_version: version,
        answers: Vec::new(),
        declined: Vec::new(),
        mistakes: 0,
    };
    store(app, person_id, record).await
}

/// Takes what the person answered or agreed to and says where they stand now.
///
/// # Errors
/// Returns why the submission was not taken.
pub async fn submit(
    app: &App,
    viewer: &Viewer,
    submission: Submission,
) -> Result<Submitted, SubmitError> {
    match gate(app, viewer).await? {
        Gate::Open => return Err(SubmitError::AlreadyIn),
        Gate::Pending => return Err(SubmitError::AlreadyPending),
        Gate::Refused => return Err(SubmitError::Refused),
        Gate::Failed { retry_at } if retry_at > now_ms() => {
            return Err(SubmitError::TooSoon((retry_at - now_ms()) / 60_000 + 1));
        }
        Gate::Needed | Gate::Rejected | Gate::Failed { .. } => {}
    }
    let site = app.site();
    if submission.version != content_version(&site) {
        return Err(AnswerError::Changed.into());
    }
    let admission = &site.chat_admission;
    let rules_version = site.rules_version();
    let mut record = Record {
        mode: admission.mode,
        status: Status::Pending,
        rules_version: rules_version.clone(),
        answers: Vec::new(),
        declined: Vec::new(),
        mistakes: 0,
    };
    match admission.mode {
        AdmissionMode::Rules => return Err(SubmitError::PlainRules),
        AdmissionMode::RulePoints => {
            let points = rules::rule_points(&site.chat_rules);
            let declined = rules::declined_points(&points, &submission.agreed)?;
            if declined.is_empty() {
                accept_rules(app, &viewer.id, rules_version).await?;
                return Ok(Submitted {
                    gate: Gate::Open,
                    mistakes: 0,
                });
            }
            record.declined = declined
                .iter()
                .filter_map(|number| points.get(number - 1).cloned())
                .collect();
        }
        AdmissionMode::Form => {
            record.answers = rules::check_form(&admission.form, &submission.answers)?;
        }
        AdmissionMode::Quiz => {
            let chosen: Vec<Option<usize>> = submission
                .answers
                .iter()
                .map(|answer| answer.choice)
                .collect();
            let result = rules::grade_quiz(&admission.quiz, admission.allowed_mistakes, &chosen)?;
            record.mistakes = result.mistakes;
            record.status = match (result.passed, admission.on_quiz_failure) {
                (true, _) => Status::Admitted,
                (false, QuizFailure::Retry) => Status::Failed,
                (false, QuizFailure::Refuse) => Status::Refused,
            };
        }
    }
    let mistakes = record.mistakes;
    let waits = record.status == Status::Pending;
    store(app, &viewer.id, record).await?;
    if waits {
        publish_queue(app).await?;
    }
    Ok(Submitted {
        gate: gate(app, viewer).await?,
        mistakes,
    })
}

/// Requests nobody has decided on yet.
///
/// # Errors
/// Fails when the database cannot be read.
pub async fn open_count(app: &App) -> Result<u32, AppError> {
    Ok(app
        .db
        .run(|db| {
            db.query_row(
                "SELECT COUNT(*) FROM chat_admission WHERE status = 'pending'",
                [],
                |row| row.get(0),
            )
        })
        .await?)
}

async fn publish_queue(app: &App) -> Result<(), AppError> {
    app.publish(ServerEvent::AdmissionQueue {
        open: open_count(app).await?,
    });
    Ok(())
}

/// A row of the moderators' list.
#[derive(Debug, Clone, Serialize)]
pub struct RequestView {
    /// Person id; decisions are made by it, never by the name.
    pub person_id: String,
    /// Name now.
    pub display_name: String,
    /// The way they went through.
    pub mode: String,
    /// `pending`, `admitted`, `rejected`, `failed` or `refused`.
    pub status: String,
    /// Form answers with their questions.
    pub answers: Vec<KeptAnswer>,
    /// Rule points not agreed to.
    pub declined: Vec<String>,
    /// Wrong answers in the test.
    pub mistakes: u32,
    /// When it was sent.
    pub submitted_at: i64,
    /// Who decided; empty when nobody did.
    pub decided_by: String,
}

/// Waiting requests first; with `include_decided`, also the decided ones, newest first.
///
/// # Errors
/// Fails when the database cannot be read.
pub async fn list(app: &App, include_decided: bool) -> Result<Vec<RequestView>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT a.person_id, p.display_name, a.mode, a.status, a.answers, a.declined, a.mistakes, a.submitted_at, a.decided_by
                 FROM chat_admission a JOIN people p ON p.id = a.person_id
                 WHERE a.submitted_at > 0 AND (?1 OR a.status = 'pending')
                 ORDER BY a.status = 'pending' DESC, a.submitted_at DESC LIMIT ?2",
            )?;
            let rows = statement.query_map(params![include_decided, LIST_LIMIT], |row| {
                let answers: String = row.get(4)?;
                let declined: String = row.get(5)?;
                Ok(RequestView {
                    person_id: row.get(0)?,
                    display_name: row.get(1)?,
                    mode: row.get(2)?,
                    status: row.get(3)?,
                    answers: serde_json::from_str(&answers).unwrap_or_default(),
                    declined: serde_json::from_str(&declined).unwrap_or_default(),
                    mistakes: row.get(6)?,
                    submitted_at: row.get(7)?,
                    decided_by: row.get(8)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// A moderator's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// Let into the chat.
    Admit,
    /// Declined; may try again.
    Reject,
    /// Kept out until decided otherwise.
    Refuse,
}

impl Decision {
    const fn status(self) -> Status {
        match self {
            Self::Admit => Status::Admitted,
            Self::Reject => Status::Rejected,
            Self::Refuse => Status::Refused,
        }
    }
}

/// Applies a moderator's decision to a person's request.
///
/// # Errors
/// Fails when the database cannot be written. Returns `false` when the person has no request.
pub async fn decide(
    app: &App,
    actor: &str,
    person_id: String,
    decision: Decision,
) -> Result<bool, AppError> {
    let site = app.site();
    // Letting someone in also covers the rule points they did not agree to.
    let row = (
        decision.status().as_str(),
        site.chat_admission.epoch,
        site.rules_version(),
        now_ms(),
        actor.to_owned(),
        person_id.clone(),
        decision == Decision::Admit,
    );
    let changed = app
        .db
        .run(move |db| {
            db.execute(
                "UPDATE chat_admission SET status = ?1, epoch = ?2,
                   rules_version = CASE WHEN ?7 THEN ?3 ELSE rules_version END,
                   decided_at = ?4, decided_by = ?5
                 WHERE person_id = ?6",
                row,
            )
        })
        .await?;
    if changed == 0 {
        return Ok(false);
    }
    let detail = match decision {
        Decision::Admit => "admit",
        Decision::Reject => "reject",
        Decision::Refuse => "refuse",
    };
    app.audit(actor, "chat_admission", &person_id, detail)
        .await?;
    publish_queue(app).await?;
    app.publish(ServerEvent::AdmissionDecided { person_id });
    Ok(true)
}
