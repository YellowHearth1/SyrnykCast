//! Transfers to the streamer's ПриватБанк sole-trader (ФОП) account (requirement В-628).
//!
//! ПриватБанк has no API for a person's own cards, but a sole trader's account has «Автоклієнт»: a
//! token made in Приват24 for business, limited to balances and statements. The owner pastes the
//! token and the account number; the server reads the day's statement once a minute and takes
//! every new incoming transfer in hryvnias as a donation: a «Підтримка» line in chat, the wallet
//! whose `SC-…` code the payment's purpose carries, and the running fundraising goal.
//!
//! A sole trader's account also gets ordinary payments from clients, so by default only a transfer
//! whose purpose carries a wallet code or the word «донат» counts; the owner may count every
//! incoming transfer instead. The payer's name and the purpose stay out of the chat by default: a
//! bank transfer's purpose is often written by the payer's bank and may hold their full name or
//! a contract number. The owner may show the purpose, without the wallet code.
//!
//! The first read after connecting or after a start counts transfers into wallets and the goal
//! without chat lines, so a restart never fills the chat with old transfers.
//!
//! The API (ПриватБанк's «API для Автоклієнта», December 2026): the token goes in the `token`
//! header; `GET /api/statements/settings` tells whether the bank is ready (`phase` `WRK`, and
//! `work_balance` `N`), and `GET /api/statements/transactions/interim?acc=…&limit=100` lists the
//! account's movements since the previous banking day, a page at a time (`exist_next_page`,
//! `next_page_id` → `followId`). A movement is incoming when `TRANTYPE` is `C` and booked when
//! `PR_PR` is `r`; `REF` with `REFN` names it; `SUM` is text such as `150.50`, `CCY` the currency
//! and `OSND` the purpose. The bank asks for at most one request a second.

use crate::app::{App, AppError};
use crate::donatello::{ANONYMOUS, MAX_MESSAGE_CHARS, shorten, without_code};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use thiserror::Error;
use tokio::task::JoinHandle;

/// Encrypted storage key of the token, the account and the owner's choices.
const SECRET_KEY: &str = "privatbank";
/// Settings key of the movements already counted.
const SEEN_KEY: &str = "privatbank_seen";
/// Movement ids remembered, so none counts twice, even after a restart.
const SEEN_LIMIT: usize = 1000;
/// Pages read at most in one turn: 1000 movements a day is far more than a streamer gets.
const MAX_PAGES: usize = 10;
/// Longest pause between reads after errors.
const LONGEST_PAUSE: Duration = Duration::from_secs(600);
/// Longest token accepted.
const MAX_TOKEN_CHARS: usize = 400;
/// The word that marks a transfer as a donation when it carries no wallet code.
const DONATION_WORD: &str = "донат";

/// Reading ПриватБанк failed.
#[derive(Debug, Error)]
pub enum PrivatError {
    /// The text cannot be a token.
    #[error("Це не схоже на токен Автоклієнта. Скопіюйте його ще раз у Приват24 для бізнесу.")]
    BadToken,
    /// The account number is malformed.
    #[error("Вкажіть рахунок ФОП: IBAN, що починається з UA, або номер рахунку з цифр.")]
    BadAccount,
    /// The bank refused the token.
    #[error(
        "ПриватБанк не прийняв токен. Перевірте, що скопійовано весь токен і що Автоклієнт увімкнено."
    )]
    Refused,
    /// The bank is closing the day and asks to wait.
    #[error(
        "ПриватБанк зараз закриває операційний день і просить зачекати. Сервер спробує ще раз сам."
    )]
    Busy,
    /// The bank answered in an unknown way.
    #[error(
        "ПриватБанк відповів не так, як очікувалося ({0}). Можливо, вони змінили API: напишіть про це розробникам SyrnykCast."
    )]
    Unexpected(String),
    /// The bank could not be reached.
    #[error("Не вдалося зв'язатися з ПриватБанком. Перевірте інтернет і спробуйте за хвилину.")]
    Unreachable,
    /// Internal failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// The token, the account and what counts.
