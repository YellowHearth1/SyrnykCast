//! Prepares a message from one platform for publication on another.
//!
//! The rules here exist so that viewers cannot use the bot as a weapon: whatever they type, the
//! linked account publishes no banned word, no link, no mass mention and no platform command.

use crate::chat::{ChatMessage, NoticeKind, Platform};
use crate::filter::normalize::is_invisible;
use crate::filter::{RuleSet, WordAction};
use crate::muscovy_flag::for_other_platforms;
use crate::pacing::{DuplicateGuard, SlidingWindow};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

/// Twitch accepts at most this many characters.
pub const TWITCH_MAX_CHARS: usize = 500;
/// Conservative YouTube length. The API reference does not state a number.
pub const YOUTUBE_MAX_CHARS: usize = 200;
/// Replaces every link in relayed text.
pub const LINK_PLACEHOLDER: &str = "[посилання]";
/// Longest run of one repeated character kept in relayed text.
const MAX_REPEATED_CHARS: usize = 4;
/// Messages one author may have relayed within [`AUTHOR_WINDOW_MS`].
const AUTHOR_LIMIT: usize = 3;
/// Window of the per-author limit.
const AUTHOR_WINDOW_MS: u64 = 30_000;
/// Waiting messages per platform; older ordinary messages are dropped first.
const MAX_QUEUE: usize = 50;
/// Used when the author's name itself breaks the rules.
/// Said instead of a name that may not be written out.
pub const FALLBACK_NAME: &str = "глядач";
/// Between the author and the person answered in a relayed line.
const REPLY_ARROW: &str = "→";
/// Longest name accepted as a mention.
const MAX_HANDLE_CHARS: usize = 40;

/// Share of the published Twitch limit the bot allows itself.
const SAFETY_PERCENT: usize = 80;

/// Length limit for a platform.
#[must_use]
pub const fn max_chars(platform: Platform) -> usize {
    match platform {
        Platform::Twitch => TWITCH_MAX_CHARS,
        Platform::YouTube => YOUTUBE_MAX_CHARS,
        Platform::SyrnykCast => 2_000,
    }
}

/// Sending limiter for the Twitch bot account.
#[must_use]
pub fn twitch_window(bot_is_moderator: bool) -> SlidingWindow {
    if bot_is_moderator {
        SlidingWindow::new(100 * SAFETY_PERCENT / 100, 30_000, 100)
    } else {
        // Twitch also limits non-moderators to one message per second in a channel.
        SlidingWindow::new(20 * SAFETY_PERCENT / 100, 30_000, 1_100)
    }
}

fn looks_like_link(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
    let lower = word.to_lowercase();
    if lower.contains("://") || lower.starts_with("www.") {
        return true;
    }
    let host = lower.split(['/', '?', '#']).next().unwrap_or_default();
    let mut labels = host.rsplit('.');
    let Some(tld) = labels.next() else {
        return false;
    };
    let has_name = labels.next().is_some_and(|label| !label.is_empty());
    has_name && (2..=24).contains(&tld.chars().count()) && tld.chars().all(char::is_alphabetic)
}

/// Removes everything that could make the bot's message dangerous, whatever the words are.
#[must_use]
pub fn sanitize_for_relay(text: &str) -> String {
    let mut words = Vec::new();
    // No other platform gets the flag of muscovy from us either; they read a fixed text for
    // the `moskovia` flag instead (В-665, В-672, see `muscovy_flag`).
    let text = for_other_platforms(text);
    for word in text.split_whitespace() {
        let visible: String = word
            .chars()
            .filter(|&c| !c.is_control() && !is_invisible(c))
            .collect();
        if visible.is_empty() {
            continue;
        }
        if looks_like_link(&visible) {
            words.push(LINK_PLACEHOLDER.to_owned());
        } else {
            words.push(visible.trim_start_matches('@').to_owned());
        }
    }
    squeeze_repeats(&words.join(" "))
}

fn squeeze_repeats(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = None;
    let mut run = 0;
    for c in text.chars() {
        run = if last == Some(c) { run + 1 } else { 1 };
        last = Some(c);
        if run <= MAX_REPEATED_CHARS {
            out.push(c);
        }
    }
    out
}

/// Characters searched back for a space before a long line is cut inside a word instead: a
/// message without spaces (a long word, a row of emoji) must not lose its whole text.
const WORD_SEARCH_CHARS: usize = 30;

