//! What the SyrnykCast app knows about the channels a person follows.
//!
//! Nothing here touches the network or the screen, so every rule is tested on its own and the
//! same code serves the desktop and the Android builds.

pub mod directory;
pub mod hidden;
pub mod user_agent;

/// The list of blocked SyrnykCast sites the program carries (В-736).
pub use syrnyk_core::blocked_sites;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;
use url::{Host, Url};

/// Version of the saved channel list. Raise it when the format changes.
pub const LIBRARY_VERSION: u32 = 1;
/// More channels than anyone follows; it keeps the file and the polling small.
pub const MAX_CHANNELS: usize = 200;
/// Longest channel name kept.
const MAX_NAME_CHARS: usize = 60;
/// Longest text taken from a status answer.
const MAX_TEXT_CHARS: usize = 200;

/// A typed address could not be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AddressError {
    /// Not an address at all.
    #[error("це не схоже на адресу сайту")]
    Invalid,
    /// Plain HTTP would let anyone on the way read and change the page.
    #[error("потрібна адреса з https://")]
    NotSecure,
    /// Addresses with a login inside are refused.
    #[error("адреса не може містити ім'я чи пароль")]
    Credentials,
}

/// True for this computer, where plain HTTP is fine for trying out one's own server.
fn is_this_computer(host: Option<Host<&str>>) -> bool {
    match host {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost")
        }
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// Turns what a person typed into the channel's origin, such as `https://stream.example.ua`.
///
/// # Errors
/// Fails for text that is not a web address, for plain HTTP outside this computer and for
/// addresses with credentials.
pub fn parse_address(typed: &str) -> Result<String, AddressError> {
    let typed = typed.trim();
    if typed.is_empty() || typed.chars().any(char::is_whitespace) {
        return Err(AddressError::Invalid);
    }
    let with_scheme = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let url = Url::parse(&with_scheme).map_err(|_| AddressError::Invalid)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AddressError::Credentials);
    }
    match url.scheme() {
        "https" => {}
        "http" if is_this_computer(url.host()) => {}
        "http" => return Err(AddressError::NotSecure),
        _ => return Err(AddressError::Invalid),
    }
    if url.host().is_none() {
        return Err(AddressError::Invalid);
    }
    if let Some(channel) = platform_channel(&url) {
        return channel;
    }
    Ok(url.origin().ascii_serialization())
}

/// Why a site cannot be followed: it is on the list of blocked sites this version of the
/// program carries (В-736). `None` for every other site.
#[must_use]
pub fn blocked_reason(base: &str) -> Option<String> {
    blocked_reason_in(base, blocked_sites::BlockedSites::built_in())
}

/// [`blocked_reason`] with another list; tests use it.
#[must_use]
pub fn blocked_reason_in(base: &str, sites: &blocked_sites::BlockedSites) -> Option<String> {
    sites.for_site(base, "").map(|site| {
        format!(
            "Цей сайт у переліку заблокованих сайтів, що постачається з програмою. Причина: {}",
            site.reason_uk
        )
    })
}

/// Where a followed channel lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// A SyrnykCast site.
    SyrnykCast,
    /// A Twitch channel, shown as Twitch's own page.
    Twitch,
    /// A YouTube channel, shown as YouTube's own page.
    YouTube,
}

const TWITCH_HOSTS: [&str; 3] = ["twitch.tv", "www.twitch.tv", "m.twitch.tv"];
const YOUTUBE_HOSTS: [&str; 3] = ["youtube.com", "www.youtube.com", "m.youtube.com"];
/// Twitch logins: 4 to 25 letters, digits or `_`.
const TWITCH_NAME: (usize, usize) = (4, 25);
/// Longest YouTube handle or channel id kept.
const MAX_YOUTUBE_NAME: usize = 100;

