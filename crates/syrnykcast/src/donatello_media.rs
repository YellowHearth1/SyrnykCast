//! The video a donor picks on Donatello together with a donation (`interactionMedia`, В-543, В-578).
//!
//! Donatello sends a link and the second to start from. While the streamer has this switched on,
//! the fragment joins the ordinary queue of requests (`media_requests`) and passes the same checks
//! as a viewer's own request: the queue is open, the stream is live when that is asked for, YouTube
//! knows the video and lets other sites show it, there is room, and the person is not blocked.
//! Donatello does not say how long the donor paid for, so the streamer sets the longest fragment.
//!
//! The donation itself never depends on its video: it is counted and shown first, and a video that
//! is refused only leaves the reason in the panel. The link comes from a stranger, so nothing of
//! it reaches the chat, the log or the panel; only the eleven letters of a YouTube video go further.

use crate::app::{App, AppError};
use crate::donatello::ANONYMOUS;
use crate::media_requests::{FromDonation, Refusal, order_from_donation};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use syrnyk_bridge::now_ms;
use syrnyk_core::media_requests::{MAX_INSTANT_S, MIN_FRAGMENT_S, link_start, parse_time};

/// Settings key of [`VideoSettings`].
const KEY: &str = "donatello_media";
/// Settings key of [`LastVideo`].
const LAST_KEY: &str = "donatello_media_last";
/// Longest fragment on a new site, in seconds.
const DEFAULT_MAX_S: i64 = 60;
/// Longest link worth reading.
const MAX_LINK_CHARS: usize = 500;
/// The latest second a video may start from: a day, far beyond any real video.
const LATEST_START_S: i64 = 24 * 60 * 60;

/// What the streamer chose for videos of donations. Off until they turn it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    /// Videos of donations join the queue of requests.
    pub enabled: bool,
    /// Longest fragment, in seconds.
    pub max_s: i64,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            max_s: DEFAULT_MAX_S,
        }
    }
}

/// What became of the last video, for the panel: neither the link nor the donor's name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LastVideo {
    /// When the donation came, Unix milliseconds; 0 when there was none yet.
    pub at: i64,
    /// It joined the queue.
    pub queued: bool,
    /// Why it did not, for the streamer.
    pub reason: String,
}

/// The video of one donation as Donatello sent it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Video {
    /// The donation's id on the site, `dn-…`: one donation orders one video.
    pub donation_id: String,
    /// The donor's name, empty when it must stay hidden.
    pub name: String,
    /// The donor's words, where a wallet code may stand.
    pub message: String,
    /// `interactionMedia`.
    pub link: Value,
    /// `interactionMediaStartTime`.
    pub start: Value,
    /// The donation may be shown to people.
    pub shown: bool,
}

/// The streamer's choice.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn settings(app: &App) -> Result<VideoSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// What became of the last video.
///
/// # Errors
/// Fails when the settings cannot be read.
pub async fn last(app: &App) -> Result<LastVideo, AppError> {
    Ok(app.load_setting(LAST_KEY).await?.unwrap_or_default())
}

/// Saves the streamer's choice; `None` when the length is out of range.
///
/// # Errors
/// Fails when the settings cannot be written.
pub async fn save_settings(
    app: &App,
    actor: &str,
    choice: VideoSettings,
) -> Result<Option<VideoSettings>, AppError> {
    if !(MIN_FRAGMENT_S..=MAX_INSTANT_S).contains(&choice.max_s) {
        return Ok(None);
    }
    app.save_setting(KEY, &choice).await?;
    app.audit(
        actor,
        "donatello_media_saved",
        "",
        if choice.enabled { "on" } else { "off" },
    )
    .await?;
    Ok(Some(choice))
}