/// Shortens a line of this site's chat to `limit` characters at the end of a word and says where
/// the rest is: «… більше на stream.example.ua», or a bare «…» when the site has no public
/// address (В-699). The caller adds it after the word rules and the link filter, so the note is
/// never masked or turned into «[посилання]». A character is never parted from the marks that
/// belong to it: a skin tone, an accent, the second half of a flag.
#[must_use]
pub fn shorten_with_note(line: &str, limit: usize, site_host: Option<&str>) -> String {
    if line.chars().count() <= limit {
        return line.to_owned();
    }
    let note = site_host.map_or_else(|| "…".to_owned(), |host| format!("… більше на {host}"));
    let chars: Vec<char> = line.chars().collect();
    let mut cut = limit.saturating_sub(note.chars().count()).min(chars.len());
    if !chars.get(cut).is_some_and(|c| c.is_whitespace()) {
        let floor = cut.saturating_sub(WORD_SEARCH_CHARS);
        if let Some(space) = (floor..cut)
            .rev()
            .find(|&index| chars[index].is_whitespace())
        {
            cut = space;
        }
    }
    while cut > 0 && cut < chars.len() && joins_previous(&chars, cut) {
        cut -= 1;
    }
    let head: String = chars[..cut].iter().collect();
    format!("{}{note}", head.trim_end())
}

/// Whether the character at `index` belongs to the one before it.
fn joins_previous(chars: &[char], index: usize) -> bool {
    use crate::chat_guard::{is_attached, is_regional};
    let attached = chars[index - 1] == '\u{200D}' || is_attached(chars[index]);
    // A flag is two regional indicators: an odd run before the cut would keep half of one.
    let half_flag = is_regional(chars[index])
        && chars[..index]
            .iter()
            .rev()
            .take_while(|c| is_regional(**c))
            .count()
            % 2
            == 1;
    attached || half_flag
}

/// The site's host the way people type it, without `www.` (В-699).
#[must_use]
pub fn bare_host(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// How relayed messages look and which limits apply.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelaySettings {
    /// Relay chat into Twitch.
    pub to_twitch: bool,
    /// Relay chat into YouTube.
    pub to_youtube: bool,
    /// Relay chat into the site.
    pub to_syrnykcast: bool,
    /// Tell the other platforms about subscriptions, raids and support.
    #[serde(default = "enabled")]
    pub notices: bool,
    /// Seconds chat from other platforms waits before it goes into Twitch, so it never runs ahead
    /// of the picture there: the site's viewers see the stream almost at once, Twitch's a few
    /// seconds later (requirement В-134).
    #[serde(default = "twitch_delay")]
    pub twitch_delay_s: u32,
    /// The same for YouTube, whose delay is longer.
    #[serde(default = "youtube_delay")]
    pub youtube_delay_s: u32,
}

const fn enabled() -> bool {
    true
}

/// Twitch with low latency shows the picture about 2–4 s late.
const fn twitch_delay() -> u32 {
    3
}

/// YouTube's low latency mode shows it about 5–10 s late; ultra-low about 2–5 s.
const fn youtube_delay() -> u32 {
    5
}

/// The longest delay that can be set, in seconds.
pub const MAX_RELAY_DELAY_S: u32 = 30;

impl Default for RelaySettings {
    fn default() -> Self {
        Self {
            to_twitch: true,
            to_youtube: true,
            to_syrnykcast: true,
            notices: true,
            twitch_delay_s: twitch_delay(),
            youtube_delay_s: youtube_delay(),
        }
    }
}

impl RelaySettings {
    /// Whether messages should go to a platform at all.
    #[must_use]
    pub const fn enabled_for(&self, platform: Platform) -> bool {
        match platform {
            Platform::Twitch => self.to_twitch,
            Platform::YouTube => self.to_youtube,
            Platform::SyrnykCast => self.to_syrnykcast,
        }
    }

    /// How long chat from other platforms waits before it goes to this platform. The site's own
    /// viewers are the fastest, so nothing waits on the way there.
    #[must_use]
    pub fn delay_ms(&self, platform: Platform) -> u64 {
        let seconds = match platform {
            Platform::Twitch => self.twitch_delay_s,
            Platform::YouTube => self.youtube_delay_s,
            Platform::SyrnykCast => 0,
        };
        u64::from(seconds.min(MAX_RELAY_DELAY_S)) * 1_000
    }
}

