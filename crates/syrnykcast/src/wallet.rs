//! Every viewer's wallet of the channel's currency. A Donatello donation with
//! the person's code tops it up at any time, live or not; subscriptions are bought from it. See
//! `syrnyk-core/src/wallet.rs` for the rules and `docs/SUBSCRIPTIONS.md` for the whole picture.

use crate::app::{App, AppError};
use crate::crypto::random_bytes;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};
use syrnyk_bridge::now_ms;
use syrnyk_core::wallet::{
    self as rules, CODE_LETTERS, CurrencyError, CurrencySettings, MAX_ADJUST,
};

const SETTINGS_KEY: &str = "currency";
/// Wallet changes shown to the viewer and to the streamer.
const HISTORY_SIZE: i64 = 20;
/// Longest note the streamer leaves on a change by hand.
const MAX_NOTE_CHARS: usize = 120;

/// One change of a wallet, as the history shows it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Entry {
    /// Positive for a top-up, negative for a purchase.
    pub amount: i64,
    /// `donation`, `subscription` or `owner`.
    pub kind: String,
    /// What the change was for: hryvnias, tier and months, or the streamer's note.
    pub detail: Value,
    /// When, Unix milliseconds.
    pub at: i64,
}

/// What a donation with a code put into a wallet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopUp {
    /// Whose wallet.
    pub person_id: String,
    /// Units added.
    pub credited: i64,
}

/// One change of a wallet to write.
pub(crate) struct Change<'a> {
    pub person_id: &'a str,
    pub amount: i64,
    pub kind: &'a str,
    /// A donation id, so that it counts once; empty for everything else.
    pub reference: &'a str,
    pub detail: Value,
}