fn is_name(text: &str, limit: (usize, usize)) -> bool {
    (limit.0..=limit.1).contains(&text.chars().count())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// A Twitch or YouTube channel address in one canonical form, or `None` for other sites.
fn platform_channel(url: &Url) -> Option<Result<String, AddressError>> {
    let host = url.host_str()?.to_ascii_lowercase();
    let parts: Vec<&str> = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    if TWITCH_HOSTS.contains(&host.as_str()) {
        return Some(match parts.as_slice() {
            [name] if is_name(name, TWITCH_NAME) && !name.contains(['-', '.']) => Ok(format!(
                "https://www.twitch.tv/{}",
                name.to_ascii_lowercase()
            )),
            _ => Err(AddressError::Invalid),
        });
    }
    if YOUTUBE_HOSTS.contains(&host.as_str()) {
        let limit = (2, MAX_YOUTUBE_NAME);
        return Some(match parts.as_slice() {
            [handle, ..] if handle.starts_with('@') && is_name(&handle[1..], limit) => {
                Ok(format!("https://www.youtube.com/{handle}"))
            }
            ["channel", id, ..] if id.starts_with("UC") && is_name(id, limit) => {
                Ok(format!("https://www.youtube.com/channel/{id}"))
            }
            _ => Err(AddressError::Invalid),
        });
    }
    None
}

/// One followed channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    /// Origin of the channel's site.
    pub base: String,
    /// Name the channel gives itself.
    pub name: String,
    /// Picture hash on that site.
    #[serde(default)]
    pub avatar: Option<String>,
    /// Banner hash on that site, shown as the card picture.
    #[serde(default)]
    pub banner: Option<String>,
    /// Tell the person when the stream starts.
    #[serde(default = "notify_by_default")]
    pub notify: bool,
}

const fn notify_by_default() -> bool {
    true
}

fn is_hash(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_hexdigit())
}

fn picture_url(base: &str, hash: Option<&str>) -> Option<String> {
    let hash = hash?;
    is_hash(hash).then(|| format!("{base}/avatars/{hash}"))
}

impl Channel {
    /// Where the channel lives.
    #[must_use]
    pub fn source(&self) -> Source {
        if self.base.starts_with("https://www.twitch.tv/") {
            Source::Twitch
        } else if self.base.starts_with("https://www.youtube.com/") {
            Source::YouTube
        } else {
            Source::SyrnykCast
        }
    }

    /// The name in a Twitch or YouTube address, used until the person renames the channel.
    #[must_use]
    pub fn platform_name(base: &str) -> String {
        base.rsplit('/').next().unwrap_or(base).to_owned()
    }

    /// Address of the channel picture, if it has one.
    #[must_use]
    pub fn avatar_url(&self) -> Option<String> {
        picture_url(&self.base, self.avatar.as_deref())
    }

    /// Address of the channel banner, if it has one.
    #[must_use]
    pub fn banner_url(&self) -> Option<String> {
        picture_url(&self.base, self.banner.as_deref())
    }

    /// Address of a page on the channel's site: the stream, `"chat"` for the chat alone, or
    /// `"studio"` for the channel's own team.
    #[must_use]
    pub fn page(&self, page: &str) -> String {
        match (self.source(), page) {
            (Source::SyrnykCast, "chat") => format!("{}/chat", self.base),
            (Source::SyrnykCast, "studio") => format!("{}/studio", self.base),
            (Source::SyrnykCast, _) => format!("{}/", self.base),
            (Source::Twitch, "chat") => format!(
                "https://www.twitch.tv/popout/{}/chat",
                Self::platform_name(&self.base)
            ),
            (Source::Twitch, _) => self.base.clone(),
            // YouTube opens the running broadcast of a channel at `/live`.
            (Source::YouTube, _) => format!("{}/live", self.base),
        }
    }
}

/// Name and pictures a channel's site gives about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelInfo {
    /// Channel name.
    pub name: String,
    /// Picture hash.
    pub avatar: Option<String>,
    /// Banner hash.
    pub banner: Option<String>,
}

/// The list kept on the device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    /// Format version.
    pub version: u32,
    /// Channels in the order they were added.
    pub channels: Vec<Channel>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            version: LIBRARY_VERSION,
            channels: Vec::new(),
        }
    }
}

/// The channel list could not be changed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LibraryError {
    /// Already followed.
    #[error("цей канал уже є у списку")]
    Duplicate,
    /// The list is full.
    #[error("у списку вже {MAX_CHANNELS} каналів")]
    Full,
    /// Saved by a newer version of the app.
    #[error("список збережено новішою версією застосунку")]
    TooNew,
    /// Damaged file.
    #[error("файл зі списком каналів пошкоджено")]
    Damaged,
}

