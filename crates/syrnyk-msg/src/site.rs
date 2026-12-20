//! Site keys and signed requests between SyrnykCast sites (docs/MESSENGER-PROTOCOL.md,
//! section 4.2, slice 5, requirement В-740).
//!
//! A site has two keys:
//!
//! - the **site key**, ML-DSA-87 + ECDSA P-384 (both must verify, as for a person's identity key,
//!   but without SLH-DSA, because a site signs more often). It signs rarely: the site key document
//!   and, through it, the working key;
//! - the **working key**, ECDSA P-384, which signs every request a site sends to another site, so
//!   a request carries a 96-byte signature instead of the 4.7 KB composite one.
//!
//! The **site key document** (`GET /api/v1/lystuvalka/site`) binds the two:
//!
//! ```text
//! struct {
//!     uint16 protocol_version;
//!     uint16 cipher_suites<V>;           // suites the site accepts, 2 bytes each
//!     opaque domain<V>;                  // where the document was fetched from
//!     SitePublicKey site_key;
//!     opaque working_key<V>;             // 97 bytes, uncompressed SEC1 point
//!     uint64 working_key_expires;        // Unix time, seconds
//!     opaque inbox<V>;                   // path of the inbox, "/api/v1/lystuvalka/inbox"
//!     uint8 proxy;                       // 1: the site sits behind a proxy (section 4.5)
//!     uint8 has_handover;
//!     Handover handover;                 // only when has_handover = 1, after a key change
//!     uint64 issued_at;
//! } SiteKeyDocumentContent;
//!
//! struct {
//!     opaque previous_site[48];          // SiteId of the old key
//!     SiteSignature signature;           // by the old key, label "SiteKeyHandover",
//! } Handover;                            // over domain<V> || new SitePublicKey
//!
//! struct {
//!     uint16 algorithm;                  // 0x0002
//!     opaque ml_dsa_87<V>;               // 2592 bytes
//!     opaque ecdsa_p384<V>;              // 97 bytes
//! } SitePublicKey;
//!
//! struct {
//!     opaque ml_dsa_87<V>;               // 4627 bytes
//!     opaque ecdsa_p384<V>;              // 96 bytes, low s
//! } SiteSignature;
//!
//! struct {
//!     SiteKeyDocumentContent content;
//!     SiteSignature signature;           // by the site key, label "SiteKeyDocument"
//! } SiteKeyDocument;
//! ```
//!
//! **A key change** (section 4.2): the new document carries a handover, the old key's signature
//! over the domain and the new key. A site that remembered the old key for this domain checks it
//! with [`VerifiedSite::check_handover`] and moves to the new key quietly; without a handover it
//! warns its owner instead. That memory is the server's.
//!
//! A request from site A to site B carries a [`RequestSignature`] (in a header; the server picks
//! the encoding). It holds only A's domain, the time and the signature: B rebuilds what was signed
//! from the method, path, host and body it actually received, so a signature cannot vouch for a
//! path or a body it was not made over.
//!
//! ```text
//! struct {
//!     opaque method<V>;
//!     opaque path<V>;
//!     opaque origin<V>;                  // domain of A
//!     opaque destination<V>;             // domain of B
//!     uint64 sent_at;
//!     opaque body_hash[48];              // RefHash("InboxBody", body)
//! } RequestContent;                      // label "InboxRequest", signed by the working key
//!
//! struct {
//!     uint16 protocol_version;
//!     opaque origin<V>;
//!     uint64 sent_at;
//!     opaque signature<V>;               // 96 bytes, r || s with low s
//! } RequestSignature;
//! ```
//!
//! B checks, in this order: the document is for the domain B fetched it from and the site key
//! signed it ([`SiteKeyDocument::verify`]); the request comes from that domain, is addressed to B,
//! was sent within [`REQUEST_WINDOW_SECS`] of B's clock and the working key was valid then
//! ([`VerifiedSite::check_request`]); it was not seen before ([`ReplayGuard`]). Which key a domain
//! had first, the list of blocked sites (В-736) and the size and rate limits are the server's,
//! because they need storage and come before any of this.

use std::collections::HashMap;

use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa87};
use p384::ecdsa as p384_ecdsa;
use rand_core::CryptoRng;

use crate::codec::{Reader, Writer};
use crate::identity::{
    MLDSA87_PUBLIC_LEN, MLDSA87_SIGNATURE_LEN, P384_PUBLIC_LEN, P384_SIGNATURE_LEN,
    labelled_content, ref_hash,
};
use crate::registry::{CipherSuite, ProtocolVersion};
use crate::{Component, Error};

