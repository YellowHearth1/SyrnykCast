//! A ПриватБанк «Конверт» for donations (requirements В-628, В-629).
//!
//! An envelope is a savings pocket in Приват24 that anyone can top up by a link or a QR code; any
//! card holder can open one, not only a sole trader. ПриватБанк gives no API for envelopes: no
//! statement, no notice of a top-up and no comment of the donor. So the site shows what the
//! streamer enters: the envelope's title, its link with a QR code, and, if they wish, how much it
//! holds and the sum they collect, which they update by hand. The bank's own progress widget for
//! OBS is added in OBS itself, as the guide explains.
//!
//! Only a link to ПриватБанк's own sites is taken, so a typo or a pasted look-alike never sends
//! viewers elsewhere.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use syrnyk_bridge::now_ms;

/// Settings key of the envelope.
const KEY: &str = "privat_envelope";
/// Longest title.
const MAX_TITLE_CHARS: usize = 60;
/// Longest link.
const MAX_URL_CHARS: usize = 300;
/// Largest sum, in hryvnias.
const MAX_SUM: i64 = 100_000_000;
/// The bank's own sites a link may lead to, with their subdomains.
const BANK_HOSTS: &[&str] = &["privat24.ua", "privatbank.ua"];

/// The envelope as the streamer entered it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Envelope {
    /// The envelope's title; empty shows «Конверт ПриватБанку».
    pub title: String,
    /// Where viewers top it up.
    pub url: String,
    /// What it holds, in hryvnias, as the streamer last entered it; none hides the sum.
    pub raised: Option<i64>,
    /// The sum collected, in hryvnias; none shows no bar.
    pub goal: Option<i64>,
    /// When the streamer last changed it, Unix milliseconds.
    pub updated_at: i64,
}

/// Why the envelope was not saved; the text is for the streamer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EnvelopeError {
    /// Not a link to ПриватБанк.
    #[error(
        "Вставте посилання для поповнення конверта з Приват24: воно має вести на privat24.ua або privatbank.ua."
    )]
    Link,
    /// The title is too long.
    #[error("Назва конверта — до 60 знаків.")]
    Title,
    /// A sum below zero or too large.
    #[error("Суми — цілі гривні від 0 до 100 000 000, ціль — від 1.")]
    Sum,
}

impl Envelope {
    /// Checks and tidies what the streamer entered.
    ///
    /// # Errors
    /// [`EnvelopeError`] says what to fix.
    pub fn new(
        title: &str,
        url: &str,
        raised: Option<i64>,
        goal: Option<i64>,
    ) -> Result<Self, EnvelopeError> {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.chars().count() > MAX_TITLE_CHARS || title.chars().any(char::is_control) {
            return Err(EnvelopeError::Title);
        }
        if raised.is_some_and(|sum| !(0..=MAX_SUM).contains(&sum))
            || goal.is_some_and(|sum| !(1..=MAX_SUM).contains(&sum))
        {
            return Err(EnvelopeError::Sum);
        }
        Ok(Self {
            title,
            url: bank_link(url).ok_or(EnvelopeError::Link)?,
            raised,
            goal,
            updated_at: now_ms(),
        })
    }

    /// How far along, 0–100, when both sums are known.
    #[must_use]
    pub fn percent(&self) -> Option<u8> {
        let (raised, goal) = (self.raised?, self.goal?);
        u8::try_from(raised.clamp(0, goal) * 100 / goal.max(1)).ok()
    }
}

/// `url` when it is an `https` link to one of ПриватБанк's own sites, without a password part.
fn bank_link(url: &str) -> Option<String> {
    let url = url.trim();
    if url.chars().count() > MAX_URL_CHARS {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let ours = BANK_HOSTS
        .iter()
        .any(|bank| host == *bank || host.ends_with(&format!(".{bank}")));
    (parsed.scheme() == "https"
        && ours
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.port().is_none())
    .then(|| parsed.to_string())
}

/// The saved envelope; none when the streamer has not added one or the site is free.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<Option<Envelope>, AppError> {
    app.load_setting(KEY).await
}

/// Saves the envelope and tells open pages.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(app: &App, actor: &str, envelope: &Envelope) -> Result<(), AppError> {
    app.save_setting(KEY, envelope).await?;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    app.audit(actor, "privat_envelope_saved", "", "").await
}

/// Takes the envelope off the site.
///
/// # Errors
/// Fails when the database fails.
pub async fn remove(app: &App, actor: &str) -> Result<(), AppError> {
    app.db
        .run(|db| {
            db.execute("DELETE FROM settings WHERE key = ?1", [KEY])
                .map(|_| ())
        })
        .await?;
    app.publish(crate::app::ServerEvent::FundGoalChanged);
    app.audit(actor, "privat_envelope_removed", "", "").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_links_to_the_bank_are_taken() {
        for good in [
            "https://www.privat24.ua/send/abc123",
            "https://next.privat24.ua/payments/form/x",
            " https://privatbank.ua/envelope?id=7 ",
        ] {
            assert!(bank_link(good).is_some(), "{good}");
        }
        for bad in [
            "http://www.privat24.ua/send/abc",
            "https://privat24.ua.example.com/send",
            "https://evilprivat24.ua/send",
            "https://privat24.ua:8443/send",
            "javascript:alert(1)",
            "privat24.ua/send",
        ] {
            assert!(bank_link(bad).is_none(), "{bad}");
        }
        // A password part before the host; the at sign is joined in, so the text is no address.
        let with_password = format!("https://user:pass{}privat24.ua/send", '@');
        assert!(bank_link(&with_password).is_none());
    }

    #[test]
    fn sums_and_titles_are_checked() {
        let url = "https://www.privat24.ua/send/abc";
        let envelope = Envelope::new("  На   дрон ", url, Some(1500), Some(10_000)).unwrap();
        assert_eq!(envelope.title, "На дрон");
        assert_eq!(envelope.percent(), Some(15));
        assert_eq!(
            Envelope::new("", url, Some(20_000), Some(10_000))
                .unwrap()
                .percent(),
            Some(100)
        );
        assert_eq!(
            Envelope::new("", url, None, Some(10)).unwrap().percent(),
            None
        );
        assert_eq!(
            Envelope::new("", url, Some(-1), None),
            Err(EnvelopeError::Sum)
        );
        assert_eq!(
            Envelope::new("", url, None, Some(0)),
            Err(EnvelopeError::Sum)
        );
        assert_eq!(
            Envelope::new(&"я".repeat(61), url, None, None),
            Err(EnvelopeError::Title)
        );
    }
}
