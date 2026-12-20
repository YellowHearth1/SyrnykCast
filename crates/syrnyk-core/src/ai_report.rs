//! The text behind «Скопіювати опис для ШІ» (В-758): a description of a problem that the person
//! copies into an AI assistant of their choice. Before the person sees it, everything that could
//! identify them or open their site to someone else is replaced with a short label: tokens, keys,
//! passwords and cookies, stream keys, e-mail addresses, IP and MAC addresses, the user name in a
//! home folder and, when the person asks, the site's domain. Loopback addresses (`127.0.0.1`,
//! `::1`) stay: they name no one and help the reader.
//!
//! Nothing here sends anything anywhere. The rules prefer hiding a harmless value to letting a
//! secret through, so a version number or a file name may now and then be hidden too.

use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, Ipv6Addr};

/// The longest text redacted, in characters; anything longer is cut, so a pasted log stays short.
pub const TEXT_LIMIT: usize = 24 * 1024;

/// The longest label accepted from the interface, in characters.
const LABEL_LIMIT: usize = 40;

// Each removed piece becomes one character from Unicode's private use area while the text is being
// worked on, so later rules never look inside a piece already hidden, and a label never looks like a
// domain or an address. Such characters are dropped from the input first.
const SECRET: char = '\u{E000}';
const ADDRESS: char = '\u{E001}';
const EMAIL: char = '\u{E002}';
const DOMAIN: char = '\u{E003}';

const fn is_mark(character: char) -> bool {
    matches!(character, '\u{E000}'..='\u{F8FF}')
}

/// Labels written in place of removed pieces, in the language of the description.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Labels {
    /// In place of a token, a key, a password or a cookie.
    pub secret: String,
    /// In place of an IP or MAC address.
    pub address: String,
    /// In place of an e-mail address.
    pub email: String,
    /// In place of the site's domain.
    pub domain: String,
}

impl Default for Labels {
    fn default() -> Self {
        Self {
            secret: "[secret removed]".to_owned(),
            address: "[address removed]".to_owned(),
            email: "[e-mail removed]".to_owned(),
            domain: "[domain removed]".to_owned(),
        }
    }
}

impl Labels {
    /// The labels as they may be written: short, on one line, without private-use characters.
    /// An empty label falls back to the English one.
    #[must_use]
    pub fn cleaned(&self) -> Self {
        let fallback = Self::default();
        let clean = |label: &str, fallback: String| {
            let text: String = label
                .chars()
                .filter(|character| !is_mark(*character) && !character.is_control())
                .take(LABEL_LIMIT)
                .collect();
            if text.trim().is_empty() {
                fallback
            } else {
                text
            }
        };
        Self {
            secret: clean(&self.secret, fallback.secret),
            address: clean(&self.address, fallback.address),
            email: clean(&self.email, fallback.email),
            domain: clean(&self.domain, fallback.domain),
        }
    }
}

/// How many pieces of each kind were removed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Removed {
    /// Tokens, keys, passwords and cookies.
    pub secrets: usize,
    /// IP and MAC addresses.
    pub addresses: usize,
    /// E-mail addresses.
    pub emails: usize,
    /// The site's domain and its subdomains.
    pub domains: usize,
}

/// The redacted text and what was removed from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redacted {
    /// The text with labels in place of removed pieces.
    pub text: String,
    /// How many pieces of each kind were removed.
    pub removed: Removed,
}

/// Removes secrets, addresses and e-mail addresses from `text`, and every domain in `domains`
/// with its subdomains. `domains` is empty unless the person asked to hide the site's domain.
#[must_use]
pub fn redact(text: &str, domains: &[&str], labels: &Labels) -> Redacted {
    let chars: Vec<char> = text
        .chars()
        .filter(|character| !is_mark(*character))
        .take(TEXT_LIMIT)
        .collect();
    let chars = hide_scheme_secrets(&chars);
    let chars = hide_named_secrets(&chars);
    let chars = hide_stream_urls(&chars);
    let chars = hide_url_credentials(&chars);
    let chars = hide_emails(&chars);
    let chars = hide_random_runs(&chars);
    let chars = hide_ipv6(&chars);
    let chars = hide_ipv4(&chars);
    let chars = hide_mac(&chars);
    let chars = hide_home_folders(&chars);
    let chars = domains
        .iter()
        .fold(chars, |chars, domain| hide_domain(&chars, domain));
    finish(&chars, &labels.cleaned())
}

