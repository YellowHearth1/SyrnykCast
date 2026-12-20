//! Lystuvalka relay on the site, slice 3 (docs/MESSENGER-PROTOCOL.md, sections 4.1, 4.3, 4.4).
//!
//! Every device of a person has a mailbox with a random 256-bit id. People of this site put sealed
//! envelopes there; the device takes them and confirms, and the site deletes a confirmed envelope
//! at once. An unconfirmed envelope lives no longer than the owner allows, and a full mailbox
//! refuses new envelopes instead of dropping old ones. The site keeps only the bytes, their size
//! and the time they came: no sender, so there is no record of who writes to whom. Messaging is
//! experimental until slice 6, so it starts switched off.

use crate::app::{App, AppError};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::sync::{Arc, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::mailbox::{self, PAGE, Settings};
use syrnyk_core::pacing::SlidingWindow;
use syrnyk_msg::{Deployment, Envelope};

const KEY: &str = "messaging";
const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * 60 * MINUTE_MS;
/// How often expired envelopes are deleted even when nobody reads or writes.
const SWEEP: Duration = Duration::from_secs(60 * 60);

/// The owner's relay settings.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn settings(app: &App) -> Result<Settings, AppError> {
    Ok(app
        .load_setting::<Settings>(KEY)
        .await?
        .unwrap_or_default()
        .normalized())
}

/// Saves the owner's relay settings within their limits.
///
/// # Errors
/// Fails when the settings cannot be written.
pub async fn save_settings(
    app: &App,
    actor: &str,
    settings: Settings,
) -> Result<Settings, AppError> {
    let settings = settings.normalized();
    app.save_setting(KEY, &settings).await?;
    app.audit(
        actor,
        "messaging.saved",
        "",
        &format!(
            "enabled={} days={} mib={} envelopes={}",
            settings.enabled, settings.retention_days, settings.quota_mib, settings.quota_envelopes
        ),
    )
    .await?;
    Ok(settings)
}

/// A mailbox as its owner sees it.
#[derive(Debug, Clone, Serialize)]
pub struct Mailbox {
    /// The id a sender puts envelopes to.
    pub id: String,
    /// When it was made.
    pub created_at: i64,
    /// Envelopes waiting.
    pub waiting: u64,
    /// Their bytes.
    pub bytes: u64,
}

/// An envelope handed to the device.
#[derive(Debug, Clone)]
pub struct Stored {
    /// Number to confirm it with.
    pub id: i64,
    /// The sealed bytes.
    pub data: Vec<u8>,
    /// When the site took it.
    pub received_at: i64,
}

/// Why the relay refused.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    /// The person already has a mailbox for every device allowed.
    #[error(
        "Можна мати щонайбільше {} скриньок, по одній на пристрій.",
        mailbox::MAX_MAILBOXES_PER_PERSON
    )]
    TooManyMailboxes,
    /// No such mailbox, or it is not this person's.
    #[error("Такої скриньки немає.")]
    NoMailbox,
    /// The bytes are not an envelope this site accepts.
    #[error("Це не конверт Листувалки, який приймає цей сайт: {0}.")]
    NotEnvelope(String),
    /// The mailbox is full; old envelopes are never dropped to make room.
    #[error(
        "Скринька одержувача заповнена, тож конверт не прийнято. Він зможе отримати нові, щойно забере старі."
    )]
    Full,
    /// The sender sent too much.
    #[error("Забагато конвертів: можна {per_minute} за хвилину й {per_day} за добу.", per_minute = mailbox::SENDS_PER_MINUTE, per_day = mailbox::SENDS_PER_DAY)]
    TooMany,
    /// Storage failed.
    #[error(transparent)]
    App(#[from] AppError),
}

impl From<crate::db::DbError> for Refusal {
    fn from(error: crate::db::DbError) -> Self {
        Self::App(error.into())
    }
}

fn now() -> u64 {
    u64::try_from(now_ms()).unwrap_or(0)
}