/// Whether this donation already went into a wallet.
fn counted_before(db: &Connection, reference: &str) -> rusqlite::Result<bool> {
    Ok(db
        .query_row(
            "SELECT 1 FROM wallet_entries WHERE reference = ?1 AND reference <> ''",
            [reference],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Writes one change inside the caller's transaction and returns the new balance, or `Err` with
/// the balance when the wallet holds less than the change takes: a balance never goes below zero.
pub(crate) fn apply(
    db: &Connection,
    change: &Change<'_>,
    now: i64,
) -> rusqlite::Result<Result<i64, i64>> {
    let balance: i64 = db
        .query_row(
            "SELECT balance FROM wallets WHERE person_id = ?1",
            [change.person_id],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    let after = balance.saturating_add(change.amount);
    if after < 0 {
        return Ok(Err(balance));
    }
    db.execute(
        "INSERT INTO wallet_entries (person_id, amount, kind, reference, detail, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![change.person_id, change.amount, change.kind, change.reference, change.detail.to_string(), now],
    )?;
    db.execute(
        "INSERT INTO wallets (person_id, balance, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(person_id) DO UPDATE SET balance = ?2, updated_at = ?3",
        params![change.person_id, after, now],
    )?;
    Ok(Ok(after))
}

/// The channel's currency.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<CurrencySettings, AppError> {
    Ok(app.load_setting(SETTINGS_KEY).await?.unwrap_or_default())
}

/// Checks and saves the currency.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    settings: CurrencySettings,
) -> Result<Result<CurrencySettings, CurrencyError>, AppError> {
    let settings = match rules::normalize(settings) {
        Ok(settings) => settings,
        Err(error) => return Ok(Err(error)),
    };
    app.save_setting(SETTINGS_KEY, &settings).await?;
    app.audit(
        actor,
        "currency.saved",
        "",
        &settings.amount(settings.per_hryvnia.into()),
    )
    .await?;
    Ok(Ok(settings))
}

/// The person's code for donation messages, made on first request.
///
/// # Errors
/// Fails when the database or randomness fails.
pub async fn code_for(app: &App, person_id: String) -> Result<String, AppError> {
    loop {
        let bytes: [u8; CODE_LETTERS] = random_bytes()?;
        let candidate = rules::code_from(&bytes);
        let person = person_id.clone();
        let code = app
            .db
            .run(move |db| {
                if let Some(code) = db
                    .query_row(
                        "SELECT code FROM wallet_codes WHERE person_id = ?1",
                        [&person],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()?
                {
                    return Ok(Some(code));
                }
                // A clash with someone else's code is astronomically rare; then a new one is drawn.
                let added = db.execute(
                    "INSERT OR IGNORE INTO wallet_codes (person_id, code) VALUES (?1, ?2)",
                    (&person, &candidate),
                )?;
                Ok((added > 0).then_some(candidate))
            })
            .await?;
        if let Some(code) = code {
            return Ok(code);
        }
    }
}

/// What the person's wallet holds.
///
/// # Errors
/// Fails when the database fails.
pub async fn balance(app: &App, person_id: String) -> Result<i64, AppError> {
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT balance FROM wallets WHERE person_id = ?1",
                [&person_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()
        })
        .await?
        .unwrap_or(0))
}

/// The latest changes of the person's wallet, newest first.
///
/// # Errors
/// Fails when the database fails.
pub async fn history(app: &App, person_id: String) -> Result<Vec<Entry>, AppError> {
    Ok(app
        .db
        .run(move |db| {
            let mut statement = db.prepare(
                "SELECT amount, kind, detail, at FROM wallet_entries WHERE person_id = ?1 ORDER BY id DESC LIMIT ?2",
            )?;
            let rows = statement.query_map(params![person_id, HISTORY_SIZE], |row| {
                let detail: String = row.get(2)?;
                Ok(Entry {
                    amount: row.get(0)?,
                    kind: row.get(1)?,
                    detail: serde_json::from_str(&detail).unwrap_or(Value::Null),
                    at: row.get(3)?,
                })
            })?;
            rows.collect()
        })
        .await?)
}

/// Tops up the wallet whose code the donation message carries, once per donation. Works whether
/// the stream is live or not: the Donatello check runs all the time the server does.
///
/// # Errors
/// Fails when the database fails.
pub async fn credit_donation(
    app: &App,
    donation_id: String,
    message: &str,
    hryvnias: u32,
) -> Result<Option<TopUp>, AppError> {
    let Some(code) = rules::find_code(message) else {
        return Ok(None);
    };
    let credited = settings(app).await?.credit_for(hryvnias);
    if credited <= 0 {
        return Ok(None);
    }
    let now = now_ms();
    app.db
        .run(move |db| {
            let transaction = db.transaction()?;
            let person: Option<String> = transaction
                .query_row(
                    "SELECT person_id FROM wallet_codes WHERE code = ?1",
                    [&code],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(person_id) = person else {
                return Ok(None);
            };
            if counted_before(&transaction, &donation_id)? {
                return Ok(None);
            }
            let change = Change {
                person_id: &person_id,
                amount: credited,
                kind: "donation",
                reference: &donation_id,
                detail: json!({ "hryvnias": hryvnias }),
            };
            // A top-up only adds, so it always fits.
            let added = apply(&transaction, &change, now)?.is_ok();
            transaction.commit()?;
            Ok(added.then_some(TopUp {
                person_id,
                credited,
            }))
        })
        .await
        .map_err(Into::into)
}

/// Why the streamer's change by hand was refused; the text is for the streamer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdjustError {
    /// Zero, or a typo with too many digits.
    #[error("Вкажіть число від 1 до {MAX_ADJUST}, зі знаком мінус, щоб списати.")]
    Amount,
    /// No such person.
    #[error("Такої людини немає.")]
    Unknown,
    /// Taking more than the wallet holds; the balance as the streamer reads it.
    #[error("У гаманці лише {0}, більше списати не можна.")]
    NotEnough(String),
}

/// Adds to or takes from a wallet by hand, for a donation without the code or a mistake.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn adjust(
    app: &App,
    actor: &str,
    person_id: String,
    amount: i64,
    note: &str,
) -> Result<Result<i64, AdjustError>, AppError> {
    if amount == 0 || amount.abs() > MAX_ADJUST {
        return Ok(Err(AdjustError::Amount));
    }
    let note: String = note.trim().chars().take(MAX_NOTE_CHARS).collect();
    let now = now_ms();
    let person = person_id.clone();
    let detail = json!({ "note": note });
    let outcome = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let exists = transaction
                .query_row("SELECT 1 FROM people WHERE id = ?1", [&person], |_| Ok(()))
                .optional()?
                .is_some();
            if !exists {
                return Ok(None);
            }
            let change = Change {
                person_id: &person,
                amount,
                kind: "owner",
                reference: "",
                detail,
            };
            let outcome = apply(&transaction, &change, now)?;
            transaction.commit()?;
            Ok(Some(outcome))
        })
        .await?;
    let balance = match outcome {
        None => return Ok(Err(AdjustError::Unknown)),
        Some(Ok(balance)) => balance,
        Some(Err(balance)) => {
            let shown = settings(app).await?.amount(balance);
            return Ok(Err(AdjustError::NotEnough(shown)));
        }
    };
    // The note goes to the log too, so the reason is there when somebody asks later.
    let logged = if note.is_empty() {
        amount.to_string()
    } else {
        format!("{amount}: {note}")
    };
    app.audit(actor, "wallet.adjusted", &person_id, &logged)
        .await?;
    Ok(Ok(balance))
}

