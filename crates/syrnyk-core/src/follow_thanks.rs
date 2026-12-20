//! The bot's thanks for new followers (requirements В-692, В-698).
//!
//! The bot writes followers' full names with the streamer's templates, but only names that
//! passed [`crate::filter::names::check_name`]: a refused name never reaches a chat, so the bot's
//! account never posts a slur. Follows that arrive close together are gathered for a few seconds
//! ([`Gathering`]) and thanked in one line with every clean name; refused names become «і ще N».
//! A list longer than the platform allows is split into several lines between names, never
//! inside one.

use crate::chat::Platform;
use crate::filter::names::{HiddenName, check_name};
use crate::filter::{RuleSet, WordAction};
use crate::relay::{Outbound, max_chars};
use serde::{Deserialize, Serialize};

/// How long the bot waits after the latest follow for more to arrive. A wave of follows (a raid,
/// a shout-out, follow bots) comes in bursts a second or two apart, while a lone follower should
/// still see the thanks while they look at the chat; five seconds serves both.
pub const GATHER_QUIET_MS: u64 = 5_000;
/// The longest a wave is gathered, so a steady trickle of follows is still thanked promptly.
pub const GATHER_MAX_MS: u64 = 20_000;
/// Most names one wave lists on a platform. Past it the wave is almost certainly follow bots:
/// hundreds of names would flood the chat and use up YouTube's daily quota, so the rest are
/// counted in «і ще N». Sixty names of usual length fill about two Twitch lines or five YouTube
/// lines.
pub const MAX_NAMED_PER_WAVE: usize = 60;
/// Longest template, in characters.
pub const MAX_TEMPLATE_CHARS: usize = 200;
/// Placeholders replaced with the follower's name.
const NAME_KEYS: [&str; 2] = ["{нік}", "{name}"];
/// Placeholders replaced with the list of names in a wave.
const NAMES_KEYS: [&str; 2] = ["{ніки}", "{names}"];
/// Placeholders replaced with the number of followers left out of the list.
const COUNT_KEYS: [&str; 2] = ["{кількість}", "{count}"];
/// Between two names of a list.
const NAME_SEPARATOR: &str = ", ";

/// What the streamer set up on the settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FollowThanks {
    /// The bot thanks followers on the other platforms.
    pub enabled: bool,
    /// The thanks for one follower: `{нік}` or `{name}` is the name.
    pub template: String,
    /// Said instead when that one follower's name may not be written.
    pub hidden_template: String,
    /// The thanks for several followers at once: `{ніки}` or `{names}` is the list of names.
    pub wave_template: String,
    /// Ends the list in place of the names left out: `{кількість}` or `{count}` is their number.
    pub others_template: String,
}

impl Default for FollowThanks {
    fn default() -> Self {
        Self {
            enabled: true,
            template: "Дякую за фолов, {нік}!".into(),
            hidden_template: "Дякую за фолов!".into(),
            wave_template: "Дякую за фолов: {ніки}!".into(),
            others_template: "і ще {кількість}".into(),
        }
    }
}

impl FollowThanks {
    /// Trims the templates, drops control characters, limits their length and restores the
    /// default of an emptied one. Name placeholders are removed where no name may go. A wave
    /// template without the list goes back to the default: an older version counted followers
    /// instead of naming them (В-698), and a list without names would thank nobody.
    pub fn sanitize(&mut self) {
        let defaults = Self::default();
        self.template = tidy(&self.template, &defaults.template);
        self.hidden_template = tidy(
            &without(&self.hidden_template, &[&NAME_KEYS, &NAMES_KEYS]),
            &defaults.hidden_template,
        );
        self.wave_template = tidy(&self.wave_template, &defaults.wave_template);
        if !contains_any(&self.wave_template, &NAMES_KEYS) {
            self.wave_template = defaults.wave_template;
        }
        self.others_template = tidy(
            &without(&self.others_template, &[&NAME_KEYS, &NAMES_KEYS]),
            &defaults.others_template,
        );
        if !contains_any(&self.others_template, &COUNT_KEYS) {
            self.others_template = defaults.others_template;
        }
    }

