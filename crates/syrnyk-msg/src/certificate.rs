//! The device certificate: "device D belongs to person I, made at time T"
//! (docs/MESSENGER-PROTOCOL.md, sections 2.1 and 2.3).
//!
//! ```text
//! struct {
//!     uint16 protocol_version;
//!     uint16 cipher_suite;
//!     IdentityPublicKey identity;
//!     opaque device_signature_key<V>;    // the device's MLS signature key for the suite
//!     uint64 issued_at;                  // Unix time, seconds
//! } DeviceCertificateContent;
//!
//! struct {
//!     DeviceCertificateContent content;
//!     IdentitySignature signature;       // label "DeviceCertificate", over the content
//! } DeviceCertificate;
//! ```
//!
//! The certificate carries the whole identity public key, so anyone who knows the person's
//! identifier (from a QR code or a safety number) can check it with nothing else. It is large
//! (about 37 KB, mostly the SLH-DSA signature), so an MLS leaf holds only its
//! [`CertificateRef`]; a device downloads each certificate once and keeps it.

use crate::codec::{Reader, Writer};
use crate::identity::{IdentityPublicKey, IdentitySecret, IdentitySignature, ref_hash};
use crate::registry::{CipherSuite, Deployment, ProtocolVersion, SignatureScheme, check_suite};
use crate::{Component, Error, IdentityId};

/// The label the identity key signs certificates with.
const CERTIFICATE_LABEL: &str = "DeviceCertificate";

/// How far ahead of the checking device's clock a certificate may be dated: ten minutes.
///
/// Phone and computer clocks drift by seconds to minutes; a certificate made on a device whose
/// clock runs a little ahead must still be accepted. A date further ahead is a wrong clock, and
/// the person is told to fix it rather than getting a certificate that only works later.
pub const ALLOWED_CLOCK_SKEW_SECS: u64 = 600;

/// The longest device key any planned suite uses: an ML-DSA-87 public key (2592 bytes), the
/// signature key of suite 0x0022. Longer keys are refused before they are looked at.
const MAX_DEVICE_KEY_LEN: usize = 2592;

/// The SHA-384 reference to a certificate that goes into an MLS leaf instead of the certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CertificateRef(pub [u8; 48]);

/// A device certificate whose structure, suite and device key are valid. Whether the identity
/// really signed it is checked by [`DeviceCertificate::verify`].
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceCertificate {
    version: ProtocolVersion,
    suite: CipherSuite,
    identity: IdentityPublicKey,
    device_key: Vec<u8>,
    issued_at: u64,
    /// The encoded content exactly as signed.
    content: Vec<u8>,
    signature: IdentitySignature,
}

/// Checks that a device key has the form the suite's signature scheme requires.
fn check_device_key(scheme: SignatureScheme, key: &[u8]) -> Result<(), Error> {
    match scheme {
        SignatureScheme::EcdsaP384Sha384 => {
            // RFC 9420 (5.1.1): an ECDSA key is an uncompressed SEC1 point.
            if key.len() != 97 || key[0] != 0x04 {
                return Err(Error::InvalidKey(Component::EcdsaP384));
            }
            p384::ecdsa::VerifyingKey::from_sec1_bytes(key)
                .map(|_| ())
                .map_err(|_| Error::InvalidKey(Component::EcdsaP384))
        }
    }
}

fn encode_content(
    version: ProtocolVersion,
    suite: CipherSuite,
    identity: &IdentityPublicKey,
    device_key: &[u8],
    issued_at: u64,
) -> Result<Vec<u8>, Error> {
    let mut writer = Writer::new();
    writer.u16(version.0);
    writer.u16(suite.0);
    writer.fixed(identity.encode());
    writer.vector(device_key)?;
    writer.u64(issued_at);
    Ok(writer.finish())
}

impl DeviceCertificate {
    /// Signs a certificate for a new device with the person's identity key.
    pub fn issue(
        identity: &IdentitySecret,
        version: ProtocolVersion,
        suite: CipherSuite,
        device_key: &[u8],
        issued_at: u64,
        deployment: Deployment,
    ) -> Result<Self, Error> {
        let entry = check_suite(version, suite, deployment)?;
        check_device_key(entry.signature, device_key)?;
        let content = encode_content(version, suite, identity.public_key(), device_key, issued_at)?;
        let signature = identity.sign(CERTIFICATE_LABEL, &content)?;
        Ok(Self {
            version,
            suite,
            identity: identity.public_key().clone(),
            device_key: device_key.to_vec(),
            issued_at,
            content,
            signature,
        })
    }

    /// Reads a certificate from untrusted bytes. The version and suite are checked first, then
    /// the keys and the form of the signature; the signature itself is checked by
    /// [`DeviceCertificate::verify`].
    pub fn decode(bytes: &[u8], deployment: Deployment) -> Result<Self, Error> {
        let mut reader = Reader::new(bytes);
        let version = ProtocolVersion(reader.u16("certificate version")?);
        let suite = CipherSuite(reader.u16("certificate cipher suite")?);
        let entry = check_suite(version, suite, deployment)?;
        let identity = IdentityPublicKey::read(&mut reader)?;
        let device_key = reader.vector("device key", MAX_DEVICE_KEY_LEN)?.to_vec();
        check_device_key(entry.signature, &device_key)?;
        let issued_at = reader.u64("certificate time")?;
        let content_len = bytes.len() - reader.rest().len();
        let signature = IdentitySignature::read(&mut reader)?;
        reader.finish("device certificate")?;
        Ok(Self {
            version,
            suite,
            identity,
            device_key,
            issued_at,
            content: bytes[..content_len].to_vec(),
            signature,
        })
    }

    /// Writes the certificate for the wire.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut writer = Writer::new();
        writer.fixed(&self.content);
        self.signature.write(&mut writer)?;
        Ok(writer.finish())
    }

    /// Checks that the certificate belongs to the person `expected` and that their identity key
    /// signed it (all three signatures), at the time `now` (Unix seconds).
    pub fn verify(&self, expected: &IdentityId, now: u64) -> Result<(), Error> {
        if self.identity.id() != *expected {
            return Err(Error::WrongIdentity);
        }
        if self.issued_at > now.saturating_add(ALLOWED_CLOCK_SKEW_SECS) {
            return Err(Error::IssuedInFuture);
        }
        self.identity
            .verify(CERTIFICATE_LABEL, &self.content, &self.signature)
    }

    /// The reference an MLS leaf carries instead of the whole certificate.
    pub fn reference(&self) -> Result<CertificateRef, Error> {
        Ok(CertificateRef(ref_hash(
            "DeviceCertificate",
            &self.encode()?,
        )?))
    }

    /// The protocol version.
    pub fn version(&self) -> ProtocolVersion {
        self.version
    }

    /// The cipher suite the device key is for.
    pub fn suite(&self) -> CipherSuite {
        self.suite
    }

    /// The identity public key that signed the certificate.
    pub fn identity(&self) -> &IdentityPublicKey {
        &self.identity
    }

    /// The device's MLS signature public key.
    pub fn device_key(&self) -> &[u8] {
        &self.device_key
    }

    /// When the certificate was made, in Unix seconds.
    pub fn issued_at(&self) -> u64 {
        self.issued_at
    }
}