#[derive(Clone, Serialize, Deserialize)]
struct StoredKey {
    token: String,
    account: String,
    /// Every incoming transfer is a donation, not only those with a code or «донат».
    #[serde(default)]
    every_transfer: bool,
    /// The purpose shows in the chat line, without the wallet code.
    #[serde(default)]
    show_purpose: bool,
}

impl fmt::Debug for StoredKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoredKey")
            .field("every_transfer", &self.every_transfer)
            .field("show_purpose", &self.show_purpose)
            .finish_non_exhaustive()
    }
}

/// What the creator's panel shows.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct PrivatStatus {
    /// A token is saved and the last read worked.
    pub connected: bool,
    /// The account's last four characters, so the owner recognises it.
    pub account_end: String,
    /// Every incoming transfer counts.
    pub every_transfer: bool,
    /// The purpose shows in chat.
    pub show_purpose: bool,
    /// Last successful read, Unix milliseconds.
    pub checked_at: i64,
    /// What went wrong last time, for the owner.
    pub error: String,
}

/// The running reader.
#[derive(Default)]
pub struct PrivatState {
    status: Mutex<Option<PrivatStatus>>,
    task: Mutex<Option<JoinHandle<()>>>,
    seen: Mutex<VecDeque<String>>,
}

impl PrivatState {
    fn update(&self, change: impl FnOnce(&mut PrivatStatus)) {
        if let Some(status) = self
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            change(status);
        }
    }

    fn set(&self, status: Option<PrivatStatus>) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }

    fn replace_task(&self, task: Option<JoinHandle<()>>) {
        let old = std::mem::replace(
            &mut *self.task.lock().unwrap_or_else(PoisonError::into_inner),
            task,
        );
        if let Some(old) = old {
            old.abort();
        }
    }
}

/// One movement of the statement, as the bank sends it.
#[derive(Debug, Clone, Deserialize)]
struct Movement {
    #[serde(rename = "REF", default)]
    reference: String,
    #[serde(rename = "REFN", default, deserialize_with = "text")]
    reference_part: String,
    #[serde(rename = "TRANTYPE", default)]
    kind: String,
    #[serde(rename = "PR_PR", default)]
    state: String,
    #[serde(rename = "SUM", default, deserialize_with = "text")]
    sum: String,
    #[serde(rename = "CCY", default)]
    currency: String,
    #[serde(rename = "OSND", default)]
    purpose: String,
}

/// The bank sends some numbers as text and some as numbers; both are read as text.
fn text<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(reader)? {
        Value::String(text) => text,
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    })
}

impl Movement {
    fn id(&self) -> String {
        format!("{}-{}", self.reference, self.reference_part)
    }

    /// Kopiyky of a booked incoming transfer in hryvnias; `None` for anything else.
    fn incoming_kopiyky(&self) -> Option<i64> {
        if self.kind != "C" || self.state != "r" || self.currency != "UAH" {
            return None;
        }
        kopiyky(&self.sum).filter(|amount| *amount > 0)
    }

    fn is_donation(&self, every_transfer: bool) -> bool {
        every_transfer
            || syrnyk_core::wallet::find_code(&self.purpose).is_some()
            || self.purpose.to_lowercase().contains(DONATION_WORD)
    }
}

/// `150`, `150.5`, `150.50` or `150,50` hryvnias in kopiyky.
fn kopiyky(sum: &str) -> Option<i64> {
    let sum = sum.trim().replace(',', ".");
    let (whole, part) = sum.split_once('.').unwrap_or((&sum, ""));
    if whole.is_empty() || !whole.bytes().all(|byte| byte.is_ascii_digit()) || part.len() > 2 {
        return None;
    }
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let whole: i64 = whole.parse().ok()?;
    let part: i64 = if part.is_empty() {
        0
    } else {
        format!("{part:0<2}").parse().ok()?
    };
    whole.checked_mul(100)?.checked_add(part)
}

