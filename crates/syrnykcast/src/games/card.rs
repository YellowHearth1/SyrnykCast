//! What the site keeps and shows about the current game.
//!
//! For a game from the catalog this is only a summary. The page itself stays on the catalog's site
//! and the viewer's browser loads it from there.

use serde::{Deserialize, Serialize};
use url::{Host, Url};

/// Longest title kept.
pub const MAX_TITLE_CHARS: usize = 120;
/// Longest short label kept.
pub const MAX_LABEL_CHARS: usize = 80;
/// Longest explanation kept.
pub const MAX_NOTE_CHARS: usize = 700;
/// Longest game description kept.
pub const MAX_DESCRIPTION_CHARS: usize = 1_500;
/// Longest link kept.
const MAX_LINK_BYTES: usize = 512;
/// Services the project never links to. The catalog already omits them; this is a second lock.
const REFUSED_HOSTS: &[&str] = &["t.me", "telegram.me", "telegram.org", "vk.com", "ok.ru"];
/// Country domains the project never links to.
const REFUSED_SUFFIXES: &[&str] = &[".ru", ".su", ".xn--p1ai"];

/// Whether the project keeps away from this host, by its name or its country domain.
#[must_use]
pub fn is_refused_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    REFUSED_HOSTS
        .iter()
        .any(|refused| host == *refused || host.ends_with(&format!(".{refused}")))
        || REFUSED_SUFFIXES.iter().any(|suffix| host.ends_with(suffix))
}

/// Where the information came from. Each source has its own look on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameSource {
    /// The Ukrainian game catalog.
    Catalog,
    /// A page on itch.io.
    Itch,
    /// Typed by the streamer.
    Manual,
}

/// Colour of a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Nothing special.
    #[default]
    Neutral,
    /// Good news.
    Ok,
    /// Work in progress.
    Wip,
    /// Be careful.
    Warn,
    /// Not recommended.
    Bad,
}

impl Tone {
    /// The tone a catalog file names.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "ok" => Self::Ok,
            "wip" => Self::Wip,
            "warn" => Self::Warn,
            "bad" => Self::Bad,
            _ => Self::Neutral,
        }
    }
}

/// Why viewers are warned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    /// The developer or publisher is from the aggressor state, or the game is tied to it.
    Hostile,
    /// The catalog does not recommend the game.
    NotRecommended,
    /// The game is fine, its Ukrainian translation was made from muscovite.
    RussianTranslation,
    /// The catalog has doubts and leaves the decision to the reader.
    Question,
}

impl AlertKind {
    /// True when the page must not help anybody buy the game.
    #[must_use]
    pub const fn hides_stores(self) -> bool {
        matches!(self, Self::Hostile | Self::NotRecommended)
    }

    /// The warning a catalog file names. A kind added later still reaches viewers as a caution.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "" => None,
            "hostile" => Some(Self::Hostile),
            "not_recommended" => Some(Self::NotRecommended),
            "russian_translation" => Some(Self::RussianTranslation),
            _ => Some(Self::Question),
        }
    }
}

/// A warning shown above everything else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameAlert {
    /// Kind of warning.
    pub kind: AlertKind,
    /// Short label, such as the catalog's status.
    pub label: String,
    /// Explanation.
    pub text: String,
    /// Where the claim comes from.
    pub source: String,
    /// Link to that source.
    pub source_url: String,
}

/// A captioned link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameLink {
    /// Caption.
    pub label: String,
    /// Address.
    pub url: String,
}

/// Everything kept about the current game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCard {
    /// Stable identifier of the game within its source.
    pub key: String,
    /// Source of the data.
    pub source: GameSource,
    /// Name of the source, for attribution.
    pub provider: String,
    /// Game title.
    pub title: String,
    /// Authors.
    pub byline: String,
    /// Short status.
    pub status: String,
    /// Status colour.
    pub tone: Tone,
    /// Content hash of the stored cover.
    pub cover: Option<String>,
    /// Description.
    pub description: String,
    /// Tags.
    pub genres: Vec<String>,
    /// Where to find the game.
    pub stores: Vec<GameLink>,
    /// Warning for viewers.
    pub alert: Option<GameAlert>,
    /// Page with the full information.
    pub page_url: String,
    /// The catalog's page of this game, ready to be shown in a frame.
    pub embed_url: String,
    /// The catalog could not be consulted, so a missing warning proves nothing.
    pub unchecked: bool,
    /// When the data was fetched, Unix milliseconds.
    pub updated_at_ms: i64,
}

impl GameCard {
    /// An empty card to fill in.
    #[must_use]
    pub fn new(key: String, source: GameSource, title: &str, updated_at_ms: i64) -> Self {
        Self {
            key,
            source,
            provider: String::new(),
            title: limited(title, MAX_TITLE_CHARS),
            byline: String::new(),
            status: String::new(),
            tone: Tone::Neutral,
            cover: None,
            description: String::new(),
            genres: Vec::new(),
            stores: Vec::new(),
            alert: None,
            page_url: String::new(),
            embed_url: String::new(),
            unchecked: false,
            updated_at_ms,
        }
    }

