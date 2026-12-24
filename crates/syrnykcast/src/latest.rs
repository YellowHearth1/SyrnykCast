//! The newest video and post under the stream (requirement В-117): the channel works as a business
//! card, so a viewer sees what the streamer published last on YouTube or PeerTube, and their last
//! post on Bluesky or the Fediverse.
//!
//! The streamer pastes a channel or profile address; the server reads public feeds that need no
//! key (YouTube's channel feed, PeerTube's and Mastodon's public APIs, Bluesky's public AppView)
//! through the guarded client, keeps the newest item and looks again every half hour. A video's
//! picture is copied into the site's own store, so viewers' browsers talk to no other site until
//! someone opens a link. Nothing is posted anywhere.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use url::Url;

/// Settings key of [`LatestSettings`].
const KEY: &str = "latest";
/// Settings key of what was found last.
const FOUND_KEY: &str = "latest_found";
/// How often the feeds are read again.
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
/// Largest feed or API answer read.
const MAX_BYTES: usize = 2 * 1024 * 1024;
/// Longest title or post text kept, in characters.
const MAX_TEXT_CHARS: usize = 500;
/// Longest address the streamer may paste.
const MAX_ADDRESS_CHARS: usize = 300;

/// What the streamer chose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LatestSettings {
    /// Shown under the stream.
    pub enabled: bool,
    /// A YouTube or PeerTube channel, as pasted; empty for none.
    pub video: String,
    /// A Bluesky or Fediverse profile, as pasted; empty for none.
    pub post: String,
    /// A Spotify playlist, album, artist or podcast, as pasted; empty for none.
    pub spotify: String,
}

/// What Spotify's player shows: its kind and id, as in `open.spotify.com/<kind>/<id>`. Viewers'
/// pages load Spotify's own player only when someone presses its button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spotify {
    /// `playlist`, `album`, `artist`, `show` or `episode`.
    pub kind: String,
    /// Spotify's 22-letter id.
    pub id: String,
}

/// The newest video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Video {
    /// Its title.
    pub title: String,
    /// Where to watch it.
    pub url: String,
    /// When it was published, Unix milliseconds.
    pub published_ms: i64,
    /// Hash of its picture in the site's store, or empty.
    pub picture: String,
    /// `youtube` or `peertube`.
    pub platform: String,
}

/// The newest post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Post {
    /// Its words; a post behind a content warning shows only the warning.
    pub text: String,
    /// Where to read it.
    pub url: String,
    /// When it was written, Unix milliseconds.
    pub published_ms: i64,
    /// `bluesky` or `fediverse`.
    pub platform: String,
}

/// What the card shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    /// The newest video, when a channel is set and has one.
    pub video: Option<Video>,
    /// The newest post, when a profile is set and has one.
    pub post: Option<Post>,
    /// Spotify's player, when the streamer set one; it needs no reading.
    pub spotify: Option<Spotify>,
}

/// Why an address was refused or could not be read; the text is for the streamer.
#[derive(Debug, Error)]
pub enum LatestError {
    /// Not a channel this card can read.
    #[error(
        "Адреса відео має бути каналом YouTube (youtube.com/channel/UC… чи youtube.com/@назва) або каналом PeerTube (…/c/назва чи …/a/назва)."
    )]
    BadVideo,
    /// Not a profile this card can read.
    #[error(
        "Адреса допису має бути профілем Bluesky (bsky.app/profile/назва чи назва.bsky.social) або Fediverse (https://сервер/@назва чи @назва@сервер)."
    )]
    BadPost,
    /// Not a Spotify address this card can show.
    #[error(
        "Адреса Spotify має вести на плейлист, альбом, виконавця чи подкаст: open.spotify.com/playlist/…"
    )]
    BadSpotify,
    /// A YouTube page that did not name its channel.
    #[error(
        "YouTube не показав ідентифікатор цього каналу. Вставте адресу виду youtube.com/channel/UC…: її дає «Поділитися каналом» → «Копіювати ідентифікатор каналу»."
    )]
    NoChannelId,
    /// The site did not answer or answered with nothing to show.
    #[error("{0} не відповів або не має нічого опублікованого. Перевірте адресу.")]
    Unreachable(&'static str),
    /// Server failure.
    #[error(transparent)]
    App(#[from] AppError),
}

/// Where videos come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoSource {
    /// A YouTube channel by its id, `UC…`.
    YouTube(String),
    /// A YouTube page that names its channel inside, such as `@назва`.
    YouTubePage(Url),
    /// A PeerTube channel or account on a server.
    PeerTube {
        /// The server, `https://…`.
        server: Url,
        /// `video-channels` or `accounts`.
        kind: &'static str,
        /// Its name, perhaps with `@server` for one from elsewhere.
        name: String,
    },
}