fn finish(chars: &[char], labels: &Labels) -> Redacted {
    let mut removed = Removed::default();
    let mut text = String::with_capacity(chars.len());
    for &character in chars {
        match character {
            SECRET => {
                removed.secrets += 1;
                text.push_str(&labels.secret);
            }
            ADDRESS => {
                removed.addresses += 1;
                text.push_str(&labels.address);
            }
            EMAIL => {
                removed.emails += 1;
                text.push_str(&labels.email);
            }
            DOMAIN => {
                removed.domains += 1;
                text.push_str(&labels.domain);
            }
            other => text.push(other),
        }
    }
    Redacted { text, removed }
}

/// Copies `chars` with the spans in `spans` (start, end, mark) replaced by their marks. Spans are
/// sorted and never overlap.
fn replace_spans(chars: &[char], spans: &[(usize, usize, char)]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut at = 0;
    for &(start, end, mark) in spans {
        out.extend_from_slice(&chars[at..start]);
        out.push(mark);
        at = end;
    }
    out.extend_from_slice(&chars[at..]);
    out
}

fn lower(chars: &[char]) -> String {
    chars
        .iter()
        .flat_map(|character| character.to_lowercase())
        .collect()
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

// ── Named secrets: `token=…`, `"password": "…"`, `Authorization: …`, `--token …` ──

/// Words that make a name a secret's name, in English and Ukrainian.
const SECRET_WORDS: &[&str] = &[
    "token",
    "tokens",
    "secret",
    "secrets",
    "password",
    "passwords",
    "passwd",
    "pwd",
    "pass",
    "passphrase",
    "key",
    "keys",
    "cookie",
    "cookies",
    "authorization",
    "auth",
    "sig",
    "signature",
    "credential",
    "credentials",
    "session",
    "sessionid",
    "sid",
    "jwt",
    "bearer",
    "otp",
    "токен",
    "токена",
    "ключ",
    "ключа",
    "пароль",
    "пароля",
    "секрет",
];

/// Endings of compound names such as `apikey`, `streamkey`, `accesstoken`, `clientsecret`.
const SECRET_ENDINGS: &[&str] = &["token", "secret", "password", "passwd", "key", "cookie"];

/// Names whose value runs to the end of the line or the closing quote, spaces included.
const WHOLE_LINE_NAMES: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
];

/// True when a name (`api_key`, `Stream key`, `X-Auth-Token`, `Ключ трансляції`) names a secret.
fn is_secret_name(name: &str) -> bool {
    let name = name.to_lowercase();
    name.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .any(|word| {
            SECRET_WORDS.contains(&word)
                || SECRET_ENDINGS
                    .iter()
                    .any(|ending| word.len() > ending.len() && word.ends_with(ending))
        })
}

/// `code=` in a link is a one-time sign-in code; elsewhere «code» is usually an exit code.
fn is_secret_query_name(name: &str) -> bool {
    is_secret_name(name) || name.eq_ignore_ascii_case("code")
}

fn is_name_char(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-' | '.')
}

const fn is_quote(character: char) -> bool {
    matches!(character, '"' | '\'' | '`')
}

/// Where a value that starts at `start` ends: at the closing quote when it is quoted, otherwise at
/// a space or a character that separates values. Returns (value start, value end).
fn value_span(chars: &[char], start: usize, whole_line: bool) -> (usize, usize) {
    if let Some(&quote) = chars.get(start).filter(|character| is_quote(**character)) {
        let end = (start + 1..chars.len())
            .find(|&index| chars[index] == quote || chars[index] == '\n')
            .unwrap_or(chars.len());
        return (start + 1, end);
    }
    let end = (start..chars.len())
        .find(|&index| {
            let character = chars[index];
            if whole_line {
                character == '\n' || is_quote(character)
            } else {
                character.is_whitespace()
                    || matches!(
                        character,
                        '&' | ';' | ',' | ')' | ']' | '}' | '<' | '>' | '"' | '\'' | '`'
                    )
                    || is_mark(character)
            }
        })
        .unwrap_or(chars.len());
    (start, end)
}

fn skip_spaces(chars: &[char], mut index: usize) -> usize {
    while chars
        .get(index)
        .is_some_and(|character| *character == ' ' || *character == '\t')
    {
        index += 1;
    }
    index
}

