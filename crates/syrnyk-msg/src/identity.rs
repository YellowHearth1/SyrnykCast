//! The identity key of a person (docs/MESSENGER-PROTOCOL.md, section 2.1).
//!
//! An identity key is three signing keys on three kinds of mathematics: ML-DSA-87 (FIPS 204,
//! lattices), SLH-DSA-SHA2-256s (FIPS 205, hashes) and ECDSA P-384 (the classic curve). A
//! signature counts only when **all three** verify, as in the composite signatures of
//! `draft-ietf-lamps-pq-composite-sigs`: forging one means breaking all three.
//!
//! The identity key signs rarely (a new device, a name change, a revocation), so the 29 792-byte
//! SLH-DSA signature and its slow signing do not matter. All three schemes sign deterministically
//! here (FIPS 204 and FIPS 205 allow it, ECDSA follows RFC 6979), so signing needs no randomness
//! and stays a pure function; only key generation takes a random number generator.
//!
//! ```text
//! struct {
//!     uint16 algorithm;                  // 0x0001
//!     opaque ml_dsa_87<V>;               // 2592 bytes
//!     opaque slh_dsa_sha2_256s<V>;       // 64 bytes
//!     opaque ecdsa_p384<V>;              // 97 bytes, uncompressed SEC1 point
//! } IdentityPublicKey;
//!
//! struct {
//!     opaque ml_dsa_87<V>;               // 4627 bytes
//!     opaque slh_dsa_sha2_256s<V>;       // 29 792 bytes
//!     opaque ecdsa_p384<V>;              // 96 bytes, r || s with s in its low form
//! } IdentitySignature;
//! ```
//!
//! Every component signs the same message, built like `SignWithLabel` of RFC 9420 (5.1.2):
//!
//! ```text
//! struct {
//!     opaque label<V> = "Lystuvalka 1 " + Label;
//!     uint16 algorithm;
//!     opaque content<V>;
//! } SignContent;
//! ```
//!
//! The label keeps a signature made for one purpose from being accepted for another, and the
//! algorithm number keeps a component from being lifted into a different combination of keys.

use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa87};
use p384::ecdsa as p384_ecdsa;
use rand_core::CryptoRng;
use sha2::{Digest, Sha384};
use slh_dsa::Sha2_256s;

use crate::codec::{Reader, Writer};
use crate::{Component, Error};

/// The identity algorithm: which three schemes an identity key combines. A new combination gets
/// a new number, and a person moves to it with a new key signed by the old one (section 3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IdentityAlgorithm(pub u16);

impl IdentityAlgorithm {
    /// ML-DSA-87 + SLH-DSA-SHA2-256s + ECDSA P-384 with SHA-384.
    pub const MLDSA87_SLHDSA256S_P384: Self = Self(0x0001);
}

/// Sizes fixed by the standards for the algorithm 0x0001.
pub(crate) const MLDSA87_PUBLIC_LEN: usize = 2592; // FIPS 204, table 2
pub(crate) const MLDSA87_SIGNATURE_LEN: usize = 4627; // FIPS 204, table 2
const SLHDSA_256S_PUBLIC_LEN: usize = 64; // FIPS 205, table 2 (2n, n = 32)
const SLHDSA_256S_SIGNATURE_LEN: usize = 29_792; // FIPS 205, table 2
pub(crate) const P384_PUBLIC_LEN: usize = 97; // SEC1 uncompressed: 0x04, x, y
pub(crate) const P384_SIGNATURE_LEN: usize = 96; // r || s, 48 bytes each

/// The prefix of every label this protocol signs or hashes with.
const LABEL_PREFIX: &str = "Lystuvalka 1 ";

/// The SHA-384 identifier of a person: the only thing that says who someone is. Names, nicknames
/// and avatars are for display only (AGENTS.md: a person is identified by a stable ID).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IdentityId(pub [u8; 48]);