    /// The line for one follower: with the name when it is clean, neutral otherwise.
    #[must_use]
    pub fn line(&self, name: Option<&str>) -> String {
        name.map_or_else(
            || self.hidden_template.clone(),
            |name| fill(&self.template, &NAME_KEYS, name),
        )
    }

    /// The lines for a wave: every name once and whole, each line at most `limit` characters
    /// unless a single name is longer, and «і ще N» at the end for the `others`.
    fn wave_lines(&self, names: &[String], others: usize, limit: usize) -> Vec<String> {
        let suffix =
            (others > 0).then(|| fill(&self.others_template, &COUNT_KEYS, &others.to_string()));
        let fits = |line: &str| line.chars().count() <= limit;
        let mut lines = Vec::new();
        let mut current: Vec<&str> = Vec::new();
        for name in names {
            current.push(name);
            if current.len() > 1 && !fits(&self.wave_line(&current, None)) {
                current.pop();
                lines.push(self.wave_line(&current, None));
                current = vec![name];
            }
        }
        let Some(suffix) = suffix else {
            lines.push(self.wave_line(&current, None));
            return lines;
        };
        let last = self.wave_line(&current, Some(&suffix));
        if fits(&last) || current.is_empty() {
            lines.push(last);
        } else {
            lines.push(self.wave_line(&current, None));
            lines.push(self.wave_line(&[], Some(&suffix)));
        }
        lines
    }

    fn wave_line(&self, names: &[&str], suffix: Option<&str>) -> String {
        let mut list = names.join(NAME_SEPARATOR);
        if let Some(suffix) = suffix {
            if !list.is_empty() {
                list.push(' ');
            }
            list.push_str(suffix);
        }
        fill(&self.wave_template, &NAMES_KEYS, &list)
    }
}

fn tidy(text: &str, fallback: &str) -> String {
    let line: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEMPLATE_CHARS)
        .collect::<String>()
        .trim()
        .to_owned();
    if line.is_empty() {
        fallback.to_owned()
    } else {
        line
    }
}

fn without(text: &str, groups: &[&[&str]]) -> String {
    groups
        .iter()
        .flat_map(|keys| keys.iter())
        .fold(text.to_owned(), |text, key| text.replace(key, ""))
}

fn contains_any(text: &str, keys: &[&str]) -> bool {
    keys.iter().any(|key| text.contains(key))
}

fn fill(template: &str, keys: &[&str], value: &str) -> String {
    keys.iter()
        .fold(template.to_owned(), |line, key| line.replace(key, value))
}

/// One follow waiting for the thanks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewFollower {
    /// Id of the follow's chat message; the thanks lines carry it as their source.
    pub id: String,
    /// Where the person followed.
    pub platform: Platform,
    /// The name as the platform sent it.
    pub name: String,
    /// Why the site already replaced the name on arrival; such a name is never written.
    pub refused: Option<HiddenName>,
    /// When they followed, Unix milliseconds.
    pub at_ms: i64,
}

impl NewFollower {
    fn checked(&self, destination: Platform, rules: &RuleSet) -> Result<String, HiddenName> {
        match &self.refused {
            Some(reason) => Err(reason.clone()),
            None => check_name(&self.name, destination, rules),
        }
    }
}

/// The thanks for one wave on one platform.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaveThanks {
    /// The lines ready for the platform's queue, in order.
    pub lines: Vec<Outbound>,
    /// Followers whose name was left out, by their place in the wave, and why.
    pub hidden: Vec<(usize, HiddenName)>,
}