/// The algorithm number of a site key: ML-DSA-87 + ECDSA P-384 with SHA-384. It shares its
/// numbering with [`crate::IdentityAlgorithm`], so a person's key is never read as a site's.
pub const SITE_ALGORITHM: u16 = 0x0002;

/// The algorithm number the working key signs requests under: ECDSA P-384 with SHA-384 alone.
pub const WORKING_KEY_ALGORITHM: u16 = 0x0003;

/// How far a request's time may be from the receiving site's clock, either way: five minutes, as
/// for messages of the shared chats (section 4.2). A request outside it is refused, so a captured
/// request cannot be sent again later, and the [`ReplayGuard`] needs to remember only this long.
pub const REQUEST_WINDOW_SECS: u64 = 300;

/// How far ahead of the checking site's clock a document may be dated: ten minutes, as for
/// device certificates (`ALLOWED_CLOCK_SKEW_SECS`).
pub const DOCUMENT_CLOCK_SKEW_SECS: u64 = 600;

/// The longest a working key may live after the document that names it: 90 days. A site makes a
/// new working key before then; a stolen one stops working by itself. [Decision of this slice;
/// the owner can change it.]
pub const MAX_WORKING_KEY_LIFETIME_SECS: u64 = 90 * 24 * 60 * 60;

/// The largest site key document accepted from another site, checked before it is read. The real
/// one is about 7.5 KB.
pub const MAX_SITE_DOCUMENT_LEN: usize = 16 * 1024;

/// The label the site key signs its document with.
const DOCUMENT_LABEL: &str = "SiteKeyDocument";
/// The label the old site key signs a handover to the new one with.
const HANDOVER_LABEL: &str = "SiteKeyHandover";
/// The label the working key signs requests with.
const REQUEST_LABEL: &str = "InboxRequest";

/// Limits on the text fields, so a forged length never makes a site read far.
const MAX_DOMAIN_LEN: usize = 253;
const MAX_PATH_LEN: usize = 2048;
const MAX_METHOD_LEN: usize = 16;
const MAX_SUITES: usize = 16;

/// The SHA-384 identifier of a site key. A domain can change hands; the identifier is what other
/// sites remember, block (В-736) and mark as verified (В-737).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SiteId(pub [u8; 48]);

/// Checks a domain: lower-case ASCII letters, digits, hyphens and dots, labels not empty and not
/// starting or ending with a hyphen, and an optional `:port`. An international domain comes in
/// its `xn--` form, so one site has one spelling and two documents cannot differ by case.
fn check_domain(domain: &str) -> Result<(), Error> {
    let (host, port) = match domain.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (domain, None),
    };
    let host_ok = !host.is_empty()
        && host.len() <= MAX_DOMAIN_LEN
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
    let port_ok = port.is_none_or(|port| {
        !port.is_empty()
            && port.len() <= 5
            && !port.starts_with('0')
            && port.bytes().all(|b| b.is_ascii_digit())
            && port.parse::<u16>().is_ok()
    });
    if host_ok && port_ok {
        Ok(())
    } else {
        Err(Error::InvalidField("domain"))
    }
}

/// Checks a path: it starts with `/` and holds visible ASCII only, so it reads the same to both
/// sites and to every proxy between them.
fn check_path(path: &str) -> Result<(), Error> {
    if path.starts_with('/')
        && path.len() <= MAX_PATH_LEN
        && path.bytes().all(|b| b.is_ascii_graphic())
    {
        Ok(())
    } else {
        Err(Error::InvalidField("path"))
    }
}

/// Checks an HTTP method: upper-case ASCII letters.
fn check_method(method: &str) -> Result<(), Error> {
    if !method.is_empty()
        && method.len() <= MAX_METHOD_LEN
        && method.bytes().all(|b| b.is_ascii_uppercase())
    {
        Ok(())
    } else {
        Err(Error::InvalidField("method"))
    }
}

/// Reads a text field that must be ASCII (the callers check its exact form).
fn read_text<'a>(
    reader: &mut Reader<'a>,
    what: &'static str,
    limit: usize,
) -> Result<&'a str, Error> {
    let bytes = reader.vector(what, limit)?;
    core::str::from_utf8(bytes)
        .ok()
        .filter(|text| text.is_ascii())
        .ok_or(Error::InvalidField(what))
}