/// Where posts come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostSource {
    /// A Bluesky handle.
    Bluesky(String),
    /// An account on a Mastodon-compatible server.
    Fediverse {
        /// The server, `https://…`.
        server: Url,
        /// The account's name on it.
        name: String,
    },
}

fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

/// A channel id as YouTube writes it: `UC` and 22 more letters, digits, `-` or `_`.
fn youtube_id(text: &str) -> Option<String> {
    let ok = text.len() == 24
        && text.starts_with("UC")
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    ok.then(|| text.to_owned())
}

/// A name in a PeerTube or Fediverse address: letters, digits, `_`, `-`, `.` and one `@server`.
fn account_name(text: &str) -> Option<String> {
    let ok = !text.is_empty()
        && text.len() <= 100
        && text.matches('@').count() <= 1
        && !text.starts_with('@')
        && !text.ends_with('@')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-.@".contains(&byte));
    ok.then(|| text.to_owned())
}

/// A host name such as `olena.bsky.social`: at least one dot, letters, digits and `-`.
fn host_name(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('.').to_ascii_lowercase();
    let ok = text.len() <= 253
        && text.contains('.')
        && text.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        });
    ok.then_some(text)
}

fn https(text: &str) -> Option<Url> {
    let with_scheme = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&with_scheme).ok()?;
    (url.scheme() == "https" && url.host_str().is_some() && url.username().is_empty())
        .then_some(url)
}

/// Reads a pasted channel address.
///
/// # Errors
/// Fails on anything that is not a YouTube or PeerTube channel.
pub fn video_source(text: &str) -> Result<VideoSource, LatestError> {
    let text = text.trim();
    if text.chars().count() > MAX_ADDRESS_CHARS {
        return Err(LatestError::BadVideo);
    }
    if let Some(id) = youtube_id(text) {
        return Ok(VideoSource::YouTube(id));
    }
    let url = https(text).ok_or(LatestError::BadVideo)?;
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let parts: Vec<&str> = url
        .path_segments()
        .map(|segments| segments.filter(|part| !part.is_empty()).collect())
        .unwrap_or_default();
    if ["youtube.com", "www.youtube.com", "m.youtube.com"].contains(&host.as_str()) {
        return match parts.as_slice() {
            ["channel", id, ..] => youtube_id(id)
                .map(VideoSource::YouTube)
                .ok_or(LatestError::BadVideo),
            [first, ..] if first.starts_with('@') || ["c", "user"].contains(first) => {
                let mut page = url.clone();
                page.set_query(None);
                page.set_fragment(None);
                Ok(VideoSource::YouTubePage(page))
            }
            _ => Err(LatestError::BadVideo),
        };
    }
    let kind = match parts.first() {
        Some(&("c" | "video-channels")) => "video-channels",
        Some(&("a" | "accounts")) => "accounts",
        _ => return Err(LatestError::BadVideo),
    };
    let name = parts
        .get(1)
        .and_then(|name| account_name(name))
        .ok_or(LatestError::BadVideo)?;
    let mut server = url;
    server.set_path("/");
    server.set_query(None);
    server.set_fragment(None);
    Ok(VideoSource::PeerTube { server, kind, name })
}

/// Reads a pasted profile address.
///
/// # Errors
/// Fails on anything that is not a Bluesky or Fediverse profile.
pub fn post_source(text: &str) -> Result<PostSource, LatestError> {
    let text = text.trim();
    if text.chars().count() > MAX_ADDRESS_CHARS || text.is_empty() {
        return Err(LatestError::BadPost);
    }
    // @name@server, the Fediverse's own way of writing an account.
    if let Some(rest) = text.strip_prefix('@')
        && let Some((name, server)) = rest.split_once('@')
    {
        let name = account_name(name).ok_or(LatestError::BadPost)?;
        let server = host_name(server)
            .and_then(|host| https(&host))
            .ok_or(LatestError::BadPost)?;
        return Ok(PostSource::Fediverse { server, name });
    }
    if !text.contains('/') {
        return host_name(text.trim_start_matches('@'))
            .map(PostSource::Bluesky)
            .ok_or(LatestError::BadPost);
    }
    let url = https(text).ok_or(LatestError::BadPost)?;
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let parts: Vec<&str> = url
        .path_segments()
        .map(|segments| segments.filter(|part| !part.is_empty()).collect())
        .unwrap_or_default();
    if host == "bsky.app" {
        return match parts.as_slice() {
            ["profile", handle, ..] => host_name(handle)
                .map(PostSource::Bluesky)
                .ok_or(LatestError::BadPost),
            _ => Err(LatestError::BadPost),
        };
    }
    match parts.as_slice() {
        [first] if first.starts_with('@') => {
            let name = account_name(&first[1..]).ok_or(LatestError::BadPost)?;
            let mut server = url;
            server.set_path("/");
            server.set_query(None);
            server.set_fragment(None);
            Ok(PostSource::Fediverse { server, name })
        }
        _ => Err(LatestError::BadPost),
    }
}