    /// Adds a warning and removes whatever it forbids.
    pub fn set_alert(&mut self, alert: GameAlert) {
        if alert.kind != AlertKind::Question {
            self.status.clone_from(&alert.label);
        }
        if alert.kind.hides_stores() {
            self.tone = Tone::Bad;
            self.stores.clear();
        } else if self.tone == Tone::Neutral || alert.kind == AlertKind::RussianTranslation {
            self.tone = Tone::Warn;
        }
        if alert.kind == AlertKind::Hostile {
            self.byline.clear();
            self.cover = None;
            self.description.clear();
            self.genres.clear();
        }
        self.alert = Some(alert);
    }

    /// The short summary sent with every status update.
    #[must_use]
    pub fn badge(&self) -> GameBadge {
        GameBadge {
            key: self.key.clone(),
            source: self.source,
            status: self.status.clone(),
            tone: self.tone,
            alert: self.alert.as_ref().map(|alert| alert.kind),
            updated_at_ms: self.updated_at_ms,
        }
    }
}

/// Short summary for the strip under the player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameBadge {
    /// Game key.
    pub key: String,
    /// Source of the data.
    pub source: GameSource,
    /// Short status.
    pub status: String,
    /// Status colour.
    pub tone: Tone,
    /// Kind of warning.
    pub alert: Option<AlertKind>,
    /// Changes whenever the card does.
    pub updated_at_ms: i64,
}

/// Cuts text to a number of characters.
#[must_use]
pub fn limited(text: &str, limit: usize) -> String {
    let clean = super::html::clean_text(text);
    if clean.chars().count() <= limit {
        return clean;
    }
    let mut cut: String = clean.chars().take(limit.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// Accepts only public HTTPS links to places the project may point at.
#[must_use]
pub fn safe_card_link(value: &str) -> Option<String> {
    if value.len() > MAX_LINK_BYTES {
        return None;
    }
    let url = Url::parse(value.trim()).ok()?;
    crate::netguard::check_public_url(&url).ok()?;
    let Some(Host::Domain(host)) = url.host() else {
        return None;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let refused = REFUSED_HOSTS
        .iter()
        .any(|item| host == *item || host.ends_with(&format!(".{item}")))
        || REFUSED_SUFFIXES.iter().any(|item| host.ends_with(item));
    (!refused).then(|| url.into())
}

/// A captioned link when the address is acceptable.
#[must_use]
pub fn card_link(label: &str, url: &str) -> Option<GameLink> {
    Some(GameLink {
        label: limited(label, MAX_LABEL_CHARS),
        url: safe_card_link(url)?,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn alert(kind: AlertKind, label: &str) -> GameAlert {
        GameAlert {
            kind,
            label: label.into(),
            text: "Пояснення".into(),
            source: String::new(),
            source_url: String::new(),
        }
    }

    #[test]
    fn links_must_be_public_https_and_allowed() {
        assert!(safe_card_link("https://store.steampowered.com/app/6900/").is_some());
        for bad in [
            "http://store.steampowered.com/",
            "javascript:alert(1)",
            "https://user:pw@example.org/",
            "https://127.0.0.1/",
            "https://t.me/channel",
            "https://news.example.ru/",
            "#_",
        ] {
            assert_eq!(safe_card_link(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_hostile_game_keeps_only_the_warning() {
        let mut card = GameCard::new("s1".into(), GameSource::Manual, "Гра", 1);
        card.description = "Опис".into();
        card.cover = Some("a".repeat(64));
        card.stores
            .push(card_link("Steam", "https://store.steampowered.com/app/1/").unwrap());
        card.set_alert(alert(AlertKind::Hostile, "Ворожий розробник"));
        assert!(card.stores.is_empty() && card.description.is_empty() && card.cover.is_none());
        assert_eq!(card.tone, Tone::Bad);
        assert_eq!(card.status, "Ворожий розробник");
    }

    #[test]
    fn softer_warnings_keep_the_shops_and_the_status() {
        let mut card = GameCard::new("s2".into(), GameSource::Manual, "Гра", 1);
        card.status = "Українізатор".into();
        card.tone = Tone::Ok;
        card.stores
            .push(card_link("GOG", "https://www.gog.com/game/x").unwrap());
        card.set_alert(alert(AlertKind::Question, "Під питанням"));
        assert_eq!(card.status, "Українізатор");
        assert_eq!(card.tone, Tone::Ok);
        card.set_alert(alert(
            AlertKind::RussianTranslation,
            "Переклад з російської",
        ));
        assert_eq!(card.status, "Переклад з російської");
        assert_eq!(card.tone, Tone::Warn);
        assert_eq!(card.stores.len(), 1);
    }

    #[test]
    fn unknown_warning_kinds_still_warn() {
        assert_eq!(AlertKind::from_name(""), None);
        assert_eq!(AlertKind::from_name("hostile"), Some(AlertKind::Hostile));
        assert_eq!(AlertKind::from_name("новий"), Some(AlertKind::Question));
    }

    #[test]
    fn long_text_is_cut_on_a_character_boundary() {
        assert_eq!(limited("їжак їде", 5), "їжак…");
    }
}
