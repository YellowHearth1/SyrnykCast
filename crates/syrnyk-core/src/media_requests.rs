//! Video and music requests from YouTube (requirements В-412,
//! В-413, В-415, В-430, В-436 and В-444).
//!
//! A viewer orders a fragment of a YouTube video — from one moment to another, so a long intro does
//! not eat their minutes — and the request player in OBS plays it on stream. The minutes come from
//! the month's allowance of their subscription first, then from minutes bought with the channel's
//! currency. What is not played (the video ended early, the streamer skipped it) comes back.
//!
//! These are the rules only; the server keeps the queue and the minutes.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Length of a YouTube video id.
pub const VIDEO_ID_LEN: usize = 11;
/// Shortest fragment worth ordering, seconds.
pub const MIN_FRAGMENT_S: i64 = 5;
/// Longest single fragment, seconds: an hour, the largest monthly allowance.
pub const MAX_FRAGMENT_S: i64 = 60 * 60;
/// Most requests the queue may hold, whatever the streamer sets.
pub const MAX_QUEUE: u32 = 100;
/// Hosts whose links are YouTube videos.
const HOSTS: [&str; 7] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtube-nocookie.com",
    "www.youtube-nocookie.com",
    "youtu.be",
];

/// What the streamer sets for requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RequestSettings {
    /// Requests are open. Off on a new site: the streamer turns them on.
    pub enabled: bool,
    /// Requests are taken only while the stream is live.
    pub only_live: bool,
    /// Most requests waiting at once.
    pub max_queue: u32,
    /// Most requests one person may have waiting at once.
    pub max_per_person: u32,
    /// Minutes in one block that can be bought with the channel's currency.
    pub block_minutes: u32,
    /// Price of one block in the channel's currency (for example 20 for 10 minutes).
    pub block_price: i64,
    /// The bot writes «Зараз грає» in chat when a request starts.
    pub announce: bool,
    /// Points for one minute of instant playback (В-503); 0 keeps it off until
    /// the streamer chooses a price.
    pub instant_price: i64,
    /// Longest instant playback, seconds.
    pub instant_max_s: i64,
}

impl Default for RequestSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            only_live: true,
            max_queue: 20,
            max_per_person: 3,
            block_minutes: 10,
            block_price: 20,
            announce: true,
            instant_price: 0,
            instant_max_s: DEFAULT_INSTANT_S,
        }
    }
}

/// Longest instant playback on a new site: a minute, enough for a sound or a short clip.
pub const DEFAULT_INSTANT_S: i64 = 60;
/// Longest instant playback the streamer may allow: ten minutes; it interrupts the queue.
pub const MAX_INSTANT_S: i64 = 600;
/// Highest price of one minute of instant playback, in points.
pub const MAX_INSTANT_PRICE: i64 = 1_000_000;

/// Settings that cannot be used.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum SettingsError {
    /// A price or a size is out of range.
    #[error("Розмір черги, хвилини й ціна мають бути додатними числами в розумних межах.")]
    OutOfRange,
    /// The instant playback's price or length is out of range.
    #[error(
        "Ціна хвилини миттєвого відтворення — від 0 до {MAX_INSTANT_PRICE} балів, найдовше відтворення — від {MIN_FRAGMENT_S} до {MAX_INSTANT_S} секунд."
    )]
    InstantOutOfRange,
}

/// Checks the streamer's settings and keeps the numbers sane.
///
/// # Errors
/// Fails when a number is zero or absurdly large.
pub fn normalize(mut settings: RequestSettings) -> Result<RequestSettings, SettingsError> {
    if settings.max_queue == 0
        || settings.max_per_person == 0
        || settings.block_minutes == 0
        || settings.block_minutes > 60
        || !(0..=1_000_000).contains(&settings.block_price)
    {
        return Err(SettingsError::OutOfRange);
    }
    if !(0..=MAX_INSTANT_PRICE).contains(&settings.instant_price)
        || !(MIN_FRAGMENT_S..=MAX_INSTANT_S).contains(&settings.instant_max_s)
    {
        return Err(SettingsError::InstantOutOfRange);
    }
    settings.max_queue = settings.max_queue.min(MAX_QUEUE);
    settings.max_per_person = settings.max_per_person.min(settings.max_queue);
    Ok(settings)
}