fn short(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Library {
    /// Reads a saved list.
    ///
    /// # Errors
    /// Fails for damaged files and for files written by a newer version.
    pub fn from_json(text: &str) -> Result<Self, LibraryError> {
        let library: Self = serde_json::from_str(text).map_err(|_| LibraryError::Damaged)?;
        if library.version > LIBRARY_VERSION {
            return Err(LibraryError::TooNew);
        }
        Ok(library)
    }

    /// The list as saved on the device.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// Adds a channel at the end.
    ///
    /// # Errors
    /// Fails for a channel already in the list and for a full list.
    pub fn add(&mut self, base: String, info: ChannelInfo) -> Result<(), LibraryError> {
        if self.channels.iter().any(|channel| channel.base == base) {
            return Err(LibraryError::Duplicate);
        }
        if self.channels.len() >= MAX_CHANNELS {
            return Err(LibraryError::Full);
        }
        let name = short(&info.name, MAX_NAME_CHARS);
        let name = if name.is_empty() { base.clone() } else { name };
        self.channels.push(Channel {
            base,
            name,
            avatar: info.avatar,
            banner: info.banner,
            notify: true,
        });
        Ok(())
    }

    /// Takes a channel's new name and pictures; returns whether anything changed.
    pub fn update_info(&mut self, base: &str, info: ChannelInfo) -> bool {
        let Some(channel) = self
            .channels
            .iter_mut()
            .find(|channel| channel.base == base)
        else {
            return false;
        };
        let before = channel.clone();
        let name = short(&info.name, MAX_NAME_CHARS);
        if !name.is_empty() {
            channel.name = name;
        }
        channel.avatar = info.avatar;
        channel.banner = info.banner;
        *channel != before
    }

    /// Removes a channel; returns whether it was there.
    pub fn remove(&mut self, base: &str) -> bool {
        let before = self.channels.len();
        self.channels.retain(|channel| channel.base != base);
        self.channels.len() != before
    }

    /// Switches start notifications for a channel.
    pub fn set_notify(&mut self, base: &str, notify: bool) -> bool {
        self.channels
            .iter_mut()
            .find(|channel| channel.base == base)
            .map(|channel| channel.notify = notify)
            .is_some()
    }

    /// Finds a channel.
    #[must_use]
    pub fn get(&self, base: &str) -> Option<&Channel> {
        self.channels.iter().find(|channel| channel.base == base)
    }
}

/// What a channel's `/api/v1/status` says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StreamState {
    /// Broadcasting now.
    pub live: bool,
    /// Stream title.
    pub title: String,
    /// Game or category.
    pub game: String,
    /// People watching on the channel's site.
    pub viewers: u32,
    /// When the stream started, Unix milliseconds.
    pub live_since_ms: Option<i64>,
}

fn text_of(value: &serde_json::Value) -> String {
    short(value.as_str().unwrap_or_default(), MAX_TEXT_CHARS)
}

/// Reads a status answer; anything unexpected counts as not broadcasting.
#[must_use]
pub fn parse_status(body: &[u8]) -> StreamState {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return StreamState::default();
    };
    let live = value["live"] == true;
    StreamState {
        live,
        title: text_of(&value["title"]),
        game: text_of(&value["game"]),
        viewers: value["viewers"]
            .as_u64()
            .and_then(|count| u32::try_from(count).ok())
            .unwrap_or(0),
        live_since_ms: value["live_since_ms"].as_i64().filter(|_| live),
    }
}

/// Name and pictures from a channel's `/api/v1/channel`, or `None` when it is not a SyrnykCast site.
#[must_use]
pub fn parse_channel(body: &[u8]) -> Option<ChannelInfo> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let name = value["site_name"].as_str()?;
    let hash = |field: &str| {
        value[field]
            .as_str()
            .filter(|hash| is_hash(hash))
            .map(str::to_owned)
    };
    Some(ChannelInfo {
        name: short(name, MAX_NAME_CHARS),
        avatar: hash("avatar"),
        banner: hash("banner"),
    })
}

/// Remembers which streams were seen running, to notify only when one starts.
#[derive(Debug, Default)]
pub struct LiveWatch {
    seen: HashMap<String, bool>,
}

impl LiveWatch {
    /// Records the latest state and tells whether the stream has just started.
    ///
    /// The first answer after the app opens never notifies: the list already shows that stream.
    pub fn started(&mut self, base: &str, live: bool) -> bool {
        let before = self.seen.insert(base.to_owned(), live);
        live && before == Some(false)
    }

