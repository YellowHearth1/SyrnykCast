//! The Lystuvalka messaging protocol without I/O (requirement В-715,
//! docs/MESSENGER-PROTOCOL.md, section 6.1).
//!
//! Bytes, time and randomness go in; bytes and results come out. Nothing here touches the
//! network, the disk or the clock, so the SyrnykCast server, its app and the future Lystuvalka app
//! call the same code, and the crate can move to its own repository by moving its folder.
//!
//! Slice 1 of the specification (section 8):
//! - [`registry`]: protocol versions and the cipher suites each allows; anything else is refused
//!   without negotiating down (section 3.3, decision 18);
//! - [`IdentitySecret`] and [`IdentityPublicKey`]: the identity key of a person, ML-DSA-87 +
//!   SLH-DSA-SHA2-256s + ECDSA P-384, valid only when all three signatures verify (section 2.1);
//! - [`IdentityId`]: SHA-384 of the canonical public key, the one thing that says who someone is;
//! - [`DeviceCertificate`]: a device key signed by the identity key;
//! - [`Envelope`]: what the relay carries, with its protocol version and cipher suite.
//!
//! From slice 5: [`site`], the site key, its signed document and the signed requests one
//! SyrnykCast site sends another (section 4.2).
//! From slice 6: [`SafetyCode`], the 60 digits two people compare to check each other's key
//! (section 2.5).
//!
//! Everything is encoded in the TLS presentation language, as MLS is (RFC 9420, section 2.1).

mod certificate;
mod codec;
mod envelope;
mod error;
mod identity;
pub mod registry;
mod safety_code;
pub mod site;

pub use certificate::{ALLOWED_CLOCK_SKEW_SECS, CertificateRef, DeviceCertificate};
pub use envelope::{Envelope, MAX_ENVELOPE_LEN, PayloadType};
pub use error::{Component, Error};
pub use identity::{
    IdentityAlgorithm, IdentityId, IdentityPublicKey, IdentitySecret, IdentitySignature,
};
pub use registry::{CipherSuite, Deployment, ProtocolVersion};
pub use safety_code::{SAFETY_CODE_DIGITS, SAFETY_CODE_GROUP, SafetyCode};