/// The id of a YouTube video in a link people paste, or the id itself.
#[must_use]
pub fn video_id(text: &str) -> Option<String> {
    let text = text.trim();
    if valid_id(text) {
        return Some(text.to_owned());
    }
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"))
        .unwrap_or(text);
    let rest = rest.split('#').next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    if !HOSTS.contains(&host.as_str()) {
        return None;
    }
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let candidate = if host == "youtu.be" {
        Some(path)
    } else if path == "watch" {
        query_value(query, "v")
    } else {
        ["shorts/", "live/", "embed/", "v/"]
            .iter()
            .find_map(|prefix| path.strip_prefix(prefix))
    }?;
    let candidate = candidate.split('/').next().unwrap_or_default();
    valid_id(candidate).then(|| candidate.to_owned())
}

/// The moment a link starts at (`t=90`, `t=1m30s`, `start=90`), if it says so.
#[must_use]
pub fn link_start(text: &str) -> Option<i64> {
    let query = text
        .split_once('?')?
        .1
        .split('#')
        .next()
        .unwrap_or_default();
    let value = query_value(query, "t").or_else(|| query_value(query, "start"))?;
    parse_time(value).or_else(|| youtube_duration(value))
}

fn query_value<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

fn valid_id(text: &str) -> bool {
    text.len() == VIDEO_ID_LEN
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Reads `1m30s`, `2h`, `45s`.
fn youtube_duration(text: &str) -> Option<i64> {
    let mut total = 0_i64;
    let mut number = String::new();
    let mut seen = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let value: i64 = number.parse().ok()?;
        number.clear();
        let unit = match c {
            'h' => 3_600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        // Checked: a link may name any number.
        total = total.checked_add(value.checked_mul(unit)?)?;
        seen = true;
    }
    if !number.is_empty() {
        total = total.checked_add(number.parse().ok()?)?;
        seen = true;
    }
    seen.then_some(total)
}

/// Reads a moment written as people write it: `83`, `1:23`, `1:02:03`.
#[must_use]
pub fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() || text.len() > 9 {
        return None;
    }
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() > 3 || parts.iter().any(|part| part.is_empty()) {
        return None;
    }
    let mut total = 0_i64;
    for (index, part) in parts.iter().enumerate() {
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let value: i64 = part.parse().ok()?;
        // Minutes and seconds after a colon stay below 60.
        if index > 0 && value >= 60 {
            return None;
        }
        total = total * 60 + value;
    }
    Some(total)
}

/// A moment written back for people: `1:23`, `1:02:03`.
#[must_use]
pub fn format_time(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes, rest) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

/// The part of a video to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fragment {
    /// From this second.
    pub start_s: i64,
    /// Up to this second.
    pub end_s: i64,
}

impl Fragment {
    /// How long it plays.
    #[must_use]
    pub const fn seconds(self) -> i64 {
        self.end_s - self.start_s
    }
}

/// A fragment that cannot be ordered.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum FragmentError {
    /// The end is not after the start.
    #[error("Кінець має бути пізніше за початок.")]
    Backwards,
    /// Too short to be worth it.
    #[error("Фрагмент надто короткий: щонайменше {MIN_FRAGMENT_S} секунд.")]
    TooShort,
    /// Longer than a request may be.
    #[error("Один фрагмент може тривати щонайбільше годину.")]
    TooLong,
}

/// Checks the part of the video a viewer chose.
///
/// # Errors
/// Fails when the end is before the start or the fragment is too short or too long.
pub fn fragment(start_s: i64, end_s: i64) -> Result<Fragment, FragmentError> {
    let start_s = start_s.max(0);
    if end_s <= start_s {
        return Err(FragmentError::Backwards);
    }
    let length = end_s - start_s;
    if length < MIN_FRAGMENT_S {
        return Err(FragmentError::TooShort);
    }
    if length > MAX_FRAGMENT_S {
        return Err(FragmentError::TooLong);
    }
    Ok(Fragment { start_s, end_s })
}

/// Where the seconds of a request come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Charge {
    /// From this month's subscription allowance.
    pub subscription: i64,
    /// From minutes bought with the channel's currency.
    pub bought: i64,
}

impl Charge {
    /// Seconds in all.
    #[must_use]
    pub const fn total(self) -> i64 {
        self.subscription + self.bought
    }
}

/// Takes `seconds` from the subscription first (its minutes end with the month), then from bought
/// minutes; `None` when both together are not enough.
#[must_use]
pub fn charge(seconds: i64, subscription_left: i64, bought_left: i64) -> Option<Charge> {
    let from_subscription = seconds.min(subscription_left.max(0));
    let from_bought = seconds - from_subscription;
    (from_bought <= bought_left.max(0)).then_some(Charge {
        subscription: from_subscription,
        bought: from_bought,
    })
}