/// Builds the thanks for a wave of `followers` on `destination`. One follower gets the single
/// template; several get one list, split into as many lines as the platform's length limit
/// needs. The lines go through the channel's word rules like every relayed line and carry the
/// tag of the platform where the people followed, or the site's tag for a mixed wave.
#[must_use]
pub fn thank_wave(
    followers: &[NewFollower],
    destination: Platform,
    rules: &RuleSet,
    settings: &FollowThanks,
) -> WaveThanks {
    let Some(first) = followers.first() else {
        return WaveThanks::default();
    };
    let mut names = Vec::new();
    let mut hidden = Vec::new();
    for (index, follower) in followers.iter().enumerate() {
        match follower.checked(destination, rules) {
            Ok(name) => names.push(name),
            Err(reason) => hidden.push((index, reason)),
        }
    }
    let origin = if followers.iter().all(|f| f.platform == first.platform) {
        first.platform
    } else {
        Platform::SyrnykCast
    };
    let texts = if followers.len() == 1 || names.is_empty() {
        vec![settings.line(names.first().map(String::as_str))]
    } else {
        let unlisted = names.len().saturating_sub(MAX_NAMED_PER_WAVE);
        names.truncate(MAX_NAMED_PER_WAVE);
        let limit = max_chars(destination).saturating_sub(tag_prefix(origin).chars().count());
        settings.wave_lines(&names, hidden.len() + unlisted, limit)
    };
    let lines = texts
        .iter()
        .filter_map(|text| finish(origin, text, destination, rules))
        .enumerate()
        .map(|(part, text)| Outbound {
            destination,
            text,
            source_id: if part == 0 {
                first.id.clone()
            } else {
                format!("{}-{part}", first.id)
            },
            reply_to_platform_id: None,
            priority: false,
            relayed: true,
        })
        .collect();
    WaveThanks { lines, hidden }
}

fn tag_prefix(origin: Platform) -> String {
    format!("[{}] ", origin.tag())
}

fn finish(origin: Platform, line: &str, destination: Platform, rules: &RuleSet) -> Option<String> {
    let body = rules.check(line, destination);
    if body.action >= WordAction::Drop || body.text.trim().is_empty() {
        return None;
    }
    let text = format!("{}{}", tag_prefix(origin), body.text);
    Some(text.chars().take(max_chars(destination)).collect())
}

/// Follows gathered into one wave until the chat has been quiet for [`GATHER_QUIET_MS`] or the
/// wave is [`GATHER_MAX_MS`] old.
#[derive(Debug, Clone, Default)]
pub struct Gathering {
    followers: Vec<NewFollower>,
    first_at_ms: u64,
    last_at_ms: u64,
}

impl Gathering {
    /// Adds a follow at `now_ms`. True when it starts a wave: the caller then starts waiting.
    pub fn add(&mut self, follower: NewFollower, now_ms: u64) -> bool {
        let starts = self.followers.is_empty();
        if starts {
            self.first_at_ms = now_ms;
        }
        self.last_at_ms = now_ms;
        self.followers.push(follower);
        starts
    }

    /// Whether the wave is ready to be thanked. An empty one is, so a waiter never spins on it.
    #[must_use]
    pub fn is_complete(&self, now_ms: u64) -> bool {
        self.followers.is_empty()
            || now_ms.saturating_sub(self.last_at_ms) >= GATHER_QUIET_MS
            || now_ms.saturating_sub(self.first_at_ms) >= GATHER_MAX_MS
    }

    /// How long to wait before the wave can be complete.
    #[must_use]
    pub fn wait_ms(&self, now_ms: u64) -> u64 {
        let quiet = (self.last_at_ms + GATHER_QUIET_MS).saturating_sub(now_ms);
        let longest = (self.first_at_ms + GATHER_MAX_MS).saturating_sub(now_ms);
        quiet.min(longest)
    }

