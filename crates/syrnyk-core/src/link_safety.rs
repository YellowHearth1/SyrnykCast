//! Suspicious links in chat (В-712): addresses that pretend to be a well-known site, hide where
//! they lead, or would run code instead of opening a page.
//!
//! Everything is decided here, from the address alone. Nothing is looked up on the internet and
//! nothing leaves the server: the list of well-known sites and the list of link shorteners are
//! part of the program, and the site's owner adds their own «Дозволені» and «Заблоковані»
//! domains on top of them. Sites on the project's list of blocked sites
//! ([`crate::blocked_sites`], В-736) are blocked whatever the owner's lists say.
//!
//! The browser makes a link clickable only from what the server says about it, so the rules for
//! finding links here mirror `richNodes` in `web/assets/chat.js`.

use crate::blocked_sites::BlockedSites;
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

/// Most links checked in one message; the rest stay plain text.
pub const MAX_LINKS: usize = 20;
/// Longest address checked; a longer one stays plain text.
pub const MAX_URL_CHARS: usize = 2_000;
/// Most domains in one of the owner's lists.
pub const MAX_LIST_DOMAINS: usize = 500;

/// Schemes that run code or open local files instead of a web page.
const DANGEROUS_SCHEMES: [&str; 4] = ["javascript", "data", "file", "vbscript"];

/// Sites people know by name, so an address that imitates one of them is noticed. Popular
/// social networks, games, payment services, Ukrainian banks and services. A site is listed for
/// how often it is imitated, not as a recommendation.
pub const KNOWN_DOMAINS: &[&str] = &[
    // Video, chats and social networks.
    "youtube.com",
    "youtu.be",
    "twitch.tv",
    "discord.com",
    "discord.gg",
    "discordapp.com",
    "reddit.com",
    "redd.it",
    "facebook.com",
    "instagram.com",
    "whatsapp.com",
    "twitter.com",
    "x.com",
    "tiktok.com",
    "linkedin.com",
    "bsky.app",
    "mastodon.social",
    "signal.org",
    "element.io",
    "github.com",
    "gitlab.com",
    "wikipedia.org",
    "wikimedia.org",
    "google.com",
    "apple.com",
    "icloud.com",
    "microsoft.com",
    "live.com",
    "outlook.com",
    "proton.me",
    "protonmail.com",
    "netflix.com",
    "spotify.com",
    "amazon.com",
    "ebay.com",
    "patreon.com",
    "ko-fi.com",
    // Games.
    "steampowered.com",
    "steamcommunity.com",
    "epicgames.com",
    "gog.com",
    "battle.net",
    "roblox.com",
    "minecraft.net",
    "playstation.com",
    "xbox.com",
    "nintendo.com",
    "ubisoft.com",
    "ea.com",
    // Payments and exchanges.
    "paypal.com",
    "wise.com",
    "revolut.com",
    "payoneer.com",
    "stripe.com",
    "binance.com",
    "coinbase.com",
    "kraken.com",
    "liqpay.ua",
    "portmone.com.ua",
    "donatello.to",
    // Ukrainian banks and services.
    "monobank.ua",
    "privatbank.ua",
    "privat24.ua",
    "oschadbank.ua",
    "raiffeisen.ua",
    "pumb.ua",
    "ukrsibbank.com",
    "abank.com.ua",
    "sensebank.com.ua",
    "izibank.com.ua",
    "otpbank.com.ua",
    "ukrgasbank.com",
    "creditagricole.ua",
    "diia.gov.ua",
    "novaposhta.ua",
    "ukrposhta.ua",
    "rozetka.com.ua",
    "olx.ua",
    "prom.ua",
];

/// Services that hide the real address behind a short one.
pub const SHORTENERS: &[&str] = &[
    "bit.ly",
    "bitly.com",
    "tinyurl.com",
    "t.co",
    "goo.gl",
    "ow.ly",
    "is.gd",
    "v.gd",
    "x.gd",
    "cutt.ly",
    "rebrand.ly",
    "shorturl.at",
    "tiny.cc",
    "rb.gy",
    "bit.do",
    "buff.ly",
    "t.ly",
    "s.id",
    "shorte.st",
    "adf.ly",
    "lnkd.in",
    "qr.ae",
    "tr.im",
    "short.io",
    "bl.ink",
    "soo.gd",
    "clck.ru",
];