/// `RefHash` of RFC 9420 (5.2) with SHA-384: a hash of a labelled value, so a hash made for one
/// kind of object never equals a hash made for another.
pub(crate) fn ref_hash(label: &str, value: &[u8]) -> Result<[u8; 48], Error> {
    let mut writer = Writer::new();
    writer.vector(format!("{LABEL_PREFIX}{label}").as_bytes())?;
    writer.vector(value)?;
    Ok(Sha384::digest(writer.finish()).into())
}

/// The bytes every component of a signature signs: `SignContent` above, with the number of the
/// key's algorithm. Site keys (`site.rs`) sign the same structure under their own numbers.
pub(crate) fn labelled_content(
    label: &str,
    algorithm: u16,
    content: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut writer = Writer::new();
    writer.vector(format!("{LABEL_PREFIX}{label}").as_bytes())?;
    writer.u16(algorithm);
    writer.vector(content)?;
    Ok(writer.finish())
}

/// The bytes every component of an identity signature signs.
fn sign_content(label: &str, content: &[u8]) -> Result<Vec<u8>, Error> {
    labelled_content(label, IdentityAlgorithm::MLDSA87_SLHDSA256S_P384.0, content)
}

/// The public half of an identity key, as other people see it.
#[derive(Clone)]
pub struct IdentityPublicKey {
    ml_dsa: ml_dsa::VerifyingKey<MlDsa87>,
    slh_dsa: slh_dsa::VerifyingKey<Sha2_256s>,
    ecdsa: p384_ecdsa::VerifyingKey,
    /// The canonical encoding, kept because the identifier is its hash.
    encoded: Vec<u8>,
    id: IdentityId,
}

impl core::fmt::Debug for IdentityPublicKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("IdentityPublicKey")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}

impl PartialEq for IdentityPublicKey {
    fn eq(&self, other: &Self) -> bool {
        self.encoded == other.encoded
    }
}

impl Eq for IdentityPublicKey {}

impl IdentityPublicKey {
    fn from_parts(
        ml_dsa: ml_dsa::VerifyingKey<MlDsa87>,
        slh_dsa: slh_dsa::VerifyingKey<Sha2_256s>,
        ecdsa: p384_ecdsa::VerifyingKey,
    ) -> Result<Self, Error> {
        let mut writer = Writer::new();
        writer.u16(IdentityAlgorithm::MLDSA87_SLHDSA256S_P384.0);
        writer.vector(&ml_dsa.encode())?;
        writer.vector(&slh_dsa.to_bytes())?;
        writer.vector(ecdsa.to_sec1_point(false).as_bytes())?;
        let encoded = writer.finish();
        let id = IdentityId(ref_hash("Identity", &encoded)?);
        Ok(Self {
            ml_dsa,
            slh_dsa,
            ecdsa,
            encoded,
            id,
        })
    }

    /// Reads a public key that sits inside a larger structure.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let algorithm = reader.u16("identity algorithm")?;
        if algorithm != IdentityAlgorithm::MLDSA87_SLHDSA256S_P384.0 {
            return Err(Error::UnsupportedIdentityAlgorithm(algorithm));
        }
        let ml_dsa_bytes = reader.exact_vector::<MLDSA87_PUBLIC_LEN>("ML-DSA-87 public key")?;
        let slh_dsa_bytes = reader.exact_vector::<SLHDSA_256S_PUBLIC_LEN>("SLH-DSA public key")?;
        let ecdsa_bytes = reader.exact_vector::<P384_PUBLIC_LEN>("P-384 public key")?;