    /// Forgets a channel that was removed.
    pub fn forget(&mut self, base: &str) {
        self.seen.remove(base);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn info(name: &str, avatar: Option<&str>) -> ChannelInfo {
        ChannelInfo {
            name: name.into(),
            avatar: avatar.map(str::to_owned),
            banner: None,
        }
    }

    #[test]
    fn typed_addresses_become_origins() {
        assert_eq!(
            parse_address("stream.example.ua").unwrap(),
            "https://stream.example.ua"
        );
        assert_eq!(
            parse_address("  https://Stream.Example.ua/studio?x=1 ").unwrap(),
            "https://stream.example.ua"
        );
        assert_eq!(
            parse_address("https://stream.example.ua:8443/").unwrap(),
            "https://stream.example.ua:8443"
        );
        assert_eq!(
            parse_address("http://localhost:8080").unwrap(),
            "http://localhost:8080"
        );
        assert_eq!(
            parse_address("http://127.0.0.1:8080").unwrap(),
            "http://127.0.0.1:8080"
        );
    }

    #[test]
    fn twitch_and_youtube_channels_are_recognised() {
        for typed in [
            "twitch.tv/Olena_UA",
            "https://www.twitch.tv/olena_ua/",
            "m.twitch.tv/olena_ua",
        ] {
            assert_eq!(
                parse_address(typed).unwrap(),
                "https://www.twitch.tv/olena_ua",
                "{typed}"
            );
        }
        assert_eq!(
            parse_address("youtube.com/@olena.ua/streams").unwrap(),
            "https://www.youtube.com/@olena.ua"
        );
        assert_eq!(
            parse_address("https://www.youtube.com/channel/UCabc_123-x").unwrap(),
            "https://www.youtube.com/channel/UCabc_123-x"
        );
        for bad in [
            "twitch.tv",
            "twitch.tv/a",
            "twitch.tv/olena/videos",
            "youtube.com/watch?v=1",
            "youtube.com/@",
        ] {
            assert_eq!(parse_address(bad), Err(AddressError::Invalid), "{bad}");
        }
        let twitch = Channel {
            base: "https://www.twitch.tv/olena_ua".into(),
            name: "olena_ua".into(),
            avatar: None,
            banner: None,
            notify: true,
        };
        assert_eq!(twitch.source(), Source::Twitch);
        assert_eq!(
            twitch.page("chat"),
            "https://www.twitch.tv/popout/olena_ua/chat"
        );
        assert_eq!(twitch.page("watch"), "https://www.twitch.tv/olena_ua");
        let youtube = Channel {
            base: "https://www.youtube.com/@olena.ua".into(),
            ..twitch
        };
        assert_eq!(youtube.source(), Source::YouTube);
        assert_eq!(
            youtube.page("watch"),
            "https://www.youtube.com/@olena.ua/live"
        );
        assert_eq!(Channel::platform_name(&youtube.base), "@olena.ua");
    }

    #[test]
    fn unsafe_addresses_are_refused() {
        assert_eq!(
            parse_address("http://stream.example.ua"),
            Err(AddressError::NotSecure)
        );
        assert_eq!(
            parse_address("http://192.168.1.5"),
            Err(AddressError::NotSecure)
        );
        assert_eq!(
            parse_address("https://user:pass@stream.example.ua"),
            Err(AddressError::Credentials)
        );
        for bad in [
            "",
            "просто текст",
            "ftp://stream.example.ua",
            "javascript:alert(1)",
            "file:///etc/passwd",
        ] {
            assert!(parse_address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_list_survives_saving_and_refuses_repeats() {
        let mut library = Library::default();
        library
            .add(
                "https://a.example.ua".into(),
                info("Канал Олени", Some("ab12")),
            )
            .unwrap();
        assert_eq!(
            library.add("https://a.example.ua".into(), info("Знову", None)),
            Err(LibraryError::Duplicate)
        );
        library
            .add("https://b.example.ua".into(), info("  ", None))
            .unwrap();
        assert_eq!(
            library.get("https://b.example.ua").unwrap().name,
            "https://b.example.ua"
        );
        assert!(library.set_notify("https://a.example.ua", false));
        let mut restored = Library::from_json(&library.to_json()).unwrap();
        assert_eq!(restored, library);
        assert!(!restored.get("https://a.example.ua").unwrap().notify);
        assert!(restored.remove("https://a.example.ua"));
        assert!(!restored.remove("https://a.example.ua"));
    }

    #[test]
    fn saved_files_are_checked() {
        assert_eq!(Library::from_json("{не json"), Err(LibraryError::Damaged));
        let newer = format!(r#"{{"version": {}, "channels": []}}"#, LIBRARY_VERSION + 1);
        assert_eq!(Library::from_json(&newer), Err(LibraryError::TooNew));
        let old = r#"{"version": 1, "channels": [{"base": "https://a.example.ua", "name": "A"}]}"#;
        let old = Library::from_json(old).unwrap();
        assert!(old.channels[0].notify, "missing fields get defaults");
        assert_eq!(old.channels[0].banner, None);
    }

    #[test]
    fn the_list_has_a_limit() {
        let mut library = Library::default();
        for index in 0..MAX_CHANNELS {
            library
                .add(format!("https://c{index}.example.ua"), info("C", None))
                .unwrap();
        }
        assert_eq!(
            library.add("https://more.example.ua".into(), info("M", None)),
            Err(LibraryError::Full)
        );
    }

    #[test]
    fn new_names_and_pictures_are_taken_over() {
        let mut library = Library::default();
        library
            .add("https://a.example.ua".into(), info("Старе", None))
            .unwrap();
        let fresh = ChannelInfo {
            name: "Нове".into(),
            avatar: Some("ab".into()),
            banner: Some("cd".into()),
        };
        assert!(library.update_info("https://a.example.ua", fresh.clone()));
        assert!(!library.update_info("https://a.example.ua", fresh));
        assert_eq!(library.channels[0].name, "Нове");
        assert!(!library.update_info("https://b.example.ua", ChannelInfo::default()));
    }

    #[test]
    fn statuses_and_channels_are_read_carefully() {
        let state = parse_status(r#"{"live": true, "title": "Етер\u0007", "game": "Hitman", "viewers": 3, "live_since_ms": 1000}"#.as_bytes());
        let expected = StreamState {
            live: true,
            title: "Етер".into(),
            game: "Hitman".into(),
            viewers: 3,
            live_since_ms: Some(1000),
        };
        assert_eq!(state, expected);
        assert_eq!(parse_status(b"<html>"), StreamState::default());
        assert!(!parse_status(br#"{"live": "yes"}"#).live);
        assert_eq!(
            parse_status(br#"{"live": false, "live_since_ms": 1000}"#).live_since_ms,
            None
        );
        let found = parse_channel(
            r#"{"site_name": "Канал", "avatar": "abc123", "banner": "../x"}"#.as_bytes(),
        )
        .unwrap();
        assert_eq!(
            found,
            ChannelInfo {
                name: "Канал".into(),
                avatar: Some("abc123".into()),
                banner: None
            }
        );
        assert_eq!(
            parse_channel(r#"{"title": "не той сайт"}"#.as_bytes()),
            None
        );
    }

    #[test]
    fn pictures_and_pages_stay_on_the_channel_site() {
        let channel = Channel {
            base: "https://a.example.ua".into(),
            name: "A".into(),
            avatar: Some("ab12".into()),
            banner: Some("cd34".into()),
            notify: true,
        };
        assert_eq!(
            channel.avatar_url().unwrap(),
            "https://a.example.ua/avatars/ab12"
        );
        assert_eq!(
            channel.banner_url().unwrap(),
            "https://a.example.ua/avatars/cd34"
        );
        assert_eq!(channel.page("chat"), "https://a.example.ua/chat");
        assert_eq!(channel.page("studio"), "https://a.example.ua/studio");
        assert_eq!(channel.page("anything"), "https://a.example.ua/");
        let odd = Channel {
            avatar: Some("../../x".into()),
            ..channel
        };
        assert_eq!(odd.avatar_url(), None);
    }

    #[test]
    fn listed_sites_cannot_be_followed() {
        let sites = blocked_sites::BlockedSites::parse(
            "[[site]]\ndomain = \"spam.example\"\nadded = \"2026-12-12\"\n\
             reason_uk = \"Бот засипає чати посиланнями.\"\nreason_en = \"A bot floods chats with links.\"\n",
        )
        .unwrap();
        let reason = blocked_reason_in(&parse_address("live.spam.example").unwrap(), &sites);
        assert!(
            reason
                .unwrap()
                .ends_with("Причина: Бот засипає чати посиланнями.")
        );
        assert_eq!(blocked_reason_in("https://stream.example.ua", &sites), None);
        assert_eq!(blocked_reason("https://stream.example.ua"), None);
    }

    #[test]
    fn only_a_stream_that_starts_is_announced() {
        let mut watch = LiveWatch::default();
        assert!(
            !watch.started("a", true),
            "already running when the app opened"
        );
        assert!(!watch.started("b", false));
        assert!(watch.started("b", true));
        assert!(!watch.started("b", true), "once per start");
        watch.forget("b");
        assert!(!watch.started("b", true));
    }
}