/// Two-part endings under which a name is registered, as in `bank.com.ua`.
const SECOND_LEVEL: &[&str] = &[
    "com.ua", "org.ua", "net.ua", "in.ua", "gov.ua", "kiev.ua", "kyiv.ua", "co.uk", "org.uk",
    "com.pl", "com.br", "co.jp", "com.au", "com.tr",
];

/// What the site does with a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The owner trusts this domain: the link opens directly.
    Allowed,
    /// An ordinary outside link: it opens through the page «Ви переходите на …».
    Outside,
    /// Not clickable; viewers see the real domain and why, staff get a queue entry.
    Suspicious,
    /// The owner blocked this domain: not clickable.
    Blocked,
}

/// Why a link looks suspicious.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Concern {
    /// The domain differs from a well-known one by a letter or two, or by look-alike letters.
    LooksLike {
        /// The well-known domain it imitates.
        domain: String,
    },
    /// One name mixes letters of different alphabets, such as Latin and Cyrillic.
    MixedScripts,
    /// The domain is written in punycode (`xn--`), which can hide look-alike letters.
    Punycode,
    /// An IP address instead of a domain.
    IpAddress,
    /// A name and password before the domain, which hides where the link leads.
    Credentials,
    /// The address is written so that the real domain is hard to see.
    Disguised,
    /// A scheme that runs code or opens files instead of a web page.
    Scheme {
        /// The scheme, lowercase.
        scheme: String,
    },
    /// A link shortener hides the real address.
    Shortener,
    /// The owner blocked this domain.
    Blocked,
    /// The site is on the list of blocked sites that comes with the program (В-736).
    Listed {
        /// The public reason in Ukrainian.
        reason_uk: String,
        /// The public reason in English.
        reason_en: String,
    },
}

impl Concern {
    /// Whether the owner's «Дозволені» list may override this concern. A trusted domain still
    /// must not carry a password, a hidden host or a script.
    const fn soft(&self) -> bool {
        matches!(
            self,
            Self::LooksLike { .. }
                | Self::MixedScripts
                | Self::Punycode
                | Self::IpAddress
                | Self::Shortener
        )
    }
}

/// What the site found about one link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkCheck {
    /// The link exactly as written in the message.
    pub url: String,
    /// The real domain or address the link leads to, lowercase; empty for a script.
    pub host: String,
    /// What the site does with it.
    pub verdict: Verdict,
    /// Why, when it is not an ordinary link.
    pub concerns: Vec<Concern>,
}

/// The owner's own lists of domains. A domain covers its subdomains.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainLists {
    /// Domains whose links open directly, without the warning page.
    #[serde(default)]
    pub allowed: Vec<String>,
    /// Domains whose links are never clickable.
    #[serde(default)]
    pub blocked: Vec<String>,
}

impl DomainLists {
    /// The lists with every entry turned into a bare lowercase domain.
    ///
    /// # Errors
    /// Returns a message for the owner naming the entry that is not a domain, a domain that is
    /// in both lists, or a list that is too long.
    pub fn cleaned(&self) -> Result<Self, String> {
        let clean = |list: &[String]| -> Result<Vec<String>, String> {
            let mut out: Vec<String> = Vec::new();
            for entry in list.iter().filter(|entry| !entry.trim().is_empty()) {
                let domain = normalize_domain(entry)
                    .ok_or_else(|| format!("«{}» не схоже на домен.", entry.trim()))?;
                if !out.contains(&domain) {
                    out.push(domain);
                }
            }
            if out.len() > MAX_LIST_DOMAINS {
                return Err(format!(
                    "У списку може бути щонайбільше {MAX_LIST_DOMAINS} доменів."
                ));
            }
            Ok(out)
        };
        let lists = Self {
            allowed: clean(&self.allowed)?,
            blocked: clean(&self.blocked)?,
        };
        if let Some(both) = lists
            .allowed
            .iter()
            .find(|domain| lists.blocked.contains(domain))
        {
            return Err(format!("Домен {both} є в обох списках."));
        }
        Ok(lists)
    }
}

/// A domain as the owner may type it (`https://Example.com/a`, `*.example.com`) made bare.
#[must_use]
pub fn normalize_domain(input: &str) -> Option<String> {
    let mut text = input.trim().to_lowercase();
    if let Some((_, rest)) = text.split_once("://") {
        text = rest.to_owned();
    }
    let host = text
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim_start_matches("*.")
        .trim_matches('.');
    let valid = (3..=253).contains(&host.len())
        && host.contains('.')
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        });
    valid.then(|| host.to_owned())
}

