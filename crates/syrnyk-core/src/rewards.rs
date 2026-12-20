//! Channel point rewards: what a reward may look like, when a viewer may redeem it and how the
//! points are named.
//!
//! The limits follow Twitch's custom rewards (title, prompt, cooldown, per-stream limits), so the
//! RustTheater OBS plugin can keep the same reward on both platforms without one side refusing it.
//! Nothing here touches the database or the clock: the server passes the time and the counters in.

use crate::look::Rgb;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Longest reward title. Twitch refuses longer ones, and the plugin copies titles there.
pub const MAX_TITLE_CHARS: usize = 45;
/// Longest reward description. Twitch's limit for the prompt.
pub const MAX_PROMPT_CHARS: usize = 200;
/// Longest text a viewer may attach to a redemption. Our own limit; it keeps chat lines short.
pub const MAX_INPUT_CHARS: usize = 200;
/// Highest price. Twitch stores the cost as a 32-bit integer.
pub const MAX_COST: i64 = i32::MAX as i64;
/// Longest cooldown, seven days, as on Twitch.
pub const MAX_COOLDOWN_SECONDS: i64 = 7 * 24 * 3600;
/// Longest reference to the same reward elsewhere, for example `twitch:123456`.
pub const MAX_SOURCE_REF_CHARS: usize = 120;
/// Colour of a new reward: the warm yellow of the default «Сирник» theme.
pub const DEFAULT_COLOR: &str = "#f5c518";

/// A reward as the streamer or the plugin describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RewardDraft {
    /// Name viewers see.
    pub title: String,
    /// Explanation under the title.
    pub prompt: String,
    /// Price in points.
    pub cost: i64,
    /// Visible to viewers.
    pub enabled: bool,
    /// Shown, but cannot be redeemed for now.
    pub paused: bool,
    /// Card colour, `#rrggbb`.
    pub color: String,
    /// The viewer must write a text, for example a song request.
    pub input_required: bool,
    /// How many times it may be redeemed during one stream.
    pub max_per_stream: Option<i64>,
    /// How many times one viewer may redeem it during one stream.
    pub max_per_user_per_stream: Option<i64>,
    /// Pause after each redemption, seconds.
    pub cooldown_seconds: Option<i64>,
    /// Marked as done right away instead of waiting in the queue.
    pub auto_fulfill: bool,
    /// The same reward on another platform, such as `twitch:<reward id>`. Set by importers.
    pub source_ref: String,
}

impl Default for RewardDraft {
    fn default() -> Self {
        Self {
            title: String::new(),
            prompt: String::new(),
            cost: 100,
            enabled: true,
            paused: false,
            color: DEFAULT_COLOR.to_owned(),
            input_required: false,
            max_per_stream: None,
            max_per_user_per_stream: None,
            cooldown_seconds: None,
            auto_fulfill: false,
            source_ref: String::new(),
        }
    }
}

/// Why a reward description was refused. The messages are shown to the streamer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DraftError {
    /// No title.
    #[error("Вкажіть назву нагороди.")]
    EmptyTitle,
    /// The title is longer than Twitch allows.
    #[error("Назва довша за {MAX_TITLE_CHARS} символів.")]
    TitleTooLong,
    /// The description is too long.
    #[error("Опис довший за {MAX_PROMPT_CHARS} символів.")]
    PromptTooLong,
    /// The price is not a positive number in range.
    #[error("Ціна має бути цілим числом від 1 до {MAX_COST}.")]
    BadCost,
    /// The colour is not `#rrggbb`.
    #[error("Колір має бути у вигляді #rrggbb.")]
    BadColor,
    /// A limit is zero or negative.
    #[error("Обмеження кількості має бути додатним числом.")]
    BadLimit,
    /// The cooldown is not between one second and seven days.
    #[error("Пауза між погашеннями — від 1 секунди до 7 днів.")]
    BadCooldown,
    /// The reference to another platform is malformed.
    #[error("Посилання на нагороду іншої платформи має вигляд «платформа:id».")]
    BadSourceRef,
}

