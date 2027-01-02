//! The address the video is announced on, kept true while the server runs.
//!
//! After a power cut the computer starts sooner than the router: no name resolves yet and no network
//! card has an address. The server used to look once, at its start, so it announced the video on an
//! address nobody could reach, and until the next restart the chat worked and the picture did not.
//! Now it looks again until it knows, and from time to time after that, because the router may give
//! the computer another address and the owner's name may move. With dynamic DNS that is
//! [`crate::dyndns`]'s work, and behind a VPS the address never changes.

use crate::app::App;
use crate::config::{Config, DyndnsProvider};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

/// How often an unknown address is looked for.
const UNTIL_KNOWN: Duration = Duration::from_secs(5);
/// How often a known one is checked.
const AFTERWARDS: Duration = Duration::from_secs(60);

/// The address of the network card that leads outside. Connecting a UDP socket sends nothing; it
/// only asks the system which card would be used.
fn own_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then_some(address)
}

/// Every address the video may be announced on now, the best first; empty while none is known.
/// Resolving a name may take seconds, so this runs on a thread of its own once the server works.
fn known_now(config: &Config) -> Vec<IpAddr> {
    if let Some(name) = &config.media.announce {
        let found = name.to_socket_addrs().into_iter().flatten();
        return found.map(|a| a.ip()).filter(IpAddr::is_ipv4).collect();
    }
    let bound = config.media.udp_bind.ip();
    if bound.is_unspecified() {
        own_address().into_iter().collect()
    } else {
        vec![bound]
    }
}

/// The address at the start: the configured one when it resolves, the computer's own otherwise.
#[must_use]
pub fn at_start(config: &Config) -> SocketAddr {
    let configured = config.media.announce.as_deref();
    let port = configured
        .and_then(|name| name.rsplit_once(':')?.1.parse().ok())
        .unwrap_or_else(|| config.media.udp_bind.port());
    let address = known_now(config).first().copied().or_else(|| {
        if let Some(name) = configured {
            tracing::warn!(
                name,
                "the address for video does not resolve yet; looking again"
            );
        }
        own_address()
    });
    SocketAddr::new(address.unwrap_or(IpAddr::from([127, 0, 0, 1])), port)
}

/// The address to move to, if any. A name with several addresses gives them in any order, so the
/// current one stays while it is among them.
fn next(current: Option<IpAddr>, found: &[IpAddr]) -> Option<IpAddr> {
    let first = *found.first()?;
    let stays = current.is_some_and(|current| found.contains(&current));
    (!stays).then_some(first)
}

/// Looks for the address again and again and tells the relay when it changes. Broadcasts and
/// viewers already connected keep the one they have.
pub async fn run(app: Arc<App>) {
    if app.config.dyndns.provider != DyndnsProvider::None || crate::vps_relay::in_use(&app.config) {
        return;
    }
    let mut current = None;
    loop {
        let asked = Arc::clone(&app);
        let found = tokio::task::spawn_blocking(move || known_now(&asked.config));
        let found = found.await.unwrap_or_default();
        if let Some(address) = next(current, &found) {
            app.media.set_announce_ip(address);
            tracing::info!(%address, "video is announced on this address");
            current = Some(address);
        }
        let pause = if current.is_none() || found.is_empty() {
            UNTIL_KNOWN
        } else {
            AFTERWARDS
        };
        tokio::time::sleep(pause).await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_address_changes_only_when_the_current_one_is_gone() {
        let [home, other, new] = [10, 20, 30].map(|last| IpAddr::from([192, 0, 2, last]));
        assert_eq!(next(None, &[]), None, "the router is not up yet");
        assert_eq!(next(None, &[home, other]), Some(home));
        assert_eq!(next(Some(home), &[other, home]), None);
        assert_eq!(
            next(Some(home), &[]),
            None,
            "a break of DNS changes nothing"
        );
        assert_eq!(next(Some(home), &[new]), Some(new));
    }

    #[test]
    fn a_name_that_does_not_resolve_keeps_its_port() {
        let started = |media: &str| {
            let text = format!("base_url = \"https://stream.example.ua\"\n[media]\n{media}\n");
            let config = Config::parse(&text).unwrap();
            (known_now(&config).len(), at_start(&config).to_string())
        };
        let named = started("announce = \"192.0.2.10:3478\"");
        assert_eq!(named, (1, "192.0.2.10:3478".to_owned()));
        let (known, address) = started("announce = \"stream.invalid:3478\"");
        assert!(known == 0 && address.ends_with(":3478"), "{address}");
        let bound = started("udp_bind = \"192.0.2.7:8189\"");
        assert_eq!(bound, (1, "192.0.2.7:8189".to_owned()));
    }
}
