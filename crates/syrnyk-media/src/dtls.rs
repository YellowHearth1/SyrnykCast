//! The encryption handshake (DTLS) of every connection with one configuration for all.
//!
//! The provider that comes with str0m builds the configuration anew for each connection, and each time
//! the library then proves that every algorithm works: it agrees on keys, signs and verifies. That took
//! as long as the handshake itself, on the thread that sends the video to everybody, so a crowd that
//! comes at once held the picture up for those who already watched. The library makes a configuration to
//! be shared by all connections; here it is proved once.

use dimpl::{Config, Dtls};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use str0m::crypto::dtls::{
    DtlsCert, DtlsImplError, DtlsInstance, DtlsOutput, DtlsProvider, DtlsVersion, ProtocolVersion,
};
use str0m::crypto::{CryptoError, CryptoProvider};

/// Makes the relay's connections use the shared configuration. Installing twice is harmless: only the
/// first provider is kept.
pub(crate) fn install() {
    static SHARED: SharedConfig = SharedConfig(Mutex::new(None));
    let provider = CryptoProvider {
        dtls_provider: &SHARED,
        ..str0m::crypto::from_feature_flags()
    };
    provider.install_process_default();
}

/// The configuration with the packet size it was made for.
type Made = (Option<usize>, Arc<Config>);

#[derive(Debug)]
struct SharedConfig(Mutex<Option<Made>>);

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Connection")
    }
}

impl SharedConfig {
    /// The configuration for packets of `mtu` bytes. Every connection asks for the same size.
    fn config(&self, mtu: Option<usize>) -> Result<Arc<Config>, CryptoError> {
        let mut made = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((for_mtu, config)) = made.as_ref()
            && *for_mtu == mtu
        {
            return Ok(Arc::clone(config));
        }
        // ICE has proved that the viewer is at the address by then, so the handshake needs no cookie.
        let mut builder = Config::builder().use_server_cookie(false);
        if let Some(mtu) = mtu {
            builder = builder.mtu(mtu);
        }
        let config = Arc::new(
            builder
                .build()
                .map_err(|error| CryptoError::Other(error.to_string()))?,
        );
        *made = Some((mtu, Arc::clone(&config)));
        Ok(config)
    }
}

impl DtlsProvider for SharedConfig {
    fn generate_certificate(&self) -> Option<DtlsCert> {
        dimpl::certificate::generate_self_signed_certificate().ok()
    }

    fn new_dtls(
        &self,
        cert: &DtlsCert,
        now: Instant,
        version: DtlsVersion,
        mtu: Option<usize>,
    ) -> Result<Box<dyn DtlsInstance>, CryptoError> {
        let config = self.config(mtu)?;
        let cert = cert.clone();
        let connection = match version {
            DtlsVersion::Dtls12 => Dtls::new_12(config, cert, now),
            DtlsVersion::Dtls13 => Dtls::new_13(config, cert, now),
            DtlsVersion::Auto => Dtls::new_auto(config, cert, now),
            _ => return Err(CryptoError::Other(format!("no DTLS version {version}"))),
        };
        Ok(Box::new(Connection(connection)))
    }
}

struct Connection(Dtls);

impl DtlsInstance for Connection {
    fn set_active(&mut self, active: bool) {
        self.0.set_active(active);
    }

    fn handle_packet(&mut self, packet: &[u8]) -> Result<(), DtlsImplError> {
        self.0.handle_packet(packet)
    }

    fn poll_output<'a>(&mut self, buf: &'a mut [u8]) -> DtlsOutput<'a> {
        self.0.poll_output(buf)
    }

    fn handle_timeout(&mut self, now: Instant) -> Result<(), DtlsImplError> {
        self.0.handle_timeout(now)
    }

    fn send_application_data(&mut self, data: &[u8]) -> Result<usize, DtlsImplError> {
        self.0.send_application_data(data)
    }

    fn is_active(&self) -> bool {
        self.0.is_active()
    }

    fn protocol_version(&self) -> Option<ProtocolVersion> {
        self.0.protocol_version()
    }

    fn is_closing(&self) -> bool {
        self.0.is_closing()
    }

    fn is_closed(&self) -> bool {
        self.0.is_closed()
    }

    fn close(&mut self) -> Result<(), DtlsImplError> {
        self.0.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_of_one_packet_size_share_a_configuration() {
        let shared = SharedConfig(Mutex::new(None));
        let first = shared.config(Some(1150)).unwrap();
        assert!(Arc::ptr_eq(&first, &shared.config(Some(1150)).unwrap()));
        let other = shared.config(Some(1200)).unwrap();
        assert_eq!((first.mtu(), other.mtu()), (1150, 1200));
        assert!(!other.use_server_cookie());
    }
}
