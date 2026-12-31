//! The first answer of the encryption handshake, without waiting for the browser to pick a path.
//!
//! The relay answers the checks of a path and makes none of its own (ICE-lite), so the ICE library
//! sends nothing until the browser has named the path it picked. A browser names it in the next check
//! of a path that works already. Chromium sends its first three checks about 50 ms apart and the next
//! one about a second later: when the way there and back takes more than about 100 ms, all three are
//! gone before an answer comes. The browser begins the handshake at once, and the answer to it waited
//! that second for nothing.
//!
//! A path that works may be used before one is picked (RFC 8445, section 12.1), and a browser begins
//! the handshake where it got an answer to its check, so there the way is open in both directions. The
//! last check of that path is then repeated to the library as the browser's choice. What the browser
//! picks itself comes later and counts as ever.

use std::net::SocketAddr;
use str0m::ice::{StunMessage, TransId};
use str0m::net::Protocol;

/// Paths remembered for one connection. A browser checks one for each of its networks.
const MOST_PATHS: usize = 8;

/// A check the browser made of one path.
struct Check {
    source: SocketAddr,
    proto: Protocol,
    username: String,
    id: TransId,
    tie_breaker: u64,
    priority: u32,
}

/// The checks of a connection whose browser has not picked a path yet.
#[derive(Default)]
pub(crate) struct FirstPath {
    checks: Vec<Check>,
    picked: bool,
}

impl FirstPath {
    /// Looks at a packet the connection has accepted. When it begins the handshake before a path is
    /// picked, returns the check that picks the path it came by, for the library to read first.
    pub(crate) fn pick(
        &mut self,
        packet: &[u8],
        source: SocketAddr,
        proto: Protocol,
        password: impl FnOnce() -> String,
    ) -> Option<Vec<u8>> {
        if self.picked {
            return None;
        }
        // The first byte tells the protocols apart (RFC 7983).
        match *packet.first()? {
            0..=3 => {
                self.remember(packet, source, proto);
                None
            }
            20..=63 => {
                let at = self
                    .checks
                    .iter()
                    .position(|check| check.source == source && check.proto == proto)?;
                let check = self.checks.swap_remove(at);
                self.settle();
                check.as_choice(&password())
            }
            _ => None,
        }
    }

    fn remember(&mut self, packet: &[u8], source: SocketAddr, proto: Protocol) {
        let Ok(message) = StunMessage::parse(packet) else {
            return;
        };
        if !message.is_binding_request() {
            return;
        }
        if message.use_candidate() {
            self.settle();
            return;
        }
        let (Some((ours, theirs)), Some(tie_breaker), Some(priority)) = (
            message.split_username(),
            message.ice_controlling(),
            message.prio(),
        ) else {
            return;
        };
        self.checks
            .retain(|check| check.source != source || check.proto != proto);
        if self.checks.len() == MOST_PATHS {
            self.checks.remove(0);
        }
        self.checks.push(Check {
            source,
            proto,
            username: format!("{ours}:{theirs}"),
            id: message.trans_id(),
            tie_breaker,
            priority,
        });
    }

    fn settle(&mut self) {
        self.picked = true;
        self.checks = Vec::new();
    }
}

impl Check {
    /// The same check with the browser's choice in it, signed as the browser signs.
    fn as_choice(&self, password: &str) -> Option<Vec<u8>> {
        let hmac = str0m::crypto::from_feature_flags().sha1_hmac_provider;
        let mut packet = vec![0; 1200];
        let length = StunMessage::binding_request(
            &self.username,
            self.id,
            true,
            self.tie_breaker,
            self.priority,
            true,
        )
        .to_bytes(Some(password.as_bytes()), &mut packet, |key, parts| {
            hmac.sha1_hmac(key, parts)
        })
        .ok()?;
        packet.truncate(length);
        Some(packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "a password of the test";
    const HELLO: [u8; 13] = [22; 13];

    fn address(port: u16) -> SocketAddr {
        SocketAddr::from(([192, 0, 2, 10], port))
    }

    fn check(priority: u32, picks: bool) -> Vec<u8> {
        let id = TransId::new();
        let hmac = str0m::crypto::from_feature_flags().sha1_hmac_provider;
        let mut packet = vec![0; 300];
        let length = StunMessage::binding_request("ours:theirs", id, true, 77, priority, picks)
            .to_bytes(Some(PASSWORD.as_bytes()), &mut packet, |key, parts| {
                hmac.sha1_hmac(key, parts)
            })
            .unwrap();
        packet.truncate(length);
        packet
    }

    fn pick(path: &mut FirstPath, packet: &[u8], port: u16, proto: Protocol) -> Option<Vec<u8>> {
        path.pick(packet, address(port), proto, || PASSWORD.to_owned())
    }

    #[test]
    fn the_path_of_the_handshake_is_picked_once() {
        let mut path = FirstPath::default();
        let udp = Protocol::Udp;
        assert!(pick(&mut path, &check(5, false), 1000, udp).is_none());
        assert!(pick(&mut path, &check(6, false), 2000, udp).is_none());
        let last = check(7, false);
        assert!(pick(&mut path, &last, 2000, udp).is_none());
        assert!(
            pick(&mut path, &HELLO, 3000, udp).is_none(),
            "a path nobody checked"
        );
        assert!(
            pick(&mut path, &HELLO, 2000, Protocol::Tcp).is_none(),
            "the same address over TCP is another path"
        );

        let choice = pick(&mut path, &HELLO, 2000, udp).expect("the handshake began here");
        let (choice, last) = (
            StunMessage::parse(&choice).unwrap(),
            StunMessage::parse(&last).unwrap(),
        );
        assert!(choice.use_candidate() && choice.is_binding_request());
        assert_eq!(choice.split_username(), Some(("ours", "theirs")));
        assert_eq!(choice.trans_id(), last.trans_id());
        assert_eq!(
            (choice.prio(), choice.ice_controlling()),
            (Some(7), Some(77))
        );
        let hmac = str0m::crypto::from_feature_flags().sha1_hmac_provider;
        assert!(choice.verify(PASSWORD.as_bytes(), |key, parts| {
            hmac.sha1_hmac(key, parts)
        }));

        assert!(pick(&mut path, &check(8, false), 1000, udp).is_none());
        assert!(pick(&mut path, &HELLO, 1000, udp).is_none(), "only once");
        assert!(path.checks.is_empty());
    }

    #[test]
    fn the_browsers_own_choice_needs_no_help() {
        let mut path = FirstPath::default();
        pick(&mut path, &check(5, false), 1000, Protocol::Udp);
        pick(&mut path, &check(5, true), 1000, Protocol::Udp);
        assert!(pick(&mut path, &HELLO, 1000, Protocol::Udp).is_none());
        assert!(path.picked && path.checks.is_empty());
    }

    #[test]
    fn a_connection_remembers_few_paths() {
        let mut path = FirstPath::default();
        for port in 1000..1100 {
            pick(&mut path, &check(5, false), port, Protocol::Udp);
        }
        assert_eq!(path.checks.len(), MOST_PATHS);
        assert!(pick(&mut path, &[], 1099, Protocol::Udp).is_none());
        assert!(pick(&mut path, &[0, 1, 0], 1099, Protocol::Udp).is_none());
        assert!(pick(&mut path, &HELLO, 1099, Protocol::Udp).is_some());
    }
}
