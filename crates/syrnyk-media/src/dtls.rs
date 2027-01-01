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
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use str0m::crypto::dtls::SrtpProfile;

    #[test]
    fn connections_of_one_packet_size_share_a_configuration() {
        let shared = SharedConfig(Mutex::new(None));
        let first = shared.config(Some(1150)).unwrap();
        assert!(Arc::ptr_eq(&first, &shared.config(Some(1150)).unwrap()));
        let other = shared.config(Some(1200)).unwrap();
        assert_eq!((first.mtu(), other.mtu()), (1150, 1200));
        assert!(!other.use_server_cookie());
    }

    fn openssl(arguments: &[&str]) -> std::io::Result<std::process::Output> {
        std::process::Command::new("openssl")
            .args(arguments)
            .stdin(std::process::Stdio::null())
            .output()
    }

    /// Lets OpenSSL shake hands with the relay's side the way the WebRTC library of OBS does: it
    /// begins, names its curve and its list of ciphers and brings a certificate of its own. Returns
    /// the chosen encryption of the video and what the relay saw of the certificate.
    fn handshake(folder: &std::path::Path, curve: &str, offered: &str) -> (SrtpProfile, Vec<u8>) {
        let (private, certificate) = (folder.join("key.pem"), folder.join("cert.pem"));
        let (private, certificate) = (private.to_str().unwrap(), certificate.to_str().unwrap());
        let made = openssl(&[
            "req",
            "-x509",
            "-nodes",
            "-subj",
            "/CN=obs",
            "-newkey",
            "ec",
            "-pkeyopt",
            &format!("ec_paramgen_curve:{curve}"),
            "-keyout",
            private,
            "-out",
            certificate,
        ])
        .unwrap();
        assert!(made.status.success(), "{made:?}");

        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(std::time::Duration::from_millis(20)))
            .unwrap();
        let address = socket.local_addr().unwrap().to_string();
        let mut obs = std::process::Command::new("openssl")
            .args(["s_client", "-dtls1_2", "-connect", &address])
            .args([
                "-cert",
                certificate,
                "-key",
                private,
                "-groups",
                "P-256:P-384",
            ])
            .args(["-cipher", "ALL:!LOW:!EXP:!RC4:!MD5:@STRENGTH"])
            .args(["-use_srtp", offered])
            // It ends when its input does, so the input stays open.
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();

        let shared = SharedConfig(Mutex::new(None));
        let own = shared.generate_certificate().unwrap();
        let now = Instant::now();
        let mut relay = shared
            .new_dtls(&own, now, DtlsVersion::Auto, Some(1200))
            .unwrap();
        relay.set_active(false);
        relay.handle_timeout(now).unwrap();
        let (mut profile, mut seen, mut connected) = (None, Vec::new(), false);
        let mut peer = None;
        while now.elapsed() < std::time::Duration::from_secs(10) {
            let mut packet = [0_u8; 2000];
            if let Ok((length, from)) = socket.recv_from(&mut packet) {
                peer = Some(from);
                relay.handle_packet(&packet[..length]).unwrap();
            }
            relay.handle_timeout(Instant::now()).unwrap();
            let mut room = vec![0_u8; 4000];
            loop {
                match relay.poll_output(&mut room) {
                    DtlsOutput::Packet(answer) => {
                        socket.send_to(answer, peer.unwrap()).unwrap();
                    }
                    DtlsOutput::Timeout(_) => break,
                    DtlsOutput::Connected => connected = true,
                    DtlsOutput::PeerCert(certificate) => seen = certificate.to_vec(),
                    DtlsOutput::KeyingMaterial(_, chosen) => profile = Some(chosen),
                    _ => {}
                }
            }
            if connected && profile.is_some() {
                break;
            }
        }
        let _ = obs.kill();
        let _ = obs.wait();
        (profile.expect("the handshake did not end"), seen)
    }

    #[test]
    fn openssl_as_in_obs_shakes_hands_with_the_relay() {
        if openssl(&["version"]).is_err() {
            eprintln!("no OpenSSL here; skipped");
            return;
        }
        let folder = std::env::temp_dir().join(format!("syrnyk-dtls-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // The library has no RSA; WebRTC programs bring a certificate on one of these curves. Older ones
        // know only the second way to encrypt the video.
        let old = "SRTP_AES128_CM_SHA1_80";
        for (curve, offered, chosen) in [
            ("prime256v1", old, SrtpProfile::AES128_CM_SHA1_80),
            ("secp384r1", old, SrtpProfile::AES128_CM_SHA1_80),
            (
                "prime256v1",
                "SRTP_AEAD_AES_128_GCM:SRTP_AES128_CM_SHA1_80",
                SrtpProfile::AEAD_AES_128_GCM,
            ),
        ] {
            let (profile, certificate) = handshake(&folder, curve, offered);
            assert_eq!(profile, chosen, "{curve}");
            assert!(!certificate.is_empty());
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
