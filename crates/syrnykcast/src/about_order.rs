//! The order of the cards under the stream (requirement В-575, slice 2).
//!
//! The streamer's own panels move among themselves with «Вище» and «Нижче»; this list places the
//! site's built-in cards around them: the film in «Кінозал», support, the goals, the subscribers,
//! the streamer's own site, its newest video and post, and the site's QR code. The card «Підтримайте оборону України» keeps
//! its own first-or-last choice and is not in the list.

use crate::app::{App, AppError};
use serde::{Deserialize, Serialize};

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

/// The streamer's order.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AboutOrder {
    /// Card ids, first on top.
    pub order: Vec<String>,
}

impl Default for AboutOrder {
    fn default() -> Self {
        Self {
            order: CARDS.iter().map(|&card| card.to_owned()).collect(),
        }
    }
}

/// Keeps known cards once each, in the given order, and adds any card the list missed where a new
/// site has it relative to the cards before it, so a card added in a later version still shows.
#[must_use]
pub fn tidy(order: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for card in order {
        if CARDS.contains(&card.as_str()) && !kept.contains(card) {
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

/// The order pages use.
///
/// # Errors
/// Fails when the database fails.
pub async fn load(app: &App) -> Result<AboutOrder, AppError> {
    let stored: AboutOrder = app.load_setting(KEY).await?.unwrap_or_default();
    Ok(AboutOrder {
        order: tidy(&stored.order),
    })
}

/// Saves the streamer's order, tidied.
///
/// # Errors
/// Fails when the database fails.
pub async fn save(app: &App, actor: &str, order: &[String]) -> Result<AboutOrder, AppError> {
    let tidied = AboutOrder { order: tidy(order) };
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
        assert_eq!(tidy(&[]), owned(&CARDS));
    }

    #[test]
    fn unknown_and_repeated_cards_go_and_missing_ones_come_back_near_their_neighbours() {
        let order = owned(&["site_qr", "channel", "nonsense", "channel", "cinema"]);
        let tidied = tidy(&order);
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
}
