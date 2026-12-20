//! The list of blocked SyrnykCast sites that the project keeps in its repository (В-736).
//!
//! The list is `data/blocked-sites.toml` of this crate, built into the program, so it changes
//! only with a new version and no site downloads anything. A listed site is matched by its domain
//! (subdomains included) and, where a protocol carries the site's public key, by that key, so a
//! new domain name does not get a listed site back in. There is no setting to show a listed site:
//! only a fork that removes the entry sees it again. The format is described in
//! `docs/BLOCKED-SITES.md`.

use crate::link_safety::{host_of, normalize_domain, under};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// The list as the repository ships it.
const BUILT_IN: &str = include_str!("../data/blocked-sites.toml");
/// Longest public reason, in characters.
pub const MAX_REASON_CHARS: usize = 200;
/// Length of a public key in hex: 32 bytes, as in the shared streamer list (BIP-340).
const KEY_HEX_LEN: usize = 64;

/// One blocked site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockedSite {
    /// The site's domain, lowercase; its subdomains are blocked too. Empty when only the key is
    /// known.
    #[serde(default)]
    pub domain: String,
    /// The site's public key from the shared streamer list, lowercase hex; empty when unknown.
    #[serde(default)]
    pub key: String,
    /// When the entry was added, `YYYY-MM-DD`.
    pub added: String,
    /// The public reason in Ukrainian.
    pub reason_uk: String,
    /// The public reason in English.
    pub reason_en: String,
}

impl BlockedSite {
    /// The reason in the page's language.
    #[must_use]
    pub fn reason(&self, english: bool) -> &str {
        if english {
            &self.reason_en
        } else {
            &self.reason_uk
        }
    }
}

/// Why a list could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BlockedSitesError {
    /// The file is not valid TOML or has unknown fields.
    #[error("the list is not valid: {0}")]
    Format(String),
    /// One entry breaks a rule; `entry` counts from 1.
    #[error("entry {entry}: {problem}")]
    Entry {
        /// Which entry, from 1.
        entry: usize,
        /// What is wrong with it.
        problem: &'static str,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    site: Vec<BlockedSite>,
}

/// The whole list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockedSites {
    sites: Vec<BlockedSite>,
}

fn valid_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return false;
    };
    let number = |part: &str, len: usize| {
        (part.len() == len && part.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
    };
    matches!(
        (number(year, 4), number(month, 2), number(day, 2)),
        (Some(2026..), Some(1..=12), Some(1..=31))
    )
}

fn valid_reason(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= MAX_REASON_CHARS
        && !trimmed.chars().any(char::is_control)
}

fn checked(mut site: BlockedSite, entry: usize) -> Result<BlockedSite, BlockedSitesError> {
    let fail = |problem| BlockedSitesError::Entry { entry, problem };
    if site.domain.is_empty() && site.key.is_empty() {
        return Err(fail("needs a domain, a key or both"));
    }
    if !site.domain.is_empty() {
        match normalize_domain(&site.domain) {
            Some(domain) if domain == site.domain.trim().to_lowercase() => site.domain = domain,
            _ => {
                return Err(fail(
                    "the domain is not a plain domain name such as spam.example",
                ));
            }
        }
    }
    site.key = site.key.trim().to_lowercase();
    if !site.key.is_empty()
        && !(site.key.len() == KEY_HEX_LEN && site.key.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err(fail("the key must be 64 hex characters"));
    }
    if !valid_date(&site.added) {
        return Err(fail("the date must look like 2026-12-12"));
    }
    if !valid_reason(&site.reason_uk) || !valid_reason(&site.reason_en) {
        return Err(fail("both reasons must be one line of 1 to 200 characters"));
    }
    site.reason_uk = site.reason_uk.trim().to_owned();
    site.reason_en = site.reason_en.trim().to_owned();
    Ok(site)
}

impl BlockedSites {
    /// Reads a list in the repository's format and checks every entry.
    ///
    /// # Errors
    /// Fails on invalid TOML, an unknown field or an entry that breaks a rule.
    pub fn parse(text: &str) -> Result<Self, BlockedSitesError> {
        let file: File =
            toml::from_str(text).map_err(|error| BlockedSitesError::Format(error.to_string()))?;
        let sites = file
            .site
            .into_iter()
            .enumerate()
            .map(|(index, site)| checked(site, index + 1))
            .collect::<Result<_, _>>()?;
        Ok(Self { sites })
    }