fn as_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Makes a mailbox for one device of a person.
///
/// # Errors
/// Refuses past the per-person limit; fails when storage fails.
pub async fn create(app: &App, person: String) -> Result<String, Refusal> {
    let id = hex::encode(crate::crypto::random_bytes::<32>().map_err(AppError::from)?);
    let made = id.clone();
    let created = app
        .db
        .run(move |db| {
            let tx = db.transaction()?;
            let count: i64 = tx.query_row(
                "SELECT COUNT(*) FROM msg_mailboxes WHERE person_id = ?1",
                params![person],
                |row| row.get(0),
            )?;
            if usize::try_from(count).unwrap_or(usize::MAX) >= mailbox::MAX_MAILBOXES_PER_PERSON {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO msg_mailboxes (id, person_id, created_at) VALUES (?1, ?2, ?3)",
                params![made, person, now_ms()],
            )?;
            tx.commit()?;
            Ok(true)
        })
        .await?;
    if created {
        Ok(id)
    } else {
        Err(Refusal::TooManyMailboxes)
    }
}

/// The person's mailboxes with what waits in each.
///
/// # Errors
/// Fails when storage fails.
pub async fn list(app: &App, person: String) -> Result<Vec<Mailbox>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT m.id, m.created_at, COUNT(e.id), COALESCE(SUM(e.size), 0)
                 FROM msg_mailboxes m LEFT JOIN msg_envelopes e ON e.mailbox_id = m.id
                 WHERE m.person_id = ?1 GROUP BY m.id ORDER BY m.created_at, m.id",
            )?;
            statement
                .query_map(params![person], |row| {
                    Ok(Mailbox {
                        id: row.get(0)?,
                        created_at: row.get(1)?,
                        waiting: u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
                        bytes: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
                    })
                })?
                .collect()
        })
        .await?)
}

/// Deletes a mailbox of the person with everything in it.
///
/// # Errors
/// Fails when storage fails.
pub async fn remove(app: &App, person: String, id: String) -> Result<bool, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM msg_mailboxes WHERE id = ?1 AND person_id = ?2",
                params![id, person],
            )
        })
        .await?
        > 0)
}

/// Counts one envelope against the sender's limits; false when either is spent.
fn may_send(app: &App, sender: &str) -> bool {
    let now = now();
    let mut limits = app
        .chat_limits
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let keys = [
        (
            format!("msg-minute:{sender}"),
            mailbox::SENDS_PER_MINUTE,
            MINUTE_MS,
        ),
        (format!("msg-day:{sender}"), mailbox::SENDS_PER_DAY, DAY_MS),
    ];
    // Look at both before taking from either, so a refused envelope costs nothing.
    for (key, limit, window) in &keys {
        let free = limits
            .entry(key.clone())
            .or_insert_with(|| SlidingWindow::new(*limit, *window, 0))
            .wait_ms(now)
            == 0;
        if !free {
            return false;
        }
    }
    keys.iter().all(|(key, _, _)| {
        limits
            .get_mut(key)
            .is_some_and(|window| window.try_acquire(now))
    })
}

