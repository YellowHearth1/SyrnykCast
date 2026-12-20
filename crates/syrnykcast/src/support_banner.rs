//! «Підтримайте оборону України» under the stream (requirements В-420, В-741): the first card
//! viewers see under the video. It is on by default with two banners, the Sternenko Community's
//! fundraisers (Русоріз, Шахедоріз) and Stand for Ukraine; the streamer removes or moves a banner,
//! adds other funds from [`funds`], changes the words or switches the card off. A card the
//! streamer has saved is never replaced by a newer default.
//!
//! Each banner may have an English name, note and address, which viewers with an English
//! interface see. Empty heading and text mean the built-in words in the viewer's language.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Settings key of [`SupportBanner`].
const KEY: &str = "support_banner";
/// Most links on the card.
pub const MAX_LINKS: usize = 6;
const MAX_NAME_CHARS: usize = 60;
const MAX_TEXT_CHARS: usize = 300;
const MAX_URL_CHARS: usize = 300;
const MAX_NOTE_CHARS: usize = 120;

/// One fund on the card: a banner with its name, a line about it and the donation page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportLink {
    /// Name of the fund.
    pub name: String,
    /// Its donation page, https only.
    pub url: String,
    /// A line under the name, such as the fundraiser; may be empty.
    #[serde(default)]
    pub note: String,
    /// The name for an English interface; empty repeats [`Self::name`].
    #[serde(default)]
    pub name_en: String,
    /// The line for an English interface; empty repeats [`Self::note`].
    #[serde(default)]
    pub note_en: String,
    /// The page in English, https only; empty repeats [`Self::url`].
    #[serde(default)]
    pub url_en: String,
}

/// Where the card stands among the cards under the stream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    /// The first card under the stream.
    #[default]
    First,
    /// After the channel's own cards.
    Last,
}

/// The card's words and links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SupportBanner {
    /// Shown under the stream.
    pub enabled: bool,
    /// Heading; empty shows the built-in one in the viewer's language.
    pub title: String,
    /// A sentence under it; empty shows the built-in one in the viewer's language.
    pub text: String,
    /// Funds, in the order shown.
    pub links: Vec<SupportLink>,
    /// Where the card stands.
    pub position: Position,
}

fn fund(
    name: &str,
    name_en: &str,
    note: &str,
    note_en: &str,
    url: &str,
    url_en: &str,
) -> SupportLink {
    SupportLink {
        name: name.into(),
        url: url.into(),
        note: note.into(),
        name_en: name_en.into(),
        note_en: note_en.into(),
        url_en: url_en.into(),
    }
}

/// The banners a new site starts with (В-741): the Sternenko Community's fundraisers and Stand for
/// Ukraine. The addresses lead to the Ukrainian and the English version of each site.
#[must_use]
pub fn default_links() -> Vec<SupportLink> {
    vec![
        fund(
            "Спільнота Стерненка",
            "Sternenko Community",
            "Русоріз — FPV-дрони для війська, Шахедоріз — дрони-перехоплювачі шахедів",
            "Rusoriz: FPV drones for the army; Shahedoriz: interceptor drones against Shaheds",
            "https://www.sternenkofund.org/",
            "https://www.sternenkofund.org/en",
        ),
        fund(
            "Stand for Ukraine",
            "Stand for Ukraine",
            "Перевірені фонди й благодійні організації на підтримку України",
            "Vetted funds and charities supporting Ukraine",
            "https://standforukraine.com/",
            "",
        ),
    ]
}

/// Every fund the streamer can add with one click: the default banners and other well-known funds.
#[must_use]
pub fn funds() -> Vec<SupportLink> {
    let mut all = default_links();
    all.extend([
        fund(
            "Повернись живим",
            "Come Back Alive",
            "",
            "",
            "https://savelife.in.ua/donate/",
            "",
        ),
        fund("UNITED24", "UNITED24", "", "", "https://u24.gov.ua/", ""),
        fund(
            "Фонд Сергія Притули",
            "Serhiy Prytula Charity Foundation",
            "",
            "",
            "https://prytulafoundation.org/",
            "https://prytulafoundation.org/en/",
        ),
    ]);
    all
}

impl Default for SupportBanner {
    fn default() -> Self {
        Self {
            enabled: true,
            title: String::new(),
            text: String::new(),
            links: default_links(),
            position: Position::First,
        }
    }
}

/// The card cannot be saved.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum BannerError {
    /// A link is not a plain https address.
    #[error("Кожне посилання має починатися з https:// і бути не довшим за 300 знаків.")]
    BadLink,
    /// Too many links.
    #[error("На картці щонайбільше {MAX_LINKS} фондів.")]
    TooMany,
}

