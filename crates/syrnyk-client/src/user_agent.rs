//! How the app introduces itself to sites: the User-Agent string of its pages.
//!
//! Some people switch it because of a site that serves a poorer page to an unknown browser, or a phone layout on a computer. The
//! app offers a few common browsers and a string of one's own. The ready strings follow the
//! browsers' current versions, checked on 19 November 2026 at
//! <https://product-details.mozilla.org/1.0/firefox_versions.json> (Firefox 160) and Google's
//! version history API (Chrome 159); only the major version is given, as browsers do themselves.

use serde::{Deserialize, Serialize};

/// Format version of [`AppSettings`].
pub const SETTINGS_VERSION: u32 = 1;
/// Longest own string; real ones are about 150 characters.
pub const MAX_CUSTOM_CHARS: usize = 512;
/// The id that means the string written by the person.
pub const CUSTOM: &str = "custom";

/// Ready strings: id, name in the app, the string itself.
pub const PRESETS: [(&str, &str, &str); 4] = [
    (
        "firefox_linux",
        "Firefox на Linux",
        "Mozilla/5.0 (X11; Linux x86_64; rv:160.0) Gecko/20100101 Firefox/160.0",
    ),
    (
        "firefox_windows",
        "Firefox на Windows",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:160.0) Gecko/20100101 Firefox/160.0",
    ),
    (
        "chrome_windows",
        "Chrome на Windows",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36",
    ),
    (
        "chrome_android",
        "Chrome на Android-телефоні",
        "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Mobile Safari/537.36",
    ),
];

/// Settings of the app itself, kept beside the channel list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Format version.
    pub version: u32,
    /// Which string the pages send: empty keeps the engine's own, a preset id, or [`CUSTOM`].
    pub user_agent: String,
    /// The person's own string, used when `user_agent` is [`CUSTOM`].
    pub custom_user_agent: String,
    /// What the shared list of streamers never shows (В-320).
    pub hidden: crate::hidden::Hidden,
}

/// Why a choice was refused. Messages are shown in the app.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UserAgentError {
    /// Not one of the ready strings.
    #[error("Такого варіанта немає.")]
    Unknown,
    /// The own string is empty, too long or has letters a header cannot carry.
    #[error(
        "Свій рядок має бути від 1 до 512 символів, лише латиниця, цифри, пробіли й звичайні знаки."
    )]
    BadCustom,
}

/// A header value may hold only visible ASCII and spaces; anything else breaks requests.
fn valid_custom(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_CUSTOM_CHARS
        && text.bytes().all(|byte| (0x20..=0x7e).contains(&byte))
}

impl AppSettings {
    /// Checks a choice and keeps it.
    ///
    /// # Errors
    /// Fails on an unknown id or a bad own string.
    pub fn choose_user_agent(&mut self, id: &str, custom: &str) -> Result<(), UserAgentError> {
        let custom = custom.trim();
        match id {
            "" => {}
            CUSTOM if !valid_custom(custom) => return Err(UserAgentError::BadCustom),
            CUSTOM => self.custom_user_agent = custom.to_owned(),
            known if PRESETS.iter().any(|(preset, ..)| *preset == known) => {}
            _ => return Err(UserAgentError::Unknown),
        }
        id.clone_into(&mut self.user_agent);
        self.version = SETTINGS_VERSION;
        Ok(())
    }

    /// The string pages send; none keeps the engine's own.
    #[must_use]
    pub fn user_agent_string(&self) -> Option<String> {
        match self.user_agent.as_str() {
            "" => None,
            CUSTOM => valid_custom(&self.custom_user_agent).then(|| self.custom_user_agent.clone()),
            id => PRESETS
                .iter()
                .find(|(preset, ..)| *preset == id)
                .map(|(.., text)| (*text).to_owned()),
        }
    }

    /// Reads saved settings; anything unreadable gives the defaults.
    #[must_use]
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// Settings as saved.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn by_default_the_engine_keeps_its_own_string() {
        assert_eq!(AppSettings::default().user_agent_string(), None);
    }

    #[test]
    fn a_ready_string_is_used_as_it_is() {
        let mut settings = AppSettings::default();
        settings.choose_user_agent("firefox_linux", "").unwrap();
        let text = settings.user_agent_string().unwrap();
        assert!(
            text.contains("Firefox/160.0") && text.contains("Linux"),
            "{text}"
        );
        settings.choose_user_agent("", "").unwrap();
        assert_eq!(settings.user_agent_string(), None);
    }

    #[test]
    fn every_ready_string_is_a_valid_header() {
        for (id, title, text) in PRESETS {
            assert!(valid_custom(text), "{id}");
            assert!(!title.is_empty());
        }
    }

    #[test]
    fn an_own_string_is_checked_and_kept_after_a_restart() {
        let mut settings = AppSettings::default();
        assert_eq!(
            settings.choose_user_agent(CUSTOM, "  "),
            Err(UserAgentError::BadCustom)
        );
        assert_eq!(
            settings.choose_user_agent(CUSTOM, "Mozilla/5.0\r\nX-Evil: 1"),
            Err(UserAgentError::BadCustom)
        );
        assert_eq!(
            settings.choose_user_agent(CUSTOM, "Браузер"),
            Err(UserAgentError::BadCustom)
        );
        assert_eq!(
            settings.choose_user_agent(CUSTOM, &"a".repeat(MAX_CUSTOM_CHARS + 1)),
            Err(UserAgentError::BadCustom)
        );
        assert_eq!(
            settings.user_agent_string(),
            None,
            "a refused choice changes nothing"
        );
        settings
            .choose_user_agent(CUSTOM, " MyTV/1.0 (SmartTV) ")
            .unwrap();
        let again = AppSettings::from_json(&settings.to_json());
        assert_eq!(
            again.user_agent_string().as_deref(),
            Some("MyTV/1.0 (SmartTV)")
        );
        assert_eq!(again.version, SETTINGS_VERSION);
    }

    #[test]
    fn unknown_choices_and_broken_files_fall_back_safely() {
        let mut settings = AppSettings::default();
        assert_eq!(
            settings.choose_user_agent("netscape", ""),
            Err(UserAgentError::Unknown)
        );
        let from_newer = AppSettings::from_json(r#"{"version": 9, "user_agent": "opera_2030"}"#);
        assert_eq!(from_newer.user_agent_string(), None);
        assert_eq!(AppSettings::from_json("{broken"), AppSettings::default());
    }
}