/// Where the reader stands, or `None` when no token is saved.
#[must_use]
pub fn status(app: &App) -> Option<PrivatStatus> {
    app.privatbank
        .status
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Checks the token, saves it with the account and the choices, and starts reading. Transfers
/// made before this moment are counted into wallets and the goal but not shown in chat. An empty
/// token keeps the saved one, so the owner changes the choices without pasting it again.
///
/// # Errors
/// Fails when the token is refused or the account is malformed.
pub async fn connect(
    app: &Arc<App>,
    token: &str,
    account: &str,
    every_transfer: bool,
    show_purpose: bool,
    actor: &str,
) -> Result<PrivatStatus, PrivatError> {
    let token = if token.trim().is_empty() {
        app.load_secret::<StoredKey>(SECRET_KEY.into())
            .await?
            .ok_or(PrivatError::BadToken)?
            .token
    } else {
        clean_token(token)?
    };
    let stored = StoredKey {
        token,
        account: clean_account(account)?,
        every_transfer,
        show_purpose,
    };
    ready(app, &stored.token).await?;
    app.save_secret(SECRET_KEY.into(), &stored).await?;
    app.audit(
        actor,
        "privatbank_connected",
        &account_end(&stored.account),
        "",
    )
    .await?;
    let status = PrivatStatus {
        connected: true,
        account_end: account_end(&stored.account),
        every_transfer,
        show_purpose,
        checked_at: now_ms(),
        error: String::new(),
    };
    app.privatbank.set(Some(status.clone()));
    let task = tokio::spawn(watch(Arc::clone(app), stored));
    app.privatbank.replace_task(Some(task));
    Ok(status)
}

/// Forgets the token and stops reading.
///
/// # Errors
/// Fails when the database cannot be written.
pub async fn disconnect(app: &App, actor: &str) -> Result<(), AppError> {
    app.privatbank.replace_task(None);
    app.privatbank.set(None);
    app.delete_secret(SECRET_KEY.into()).await?;
    app.audit(actor, "privatbank_disconnected", "", "").await
}

/// Starts reading at server start when a token is saved.
///
/// # Errors
/// Fails when the stored token cannot be read.
pub async fn resume(app: &Arc<App>) -> Result<(), AppError> {
    let Some(stored) = app.load_secret::<StoredKey>(SECRET_KEY.into()).await? else {
        return Ok(());
    };
    let seen: Vec<String> = app.load_setting(SEEN_KEY).await?.unwrap_or_default();
    *app.privatbank
        .seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = seen.into();
    app.privatbank.set(Some(PrivatStatus {
        account_end: account_end(&stored.account),
        every_transfer: stored.every_transfer,
        show_purpose: stored.show_purpose,
        ..PrivatStatus::default()
    }));
    let task = tokio::spawn(watch(Arc::clone(app), stored));
    app.privatbank.replace_task(Some(task));
    Ok(())
}

/// Reads the statement until the token is removed or replaced. The first read only counts.
async fn watch(app: Arc<App>, stored: StoredKey) {
    let every = app.endpoints.privatbank_poll;
    let mut pause = Duration::ZERO;
    let mut first = true;
    loop {
        tokio::time::sleep(pause).await;
        match check(&app, &stored, !first).await {
            Ok(()) => {
                first = false;
                pause = every;
                app.privatbank.update(|status| {
                    status.connected = true;
                    status.checked_at = now_ms();
                    status.error.clear();
                });
            }
            Err(error) => {
                tracing::warn!(%error, "ПриватБанк read failed");
                pause = (pause.max(every) * 2).min(LONGEST_PAUSE);
                let text = error.to_string();
                app.privatbank.update(|status| {
                    status.connected = false;
                    status.error = text;
                });
            }
        }
    }
}

/// Counts the incoming transfers not seen before; with `announce`, each also gets a chat line.
async fn check(app: &App, stored: &StoredKey, announce: bool) -> Result<(), PrivatError> {
    ready(app, &stored.token).await?;
    let mut follow: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut query = vec![("acc", stored.account.clone()), ("limit", "100".to_owned())];
        if let Some(follow) = &follow {
            query.push(("followId", follow.clone()));
        }
        let answer = get(
            app,
            &stored.token,
            "/api/statements/transactions/interim",
            &query,
        )
        .await?;
        let movements: Vec<Movement> = serde_json::from_value(answer["transactions"].clone())
            .map_err(|_| PrivatError::Unexpected("transactions".into()))?;
        for movement in &movements {
            take(app, stored, movement, announce).await?;
        }
        follow = answer["next_page_id"]
            .as_str()
            .filter(|_| answer["exist_next_page"].as_bool() == Some(true))
            .map(str::to_owned);
        if follow.is_none() {
            break;
        }
    }
    Ok(())
}

