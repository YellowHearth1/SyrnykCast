//! Protocol versions and the registry of cipher suites (docs/MESSENGER-PROTOCOL.md, section 3.3).
//!
//! Every envelope, key package and certificate names its protocol version and its cipher suite.
//! The registry lists, for each protocol version, the suites that may be used. Anything outside it
//! is refused with a reason; there is no "what do you support" negotiation, so an attacker can
//! never talk two devices down to a weaker suite.
//!
//! Decision 18 of the specification (section 9): development runs on suite 0x0017, because the
//! MLS library has it; the protocol is switched on for people only with the hybrid suite 0x0014.
//! After that switch 0x0017 is no longer accepted, so conversations cannot fall back to it.

use crate::Error;

/// A version of the Lystuvalka protocol as written on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProtocolVersion(pub u16);

impl ProtocolVersion {
    /// Version 1, the first one, specified in docs/MESSENGER-PROTOCOL.md.
    pub const V1: Self = Self(1);
}

/// An MLS cipher suite number (the IANA "MLS Cipher Suites" registry and
/// `draft-ietf-mls-pq-ciphersuites`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CipherSuite(pub u16);

impl CipherSuite {
    /// `MLS_192_MLKEM1024P384_AES256GCM_SHA384_P384`: hybrid ML-KEM-1024 + P-384 key exchange,
    /// ECDSA P-384 signatures. The suite people get (decision 18).
    pub const MLKEM1024_P384_HYBRID: Self = Self(0x0014);
    /// `MLS_192_MLKEM1024_AES256GCM_SHA384_P384`: ML-KEM-1024 key exchange only, ECDSA P-384
    /// signatures. For development until 0x0014 is available (decision 18).
    pub const MLKEM1024_P384: Self = Self(0x0017);
}

/// Who the software is running for. It decides which suites of the registry are accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Deployment {
    /// Development and tests (slices 1–7 of the specification): the development suite and the
    /// launch suite, so that moving conversations from one to the other can be tested.
    Development,
    /// Switched on for people (slice 8): the launch suite only.
    Public,
}

/// Why a suite is in the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuiteStage {
    /// Allowed while the protocol is developed, refused once it is switched on for people.
    Development,
    /// The suite the protocol is switched on with; a condition of the launch (decision 18).
    Launch,
}

/// How a device signs MLS messages with a suite: the scheme decides what a device key in a
/// certificate must look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignatureScheme {
    /// `ecdsa_secp384r1_sha384`; the public key is an uncompressed SEC1 point (RFC 9420, 5.1.1).
    EcdsaP384Sha384,
}

/// One entry of the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuiteEntry {
    /// The protocol version the entry belongs to.
    pub version: ProtocolVersion,
    /// The cipher suite.
    pub suite: CipherSuite,
    /// Why the suite is listed.
    pub stage: SuiteStage,
    /// How devices sign with it.
    pub signature: SignatureScheme,
}

/// The registry. A suite or version that is not here does not exist for this software.
pub const REGISTRY: &[SuiteEntry] = &[
    SuiteEntry {
        version: ProtocolVersion::V1,
        suite: CipherSuite::MLKEM1024_P384,
        stage: SuiteStage::Development,
        signature: SignatureScheme::EcdsaP384Sha384,
    },
    SuiteEntry {
        version: ProtocolVersion::V1,
        suite: CipherSuite::MLKEM1024_P384_HYBRID,
        stage: SuiteStage::Launch,
        signature: SignatureScheme::EcdsaP384Sha384,
    },
];

impl Deployment {
    /// Whether a suite of the given stage may be used here.
    fn accepts(self, stage: SuiteStage) -> bool {
        match (self, stage) {
            (Self::Development, _) | (Self::Public, SuiteStage::Launch) => true,
            (Self::Public, SuiteStage::Development) => false,
        }
    }
}

/// Checks a version and a suite read from the wire and returns their registry entry.
///
/// An unknown version is refused before the suite is looked at, so the caller can tell the person
/// to update the app; a known version with a suite outside the registry, or with a development
/// suite on software switched on for people, is refused as not allowed.
pub fn check_suite(
    version: ProtocolVersion,
    suite: CipherSuite,
    deployment: Deployment,
) -> Result<&'static SuiteEntry, Error> {
    if !REGISTRY.iter().any(|entry| entry.version == version) {
        return Err(Error::UnsupportedVersion(version.0));
    }
    REGISTRY
        .iter()
        .find(|entry| entry.version == version && entry.suite == suite)
        .filter(|entry| deployment.accepts(entry.stage))
        .ok_or(Error::SuiteNotAllowed {
            version: version.0,
            suite: suite.0,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_accepts_both_suites_of_version_1() {
        for suite in [
            CipherSuite::MLKEM1024_P384,
            CipherSuite::MLKEM1024_P384_HYBRID,
        ] {
            assert!(check_suite(ProtocolVersion::V1, suite, Deployment::Development).is_ok());
        }
    }

    #[test]
    fn public_deployment_refuses_the_development_suite() {
        let refused = check_suite(
            ProtocolVersion::V1,
            CipherSuite::MLKEM1024_P384,
            Deployment::Public,
        );
        assert_eq!(
            refused,
            Err(Error::SuiteNotAllowed {
                version: 1,
                suite: 0x0017
            })
        );
        let launch = check_suite(
            ProtocolVersion::V1,
            CipherSuite::MLKEM1024_P384_HYBRID,
            Deployment::Public,
        );
        assert_eq!(launch.map(|entry| entry.stage), Ok(SuiteStage::Launch));
    }

    #[test]
    fn suites_outside_the_registry_are_refused_everywhere() {
        // 0x0001 is the classic X25519 suite of RFC 9420, 0x0022 the post-quantum one with
        // ML-DSA-87 signatures and no classic half, 0xffff the end of the private range.
        for suite in [0x0000, 0x0001, 0x0007, 0x0022, 0x0051, 0xffff] {
            for deployment in [Deployment::Development, Deployment::Public] {
                assert_eq!(
                    check_suite(ProtocolVersion::V1, CipherSuite(suite), deployment),
                    Err(Error::SuiteNotAllowed { version: 1, suite }),
                    "suite {suite:#06x} in {deployment:?}"
                );
            }
        }
    }

    #[test]
    fn unknown_versions_are_refused_before_the_suite() {
        for version in [0, 2, 0xffff] {
            assert_eq!(
                check_suite(
                    ProtocolVersion(version),
                    CipherSuite::MLKEM1024_P384,
                    Deployment::Development
                ),
                Err(Error::UnsupportedVersion(version))
            );
        }
    }
}