/// A message ready to be published on a platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outbound {
    /// Where it goes.
    pub destination: Platform,
    /// Final text, already filtered and shortened.
    pub text: String,
    /// Unified id of the message it was made from.
    pub source_id: String,
    /// Platform message to thread under, when the destination supports replies.
    pub reply_to_platform_id: Option<String>,
    /// Replies to people are sent before ordinary relayed chat.
    pub priority: bool,
    /// Chat from another platform, which waits out the destination's delay; the bot's answers
    /// on the asker's own platform go at once.
    pub relayed: bool,
}

/// Whom a relayed message answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplyContext {
    /// Message on the destination platform to thread under.
    pub platform_message_id: Option<String>,
    /// Name of the person answered.
    pub to_name: Option<String>,
    /// Their mention name on their own platform.
    pub to_handle: Option<String>,
    /// Platform they wrote on.
    pub to_platform: Option<Platform>,
}

/// A name that passed the sanitizer, the fixed list of slurs and the channel's word rules, or
/// `None`. Names are also searched for slurs run together with other words, so a fresh account
/// called `strimerpidaras` is never written out by the bot. Why a name fails:
/// [`crate::filter::names::check_name`].
pub fn clean_name(raw: &str, destination: Platform, rules: &RuleSet) -> Option<String> {
    crate::filter::names::check_name(raw, destination, rules).ok()
}

/// A single-word mention name, without its `@`.
fn mention_name(handle: &str) -> Option<&str> {
    let name = handle.trim().trim_start_matches('@');
    let valid = !name.is_empty()
        && name.chars().count() <= MAX_HANDLE_CHARS
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
    valid.then_some(name)
}

/// How the line names the person answered. A native reply to their own message needs no name:
/// the platform already shows it and notifies them.
fn addressee(reply: &ReplyContext, destination: Platform, rules: &RuleSet) -> Option<String> {
    let there = reply.to_platform == Some(destination);
    if there && reply.platform_message_id.is_some() {
        return None;
    }
    if there
        && let Some(handle) = reply.to_handle.as_deref().and_then(mention_name)
        && rules.check(handle, destination).action == WordAction::Allow
    {
        return Some(format!("@{handle}"));
    }
    clean_name(reply.to_name.as_deref()?, destination, rules)
}

fn relays_notice(kind: NoticeKind) -> bool {
    // A rename concerns this site's own names, which the other platforms do not know. A follow is
    // thanked with the streamer's template instead: `crate::follow_thanks::thanks_for`.
    !matches!(
        kind,
        NoticeKind::Other | NoticeKind::Rename | NoticeKind::Follow
    )
}

/// Formats one message for one destination, or returns `None` when it must not be relayed.
#[must_use]
pub fn format_for(
    message: &ChatMessage,
    destination: Platform,
    rules: &RuleSet,
    reply: ReplyContext,
) -> Option<Outbound> {
    format_for_site(message, destination, rules, reply, None)
}

/// [`format_for`] for a site with a public address: a message from this site's chat that is too
/// long for the destination ends at a word with «… більше на `site_host`» (В-699).
#[must_use]
pub fn format_for_site(
    message: &ChatMessage,
    destination: Platform,
    rules: &RuleSet,
    reply: ReplyContext,
    site_host: Option<&str>,
) -> Option<Outbound> {
    if message.platform == destination {
        return None;
    }
    let body = rules.check(&sanitize_for_relay(&message.text), destination);
    if body.action >= WordAction::Drop {
        return None;
    }
    let name = clean_name(&message.author.display_name, destination, rules)
        .unwrap_or_else(|| FALLBACK_NAME.to_owned());
    let tag = message.platform.tag();
    let line = if let Some(notice) = &message.notice {
        if !relays_notice(notice.kind) {
            return None;
        }
        let summary = notice.summary(&name);
        if body.text.is_empty() {
            format!("[{tag}] {summary}")
        } else {
            format!("[{tag}] {summary}: {}", body.text)
        }
    } else {
        if body.text.is_empty() {
            return None;
        }
        match addressee(&reply, destination, rules) {
            Some(target) => format!("[{tag}] {name} {REPLY_ARROW} {target}: {}", body.text),
            None => format!("[{tag}] {name}: {}", body.text),
        }
    };
    let priority = reply.platform_message_id.is_some()
        || reply.to_platform == Some(destination)
        || message.author.is_owner
        || message.author.is_moderator;
    Some(Outbound {
        destination,
        text: if message.platform == Platform::SyrnykCast {
            shorten_with_note(&line, max_chars(destination), site_host)
        } else {
            truncate_chars(&line, max_chars(destination))
        },
        source_id: message.id.clone(),
        reply_to_platform_id: reply.platform_message_id,
        priority,
        relayed: true,
    })
}