/// `Bearer …`, `Basic …` and `Token …` (the last only when the value looks like one).
fn hide_scheme_secrets(chars: &[char]) -> Vec<char> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let starts_word = index == 0 || !is_word(chars[index - 1]);
        let scheme = ["bearer", "basic", "token"].into_iter().find(|scheme| {
            let end = index + scheme.len();
            starts_word
                && end < chars.len()
                && lower(&chars[index..end]) == *scheme
                && (chars[end] == ' ' || chars[end] == '\t')
        });
        if let Some(scheme) = scheme {
            let start = skip_spaces(chars, index + scheme.len());
            let (value_start, end) = value_span(chars, start, false);
            let value = &chars[value_start..end];
            // «Bearer Token (ключ трансляції)» names the field; a token is not a plain word.
            let plain_word = value.iter().all(|character| character.is_alphabetic())
                && value
                    .iter()
                    .skip(1)
                    .all(|character| character.is_lowercase());
            let looks_secret = if scheme == "token" {
                value.len() >= 20 || (value.len() >= 8 && value.iter().any(char::is_ascii_digit))
            } else {
                value.len() >= 4
            };
            if looks_secret && !plain_word {
                spans.push((value_start, end, SECRET));
                index = end;
                continue;
            }
        }
        index += 1;
    }
    replace_spans(chars, &spans)
}

/// The name that ends just before `end` (a separator), skipping spaces and one closing quote, as
/// in `"password" : "…"`. Returns its start and the name.
fn name_before(chars: &[char], end: usize) -> Option<(usize, String)> {
    let mut stop = end;
    while stop > 0 && chars[stop - 1] == ' ' {
        stop -= 1;
    }
    if stop > 0 && is_quote(chars[stop - 1]) {
        stop -= 1;
    }
    let mut start = stop;
    while start > 0 && is_name_char(chars[start - 1]) {
        start -= 1;
    }
    (start < stop).then(|| (start, chars[start..stop].iter().collect()))
}

/// A header-like line, `Stream key: …` or `Ключ трансляції: …`: a short name of words at the start
/// of the line, a colon and the value to the end of the line. Returns the value's span.
fn line_secret(chars: &[char], line_start: usize) -> Option<(usize, usize)> {
    let colon = (line_start..chars.len())
        .take_while(|&index| chars[index] != '\n')
        .find(|&index| chars[index] == ':')?;
    let name: String = chars[line_start..colon].iter().collect();
    let name = name.trim();
    let plain = name
        .chars()
        .all(|character| character.is_alphanumeric() || matches!(character, ' ' | '-' | '_'));
    if name.is_empty() || name.chars().count() > 40 || !plain || !is_secret_name(name) {
        return None;
    }
    let start = skip_spaces(chars, colon + 1);
    let (value_start, end) = value_span(chars, start, true);
    (value_start < end).then_some((value_start, end))
}

fn hide_named_secrets(chars: &[char]) -> Vec<char> {
    let mut spans: Vec<(usize, usize, char)> = Vec::new();
    let mut index = 0;
    let mut line_start = true;
    while index < chars.len() {
        if line_start {
            line_start = false;
            let first = skip_spaces(chars, index);
            if let Some((start, end)) = line_secret(chars, first) {
                spans.push((start, end, SECRET));
                index = end;
                continue;
            }
        }
        let character = chars[index];
        if character == '\n' {
            line_start = true;
            index += 1;
            continue;
        }
        // `--token value` and `--token=value` on a command line.
        if character == '-'
            && chars.get(index + 1) == Some(&'-')
            && (index == 0 || !is_name_char(chars[index - 1]))
        {
            let name_end = (index + 2..chars.len())
                .find(|&at| !is_name_char(chars[at]))
                .unwrap_or(chars.len());
            let name: String = chars[index + 2..name_end].iter().collect();
            if is_secret_name(&name) && chars.get(name_end) == Some(&' ') {
                let start = skip_spaces(chars, name_end);
                if chars.get(start).is_some_and(|next| *next != '-') {
                    let (value_start, end) = value_span(chars, start, false);
                    if value_start < end {
                        spans.push((value_start, end, SECRET));
                        index = end;
                        continue;
                    }
                }
            }
        }
        if (character == '=' || character == ':')
            && let Some((_, name)) = name_before(chars, index)
        {
            let secret = if character == '=' {
                is_secret_query_name(&name)
            } else {
                is_secret_name(&name)
            };
            // `https://`, `C:\` and the like are not values.
            let is_scheme = character == ':' && chars.get(index + 1) == Some(&'/');
            if secret && !is_scheme {
                let whole_line = WHOLE_LINE_NAMES.contains(&name.to_lowercase().as_str());
                let start = skip_spaces(chars, index + 1);
                let (value_start, end) = value_span(chars, start, whole_line);
                if value_start < end {
                    spans.push((value_start, end, SECRET));
                    index = end;
                    continue;
                }
            }
        }
        index += 1;
    }
    replace_spans(chars, &spans)
}