/// What goes back when only `played` of a request's seconds were used. Bought minutes come back
/// first: they do not run out with the month, so the viewer keeps the most.
#[must_use]
pub fn refund(charged: Charge, played: i64) -> Charge {
    let unplayed = (charged.total() - played.max(0)).max(0);
    let bought = unplayed.min(charged.bought);
    Charge {
        subscription: (unplayed - bought).min(charged.subscription),
        bought,
    }
}

/// Price of `blocks` blocks of minutes, or `None` if it overflows.
#[must_use]
pub fn price(settings: &RequestSettings, blocks: u32) -> Option<i64> {
    settings.block_price.checked_mul(i64::from(blocks))
}

/// Points for `seconds` of instant playback at `price_per_minute`, counted by the second and
/// rounded up, so a short sound never costs nothing; `None` if it overflows.
#[must_use]
pub fn instant_cost(price_per_minute: i64, seconds: i64) -> Option<i64> {
    price_per_minute
        .checked_mul(seconds.max(0))?
        .checked_add(59)
        .map(|total| total / 60)
}

/// Points that come back when only `played` of `length` seconds of an instant playback were used:
/// the unplayed share of what was paid, rounded down.
#[must_use]
pub fn instant_refund(paid: i64, length: i64, played: i64) -> i64 {
    if length <= 0 {
        return paid.max(0);
    }
    let unplayed = length - played.clamp(0, length);
    let back = i128::from(paid.max(0)) * i128::from(unplayed) / i128::from(length);
    i64::try_from(back).unwrap_or(paid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn links_of_every_shape_give_the_video_id() {
        let id = Some("dQw4w9WgXcQ".to_owned());
        for link in [
            "dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?feature=share&v=dQw4w9WgXcQ&t=42",
            "youtube.com/watch?v=dQw4w9WgXcQ",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ?feature=x",
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
            "  https://WWW.YOUTUBE.COM/watch?v=dQw4w9WgXcQ#comments ",
        ] {
            assert_eq!(video_id(link), id, "{link}");
        }
    }

    #[test]
    fn other_links_and_broken_ids_are_refused() {
        for link in [
            "",
            "https://evil.example/watch?v=dQw4w9WgXcQ",
            "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ1",
            "https://www.youtube.com/channel/UC1234567890",
            "https://youtu.be/<script>xx",
            "dQw4w9WgXc!",
        ] {
            assert_eq!(video_id(link), None, "{link}");
        }
    }

    #[test]
    fn moments_are_read_as_people_write_them() {
        assert_eq!(parse_time("83"), Some(83));
        assert_eq!(parse_time("1:23"), Some(83));
        assert_eq!(parse_time("1:02:03"), Some(3_723));
        assert_eq!(parse_time("0:00"), Some(0));
        for bad in [
            "",
            "1:",
            ":5",
            "1:60",
            "a:10",
            "1:2:3:4",
            "-5",
            "99999999999",
        ] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
        assert_eq!(format_time(83), "1:23");
        assert_eq!(format_time(3_723), "1:02:03");
        assert_eq!(link_start("https://youtu.be/dQw4w9WgXcQ?t=1m30s"), Some(90));
        assert_eq!(
            link_start("https://youtube.com/watch?v=dQw4w9WgXcQ&t=42"),
            Some(42)
        );
        assert_eq!(link_start("https://youtube.com/watch?v=dQw4w9WgXcQ"), None);
        // Too large a number is no moment.
        for huge in [
            "9999999999999999h",
            "9223372036854775807s1s",
            "2562047788015215h1h",
            "9223372036854775807s9223372036854775807",
            "99999999999999999999h",
        ] {
            let link = format!("https://youtu.be/dQw4w9WgXcQ?t={huge}");
            assert_eq!(link_start(&link), None, "{huge}");
        }
    }

    #[test]
    fn fragments_must_be_forward_and_reasonable() {
        assert_eq!(fragment(30, 210).map(Fragment::seconds), Ok(180));
        assert_eq!(fragment(30, 30), Err(FragmentError::Backwards));
        assert_eq!(fragment(30, 33), Err(FragmentError::TooShort));
        assert_eq!(fragment(0, MAX_FRAGMENT_S + 1), Err(FragmentError::TooLong));
    }

    #[test]
    fn subscription_minutes_go_first_and_bought_ones_come_back_first() {
        assert_eq!(
            charge(300, 200, 600),
            Some(Charge {
                subscription: 200,
                bought: 100
            })
        );
        assert_eq!(charge(300, 100, 100), None);
        let charged = Charge {
            subscription: 200,
            bought: 100,
        };
        // Played 120 of 300: 180 come back, the 100 bought ones first.
        assert_eq!(
            refund(charged, 120),
            Charge {
                subscription: 80,
                bought: 100
            }
        );
        assert_eq!(refund(charged, 300), Charge::default());
        assert_eq!(refund(charged, 0), charged);
    }

    #[test]
    fn settings_keep_sane_numbers() {
        assert!(normalize(RequestSettings::default()).is_ok());
        let zero = RequestSettings {
            block_minutes: 0,
            ..RequestSettings::default()
        };
        assert_eq!(normalize(zero), Err(SettingsError::OutOfRange));
        let huge = RequestSettings {
            max_queue: 10_000,
            max_per_person: 10_000,
            ..RequestSettings::default()
        };
        let fixed = normalize(huge).unwrap();
        assert_eq!(
            (fixed.max_queue, fixed.max_per_person),
            (MAX_QUEUE, MAX_QUEUE)
        );
        for broken in [
            RequestSettings {
                instant_price: -1,
                ..RequestSettings::default()
            },
            RequestSettings {
                instant_max_s: MAX_INSTANT_S + 1,
                ..RequestSettings::default()
            },
            RequestSettings {
                instant_max_s: MIN_FRAGMENT_S - 1,
                ..RequestSettings::default()
            },
        ] {
            assert_eq!(normalize(broken), Err(SettingsError::InstantOutOfRange));
        }
    }

    #[test]
    fn instant_playback_is_off_until_priced_and_paid_by_the_second() {
        let fresh = RequestSettings::default();
        assert_eq!(fresh.instant_price, 0);
        assert_eq!(fresh.instant_max_s, DEFAULT_INSTANT_S);
        assert_eq!(instant_cost(100, 60), Some(100));
        assert_eq!(instant_cost(100, 30), Some(50));
        // One second at one point a minute still costs a point.
        assert_eq!(instant_cost(1, 1), Some(1));
        assert_eq!(instant_cost(0, 60), Some(0));
        assert_eq!(instant_cost(i64::MAX, 60), None);
        // What was not played comes back, rounded down.
        assert_eq!(instant_refund(100, 60, 0), 100);
        assert_eq!(instant_refund(100, 60, 30), 50);
        assert_eq!(instant_refund(100, 60, 59), 1);
        assert_eq!(instant_refund(100, 60, 60), 0);
        assert_eq!(instant_refund(100, 60, 999), 0);
        assert_eq!(instant_refund(100, 0, 0), 100);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(3000))]

        #[test]
        fn a_link_with_any_moment_is_read_or_refused(
            moment in "([0-9]{1,20}[hms]?){1,4}|[0-9:]{0,12}|\\PC{0,12}",
            name in "t|start",
        ) {
            let link = format!("https://youtu.be/dQw4w9WgXcQ?{name}={moment}");
            for start in [link_start(&link), parse_time(&moment)].into_iter().flatten() {
                prop_assert!(start >= 0);
                let _ = format_time(start);
            }
        }

        #[test]
        fn a_moment_written_back_is_the_same_moment(seconds in 0..360_000_i64) {
            prop_assert_eq!(parse_time(&format_time(seconds)), Some(seconds));
        }

        #[test]
        fn a_video_id_is_eleven_plain_characters(text in any::<String>(), id in "[A-Za-z0-9_-]{9,13}", rest in "[/?&#=a-z0-9]{0,8}") {
            for link in [
                text,
                format!("https://youtu.be/{id}{rest}"),
                format!("https://www.youtube.com/watch?v={id}{rest}"),
                format!("https://www.youtube.com/shorts/{id}{rest}"),
            ] {
                if let Some(found) = video_id(&link) {
                    prop_assert!(valid_id(&found), "{} gave {}", link, found);
                }
            }
        }

        #[test]
        fn a_part_of_a_video_keeps_its_limits(start in any::<i64>(), end in any::<i64>()) {
            if let Ok(part) = fragment(start, end) {
                prop_assert!(part.start_s >= 0);
                prop_assert!((MIN_FRAGMENT_S..=MAX_FRAGMENT_S).contains(&(part.end_s - part.start_s)));
            }
        }
    }
}
