//! The owner's local door: a second listener that answers only on this computer.
//!
//! First-run setup and, by default, everything the owner does happen here, so none of it is
//! reachable from the internet. The reverse proxy is never pointed at this port. In a container
//! the port is published on the host's loopback address only, and connections then arrive from the
//! network gateway, which other containers cannot pretend to be.

use super::ApiError;
use crate::app::App;
use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::header;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

tokio::task_local! {
    /// Origin of the request being served through the local door.
    static LOCAL_ORIGIN: String;
}

/// True when this request arrived through the local door.
#[must_use]
pub fn on_local_door() -> bool {
    LOCAL_ORIGIN.try_with(|_| ()).is_ok()
}

/// True when the request comes from this computer, or the whole site lives on it.
#[must_use]
pub fn is_local(app: &App) -> bool {
    app.config.is_local_development() || on_local_door()
}

/// The origin browsers use for the current request.
#[must_use]
pub fn request_origin(app: &App) -> String {
    LOCAL_ORIGIN
        .try_with(Clone::clone)
        .unwrap_or_else(|_| app.config.origin())
}

/// Accepts only loopback names, which stops pages using DNS rebinding to reach this port.
fn is_loopback_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        match rest.split_once(']') {
            Some((name, tail)) if tail.is_empty() || tail.starts_with(':') => name,
            _ => return false,
        }
    } else {
        host.split(':').next().unwrap_or_default()
    };
    name.eq_ignore_ascii_case("localhost") || name == "127.0.0.1" || name == "::1"
}

fn is_allowed_peer(peer: IpAddr, gateway: Option<IpAddr>) -> bool {
    peer.to_canonical().is_loopback() || Some(peer.to_canonical()) == gateway
}

async fn guard(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip());
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .filter(|host| is_loopback_host(host))
        .map(str::to_owned);
    // A tunnel pointed at this port by mistake would hand the owner's door to the internet; its
    // requests carry Cloudflare's headers and are refused (В-738).
    let allowed = peer.is_some_and(|peer| is_allowed_peer(peer, app.config.local_gateway))
        && !super::tunnel::came_through_cloudflare(request.headers());
    match host {
        Some(host) if allowed => {
            LOCAL_ORIGIN
                .scope(format!("http://{host}"), next.run(request))
                .await
        }
        _ => ApiError::Forbidden.into_response(),
    }
}

/// The whole site as seen through the local door.
pub fn router(app: Arc<App>) -> Router {
    super::router(Arc::clone(&app)).layer(middleware::from_fn_with_state(app, guard))
}

/// Reads the default gateway from the text of `/proc/net/route`.
#[must_use]
pub fn parse_default_gateway(route_table: &str) -> Option<IpAddr> {
    route_table.lines().skip(1).find_map(|line| {
        let mut fields = line.split_ascii_whitespace();
        let destination = fields.nth(1)?;
        let gateway = fields.next()?;
        if destination != "00000000" {
            return None;
        }
        // The kernel prints the address in host byte order; Linux targets here are little-endian.
        let value = u32::from_str_radix(gateway, 16).ok()?;
        Some(IpAddr::V4(Ipv4Addr::from(value.swap_bytes())))
    })
}

/// The server runs in a container, where a port also has to be published to be reached.
#[must_use]
pub fn in_container() -> bool {
    std::env::var_os("SYRNYKCAST_IN_CONTAINER").is_some()
}

/// The address connections from the host arrive from, when running in a container.
///
/// Must be called before the filesystem is restricted.
#[must_use]
pub fn container_gateway() -> Option<IpAddr> {
    if !in_container() {
        return None;
    }
    parse_default_gateway(&std::fs::read_to_string("/proc/net/route").ok()?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_names_pass() {
        for good in [
            "localhost:8081",
            "LOCALHOST",
            "127.0.0.1:8081",
            "[::1]:8081",
            "[::1]",
        ] {
            assert!(is_loopback_host(good), "{good}");
        }
        for bad in [
            "stream.example.ua",
            "localhost.evil.example:8081",
            "127.0.0.1.evil.example",
            "192.168.1.10:8081",
            "[::1]evil",
            "",
        ] {
            assert!(!is_loopback_host(bad), "{bad}");
        }
    }

    #[test]
    fn only_this_computer_may_connect() {
        let gateway: IpAddr = "172.18.0.1".parse().unwrap();
        assert!(is_allowed_peer("127.0.0.1".parse().unwrap(), None));
        assert!(is_allowed_peer("::1".parse().unwrap(), None));
        assert!(is_allowed_peer("::ffff:127.0.0.1".parse().unwrap(), None));
        assert!(is_allowed_peer(gateway, Some(gateway)));
        assert!(!is_allowed_peer(gateway, None));
        assert!(
            !is_allowed_peer("172.18.0.7".parse().unwrap(), Some(gateway)),
            "a neighbour"
        );
        assert!(!is_allowed_peer(
            "192.168.1.20".parse().unwrap(),
            Some(gateway)
        ));
    }

    #[test]
    fn the_gateway_is_read_from_the_route_table() {
        // 0112A8C0-style fields as printed by the kernel; 010012AC is 172.18.0.1.
        let table = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
                     eth0\t00000000\t010012AC\t0003\t0\t0\t0\t00000000\n\
                     eth0\t000012AC\t00000000\t0001\t0\t0\t0\t0000FFFF\n";
        assert_eq!(
            parse_default_gateway(table),
            Some("172.18.0.1".parse().unwrap())
        );
        assert_eq!(parse_default_gateway("Iface Destination Gateway\n"), None);
    }

    #[test]
    fn requests_outside_the_door_are_not_local() {
        assert!(!on_local_door());
    }
}