/// Reads an uncompressed P-384 point; any other form is refused, so a key has one encoding.
fn read_p384_key(
    reader: &mut Reader<'_>,
    what: &'static str,
) -> Result<p384_ecdsa::VerifyingKey, Error> {
    let bytes = reader.exact_vector::<P384_PUBLIC_LEN>(what)?;
    if bytes[0] != 0x04 {
        return Err(Error::InvalidKey(Component::EcdsaP384));
    }
    p384_ecdsa::VerifyingKey::from_sec1_bytes(&bytes)
        .map_err(|_| Error::InvalidKey(Component::EcdsaP384))
}

/// Reads a P-384 signature in its one accepted form: `r || s` with `s` low, so a third party
/// cannot turn one valid signature into another.
fn read_p384_signature(reader: &mut Reader<'_>) -> Result<p384_ecdsa::Signature, Error> {
    let bytes = reader.exact_vector::<P384_SIGNATURE_LEN>("P-384 signature")?;
    p384_ecdsa::Signature::from_slice(&bytes)
        .ok()
        .filter(|signature| signature.normalize_s() == *signature)
        .ok_or(Error::MalformedSignature(Component::EcdsaP384))
}

/// The public half of a site key.
#[derive(Clone)]
pub struct SitePublicKey {
    ml_dsa: ml_dsa::VerifyingKey<MlDsa87>,
    ecdsa: p384_ecdsa::VerifyingKey,
    encoded: Vec<u8>,
    id: SiteId,
}

impl core::fmt::Debug for SitePublicKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SitePublicKey")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl PartialEq for SitePublicKey {
    fn eq(&self, other: &Self) -> bool {
        self.encoded == other.encoded
    }
}

impl Eq for SitePublicKey {}

impl SitePublicKey {
    fn from_parts(
        ml_dsa: ml_dsa::VerifyingKey<MlDsa87>,
        ecdsa: p384_ecdsa::VerifyingKey,
    ) -> Result<Self, Error> {
        let mut writer = Writer::new();
        writer.u16(SITE_ALGORITHM);
        writer.vector(&ml_dsa.encode())?;
        writer.vector(ecdsa.to_sec1_point(false).as_bytes())?;
        let encoded = writer.finish();
        let id = SiteId(ref_hash("Site", &encoded)?);
        Ok(Self {
            ml_dsa,
            ecdsa,
            encoded,
            id,
        })
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let algorithm = reader.u16("site key algorithm")?;
        if algorithm != SITE_ALGORITHM {
            return Err(Error::UnsupportedIdentityAlgorithm(algorithm));
        }
        let ml_dsa_bytes = reader.exact_vector::<MLDSA87_PUBLIC_LEN>("ML-DSA-87 public key")?;
        let ml_dsa_encoded = EncodedVerifyingKey::<MlDsa87>::try_from(&ml_dsa_bytes[..])
            .map_err(|_| Error::InvalidKey(Component::MlDsa87))?;
        let ml_dsa = ml_dsa::VerifyingKey::<MlDsa87>::decode(&ml_dsa_encoded);
        // The lattice key decodes from any bytes; re-encoding proves they were canonical.
        if ml_dsa.encode() != ml_dsa_encoded {
            return Err(Error::InvalidKey(Component::MlDsa87));
        }
        let ecdsa = read_p384_key(reader, "P-384 public key")?;
        Self::from_parts(ml_dsa, ecdsa)
    }

    /// The canonical encoding.
    pub fn encode(&self) -> &[u8] {
        &self.encoded
    }

    /// The site's identifier: SHA-384 of the canonical encoding, labelled as in RFC 9420 `RefHash`.
    pub fn id(&self) -> SiteId {
        self.id
    }
}

impl SitePublicKey {
    /// Checks a signature of this key: valid only when both halves verify; the error names the
    /// first that does not.
    fn verify(&self, label: &str, content: &[u8], signature: &SiteSignature) -> Result<(), Error> {
        use ml_dsa::signature::Verifier;
        let message = labelled_content(label, SITE_ALGORITHM, content)?;
        self.ml_dsa
            .verify(&message, &signature.ml_dsa)
            .map_err(|_| Error::BadSignature(Component::MlDsa87))?;
        self.ecdsa
            .verify(&message, &signature.ecdsa)
            .map_err(|_| Error::BadSignature(Component::EcdsaP384))
    }
}