/// Reads a pasted Spotify address: `https://open.spotify.com/playlist/<id>?si=…`, with or without
/// a language part such as `/intl-uk/`, or `spotify:playlist:<id>`.
///
/// # Errors
/// Fails on anything else.
pub fn spotify_source(text: &str) -> Result<Spotify, LatestError> {
    const KINDS: [&str; 5] = ["playlist", "album", "artist", "show", "episode"];
    let text = text.trim();
    let parts: Vec<String> = if let Some(rest) = text.strip_prefix("spotify:") {
        rest.split(':').map(str::to_owned).collect()
    } else {
        let url = https(text).ok_or(LatestError::BadSpotify)?;
        if url.host_str() != Some("open.spotify.com") {
            return Err(LatestError::BadSpotify);
        }
        url.path_segments()
            .map(|segments| {
                segments
                    .filter(|part| !part.is_empty() && !part.starts_with("intl-"))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    match parts.as_slice() {
        [kind, id]
            if KINDS.contains(&kind.as_str())
                && id.len() == 22
                && id.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
        {
            Ok(Spotify {
                kind: kind.clone(),
                id: id.clone(),
            })
        }
        _ => Err(LatestError::BadSpotify),
    }
}

/// Unix milliseconds of an RFC 3339 time such as `2026-12-20T18:00:00+00:00` or
/// `2026-12-20T18:00:00.123Z`.
#[must_use]
pub fn rfc3339_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let bytes = text.as_bytes();
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !matches!(bytes.get(10), Some(b'T' | b't' | b' '))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut rest = &text[19..];
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let first_three: String = fraction[..digits]
            .chars()
            .chain("000".chars())
            .take(3)
            .collect();
        millis = first_three.parse().ok()?;
        rest = &fraction[digits..];
    }
    let offset_minutes = match rest {
        "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let (hours, minutes) = rest.get(1..)?.split_once(':')?;
            if hours.len() != 2 || minutes.len() != 2 {
                return None;
            }
            sign * (hours.parse::<i64>().ok()? * 60 + minutes.parse::<i64>().ok()?)
        }
    };
    // Days since 1970-01-01 in the proleptic Gregorian calendar.
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1_000 + millis)
}

/// The text between the first `<tag …>` and `</tag>` after `from`.
fn element<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = xml.find(&format!("<{tag}"))?;
    let start = open + xml[open..].find('>')? + 1;
    let end = start + xml[start..].find(&format!("</{tag}>"))?;
    Some(&xml[start..end])
}

/// A draft of the newest video, before its picture is copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoDraft {
    /// Its title.
    pub title: String,
    /// Where to watch it.
    pub url: String,
    /// When it was published, Unix milliseconds.
    pub published_ms: i64,
    /// Where its picture is, https only.
    pub picture: Option<Url>,
}