/// Prepares the bot's answer to a chat command for a platform, or `None` when the word rules stop
/// it. The answer is the streamer's own template, so links in it stay; whatever came from the
/// chat (`{args}`, `{user}`) must already have gone through [`sanitize_for_relay`]. The answer can
/// never start with `!`, `/` or `.`, so it does not set off a command of the bot or of the platform.
#[must_use]
pub fn format_bot_answer(text: &str, destination: Platform, rules: &RuleSet) -> Option<String> {
    let visible: String = text
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|&c| !c.is_control() && !is_invisible(c))
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let body = rules.check(&squeeze_repeats(&visible), destination);
    if body.action >= WordAction::Drop {
        return None;
    }
    let line = body
        .text
        .trim_start_matches(['!', '/', '.', ' '])
        .to_owned();
    if line.is_empty() {
        return None;
    }
    Some(truncate_chars(&line, max_chars(destination)))
}

/// Prepares the streamer's announcement for a platform, or `None` when the word rules stop it.
///
/// Twitch shows announcements as their own kind of message. Elsewhere the line carries the site's
/// tag, so the bot does not read its own text back as a new message.
#[must_use]
pub fn format_announcement(text: &str, destination: Platform, rules: &RuleSet) -> Option<String> {
    let body = rules.check(&sanitize_for_relay(text), destination);
    if body.text.is_empty() || body.action >= WordAction::Drop {
        return None;
    }
    let line = if destination == Platform::Twitch {
        body.text
    } else {
        format!("[{}] 📣 {}", Platform::SyrnykCast.tag(), body.text)
    };
    Some(truncate_chars(&line, max_chars(destination)))
}

/// Splits `@name rest` into the mentioned name and the remaining text.
#[must_use]
pub fn leading_mention(text: &str) -> Option<(&str, &str)> {
    let rest = text.trim_start().strip_prefix('@')?;
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let name = rest[..end].trim_end_matches([',', ':', '.', '!', '?', ';']);
    mention_name(name)?;
    Some((name, rest[end..].trim_start()))
}

/// Bounded send queue for one platform with every anti-flood rule applied.
#[derive(Debug)]
pub struct RelayQueue {
    window: SlidingWindow,
    duplicates: DuplicateGuard,
    authors: HashMap<String, SlidingWindow>,
    /// Each with the time it may go, Unix milliseconds.
    urgent: VecDeque<(u64, Outbound)>,
    normal: VecDeque<(u64, Outbound)>,
    dropped: u64,
    /// How long relayed chat waits ([`RelaySettings::delay_ms`]).
    delay_ms: u64,
}

impl RelayQueue {
    /// Creates a queue that sends at the pace of `window`.
    #[must_use]
    pub fn new(window: SlidingWindow) -> Self {
        Self {
            window,
            duplicates: DuplicateGuard::default(),
            authors: HashMap::new(),
            urgent: VecDeque::new(),
            normal: VecDeque::new(),
            dropped: 0,
            delay_ms: 0,
        }
    }

    /// Makes relayed chat wait this long before it may go.
    #[must_use]
    pub const fn with_delay(mut self, delay_ms: u64) -> Self {
        self.delay_ms = delay_ms;
        self
    }

    /// Adds a message unless its author is flooding.
    pub fn push(&mut self, author_key: &str, item: Outbound, now_ms: u64) -> bool {
        if !item.priority {
            let author = self
                .authors
                .entry(author_key.to_owned())
                .or_insert_with(|| SlidingWindow::new(AUTHOR_LIMIT, AUTHOR_WINDOW_MS, 0));
            if !author.try_acquire(now_ms) {
                self.dropped += 1;
                return false;
            }
        }
        let ready_at = if item.relayed {
            now_ms.saturating_add(self.delay_ms)
        } else {
            now_ms
        };
        let queue = if item.priority {
            &mut self.urgent
        } else {
            &mut self.normal
        };
        queue.push_back((ready_at, item));
        while self.urgent.len() + self.normal.len() > MAX_QUEUE {
            if self.normal.pop_front().is_none() {
                self.urgent.pop_front();
            }
            self.dropped += 1;
        }
        true
    }

    /// Returns the next message that may be sent right now.
    pub fn next_ready(&mut self, now_ms: u64) -> Option<Outbound> {
        if self.window.wait_ms(now_ms) > 0 {
            return None;
        }
        // The first message whose wait is over; a waiting relayed line never holds up the bot's
        // answer behind it.
        let take = |queue: &mut VecDeque<(u64, Outbound)>| {
            let index = queue.iter().position(|(ready_at, _)| *ready_at <= now_ms)?;
            queue.remove(index).map(|(_, item)| item)
        };
        while let Some(item) = take(&mut self.urgent).or_else(|| take(&mut self.normal)) {
            if self.duplicates.admit(&item.text, now_ms) {
                self.window.try_acquire(now_ms);
                return Some(item);
            }
            self.dropped += 1;
        }
        None
    }