        let ml_dsa_encoded = EncodedVerifyingKey::<MlDsa87>::try_from(&ml_dsa_bytes[..])
            .map_err(|_| Error::InvalidKey(Component::MlDsa87))?;
        let ml_dsa = ml_dsa::VerifyingKey::<MlDsa87>::decode(&ml_dsa_encoded);
        // The lattice key decodes from any bytes; re-encoding proves they were canonical.
        if ml_dsa.encode() != ml_dsa_encoded {
            return Err(Error::InvalidKey(Component::MlDsa87));
        }
        let slh_dsa = slh_dsa::VerifyingKey::<Sha2_256s>::try_from(&slh_dsa_bytes[..])
            .map_err(|_| Error::InvalidKey(Component::SlhDsaSha2_256s))?;
        // Only the uncompressed form is accepted, so one key has one encoding and one identifier.
        if ecdsa_bytes[0] != 0x04 {
            return Err(Error::InvalidKey(Component::EcdsaP384));
        }
        let ecdsa = p384_ecdsa::VerifyingKey::from_sec1_bytes(&ecdsa_bytes)
            .map_err(|_| Error::InvalidKey(Component::EcdsaP384))?;

        Self::from_parts(ml_dsa, slh_dsa, ecdsa)
    }

    /// Reads a public key from untrusted bytes; nothing may follow it.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader::new(bytes);
        let key = Self::read(&mut reader)?;
        reader.finish("identity public key")?;
        Ok(key)
    }

    /// The canonical encoding: the same key always gives the same bytes.
    pub fn encode(&self) -> &[u8] {
        &self.encoded
    }

    /// The person's identifier: SHA-384 of the canonical encoding, labelled as in RFC 9420 `RefHash`.
    pub fn id(&self) -> IdentityId {
        self.id
    }

    /// Checks a signature made with [`IdentitySecret::sign`] under the same label. It is valid
    /// only when all three components verify; the error names the first one that does not.
    pub fn verify(
        &self,
        label: &str,
        content: &[u8],
        signature: &IdentitySignature,
    ) -> Result<(), Error> {
        use ml_dsa::signature::Verifier;
        let message = sign_content(label, content)?;
        self.ml_dsa
            .verify(&message, &signature.ml_dsa)
            .map_err(|_| Error::BadSignature(Component::MlDsa87))?;
        self.slh_dsa
            .verify(&message, &signature.slh_dsa)
            .map_err(|_| Error::BadSignature(Component::SlhDsaSha2_256s))?;
        self.ecdsa
            .verify(&message, &signature.ecdsa)
            .map_err(|_| Error::BadSignature(Component::EcdsaP384))?;
        Ok(())
    }
}

/// An identity signature: three signatures over the same labelled content.
#[derive(Clone, PartialEq)]
pub struct IdentitySignature {
    ml_dsa: ml_dsa::Signature<MlDsa87>,
    slh_dsa: Box<slh_dsa::Signature<Sha2_256s>>,
    ecdsa: p384_ecdsa::Signature,
}

impl core::fmt::Debug for IdentitySignature {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("IdentitySignature").finish_non_exhaustive()
    }
}

impl IdentitySignature {
    /// Reads a signature that sits inside a larger structure. Each component must be in its one
    /// accepted form; whether it verifies is checked by [`IdentityPublicKey::verify`].
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, Error> {
        let ml_dsa_bytes = reader.exact_vector::<MLDSA87_SIGNATURE_LEN>("ML-DSA-87 signature")?;
        let slh_dsa_bytes = reader.vector("SLH-DSA signature", SLHDSA_256S_SIGNATURE_LEN)?;
        let ecdsa_bytes = reader.exact_vector::<P384_SIGNATURE_LEN>("P-384 signature")?;

        let ml_dsa_encoded = EncodedSignature::<MlDsa87>::try_from(&ml_dsa_bytes[..])
            .map_err(|_| Error::MalformedSignature(Component::MlDsa87))?;
        let ml_dsa = ml_dsa::Signature::<MlDsa87>::decode(&ml_dsa_encoded)
            .filter(|signature| signature.encode() == ml_dsa_encoded)
            .ok_or(Error::MalformedSignature(Component::MlDsa87))?;
        if slh_dsa_bytes.len() != SLHDSA_256S_SIGNATURE_LEN {
            return Err(Error::WrongLength {
                what: "SLH-DSA signature",
                length: slh_dsa_bytes.len(),
                expected: SLHDSA_256S_SIGNATURE_LEN,
            });
        }
        let slh_dsa = slh_dsa::Signature::<Sha2_256s>::try_from(slh_dsa_bytes)
            .map_err(|_| Error::MalformedSignature(Component::SlhDsaSha2_256s))?;
        // ECDSA accepts both s and n - s; only the low one is valid here, so a third party cannot
        // turn one valid signature into another.
        let ecdsa = p384_ecdsa::Signature::from_slice(&ecdsa_bytes)
            .ok()
            .filter(|signature| signature.normalize_s() == *signature)
            .ok_or(Error::MalformedSignature(Component::EcdsaP384))?;
        Ok(Self {
            ml_dsa,
            slh_dsa: Box::new(slh_dsa),
            ecdsa,
        })
    }

