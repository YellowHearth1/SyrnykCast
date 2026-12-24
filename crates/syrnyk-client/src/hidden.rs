//! What a person never wants to see in the app's shared list of streamers (В-320): channels,
//! games and topics, as the unwanted-twitch extension hides them on Twitch. The list is the app's
//! own, so hiding needs no tricks with someone else's page; nothing leaves the device.

use serde::{Deserialize, Serialize};

use crate::directory::Listing;

/// Most entries of one kind; a list this long is already a filter of its own.
pub const MAX_ENTRIES: usize = 500;
/// Longest entry, in characters; game names and topics are far shorter.
pub const MAX_CHARS: usize = 200;

/// What to hide, by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// One channel, by its site's origin.
    Channel,
    /// A game or category, by its name.
    Game,
    /// A topic the streamer gave the channel.
    Topic,
}

/// Hidden channels, games and topics. Games and topics compare without case and spaces at the
/// ends, as people write them differently.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hidden {
    /// Sites' origins, `https://…`.
    pub channels: Vec<String>,
    /// Games or categories.
    pub games: Vec<String>,
    /// Topics, without a leading `#`.
    pub topics: Vec<String>,
}

/// Why an entry was refused. Messages are shown in the app.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HiddenError {
    /// Empty or too long.
    #[error("Що приховати, має бути від 1 до 200 символів.")]
    Bad,
    /// The list of this kind is full.
    #[error("Приховано вже 500 таких записів: покажіть якийсь, щоб додати новий.")]
    Full,
}

/// The form entries are kept and compared in.
fn normal(kind: Kind, value: &str) -> String {
    let value = value.trim();
    match kind {
        Kind::Channel => value.trim_end_matches('/').to_owned(),
        Kind::Game => value.to_lowercase(),
        Kind::Topic => value.trim_start_matches('#').trim().to_lowercase(),
    }
}

impl Hidden {
    fn list_mut(&mut self, kind: Kind) -> &mut Vec<String> {
        match kind {
            Kind::Channel => &mut self.channels,
            Kind::Game => &mut self.games,
            Kind::Topic => &mut self.topics,
        }
    }

    /// Hides or shows again one entry. Hiding twice or showing what is not hidden changes
    /// nothing.
    ///
    /// # Errors
    /// Fails on an empty or too long entry, or when the kind's list is full.
    pub fn set(&mut self, kind: Kind, value: &str, hide: bool) -> Result<(), HiddenError> {
        let value = normal(kind, value);
        if value.is_empty() || value.chars().count() > MAX_CHARS {
            return Err(HiddenError::Bad);
        }
        let list = self.list_mut(kind);
        let known = list.iter().position(|entry| *entry == value);
        match (hide, known) {
            (true, None) if list.len() >= MAX_ENTRIES => return Err(HiddenError::Full),
            (true, None) => list.push(value),
            (false, Some(index)) => {
                list.remove(index);
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether the list shows this streamer: not when the channel, its game or any of its
    /// topics is hidden.
    #[must_use]
    pub fn hides(&self, listing: &Listing) -> bool {
        let game = normal(Kind::Game, &listing.game);
        self.channels
            .contains(&normal(Kind::Channel, &listing.site))
            || (!game.is_empty() && self.games.contains(&game))
            || listing
                .topics
                .iter()
                .any(|topic| self.topics.contains(&normal(Kind::Topic, topic)))
    }

    /// Whether nothing is hidden.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.channels.is_empty() && self.games.is_empty() && self.topics.is_empty()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn streamer(site: &str, game: &str, topics: &[&str]) -> Listing {
        Listing {
            site: site.to_owned(),
            game: game.to_owned(),
            topics: topics.iter().map(|&topic| topic.to_owned()).collect(),
            ..Listing::default()
        }
    }

    #[test]
    fn a_hidden_channel_game_or_topic_hides_the_streamer() {
        let mut hidden = Hidden::default();
        let olena = streamer(
            "https://olena.example.ua",
            "Stardew Valley",
            &["затишне", "ферма"],
        );
        assert!(!hidden.hides(&olena));
        hidden.set(Kind::Topic, " #Ферма ", true).unwrap();
        assert!(hidden.hides(&olena));
        hidden.set(Kind::Topic, "ферма", false).unwrap();
        assert!(!hidden.hides(&olena));
        hidden.set(Kind::Game, "stardew valley", true).unwrap();
        assert!(hidden.hides(&olena));
        assert!(!hidden.hides(&streamer("https://taras.example.ua", "Factorio", &[])));
        hidden = Hidden::default();
        hidden
            .set(Kind::Channel, "https://olena.example.ua/", true)
            .unwrap();
        assert!(hidden.hides(&olena));
        assert!(!hidden.hides(&streamer("https://taras.example.ua", "", &[])));
    }

    #[test]
    fn a_streamer_without_a_game_is_not_hidden_by_an_empty_one() {
        let hidden = Hidden {
            games: vec![String::new()],
            ..Hidden::default()
        };
        assert!(!hidden.hides(&streamer("https://olena.example.ua", "", &[])));
    }

    #[test]
    fn entries_are_kept_once_and_within_limits() {
        let mut hidden = Hidden::default();
        hidden.set(Kind::Game, "Factorio", true).unwrap();
        hidden.set(Kind::Game, " factorio ", true).unwrap();
        assert_eq!(hidden.games, ["factorio"]);
        hidden.set(Kind::Game, "Minecraft", false).unwrap();
        assert_eq!(hidden.games, ["factorio"]);
        assert_eq!(hidden.set(Kind::Topic, "  # ", true), Err(HiddenError::Bad));
        assert_eq!(
            hidden.set(Kind::Topic, &"а".repeat(MAX_CHARS + 1), true),
            Err(HiddenError::Bad)
        );
        for index in 0..MAX_ENTRIES {
            hidden
                .set(Kind::Topic, &format!("тема {index}"), true)
                .unwrap();
        }
        assert_eq!(
            hidden.set(Kind::Topic, "ще одна", true),
            Err(HiddenError::Full)
        );
        // Showing again still works on a full list.
        hidden.set(Kind::Topic, "тема 0", false).unwrap();
        hidden.set(Kind::Topic, "ще одна", true).unwrap();
    }
}