/// Every link a message carries, in order: web addresses as the chat finds them, and words that
/// start with a dangerous scheme.
#[must_use]
pub fn find_links(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut at = 0;
    while at < text.len() && links.len() < MAX_LINKS {
        let rest = &text[at..];
        let Some(start) = rest
            .find("http://")
            .into_iter()
            .chain(rest.find("https://"))
            .min()
        else {
            break;
        };
        let tail = &rest[start..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .unwrap_or(tail.len());
        let link = tail[..end].trim_end_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '»' | '"' | '\''
            )
        });
        if link.contains("://")
            && link
                .split("://")
                .nth(1)
                .is_some_and(|rest| !rest.is_empty())
        {
            links.push(link.to_owned());
        }
        at += start + end.max(1);
    }
    for word in text.split_whitespace() {
        if links.len() >= MAX_LINKS {
            break;
        }
        let lower = word.to_lowercase();
        if DANGEROUS_SCHEMES
            .iter()
            .any(|scheme| lower.starts_with(scheme) && lower[scheme.len()..].starts_with(':'))
        {
            links.push(word.to_owned());
        }
    }
    links.retain(|link| link.chars().count() <= MAX_URL_CHARS);
    links
}

/// Whether a host is the domain or one of its subdomains.
pub(crate) fn under(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|start| start.ends_with('.'))
}

/// Checks one link against the built-in lists and the owner's. `own_host` is the site's own
/// domain, which is always trusted.
#[must_use]
pub fn check(url: &str, lists: &DomainLists, own_host: &str) -> LinkCheck {
    check_with(url, lists, own_host, BlockedSites::built_in())
}

/// [`check`] with another list of blocked sites in place of the built-in one; tests use it.
#[must_use]
pub fn check_with(
    url: &str,
    lists: &DomainLists,
    own_host: &str,
    sites: &BlockedSites,
) -> LinkCheck {
    let mut concerns = Vec::new();
    let scheme = url
        .split_once(':')
        .map(|(scheme, _)| scheme.to_lowercase())
        .unwrap_or_default();
    if scheme != "http" && scheme != "https" {
        return LinkCheck {
            url: url.to_owned(),
            host: String::new(),
            verdict: Verdict::Suspicious,
            concerns: vec![Concern::Scheme { scheme }],
        };
    }
    let after = url.split_once("://").map_or("", |(_, rest)| rest);
    // Browsers read a backslash as a slash in web addresses, so it ends the host too.
    let authority = after
        .split(['/', '?', '#', '\\'])
        .next()
        .unwrap_or_default();
    if after[authority.len()..].starts_with('\\') {
        concerns.push(Concern::Disguised);
    }
    let host_port = match authority.rsplit_once('@') {
        Some((_, host)) => {
            concerns.push(Concern::Credentials);
            host
        }
        None => authority,
    };
    let host = host_without_port(host_port)
        .trim_end_matches('.')
        .to_lowercase();
    if host.is_empty() || host.contains('%') {
        concerns.push(Concern::Disguised);
    }
    if is_ip_address(&host) {
        concerns.push(Concern::IpAddress);
    }
    if host.split('.').any(|label| label.starts_with("xn--")) {
        concerns.push(Concern::Punycode);
    }
    if host.split('.').any(mixes_scripts) {
        concerns.push(Concern::MixedScripts);
    }
    if SHORTENERS.iter().any(|domain| under(&host, domain)) {
        concerns.push(Concern::Shortener);
    }
    if let Some(domain) = imitated(&host) {
        concerns.push(Concern::LooksLike {
            domain: domain.to_owned(),
        });
    }
    let own = !own_host.is_empty() && under(&host, &own_host.to_lowercase());
    // The site's own domain is never «another site», whatever the project's list says.
    let listed = if own { None } else { sites.for_host(&host) };
    let blocked = lists.blocked.iter().any(|domain| under(&host, domain));
    let allowed = own || lists.allowed.iter().any(|domain| under(&host, domain));
    if allowed {
        concerns.retain(|concern| !concern.soft());
    }
    if let Some(site) = listed {
        concerns.insert(
            0,
            Concern::Listed {
                reason_uk: site.reason_uk.clone(),
                reason_en: site.reason_en.clone(),
            },
        );
    }
    let verdict = if blocked || listed.is_some() {
        if blocked {
            concerns.insert(0, Concern::Blocked);
        }
        Verdict::Blocked
    } else if !concerns.is_empty() {
        Verdict::Suspicious
    } else if allowed {
        Verdict::Allowed
    } else {
        Verdict::Outside
    };
    LinkCheck {
        url: url.to_owned(),
        host,
        verdict,
        concerns,
    }
}