/// A signature of a site key: both halves over the same labelled content.
#[derive(Clone, PartialEq)]
struct SiteSignature {
    ml_dsa: ml_dsa::Signature<MlDsa87>,
    ecdsa: p384_ecdsa::Signature,
}

impl core::fmt::Debug for SiteSignature {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SiteSignature").finish_non_exhaustive()
    }
}

impl SiteSignature {
    /// Reads both halves, each in its one accepted form.
    fn read(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let ml_dsa_bytes = reader.exact_vector::<MLDSA87_SIGNATURE_LEN>("ML-DSA-87 signature")?;
        let ml_dsa_encoded = EncodedSignature::<MlDsa87>::try_from(&ml_dsa_bytes[..])
            .map_err(|_| Error::MalformedSignature(Component::MlDsa87))?;
        let ml_dsa = ml_dsa::Signature::<MlDsa87>::decode(&ml_dsa_encoded)
            .filter(|signature| signature.encode() == ml_dsa_encoded)
            .ok_or(Error::MalformedSignature(Component::MlDsa87))?;
        let ecdsa = read_p384_signature(reader)?;
        Ok(Self { ml_dsa, ecdsa })
    }

    fn write(&self, writer: &mut Writer) -> Result<(), Error> {
        writer.vector(&self.ml_dsa.encode())?;
        writer.vector(&self.ecdsa.to_bytes())
    }
}

/// The secret half of a site key. It lives on the site's server, encrypted like the other keys of
/// SyrnykCast, and never reaches a log: `Debug` shows only the identifier.
pub struct SiteSecret {
    ml_dsa: ml_dsa::SigningKey<MlDsa87>,
    ecdsa: p384_ecdsa::SigningKey,
    public: SitePublicKey,
}

impl core::fmt::Debug for SiteSecret {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SiteSecret")
            .field("id", &self.public.id)
            .finish_non_exhaustive()
    }
}

impl SiteSecret {
    /// Makes a new site key from a cryptographically secure random number generator.
    pub fn generate<R: CryptoRng + ?Sized>(rng: &mut R) -> Result<Self, Error> {
        use ml_dsa::Generate as _;
        use ml_dsa::Keypair as _;
        let ml_dsa = ml_dsa::SigningKey::<MlDsa87>::generate_from_rng(rng);
        let ecdsa = p384_ecdsa::SigningKey::generate_from_rng(rng);
        let public = SitePublicKey::from_parts(ml_dsa.verifying_key(), *ecdsa.verifying_key())?;
        Ok(Self {
            ml_dsa,
            ecdsa,
            public,
        })
    }

    /// The public half.
    pub fn public_key(&self) -> &SitePublicKey {
        &self.public
    }

    fn sign(&self, label: &str, content: &[u8]) -> Result<SiteSignature, Error> {
        use ml_dsa::signature::Signer;
        let message = labelled_content(label, SITE_ALGORITHM, content)?;
        let ml_dsa = self
            .ml_dsa
            .try_sign(&message)
            .map_err(|_| Error::SigningFailed(Component::MlDsa87))?;
        let ecdsa: p384_ecdsa::Signature = self
            .ecdsa
            .try_sign(&message)
            .map_err(|_| Error::SigningFailed(Component::EcdsaP384))?;
        Ok(SiteSignature {
            ml_dsa,
            ecdsa: ecdsa.normalize_s(),
        })
    }
}

/// The old key's consent to a new one: what [`VerifiedSite::check_handover`] checks.
#[derive(Debug, Clone, PartialEq)]
struct Handover {
    previous: SiteId,
    signature: SiteSignature,
}

/// What the old key signs in a handover: the domain and the whole new key.
fn handover_content(domain: &str, new_key: &SitePublicKey) -> Result<Vec<u8>, Error> {
    let mut writer = Writer::new();
    writer.vector(domain.as_bytes())?;
    writer.fixed(new_key.encode());
    Ok(writer.finish())
}

/// The working key of a site: ECDSA P-384, signs every request to another site. Like the site
/// key, it stays on the server and `Debug` shows nothing of it.
pub struct WorkingSecret {
    ecdsa: p384_ecdsa::SigningKey,
}

impl core::fmt::Debug for WorkingSecret {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WorkingSecret").finish_non_exhaustive()
    }
}

impl WorkingSecret {
    /// Makes a new working key from a cryptographically secure random number generator.
    pub fn generate<R: CryptoRng + ?Sized>(rng: &mut R) -> Self {
        use ml_dsa::Generate as _;
        Self {
            ecdsa: p384_ecdsa::SigningKey::generate_from_rng(rng),
        }
    }