// ── Links: stream keys in RTMP and SRT addresses, `user:password@` ──

/// The last part of an RTMP address is the stream key (`rtmp://host/app/<key>`); an SRT address
/// carries it in `streamid` or `passphrase`, which `hide_named_secrets` already removed.
fn hide_stream_urls(chars: &[char]) -> Vec<char> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let rest = lower(&chars[index..chars.len().min(index + 8)]);
        let scheme = if rest.starts_with("rtmps://") {
            8
        } else if rest.starts_with("rtmp://") {
            7
        } else {
            0
        };
        if scheme == 0 {
            index += 1;
            continue;
        }
        let end = (index..chars.len())
            .find(|&at| {
                chars[at].is_whitespace() || is_quote(chars[at]) || matches!(chars[at], '<' | '>')
            })
            .unwrap_or(chars.len());
        let slashes: Vec<usize> = (index + scheme..end)
            .filter(|&at| chars[at] == '/')
            .collect();
        // `rtmp://host/app/key`: at least two parts after the host.
        if slashes.len() >= 2 {
            let key_start = slashes[slashes.len() - 1] + 1;
            if key_start < end && !chars[key_start..end].iter().copied().any(is_mark) {
                spans.push((key_start, end, SECRET));
            }
        }
        index = end.max(index + 1);
    }
    replace_spans(chars, &spans)
}

/// `scheme://user:password@host` keeps the scheme and the host.
fn hide_url_credentials(chars: &[char]) -> Vec<char> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index + 3 <= chars.len() {
        if chars[index..index + 3] != [':', '/', '/'] {
            index += 1;
            continue;
        }
        let start = index + 3;
        let end = (start..chars.len())
            .find(|&at| {
                chars[at].is_whitespace()
                    || matches!(chars[at], '/' | '?' | '#')
                    || is_quote(chars[at])
            })
            .unwrap_or(chars.len());
        if let Some(at) = (start..end).rev().find(|&at| chars[at] == '@')
            && at > start
        {
            spans.push((start, at, SECRET));
        }
        index = end.max(start);
    }
    replace_spans(chars, &spans)
}

// ── E-mail addresses ──

const fn is_local_part_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '%' | '+' | '-')
}

fn is_host_char(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '.' | '-')
}

fn hide_emails(chars: &[char]) -> Vec<char> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '@' {
            index += 1;
            continue;
        }
        let mut start = index;
        while start > 0 && is_local_part_char(chars[start - 1]) {
            start -= 1;
        }
        let mut end = index + 1;
        while end < chars.len() && is_host_char(chars[end]) {
            end += 1;
        }
        // A sentence may end right after the address.
        while end > index + 1 && matches!(chars[end - 1], '.' | '-') {
            end -= 1;
        }
        let host: String = chars[index + 1..end].iter().collect();
        let top = host.rsplit('.').next().unwrap_or_default();
        let is_email = start < index
            && host.contains('.')
            && top.chars().count() >= 2
            && top.chars().all(char::is_alphabetic);
        if is_email {
            spans.push((start, end, EMAIL));
            index = end;
        } else {
            index += 1;
        }
    }
    replace_spans(chars, &spans)
}

// ── Random-looking runs: keys and tokens without a name in front ──

const fn is_run_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '+' | '/' | '=' | '_' | '-')
}

/// A piece of a token: at least 16 characters with both letters and digits. Words joined by `-` or
/// `_` (`x86_64-linux-gnu`, `wasm32-unknown-unknown`) are split first, so they stay.
fn looks_random(segment: &[char]) -> bool {
    segment
        .split(|character| matches!(*character, '-' | '_'))
        .any(|part| {
            part.len() >= 16
                && part.iter().any(char::is_ascii_digit)
                && part.iter().any(char::is_ascii_alphabetic)
        })
}

