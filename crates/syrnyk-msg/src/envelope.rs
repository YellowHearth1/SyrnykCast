//! The envelope: what the relay stores and passes between devices and sites
//! (docs/MESSENGER-PROTOCOL.md, sections 3.3 and 4.1).
//!
//! ```text
//! struct {
//!     uint16 protocol_version;
//!     uint16 cipher_suite;
//!     uint8  payload_type;
//!     opaque payload<V>;
//! } Envelope;
//! ```
//!
//! The version and the suite come first so that a device refuses an envelope it may not open
//! before reading anything else. The payload is opaque here: an MLS message (slice 2) or a device
//! certificate.

use crate::Error;
use crate::codec::{Reader, Writer};
use crate::registry::{CipherSuite, Deployment, ProtocolVersion, check_suite};

/// The largest envelope, header included: 1 MiB.
///
/// The largest message measured in slice 0 (section 3.6) is a Welcome for one newcomer to a group
/// of 200 devices, the group limit of SyrnykCast (decision 8): 370 KiB with suite 0x0017. The
/// hybrid suite 0x0014 adds a P-384 share per encrypted secret, so 1 MiB leaves more than twice
/// the room and still keeps one envelope far below the 50 MiB mailbox quota.
pub const MAX_ENVELOPE_LEN: usize = 1 << 20;

/// What an envelope carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PayloadType {
    /// An MLS message (RFC 9420): a private message, a commit, a Welcome or a key package.
    MlsMessage,
    /// A device certificate signed by an identity key ([`crate::DeviceCertificate`]).
    DeviceCertificate,
}

impl PayloadType {
    /// The number written on the wire.
    pub fn code(self) -> u8 {
        match self {
            Self::MlsMessage => 1,
            Self::DeviceCertificate => 2,
        }
    }

    /// Reads a wire number; unknown numbers are refused, never skipped.
    pub fn from_code(code: u8) -> Result<Self, Error> {
        match code {
            1 => Ok(Self::MlsMessage),
            2 => Ok(Self::DeviceCertificate),
            other => Err(Error::UnsupportedPayload(other)),
        }
    }
}

/// An envelope whose version and suite are in the registry and whose size is within the limit.
/// Both constructors check this, so holding an `Envelope` means it passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    version: ProtocolVersion,
    suite: CipherSuite,
    payload_type: PayloadType,
    payload: Vec<u8>,
}

/// Bytes of the header before the payload: version, suite, type and the longest length prefix.
const MAX_HEADER_LEN: usize = 2 + 2 + 1 + 4;

impl Envelope {
    /// Wraps a payload for sending. Fails if the suite may not be used here or the envelope would
    /// be larger than [`MAX_ENVELOPE_LEN`].
    pub fn new(
        version: ProtocolVersion,
        suite: CipherSuite,
        payload_type: PayloadType,
        payload: Vec<u8>,
        deployment: Deployment,
    ) -> Result<Self, Error> {
        check_suite(version, suite, deployment)?;
        let limit = MAX_ENVELOPE_LEN - MAX_HEADER_LEN;
        if payload.len() > limit {
            return Err(Error::TooLong {
                what: "envelope payload",
                length: payload.len(),
                limit,
            });
        }
        Ok(Self {
            version,
            suite,
            payload_type,
            payload,
        })
    }

    /// Reads an envelope from untrusted bytes. The size is checked before anything is read, the
    /// version and the suite before the payload, and nothing may follow the payload.
    pub fn decode(bytes: &[u8], deployment: Deployment) -> Result<Self, Error> {
        if bytes.len() > MAX_ENVELOPE_LEN {
            return Err(Error::TooLong {
                what: "envelope",
                length: bytes.len(),
                limit: MAX_ENVELOPE_LEN,
            });
        }
        let mut reader = Reader::new(bytes);
        let version = ProtocolVersion(reader.u16("envelope version")?);
        let suite = CipherSuite(reader.u16("envelope cipher suite")?);
        check_suite(version, suite, deployment)?;
        let payload_type = PayloadType::from_code(reader.u8("envelope payload type")?)?;
        let payload = reader
            .vector("envelope payload", MAX_ENVELOPE_LEN)?
            .to_vec();
        reader.finish("envelope")?;
        Ok(Self {
            version,
            suite,
            payload_type,
            payload,
        })
    }

    /// Writes the envelope for the wire.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut writer = Writer::new();
        writer.u16(self.version.0);
        writer.u16(self.suite.0);
        writer.u8(self.payload_type.code());
        writer.vector(&self.payload)?;
        Ok(writer.finish())
    }

    /// The protocol version.
    pub fn version(&self) -> ProtocolVersion {
        self.version
    }

    /// The cipher suite.
    pub fn suite(&self) -> CipherSuite {
        self.suite
    }

    /// What the payload is.
    pub fn payload_type(&self) -> PayloadType {
        self.payload_type
    }

    /// The payload bytes, still to be parsed by their own reader.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}
