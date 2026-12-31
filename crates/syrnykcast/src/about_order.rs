//! The order of the cards under the stream and their places on the free grid (requirement В-575).
//!
//! The streamer's own panels move among themselves with «Вище» and «Нижче»; this list places the
//! site's built-in cards around them: the film in «Кінозал», support, the goals, the subscribers,
//! the streamer's own site, its newest video and post, and the site's QR code. The card «Підтримайте оборону України» keeps
//! its own first-or-last choice and is not in the list. On the free grid of twelve columns every card,
//! the streamer's panels too, may have a width, a first column and empty room above it.

use crate::app::{App, AppError};
use crate::settings::ChannelPanel;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Settings key.
const KEY: &str = "about_order";

/// Every card the list places, in the order a new site shows them. `channel` is the streamer's
/// description, rules and panels together.
pub const CARDS: [&str; 10] = [
    "cinema",
    "support_board",
    "channel",
    "ratings",
    "fund_goal",
    "channel_goals",
    "subscribers",
    "own_site",
    "latest",
    "site_qr",
];

/// Cards that stand with another card of the list until the streamer gives them a place of their
/// own: the description and the rules go with `channel`, the jar, the envelope and the past goals with
/// `support_board`.
pub const PARTS: [&str; 5] = ["intro", "rules", "jar", "envelope", "goal_archive"];
/// «Підтримайте оборону України»: its place is its own choice, first or last, so only its size is
/// here.
const FIXED: &str = "support_ukraine";
/// How a panel's place begins; the panel's id follows.
const PANEL: &str = "panel:";
/// Columns of the free grid.
const COLUMNS: u8 = 12;
/// Narrower cards could not hold a line of text.
const MIN_WIDTH: u8 = 3;
/// Most empty room above a card, pixels.
const MAX_ABOVE: u16 = 600;

/// Where a card stands on the free grid and how wide it is. A card without one takes the usual
/// width, right after the card before it.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Tile {
    /// Columns out of twelve; 0 for the card's usual width.
    pub width: u8,
    /// The first column, from 1; 0 for right after the card before it.
    pub start: u8,
    /// Empty room above, pixels.
    pub above: u16,
}

impl Tile {
    /// A tile that fits the grid; none when it says nothing.
    fn checked(self) -> Option<Self> {
        let width = match self.width {
            0 => 0,
            width => width.clamp(MIN_WIDTH, COLUMNS),
        };
        // A card of the usual width may start anywhere a narrow one fits.
        let last = COLUMNS + 1 - width.max(MIN_WIDTH);
        let tile = Self {
            width,
            start: self.start.min(last),
            above: self.above.min(MAX_ABOVE),
        };
        (tile != Self::default()).then_some(tile)
    }
}

/// The streamer's order and the free grid.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AboutOrder {
    /// Card ids, first on top.
    pub order: Vec<String>,
    /// Sizes and places of the cards that have them. While there are none, the cards fill the row
    /// by themselves, as many as fit.
    #[serde(default)]
    pub tiles: BTreeMap<String, Tile>,
}

impl Default for AboutOrder {
    fn default() -> Self {
        Self {
            order: CARDS.iter().map(|&card| card.to_owned()).collect(),
            tiles: BTreeMap::new(),
        }
    }
}

/// Whether `id` is one of the streamer's panels.
fn is_panel(id: &str, panels: &[ChannelPanel]) -> bool {
    id.strip_prefix(PANEL)
        .is_some_and(|id| panels.iter().any(|panel| panel.id == id))
}

/// Keeps known cards once each, in the given order, and adds any card the list missed where a new
/// site has it relative to the cards before it, so a card added in a later version still shows. A
/// part or a panel that the list does not name stays with its card, so it is not added.
#[must_use]
pub fn tidy(order: &[String], panels: &[ChannelPanel]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for card in order {
        let known = CARDS.contains(&card.as_str())
            || PARTS.contains(&card.as_str())
            || is_panel(card, panels);
        if known && !kept.contains(card) {
            kept.push(card.clone());
        }
    }
    for (index, card) in CARDS.iter().enumerate() {
        if kept.iter().any(|known| known == card) {
            continue;
        }
        // After the nearest card that comes before it on a new site, or first.
        let after = CARDS[..index]
            .iter()
            .rev()
            .find_map(|earlier| kept.iter().position(|known| known == earlier));
        let at = after.map_or(0, |position| position + 1);
        kept.insert(at, (*card).to_owned());
    }
    kept
}