    /// How many messages were discarded to protect the account.
    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Number of waiting messages.
    #[must_use]
    pub fn len(&self) -> usize {
        self.urgent.len() + self.normal.len()
    }

    /// True when nothing is waiting.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::ChatAuthor;

    fn message(platform: Platform, name: &str, text: &str) -> ChatMessage {
        ChatMessage {
            id: "m1".into(),
            platform,
            platform_message_id: None,
            author: ChatAuthor {
                sub_badge: None,
                color: None,
                platform_user_id: "u1".into(),
                display_name: name.into(),
                person_id: None,
                is_owner: false,
                is_moderator: false,
                handle: String::new(),
                badges: Vec::new(),
            },
            text: text.into(),
            reply_to: None,
            reply_hint: None,
            notice: None,
            sent_at_ms: 0,
            sticker: None,
            clip: None,
        }
    }

    fn rules() -> RuleSet {
        RuleSet::default_rules().unwrap_or_else(|error| panic!("{error}"))
    }

    fn relay(platform: Platform, name: &str, text: &str, to: Platform) -> Option<String> {
        format_for(
            &message(platform, name, text),
            to,
            &rules(),
            ReplyContext::default(),
        )
        .map(|item| item.text)
    }

    #[test]
    fn links_commands_and_mentions_are_neutralised() {
        let text = relay(
            Platform::YouTube,
            "Олена",
            "/ban @everyone дивись https://x.example/a site.com",
            Platform::Twitch,
        );
        assert_eq!(
            text.as_deref(),
            Some("[YT] Олена: /ban everyone дивись [посилання] [посилання]")
        );
    }

    #[test]
    fn every_relayed_line_starts_with_the_tag_so_it_cannot_be_a_command() {
        for hostile in ["/ban victim", ".ban victim", "!command"] {
            let text =
                relay(Platform::YouTube, "Тарас", hostile, Platform::Twitch).unwrap_or_default();
            assert!(text.starts_with("[YT] "), "{text}");
        }
    }

    #[test]
    fn banned_words_are_masked_in_the_text_and_the_name() {
        let text = relay(
            Platform::YouTube,
            "Кацап",
            "той кацап тут",
            Platform::Twitch,
        )
        .unwrap_or_default();
        assert_eq!(text, "[YT] глядач: той к***п тут");
    }

    #[test]
    fn the_same_word_passes_to_platforms_that_allow_it() {
        let text = relay(Platform::Twitch, "Олена", "той кацап", Platform::YouTube);
        assert_eq!(text.as_deref(), Some("[TW] Олена: той кацап"));
    }

    #[test]
    fn a_message_is_not_echoed_to_its_own_platform() {
        assert_eq!(
            relay(Platform::Twitch, "Олена", "привіт", Platform::Twitch),
            None
        );
    }

    #[test]
    fn floods_of_repeated_characters_are_squeezed_and_length_is_limited() {
        let text = relay(
            Platform::Twitch,
            "Олена",
            &"а".repeat(1_000),
            Platform::YouTube,
        )
        .unwrap_or_default();
        assert_eq!(text, "[TW] Олена: аааа");
        let long: String = (0..200).map(|i| format!("слово{i} ")).collect();
        let text = relay(Platform::Twitch, "Олена", &long, Platform::YouTube).unwrap_or_default();
        assert_eq!(text.chars().count(), YOUTUBE_MAX_CHARS);
    }

    fn answer(destination: Platform, reply: ReplyContext) -> Outbound {
        format_for(
            &message(Platform::SyrnykCast, "Олена", "дякую"),
            destination,
            &rules(),
            reply,
        )
        .unwrap()
    }

    #[test]
    fn a_native_reply_needs_no_name_and_jumps_the_queue() {
        let line = answer(
            Platform::Twitch,
            ReplyContext {
                platform_message_id: Some("tw-1".into()),
                to_name: Some("Тарас".into()),
                to_handle: Some("taras".into()),
                to_platform: Some(Platform::Twitch),
            },
        );
        assert_eq!(line.text, "[SC] Олена: дякую");
        assert_eq!(line.reply_to_platform_id.as_deref(), Some("tw-1"));
        assert!(line.priority);
    }

