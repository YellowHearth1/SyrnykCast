//! Why bytes, keys or signatures were refused.
//!
//! The messages are for logs and developers; the interface shows its own translated text for
//! each variant (for example "outdated version, update the app" for [`Error::UnsupportedVersion`]).

/// One of the three signatures of an identity key (docs/MESSENGER-PROTOCOL.md, section 2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Component {
    /// ML-DSA-87 (FIPS 204), lattices.
    MlDsa87,
    /// SLH-DSA-SHA2-256s (FIPS 205), hashes.
    SlhDsaSha2_256s,
    /// ECDSA on P-384 with SHA-384, the classic curve.
    EcdsaP384,
}

/// Everything this crate refuses.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The input ended in the middle of a field.
    #[error("{what}: the input ends too early")]
    Truncated {
        /// The field being read.
        what: &'static str,
    },
    /// A length prefix uses the reserved form or is longer than needed (RFC 9420, 2.1.2).
    #[error("{what}: malformed length")]
    BadLength {
        /// The field being read.
        what: &'static str,
    },
    /// A field or the whole input is longer than allowed.
    #[error("{what}: {length} bytes, more than the limit of {limit}")]
    TooLong {
        /// The field being read.
        what: &'static str,
        /// Its length.
        length: usize,
        /// The largest allowed length.
        limit: usize,
    },
    /// A key or signature has the wrong size for its algorithm.
    #[error("{what}: {length} bytes instead of {expected}")]
    WrongLength {
        /// The field being read.
        what: &'static str,
        /// Its length.
        length: usize,
        /// The length its algorithm has.
        expected: usize,
    },
    /// Bytes are left after the last field.
    #[error("{what}: {count} bytes after the end")]
    TrailingBytes {
        /// The structure being read.
        what: &'static str,
        /// How many bytes are left.
        count: usize,
    },
    /// A protocol version this software does not know; the person should update the app.
    #[error("protocol version {0} is not supported")]
    UnsupportedVersion(u16),
    /// A cipher suite outside the registry, or not allowed in this deployment.
    #[error("cipher suite {suite:#06x} is not allowed in protocol version {version}")]
    SuiteNotAllowed {
        /// The protocol version that was given.
        version: u16,
        /// The suite that was given.
        suite: u16,
    },
    /// An identity key algorithm this software does not know.
    #[error("identity algorithm {0:#06x} is not supported")]
    UnsupportedIdentityAlgorithm(u16),
    /// An envelope carries a payload type this software does not know.
    #[error("payload type {0} is not supported")]
    UnsupportedPayload(u8),
    /// A public key does not decode as a key of its algorithm.
    #[error("the {0:?} public key is invalid")]
    InvalidKey(Component),
    /// A signature does not decode, or is not in its one accepted form.
    #[error("the {0:?} signature is malformed")]
    MalformedSignature(Component),
    /// A signature does not verify. One forged component is enough to refuse the whole signature.
    #[error("the {0:?} signature does not verify")]
    BadSignature(Component),
    /// Signing failed inside the signature library.
    #[error("signing with {0:?} failed")]
    SigningFailed(Component),
    /// A certificate belongs to another identity than the one expected.
    #[error("the certificate belongs to another identity")]
    WrongIdentity,
    /// A certificate or a site key document was issued later than the given time allows.
    #[error("the certificate or document is dated in the future")]
    IssuedInFuture,
    /// A field holds a value outside its allowed form: a domain with capitals, a path without its
    /// leading slash, a flag that is neither 0 nor 1.
    #[error("{0}: not in its allowed form")]
    InvalidField(&'static str),
    /// A site key document is for another domain than the one it was fetched from, or a request
    /// says it comes from another site than the document's.
    #[error("the document or request belongs to another domain")]
    WrongDomain,
    /// A site key document names a new key, but the key remembered for the domain did not sign it
    /// over.
    #[error("the new site key is not handed over by the remembered one")]
    NoHandover,
    /// A request between sites was sent too long before or after the receiving site's clock.
    #[error("the request time is outside the allowed window")]
    StaleRequest,
    /// A request was signed after its site's working key expired.
    #[error("the working key of the site has expired")]
    WorkingKeyExpired,
    /// A request between sites was already accepted once.
    #[error("the request was already received")]
    Replayed,
    /// The replay guard is full of requests still inside their window; the sender tries later.
    #[error("too many requests in the time window")]
    ReplayGuardFull,
}