    /// The public key, as an uncompressed SEC1 point (97 bytes).
    pub fn public_key(&self) -> Vec<u8> {
        self.ecdsa
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec()
    }
}

/// What a site puts into its document besides the keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteDocumentFields {
    /// The protocol version.
    pub version: ProtocolVersion,
    /// The cipher suites the site accepts.
    pub suites: Vec<CipherSuite>,
    /// The site's domain, as other sites reach it.
    pub domain: String,
    /// When the working key stops being valid, in Unix seconds.
    pub working_key_expires: u64,
    /// The path of the inbox.
    pub inbox: String,
    /// Whether the site sits behind a proxy (section 4.5, В-739).
    pub proxy: bool,
    /// When the document was made, in Unix seconds.
    pub issued_at: u64,
}

fn check_fields(fields: &SiteDocumentFields) -> Result<(), Error> {
    if !crate::registry::REGISTRY
        .iter()
        .any(|entry| entry.version == fields.version)
    {
        return Err(Error::UnsupportedVersion(fields.version.0));
    }
    if fields.suites.is_empty() || fields.suites.len() > MAX_SUITES {
        return Err(Error::InvalidField("cipher suites"));
    }
    for (index, suite) in fields.suites.iter().enumerate() {
        if fields.suites[..index].contains(suite) {
            return Err(Error::InvalidField("cipher suites"));
        }
    }
    check_domain(&fields.domain)?;
    check_path(&fields.inbox)?;
    if fields.working_key_expires <= fields.issued_at
        || fields.working_key_expires - fields.issued_at > MAX_WORKING_KEY_LIFETIME_SECS
    {
        return Err(Error::InvalidField("working key lifetime"));
    }
    Ok(())
}

fn encode_document_content(
    fields: &SiteDocumentFields,
    site_key: &SitePublicKey,
    working_key: &[u8],
    handover: Option<&Handover>,
) -> Result<Vec<u8>, Error> {
    let mut writer = Writer::new();
    writer.u16(fields.version.0);
    let mut suites = Writer::new();
    for suite in &fields.suites {
        suites.u16(suite.0);
    }
    writer.vector(&suites.finish())?;
    writer.vector(fields.domain.as_bytes())?;
    writer.fixed(site_key.encode());
    writer.vector(working_key)?;
    writer.u64(fields.working_key_expires);
    writer.vector(fields.inbox.as_bytes())?;
    writer.u8(u8::from(fields.proxy));
    match handover {
        Some(handover) => {
            writer.u8(1);
            writer.fixed(&handover.previous.0);
            handover.signature.write(&mut writer)?;
        }
        None => writer.u8(0),
    }
    writer.u64(fields.issued_at);
    Ok(writer.finish())
}

/// A site key document whose structure and keys are valid. Whether the site key really signed it
/// is checked by [`SiteKeyDocument::verify`], which is the only way to a [`VerifiedSite`].
#[derive(Debug, Clone, PartialEq)]
pub struct SiteKeyDocument {
    fields: SiteDocumentFields,
    site_key: SitePublicKey,
    working_key: p384_ecdsa::VerifyingKey,
    handover: Option<Handover>,
    content: Vec<u8>,
    signature: SiteSignature,
}

impl SiteKeyDocument {
    /// Signs a document with the site key, naming the working key. After a key change, pass the
    /// old key as `previous`: it signs the handover, so other sites move to the new key quietly.
    pub fn issue(
        site: &SiteSecret,
        working: &WorkingSecret,
        fields: SiteDocumentFields,
        previous: Option<&SiteSecret>,
    ) -> Result<Self, Error> {
        check_fields(&fields)?;
        let handover = previous
            .map(|old| -> Result<Handover, Error> {
                Ok(Handover {
                    previous: old.public.id,
                    signature: old.sign(
                        HANDOVER_LABEL,
                        &handover_content(&fields.domain, &site.public)?,
                    )?,
                })
            })
            .transpose()?;
        let working_key = *working.ecdsa.verifying_key();
        let content = encode_document_content(
            &fields,
            &site.public,
            &working.public_key(),
            handover.as_ref(),
        )?;
        let signature = site.sign(DOCUMENT_LABEL, &content)?;
        Ok(Self {
            fields,
            site_key: site.public.clone(),
            working_key,
            handover,
            content,
            signature,
        })
    }