fn hide_random_runs(chars: &[char]) -> Vec<char> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if !is_run_char(chars[index]) {
            index += 1;
            continue;
        }
        let end = (index..chars.len())
            .find(|&at| !is_run_char(chars[at]))
            .unwrap_or(chars.len());
        // Base64 keeps `/` inside a key, and a path separates its parts with it: each part between
        // slashes is judged on its own.
        let mut start = index;
        for at in index..=end {
            if at == end || chars[at] == '/' {
                if start < at && looks_random(&chars[start..at]) {
                    spans.push((start, at, SECRET));
                }
                start = at + 1;
            }
        }
        index = end;
    }
    replace_spans(chars, &spans)
}

// ── Addresses: IPv6, IPv4 and MAC ──

/// True when the run at `start..end` stands alone: no letter, digit or `_` touches it.
fn stands_alone(chars: &[char], start: usize, end: usize) -> bool {
    (start == 0 || !is_word(chars[start - 1])) && chars.get(end).is_none_or(|next| !is_word(*next))
}

fn hide_ipv6(chars: &[char]) -> Vec<char> {
    let is_v6_char =
        |character: char| character.is_ascii_hexdigit() || matches!(character, ':' | '.');
    let mut spans = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if !is_v6_char(chars[index]) {
            index += 1;
            continue;
        }
        let run_end = (index..chars.len())
            .find(|&at| !is_v6_char(chars[at]))
            .unwrap_or(chars.len());
        // A sentence may end right after the address: «… fe80::1.»
        let mut end = run_end;
        while end > index && chars[end - 1] == '.' {
            end -= 1;
        }
        let text: String = chars[index..end].iter().collect();
        let colons = text.matches(':').count();
        let parsed = (colons >= 2 && stands_alone(chars, index, end))
            .then(|| text.parse::<Ipv6Addr>().ok())
            .flatten();
        if let Some(address) = parsed
            && !address.is_loopback()
            && !address.is_unspecified()
        {
            // A zone such as `%eth0` names a network card of this computer: it goes too.
            let mut zone_end = end;
            if end == run_end && chars.get(end) == Some(&'%') {
                zone_end = (end + 1..chars.len())
                    .find(|&at| !is_word(chars[at]))
                    .unwrap_or(chars.len());
            }
            spans.push((index, zone_end, ADDRESS));
            index = zone_end;
            continue;
        }
        index = run_end;
    }
    replace_spans(chars, &spans)
}

fn hide_ipv4(chars: &[char]) -> Vec<char> {
    let is_v4_char = |character: char| character.is_ascii_digit() || character == '.';
    let mut spans = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let starts = is_v4_char(chars[index])
            && (index == 0 || (!is_word(chars[index - 1]) && chars[index - 1] != '.'));
        if !starts {
            index += 1;
            continue;
        }
        let run_end = (index..chars.len())
            .find(|&at| !is_v4_char(chars[at]))
            .unwrap_or(chars.len());
        let mut end = run_end;
        while end > index && chars[end - 1] == '.' {
            end -= 1;
        }
        let text: String = chars[index..end].iter().collect();
        let alone = chars.get(end).is_none_or(|next| !is_word(*next));
        let parts: Vec<&str> = text.split('.').collect();
        let octets = parts.len() == 4
            && parts.iter().all(|part| {
                (1..=3).contains(&part.len()) && part.parse::<u16>().is_ok_and(|value| value <= 255)
            });
        if alone
            && octets
            && let Ok(address) = text.parse::<Ipv4Addr>()
            && !address.is_loopback()
            && !address.is_unspecified()
        {
            spans.push((index, end, ADDRESS));
        }
        index = run_end;
    }
    replace_spans(chars, &spans)
}