/// Largest donation typed by hand, hryvnias: far above any real one, it only catches typos.
const MAX_MISSED_HRYVNIAS: u32 = 1_000_000;

/// Why a donation that never reached the wallet was not credited.
#[derive(Debug, thiserror::Error)]
pub enum MissedError {
    /// The sum is zero or a typo with too many digits.
    #[error("Вкажіть, скільки гривень заплатив глядач: від 1 до {MAX_MISSED_HRYVNIAS}.")]
    Amount,
    /// Nothing says why the money is added.
    #[error("Напишіть причину: що сталося з донатом, коли й на яку суму.")]
    Reason,
    /// No such person.
    #[error("Такої людини немає.")]
    Unknown,
    /// A free site has no wallets.
    #[error("Сайт безплатний: гаманців на ньому немає.")]
    FreeSite,
}

/// Credits a donation that went through on Donatello but never reached the wallet, for example
/// when the code was mistyped or the server was off too long (requirement В-585). The streamer
/// types the hryvnias the viewer paid; the rate turns them into the currency exactly as an
/// automatic top-up would, and the reason goes to the wallet's history and the log.
///
/// # Errors
/// Returns the streamer's mistake, or fails when the database fails.
pub async fn credit_missed_donation(
    app: &App,
    actor: &str,
    person_id: String,
    hryvnias: u32,
    reason: &str,
) -> Result<Result<i64, MissedError>, AppError> {
    if app.site().free_site {
        return Ok(Err(MissedError::FreeSite));
    }
    if !(1..=MAX_MISSED_HRYVNIAS).contains(&hryvnias) {
        return Ok(Err(MissedError::Amount));
    }
    let reason: String = reason.trim().chars().take(MAX_NOTE_CHARS).collect();
    if reason.is_empty() {
        return Ok(Err(MissedError::Reason));
    }
    let credited = settings(app).await?.credit_for(hryvnias);
    let now = now_ms();
    let person = person_id.clone();
    let detail = json!({ "hryvnias": hryvnias, "note": reason, "manual": true });
    let done = app
        .db
        .run(move |db| {
            let transaction = db.transaction()?;
            let known = transaction
                .query_row("SELECT 1 FROM people WHERE id = ?1", [&person], |_| Ok(()))
                .optional()?
                .is_some();
            if !known {
                return Ok(false);
            }
            let change = Change {
                person_id: &person,
                amount: credited,
                kind: "donation",
                reference: "",
                detail,
            };
            // Adding never lacks money.
            let _ = apply(&transaction, &change, now)?;
            transaction.commit()?;
            Ok(true)
        })
        .await?;
    if !done {
        return Ok(Err(MissedError::Unknown));
    }
    app.audit(
        actor,
        "wallet.missed_donation",
        &person_id,
        &format!("{hryvnias} грн → {credited}: {reason}"),
    )
    .await?;
    Ok(Ok(credited))
}