/// Counts a donation once.
async fn take(
    app: &App,
    stored: &StoredKey,
    movement: &Movement,
    announce: bool,
) -> Result<(), AppError> {
    let Some(amount) = movement.incoming_kopiyky() else {
        return Ok(());
    };
    if !movement.is_donation(stored.every_transfer) {
        return Ok(());
    }
    let id = movement.id();
    let seen = || {
        app.privatbank
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    };
    if seen().contains(&id) {
        return Ok(());
    }
    let reference = format!("privat-{id}");
    if !app.site().free_site
        && let Ok(hryvnias) = u32::try_from(amount / 100)
    {
        crate::fund_goal::count_donation(app, reference.clone(), hryvnias, "").await?;
        crate::wallet::credit_donation(app, reference.clone(), &movement.purpose, hryvnias).await?;
    }
    // Noted only after the money is counted: counting twice does nothing, while a transfer noted
    // too early would be lost if the server stopped in between.
    let remembered = {
        let mut seen = seen();
        seen.push_back(id);
        while seen.len() > SEEN_LIMIT {
            seen.pop_front();
        }
        Vec::from(seen.clone())
    };
    app.save_setting(SEEN_KEY, &remembered).await?;
    if !announce {
        return Ok(());
    }
    let message = if stored.show_purpose {
        shorten(&without_code(&movement.purpose), MAX_MESSAGE_CHARS)
    } else {
        String::new()
    };
    crate::chat::announce_donation(
        app,
        crate::chat::Donation {
            id: reference,
            name: ANONYMOUS.to_owned(),
            amount: amount_text(amount),
            message,
            source: "ПриватБанк",
        },
    )
    .await
}

/// `150 ₴` or `150,50 ₴`, with a no-break space before the sign.
fn amount_text(kopiyky: i64) -> String {
    let (whole, part) = (kopiyky / 100, kopiyky % 100);
    if part == 0 {
        format!("{whole}\u{a0}₴")
    } else {
        format!("{whole},{part:02}\u{a0}₴")
    }
}

/// Whether the bank answers now: its day is open and no closing job runs.
async fn ready(app: &App, token: &str) -> Result<(), PrivatError> {
    let settings = get(app, token, "/api/statements/settings", &[]).await?;
    if settings["phase"]
        .as_str()
        .is_some_and(|phase| phase != "WRK")
        || settings["work_balance"].as_str() == Some("Y")
    {
        return Err(PrivatError::Busy);
    }
    Ok(())
}

fn clean_token(token: &str) -> Result<String, PrivatError> {
    let token = token.trim();
    if token.is_empty()
        || token.chars().count() > MAX_TOKEN_CHARS
        || !token.chars().all(|c| c.is_ascii_graphic())
    {
        return Err(PrivatError::BadToken);
    }
    Ok(token.to_owned())
}