/// Checks a description and returns it cleaned: trimmed text, lowercase colour.
///
/// # Errors
/// Returns the first problem found.
pub fn normalize(draft: RewardDraft) -> Result<RewardDraft, DraftError> {
    let title = single_line(&draft.title);
    if title.is_empty() {
        return Err(DraftError::EmptyTitle);
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(DraftError::TitleTooLong);
    }
    let prompt = draft.prompt.trim().to_owned();
    if prompt.chars().count() > MAX_PROMPT_CHARS {
        return Err(DraftError::PromptTooLong);
    }
    if !(1..=MAX_COST).contains(&draft.cost) {
        return Err(DraftError::BadCost);
    }
    let color = Rgb::parse(draft.color.trim())
        .ok_or(DraftError::BadColor)?
        .to_hex();
    for limit in [draft.max_per_stream, draft.max_per_user_per_stream]
        .into_iter()
        .flatten()
    {
        if limit < 1 {
            return Err(DraftError::BadLimit);
        }
    }
    if draft
        .cooldown_seconds
        .is_some_and(|seconds| !(1..=MAX_COOLDOWN_SECONDS).contains(&seconds))
    {
        return Err(DraftError::BadCooldown);
    }
    let source_ref = draft.source_ref.trim().to_owned();
    if !source_ref.is_empty() && !valid_source_ref(&source_ref) {
        return Err(DraftError::BadSourceRef);
    }
    Ok(RewardDraft {
        title,
        prompt,
        color,
        source_ref,
        ..draft
    })
}

/// `платформа:id` with a short lowercase platform name and a printable id.
fn valid_source_ref(text: &str) -> bool {
    let Some((platform, id)) = text.split_once(':') else {
        return false;
    };
    text.chars().count() <= MAX_SOURCE_REF_CHARS
        && !platform.is_empty()
        && platform
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && !id.is_empty()
        && id.chars().all(|c| !c.is_whitespace() && !c.is_control())
}

/// Collapses inner whitespace and line breaks into single spaces.
fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Key that makes titles unique regardless of letter case, as Twitch does.
#[must_use]
pub fn title_key(title: &str) -> String {
    single_line(title).to_lowercase()
}

/// What the server knows about earlier redemptions when a viewer asks for a reward.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RedeemStats {
    /// Redemptions of this reward during the current stream.
    pub this_stream: i64,
    /// Redemptions of this reward by this viewer during the current stream.
    pub this_stream_by_viewer: i64,
    /// When the reward was last redeemed by anyone, Unix milliseconds.
    pub last_redeemed_ms: Option<i64>,
}

/// Why a viewer cannot redeem a reward right now. The messages are shown to the viewer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RedeemRefusal {
    /// The reward is switched off.
    #[error("Цієї нагороди зараз немає.")]
    Disabled,
    /// The streamer paused it.
    #[error("Нагороду призупинено.")]
    Paused,
    /// Not enough points.
    #[error("Бракує балів: потрібно {need}, у вас {have}.")]
    NotEnoughPoints {
        /// Price.
        need: i64,
        /// Balance.
        have: i64,
    },
    /// The per-stream limit is reached.
    #[error("Цю нагороду вже отримали стільки разів, скільки можна за трансляцію.")]
    StreamLimit,
    /// The viewer reached their own limit.
    #[error("Ви вже отримали цю нагороду стільки разів, скільки можна за трансляцію.")]
    ViewerLimit,
    /// The cooldown is still running.
    #[error("Нагорода буде доступна за {seconds_left} с.")]
    Cooldown {
        /// Seconds until it is available.
        seconds_left: i64,
    },
    /// The reward needs a text and none was given.
    #[error("Ця нагорода потребує тексту.")]
    InputRequired,
    /// The text is too long.
    #[error("Текст довший за {MAX_INPUT_CHARS} символів.")]
    InputTooLong,
}

/// The rules of one reward that decide whether it can be redeemed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RedeemRules {
    /// Price.
    pub cost: i64,
    /// Visible to viewers.
    pub enabled: bool,
    /// Temporarily not redeemable.
    pub paused: bool,
    /// A text is required.
    pub input_required: bool,
    /// Limit per stream.
    pub max_per_stream: Option<i64>,
    /// Limit per viewer per stream.
    pub max_per_user_per_stream: Option<i64>,
    /// Cooldown in seconds.
    pub cooldown_seconds: Option<i64>,
}