/// The newest video in a YouTube channel feed. Addresses are built from the video's id, never
/// taken from the feed.
#[must_use]
pub fn youtube_feed(xml: &str) -> Option<VideoDraft> {
    let entry = element(xml, "entry")?;
    let id = element(entry, "yt:videoId")?.trim();
    let id_ok = id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    if !id_ok {
        return None;
    }
    let title = quick_xml::escape::unescape(element(entry, "title")?).ok()?;
    Some(VideoDraft {
        title: clean(&title, MAX_TEXT_CHARS),
        url: format!("https://www.youtube.com/watch?v={id}"),
        published_ms: rfc3339_ms(element(entry, "published")?)?,
        picture: Url::parse(&format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")).ok(),
    })
}

/// The channel id a YouTube page names, from its canonical address.
#[must_use]
pub fn youtube_page_channel(html: &str) -> Option<String> {
    const MARK: &str = "youtube.com/channel/";
    let mut from = 0;
    while let Some(found) = html[from..].find(MARK) {
        let start = from + found + MARK.len();
        if let Some(id) = html.get(start..start + 24).and_then(youtube_id) {
            return Some(id);
        }
        from = start;
    }
    None
}

/// Only an https address on `server` itself.
fn same_server(address: &str, server: &Url) -> Option<Url> {
    let url = Url::parse(address).ok()?;
    (url.scheme() == "https" && url.host_str() == server.host_str()).then_some(url)
}

/// The newest video in a PeerTube API answer (`/api/v1/…/videos`).
#[must_use]
pub fn peertube_videos(json: &serde_json::Value, server: &Url) -> Option<VideoDraft> {
    let video = json["data"].as_array()?.first()?;
    let url = video["url"]
        .as_str()
        .and_then(|address| same_server(address, server))
        .or_else(|| {
            let short = video["shortUUID"].as_str().or(video["uuid"].as_str())?;
            short
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                .then(|| server.join(&format!("/w/{short}")).ok())?
        })?;
    let picture = video["thumbnailPath"]
        .as_str()
        .filter(|path| path.starts_with('/') && !path.starts_with("//"))
        .and_then(|path| server.join(path).ok());
    Some(VideoDraft {
        title: clean(video["name"].as_str()?, MAX_TEXT_CHARS),
        url: url.to_string(),
        published_ms: rfc3339_ms(video["publishedAt"].as_str()?)?,
        picture,
    })
}

/// The newest own post in a Bluesky author feed; reposts are skipped.
#[must_use]
pub fn bluesky_feed(json: &serde_json::Value, handle: &str) -> Option<Post> {
    json["feed"].as_array()?.iter().find_map(|item| {
        if !item["reason"].is_null() {
            return None;
        }
        let post = &item["post"];
        let rkey = post["uri"].as_str()?.rsplit('/').next()?;
        if rkey.is_empty() || !rkey.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return None;
        }
        let text = clean(post["record"]["text"].as_str()?, MAX_TEXT_CHARS);
        Some(Post {
            text,
            url: format!("https://bsky.app/profile/{handle}/post/{rkey}"),
            published_ms: rfc3339_ms(post["record"]["createdAt"].as_str()?)?,
            platform: "bluesky".into(),
        })
    })
}

/// Plain words of a post's HTML: tags dropped, line breaks kept as spaces, entities decoded.
#[must_use]
pub fn html_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = text.replace("&nbsp;", " ");
    let decoded = quick_xml::escape::unescape(&text)
        .map(std::borrow::Cow::into_owned)
        .unwrap_or_else(|_| text.replace("&amp;", "&"));
    clean(&decoded, MAX_TEXT_CHARS)
}

/// The newest post in a Mastodon API answer (`/api/v1/accounts/<id>/statuses`); a post behind a
/// content warning shows only the warning.
#[must_use]
pub fn fediverse_statuses(json: &serde_json::Value, server: &Url) -> Option<Post> {
    json.as_array()?.iter().find_map(|status| {
        if !status["reblog"].is_null() || status["visibility"].as_str() == Some("direct") {
            return None;
        }
        let warning = status["spoiler_text"].as_str().unwrap_or_default().trim();
        let text = if warning.is_empty() {
            html_text(status["content"].as_str()?)
        } else {
            clean(warning, MAX_TEXT_CHARS)
        };
        Some(Post {
            text,
            url: same_server(status["url"].as_str()?, server)?.to_string(),
            published_ms: rfc3339_ms(status["created_at"].as_str()?)?,
            platform: "fediverse".into(),
        })
    })
}

async fn fetch_text(app: &App, url: &Url, accept: &str) -> Option<String> {
    let bytes = app.guarded.fetch(url, accept, MAX_BYTES).await.ok()?;
    String::from_utf8(bytes).ok()
}

async fn fetch_json(app: &App, url: &Url) -> Option<serde_json::Value> {
    serde_json::from_str(&fetch_text(app, url, "application/json").await?).ok()
}

