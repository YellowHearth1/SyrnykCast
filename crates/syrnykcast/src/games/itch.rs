//! Reads the public information of a game on itch.io.
//!
//! Every game page has a companion `data.json`. The description comes from the page's own
//! `<meta>` tags, which authors fill in for link previews.

use super::card::{
    GameCard, GameSource, MAX_DESCRIPTION_CHARS, MAX_LABEL_CHARS, Tone, card_link, limited,
};
use super::html::meta_content;
use serde::Deserialize;
use url::{Host, Url};

const ITCH_DOMAIN: &str = ".itch.io";
/// The only host covers are downloaded from.
const COVER_HOST: &str = "img.itch.zone";
const MAX_TAGS: usize = 8;
const FREE_PRICE: &str = "$0.00";

/// A game address on itch.io.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItchAddress {
    /// Account name.
    pub author: String,
    /// Game name in the address.
    pub game: String,
}

#[derive(Deserialize)]
struct ItchAuthor {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct ItchData {
    title: String,
    #[serde(default)]
    authors: Vec<ItchAuthor>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    cover_image: Option<String>,
    #[serde(default)]
    price: Option<String>,
}

/// A game read from itch.io.
#[derive(Debug)]
pub struct ItchGame {
    /// The finished card, without its cover.
    pub card: GameCard,
    /// Names of the authors, for the catalog's checks.
    pub authors: Vec<String>,
    /// Address of the cover.
    pub cover: Option<Url>,
}

fn is_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl ItchAddress {
    /// Recognises `https://author.itch.io/game`.
    #[must_use]
    pub fn parse(url: &Url) -> Option<Self> {
        if url.scheme() != "https" {
            return None;
        }
        let Some(Host::Domain(host)) = url.host() else {
            return None;
        };
        let host = host.to_ascii_lowercase();
        let author = host.strip_suffix(ITCH_DOMAIN)?;
        let mut segments = url.path_segments()?.filter(|part| !part.is_empty());
        let game = segments.next()?;
        if segments.next().is_some() || !is_slug(author) || !is_slug(game) {
            return None;
        }
        Some(Self {
            author: author.to_owned(),
            game: game.to_owned(),
        })
    }

    /// The game page.
    #[must_use]
    pub fn page(&self) -> Option<Url> {
        Url::parse(&format!(
            "https://{}{ITCH_DOMAIN}/{}",
            self.author, self.game
        ))
        .ok()
    }

    /// The machine-readable description.
    #[must_use]
    pub fn data(&self) -> Option<Url> {
        Url::parse(&format!(
            "https://{}{ITCH_DOMAIN}/{}/data.json",
            self.author, self.game
        ))
        .ok()
    }

    /// Identifier of the card.
    #[must_use]
    pub fn key(&self) -> String {
        format!("itch:{}/{}", self.author, self.game)
    }
}

fn page_description(page: &str) -> String {
    meta_content(page, "property", "og:description")
        .or_else(|| meta_content(page, "name", "description"))
        .map(|text| limited(&text, MAX_DESCRIPTION_CHARS))
        .unwrap_or_default()
}

fn cover_address(value: Option<&str>) -> Option<Url> {
    let url = Url::parse(value?).ok()?;
    (url.scheme() == "https" && url.host_str() == Some(COVER_HOST)).then_some(url)
}

/// Builds a card from `data.json` and, when available, the page.
///
/// # Errors
/// Fails when `data.json` has an unknown shape.
pub fn read_game(
    address: &ItchAddress,
    data: &[u8],
    page: Option<&str>,
    now_ms: i64,
) -> Result<ItchGame, serde_json::Error> {
    let data: ItchData = serde_json::from_slice(data)?;
    let mut card = GameCard::new(address.key(), GameSource::Itch, &data.title, now_ms);
    card.provider = "itch.io".to_owned();
    let authors: Vec<String> = data
        .authors
        .into_iter()
        .map(|author| limited(&author.name, MAX_LABEL_CHARS))
        .filter(|name| !name.is_empty())
        .collect();
    card.byline = limited(&authors.join(", "), MAX_LABEL_CHARS);
    card.status = match data.price.as_deref() {
        Some(FREE_PRICE) | None => "Безплатно або за бажанням".to_owned(),
        Some(price) => format!("Ціна: {}", limited(price, 20)),
    };
    card.tone = Tone::Ok;
    card.genres = data
        .tags
        .iter()
        .take(MAX_TAGS)
        .map(|tag| limited(&tag.replace('-', " "), 40))
        .collect();
    card.description = page.map(page_description).unwrap_or_default();
    if let Some(url) = address.page() {
        card.page_url = url.to_string();
        card.stores
            .extend(card_link("Сторінка на itch.io", url.as_str()));
    }
    Ok(ItchGame {
        card,
        authors,
        cover: cover_address(data.cover_image.as_deref()),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn address() -> ItchAddress {
        ItchAddress::parse(&Url::parse("https://olena.itch.io/zoria").unwrap()).unwrap()
    }

    /// Text made of pieces that game pages use, in any order, with multibyte letters.
    fn noise(seed: u64) -> String {
        const PIECES: [&str; 22] = [
            "<meta ",
            "property=",
            "name=",
            "content=",
            "\"",
            "'",
            "og:description",
            "description",
            "og:image",
            ">",
            "/>",
            "&amp;",
            "&#x1F9C0;",
            "&#99999999;",
            "&",
            ";",
            "ї",
            "🧀",
            "\u{0}",
            "\n\t",
            " ",
            "https://img.itch.zone/a.png",
        ];
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut text = String::new();
        for _ in 0..(seed % 60) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            text.push_str(PIECES[usize::try_from(state % 22).unwrap()]);
        }
        text
    }

    #[test]
    fn any_page_and_data_are_safe_to_read() {
        // The page and `data.json` come from a stranger's itch.io project.
        for seed in 1..=2_000_u64 {
            let page = noise(seed);
            let long = page.repeat(usize::try_from(seed % 5).unwrap() * 40);
            let data = serde_json::json!({
                "title": noise(seed + 7), "authors": [{"name": noise(seed + 3)}],
                "price": noise(seed + 5), "cover_image": noise(seed + 11),
            });
            let data = serde_json::to_vec(&data).unwrap();
            for page in [page.as_str(), long.as_str()] {
                let _ = crate::games::html::decode_entities(page);
                let _ = crate::games::html::clean_text(page);
                if let Ok(game) = read_game(&address(), &data, Some(page), 0) {
                    assert!(game.card.description.chars().count() <= MAX_DESCRIPTION_CHARS + 1);
                    assert!(game.card.byline.chars().count() <= MAX_LABEL_CHARS + 1);
                    assert!(!game.card.description.chars().any(char::is_control));
                }
            }
        }
    }

    #[test]
    fn only_game_pages_are_recognised() {
        assert_eq!(address().key(), "itch:olena/zoria");
        for wrong in [
            "http://olena.itch.io/zoria",
            "https://itch.io/zoria",
            "https://olena.itch.io/",
            "https://olena.itch.io/zoria/devlog",
            "https://a.b.itch.io/zoria",
            "https://olena.itch.io.example.org/zoria",
        ] {
            assert_eq!(
                ItchAddress::parse(&Url::parse(wrong).unwrap()),
                None,
                "{wrong}"
            );
        }
    }

    #[test]
    fn data_and_page_become_a_card() {
        let data = br#"{"title":"Zoria","authors":[{"name":"Olena","url":"https://olena.itch.io"}],
            "tags":["top-down","space"],"cover_image":"https://img.itch.zone/a/315x250.png","price":"$3.00"}"#;
        let page =
            r#"<head><meta property="og:description" content="Гра &#039;про зорі&#039;"/></head>"#;
        let game = read_game(&address(), data, Some(page), 9).unwrap();
        assert_eq!(game.card.title, "Zoria");
        assert_eq!(game.card.byline, "Olena");
        assert_eq!(game.card.status, "Ціна: $3.00");
        assert_eq!(game.card.genres, ["top down", "space"]);
        assert_eq!(game.card.description, "Гра 'про зорі'");
        assert_eq!(game.card.stores[0].url, "https://olena.itch.io/zoria");
        assert_eq!(game.cover.unwrap().host_str(), Some("img.itch.zone"));
        assert_eq!(game.authors, ["Olena"]);
    }

    #[test]
    fn covers_from_other_hosts_are_ignored() {
        let data = br#"{"title":"Z","cover_image":"https://evil.example/x.png","price":"$0.00"}"#;
        let game = read_game(&address(), data, None, 9).unwrap();
        assert!(game.cover.is_none());
        assert_eq!(game.card.status, "Безплатно або за бажанням");
    }
}
