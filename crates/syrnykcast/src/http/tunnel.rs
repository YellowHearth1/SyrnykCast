//! The tunnel door (В-738): a listener on loopback that only the site's own `cloudflared` uses.
//!
//! Cloudflare ends TLS on its servers and tells the origin who the visitor is in its own headers.
//! Anyone can send those headers, so they are believed only for requests that arrive through this
//! listener: it is reachable only from this computer, and the owner points the tunnel at it and at
//! nothing else. Requests to the public listener or to the owner's local door that carry the same
//! headers get nothing special from them (the local door refuses them outright).

use super::ApiError;
use crate::app::App;
use axum::Router;
use axum::extract::{ConnectInfo, Request};
use axum::http::HeaderMap;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

/// The visitor's address as Cloudflare saw it.
pub const CONNECTING_IP: &str = "cf-connecting-ip";
/// The visitor's country as Cloudflare places it.
pub const IP_COUNTRY: &str = "cf-ipcountry";
/// Present on every request Cloudflare forwards; used to spot a tunnel aimed at the wrong port.
pub const RAY: &str = "cf-ray";

tokio::task_local! {
    /// Set while a request that came through the site's own tunnel is served.
    static VIA_TUNNEL: ();
}

/// True when the current request arrived through the tunnel door.
#[must_use]
pub fn on_tunnel_door() -> bool {
    VIA_TUNNEL.try_with(|()| ()).is_ok()
}

/// True when a request carries Cloudflare's forwarding headers.
#[must_use]
pub fn came_through_cloudflare(headers: &HeaderMap) -> bool {
    headers.contains_key(CONNECTING_IP) || headers.contains_key(RAY)
}

/// The visitor's address from `CF-Connecting-IP`, which always holds exactly one address.
#[must_use]
pub fn visitor_address(headers: &HeaderMap) -> Option<IpAddr> {
    headers
        .get(CONNECTING_IP)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The visitor's country from `CF-IPCountry`. Cloudflare's own codes `XX` (no data) and `T1` (Tor)
/// are not countries, so they give none; the address check still runs for such requests.
#[must_use]
pub fn visitor_country(headers: &HeaderMap) -> Option<[u8; 2]> {
    let value = headers.get(IP_COUNTRY)?.to_str().ok()?.trim();
    if value.eq_ignore_ascii_case("XX") || value.eq_ignore_ascii_case("T1") {
        return None;
    }
    crate::geo::country_code(value)
}

async fn guard(request: Request, next: Next) -> Response {
    let from_this_computer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|info| info.0.ip().to_canonical().is_loopback());
    if !from_this_computer {
        return ApiError::Forbidden.into_response();
    }
    VIA_TUNNEL.scope((), next.run(request)).await
}

/// The whole public site as the tunnel delivers it.
pub fn router(app: Arc<App>) -> Router {
    super::router(app).layer(middleware::from_fn(guard))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn the_visitor_address_is_one_address_or_none() {
        assert_eq!(
            visitor_address(&headers(&[(CONNECTING_IP, "192.0.2.10")])),
            Some("192.0.2.10".parse().unwrap())
        );
        assert_eq!(
            visitor_address(&headers(&[(CONNECTING_IP, " 2001:db8::7 ")])),
            Some("2001:db8::7".parse().unwrap())
        );
        assert_eq!(
            visitor_address(&headers(&[(CONNECTING_IP, "192.0.2.10, 198.51.100.1")])),
            None
        );
        assert_eq!(visitor_address(&headers(&[])), None);
    }

    #[test]
    fn tor_and_unknown_are_not_countries() {
        assert_eq!(
            visitor_country(&headers(&[(IP_COUNTRY, "UA")])),
            Some(*b"UA")
        );
        assert_eq!(
            visitor_country(&headers(&[(IP_COUNTRY, "ru")])),
            Some(*b"RU")
        );
        assert_eq!(visitor_country(&headers(&[(IP_COUNTRY, "XX")])), None);
        assert_eq!(visitor_country(&headers(&[(IP_COUNTRY, "T1")])), None);
        assert_eq!(visitor_country(&headers(&[(IP_COUNTRY, "Ukraine")])), None);
    }

    #[test]
    fn cloudflare_requests_are_recognised() {
        assert!(came_through_cloudflare(&headers(&[(RAY, "8f0c-KBP")])));
        assert!(came_through_cloudflare(&headers(&[(
            CONNECTING_IP,
            "192.0.2.10"
        )])));
        assert!(!came_through_cloudflare(&headers(&[(
            "x-forwarded-for",
            "192.0.2.10"
        )])));
    }

    #[tokio::test]
    async fn the_flag_is_set_only_inside_the_door() {
        assert!(!on_tunnel_door());
        assert!(VIA_TUNNEL.scope((), async { on_tunnel_door() }).await);
    }
}