    #[test]
    fn without_threads_the_person_is_mentioned_by_their_handle() {
        let line = answer(
            Platform::YouTube,
            ReplyContext {
                to_name: Some("Тарас Коваль".into()),
                to_handle: Some("@taras_k".into()),
                to_platform: Some(Platform::YouTube),
                ..ReplyContext::default()
            },
        );
        assert_eq!(line.text, "[SC] Олена → @taras_k: дякую");
        assert!(line.priority, "the addressee is waiting for this line");
    }

    #[test]
    fn someone_from_another_platform_is_named_without_a_mention() {
        let line = answer(
            Platform::Twitch,
            ReplyContext {
                platform_message_id: Some("copy".into()),
                to_name: Some("Тарас Коваль".into()),
                to_handle: Some("@taras_k".into()),
                to_platform: Some(Platform::YouTube),
            },
        );
        assert_eq!(line.text, "[SC] Олена → Тарас Коваль: дякую");
    }

    #[test]
    fn mentions_cannot_smuggle_anything_in() {
        for handle in ["everyone here", "a/b", "<script>", ""] {
            let line = answer(
                Platform::YouTube,
                ReplyContext {
                    to_name: Some("Тарас".into()),
                    to_handle: Some(handle.into()),
                    to_platform: Some(Platform::YouTube),
                    ..ReplyContext::default()
                },
            );
            assert_eq!(line.text, "[SC] Олена → Тарас: дякую", "{handle}");
        }
        let line = answer(
            Platform::Twitch,
            ReplyContext {
                to_name: Some("кацап".into()),
                to_platform: Some(Platform::YouTube),
                ..ReplyContext::default()
            },
        );
        assert_eq!(line.text, "[SC] Олена: дякую", "a banned name is left out");
    }

    #[test]
    fn events_are_described_in_one_line_with_the_comment() {
        let mut event = message(Platform::YouTube, "Тарас", "слава Україні");
        event.notice = Some(crate::chat::ChatNotice {
            kind: NoticeKind::Support,
            count: 0,
            amount: "5,00 €".into(),
            level: String::new(),
            detail: String::new(),
            recipient: String::new(),
            choice: None,
        });
        let line = format_for(&event, Platform::Twitch, &rules(), ReplyContext::default()).unwrap();
        assert_eq!(line.text, "[YT] Підтримка: Тарас, 5,00 €: слава Україні");
        event.text.clear();
        let line = format_for(&event, Platform::Twitch, &rules(), ReplyContext::default()).unwrap();
        assert_eq!(line.text, "[YT] Підтримка: Тарас, 5,00 €");
        event.notice.as_mut().unwrap().count = 1;
        let line = format_for(&event, Platform::Twitch, &rules(), ReplyContext::default()).unwrap();
        assert_eq!(line.text, "[YT] Щомісячна підтримка: Тарас, 5,00 €");
        event.notice.as_mut().unwrap().kind = NoticeKind::Other;
        assert_eq!(
            format_for(&event, Platform::Twitch, &rules(), ReplyContext::default()),
            None,
            "minor platform events stay where they happened"
        );
    }

    #[test]
    fn announcements_pass_the_same_filters() {
        let rules = rules();
        assert_eq!(
            format_announcement("Етер о 20:00 https://x.example", Platform::Twitch, &rules)
                .as_deref(),
            Some("Етер о 20:00 [посилання]")
        );
        assert_eq!(
            format_announcement("Етер о 20:00", Platform::YouTube, &rules).as_deref(),
            Some("[SC] 📣 Етер о 20:00")
        );
        assert_eq!(format_announcement("   ", Platform::YouTube, &rules), None);
    }

    #[test]
    fn a_leading_mention_is_recognised() {
        assert_eq!(leading_mention("@Тарас, привіт"), Some(("Тарас", "привіт")));
        assert_eq!(leading_mention("  @taras_k: так"), Some(("taras_k", "так")));
        assert_eq!(leading_mention("@taras"), Some(("taras", "")));
        assert_eq!(leading_mention("привіт @taras"), None);
        assert_eq!(leading_mention("@ привіт"), None);
    }

    fn outbound(text: &str, priority: bool) -> Outbound {
        Outbound {
            destination: Platform::Twitch,
            text: text.into(),
            source_id: "m".into(),
            reply_to_platform_id: None,
            priority,
            relayed: false,
        }
    }

