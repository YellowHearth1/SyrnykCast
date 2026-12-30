//! Keeps visitors' network addresses out of everything that lasts.
//!
//! The server has to know an address while it talks to someone, but it never needs to remember
//! one. Rate limits count requests per keyed fingerprint: the key is random, stays in memory and
//! is replaced every hour, after which old fingerprints mean nothing even to this program.

use crate::crypto::{CryptoError, random_bytes};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::net::IpAddr;
use tracing_subscriber::EnvFilter;

/// Bytes kept from each fingerprint; enough that two visitors never collide in practice.
pub const FINGERPRINT_BYTES: usize = 16;
/// How long one fingerprint key lives. Limits restart at the change, which is harmless.
pub const KEY_LIFETIME_MS: u64 = 60 * 60 * 1_000;
/// IPv6 networks hand one customer a whole /64, so that is what counts as one visitor.
const IPV6_NETWORK_BYTES: usize = 8;
/// Log level used when the operator has not chosen one.
const DEFAULT_LOG_LEVEL: &str = "info";
/// Libraries that print peer addresses at their detailed levels. These limits apply even when
/// the operator asks for debug output, so a troubleshooting session cannot record visitors.
const ADDRESS_SAFE_LOGS: [&str; 6] = [
    "str0m=error",
    "hyper=warn",
    "hyper_util=warn",
    "tower_http=warn",
    "axum=warn",
    "tungstenite=warn",
];

/// One visitor's rate-limit identity. It cannot be turned back into an address.
pub type Fingerprint = [u8; FINGERPRINT_BYTES];

/// The secret behind fingerprints.
pub struct FingerprintKey([u8; 32]);

impl FingerprintKey {
    /// Creates a new random key.
    ///
    /// # Errors
    /// Fails when the system random source is unavailable.
    pub fn generate() -> Result<Self, CryptoError> {
        Ok(Self(random_bytes::<32>()?))
    }

    /// Fingerprint of an address under this key.
    #[must_use]
    pub fn fingerprint(&self, address: IpAddr) -> Fingerprint {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.0)
            .unwrap_or_else(|_| unreachable!("HMAC accepts keys of any length"));
        match address.to_canonical() {
            IpAddr::V4(address) => mac.update(&address.octets()),
            IpAddr::V6(address) => mac.update(&address.octets()[..IPV6_NETWORK_BYTES]),
        }
        let digest = mac.finalize().into_bytes();
        let mut fingerprint = [0; FINGERPRINT_BYTES];
        fingerprint.copy_from_slice(&digest[..FINGERPRINT_BYTES]);
        fingerprint
    }
}

/// What the program logs: the operator's choice, minus anything that would record addresses.
#[must_use]
pub fn log_filter() -> EnvFilter {
    let mut filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_LEVEL));
    for directive in ADDRESS_SAFE_LOGS {
        if let Ok(directive) = directive.parse() {
            filter = filter.add_directive(directive);
        }
    }
    filter
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    /// Whether a log line, from `info!(` on, writes a value named like a visitor's address.
    fn writes_an_address(call: &str) -> bool {
        // Only what stands outside the quotes, up to the bracket that closes the line.
        let outside: String = call.split('"').step_by(2).collect();
        let mut depth = 0_i32;
        let end = outside.find(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            c == ')' && depth == 0
        });
        outside[..end.unwrap_or(outside.len())]
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|name| ["ip", "peer", "client", "client_ip", "visitor"].contains(&name))
    }

    fn sources(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                found.push(path);
            }
        }
    }

    /// The guide promises that the program writes no addresses into its log.
    #[test]
    fn no_log_line_of_the_program_carries_a_visitors_address() {
        assert!(writes_an_address(
            r#"info!(%ip, "a (short) line"); done(x)"#
        ));
        assert!(writes_an_address(
            r#"warn!(address = %peer.ip(), "a line");"#
        ));
        assert!(!writes_an_address(r#"info!(%error, "an ip"); let ip = 1;"#));
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        sources(&crates, &mut files);
        assert!(files.len() > 100, "{}", files.len());
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for call in text.split("tracing::").skip(1) {
                let logs = ["info!(", "warn!(", "error!(", "debug!(", "trace!("]
                    .iter()
                    .any(|level| call.starts_with(level));
                let start: String = call.chars().take(200).collect();
                assert!(
                    !logs || !writes_an_address(call),
                    "{}: {start}",
                    file.display()
                );
            }
        }
    }

    #[test]
    fn a_fingerprint_is_stable_only_under_one_key() {
        let first = FingerprintKey::generate().unwrap();
        let second = FingerprintKey::generate().unwrap();
        let visitor = address("203.0.113.7");
        assert_eq!(first.fingerprint(visitor), first.fingerprint(visitor));
        assert_ne!(first.fingerprint(visitor), second.fingerprint(visitor));
        assert_ne!(
            first.fingerprint(visitor),
            first.fingerprint(address("203.0.113.8"))
        );
    }

    #[test]
    fn matches_the_published_hmac_construction() {
        // Expected value computed separately with Python:
        // hmac.new(bytes(32), bytes([203, 0, 113, 7]), hashlib.sha256).hexdigest()[:32]
        let key = FingerprintKey([0; 32]);
        let hex: String = key
            .fingerprint(address("203.0.113.7"))
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(hex, "895ac7c122f378d7de6e95d3ae9f7331");
    }

    #[test]
    fn one_ipv6_customer_counts_once_and_mapped_addresses_match_ipv4() {
        let key = FingerprintKey::generate().unwrap();
        assert_eq!(
            key.fingerprint(address("2001:db8:1:2:aaaa::1")),
            key.fingerprint(address("2001:db8:1:2:bbbb::9"))
        );
        assert_ne!(
            key.fingerprint(address("2001:db8:1:2::1")),
            key.fingerprint(address("2001:db8:1:3::1"))
        );
        assert_eq!(
            key.fingerprint(address("::ffff:203.0.113.7")),
            key.fingerprint(address("203.0.113.7"))
        );
    }

    #[test]
    fn debug_logging_cannot_switch_on_address_output() {
        let filter = log_filter().to_string();
        for directive in ADDRESS_SAFE_LOGS {
            assert!(filter.contains(directive), "{directive} in {filter}");
        }
    }
}