/// The host of an address such as `https://user@chat.spam.example:8443/x`, lowercase, without
/// the port; empty when there is none.
pub(crate) fn host_of(address: &str) -> String {
    let after = address.split_once("://").map_or(address, |(_, rest)| rest);
    let authority = after
        .split(['/', '?', '#', '\\'])
        .next()
        .unwrap_or_default();
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    host_without_port(host_port)
        .trim_end_matches('.')
        .to_lowercase()
}

fn host_without_port(host_port: &str) -> &str {
    if host_port.starts_with('[') {
        return host_port
            .find(']')
            .map_or(host_port, |end| &host_port[..=end]);
    }
    match host_port.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => host_port,
    }
}

/// An IPv4 or IPv6 address, including the forms browsers also accept: one big number, hex parts.
fn is_ip_address(host: &str) -> bool {
    if host.starts_with('[') || host.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    !host.is_empty()
        && host.split('.').all(|part| {
            let hex = part.strip_prefix("0x").unwrap_or(part);
            !part.is_empty()
                && (part.chars().all(|c| c.is_ascii_digit())
                    || (part.starts_with("0x") && hex.chars().all(|c| c.is_ascii_hexdigit())))
        })
}

/// The alphabet a letter belongs to, for the scripts people mix up most.
fn script(c: char) -> Option<u8> {
    match c {
        'a'..='z' | 'A'..='Z' => Some(0),
        '\u{0400}'..='\u{052F}' => Some(1),
        '\u{0370}'..='\u{03FF}' => Some(2),
        '\u{0250}'..='\u{02AF}' | '\u{1D00}'..='\u{1DBF}' => Some(3),
        _ if c.is_alphabetic() && !c.is_ascii() => Some(4),
        _ => None,
    }
}

fn mixes_scripts(label: &str) -> bool {
    let mut seen = None;
    label.chars().filter_map(script).any(|found| {
        let mixed = seen.is_some_and(|first| first != found);
        seen.get_or_insert(found);
        mixed
    })
}

/// The label as plain Latin letters: look-alike Cyrillic and Greek letters, digits that pass for
/// letters, `rn` for `m`, `vv` for `w`; hyphens dropped.
fn skeleton(label: &str) -> String {
    let mapped: String = label
        .chars()
        .filter(|&c| c != '-')
        .map(|c| match c {
            'а' | 'α' => 'a',
            'в' | 'β' => 'b',
            'с' | 'ϲ' => 'c',
            'ԁ' => 'd',
            'е' | 'ε' | 'ё' | '3' => 'e',
            'һ' => 'h',
            'і' | 'ї' | 'ι' | '1' | '!' | '|' => 'i',
            'ј' => 'j',
            'к' | 'κ' => 'k',
            'ӏ' => 'l',
            'м' => 'm',
            'п' | 'η' => 'n',
            'о' | 'ο' | 'σ' | '0' => 'o',
            'р' | 'ρ' => 'p',
            'ԛ' => 'q',
            'ѕ' | '5' => 's',
            'т' | 'τ' | '7' => 't',
            'и' | 'υ' => 'u',
            'ѵ' | 'ν' => 'v',
            'ԝ' | 'ѡ' => 'w',
            'х' | 'χ' => 'x',
            'у' | 'γ' => 'y',
            'ʐ' => 'z',
            other => other,
        })
        .collect();
    mapped.replace("rn", "m").replace("vv", "w")
}

