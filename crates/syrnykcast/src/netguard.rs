//! Outgoing requests to addresses chosen by users or administrators.
//!
//! A server that fetches arbitrary URLs can be tricked into reaching its own private network
//! (SSRF). This client resolves names itself and refuses every non-public address, so DNS tricks
//! and redirects to internal hosts fail at connection time.

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use url::{Host, Url};

/// Whole-request time limit.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Redirects followed before giving up.
const MAX_REDIRECTS: usize = 3;
/// Default size limit for fetched documents.
pub const MAX_DOCUMENT_BYTES: usize = 512 * 1024;

/// A guarded request failed.
#[derive(Debug, Error)]
pub enum GuardError {
    /// The address is not a public HTTPS location.
    #[error("адреса не є публічною адресою HTTPS")]
    Forbidden,
    /// The response was larger than allowed.
    #[error("відповідь завелика")]
    TooLarge,
    /// The server answered with an error status.
    #[error("сервер відповів кодом {0}")]
    Status(u16),
    /// Network failure.
    #[error("не вдалося отримати відповідь")]
    Network,
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || a == 10
        || a == 127
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..32).contains(&b))
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (18..20).contains(&b))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113))
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_public_v4(mapped);
    }
    let segments = ip.segments();
    // These forms carry or reach an IPv4 address, which would slip past the IPv4 rules above.
    let embeds_v4 = segments[0] == 0x0064 && segments[1] == 0xff9b;
    let v4_compatible = segments[..6].iter().all(|segment| *segment == 0);
    let six_to_four = segments[0] == 0x2002;
    let teredo = segments[0] == 0x2001 && segments[1] == 0;
    let documentation = (segments[0] == 0x2001 && segments[1] == 0x0db8)
        || (segments[0] == 0x3fff && segments[1] < 0x1000);
    let discard = segments[0] == 0x0100 && segments[1..4].iter().all(|segment| *segment == 0);
    !(ip.is_multicast()
        || (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] & 0xffc0) == 0xfec0
        || embeds_v4
        || v4_compatible
        || six_to_four
        || teredo
        || documentation
        || discard)
}

/// True for addresses reachable on the public internet.
#[must_use]
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

/// Checks a URL before any connection is made.
///
/// # Errors
/// Returns [`GuardError::Forbidden`] for non-HTTPS URLs, embedded credentials and private literals.
pub fn check_public_url(url: &Url) -> Result<(), GuardError> {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err(GuardError::Forbidden);
    }
    match url.host() {
        Some(Host::Ipv4(ip)) if is_public_v4(ip) => Ok(()),
        Some(Host::Ipv6(ip)) if is_public_v6(ip) => Ok(()),
        Some(Host::Domain(name)) if !is_local_name(name) => Ok(()),
        _ => Err(GuardError::Forbidden),
    }
}

fn is_local_name(name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    name == "localhost"
        || name.ends_with(".localhost")
        || name.ends_with(".local")
        || !name.contains('.')
}

struct PublicOnlyResolver;

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let host = name.as_str().to_owned();
            let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host, 0)).await?.collect();
            let public: Vec<SocketAddr> = addresses
                .into_iter()
                .filter(|a| is_public_ip(a.ip()))
                .collect();
            if public.is_empty() {
                return Err(Box::<dyn std::error::Error + Send + Sync>::from(
                    "no public address",
                ));
            }
            let addresses: Addrs = Box::new(public.into_iter());
            Ok(addresses)
        })
    }
}

/// HTTP client that can only reach the public internet.
#[derive(Clone)]
pub struct GuardedClient {
    client: reqwest::Client,
}