    /// Reads a document from untrusted bytes. The length, the version and every field are checked
    /// before the signature is looked at; the signature itself is checked by [`Self::verify`].
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_SITE_DOCUMENT_LEN {
            return Err(Error::TooLong {
                what: "site key document",
                length: bytes.len(),
                limit: MAX_SITE_DOCUMENT_LEN,
            });
        }
        let mut reader = Reader::new(bytes);
        let version = ProtocolVersion(reader.u16("document version")?);
        let suite_bytes = reader.vector("cipher suites", MAX_SUITES * 2)?;
        let (pairs, odd) = suite_bytes.as_chunks::<2>();
        if !odd.is_empty() {
            return Err(Error::InvalidField("cipher suites"));
        }
        let suites = pairs
            .iter()
            .map(|pair| CipherSuite(u16::from_be_bytes(*pair)))
            .collect();
        let domain = read_text(&mut reader, "domain", MAX_DOMAIN_LEN + 6)?.to_owned();
        let site_key = SitePublicKey::read(&mut reader)?;
        let working_key = read_p384_key(&mut reader, "working key")?;
        let working_key_expires = reader.u64("working key expiry")?;
        let inbox = read_text(&mut reader, "inbox", MAX_PATH_LEN)?.to_owned();
        let proxy = match reader.u8("proxy")? {
            0 => false,
            1 => true,
            _ => return Err(Error::InvalidField("proxy")),
        };
        let handover = match reader.u8("handover")? {
            0 => None,
            1 => Some(Handover {
                previous: SiteId(reader.fixed("previous site key")?),
                signature: SiteSignature::read(&mut reader)?,
            }),
            _ => return Err(Error::InvalidField("handover")),
        };
        let issued_at = reader.u64("document time")?;
        let content_len = bytes.len() - reader.rest().len();

        let fields = SiteDocumentFields {
            version,
            suites,
            domain,
            working_key_expires,
            inbox,
            proxy,
            issued_at,
        };
        check_fields(&fields)?;

        let signature = SiteSignature::read(&mut reader)?;
        reader.finish("site key document")?;

        Ok(Self {
            fields,
            site_key,
            working_key,
            handover,
            content: bytes[..content_len].to_vec(),
            signature,
        })
    }

    /// Writes the document as `GET /api/v1/lystuvalka/site` serves it.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut writer = Writer::new();
        writer.fixed(&self.content);
        self.signature.write(&mut writer)?;
        Ok(writer.finish())
    }

    /// Checks that the document is for `fetched_from`, the domain the checking site asked, that it
    /// is not dated after `now` (with [`DOCUMENT_CLOCK_SKEW_SECS`]) and that both halves of the
    /// site key signed it. The error names the first half that does not verify.
    ///
    /// An expired working key does not fail the document: a site may still need its site key, for
    /// example to see a key change. Requests signed with it are refused by
    /// [`VerifiedSite::check_request`].
    pub fn verify(self, fetched_from: &str, now: u64) -> Result<VerifiedSite, Error> {
        if self.fields.domain != fetched_from {
            return Err(Error::WrongDomain);
        }
        if self.fields.issued_at > now.saturating_add(DOCUMENT_CLOCK_SKEW_SECS) {
            return Err(Error::IssuedInFuture);
        }
        self.site_key
            .verify(DOCUMENT_LABEL, &self.content, &self.signature)?;
        Ok(VerifiedSite { document: self })
    }

    /// The fields as written in the document, not yet checked.
    pub fn fields(&self) -> &SiteDocumentFields {
        &self.fields
    }

    /// The site key the document claims to be signed with.
    pub fn site_key(&self) -> &SitePublicKey {
        &self.site_key
    }
}

/// A site key document whose signature verified for the domain it was fetched from. Only this
/// type checks requests, so a request cannot be accepted against a document nobody verified.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedSite {
    document: SiteKeyDocument,
}

impl VerifiedSite {
    /// The verified fields.
    pub fn fields(&self) -> &SiteDocumentFields {
        &self.document.fields
    }

    /// The site key that signed the document.
    pub fn site_key(&self) -> &SitePublicKey {
        &self.document.site_key
    }

    /// The document as it was received, to keep and serve again.
    pub fn document(&self) -> &SiteKeyDocument {
        &self.document
    }

    /// The identifier of the key the site had before, when the document carries a handover.
    pub fn previous(&self) -> Option<SiteId> {
        self.document
            .handover
            .as_ref()
            .map(|handover| handover.previous)
    }