/// Reads the newest video of a channel.
///
/// # Errors
/// Fails when the channel cannot be found or read.
pub async fn read_video(app: &App, source: &VideoSource) -> Result<Video, LatestError> {
    let (draft, platform) = match source {
        VideoSource::YouTube(_) | VideoSource::YouTubePage(_) => {
            let id = match source {
                VideoSource::YouTube(id) => id.clone(),
                VideoSource::YouTubePage(page) => fetch_text(app, page, "text/html")
                    .await
                    .as_deref()
                    .and_then(youtube_page_channel)
                    .ok_or(LatestError::NoChannelId)?,
                VideoSource::PeerTube { .. } => unreachable!("matched above"),
            };
            let feed = Url::parse(&format!(
                "https://www.youtube.com/feeds/videos.xml?channel_id={id}"
            ))
            .map_err(|_| LatestError::BadVideo)?;
            let draft = fetch_text(app, &feed, "application/atom+xml,application/xml")
                .await
                .as_deref()
                .and_then(youtube_feed)
                .ok_or(LatestError::Unreachable("YouTube"))?;
            (draft, "youtube")
        }
        VideoSource::PeerTube { server, kind, name } => {
            let mut api = server
                .join(&format!("/api/v1/{kind}/"))
                .and_then(|base| base.join(name))
                .map_err(|_| LatestError::BadVideo)?;
            api.path_segments_mut()
                .map_err(|()| LatestError::BadVideo)?
                .push("videos");
            api.set_query(Some("count=1&sort=-publishedAt&skipCount=true"));
            let draft = fetch_json(app, &api)
                .await
                .and_then(|json| peertube_videos(&json, server))
                .ok_or(LatestError::Unreachable("PeerTube"))?;
            (draft, "peertube")
        }
    };
    let picture = match &draft.picture {
        Some(picture) => crate::avatars::import(app, picture.as_str())
            .await
            .unwrap_or_default(),
        None => String::new(),
    };
    Ok(Video {
        title: draft.title,
        url: draft.url,
        published_ms: draft.published_ms,
        picture,
        platform: platform.into(),
    })
}

/// Reads the newest post of a profile.
///
/// # Errors
/// Fails when the profile cannot be found or read.
pub async fn read_post(app: &App, source: &PostSource) -> Result<Post, LatestError> {
    match source {
        PostSource::Bluesky(handle) => {
            let mut api =
                Url::parse("https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed")
                    .map_err(|_| LatestError::BadPost)?;
            api.query_pairs_mut()
                .append_pair("actor", handle)
                .append_pair("limit", "10")
                .append_pair("filter", "posts_no_replies");
            fetch_json(app, &api)
                .await
                .and_then(|json| bluesky_feed(&json, handle))
                .ok_or(LatestError::Unreachable("Bluesky"))
        }
        PostSource::Fediverse { server, name } => {
            let mut lookup = server
                .join("/api/v1/accounts/lookup")
                .map_err(|_| LatestError::BadPost)?;
            lookup.query_pairs_mut().append_pair("acct", name);
            let account = fetch_json(app, &lookup)
                .await
                .ok_or(LatestError::Unreachable("Сервер Fediverse"))?;
            let id = account["id"]
                .as_str()
                .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
                .ok_or(LatestError::Unreachable("Сервер Fediverse"))?;
            let mut statuses = server
                .join(&format!("/api/v1/accounts/{id}/statuses"))
                .map_err(|_| LatestError::BadPost)?;
            statuses.set_query(Some("limit=5&exclude_replies=true&exclude_reblogs=true"));
            fetch_json(app, &statuses)
                .await
                .and_then(|json| fediverse_statuses(&json, server))
                .ok_or(LatestError::Unreachable("Сервер Fediverse"))
        }
    }
}

/// The streamer's settings.
///
/// # Errors
/// Fails when the database fails.
pub async fn settings(app: &App) -> Result<LatestSettings, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// What the card shows now; nothing while the card is off.
///
/// # Errors
/// Fails when the database fails.
pub async fn shown(app: &App) -> Result<Option<Found>, AppError> {
    let settings = settings(app).await?;
    if !settings.enabled {
        return Ok(None);
    }
    let mut found: Found = app.load_setting(FOUND_KEY).await?.unwrap_or_default();
    found.spotify = spotify_source(&settings.spotify).ok();
    Ok((found.video.is_some() || found.post.is_some() || found.spotify.is_some()).then_some(found))
}

/// Whether viewers' pages may load Spotify's player: the card is on and has one.
///
/// # Errors
/// Fails when the database fails.
pub async fn spotify_shown(app: &App) -> Result<bool, AppError> {
    let settings = settings(app).await?;
    Ok(settings.enabled && spotify_source(&settings.spotify).is_ok())
}

