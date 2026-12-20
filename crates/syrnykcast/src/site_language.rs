//! The site's main language (requirement В-743): Ukrainian or English.
//!
//! It sets defaults that suit the site's audience, such as the reminder of the minute of silence
//! (В-742). Viewers still see the interface in the language of their own browser.
//!
//! Where it comes from, first match wins: the owner's choice in «Сайт»; `language` in the
//! configuration, which the setup wizard writes from the owner's browser; the language of the
//! system the server runs on. A Ukrainian system gives Ukrainian, any other English.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};

/// Settings key of the owner's choice.
const KEY: &str = "site_language";

/// A main language a site can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SiteLanguage {
    /// Ukrainian.
    Uk,
    /// English.
    En,
}

/// Where the site's language came from, for the owner's settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The owner chose it in «Сайт».
    Owner,
    /// The setup wizard took it from the owner's browser.
    Setup,
    /// The language of the system the server runs on.
    System,
}

/// The language of a locale name such as `uk_UA.UTF-8`, `uk`, `en_US` or `C`.
#[must_use]
pub fn from_locale(locale: &str) -> SiteLanguage {
    let name = locale.trim().to_ascii_lowercase();
    if name == "uk" || name.starts_with("uk_") || name.starts_with("uk-") || name.starts_with("uk.")
    {
        SiteLanguage::Uk
    } else {
        SiteLanguage::En
    }
}

/// The first locale that names a language in the environment variables or in a locale file
/// (`/etc/locale.conf`, `/etc/default/locale`); `C` and `POSIX` name none.
fn system_locale(var: impl Fn(&str) -> Option<String>, files: &[String]) -> Option<String> {
    const KEYS: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];
    let named = |value: &str| {
        let value = value.trim().trim_matches('"');
        (!value.is_empty() && value != "C" && value != "POSIX" && !value.starts_with("C."))
            .then(|| value.to_owned())
    };
    if let Some(found) = KEYS
        .iter()
        .find_map(|key| var(key).as_deref().and_then(named))
    {
        return Some(found);
    }
    files.iter().find_map(|text| {
        KEYS.iter().find_map(|key| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
                .and_then(named)
        })
    })
}

/// The language of the system the server runs on.
#[must_use]
pub fn system() -> SiteLanguage {
    let files: Vec<String> = ["/etc/locale.conf", "/etc/default/locale"]
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect();
    system_locale(|key| std::env::var(key).ok(), &files)
        .map_or(SiteLanguage::En, |locale| from_locale(&locale))
}

/// The site's main language and where it came from.
///
/// # Errors
/// Fails when the database fails.
pub async fn current(app: &App) -> Result<(SiteLanguage, Source), AppError> {
    if let Some(chosen) = app.load_setting::<SiteLanguage>(KEY).await? {
        return Ok((chosen, Source::Owner));
    }
    Ok(match app.config.language {
        Some(language) => (language, Source::Setup),
        None => (system(), Source::System),
    })
}

/// The site's main language.
///
/// # Errors
/// Fails when the database fails.
pub async fn get(app: &App) -> Result<SiteLanguage, AppError> {
    Ok(current(app).await?.0)
}

/// Stores the owner's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(app: &App, language: SiteLanguage) -> Result<(), AppError> {
    app.save_setting(KEY, &language).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ukrainian_locale_gives_ukrainian_and_any_other_english() {
        for locale in ["uk_UA.UTF-8", "uk", "UK_UA", "uk-UA"] {
            assert_eq!(from_locale(locale), SiteLanguage::Uk, "{locale}");
        }
        for locale in ["en_US.UTF-8", "de_DE", "be_BY.UTF-8", "ukr", "", "C.UTF-8"] {
            assert_eq!(from_locale(locale), SiteLanguage::En, "{locale}");
        }
    }

    #[test]
    fn the_environment_wins_over_the_locale_file_and_c_names_no_language() {
        let file = vec!["# comment\nLANG=\"uk_UA.UTF-8\"\n".to_owned()];
        let none = |_: &str| None;
        assert_eq!(system_locale(none, &file).as_deref(), Some("uk_UA.UTF-8"));
        let english = |key: &str| (key == "LANG").then(|| "en_GB.UTF-8".to_owned());
        assert_eq!(
            system_locale(english, &file).as_deref(),
            Some("en_GB.UTF-8")
        );
        let c = |key: &str| (key == "LC_ALL").then(|| "C".to_owned());
        assert_eq!(system_locale(c, &file).as_deref(), Some("uk_UA.UTF-8"));
        let messages = |key: &str| (key == "LC_MESSAGES").then(|| "uk_UA.UTF-8".to_owned());
        assert_eq!(system_locale(messages, &[]).as_deref(), Some("uk_UA.UTF-8"));
        assert_eq!(system_locale(none, &[]), None);
    }
}