    /// Checks that `remembered`, the key the checking site knew for this domain, handed the domain
    /// over to this document's key. If it did, the checking site remembers the new key; if not
    /// ([`Error::NoHandover`] or a bad signature), it keeps the old one and warns its owner.
    pub fn check_handover(&self, remembered: &SitePublicKey) -> Result<(), Error> {
        let handover = self
            .document
            .handover
            .as_ref()
            .filter(|handover| handover.previous == remembered.id)
            .ok_or(Error::NoHandover)?;
        remembered.verify(
            HANDOVER_LABEL,
            &handover_content(&self.document.fields.domain, &self.document.site_key)?,
            &handover.signature,
        )
    }

    /// Checks a request this site sent: it comes from this site's domain, is addressed to the
    /// checking site, was sent within [`REQUEST_WINDOW_SECS`] of `now`, the working key was still
    /// valid when it was sent, and the working key signed exactly this method, path, pair of
    /// domains, time and body. Whether it was seen before is the [`ReplayGuard`]'s job.
    pub fn check_request(
        &self,
        request: &Request<'_>,
        signature: &RequestSignature,
        now: u64,
    ) -> Result<(), Error> {
        use ml_dsa::signature::Verifier;
        if signature.origin != self.document.fields.domain || request.origin != signature.origin {
            return Err(Error::WrongDomain);
        }
        if signature.version != self.document.fields.version {
            return Err(Error::UnsupportedVersion(signature.version.0));
        }
        if signature.sent_at.abs_diff(now) > REQUEST_WINDOW_SECS {
            return Err(Error::StaleRequest);
        }
        if signature.sent_at >= self.document.fields.working_key_expires {
            return Err(Error::WorkingKeyExpired);
        }
        let message = request.message(signature.sent_at)?;
        self.document
            .working_key
            .verify(&message, &signature.signature)
            .map_err(|_| Error::BadSignature(Component::EcdsaP384))
    }
}

/// A request between sites, as the receiving site saw it arrive or the sending site is about to
/// send it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request<'a> {
    /// The HTTP method, `POST` for the inbox.
    pub method: &'a str,
    /// The path, with its query if any.
    pub path: &'a str,
    /// The sending site's domain.
    pub origin: &'a str,
    /// The receiving site's domain: the `Host` it was received on.
    pub destination: &'a str,
    /// The body as sent.
    pub body: &'a [u8],
}

impl Request<'_> {
    /// `RequestContent` above, in its labelled form: the bytes the working key signs.
    fn content(&self, sent_at: u64) -> Result<Vec<u8>, Error> {
        check_method(self.method)?;
        check_path(self.path)?;
        check_domain(self.origin)?;
        check_domain(self.destination)?;
        let mut writer = Writer::new();
        writer.vector(self.method.as_bytes())?;
        writer.vector(self.path.as_bytes())?;
        writer.vector(self.origin.as_bytes())?;
        writer.vector(self.destination.as_bytes())?;
        writer.u64(sent_at);
        writer.fixed(&ref_hash("InboxBody", self.body)?);
        Ok(writer.finish())
    }

    fn message(&self, sent_at: u64) -> Result<Vec<u8>, Error> {
        labelled_content(
            REQUEST_LABEL,
            WORKING_KEY_ALGORITHM,
            &self.content(sent_at)?,
        )
    }
}

/// The signature a site puts on a request to another site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestSignature {
    version: ProtocolVersion,
    origin: String,
    sent_at: u64,
    signature: p384_ecdsa::Signature,
}

impl RequestSignature {
    /// Signs a request with the working key, at the sending site's time `now`.
    pub fn sign(
        working: &WorkingSecret,
        version: ProtocolVersion,
        request: &Request<'_>,
        now: u64,
    ) -> Result<Self, Error> {
        use ml_dsa::signature::Signer;
        let message = request.message(now)?;
        let signature: p384_ecdsa::Signature = working
            .ecdsa
            .try_sign(&message)
            .map_err(|_| Error::SigningFailed(Component::EcdsaP384))?;
        Ok(Self {
            version,
            origin: request.origin.to_owned(),
            sent_at: now,
            signature: signature.normalize_s(),
        })
    }

