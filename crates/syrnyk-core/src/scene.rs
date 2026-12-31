//! One page for OBS with everything that stands on the stream screen (requirements В-705, В-709):
//! the chat, the goals, the poll and the alerts share one browser source of [`SCENE`] pixels, and the
//! streamer places each of them there to the pixel, resizes it and turns it.
//!
//! The rules here only keep numbers in range and fill in what is missing; `web/assets/scene.js` draws
//! the page and `web/assets/admin-scene-editor.js` is the constructor. Alerts keep the places of their
//! own settings (`crate::alerts`), so the scene only says whether they are on it.

use crate::alerts::{Hold, Place, SCENE};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

/// Width of an element, pixels of the scene.
pub const WIDTH_RANGE: RangeInclusive<u32> = 160..=1920;
/// Height of the chat's column, pixels of the scene.
pub const HEIGHT_RANGE: RangeInclusive<u32> = 120..=1080;

/// Room between an element and the edge of the scene at its first place.
const EDGE: i32 = 32;

/// What can stand on the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Widget {
    /// The chat of every platform, as on `/chat-overlay`.
    Chat,
    /// The channel goals and fundraisers, as on `/goals-overlay`.
    Goals,
    /// The poll and the bets, as on `/votes-overlay`.
    Votes,
}

impl Widget {
    /// Every element, in the order the panel lists them.
    pub const ALL: [Self; 3] = [Self::Chat, Self::Goals, Self::Votes];

    /// Where the element stands while nobody has moved it: the chat in the lower left corner, the
    /// goals above it and the poll on the right, so the middle of the top is free for alerts.
    #[must_use]
    pub const fn home(self) -> Stand {
        let (x, y, hold_x, hold_y, width, height) = match self {
            Self::Chat => (EDGE, SCENE.1 - EDGE, Hold::Start, Hold::End, 440, Some(600)),
            Self::Goals => (EDGE, EDGE, Hold::Start, Hold::Start, 480, None),
            Self::Votes => (SCENE.0 - EDGE, EDGE, Hold::End, Hold::Start, 480, None),
        };
        Stand {
            on: true,
            place: Place {
                x,
                y,
                hold_x,
                hold_y,
                scale: 100,
                rotate: 0,
            },
            width,
            height,
        }
    }
}

/// One element of the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stand {
    /// Whether it is on the page at all; an element that is off loads nothing.
    pub on: bool,
    /// Where it stands.
    pub place: Place,
    /// Its width before [`Place::scale`], pixels of the scene.
    pub width: u32,
    /// Its height; only the chat has one, the others are as tall as what they show.
    #[serde(default)]
    pub height: Option<u32>,
}

/// What stands on the page for OBS and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneSettings {
    /// Every element; after [`normalize`] none is missing.
    pub widgets: BTreeMap<Widget, Stand>,
    /// Alerts, with the look, the sound and the places of «Сповіщення».
    pub alerts: bool,
    /// The wall of emoji over the whole scene, as on `/emotes`.
    pub emotes: bool,
}

impl Default for SceneSettings {
    fn default() -> Self {
        Self {
            widgets: Widget::ALL
                .into_iter()
                .map(|widget| (widget, widget.home()))
                .collect(),
            alerts: true,
            emotes: false,
        }
    }
}

/// Brings every number into range and adds elements a request or an older version left out, so a page
/// always gets a whole scene.
#[must_use]
pub fn normalize(mut settings: SceneSettings) -> SceneSettings {
    for widget in Widget::ALL {
        let home = widget.home();
        let stand = settings.widgets.entry(widget).or_insert(home);
        stand.place = stand.place.kept_in_range();
        stand.width = stand.width.clamp(*WIDTH_RANGE.start(), *WIDTH_RANGE.end());
        stand.height = home.height.map(|usual| {
            stand
                .height
                .unwrap_or(usual)
                .clamp(*HEIGHT_RANGE.start(), *HEIGHT_RANGE.end())
        });
    }
    settings
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_first_scene_is_whole_and_already_normal() {
        let first = SceneSettings::default();
        assert_eq!(first.widgets.len(), Widget::ALL.len());
        assert_eq!(normalize(first.clone()), first);
        assert_eq!(
            normalize(serde_json::from_str("{}").unwrap()),
            first,
            "a site that stored nothing yet"
        );
    }

    #[test]
    fn numbers_are_brought_into_range_and_missing_elements_come_back() {
        let sent = r#"{"alerts": false, "widgets": {
            "chat": {"on": true, "place": {"x": -50, "y": 9000, "hold_x": "end", "hold_y": "middle", "scale": 1, "rotate": 999}, "width": 5, "height": 99999},
            "goals": {"on": false, "place": {"x": 10, "y": 20, "hold_x": "start", "hold_y": "start", "scale": 100}, "width": 9999, "height": 300}}}"#;
        let scene = normalize(serde_json::from_str(sent).unwrap());
        let chat = scene.widgets[&Widget::Chat];
        assert_eq!((chat.place.x, chat.place.y), (0, SCENE.1));
        assert_eq!((chat.place.scale, chat.place.rotate), (30, 180));
        assert_eq!((chat.width, chat.height), (160, Some(1080)));
        let goals = scene.widgets[&Widget::Goals];
        assert!(!goals.on);
        assert_eq!(
            (goals.width, goals.height),
            (1920, None),
            "goals are as tall as their list"
        );
        assert_eq!(scene.widgets[&Widget::Votes], Widget::Votes.home());
        assert!(!scene.alerts);
    }

    #[test]
    fn an_unknown_element_is_refused() {
        assert!(
            serde_json::from_str::<SceneSettings>(r#"{"widgets": {"camera": {"on": true}}}"#)
                .is_err()
        );
    }
}