/// The name part of a host and its ending: `login.paypal.com` → (`paypal`, `com`).
fn registered_name(host: &str) -> Option<(&str, &str)> {
    let suffix_parts = if SECOND_LEVEL.iter().any(|ending| under(host, ending)) {
        2
    } else {
        1
    };
    let mut labels = host.rsplitn(suffix_parts + 2, '.');
    let mut ending = Vec::new();
    for _ in 0..suffix_parts {
        ending.push(labels.next()?);
    }
    let name = labels.next()?;
    let suffix_len = ending.iter().map(|part| part.len() + 1).sum::<usize>() - 1;
    Some((name, &host[host.len() - suffix_len..]))
}

/// The well-known domain this host imitates, if any.
///
/// The same name under another ending (`google.com.ua`, `github.io`) is usually the site itself,
/// so it counts only when look-alike letters were used. A well-known name as a word of a foreign
/// domain (`paypal-login.com`, `steamcommunity.com.gift.example`) and a name one or two letters
/// away from a well-known one (`redditt.com`) count always.
fn imitated(host: &str) -> Option<&'static str> {
    if host.is_empty() || KNOWN_DOMAINS.iter().any(|domain| under(host, domain)) {
        return None;
    }
    let (raw_name, ending) = registered_name(host)?;
    let name = skeleton(raw_name);
    let disguised = name != raw_name;
    let subdomains = &host[..host.len() - raw_name.len() - ending.len() - 1];
    let mut words: Vec<String> = subdomains
        .split(['.', '-'])
        .filter(|word| word.chars().count() >= 4)
        .map(skeleton)
        .collect();
    if raw_name.contains('-') {
        words.extend(raw_name.split('-').map(skeleton));
    }
    KNOWN_DOMAINS.iter().copied().find(|known| {
        let Some((known_name, _)) = registered_name(known) else {
            return false;
        };
        let length = known_name.chars().count();
        if name == known_name {
            return disguised && length >= 3;
        }
        if length >= 5 && words.iter().any(|word| word == known_name) {
            return true;
        }
        let allowed = match length {
            0..=4 => 0,
            5..=7 => 1,
            _ => 2,
        };
        allowed > 0 && (1..=allowed).contains(&edit_distance(&name, known_name))
    })
}

