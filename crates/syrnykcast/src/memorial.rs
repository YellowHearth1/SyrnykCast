//! The national minute of silence at 9:00 Kyiv time (a feature for Ukrainian streamers).
//!
//! Every day at 9:00 Ukraine remembers the defenders and the civilians killed by muscovy's war.
//! While the stream is live, the channel's bot writes a quiet reminder in the site's chat at that
//! minute. It is on by default when the site's main language is Ukrainian (В-742, В-743) and off
//! otherwise; the streamer switches it in «Сайт», and that choice is kept whatever the language.

use crate::app::{App, AppError};
use crate::site_language::SiteLanguage;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use syrnyk_bridge::now_ms;
use syrnyk_core::chat::NoticeKind;
use syrnyk_core::kyiv_time::{self, KyivRule};

/// Settings key of [`MinuteOfSilence`].
const KEY: &str = "minute_of_silence";
/// The system's time-zone file for Kyiv.
const ZONE_FILE: &str = "/usr/share/zoneinfo/Europe/Kyiv";
/// How often the time is checked; well inside the minute.
const CHECK_EVERY: Duration = Duration::from_secs(20);
/// What the bot writes.
pub const TEXT: &str = "9:00 — загальнонаціональна хвилина мовчання. Вшануймо загиблих захисників і захисниць України та мирних людей, яких забрала війна.";

/// Whether the reminder is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MinuteOfSilence {
    /// The bot writes the reminder during a live stream.
    pub enabled: bool,
}

impl Default for MinuteOfSilence {
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl MinuteOfSilence {
    /// What a site gets until its streamer decides: the reminder is for Ukrainian sites.
    #[must_use]
    pub fn default_for(language: SiteLanguage) -> Self {
        Self {
            enabled: language == SiteLanguage::Uk,
        }
    }
}

/// The streamer's choice, or the default for the site's main language.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<MinuteOfSilence, AppError> {
    match app.load_setting(KEY).await? {
        Some(chosen) => Ok(chosen),
        None => Ok(MinuteOfSilence::default_for(
            crate::site_language::get(app).await?,
        )),
    }
}

/// Stores the streamer's choice.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(app: &App, value: MinuteOfSilence) -> Result<(), AppError> {
    app.save_setting(KEY, &value).await
}

/// Kyiv's rule from the system's time-zone database, read once; the EU rule without it.
#[must_use]
pub fn rule() -> KyivRule {
    static RULE: OnceLock<KyivRule> = OnceLock::new();
    *RULE.get_or_init(|| {
        std::fs::read(ZONE_FILE)
            .ok()
            .and_then(|bytes| kyiv_time::rule_from_tzif(&bytes))
            .unwrap_or_default()
    })
}

/// The day (year, month, day) when it is 9:00 in Kyiv at `unix_s`, if it is.
#[must_use]
pub fn nine_oclock(rule: KyivRule, unix_s: i64) -> Option<(i64, i64, i64)> {
    let (year, month, day, hour, minute) = kyiv_time::local(rule, unix_s);
    (hour == 9 && minute == 0).then_some((year, month, day))
}

/// Writes the reminder once a day at 9:00 Kyiv time while the stream is live.
pub async fn run(app: Arc<App>) {
    let rule = rule();
    let mut last_day = None;
    loop {
        tokio::time::sleep(CHECK_EVERY).await;
        let Some(day) = nine_oclock(rule, now_ms() / 1_000) else {
            continue;
        };
        if last_day == Some(day) || !crate::lifecycle::public_status(&app).live {
            continue;
        }
        match settings(&app).await {
            Ok(choice) if choice.enabled => {
                last_day = Some(day);
                let bot = app.site().bot_name.clone();
                if let Err(error) =
                    crate::chat::publish_site_notice(&app, &bot, TEXT, NoticeKind::Other).await
                {
                    tracing::warn!(%error, "the minute of silence reminder failed");
                }
            }
            Ok(_) => last_day = Some(day),
            Err(error) => tracing::warn!(%error, "could not read the minute of silence setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_nine_in_kyiv_once_a_minute_a_day() {
        let rule = KyivRule::default();
        // 2026-11-20 07:00:30 UTC is 09:00:30 in Kyiv (winter time).
        assert_eq!(nine_oclock(rule, 1_795_158_030), Some((2026, 11, 20)));
        assert_eq!(nine_oclock(rule, 1_795_158_090), None, "9:01");
        assert_eq!(nine_oclock(rule, 1_795_154_430), None, "8:00");
    }

    #[test]
    fn the_reminder_starts_on_only_for_ukrainian_sites() {
        assert!(MinuteOfSilence::default_for(SiteLanguage::Uk).enabled);
        assert!(!MinuteOfSilence::default_for(SiteLanguage::En).enabled);
    }

    #[test]
    fn the_systems_zone_file_is_read_when_there() {
        if let Ok(bytes) = std::fs::read(ZONE_FILE) {
            assert!(kyiv_time::rule_from_tzif(&bytes).is_some());
        }
    }
}