/// Keeps the sizes and places of known cards.
#[must_use]
pub fn tidy_tiles(
    tiles: BTreeMap<String, Tile>,
    panels: &[ChannelPanel],
) -> BTreeMap<String, Tile> {
    tiles
        .into_iter()
        .filter(|(card, _)| {
            (CARDS.contains(&card.as_str()) && card != "channel")
                || PARTS.contains(&card.as_str())
                || card == FIXED
                || is_panel(card, panels)
        })
        .filter_map(|(card, tile)| Some((card, tile.checked()?)))
        .collect()
}

/// The order pages use.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<AboutOrder, AppError> {
    let stored: AboutOrder = app.load_setting(KEY).await?.unwrap_or_default();
    let panels = &app.site().panels;
    Ok(AboutOrder {
        order: tidy(&stored.order, panels),
        tiles: tidy_tiles(stored.tiles, panels),
    })
}

/// Saves the streamer's order, tidied. Without `tiles` (the plain list with «Вище» and «Нижче») the
/// free grid stays as it was.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(
    app: &App,
    actor: &str,
    order: &[String],
    tiles: Option<BTreeMap<String, Tile>>,
) -> Result<AboutOrder, AppError> {
    let tiles = match tiles {
        Some(tiles) => tidy_tiles(tiles, &app.site().panels),
        None => load(app).await?.tiles,
    };
    let tidied = AboutOrder {
        order: tidy(order, &app.site().panels),
        tiles,
    };
    app.save_setting(KEY, &tidied).await?;
    app.audit(actor, "about_order_saved", "", "").await?;
    Ok(tidied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(list: &[&str]) -> Vec<String> {
        list.iter().map(|&card| card.to_owned()).collect()
    }

    #[test]
    fn a_new_site_shows_every_card_once() {
        assert_eq!(tidy(&[], &[]), owned(&CARDS));
    }

    #[test]
    fn unknown_and_repeated_cards_go_and_missing_ones_come_back_near_their_neighbours() {
        let order = owned(&["site_qr", "channel", "nonsense", "channel", "cinema"]);
        let tidied = tidy(&order, &[]);
        assert_eq!(tidied.len(), CARDS.len());
        assert_eq!(&tidied[..2], &owned(&["site_qr", "channel"])[..]);
        // «ratings» comes right after «channel», as on a new site.
        assert_eq!(tidied[2], "ratings");
        assert!(!tidied.contains(&"nonsense".to_owned()));
        let cinema = tidied.iter().position(|card| card == "cinema").unwrap();
        let board = tidied
            .iter()
            .position(|card| card == "support_board")
            .unwrap();
        assert_eq!(board, cinema + 1);
    }

    fn panel(id: &str) -> ChannelPanel {
        serde_json::from_value(serde_json::json!({ "id": id, "title": "", "text": "" })).unwrap()
    }

    #[test]
    fn a_panel_and_a_part_may_stand_away_from_their_card() {
        let panels = [panel("p1"), panel("p2")];
        let order = owned(&["panel:p2", "jar", "panel:gone", "channel", "panel:p2"]);
        let tidied = tidy(&order, &panels);
        let named: Vec<&str> = tidied
            .iter()
            .map(String::as_str)
            .filter(|card| order.iter().any(|named| named == card))
            .collect();
        assert_eq!(named, ["panel:p2", "jar", "channel"]);
        // The other panel and the rules stay with their cards and are not listed.
        assert_eq!(tidied.len(), CARDS.len() + 2);
        let without = tidy(&order, &[]);
        assert!(!without.contains(&"panel:p2".to_owned()), "{without:?}");
    }

    #[test]
    fn a_tile_always_fits_the_grid() {
        let tile = |width, start, above| Tile {
            width,
            start,
            above,
        };
        assert_eq!(tile(0, 0, 0).checked(), None);
        assert_eq!(tile(1, 0, 0).checked(), Some(tile(3, 0, 0)));
        assert_eq!(tile(200, 9, 0).checked(), Some(tile(12, 1, 0)));
        assert_eq!(tile(6, 9, 60_000).checked(), Some(tile(6, 7, 600)));
        assert_eq!(tile(0, 40, 0).checked(), Some(tile(0, 10, 0)));
        let tiles = [
            ("support_ukraine", tile(6, 0, 0)),
            ("panel:p1", tile(6, 0, 0)),
            ("panel:gone", tile(6, 0, 0)),
            ("channel", tile(6, 0, 0)),
            ("cinema", tile(0, 0, 0)),
        ]
        .map(|(card, tile)| (card.to_owned(), tile))
        .into();
        let kept: Vec<String> = tidy_tiles(tiles, &[panel("p1")]).into_keys().collect();
        assert_eq!(kept, owned(&["panel:p1", "support_ukraine"]));
    }
}