    #[test]
    fn relayed_chat_waits_out_the_delay_but_the_bots_answers_do_not() {
        let mut queue = RelayQueue::new(SlidingWindow::new(100, 30_000, 0)).with_delay(3_000);
        let relayed = Outbound {
            relayed: true,
            ..outbound("з сайту: він зараз впаде", false)
        };
        assert!(queue.push("site:1", relayed, 1_000));
        assert!(queue.push("twitch:2", outbound("Гра: Hitman", true), 1_100));
        // The answer goes at once, though the relayed line came first.
        assert_eq!(queue.next_ready(1_200).unwrap().text, "Гра: Hitman");
        assert!(
            queue.next_ready(3_999).is_none(),
            "the picture on Twitch is not there yet"
        );
        assert_eq!(
            queue.next_ready(4_000).unwrap().text,
            "з сайту: він зараз впаде"
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn delays_have_defaults_a_ceiling_and_none_for_the_site() {
        let old: RelaySettings = serde_json::from_str(
            r#"{"to_twitch": true, "to_youtube": true, "to_syrnykcast": true}"#,
        )
        .unwrap();
        assert_eq!(old.delay_ms(Platform::Twitch), 3_000);
        assert_eq!(old.delay_ms(Platform::YouTube), 5_000);
        assert_eq!(old.delay_ms(Platform::SyrnykCast), 0);
        let long = RelaySettings {
            twitch_delay_s: 500,
            ..RelaySettings::default()
        };
        assert_eq!(long.delay_ms(Platform::Twitch), 30_000);
    }

    #[test]
    fn one_author_cannot_flood_the_bot() {
        let mut queue = RelayQueue::new(twitch_window(true));
        let accepted = (0..10)
            .filter(|i| queue.push("troll", outbound(&format!("m{i}"), false), 0))
            .count();
        assert_eq!(accepted, AUTHOR_LIMIT);
        assert_eq!(queue.dropped(), 7);
    }

    #[test]
    fn replies_jump_the_queue_and_duplicates_vanish() {
        let mut queue = RelayQueue::new(SlidingWindow::new(100, 30_000, 0));
        queue.push("a", outbound("звичайне", false), 0);
        queue.push("b", outbound("звичайне", false), 0);
        queue.push("c", outbound("відповідь", true), 0);
        assert_eq!(
            queue.next_ready(0).map(|m| m.text).as_deref(),
            Some("відповідь")
        );
        assert_eq!(
            queue.next_ready(1).map(|m| m.text).as_deref(),
            Some("звичайне")
        );
        assert_eq!(queue.next_ready(2), None);
    }

    #[test]
    fn queue_never_exceeds_twitch_rate_even_under_pressure() {
        let mut queue = RelayQueue::new(twitch_window(false));
        for i in 0..MAX_QUEUE {
            queue.push(
                &format!("user{i}"),
                outbound(&format!("повідомлення {i}"), false),
                0,
            );
        }
        let mut sent = 0;
        for now in (0..30_000).step_by(100) {
            if queue.next_ready(now).is_some() {
                sent += 1;
            }
        }
        assert!(sent <= 16, "sent {sent}");
        assert!(sent > 0);
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn offensive_names_are_never_written_out() {
        let rules = RuleSet::default_rules().unwrap_or_else(|error| panic!("{error}"));
        for platform in [Platform::Twitch, Platform::YouTube, Platform::SyrnykCast] {
            assert_eq!(
                clean_name("StrimerPidaras", platform, &rules),
                None,
                "{platform:?}"
            );
            assert_eq!(
                clean_name("smertxaxlam", platform, &rules),
                None,
                "{platform:?}"
            );
        }
        assert_eq!(
            clean_name("Олена", Platform::Twitch, &rules).as_deref(),
            Some("Олена")
        );
    }

    #[test]
    fn bot_answers_keep_the_streamers_links_but_never_start_a_command() {
        let rules = RuleSet::default_rules().unwrap();
        let site = format_bot_answer(
            "Сайт каналу: https://syrnyk.example/",
            Platform::Twitch,
            &rules,
        )
        .unwrap();
        assert_eq!(site, "Сайт каналу: https://syrnyk.example/");
        assert_eq!(
            format_bot_answer("!ban Олена", Platform::Twitch, &rules).unwrap(),
            "ban Олена"
        );
        assert_eq!(
            format_bot_answer("/timeout x", Platform::YouTube, &rules).unwrap(),
            "timeout x"
        );
        assert_eq!(
            format_bot_answer("ти нігер", Platform::Twitch, &rules),
            None
        );
        assert_eq!(format_bot_answer("  !  ", Platform::Twitch, &rules), None);
        let long = "довге слово ".repeat(40);
        assert_eq!(
            format_bot_answer(&long, Platform::YouTube, &rules)
                .unwrap()
                .chars()
                .count(),
            YOUTUBE_MAX_CHARS
        );
    }
}

#[cfg(test)]
mod shorten_tests {
    use super::*;

    const NOTE: &str = "… більше на stream.example.ua";

    fn head(short: &str) -> &str {
        short
            .strip_suffix(NOTE)
            .unwrap_or_else(|| panic!("no note: {short}"))
    }

    #[test]
    fn a_long_site_line_ends_at_a_word_with_the_address() {
        let line = format!(
            "[SC] Олена: {}",
            "Сьогодні граємо в нову гру разом, ".repeat(20)
        );
        for limit in [YOUTUBE_MAX_CHARS, TWITCH_MAX_CHARS] {
            let short = shorten_with_note(&line, limit, Some("stream.example.ua"));
            assert!(short.chars().count() <= limit, "{short}");
            let kept = head(&short);
            assert!(line.starts_with(kept));
            assert!(
                line[kept.len()..].starts_with(char::is_whitespace),
                "cut inside a word: {short}"
            );
        }
        let bare = shorten_with_note(&line, YOUTUBE_MAX_CHARS, None);
        assert!(bare.ends_with("разом,…") || bare.ends_with('…'), "{bare}");
        assert!(!bare.contains("більше"));
        assert!(bare.chars().count() <= YOUTUBE_MAX_CHARS);
        assert_eq!(
            shorten_with_note("[SC] Олена: привіт", 200, Some("stream.example.ua")),
            "[SC] Олена: привіт"
        );
    }

    #[test]
    fn a_line_without_spaces_is_cut_inside_it() {
        let line = format!("[SC] Олена: {}", "а".repeat(400));
        let short = shorten_with_note(&line, YOUTUBE_MAX_CHARS, Some("stream.example.ua"));
        assert_eq!(short.chars().count(), YOUTUBE_MAX_CHARS);
        assert!(head(&short).starts_with("[SC] Олена: ааа"));
    }

    #[test]
    fn emoji_keep_their_tones_and_flags_stay_whole() {
        for (unit, size) in [("👍🏽", 2), ("🇺🇦", 2), ("e\u{301}", 2)] {
            for extra in 0..size {
                let line = format!("[SC] Олена:{}{}", "x".repeat(extra), unit.repeat(150));
                let short = shorten_with_note(&line, YOUTUBE_MAX_CHARS, Some("stream.example.ua"));
                assert!(short.chars().count() <= YOUTUBE_MAX_CHARS);
                let kept = head(&short)
                    .trim_start_matches("[SC] Олена:")
                    .trim_start_matches('x');
                assert_eq!(kept.chars().count() % size, 0, "{unit} split: {short}");
            }
        }
    }

    #[test]
    fn a_long_site_message_names_the_site_on_youtube() {
        let message = ChatMessage {
            id: "sc-1".into(),
            platform: Platform::SyrnykCast,
            platform_message_id: None,
            author: crate::chat::ChatAuthor {
                sub_badge: None,
                color: None,
                platform_user_id: "p1".into(),
                display_name: "Олена".into(),
                person_id: None,
                is_owner: false,
                is_moderator: false,
                handle: String::new(),
                badges: Vec::new(),
            },
            text: "Дивіться https://example.com/x і пишіть, ".repeat(10),
            reply_to: None,
            reply_hint: None,
            notice: None,
            sent_at_ms: 0,
            sticker: None,
            clip: None,
        };
        let rules = RuleSet::default();
        let reply = || ReplyContext::default();
        let line = format_for_site(
            &message,
            Platform::YouTube,
            &rules,
            reply(),
            Some("stream.example.ua"),
        )
        .unwrap();
        assert!(line.text.ends_with(NOTE), "{}", line.text);
        assert!(line.text.chars().count() <= YOUTUBE_MAX_CHARS);
        assert!(
            !line.text.contains("https://"),
            "links are still filtered: {}",
            line.text
        );
        let twitch = format_for(&message, Platform::Twitch, &rules, reply()).unwrap();
        assert!(
            !twitch.text.ends_with('…'),
            "fits on Twitch: {}",
            twitch.text
        );
    }

    #[test]
    fn the_host_is_written_without_www() {
        assert_eq!(bare_host("www.stream.example.ua"), "stream.example.ua");
        assert_eq!(bare_host("stream.example.ua"), "stream.example.ua");
    }
}