impl From<&RewardDraft> for RedeemRules {
    fn from(draft: &RewardDraft) -> Self {
        Self {
            cost: draft.cost,
            enabled: draft.enabled,
            paused: draft.paused,
            input_required: draft.input_required,
            max_per_stream: draft.max_per_stream,
            max_per_user_per_stream: draft.max_per_user_per_stream,
            cooldown_seconds: draft.cooldown_seconds,
        }
    }
}

/// Decides whether a viewer with `balance` points may redeem the reward at `now_ms` with `input`.
/// Returns the cleaned text to store.
///
/// # Errors
/// Returns the reason the viewer sees.
pub fn check_redeem(
    rules: &RedeemRules,
    stats: RedeemStats,
    balance: i64,
    now_ms: i64,
    input: &str,
) -> Result<String, RedeemRefusal> {
    if !rules.enabled {
        return Err(RedeemRefusal::Disabled);
    }
    if rules.paused {
        return Err(RedeemRefusal::Paused);
    }
    let input = single_line(input);
    if rules.input_required && input.is_empty() {
        return Err(RedeemRefusal::InputRequired);
    }
    if input.chars().count() > MAX_INPUT_CHARS {
        return Err(RedeemRefusal::InputTooLong);
    }
    if let (Some(seconds), Some(last)) = (rules.cooldown_seconds, stats.last_redeemed_ms) {
        let ready_at = last.saturating_add(seconds.saturating_mul(1000));
        if now_ms < ready_at {
            // Round up: «0 с» while still waiting would confuse people.
            let seconds_left = (ready_at - now_ms).saturating_add(999) / 1000;
            return Err(RedeemRefusal::Cooldown { seconds_left });
        }
    }
    if rules
        .max_per_stream
        .is_some_and(|limit| stats.this_stream >= limit)
    {
        return Err(RedeemRefusal::StreamLimit);
    }
    if rules
        .max_per_user_per_stream
        .is_some_and(|limit| stats.this_stream_by_viewer >= limit)
    {
        return Err(RedeemRefusal::ViewerLimit);
    }
    if balance < rules.cost {
        return Err(RedeemRefusal::NotEnoughPoints {
            need: rules.cost,
            have: balance,
        });
    }
    Ok(input)
}

/// How viewers earn points and what they are called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PointsSettings {
    /// Points are given out at all.
    pub enabled: bool,
    /// Name after 1, 21, 31…: «бал».
    pub name_one: String,
    /// Name after 2–4, 22–24…: «бали».
    pub name_few: String,
    /// Name after 0, 5–20, 25–30…: «балів».
    pub name_many: String,
    /// Points for watching during one interval.
    pub per_interval: i64,
    /// Length of the interval, minutes.
    pub interval_minutes: i64,
    /// Extra points for writing in chat during the interval.
    pub chat_bonus: i64,
    /// Points for the first «Стежити» of a person, once (Twitch gives 300).
    pub follow_bonus: i64,
    /// Icon of the points from the site's icon set, such as `star-four-points-outline`.
    pub icon: String,
    /// Hash of an own picture for the points; it replaces the icon.
    pub image: Option<String>,
}

/// Icons the points may use; all of them are in `web/assets/icons.svg`.
pub const POINTS_ICONS: &[&str] = &[
    "star-four-points-outline",
    "star-outline",
    "heart-outline",
    "fire",
    "trophy-outline",
    "medal-outline",
    "crown",
    "coffee-outline",
    "cake-variant-outline",
    "paw",
    "music-note",
    "gamepad-variant-outline",
];

impl Default for PointsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            name_one: "бал".into(),
            name_few: "бали".into(),
            name_many: "балів".into(),
            per_interval: 10,
            interval_minutes: 5,
            chat_bonus: 5,
            follow_bonus: 300,
            icon: POINTS_ICONS[0].into(),
            image: None,
        }
    }
}

/// Largest number of points given per interval; keeps a typo from flooding the economy.
pub const MAX_POINTS_PER_INTERVAL: i64 = 100_000;
/// Interval bounds in minutes: from one minute to one day.
pub const INTERVAL_MINUTES_RANGE: std::ops::RangeInclusive<i64> = 1..=1440;
/// Longest form of the points name.
pub const MAX_POINTS_NAME_CHARS: usize = 30;

