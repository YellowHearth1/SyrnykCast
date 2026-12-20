//! Quotes of the channel (В-03, В-15). The book lives in the settings; the team adds quotes in the
//! panel or with `!додати_цитату` in any chat, and `!цитата` shows them (`crate::commands`).

use crate::app::{App, AppError};
use std::sync::LazyLock;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::Platform;
use syrnyk_core::filter::WordAction;
use syrnyk_core::quotes::{Book, QuoteError};
use thiserror::Error;
use tokio::sync::Mutex;

/// Settings key of the book.
const KEY: &str = "quotes";
/// One change at a time, so two quotes saved together both keep their numbers.
static WRITING: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

/// Why a quote could not be saved or removed.
#[derive(Debug, Error)]
pub enum QuotesError {
    /// Database failure.
    #[error(transparent)]
    Internal(#[from] AppError),
    /// The quote itself is wrong; the text is for whoever tried.
    #[error(transparent)]
    Invalid(#[from] QuoteError),
    /// The word filter does not let the text through.
    #[error("Фільтр слів не пропускає цю цитату.")]
    Filtered,
    /// No quote has that number.
    #[error("Немає такої цитати.")]
    Unknown,
}

/// The channel's quotes.
///
/// # Errors
/// Fails when the database fails or the stored book is unreadable.
pub async fn book(app: &App) -> Result<Book, AppError> {
    Ok(app.load_setting::<Book>(KEY).await?.unwrap_or_default())
}

/// Saves a quote and returns its number. The game on air is kept with it.
///
/// # Errors
/// Fails for a wrong or filtered text, a full book or a database error.
pub async fn add(app: &App, actor: &str, text: &str) -> Result<u32, QuotesError> {
    if app.word_rules().check(text, Platform::SyrnykCast).action != WordAction::Allow {
        return Err(QuotesError::Filtered);
    }
    let _writing = WRITING.lock().await;
    let mut book = book(app).await?;
    let now = u64::try_from(now_ms()).unwrap_or(0);
    let number = book.add(text, actor, &app.site().game_title, now)?;
    app.save_setting(KEY, &book).await?;
    app.audit(actor, "quotes.added", &number.to_string(), "")
        .await?;
    Ok(number)
}

/// Removes a quote; its number is not given to another one.
///
/// # Errors
/// Fails for an unknown number or a database error.
pub async fn remove(app: &App, actor: &str, number: u32) -> Result<(), QuotesError> {
    let _writing = WRITING.lock().await;
    let mut book = book(app).await?;
    if !book.remove(number) {
        return Err(QuotesError::Unknown);
    }
    app.save_setting(KEY, &book).await?;
    app.audit(actor, "quotes.removed", &number.to_string(), "")
        .await?;
    Ok(())
}