    /// Reads a signature from untrusted bytes (a request header, after the server decoded it).
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader::new(bytes);
        let version = ProtocolVersion(reader.u16("request version")?);
        let origin = read_text(&mut reader, "origin", MAX_DOMAIN_LEN + 6)?.to_owned();
        check_domain(&origin)?;
        let sent_at = reader.u64("request time")?;
        let signature = read_p384_signature(&mut reader)?;
        reader.finish("request signature")?;
        Ok(Self {
            version,
            origin,
            sent_at,
            signature,
        })
    }

    /// The encoding for the wire.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut writer = Writer::new();
        writer.u16(self.version.0);
        writer.vector(self.origin.as_bytes())?;
        writer.u64(self.sent_at);
        writer.vector(&self.signature.to_bytes())?;
        Ok(writer.finish())
    }

    /// The domain of the site that says it sent the request: whose document to fetch. It is a
    /// claim until [`VerifiedSite::check_request`] passes.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// When the request says it was sent, in Unix seconds.
    pub fn sent_at(&self) -> u64 {
        self.sent_at
    }
}

/// Remembers requests already accepted, so a captured request is refused when sent again within
/// the time window; outside it, [`VerifiedSite::check_request`] refuses it by its time.
///
/// It holds at most `capacity` requests. When full, requests whose window has passed are
/// forgotten; if none has, a new request is refused rather than an old one forgotten early, and
/// the sending site tries again later from its outgoing queue.
#[derive(Debug)]
pub struct ReplayGuard {
    /// Request hash → time after which it can no longer be accepted anyway.
    seen: HashMap<[u8; 48], u64>,
    capacity: usize,
}

impl ReplayGuard {
    /// An empty guard for at most `capacity` requests in one window.
    pub fn new(capacity: usize) -> Self {
        Self {
            seen: HashMap::new(),
            capacity,
        }
    }

    /// Records a request that passed [`VerifiedSite::check_request`], or refuses it if it was
    /// recorded before. Call it after the signature check, so forged requests cannot fill it.
    pub fn record(
        &mut self,
        request: &Request<'_>,
        signature: &RequestSignature,
        now: u64,
    ) -> Result<(), Error> {
        let key = ref_hash("InboxReplay", &request.content(signature.sent_at)?)?;
        if self.seen.contains_key(&key) {
            return Err(Error::Replayed);
        }
        if self.seen.len() >= self.capacity {
            self.seen.retain(|_, forget_after| *forget_after >= now);
            if self.seen.len() >= self.capacity {
                return Err(Error::ReplayGuardFull);
            }
        }
        self.seen
            .insert(key, signature.sent_at.saturating_add(REQUEST_WINDOW_SECS));
        Ok(())
    }

    /// How many requests it remembers now.
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    /// Whether it remembers none.
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn fields(domain: &str) -> SiteDocumentFields {
        SiteDocumentFields {
            version: ProtocolVersion::V1,
            suites: vec![CipherSuite::MLKEM1024_P384],
            domain: domain.to_owned(),
            working_key_expires: 2_000,
            inbox: "/api/v1/lystuvalka/inbox".to_owned(),
            proxy: false,
            issued_at: 1_000,
        }
    }

    /// The handover signs the domain: one an old key gave for b.example.ua, copied into a
    /// document for a.example.ua that the new key signs properly, does not move a.example.ua.
    #[test]
    fn a_handover_covers_only_its_own_domain() {
        let mut rng = StdRng::seed_from_u64(1);
        let old = SiteSecret::generate(&mut rng).unwrap();
        let new = SiteSecret::generate(&mut rng).unwrap();
        let working = WorkingSecret::generate(&mut rng);
        let for_b =
            SiteKeyDocument::issue(&new, &working, fields("b.example.ua"), Some(&old)).unwrap();
        let copied = for_b.handover.clone();

        let for_a = fields("a.example.ua");
        let content =
            encode_document_content(&for_a, &new.public, &working.public_key(), copied.as_ref())
                .unwrap();
        let signature = new.sign(DOCUMENT_LABEL, &content).unwrap();
        let forged = SiteKeyDocument {
            fields: for_a,
            site_key: new.public.clone(),
            working_key: *working.ecdsa.verifying_key(),
            handover: copied,
            content,
            signature,
        };
        let bytes = forged.encode().unwrap();
        let site = SiteKeyDocument::decode(&bytes)
            .unwrap()
            .verify("a.example.ua", 1_000)
            .unwrap();
        assert_eq!(site.previous(), Some(old.public.id));
        assert_eq!(
            site.check_handover(&old.public),
            Err(Error::BadSignature(Component::MlDsa87))
        );
    }
}