/// Reads both feeds, keeps what was found and returns it. A feed that fails keeps what it showed
/// before.
///
/// # Errors
/// Fails when an address is wrong, a feed cannot be read on the first try, or the database fails.
pub async fn refresh(app: &App, settings: &LatestSettings) -> Result<Found, LatestError> {
    let before: Found = app.load_setting(FOUND_KEY).await?.unwrap_or_default();
    let video = if settings.video.trim().is_empty() {
        None
    } else {
        let source = video_source(&settings.video)?;
        match read_video(app, &source).await {
            Ok(video) => Some(video),
            Err(error) if before.video.is_none() => return Err(error),
            Err(_) => before.video.clone(),
        }
    };
    let post = if settings.post.trim().is_empty() {
        None
    } else {
        let source = post_source(&settings.post)?;
        match read_post(app, &source).await {
            Ok(post) => Some(post),
            Err(error) if before.post.is_none() => return Err(error),
            Err(_) => before.post.clone(),
        }
    };
    let found = Found {
        video,
        post,
        spotify: None,
    };
    if found != before {
        app.save_setting(FOUND_KEY, &found).await?;
    }
    Ok(Found {
        spotify: spotify_source(&settings.spotify).ok(),
        ..found
    })
}

/// Checks the addresses, reads the feeds once and saves the settings.
///
/// # Errors
/// Fails on a wrong address or a feed that cannot be read, so the streamer sees why at once.
pub async fn save(
    app: &App,
    actor: &str,
    mut settings: LatestSettings,
) -> Result<Found, LatestError> {
    settings.video = settings.video.trim().to_owned();
    settings.post = settings.post.trim().to_owned();
    settings.spotify = settings.spotify.trim().to_owned();
    if !settings.spotify.is_empty() {
        let spotify = spotify_source(&settings.spotify)?;
        // Kept in one form, so the page and the frame rule agree.
        settings.spotify = format!("https://open.spotify.com/{}/{}", spotify.kind, spotify.id);
    }
    if !settings.video.is_empty() {
        video_source(&settings.video)?;
    }
    if !settings.post.is_empty() {
        post_source(&settings.post)?;
    }
    // A changed address starts from nothing, so an old channel's video never stays on the card.
    let old = self::settings(app).await?;
    if old.video != settings.video || old.post != settings.post {
        app.save_setting(FOUND_KEY, &Found::default()).await?;
    }
    let found = if settings.enabled {
        refresh(app, &settings).await?
    } else {
        Found::default()
    };
    app.save_setting(KEY, &settings).await?;
    app.audit(actor, "latest_saved", "", "").await?;
    Ok(found)
}