/// Why points settings were refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PointsError {
    /// A name form is empty or too long.
    #[error("Назва балів: усі три форми, до {MAX_POINTS_NAME_CHARS} символів.")]
    BadName,
    /// An amount is out of range.
    #[error("Кількість балів — від 0 до {MAX_POINTS_PER_INTERVAL}.")]
    BadAmount,
    /// The interval is out of range.
    #[error("Інтервал — від 1 хвилини до доби.")]
    BadInterval,
}

/// Checks points settings and trims the names.
///
/// # Errors
/// Returns the first problem found.
pub fn normalize_points(settings: PointsSettings) -> Result<PointsSettings, PointsError> {
    let names =
        [&settings.name_one, &settings.name_few, &settings.name_many].map(|name| single_line(name));
    if names
        .iter()
        .any(|name| name.is_empty() || name.chars().count() > MAX_POINTS_NAME_CHARS)
    {
        return Err(PointsError::BadName);
    }
    for amount in [settings.per_interval, settings.chat_bonus] {
        if !(0..=MAX_POINTS_PER_INTERVAL).contains(&amount) {
            return Err(PointsError::BadAmount);
        }
    }
    if !(0..=MAX_FOLLOW_BONUS).contains(&settings.follow_bonus) {
        return Err(PointsError::BadAmount);
    }
    if !INTERVAL_MINUTES_RANGE.contains(&settings.interval_minutes) {
        return Err(PointsError::BadInterval);
    }
    let [name_one, name_few, name_many] = names;
    let icon = if POINTS_ICONS.contains(&settings.icon.as_str()) {
        settings.icon.clone()
    } else {
        POINTS_ICONS[0].to_owned()
    };
    let image = settings
        .image
        .clone()
        .filter(|hash| hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()));
    Ok(PointsSettings {
        name_one,
        name_few,
        name_many,
        icon,
        image,
        ..settings
    })
}

impl PointsSettings {
    /// Points for one hour on a live stream, with or without writing in chat each interval.
    #[must_use]
    pub fn per_hour(&self, chatting: bool) -> i64 {
        let each = self.per_interval + if chatting { self.chat_bonus } else { 0 };
        if self.enabled {
            each * 60 / self.interval_minutes.max(1)
        } else {
            0
        }
    }

    /// «1 бал», «3 бали», «12 балів» — Ukrainian plural rules (one, few, many).
    #[must_use]
    pub fn amount(&self, count: i64) -> String {
        let name = ukrainian_plural(count, &self.name_one, &self.name_few, &self.name_many);
        format!("{count} {name}")
    }
}

/// Most points the first «Стежити» may give.
const MAX_FOLLOW_BONUS: i64 = 100_000;

/// A subscriber's points multiplier as people read it, the way Twitch shows it: 120 % is «×1,2»,
/// 200 % is «×2», 125 % is «×1,25» («100 % більше» confused people).
#[must_use]
pub fn multiplier_text(percent: u16) -> String {
    let whole = percent / 100;
    let hundredths = percent % 100;
    if hundredths == 0 {
        format!("×{whole}")
    } else if hundredths.is_multiple_of(10) {
        format!("×{whole},{}", hundredths / 10)
    } else {
        format!("×{whole},{hundredths:02}")
    }
}