/// `aa:bb:cc:dd:ee:ff` or `AA-BB-CC-DD-EE-FF`: the network card's hardware address.
fn hide_mac(chars: &[char]) -> Vec<char> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index + 17 <= chars.len() {
        let candidate = &chars[index..index + 17];
        let separator = candidate[2];
        let is_mac = matches!(separator, ':' | '-')
            && candidate.iter().enumerate().all(|(at, character)| {
                if at % 3 == 2 {
                    *character == separator
                } else {
                    character.is_ascii_hexdigit()
                }
            });
        let alone = (index == 0 || (!is_word(chars[index - 1]) && chars[index - 1] != separator))
            && chars
                .get(index + 17)
                .is_none_or(|next| !is_word(*next) && *next != separator);
        if is_mac && alone {
            spans.push((index, index + 17, ADDRESS));
            index += 17;
        } else {
            index += 1;
        }
    }
    replace_spans(chars, &spans)
}

// ── The user name in a home folder ──

/// `/home/olena/…`, `/Users/olena/…` and `C:\Users\olena\…` become `~/…` and `C:\Users\~\…`.
fn hide_home_folders(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut index = 0;
    while index < chars.len() {
        let rest = lower(&chars[index..chars.len().min(index + 7)]);
        let prefix = if rest.starts_with("/home/") {
            Some(("/home/", '/'))
        } else if rest.starts_with("/users/") {
            Some(("/users/", '/'))
        } else if rest.starts_with("\\users\\") {
            Some(("\\users\\", '\\'))
        } else {
            None
        };
        let Some((prefix, separator)) = prefix else {
            out.push(chars[index]);
            index += 1;
            continue;
        };
        let start = index + prefix.len();
        let end = (start..chars.len())
            .find(|&at| {
                chars[at] == separator
                    || chars[at].is_whitespace()
                    || is_quote(chars[at])
                    || is_mark(chars[at])
            })
            .unwrap_or(chars.len());
        if end == start {
            out.extend_from_slice(&chars[index..start]);
        } else if separator == '/' {
            out.push('~');
        } else {
            out.extend_from_slice(&chars[index..start]);
            out.push('~');
        }
        index = end;
    }
    out
}

// ── The site's domain, when the person asked ──