    /// The list this version of the program carries. A broken file gives an empty list; a test
    /// keeps the shipped file valid.
    #[must_use]
    pub fn built_in() -> &'static Self {
        static LIST: OnceLock<BlockedSites> = OnceLock::new();
        LIST.get_or_init(|| Self::parse(BUILT_IN).unwrap_or_default())
    }

    /// Every entry, in the file's order.
    #[must_use]
    pub fn sites(&self) -> &[BlockedSite] {
        &self.sites
    }

    /// How many sites are listed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sites.len()
    }

    /// Whether nothing is listed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    /// The entry that covers a host such as `chat.spam.example`.
    #[must_use]
    pub fn for_host(&self, host: &str) -> Option<&BlockedSite> {
        let host = host.trim().trim_end_matches('.').to_lowercase();
        if host.is_empty() {
            return None;
        }
        self.sites
            .iter()
            .find(|site| !site.domain.is_empty() && under(&host, &site.domain))
    }

    /// The entry with this public key.
    #[must_use]
    pub fn for_key(&self, key: &str) -> Option<&BlockedSite> {
        let key = key.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        self.sites.iter().find(|site| site.key == key)
    }

    /// The entry that covers a site, by its address (`https://spam.example`) or its key, if
    /// either is listed. `key` may be empty.
    #[must_use]
    pub fn for_site(&self, address: &str, key: &str) -> Option<&BlockedSite> {
        self.for_key(key)
            .or_else(|| self.for_host(&host_of(address)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A made-up key for the tests. gitleaks:allow
    const KEY: &str = "7e7e9c42a91bfef19fa929e5fda1b72e0ebc1a4c1141673e2794234d86addf4e";

    fn example() -> BlockedSites {
        BlockedSites::parse(&format!(
            "[[site]]\ndomain = \"Spam.Example\"\nadded = \"2026-12-12\"\n\
             reason_uk = \"Бот засипає чати посиланнями.\"\nreason_en = \"A bot floods chats with links.\"\n\
             [[site]]\nkey = \"{}\"\nadded = \"2026-12-13\"\n\
             reason_uk = \"Те саме з іншого домену.\"\nreason_en = \"The same from another domain.\"\n",
            KEY.to_uppercase()
        ))
        .unwrap()
    }

    #[test]
    fn the_shipped_list_is_valid() {
        let parsed = BlockedSites::parse(BUILT_IN);
        assert!(parsed.is_ok(), "{parsed:?}");
        assert_eq!(BlockedSites::built_in().len(), parsed.unwrap().len());
    }

    #[test]
    fn sites_are_found_by_domain_subdomain_and_key() {
        let list = example();
        assert_eq!(list.len(), 2);
        assert_eq!(list.sites()[0].domain, "spam.example");
        assert_eq!(list.sites()[1].key, KEY);
        assert!(list.for_host("spam.example").is_some());
        assert!(list.for_host("chat.SPAM.example.").is_some());
        assert!(list.for_host("notspam.example").is_none());
        assert!(list.for_host("spam.example.ua").is_none());
        assert!(list.for_host("").is_none());
        assert_eq!(
            list.for_site("https://new-name.example.org", KEY)
                .map(|site| site.reason(true)),
            Some("The same from another domain.")
        );
        assert_eq!(
            list.for_site("https://user@live.spam.example:8443/watch", "")
                .map(|site| site.reason(false)),
            Some("Бот засипає чати посиланнями.")
        );
        assert!(list.for_site("https://stream.example.ua", "").is_none());
    }

    #[test]
    fn broken_entries_are_refused_with_their_number() {
        let entry = |body: &str| {
            BlockedSites::parse(&format!(
                "[[site]]\ndomain = \"ok.example\"\nadded = \"2026-12-12\"\nreason_uk = \"а\"\nreason_en = \"a\"\n[[site]]\n{body}"
            ))
        };
        let reasons = "reason_uk = \"а\"\nreason_en = \"a\"\n";
        for body in [
            format!("added = \"2026-12-12\"\n{reasons}"),
            format!("domain = \"https://spam.example/x\"\nadded = \"2026-12-12\"\n{reasons}"),
            format!("domain = \"spam\"\nadded = \"2026-12-12\"\n{reasons}"),
            format!("key = \"abc\"\nadded = \"2026-12-12\"\n{reasons}"),
            format!("domain = \"spam.example\"\nadded = \"12.12.2026\"\n{reasons}"),
            format!("domain = \"spam.example\"\nadded = \"2026-13-01\"\n{reasons}"),
            "domain = \"spam.example\"\nadded = \"2026-12-12\"\nreason_uk = \" \"\nreason_en = \"a\"\n".to_owned(),
            format!(
                "domain = \"spam.example\"\nadded = \"2026-12-12\"\nreason_uk = \"{}\"\nreason_en = \"a\"\n",
                "а".repeat(MAX_REASON_CHARS + 1)
            ),
            "domain = \"spam.example\"\nadded = \"2026-12-12\"\nreason_uk = \"а\\nб\"\nreason_en = \"a\"\n".to_owned(),
        ] {
            assert!(
                matches!(entry(&body), Err(BlockedSitesError::Entry { entry: 2, .. })),
                "{body}"
            );
        }
        assert!(matches!(
            entry(&format!(
                "domain = \"spam.example\"\nadded = \"2026-12-12\"\n{reasons}note = \"x\"\n"
            )),
            Err(BlockedSitesError::Format(_))
        ));
        assert!(BlockedSites::parse("").unwrap().is_empty());
    }
}