/// The Ukrainian form of a noun after a number: one (1, 21), few (2–4, 22–24) or many (0, 5–20).
#[must_use]
pub fn ukrainian_plural<'a>(count: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let last_two = (count % 100).abs();
    let last = last_two % 10;
    if (11..=14).contains(&last_two) {
        many
    } else if last == 1 {
        one
    } else if (2..=4).contains(&last) {
        few
    } else {
        many
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(title: &str) -> RewardDraft {
        RewardDraft {
            title: title.into(),
            ..RewardDraft::default()
        }
    }

    #[test]
    fn drafts_are_cleaned_and_limited_like_on_twitch() {
        let cleaned = normalize(RewardDraft {
            title: "  Заморозити\n стрімера ".into(),
            color: "#F5C518".into(),
            ..draft("")
        })
        .unwrap();
        assert_eq!(cleaned.title, "Заморозити стрімера");
        assert_eq!(cleaned.color, "#f5c518");
        assert_eq!(normalize(draft(" ")), Err(DraftError::EmptyTitle));
        assert!(normalize(draft(&"я".repeat(MAX_TITLE_CHARS))).is_ok());
        assert_eq!(
            normalize(draft(&"я".repeat(MAX_TITLE_CHARS + 1))),
            Err(DraftError::TitleTooLong)
        );
        let long_prompt = RewardDraft {
            prompt: "і".repeat(MAX_PROMPT_CHARS + 1),
            ..draft("Пісня")
        };
        assert_eq!(normalize(long_prompt), Err(DraftError::PromptTooLong));
        for cost in [0, -5, MAX_COST + 1] {
            assert_eq!(
                normalize(RewardDraft {
                    cost,
                    ..draft("Пісня")
                }),
                Err(DraftError::BadCost)
            );
        }
        assert!(
            normalize(RewardDraft {
                cost: MAX_COST,
                ..draft("Пісня")
            })
            .is_ok()
        );
        for color in ["red", "#fff", "#12345g", "f5c518", "#f5c5181"] {
            assert_eq!(
                normalize(RewardDraft {
                    color: color.into(),
                    ..draft("Пісня")
                }),
                Err(DraftError::BadColor),
                "{color}"
            );
        }
        assert_eq!(
            normalize(RewardDraft {
                max_per_stream: Some(0),
                ..draft("Пісня")
            }),
            Err(DraftError::BadLimit)
        );
        assert_eq!(
            normalize(RewardDraft {
                cooldown_seconds: Some(MAX_COOLDOWN_SECONDS + 1),
                ..draft("Пісня")
            }),
            Err(DraftError::BadCooldown)
        );
        assert!(
            normalize(RewardDraft {
                cooldown_seconds: Some(MAX_COOLDOWN_SECONDS),
                ..draft("Пісня")
            })
            .is_ok()
        );
        assert!(
            normalize(RewardDraft {
                source_ref: "twitch:8a1f-22".into(),
                ..draft("Пісня")
            })
            .is_ok()
        );
        for bad in ["twitch", ":12", "Twitch:1", "twitch: 1", "twitch:"] {
            assert_eq!(
                normalize(RewardDraft {
                    source_ref: bad.into(),
                    ..draft("Пісня")
                }),
                Err(DraftError::BadSourceRef),
                "{bad}"
            );
        }
    }

    #[test]
    fn titles_are_unique_regardless_of_case_and_spaces() {
        assert_eq!(
            title_key("Заморозити  Стрімера"),
            title_key("заморозити стрімера")
        );
        assert_ne!(title_key("Пісня"), title_key("Пісня 2"));
    }

    fn rules(cost: i64) -> RedeemRules {
        RedeemRules::from(&RewardDraft { cost, ..draft("x") })
    }

    #[test]
    fn redemption_checks_follow_the_reward_rules() {
        let none = RedeemStats::default();
        assert_eq!(
            check_redeem(&rules(100), none, 100, 0, "  привіт \n світ "),
            Ok("привіт світ".into())
        );
        assert_eq!(
            check_redeem(&rules(100), none, 99, 0, ""),
            Err(RedeemRefusal::NotEnoughPoints {
                need: 100,
                have: 99
            })
        );
        let off = RedeemRules {
            enabled: false,
            ..rules(1)
        };
        assert_eq!(
            check_redeem(&off, none, 10, 0, ""),
            Err(RedeemRefusal::Disabled)
        );
        let paused = RedeemRules {
            paused: true,
            ..rules(1)
        };
        assert_eq!(
            check_redeem(&paused, none, 10, 0, ""),
            Err(RedeemRefusal::Paused)
        );
        let text = RedeemRules {
            input_required: true,
            ..rules(1)
        };
        assert_eq!(
            check_redeem(&text, none, 10, 0, "   "),
            Err(RedeemRefusal::InputRequired)
        );
        assert_eq!(
            check_redeem(&rules(1), none, 10, 0, &"а".repeat(MAX_INPUT_CHARS + 1)),
            Err(RedeemRefusal::InputTooLong)
        );
        let limited = RedeemRules {
            max_per_stream: Some(2),
            max_per_user_per_stream: Some(1),
            ..rules(1)
        };
        let twice = RedeemStats {
            this_stream: 2,
            ..none
        };
        assert_eq!(
            check_redeem(&limited, twice, 10, 0, ""),
            Err(RedeemRefusal::StreamLimit)
        );
        let mine = RedeemStats {
            this_stream: 1,
            this_stream_by_viewer: 1,
            ..none
        };
        assert_eq!(
            check_redeem(&limited, mine, 10, 0, ""),
            Err(RedeemRefusal::ViewerLimit)
        );
    }

    #[test]
    fn cooldown_counts_down_in_whole_seconds() {
        let cooling = RedeemRules {
            cooldown_seconds: Some(60),
            ..rules(1)
        };
        let stats = RedeemStats {
            last_redeemed_ms: Some(1_000_000),
            ..RedeemStats::default()
        };
        assert_eq!(
            check_redeem(&cooling, stats, 10, 1_000_000 + 59_001, ""),
            Err(RedeemRefusal::Cooldown { seconds_left: 1 })
        );
        assert_eq!(
            check_redeem(&cooling, stats, 10, 1_000_000, ""),
            Err(RedeemRefusal::Cooldown { seconds_left: 60 })
        );
        assert!(check_redeem(&cooling, stats, 10, 1_000_000 + 60_000, "").is_ok());
    }

    #[test]
    fn multipliers_read_like_on_twitch() {
        assert_eq!(multiplier_text(120), "×1,2");
        assert_eq!(multiplier_text(140), "×1,4");
        assert_eq!(multiplier_text(200), "×2");
        assert_eq!(multiplier_text(125), "×1,25");
        assert_eq!(multiplier_text(105), "×1,05");
        assert_eq!(multiplier_text(100), "×1");
        let generous = PointsSettings {
            follow_bonus: 1_000_000,
            ..PointsSettings::default()
        };
        assert_eq!(normalize_points(generous), Err(PointsError::BadAmount));
        assert_eq!(PointsSettings::default().follow_bonus, 300);
    }

    #[test]
    fn points_names_follow_ukrainian_plural_rules() {
        let points = PointsSettings::default();
        let cases = [
            (0, "0 балів"),
            (1, "1 бал"),
            (2, "2 бали"),
            (4, "4 бали"),
            (5, "5 балів"),
            (11, "11 балів"),
            (12, "12 балів"),
            (14, "14 балів"),
            (21, "21 бал"),
            (22, "22 бали"),
            (25, "25 балів"),
            (101, "101 бал"),
            (111, "111 балів"),
            (1_000, "1000 балів"),
        ];
        for (count, expected) in cases {
            assert_eq!(points.amount(count), expected);
        }
    }

    #[test]
    fn points_settings_are_checked() {
        assert!(normalize_points(PointsSettings::default()).is_ok());
        let empty = PointsSettings {
            name_few: " ".into(),
            ..PointsSettings::default()
        };
        assert_eq!(normalize_points(empty), Err(PointsError::BadName));
        let negative = PointsSettings {
            chat_bonus: -1,
            ..PointsSettings::default()
        };
        assert_eq!(normalize_points(negative), Err(PointsError::BadAmount));
        let zero = PointsSettings {
            interval_minutes: 0,
            ..PointsSettings::default()
        };
        assert_eq!(normalize_points(zero), Err(PointsError::BadInterval));
        let named = PointsSettings {
            name_one: " сирничок ".into(),
            ..PointsSettings::default()
        };
        assert_eq!(normalize_points(named).unwrap().name_one, "сирничок");
    }

    #[test]
    fn an_hour_on_stream_is_worth_what_the_settings_say() {
        let settings = PointsSettings::default();
        assert_eq!(settings.per_hour(false), 120);
        assert_eq!(settings.per_hour(true), 180);
        let slow = PointsSettings {
            interval_minutes: 90,
            ..PointsSettings::default()
        };
        assert_eq!(slow.per_hour(false), 6);
        let off = PointsSettings {
            enabled: false,
            ..PointsSettings::default()
        };
        assert_eq!(off.per_hour(true), 0);
        let odd = normalize_points(PointsSettings {
            icon: "<script>".into(),
            image: Some("not-a-hash".into()),
            ..PointsSettings::default()
        })
        .unwrap();
        assert_eq!(odd.icon, POINTS_ICONS[0]);
        assert_eq!(odd.image, None);
    }
}