fn hide_domain(chars: &[char], domain: &str) -> Vec<char> {
    let domain: Vec<char> = domain
        .trim()
        .trim_end_matches('.')
        .to_lowercase()
        .chars()
        .collect();
    if domain.len() < 3 || !domain.contains(&'.') {
        return chars.to_vec();
    }
    let is_label_char = |character: char| character.is_alphanumeric() || character == '-';
    let mut spans = Vec::new();
    let mut index = 0;
    while index + domain.len() <= chars.len() {
        let matches = chars[index..index + domain.len()]
            .iter()
            .zip(&domain)
            .all(|(have, want)| have.to_lowercase().eq(want.to_lowercase()));
        let end = index + domain.len();
        // `www.stream.example.ua` is the site too; `stream.example.ua.example.org` is not.
        let before_ok = index == 0 || !is_label_char(chars[index - 1]);
        let after_ok = match chars.get(end).copied() {
            None => true,
            Some('.') => chars.get(end + 1).is_none_or(|next| !is_label_char(*next)),
            Some(next) => !is_label_char(next),
        };
        if matches && before_ok && after_ok {
            spans.push((index, end, DOMAIN));
            index = end;
        } else {
            index += 1;
        }
    }
    replace_spans(chars, &spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn clean(text: &str) -> String {
        redact(text, &[], &Labels::default()).text
    }

    const S: &str = "[secret removed]";
    const A: &str = "[address removed]";

    #[test]
    fn tokens_in_links_go_and_the_rest_of_the_link_stays() {
        assert_eq!(
            clean("GET https://stream.example.ua/api/v1/push?token=abc123def&lang=uk failed"),
            format!("GET https://stream.example.ua/api/v1/push?token={S}&lang=uk failed")
        );
        assert_eq!(
            clean("redirect to /callback?code=4/0AY0e-g7x&state=xyz"),
            format!("redirect to /callback?code={S}&state=xyz")
        );
        assert_eq!(
            clean("https://api.example.org/x?access_token=Zm9v&refresh_token=YmFy"),
            format!("https://api.example.org/x?access_token={S}&refresh_token={S}")
        );
        assert_eq!(
            clean("postgres://syrnyk:hunter2@db.example.ua/main"),
            format!("postgres://{S}@db.example.ua/main")
        );
    }

    #[test]
    fn authorization_and_cookie_headers_lose_their_values() {
        assert_eq!(
            clean("Authorization: Bearer abc.def.ghi"),
            format!("Authorization: {S}")
        );
        assert_eq!(
            clean("curl -H 'Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.e30.Zm9vYmFy' https://x"), // gitleaks:allow
            format!("curl -H 'Authorization: {S}' https://x")
        );
        assert_eq!(
            clean("  Cookie: syrnyk_session=s3cr3t; theme=dark"),
            format!("  Cookie: {S}")
        );
        assert_eq!(
            clean("Set-Cookie: sid=abc; Path=/; HttpOnly"),
            format!("Set-Cookie: {S}")
        );
        assert_eq!(
            clean("X-Wizard-Token: 1234abcd"),
            format!("X-Wizard-Token: {S}")
        );
        assert_eq!(
            clean("proxy uses Basic dXNlcjpwYXNz"),
            format!("proxy uses Basic {S}")
        );
    }

    #[test]
    fn stream_keys_go_in_every_usual_form() {
        assert_eq!(
            clean("rtmp://a.rtmp.youtube.com/live2/abcd-efgh-ijkl-mnop-qrst"),
            format!("rtmp://a.rtmp.youtube.com/live2/{S}")
        );
        assert_eq!(
            clean("rtmps://live.twitch.tv:443/app/live_123456789_AbCdEf"),
            format!("rtmps://live.twitch.tv:443/app/{S}")
        );
        assert_eq!(
            clean("Stream key: live_12345_xyz"), // gitleaks:allow
            format!("Stream key: {S}")
        );
        assert_eq!(
            clean("Ключ трансляції: мій-ключ 42"),
            format!("Ключ трансляції: {S}")
        );
        assert_eq!(
            clean("Bearer Token (ключ трансляції) live_123456789_AbCdEf0GhIjKlMn1OpQrSt"),
            // The whole key goes, the number in the middle too: in a Twitch key it is the
            // channel's user ID, which names the person.
            format!("Bearer Token (ключ трансляції) {S}")
        );
        // A key without a name in front still looks random.
        assert_eq!(clean("ключ 7f3a9c2e8b1d4f6a0c5e"), format!("ключ {S}"));
    }

    #[test]
    fn named_secrets_in_configs_and_commands_go() {
        assert_eq!(
            clean(r#"{"password": "correct horse", "user": "olena"}"#),
            format!(r#"{{"password": "{S}", "user": "olena"}}"#)
        );
        assert_eq!(
            clean("DYNDNS_TOKEN=abc def"),
            format!("DYNDNS_TOKEN={S} def")
        );
        assert_eq!(clean("api_key = \"k1\""), format!("api_key = \"{S}\""));
        assert_eq!(
            clean("sudo cloudflared tunnel run --token eyJhIjoiNDJ9 --loglevel info"),
            format!("sudo cloudflared tunnel run --token {S} --loglevel info")
        );
        assert_eq!(clean("PrivateKey = aGVsbG8="), format!("PrivateKey = {S}"));
        assert_eq!(clean("Пароль: Сирник2026"), format!("Пароль: {S}"));
        // A cloudflared install command carries the token without any name.
        let command = "sudo cloudflared service install eyJhIjoiYWJjMTIzIiwidCI6IjQ1NiJ9";
        assert_eq!(
            clean(command),
            format!("sudo cloudflared service install {S}")
        );
    }

    #[test]
    fn ordinary_text_stays_as_it_was() {
        for text in [
            "Перевірка: порт 443 відкрито, Caddy 2.10.2 відповідає о 12:30:45.",
            "SyrnykCast 0.0.1; Linux 6.12.8-arch1-1; x86_64",
            "Сервер слухає 127.0.0.1:8080 і [::1]:8080; std::string тут ні до чого.",
            "Запис A домену вказує не туди. Виконайте: sudo pacman -S cloudflared",
            "x86_64-pc-linux-gnu wasm32-unknown-unknown 1920x1080 H264",
            "error code: 404, exit code 1",
            "напишіть @olena у чаті",
            "https://stream.example.ua/check",
        ] {
            assert_eq!(clean(text), text);
        }
    }

    #[test]
    fn ipv4_addresses_go_except_loopback() {
        assert_eq!(
            clean("router 192.168.1.1, public 203.0.113.7."),
            format!("router {A}, public {A}.")
        );
        assert_eq!(
            clean("http://10.0.0.5:8080/x"),
            format!("http://{A}:8080/x")
        );
        assert_eq!(clean("net 172.16.0.0/12"), format!("net {A}/12"));
        assert_eq!(
            clean("bind 0.0.0.0 and 127.0.0.1"),
            "bind 0.0.0.0 and 127.0.0.1"
        );
        // Not addresses: too many parts, a version, a part over 255.
        assert_eq!(
            clean("1.2.3.4.5 v1.2.3 300.1.1.1"),
            "1.2.3.4.5 v1.2.3 300.1.1.1"
        );
    }

    #[test]
    fn ipv6_addresses_go_in_every_spelling() {
        assert_eq!(clean("from 2001:db8::1 ok"), format!("from {A} ok"));
        assert_eq!(
            clean("http://[2001:db8:0:0:1:0:0:1]:8443/"),
            format!("http://[{A}]:8443/")
        );
        assert_eq!(
            clean("link fe80::1ff:fe23:4567:890a%eth0 up"),
            format!("link {A} up")
        );
        assert_eq!(clean("mapped ::ffff:192.0.2.128."), format!("mapped {A}."));
        assert_eq!(clean("loopback ::1 and any ::"), "loopback ::1 and any ::");
    }

    #[test]
    fn emails_mac_addresses_and_home_folders_go() {
        assert_eq!(
            clean("Лист від owner+obs@mail.example.org."),
            "Лист від [e-mail removed]."
        );
        assert_eq!(clean("card 3c:22:fb:01:ab:CD up"), format!("card {A} up"));
        assert_eq!(
            clean("/home/olena/.config/syrnykcast/config.toml"),
            "~/.config/syrnykcast/config.toml"
        );
        assert_eq!(
            clean(r"C:\Users\Olena\AppData\Roaming"),
            r"C:\Users\~\AppData\Roaming"
        );
    }

    #[test]
    fn the_domain_goes_only_when_asked() {
        let text = "https://www.Stream.example.ua/check; stream.example.ua.example.org; notstream.example.ua; stream.example.ua.";
        assert_eq!(clean(text), text);
        let hidden = redact(text, &["stream.example.ua"], &Labels::default());
        assert_eq!(
            hidden.text,
            "https://www.[domain removed]/check; stream.example.ua.example.org; notstream.example.ua; [domain removed]."
        );
        assert_eq!(hidden.removed.domains, 2);
    }

    #[test]
    fn labels_follow_the_interface_and_cannot_smuggle_marks() {
        let labels = Labels {
            secret: "[прибрано: секрет]".to_owned(),
            address: format!("{SECRET}x"),
            email: String::new(),
            domain: "[домен]".to_owned(),
        };
        let result = redact(
            &format!("token=1 at 192.0.2.1 by a@b.ua {DOMAIN}"),
            &[],
            &labels,
        );
        assert_eq!(
            result.text,
            "token=[прибрано: секрет] at x by [e-mail removed] "
        );
        assert_eq!(
            result.removed,
            Removed {
                secrets: 1,
                addresses: 1,
                emails: 1,
                domains: 0
            }
        );
    }

    #[test]
    fn a_long_text_is_cut() {
        let text = "a ".repeat(TEXT_LIMIT);
        assert_eq!(clean(&text).chars().count(), TEXT_LIMIT);
    }

    proptest! {
        #[test]
        fn no_public_ipv4_address_survives(a in 1u8..=223, b: u8, c: u8, d: u8, before in "[ a-zа-я:=(\\[/]{0,3}", after in "[ a-zа-я:.,)\\]/]{0,3}") {
            prop_assume!(a != 127);
            let address = format!("{a}.{b}.{c}.{d}");
            let before = if before.ends_with(|character: char| character.is_alphanumeric()) { format!("{before} ") } else { before };
            let after = if after.starts_with(|character: char| character.is_alphanumeric()) { format!(" {after}") } else { after };
            let text = format!("{before}{address}{after}");
            prop_assert!(!clean(&text).contains(&address), "{text:?}");
        }

        #[test]
        fn no_named_token_survives(name in "(token|api_key|password|stream_key|secret)", value in "[A-Za-z0-9]{6,30}") {
            for text in [format!("{name}={value}"), format!("{name}: {value}"), format!("\"{name}\": \"{value}\""), format!("x?{name}={value}&y=1")] {
                prop_assert!(!clean(&text).contains(&value), "{text:?}");
            }
        }
    }
}
