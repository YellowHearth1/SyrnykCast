//! Why OBS does not come on air. OBS itself says little more than «not connected», and the server knows
//! the rest: somebody came with another stream key, nothing of the video reached the media port, or it
//! did and no encrypted connection followed. The team sees it in the studio at once; it lives in memory.

use crate::app::{App, ServerEvent};
use crate::config::MediaConfig;
use serde::Serialize;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use syrnyk_bridge::now_ms;
use syrnyk_media::relay::NoWay;

/// How long a trouble is told of: later it is about another evening. The relay and the page keep to the
/// same time.
const TOLD_MS: i64 = 10 * 60 * 1000;
/// Wrong keys within this time of each other are told of as one.
const KEY_AGAIN_MS: i64 = 60 * 1000;

/// What stopped a broadcaster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Why {
    /// It named a stream key that is not the site's.
    Key,
    /// Nothing came to the media port: the port is closed on the way.
    Port {
        /// The port viewers and OBS are told to use.
        port: u16,
    },
    /// Packets came, but no encrypted connection followed.
    Handshake,
}

/// The last broadcaster that did not come on air.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Trouble {
    /// When it came, Unix milliseconds.
    pub at: i64,
    /// What stopped it.
    #[serde(flatten)]
    pub why: Why,
}

/// What the door knows now.
#[derive(Default)]
pub struct ObsDoor(Mutex<Option<Trouble>>);

impl ObsDoor {
    /// The trouble to show, if any.
    #[must_use]
    pub fn now(&self) -> Option<Trouble> {
        let known = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.filter(|trouble| now_ms().saturating_sub(trouble.at) < TOLD_MS)
    }

    /// Whether something changed.
    fn set(&self, trouble: Option<Trouble>) -> bool {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *known, trouble) != trouble
    }
}

/// Another stream key was named. The broadcast that is on goes on, and nobody is told of strangers then.
pub(crate) fn wrong_key(app: &App) {
    let at = now_ms();
    if !app.media.status().borrow().live && worth_telling(app.obs_door.now(), at) {
        tell(app, Some(Trouble { at, why: Why::Key }));
    }
}

/// OBS tries again every few seconds, and a stranger may try for hours: a wrong key is told of once in
/// a while, and never in place of a trouble of somebody who had the right one.
fn worth_telling(known: Option<Trouble>, at: i64) -> bool {
    known.is_none_or(|known| known.why == Why::Key && at.saturating_sub(known.at) >= KEY_AGAIN_MS)
}

fn tell(app: &App, trouble: Option<Trouble>) {
    if !app.obs_door.set(trouble) {
        return;
    }
    match trouble.map(|trouble| trouble.why) {
        Some(Why::Key) => tracing::warn!("OBS named another stream key"),
        Some(Why::Port { port }) => {
            tracing::warn!(
                port,
                "OBS was let in, but nothing of its video reached the media port"
            );
        }
        Some(Why::Handshake) => {
            tracing::warn!(
                "OBS was let in and sends packets, but no encrypted connection followed"
            );
        }
        None => {}
    }
    app.publish(ServerEvent::ObsDoor { trouble });
}

/// The port OBS is told to send the video to: the announced one, which a container or a router may
/// lead to another.
fn media_port(config: &MediaConfig) -> u16 {
    let announced = config.announce.as_deref().and_then(|address| {
        let port = address.parse::<SocketAddr>().map(|address| address.port());
        port.ok()
            .or_else(|| address.rsplit_once(':')?.1.parse().ok())
    });
    announced.unwrap_or_else(|| config.udp_bind.port())
}

fn of_relay(told: NoWay, port: u16) -> Trouble {
    Trouble {
        at: i64::try_from(told.at_ms).unwrap_or(i64::MAX),
        why: if told.heard {
            Why::Handshake
        } else {
            Why::Port { port }
        },
    }
}

/// Follows the relay: tells of a broadcaster that did not come through, and forgets every trouble once
/// one came on air.
pub async fn run(app: Arc<App>) {
    let port = media_port(&app.config.media);
    let mut status = app.media.status();
    let mut before = None;
    loop {
        let (live, no_way) = {
            let now = status.borrow_and_update();
            (now.live, now.no_way)
        };
        if live {
            tell(&app, None);
        } else if no_way != before {
            tell(&app, no_way.map(|told| of_relay(told, port)));
        }
        before = no_way;
        if status.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_port_is_the_one_obs_is_told_of() {
        let config = |announce: Option<&str>| MediaConfig {
            udp_bind: "0.0.0.0:3478".parse().unwrap(),
            announce: announce.map(str::to_owned),
            ..MediaConfig::default()
        };
        for (announce, port) in [
            (None, 3478),
            (Some("192.0.2.10:8189"), 8189),
            (Some("stream.example.ua:8189"), 8189),
            (Some("stream.example.ua"), 3478),
        ] {
            assert_eq!(media_port(&config(announce)), port, "{announce:?}");
        }
    }

    #[test]
    fn a_trouble_is_told_for_a_while() {
        let door = ObsDoor::default();
        let trouble = |ago: i64| {
            Some(Trouble {
                at: now_ms() - ago,
                why: Why::Key,
            })
        };
        assert!(door.set(trouble(1000)));
        assert!(door.now().is_some());
        door.set(trouble(TOLD_MS));
        assert_eq!(door.now(), None);
        door.set(None);
        assert!(!door.set(None), "nothing new");
    }

    #[test]
    fn strangers_with_wrong_keys_neither_flood_nor_hide_the_rest() {
        let known = |why| Some(Trouble { at: 1_000, why });
        assert!(worth_telling(None, 1_000));
        assert!(!worth_telling(known(Why::Key), 5_000));
        assert!(worth_telling(known(Why::Key), 1_000 + KEY_AGAIN_MS));
        for why in [Why::Port { port: 3478 }, Why::Handshake] {
            assert!(!worth_telling(known(why), 1_000 + KEY_AGAIN_MS), "{why:?}");
        }
    }

    #[test]
    fn pages_read_it_in_one_piece() {
        let told = of_relay(
            NoWay {
                at_ms: 7,
                heard: false,
            },
            3478,
        );
        assert_eq!(
            serde_json::to_value(told).unwrap(),
            serde_json::json!({ "at": 7, "why": "port", "port": 3478 })
        );
    }
}