/// A Ukrainian IBAN or a plain account number of up to 14 digits, without spaces; a 16-digit card
/// number is no account.
fn clean_account(account: &str) -> Result<String, PrivatError> {
    let account: String = account
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let iban = account.len() == 29
        && account.starts_with("UA")
        && account[2..].bytes().all(|byte| byte.is_ascii_digit());
    let plain =
        (5..=14).contains(&account.len()) && account.bytes().all(|byte| byte.is_ascii_digit());
    if iban || plain {
        Ok(account)
    } else {
        Err(PrivatError::BadAccount)
    }
}

fn account_end(account: &str) -> String {
    account
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

async fn get(
    app: &App,
    token: &str,
    path: &str,
    query: &[(&str, String)],
) -> Result<Value, PrivatError> {
    let response = app
        .http
        .get(format!(
            "{}{path}",
            app.endpoints.privatbank_api.trim_end_matches('/')
        ))
        .query(query)
        .header("token", token)
        .header("Content-Type", "application/json;charset=utf8")
        .header(
            "User-Agent",
            concat!("SyrnykCast/", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|_| PrivatError::Unreachable)?;
    let status = response.status().as_u16();
    let answer: Value = crate::netguard::read_json(response)
        .await
        .unwrap_or_default();
    match status {
        200..=299 if answer["status"] != "ERROR" => Ok(answer),
        401 | 403 => Err(PrivatError::Refused),
        other => Err(PrivatError::Unexpected(format!(
            "{}: {other}",
            path.rsplit('/').next().unwrap_or("?")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movement(kind: &str, state: &str, sum: &str, purpose: &str) -> Movement {
        Movement {
            reference: "R1".into(),
            reference_part: "1".into(),
            kind: kind.into(),
            state: state.into(),
            sum: sum.into(),
            currency: "UAH".into(),
            purpose: purpose.into(),
        }
    }

    #[test]
    fn sums_read_as_kopiyky() {
        assert_eq!(kopiyky("150"), Some(15_000));
        assert_eq!(kopiyky("150.5"), Some(15_050));
        assert_eq!(kopiyky("0.01"), Some(1));
        assert_eq!(kopiyky("150,50"), Some(15_050));
        assert_eq!(kopiyky("-5.00"), None);
        assert_eq!(kopiyky("1.234"), None);
        assert_eq!(kopiyky(""), None);
        assert_eq!(amount_text(15_050), "150,50\u{a0}₴");
        assert_eq!(amount_text(15_000), "150\u{a0}₴");
    }

    #[test]
    fn only_booked_incoming_hryvnias_with_a_code_or_the_word_count() {
        let gift = movement("C", "r", "100.00", "Донат на стрім");
        assert_eq!(gift.incoming_kopiyky(), Some(10_000));
        assert!(gift.is_donation(false));
        assert!(movement("C", "r", "100.00", "оплата sc-7f3k9q").is_donation(false));
        let client = movement("C", "r", "5000.00", "Оплата за договором 12");
        assert!(!client.is_donation(false));
        assert!(client.is_donation(true));
        assert_eq!(
            movement("D", "r", "100.00", "донат").incoming_kopiyky(),
            None
        );
        assert_eq!(
            movement("C", "p", "100.00", "донат").incoming_kopiyky(),
            None
        );
        let mut dollars = movement("C", "r", "100.00", "донат");
        dollars.currency = "USD".into();
        assert_eq!(dollars.incoming_kopiyky(), None);
    }

    #[test]
    fn accounts_are_ibans_or_numbers() {
        assert_eq!(
            clean_account("ua 2130 5299 0000 0260 0000 0000 001").unwrap(),
            "UA213052990000026000000000001"
        );
        assert_eq!(clean_account("26001234567890").unwrap(), "26001234567890");
        assert!(clean_account("UA21-305299").is_err());
        assert!(clean_account("../../etc").is_err());
        assert_eq!(account_end("UA213052990000026000000000001"), "0001");
    }
}