    /// Takes the wave and starts a new one.
    pub fn take(&mut self) -> Vec<NewFollower> {
        std::mem::take(&mut self.followers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn follower(index: usize, platform: Platform, name: &str) -> NewFollower {
        NewFollower {
            id: format!("follow-{index}"),
            platform,
            name: name.into(),
            refused: None,
            at_ms: 0,
        }
    }

    fn wave(platform: Platform, names: &[&str]) -> Vec<NewFollower> {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| follower(index, platform, name))
            .collect()
    }

    fn texts(thanks: &WaveThanks) -> Vec<&str> {
        thanks.lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn one_follower_gets_the_name_or_a_neutral_thanks() {
        let settings = FollowThanks::default();
        let rules = RuleSet::default();
        let clean = thank_wave(
            &wave(Platform::Twitch, &["Олена_Козак"]),
            Platform::Twitch,
            &rules,
            &settings,
        );
        assert_eq!(texts(&clean), ["[TW] Дякую за фолов, Олена_Козак!"]);
        assert!(clean.hidden.is_empty());

        let slur = thank_wave(
            &wave(Platform::Twitch, &["strimerpidaras"]),
            Platform::YouTube,
            &rules,
            &settings,
        );
        assert_eq!(texts(&slur), ["[TW] Дякую за фолов!"]);
        assert!(matches!(slur.hidden[..], [(0, HiddenName::BuiltIn { .. })]));

        let mut refused = wave(Platform::Twitch, &["глядач"]);
        let reason = HiddenName::BuiltIn {
            rule: "racial".into(),
        };
        refused[0].refused = Some(reason.clone());
        let replaced = thank_wave(&refused, Platform::Twitch, &rules, &settings);
        assert_eq!(texts(&replaced), ["[TW] Дякую за фолов!"]);
        assert_eq!(replaced.hidden, [(0, reason)]);
    }

    #[test]
    fn a_wave_is_thanked_by_name_in_one_line() {
        let settings = FollowThanks::default();
        let rules = RuleSet::default();
        let thanks = thank_wave(
            &wave(Platform::Twitch, &["Олена", "Тарас", "Оксана"]),
            Platform::Twitch,
            &rules,
            &settings,
        );
        assert_eq!(
            texts(&thanks),
            ["[TW] Дякую за фолов: Олена, Тарас, Оксана!"]
        );
        assert_eq!(thanks.lines[0].source_id, "follow-0");

        let with_slur = thank_wave(
            &wave(Platform::Twitch, &["Олена", "strimerpidaras", "Тарас"]),
            Platform::Twitch,
            &rules,
            &settings,
        );
        assert_eq!(
            texts(&with_slur),
            ["[TW] Дякую за фолов: Олена, Тарас і ще 1!"]
        );
        assert_eq!(with_slur.hidden.len(), 1);
        assert_eq!(with_slur.hidden[0].0, 1);

        let all_hidden = thank_wave(
            &wave(Platform::Twitch, &["strimerpidaras", "\u{200b}"]),
            Platform::Twitch,
            &rules,
            &settings,
        );
        assert_eq!(texts(&all_hidden), ["[TW] Дякую за фолов!"]);
        assert_eq!(all_hidden.hidden.len(), 2);

        let mut mixed = wave(Platform::Twitch, &["Олена", "Тарас"]);
        mixed[1].platform = Platform::SyrnykCast;
        let mixed = thank_wave(&mixed, Platform::YouTube, &rules, &settings);
        assert_eq!(texts(&mixed), ["[SC] Дякую за фолов: Олена, Тарас!"]);
    }

    /// Takes the names back out of the lines, checking each line's frame on the way.
    fn listed_names(thanks: &WaveThanks, limit: usize) -> Vec<String> {
        let mut names = Vec::new();
        for line in &thanks.lines {
            assert!(
                line.text.chars().count() <= limit,
                "{} is too long",
                line.text
            );
            let list = line
                .text
                .strip_prefix("[TW] Дякую за фолов: ")
                .and_then(|rest| rest.strip_suffix('!'))
                .unwrap_or_else(|| panic!("unexpected line {}", line.text));
            names.extend(list.split(NAME_SEPARATOR).map(str::to_owned));
        }
        names
    }

    #[test]
    fn a_long_wave_is_split_between_names_and_loses_none() {
        let settings = FollowThanks::default();
        let rules = RuleSet::default();
        let names: Vec<String> = (1..=50).map(|n| format!("Глядачка_{n:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let followers = wave(Platform::Twitch, &refs);
        for (destination, limit) in [(Platform::Twitch, 500), (Platform::YouTube, 200)] {
            let thanks = thank_wave(&followers, destination, &rules, &settings);
            assert!(thanks.lines.len() > 1, "50 names need several lines");
            assert_eq!(
                listed_names(&thanks, limit),
                names,
                "every name once, whole, in order"
            );
            let ids: Vec<&str> = thanks.lines.iter().map(|l| l.source_id.as_str()).collect();
            assert_eq!(ids[..2], ["follow-0", "follow-0-1"]);
        }
    }

    #[test]
    fn the_count_of_left_out_names_closes_the_list() {
        let settings = FollowThanks::default();
        let rules = RuleSet::default();
        let mut names: Vec<String> = (1..=70).map(|n| format!("Bot{n}")).collect();
        names.insert(3, "strimerpidaras".into());
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let thanks = thank_wave(
            &wave(Platform::Twitch, &refs),
            Platform::Twitch,
            &rules,
            &settings,
        );
        let last = &thanks.lines.last().unwrap().text;
        assert!(last.ends_with("Bot60 і ще 11!"), "{last}");
        let all = texts(&thanks).join(" ");
        assert!(!all.contains("Bot61") && !all.contains("idar"), "{all}");
    }

    #[test]
    fn the_streamer_writes_the_templates() {
        let mut settings = FollowThanks {
            enabled: true,
            template: "  Thanks, {name}!\u{7}".into(),
            hidden_template: "Thanks, {нік}{names}!".into(),
            wave_template: "Нових фоловерів: {кількість}. Дякую всім!".into(),
            others_template: "and {count} more {name}".into(),
        };
        settings.sanitize();
        assert_eq!(settings.line(Some("Olena")), "Thanks, Olena!");
        assert_eq!(settings.line(None), "Thanks, !");
        assert_eq!(
            settings.wave_template,
            FollowThanks::default().wave_template,
            "an older counting template goes back to the list"
        );
        assert_eq!(settings.others_template, "and {count} more");
        settings.wave_template = "Thanks to {names}".into();
        settings.sanitize();
        let names = ["Olena".to_owned(), "Taras".to_owned()];
        assert_eq!(
            settings.wave_lines(&names, 2, 500),
            ["Thanks to Olena, Taras and 2 more"]
        );

        let mut long = FollowThanks {
            template: "я".repeat(500),
            others_template: String::new(),
            ..FollowThanks::default()
        };
        long.sanitize();
        assert_eq!(long.template.chars().count(), MAX_TEMPLATE_CHARS);
        assert_eq!(
            long.others_template,
            FollowThanks::default().others_template
        );
    }

    #[test]
    fn follows_close_together_make_one_wave() {
        let mut gathering = Gathering::default();
        assert!(gathering.is_complete(0), "nothing to wait for");
        assert!(gathering.add(follower(0, Platform::Twitch, "Олена"), 1_000));
        assert!(!gathering.add(follower(1, Platform::Twitch, "Тарас"), 3_000));
        assert!(!gathering.is_complete(7_999));
        assert_eq!(gathering.wait_ms(4_000), 4_000);
        assert!(
            gathering.is_complete(8_000),
            "five quiet seconds end the wave"
        );
        assert_eq!(gathering.take().len(), 2);
        assert!(gathering.add(follower(2, Platform::Twitch, "Оксана"), 10_000));

        // A steady trickle is still thanked within the longest wait.
        let mut trickle = Gathering::default();
        for second in 0..30_u64 {
            trickle.add(follower(0, Platform::Twitch, "Bot"), second * 1_000);
            if trickle.is_complete(second * 1_000) {
                assert_eq!(second * 1_000, GATHER_MAX_MS);
                return;
            }
        }
        panic!("the wave never ended");
    }
}