fn clean(text: &str, limit: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(limit)
        .collect()
}

/// Checks the streamer's card: names and words trimmed, links https only.
///
/// # Errors
/// Fails on a link that is not https or too many links.
pub fn normalize(mut banner: SupportBanner) -> Result<SupportBanner, BannerError> {
    banner.title = clean(&banner.title, MAX_NAME_CHARS);
    banner.text = clean(&banner.text, MAX_TEXT_CHARS);
    banner.links.retain(|link| !link.url.trim().is_empty());
    if banner.links.len() > MAX_LINKS {
        return Err(BannerError::TooMany);
    }
    for link in &mut banner.links {
        link.name = clean(&link.name, MAX_NAME_CHARS);
        link.name_en = clean(&link.name_en, MAX_NAME_CHARS);
        link.note = clean(&link.note, MAX_NOTE_CHARS);
        link.note_en = clean(&link.note_en, MAX_NOTE_CHARS);
        link.url = link.url.trim().to_owned();
        link.url_en = link.url_en.trim().to_owned();
        let host = https_host(&link.url)?;
        if !link.url_en.is_empty() {
            https_host(&link.url_en)?;
        }
        if link.name.is_empty() {
            link.name = host;
        }
    }
    Ok(banner)
}

/// The host of a plain https address.
fn https_host(address: &str) -> Result<String, BannerError> {
    let parsed = url::Url::parse(address).map_err(|_| BannerError::BadLink)?;
    match parsed.host_str() {
        Some(host)
            if parsed.scheme() == "https"
                && address.chars().count() <= MAX_URL_CHARS
                && parsed.username().is_empty() =>
        {
            Ok(host.to_owned())
        }
        _ => Err(BannerError::BadLink),
    }
}

/// The card as it is now.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<SupportBanner, AppError> {
    Ok(app.load_setting(KEY).await?.unwrap_or_default())
}

/// Stores the streamer's card.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(app: &App, banner: &SupportBanner) -> Result<(), AppError> {
    app.save_setting(KEY, banner).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_card_is_valid_and_on() {
        let banner = normalize(SupportBanner::default()).unwrap();
        assert!(banner.enabled);
        assert_eq!(banner.position, Position::First);
        let names: Vec<&str> = banner.links.iter().map(|link| link.name.as_str()).collect();
        assert_eq!(names, ["Спільнота Стерненка", "Stand for Ukraine"]);
        assert!(banner.links[0].note.contains("Русоріз"));
        assert_eq!(banner.links[0].url_en, "https://www.sternenkofund.org/en");
    }

    #[test]
    fn every_fund_on_the_list_is_valid_and_listed_once() {
        let all = funds();
        assert!(all.len() > default_links().len());
        let mut names: Vec<&str> = all.iter().map(|link| link.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
        let card = SupportBanner {
            links: all.into_iter().take(MAX_LINKS).collect(),
            ..SupportBanner::default()
        };
        assert!(normalize(card).is_ok());
    }

    #[test]
    fn a_card_saved_before_the_new_fields_keeps_its_funds() {
        let old = r#"{"enabled":true,"title":"Підтримайте","text":"","links":[{"name":"Повернись живим","url":"https://savelife.in.ua/donate/"}]}"#;
        let banner: SupportBanner = serde_json::from_str(old).unwrap();
        assert_eq!(banner.links.len(), 1);
        assert_eq!(banner.links[0].name, "Повернись живим");
        assert_eq!(banner.position, Position::First);
        assert_eq!(banner.title, "Підтримайте");
    }

    #[test]
    fn an_english_address_must_be_https_too() {
        let mut link = default_links().remove(0);
        link.url_en = "http://www.sternenkofund.org/en".into();
        let banner = SupportBanner {
            links: vec![link],
            ..SupportBanner::default()
        };
        assert_eq!(normalize(banner), Err(BannerError::BadLink));
    }

    #[test]
    fn only_https_links_are_kept() {
        for bad in [
            "http://example.ua",
            "javascript:alert(1)",
            "https://user@example.ua",
            "notaurl",
        ] {
            let banner = SupportBanner {
                links: vec![fund("x", "", "", "", bad, "")],
                ..SupportBanner::default()
            };
            assert_eq!(normalize(banner), Err(BannerError::BadLink), "{bad}");
        }
        let unnamed = SupportBanner {
            links: vec![fund(" ", "", "", "", "https://fund.example.ua/donate", "")],
            ..SupportBanner::default()
        };
        assert_eq!(normalize(unnamed).unwrap().links[0].name, "fund.example.ua");
    }
}