/// Letters to insert, delete, replace or swap with a neighbour to turn one word into the other.
fn edit_distance(left: &str, right: &str) -> usize {
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    if a.len().abs_diff(b.len()) > 2 {
        return 3;
    }
    let width = b.len() + 1;
    let mut table = vec![0usize; (a.len() + 1) * width];
    for (i, row) in table.chunks_mut(width).enumerate() {
        row[0] = i;
    }
    for (j, cell) in table.iter_mut().enumerate().take(width) {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (table[(i - 1) * width + j] + 1)
                .min(table[i * width + j - 1] + 1)
                .min(table[(i - 1) * width + j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(table[(i - 2) * width + j - 2] + 1);
            }
            table[i * width + j] = best;
        }
    }
    table[a.len() * width + b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(url: &str) -> (Verdict, Vec<Concern>) {
        let found = check(url, &DomainLists::default(), "stream.example.ua");
        (found.verdict, found.concerns)
    }

    fn looks_like(url: &str) -> Option<String> {
        verdict(url)
            .1
            .into_iter()
            .find_map(|concern| match concern {
                Concern::LooksLike { domain } => Some(domain),
                _ => None,
            })
    }

    #[test]
    fn look_alike_domains_are_noticed() {
        assert_eq!(
            looks_like("https://redditt.com/r/ukraine"),
            Some("reddit.com".into())
        );
        assert_eq!(
            looks_like("https://www.twltch.tv/"),
            Some("twitch.tv".into())
        );
        assert_eq!(
            looks_like("https://dlscord.gg/abc"),
            Some("discord.com".into())
        );
        assert_eq!(
            looks_like("https://stearncommunity.com/gift"),
            Some("steamcommunity.com".into())
        );
        assert_eq!(
            looks_like("https://steamcomunity.com"),
            Some("steamcommunity.com".into())
        );
        assert_eq!(
            looks_like("https://paypa1.com/login"),
            Some("paypal.com".into())
        );
        assert_eq!(looks_like("https://раураl.com"), Some("paypal.com".into()));
        assert_eq!(
            looks_like("https://paypal-login.com"),
            Some("paypal.com".into())
        );
        assert_eq!(
            looks_like("https://steamcommunity.com.gift-free.example/"),
            Some("steamcommunity.com".into())
        );
        assert_eq!(
            looks_like("https://privatbаnk.ua"),
            Some("privatbank.ua".into())
        );
        assert_eq!(
            looks_like("https://monobаnk.com.ua"),
            Some("monobank.ua".into())
        );
        assert_eq!(verdict("https://redditt.com").0, Verdict::Suspicious);
    }

    #[test]
    fn real_sites_and_ordinary_domains_are_not_flagged() {
        for url in [
            "https://www.reddit.com/r/ukraine",
            "https://old.reddit.com",
            "https://redd.it/abc",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=1",
            "https://clips.twitch.tv/abc",
            "https://discord.gg/abc",
            "https://store.steampowered.com/app/1",
            "https://send.monobank.ua/jar/abc",
            "https://next.privat24.ua",
            "https://uk.wikipedia.org/wiki/Сирник",
            "https://stream.example.ua/other",
            "https://streamer.example.org",
            "https://github.blog/news",
            "https://example.org/paypal",
            "http://example.com:8080/a?b=c",
            "https://ukr.net",
            "https://gitea.io",
            "https://pravda.com.ua/news",
            "https://www.google.com.ua",
            "https://user.github.io/page",
            "https://mastodon.online/@someone",
            "https://wikimedia.org",
        ] {
            let (found, concerns) = verdict(url);
            assert!(
                matches!(found, Verdict::Outside | Verdict::Allowed),
                "{url}: {found:?} {concerns:?}"
            );
        }
        assert_eq!(
            verdict("https://stream.example.ua/chat").0,
            Verdict::Allowed
        );
    }

    #[test]
    fn mixed_alphabets_and_punycode_are_noticed() {
        // Cyrillic «а» inside a Latin name.
        let (found, concerns) = verdict("https://pаypal.com");
        assert_eq!(found, Verdict::Suspicious);
        assert!(concerns.contains(&Concern::MixedScripts));
        assert!(
            verdict("https://xn--pypal-4ve.com")
                .1
                .contains(&Concern::Punycode)
        );
        // A wholly Cyrillic domain is an ordinary domain.
        assert_eq!(verdict("https://сирник.укр").0, Verdict::Outside);
    }

    #[test]
    fn addresses_that_hide_the_host_are_suspicious() {
        for url in [
            "http://192.0.2.10/login",
            "http://3221226010/login",
            "http://0xC0.0x00.0x02.0x0A/",
            "http://[2001:db8::1]/",
        ] {
            assert!(verdict(url).1.contains(&Concern::IpAddress), "{url}");
        }
        let (found, concerns) = verdict("https://www.twitch.tv@192.0.2.10/");
        assert_eq!(found, Verdict::Suspicious);
        assert!(concerns.contains(&Concern::Credentials));
        assert!(
            verdict("https://user:secret@example.org/") // gitleaks:allow
                .1
                .contains(&Concern::Credentials)
        );
        assert!(
            verdict("https://evil.example\\@twitch.tv/")
                .1
                .contains(&Concern::Disguised)
        );
        assert_eq!(
            check(
                "https://evil.example\\@twitch.tv/",
                &DomainLists::default(),
                ""
            )
            .host,
            "evil.example"
        );
    }

    #[test]
    fn dangerous_schemes_are_found_and_never_clickable() {
        let text =
            "дивись javascript:alert(1) і DATA:text/html,<b>x</b> та file:///etc/passwd vbscript:x";
        let links = find_links(text);
        assert_eq!(links.len(), 4, "{links:?}");
        for link in links {
            let found = check(&link, &DomainLists::default(), "");
            assert_eq!(found.verdict, Verdict::Suspicious);
            assert!(matches!(found.concerns[0], Concern::Scheme { .. }));
        }
        // A word that merely contains a colon is not a link.
        assert!(find_links("database: готово, datahub:x").is_empty());
    }

    #[test]
    fn shorteners_are_suspicious_unless_the_owner_trusts_them() {
        assert!(
            verdict("https://bit.ly/3abc")
                .1
                .contains(&Concern::Shortener)
        );
        assert!(verdict("https://t.co/abc").1.contains(&Concern::Shortener));
        let lists = DomainLists {
            allowed: vec!["bit.ly".into()],
            blocked: Vec::new(),
        };
        assert_eq!(
            check("https://bit.ly/3abc", &lists, "").verdict,
            Verdict::Allowed
        );
    }

    #[test]
    fn the_owners_lists_decide_but_never_allow_a_hidden_host() {
        let lists = DomainLists {
            allowed: vec!["example.org".into()],
            blocked: vec!["bad.example".into()],
        }
        .cleaned()
        .unwrap();
        assert_eq!(
            check("https://a.example.org/x", &lists, "").verdict,
            Verdict::Allowed
        );
        assert_eq!(
            check("https://www.bad.example/x", &lists, "").verdict,
            Verdict::Blocked
        );
        assert_eq!(
            check("https://notbad.example/x", &lists, "").verdict,
            Verdict::Outside
        );
        assert_eq!(
            check("https://user@example.org/x", &lists, "").verdict,
            Verdict::Suspicious
        );
    }

    #[test]
    fn owner_entries_are_cleaned_and_checked() {
        let lists = DomainLists {
            allowed: vec![
                " https://Example.ORG/path ".into(),
                "*.example.org".into(),
                String::new(),
            ],
            blocked: vec!["bad.example.".into()],
        }
        .cleaned()
        .unwrap();
        assert_eq!(lists.allowed, vec!["example.org".to_owned()]);
        assert_eq!(lists.blocked, vec!["bad.example".to_owned()]);
        let wrong = DomainLists {
            allowed: vec!["not a domain".into()],
            blocked: Vec::new(),
        };
        assert!(wrong.cleaned().unwrap_err().contains("not a domain"));
        let both = DomainLists {
            allowed: vec!["example.org".into()],
            blocked: vec!["example.org".into()],
        };
        assert!(both.cleaned().is_err());
    }

    #[test]
    fn links_are_found_like_the_chat_finds_them() {
        assert_eq!(
            find_links("дивись (https://uk.wikipedia.org/wiki/Сирник), а ще:https://x.example!"),
            vec![
                "https://uk.wikipedia.org/wiki/Сирник".to_owned(),
                "https://x.example".to_owned()
            ]
        );
        assert_eq!(
            find_links("<https://a.example/\"b>"),
            vec!["https://a.example/".to_owned()]
        );
        assert!(find_links("https:// і http://").is_empty());
        let many = "https://a.example ".repeat(40);
        assert_eq!(find_links(&many).len(), MAX_LINKS);
    }

    #[test]
    fn edit_distance_counts_swaps_as_one() {
        assert_eq!(edit_distance("reddit", "redditt"), 1);
        assert_eq!(edit_distance("twitch", "tiwtch"), 1);
        assert_eq!(edit_distance("paypal", "paypal"), 0);
        assert!(edit_distance("paypal", "github") > 2);
    }

    #[test]
    fn a_listed_site_is_blocked_even_when_the_owner_allows_it() {
        let sites = BlockedSites::parse(
            "[[site]]\ndomain = \"spam.example\"\nadded = \"2026-12-12\"\n\
             reason_uk = \"Бот засипає чати посиланнями.\"\nreason_en = \"A bot floods chats with links.\"\n",
        )
        .unwrap();
        let lists = DomainLists {
            allowed: vec!["spam.example".into()],
            blocked: Vec::new(),
        };
        let found = check_with(
            "https://live.spam.example/join",
            &lists,
            "stream.example.ua",
            &sites,
        );
        assert_eq!(found.verdict, Verdict::Blocked);
        assert_eq!(
            found.concerns,
            vec![Concern::Listed {
                reason_uk: "Бот засипає чати посиланнями.".into(),
                reason_en: "A bot floods chats with links.".into(),
            }]
        );
        let both = DomainLists {
            allowed: Vec::new(),
            blocked: vec!["spam.example".into()],
        };
        let found = check_with("https://spam.example", &both, "stream.example.ua", &sites);
        assert_eq!(found.concerns.len(), 2);
        assert_eq!(found.concerns[0], Concern::Blocked);
        // The site's own domain and other domains are not touched by the list.
        let own = check_with(
            "https://spam.example/x",
            &DomainLists::default(),
            "spam.example",
            &sites,
        );
        assert_eq!(own.verdict, Verdict::Allowed);
        let other = check_with(
            "https://notspam.example",
            &DomainLists::default(),
            "stream.example.ua",
            &sites,
        );
        assert_eq!(other.verdict, Verdict::Outside);
        assert_eq!(
            host_of("HTTPS://a:b@Chat.Spam.Example.:8443/x?y"),
            "chat.spam.example"
        );
    }
}