/// Puts an envelope from a person of this site into a mailbox.
///
/// # Errors
/// Refuses what is not an envelope, a missing or full mailbox and a sender past the limits.
pub async fn deposit(app: &App, sender: &str, id: String, data: Vec<u8>) -> Result<(), Refusal> {
    let settings = settings(app).await?;
    if !mailbox::is_mailbox_id(&id) {
        return Err(Refusal::NoMailbox);
    }
    // Slice 3 runs on the development profile; the public one comes with suite A (slice 7a).
    Envelope::decode(&data, Deployment::Development)
        .map_err(|error| Refusal::NotEnvelope(error.to_string()))?;
    if !may_send(app, sender) {
        return Err(Refusal::TooMany);
    }
    let cutoff = as_i64(settings.expired_before(now()));
    let size = u64::try_from(data.len()).unwrap_or(u64::MAX);
    app.db
        .run(move |db| {
            let tx = db.transaction()?;
            tx.execute(
                "DELETE FROM msg_envelopes WHERE mailbox_id = ?1 AND received_at < ?2",
                params![id, cutoff],
            )?;
            let found: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT (SELECT COUNT(*) FROM msg_envelopes WHERE mailbox_id = m.id),
                            (SELECT COALESCE(SUM(size), 0) FROM msg_envelopes WHERE mailbox_id = m.id)
                     FROM msg_mailboxes m WHERE m.id = ?1",
                    params![id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((count, bytes)) = found else {
                return Ok(Err(Refusal::NoMailbox));
            };
            let count = u64::try_from(count).unwrap_or(0);
            let bytes = u64::try_from(bytes).unwrap_or(0);
            if !settings.has_room(count, bytes, size) {
                tx.commit()?;
                return Ok(Err(Refusal::Full));
            }
            tx.execute(
                "INSERT INTO msg_envelopes (mailbox_id, data, size, received_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, data, as_i64(size), now_ms()],
            )?;
            tx.commit()?;
            Ok(Ok(()))
        })
        .await?
}

/// The oldest envelopes waiting in a mailbox of the person, at most [`PAGE`].
///
/// # Errors
/// Refuses a mailbox that is not the person's; fails when storage fails.
pub async fn fetch(app: &App, person: String, id: String) -> Result<Vec<Stored>, Refusal> {
    let cutoff = as_i64(settings(app).await?.expired_before(now()));
    let page = as_i64(u64::try_from(PAGE).unwrap_or(u64::MAX));
    app.db
        .run(move |db| {
            if !owns(db, &person, &id)? {
                return Ok(Err(Refusal::NoMailbox));
            }
            db.execute(
                "DELETE FROM msg_envelopes WHERE mailbox_id = ?1 AND received_at < ?2",
                params![id, cutoff],
            )?;
            let mut statement = db.prepare(
                "SELECT id, data, received_at FROM msg_envelopes WHERE mailbox_id = ?1
                 ORDER BY id LIMIT ?2",
            )?;
            let envelopes = statement
                .query_map(params![id, page], |row| {
                    Ok(Stored {
                        id: row.get(0)?,
                        data: row.get(1)?,
                        received_at: row.get(2)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Ok(envelopes))
        })
        .await?
}

/// Deletes envelopes the device confirmed; answers how many were deleted.
///
/// # Errors
/// Refuses a mailbox that is not the person's; fails when storage fails.
pub async fn confirm(
    app: &App,
    person: String,
    id: String,
    envelopes: Vec<i64>,
) -> Result<usize, Refusal> {
    app.db
        .run(move |db| {
            if !owns(db, &person, &id)? {
                return Ok(Err(Refusal::NoMailbox));
            }
            let tx = db.transaction()?;
            let mut deleted = 0;
            for envelope in envelopes.into_iter().take(PAGE) {
                deleted += tx.execute(
                    "DELETE FROM msg_envelopes WHERE id = ?1 AND mailbox_id = ?2",
                    params![envelope, id],
                )?;
            }
            tx.commit()?;
            Ok(Ok(deleted))
        })
        .await?
}

fn owns(db: &rusqlite::Connection, person: &str, id: &str) -> rusqlite::Result<bool> {
    db.query_row(
        "SELECT 1 FROM msg_mailboxes WHERE id = ?1 AND person_id = ?2",
        params![id, person],
        |_| Ok(()),
    )
    .optional()
    .map(|found| found.is_some())
}

/// Deletes every envelope older than the owner allows.
///
/// # Errors
/// Fails when storage fails.
pub async fn sweep(app: &App) -> Result<usize, AppError> {
    let cutoff = as_i64(settings(app).await?.expired_before(now()));
    Ok(app
        .db
        .run(move |db| {
            db.execute(
                "DELETE FROM msg_envelopes WHERE received_at < ?1",
                params![cutoff],
            )
        })
        .await?)
}

/// Deletes expired envelopes every hour, whether or not the site is live.
pub fn spawn(app: Arc<App>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(SWEEP);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if let Err(error) = sweep(&app).await {
                tracing::error!(%error, "could not delete expired envelopes");
            }
        }
    })
}