/// Reads the feeds again every half hour while the card is on.
pub async fn run(app: Arc<App>) {
    let mut tick = tokio::time::interval(CHECK_EVERY);
    loop {
        tick.tick().await;
        let Ok(settings) = settings(&app).await else {
            continue;
        };
        if settings.enabled
            && let Err(error) = refresh(&app, &settings).await
        {
            tracing::info!(%error, "could not read the newest video or post");
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn channel_addresses_are_read_or_refused() {
        let id = "UCabcdefghijklmnopqrstuv";
        assert_eq!(video_source(id).unwrap(), VideoSource::YouTube(id.into()));
        assert_eq!(
            video_source(&format!("https://www.youtube.com/channel/{id}/videos")).unwrap(),
            VideoSource::YouTube(id.into())
        );
        assert!(matches!(
            video_source("youtube.com/@olena?si=x").unwrap(),
            VideoSource::YouTubePage(page) if page.as_str() == "https://youtube.com/@olena"
        ));
        assert_eq!(
            video_source("https://tube.example.ua/c/olena_ch/videos").unwrap(),
            VideoSource::PeerTube {
                server: Url::parse("https://tube.example.ua/").unwrap(),
                kind: "video-channels",
                name: "olena_ch".into()
            }
        );
        assert_eq!(
            video_source("https://tube.example.ua/a/olena@other.example").unwrap(),
            VideoSource::PeerTube {
                server: Url::parse("https://tube.example.ua/").unwrap(),
                kind: "accounts",
                name: "olena@other.example".into()
            }
        );
        for bad in [
            "",
            "http://tube.example.ua/c/olena",
            "https://www.youtube.com/watch?v=abc",
            "https://www.youtube.com/channel/UCshort",
            "https://tube.example.ua/w/abc",
            "https://tube.example.ua/c/../admin",
        ] {
            assert!(video_source(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn profile_addresses_are_read_or_refused() {
        assert_eq!(
            post_source("olena.bsky.social").unwrap(),
            PostSource::Bluesky("olena.bsky.social".into())
        );
        assert_eq!(
            post_source("https://bsky.app/profile/Olena.Example.UA").unwrap(),
            PostSource::Bluesky("olena.example.ua".into())
        );
        let fediverse = PostSource::Fediverse {
            server: Url::parse("https://social.example.ua/").unwrap(),
            name: "olena".into(),
        };
        assert_eq!(post_source("@olena@social.example.ua").unwrap(), fediverse);
        assert_eq!(
            post_source("https://social.example.ua/@olena").unwrap(),
            fediverse
        );
        for bad in [
            "",
            "olena",
            "http://social.example.ua/@olena",
            "https://social.example.ua/@olena/123",
            "@olena@",
            "https://bsky.app/feed",
        ] {
            assert!(post_source(bad).is_err(), "{bad}");
        }
    }

    /// Text made of pieces that feeds and addresses use, in any order, with multibyte letters.
    fn noise(seed: u64) -> String {
        const PIECES: [&str; 24] = [
            "<entry>",
            "</entry>",
            "<yt:videoId>",
            "</yt:videoId>",
            "<title>",
            "</title>",
            "<published>",
            "</published>",
            "2026-12-20T18:00:00",
            ".",
            "+02:00",
            "Z",
            "&amp;",
            "&",
            "<",
            ">",
            "UC",
            "abcdefghijklmnopqrstuvwxyz",
            "ї",
            "🧀",
            "/",
            "@",
            ":",
            "https://",
        ];
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut text = String::new();
        for _ in 0..(seed % 40) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            text.push_str(PIECES[usize::try_from(state % 24).unwrap()]);
        }
        text
    }

    #[test]
    fn any_text_is_safe_to_read() {
        let server = Url::parse("https://tube.example.ua/").unwrap();
        for seed in 1..=2_000_u64 {
            let text = noise(seed);
            let _ = youtube_feed(&text);
            let _ = youtube_page_channel(&text);
            let _ = rfc3339_ms(&text);
            let _ = html_text(&text);
            let _ = video_source(&text);
            let _ = post_source(&text);
            let _ = spotify_source(&text);
            let json = json!({"data": [{"name": text, "url": text, "publishedAt": text, "thumbnailPath": text}]});
            let _ = peertube_videos(&json, &server);
            let _ = fediverse_statuses(
                &json!([{"content": text, "url": text, "created_at": text}]),
                &server,
            );
            let _ = bluesky_feed(
                &json!({"feed": [{"post": {"uri": text, "record": {"text": text, "createdAt": text}}}]}),
                "olena.bsky.social",
            );
        }
    }

    #[test]
    fn spotify_addresses_are_read_or_refused() {
        let id = "37i9dQZF1DXcBWIGoYBM5M";
        let playlist = Spotify {
            kind: "playlist".into(),
            id: id.into(),
        };
        for good in [
            format!("https://open.spotify.com/playlist/{id}?si=abc"),
            format!("open.spotify.com/intl-uk/playlist/{id}"),
            format!("spotify:playlist:{id}"),
        ] {
            assert_eq!(spotify_source(&good).unwrap(), playlist, "{good}");
        }
        for bad in [
            String::new(),
            format!("https://evil.example/playlist/{id}"),
            format!("https://open.spotify.com/track/{id}"),
            "https://open.spotify.com/playlist/short".into(),
            format!("https://open.spotify.com/playlist/{id}/extra"),
        ] {
            assert!(spotify_source(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn times_are_read_with_their_offset() {
        assert_eq!(rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            rfc3339_ms("2026-12-20T18:00:00+00:00"),
            Some(1_797_789_600_000)
        );
        assert_eq!(
            rfc3339_ms("2026-12-20T20:00:00.5+02:00"),
            Some(1_797_789_600_500)
        );
        assert_eq!(rfc3339_ms("2024-02-29T00:00:00Z"), Some(1_709_164_800_000));
        for bad in [
            "",
            "2026-13-01T00:00:00Z",
            "2026-12-20 18:00",
            "2026-12-20T18:00:00",
        ] {
            assert_eq!(rfc3339_ms(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_newest_youtube_video_is_built_from_its_id() {
        let xml = r#"<feed><title>Канал</title><entry><id>yt:video:dQw4w9WgXcQ</id>
            <yt:videoId>dQw4w9WgXcQ</yt:videoId><title>Будуємо &amp; граємо</title>
            <link rel="alternate" href="https://evil.example/x"/><published>2026-12-20T18:00:00+00:00</published>
            </entry><entry><yt:videoId>older000000</yt:videoId></entry></feed>"#;
        let video = youtube_feed(xml).unwrap();
        assert_eq!(video.title, "Будуємо & граємо");
        assert_eq!(video.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(video.published_ms, 1_797_789_600_000);
        assert_eq!(
            video.picture.unwrap().as_str(),
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"
        );
        assert_eq!(youtube_feed("<feed></feed>"), None);
        assert_eq!(
            youtube_feed(
                "<entry><yt:videoId>bad/id\"<x</yt:videoId><title>t</title><published>2026-12-20T18:00:00Z</published></entry>"
            ),
            None
        );
    }

    #[test]
    fn a_youtube_page_names_its_channel() {
        let html = r#"<link rel="canonical" href="https://www.youtube.com/channel/UCabcdefghijklmnopqrstuv">"#;
        assert_eq!(
            youtube_page_channel(html).as_deref(),
            Some("UCabcdefghijklmnopqrstuv")
        );
        assert_eq!(youtube_page_channel("<html>consent</html>"), None);
    }

    #[test]
    fn the_newest_peertube_video_stays_on_its_server() {
        let server = Url::parse("https://tube.example.ua/").unwrap();
        let answer = json!({"data": [{"name": "Етер про ферму", "url": "https://evil.example/w/1",
            "shortUUID": "abc123", "publishedAt": "2026-12-20T18:00:00.000Z",
            "thumbnailPath": "/lazy-static/thumbnails/abc.jpg"}]});
        let video = peertube_videos(&answer, &server).unwrap();
        assert_eq!(video.url, "https://tube.example.ua/w/abc123");
        assert_eq!(
            video.picture.unwrap().as_str(),
            "https://tube.example.ua/lazy-static/thumbnails/abc.jpg"
        );
        let answer = json!({"data": [{"name": "x", "url": "https://tube.example.ua/w/zz",
            "publishedAt": "2026-12-20T18:00:00Z", "thumbnailPath": "//evil.example/x.jpg"}]});
        let video = peertube_videos(&answer, &server).unwrap();
        assert_eq!(video.url, "https://tube.example.ua/w/zz");
        assert_eq!(video.picture, None);
        assert_eq!(peertube_videos(&json!({"data": []}), &server), None);
    }

    #[test]
    fn the_newest_bluesky_post_skips_reposts() {
        let answer = json!({"feed": [
            {"post": {"uri": "at://did:plc:x/app.bsky.feed.post/aaa", "record": {"text": "чуже", "createdAt": "2026-12-21T10:00:00Z"}}, "reason": {"$type": "app.bsky.feed.defs#reasonRepost"}},
            {"post": {"uri": "at://did:plc:x/app.bsky.feed.post/3kxyz", "record": {"text": "Сьогодні\nетер о 20:00", "createdAt": "2026-12-20T18:00:00.000Z"}}}
        ]});
        let post = bluesky_feed(&answer, "olena.bsky.social").unwrap();
        assert_eq!(post.text, "Сьогодні етер о 20:00");
        assert_eq!(
            post.url,
            "https://bsky.app/profile/olena.bsky.social/post/3kxyz"
        );
        assert_eq!(post.published_ms, 1_797_789_600_000);
    }

    #[test]
    fn a_fediverse_post_is_plain_text_and_a_warning_hides_it() {
        let server = Url::parse("https://social.example.ua/").unwrap();
        let answer = json!([
            {"reblog": {"id": "1"}, "content": "<p>чуже</p>", "url": "https://social.example.ua/@a/1", "created_at": "2026-12-21T10:00:00Z"},
            {"reblog": null, "spoiler_text": "", "content": "<p>Етер &amp; чай<br>о 20:00</p>", "url": "https://social.example.ua/@olena/2", "created_at": "2026-12-20T18:00:00.000Z", "visibility": "public"}
        ]);
        let post = fediverse_statuses(&answer, &server).unwrap();
        assert_eq!(post.text, "Етер & чай о 20:00");
        assert_eq!(post.url, "https://social.example.ua/@olena/2");
        let warned = json!([{"reblog": null, "spoiler_text": "Спойлер серіалу", "content": "<p>кінцівка</p>",
            "url": "https://social.example.ua/@olena/3", "created_at": "2026-12-20T18:00:00Z"}]);
        assert_eq!(
            fediverse_statuses(&warned, &server).unwrap().text,
            "Спойлер серіалу"
        );
        let elsewhere = json!([{"reblog": null, "content": "x", "url": "https://evil.example/1", "created_at": "2026-12-20T18:00:00Z"}]);
        assert_eq!(fediverse_statuses(&elsewhere, &server), None);
    }
}
