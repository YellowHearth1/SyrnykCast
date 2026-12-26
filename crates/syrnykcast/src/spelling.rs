//! Spelling and grammar for the streamer's public texts through LanguageTool (owner's decision
//! of 25 December 2026): only for the site's owner, only for what the channel shows to everybody
//! (panels under the stream, the stream's title, the own-site card), never for the chat.
//!
//! The server sends nothing anywhere until the owner names a LanguageTool server: their own one
//! (the `languagetool` Docker image on the same computer, `http://localhost:8010`) or a public one,
//! which then receives the text being checked. Viewers' spelling stays with their browser or phone.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};

/// Where the owner's choice is kept.
const KEY: &str = "languagetool";
/// Longest text sent in one check: the longest panel is 4000 characters.
pub const MAX_TEXT_CHARS: usize = 20_000;
/// Suggestions shown for one mistake.
const MAX_REPLACEMENTS: usize = 5;
/// A check that takes longer than this is given up.
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// The owner's choice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Spelling {
    /// The LanguageTool server's address, without `/v2/check`; empty when the check is off.
    pub url: String,
}

/// One mistake, with offsets in UTF-16 code units, as LanguageTool counts and as a browser does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mistake {
    /// Where it starts.
    pub offset: usize,
    /// How long it is.
    pub length: usize,
    /// What is wrong, in the text's language.
    pub message: String,
    /// What could stand there instead, best first.
    pub replacements: Vec<String>,
}

/// Why the check did not happen; the text is for the streamer.
#[derive(Debug, thiserror::Error)]
pub enum SpellingError {
    /// The owner has not named a server.
    #[error(
        "Перевірку правопису вимкнено: вкажіть сервер LanguageTool у «Налаштування» → «Правопис»."
    )]
    Off,
    /// Not a web address.
    #[error(
        "Адреса сервера LanguageTool — це посилання http:// чи https://, як-от http://localhost:8010."
    )]
    Url,
    /// The text is longer than one check takes.
    #[error("Задовгий текст: щонайбільше 20 000 знаків за раз.")]
    TooLong,
    /// The server did not answer or answered with something else.
    #[error("Сервер LanguageTool не відповів як слід. Перевірте адресу й чи він працює.")]
    Server,
    /// The database failed.
    #[error(transparent)]
    App(#[from] AppError),
}

/// The owner's choice; off by default.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<Spelling, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Checks and saves the owner's choice.
///
/// # Errors
/// Refuses an address that is not http(s); fails when the database fails.
pub async fn save_settings(
    app: &App,
    actor: &str,
    choice: Spelling,
) -> Result<Spelling, SpellingError> {
    let url = choice.url.trim().trim_end_matches('/').to_owned();
    if !url.is_empty() {
        let parsed = url::Url::parse(&url).map_err(|_| SpellingError::Url)?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.host_str().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(SpellingError::Url);
        }
    }
    let saved = Spelling { url };
    app.save_setting(KEY, &saved).await?;
    let state = if saved.url.is_empty() { "off" } else { "on" };
    app.audit(actor, "spelling_saved", "", state).await?;
    Ok(saved)
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    matches: Vec<Match>,
}

#[derive(Deserialize)]
struct Match {
    offset: usize,
    length: usize,
    #[serde(default)]
    message: String,
    #[serde(default)]
    replacements: Vec<Replacement>,
}

#[derive(Deserialize)]
struct Replacement {
    value: String,
}

/// The language LanguageTool is asked for: Ukrainian, English, or its own guess.
fn language_code(language: &str) -> &'static str {
    match language {
        "uk" => "uk-UA",
        "en" => "en-US",
        _ => "auto",
    }
}

/// Sends the text to the owner's LanguageTool server and hands its mistakes back.
///
/// # Errors
/// Fails when the check is off, the text is too long or the server does not answer as it should.
pub async fn check(app: &App, text: &str, language: &str) -> Result<Vec<Mistake>, SpellingError> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(SpellingError::TooLong);
    }
    let url = settings(app).await?.url;
    if url.is_empty() {
        return Err(SpellingError::Off);
    }
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    // The owner chose the server and only the owner can ask, so it may be on this computer or in
    // the home network; the answer is still read with a size limit.
    let response = app
        .http
        .post(format!("{url}/v2/check"))
        .timeout(TIMEOUT)
        .form(&[("text", text), ("language", language_code(language))])
        .send()
        .await
        .map_err(|_| SpellingError::Server)?;
    if !response.status().is_success() {
        return Err(SpellingError::Server);
    }
    let answer: Answer = crate::netguard::read_json(response)
        .await
        .map_err(|_| SpellingError::Server)?;
    let units = text.encode_utf16().count();
    Ok(answer
        .matches
        .into_iter()
        .filter(|found| found.length > 0 && found.offset.saturating_add(found.length) <= units)
        .map(|found| Mistake {
            offset: found.offset,
            length: found.length,
            message: found.message.chars().take(300).collect(),
            replacements: found
                .replacements
                .into_iter()
                .take(MAX_REPLACEMENTS)
                .map(|replacement| replacement.value.chars().take(100).collect())
                .collect(),
        })
        .collect())
}