impl GuardedClient {
    /// Builds the client.
    ///
    /// # Errors
    /// Fails when the TLS backend cannot start.
    pub fn new() -> Result<Self, reqwest::Error> {
        let redirects = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS || check_public_url(attempt.url()).is_err()
            {
                attempt.stop()
            } else {
                attempt.follow()
            }
        });
        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(PublicOnlyResolver))
            // A proxy from the environment would resolve names itself, past the check above.
            .no_proxy()
            .redirect(redirects)
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(Duration::from_secs(5))
            .user_agent(concat!("SyrnykCast/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { client })
    }

    /// The underlying client, for requests whose URL passed [`check_public_url`].
    #[must_use]
    pub const fn inner(&self) -> &reqwest::Client {
        &self.client
    }

    /// Downloads a document with a size limit.
    ///
    /// # Errors
    /// Fails for forbidden addresses, network errors, bad statuses and oversized bodies.
    pub async fn fetch(
        &self,
        url: &Url,
        accept: &str,
        limit: usize,
    ) -> Result<Vec<u8>, GuardError> {
        check_public_url(url)?;
        let response = self
            .client
            .get(url.clone())
            .header(reqwest::header::ACCEPT, accept)
            .send()
            .await
            .map_err(|_| GuardError::Network)?;
        read_limited(response, limit).await
    }
}

/// Reads a successful response, stopping as soon as it grows past the limit.
///
/// # Errors
/// Fails for bad statuses, network errors and oversized bodies.
pub async fn read_limited(
    response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, GuardError> {
    if !response.status().is_success() {
        return Err(GuardError::Status(response.status().as_u16()));
    }
    read_capped(response, limit).await
}

/// Reads a response of any status, stopping as soon as it grows past the limit.
///
/// # Errors
/// Fails for network errors and oversized bodies.
pub async fn read_capped(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, GuardError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| GuardError::Network)? {
        if body.len() + chunk.len() > limit {
            return Err(GuardError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Answers from other services are small; a larger one is refused rather than held in memory,
/// because some of those servers are chosen by the streamer or by a viewer who signs in with
/// their own instance.
pub const MAX_ANSWER_BYTES: usize = 1024 * 1024;

/// Reads a JSON answer of any status, up to [`MAX_ANSWER_BYTES`].
///
/// # Errors
/// Fails for network errors, oversized bodies and text that is not that JSON.
pub async fn read_json<T: serde::de::DeserializeOwned>(
    response: reqwest::Response,
) -> Result<T, GuardError> {
    let body = read_capped(response, MAX_ANSWER_BYTES).await?;
    serde_json::from_slice(&body).map_err(|_| GuardError::Network)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn private_and_special_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:a00:1::",
            "2001:db8::1",
            "192.88.99.1",
            "::",
            "::127.0.0.1",
            "::a00:1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "fec0::1",
            "100::1",
            "3fff::1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111"] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn dangerous_urls_are_refused_before_connecting() {
        for url in [
            "http://example.org/",
            "https://localhost/",
            "https://127.0.0.1/",
            "https://[::1]/",
            "https://user:pw@example.org/",
            "https://intranet/",
            "https://printer.local/",
            "https://2130706433/",
            "https://0x7f.0.0.1/",
        ] {
            assert!(
                check_public_url(&Url::parse(url).unwrap()).is_err(),
                "{url}"
            );
        }
        assert!(
            check_public_url(&Url::parse("https://social.example.org/users/a").unwrap()).is_ok()
        );
    }

    #[tokio::test]
    async fn a_large_answer_is_refused_and_a_small_one_read() {
        let answer = |body: Vec<u8>| reqwest::Response::from(axum::http::Response::new(body));
        let small: serde_json::Value = read_json(answer(br#"{"ok":true}"#.to_vec())).await.unwrap();
        assert_eq!(small["ok"], true);
        let mut large = br#"{"x":""#.to_vec();
        large.resize(MAX_ANSWER_BYTES + 10, b'a');
        large.extend_from_slice(br#""}"#);
        assert!(matches!(
            read_json::<serde_json::Value>(answer(large)).await,
            Err(GuardError::TooLarge)
        ));
    }
}