/// Puts the video of a donation in the queue of requests, if there is one and the streamer takes
/// them. The same donation, sent twice, orders its video once.
///
/// # Errors
/// Fails when the database fails; a refused video is not an error.
pub(crate) async fn take(app: &App, video: Video) -> Result<(), AppError> {
    let link = video.link.as_str().unwrap_or("").trim();
    if link.is_empty() {
        return Ok(());
    }
    let choice = settings(app).await?;
    if !choice.enabled {
        return Ok(());
    }
    let ordered = if !video.shown {
        Err("донат позначено на Donatello як такий, що не показується".to_owned())
    } else if link.chars().count() > MAX_LINK_CHARS {
        Err(reason(&Refusal::BadLink))
    } else {
        let order = FromDonation {
            donation_id: video.donation_id,
            person_id: person_by_code(app, &video.message).await?,
            person_name: if video.name.is_empty() {
                ANONYMOUS.to_owned()
            } else {
                crate::chat::donor_name(app, video.name)
            },
            start_s: start_second(link, &video.start),
            seconds: choice.max_s,
        };
        match order_from_donation(app, link, order).await {
            Ok(Some(_)) => Ok(()),
            // Sent again: the first time is already noted.
            Ok(None) => return Ok(()),
            Err(Refusal::App(error)) => return Err(error),
            Err(refusal) => Err(reason(&refusal)),
        }
    };
    app.save_setting(
        LAST_KEY,
        &LastVideo {
            at: now_ms(),
            queued: ordered.is_ok(),
            reason: ordered.err().unwrap_or_default(),
        },
    )
    .await
}

/// The second to start from: Donatello's own field, else the moment the link names, else the start.
fn start_second(link: &str, start: &Value) -> i64 {
    let given = match start {
        #[allow(clippy::cast_possible_truncation)]
        Value::Number(number) => number.as_f64().map(|seconds| seconds as i64),
        Value::String(text) => parse_time(text),
        _ => None,
    };
    given
        .filter(|seconds| *seconds > 0)
        .or_else(|| link_start(link))
        .unwrap_or(0)
        .clamp(0, LATEST_START_S)
}

/// The person whose wallet code stands in the donor's words: their blocks and limits apply.
async fn person_by_code(app: &App, message: &str) -> Result<Option<String>, AppError> {
    let Some(code) = syrnyk_core::wallet::find_code(message) else {
        return Ok(None);
    };
    Ok(app
        .db
        .run(move |db| {
            db.query_row(
                "SELECT person_id FROM wallet_codes WHERE code = ?1",
                [&code],
                |row| row.get(0),
            )
            .optional()
        })
        .await?)
}

/// Why a video did not join the queue, in words for the streamer.
pub(crate) fn reason(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Closed => "замовлення відео вимкнено в розділі «Замовлення відео»",
        Refusal::NotLive => "етер не йшов, а замовлення приймаються лише під час етеру",
        Refusal::BadLink => "це не відео з YouTube",
        Refusal::NoVideo => {
            "YouTube не знайшов відео або не дозволяє показувати його на інших сайтах"
        }
        Refusal::QueueFull => "черга замовлень була заповнена",
        Refusal::TooMany(_) => "у цієї людини вже досить замовлень у черзі",
        Refusal::Blocked(_) => "цю людину заблоковано на сайті",
        other => return other.to_string(),
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_start_is_read_from_the_field_then_from_the_link() {
        let link = "https://youtu.be/dQw4w9WgXcQ?t=90";
        for (start, expected) in [
            (json!("15"), 15),
            (json!(15), 15),
            (json!(15.7), 15),
            (json!("1:05"), 65),
            (json!("0"), 90),
            (json!(""), 90),
            (json!(null), 90),
            (json!(-5), 90),
            (json!("не число"), 90),
            (json!({"a": 1}), 90),
            (json!(1e300), LATEST_START_S),
        ] {
            assert_eq!(start_second(link, &start), expected, "{start}");
        }
        assert_eq!(start_second("dQw4w9WgXcQ", &json!("0")), 0);
    }

    #[test]
    fn the_streamer_reads_the_reason_without_the_viewers_wording() {
        assert_eq!(reason(&Refusal::BadLink), "це не відео з YouTube");
        assert!(!reason(&Refusal::TooMany(3)).contains("У вас"));
        assert!(!reason(&Refusal::Blocked("Вас заблоковано".into())).contains("Вас"));
    }
}