    /// Reads a signature from untrusted bytes; nothing may follow it.
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader::new(bytes);
        let signature = Self::read(&mut reader)?;
        reader.finish("identity signature")?;
        Ok(signature)
    }

    /// Appends the encoding to a structure being written.
    pub(crate) fn write(&self, writer: &mut Writer) -> Result<(), Error> {
        writer.vector(&self.ml_dsa.encode())?;
        writer.vector(&self.slh_dsa.to_bytes())?;
        writer.vector(&self.ecdsa.to_bytes())?;
        Ok(())
    }

    /// The encoding of the signature alone.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut writer = Writer::new();
        self.write(&mut writer)?;
        Ok(writer.finish())
    }
}

/// The secret half of an identity key. It lives on the person's devices only and is never sent
/// to a server; it is wiped from memory when dropped (each library zeroizes its own key).
pub struct IdentitySecret {
    ml_dsa: ml_dsa::SigningKey<MlDsa87>,
    slh_dsa: slh_dsa::SigningKey<Sha2_256s>,
    ecdsa: p384_ecdsa::SigningKey,
    public: IdentityPublicKey,
}

impl core::fmt::Debug for IdentitySecret {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("IdentitySecret")
            .field("id", &self.public.id())
            .finish_non_exhaustive()
    }
}

impl IdentitySecret {
    /// Makes a new identity key from a cryptographically secure random number generator.
    pub fn generate<R: CryptoRng + ?Sized>(rng: &mut R) -> Result<Self, Error> {
        use ml_dsa::Generate as _;
        use ml_dsa::Keypair as _;
        let ml_dsa = ml_dsa::SigningKey::<MlDsa87>::generate_from_rng(rng);
        let slh_dsa = slh_dsa::SigningKey::<Sha2_256s>::new(rng);
        let ecdsa = p384_ecdsa::SigningKey::generate_from_rng(rng);
        let public = IdentityPublicKey::from_parts(
            ml_dsa.verifying_key(),
            slh_dsa.verifying_key(),
            *ecdsa.verifying_key(),
        )?;
        Ok(Self {
            ml_dsa,
            slh_dsa,
            ecdsa,
            public,
        })
    }

    /// The public half.
    pub fn public_key(&self) -> &IdentityPublicKey {
        &self.public
    }

    /// Signs `content` for the purpose named by `label` with all three keys.
    pub fn sign(&self, label: &str, content: &[u8]) -> Result<IdentitySignature, Error> {
        use ml_dsa::signature::Signer;
        let message = sign_content(label, content)?;
        let ml_dsa = self
            .ml_dsa
            .try_sign(&message)
            .map_err(|_| Error::SigningFailed(Component::MlDsa87))?;
        let slh_dsa = self
            .slh_dsa
            .try_sign(&message)
            .map_err(|_| Error::SigningFailed(Component::SlhDsaSha2_256s))?;
        let ecdsa: p384_ecdsa::Signature = self
            .ecdsa
            .try_sign(&message)
            .map_err(|_| Error::SigningFailed(Component::EcdsaP384))?;
        Ok(IdentitySignature {
            ml_dsa,
            slh_dsa: Box::new(slh_dsa),
            ecdsa: ecdsa.normalize_s(),
        })
    }
}
