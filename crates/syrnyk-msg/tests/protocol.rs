//! Slice 1 of docs/MESSENGER-PROTOCOL.md (section 8): identity keys, device certificates and
//! envelopes, with the refusals the specification demands — a forged component of an identity
//! signature, a suite outside the registry, a truncated or oversized envelope.

// The fixture and its helpers are not `#[test]` functions, so clippy.toml's test exemption does not
// reach them; a failure there is a failed test all the same.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use rand::SeedableRng;
use rand::rngs::StdRng;
use syrnyk_msg::{
    CipherSuite, Component, Deployment, DeviceCertificate, Envelope, Error, IdentityPublicKey,
    IdentitySecret, IdentitySignature, MAX_ENVELOPE_LEN, PayloadType, ProtocolVersion,
};

const DEV: Deployment = Deployment::Development;
const SUITE: CipherSuite = CipherSuite::MLKEM1024_P384;
const NOW: u64 = 1_797_000_000;

/// Keys and signatures shared by the tests: SLH-DSA-SHA2-256s signing takes a noticeable time,
/// so each is made once per test binary.
struct Fixture {
    alice: IdentitySecret,
    bob: IdentitySecret,
    /// Alice's signatures over two different contents under the label "Test".
    signed_a: IdentitySignature,
    signed_b: IdentitySignature,
    device_key: Vec<u8>,
    certificate: DeviceCertificate,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        // A fixed seed: the tests are repeatable; real keys come from the system generator.
        let mut rng = StdRng::seed_from_u64(0x5379_726e_796b);
        let alice = IdentitySecret::generate(&mut rng).unwrap();
        let bob = IdentitySecret::generate(&mut rng).unwrap();
        let signed_a = alice.sign("Test", b"content A").unwrap();
        let signed_b = alice.sign("Test", b"content B").unwrap();
        let device = {
            use p384::elliptic_curve::Generate as _;
            p384::ecdsa::SigningKey::generate_from_rng(&mut rng)
        };
        let device_key = device
            .verifying_key()
            .to_sec1_point(false)
            .as_bytes()
            .to_vec();
        let certificate =
            DeviceCertificate::issue(&alice, ProtocolVersion::V1, SUITE, &device_key, NOW, DEV)
                .unwrap();
        Fixture {
            alice,
            bob,
            signed_a,
            signed_b,
            device_key,
            certificate,
        }
    })
}

/// The three component encodings of a signature: (ML-DSA, SLH-DSA, ECDSA), each with its prefix.
fn split(signature: &IdentitySignature) -> [Vec<u8>; 3] {
    let bytes = signature.encode().unwrap();
    // Prefix sizes follow RFC 9420 2.1.2 for the fixed lengths 4627, 29 792 and 96.
    let first = 2 + 4627;
    let second = first + 4 + 29_792;
    [
        bytes[..first].to_vec(),
        bytes[first..second].to_vec(),
        bytes[second..].to_vec(),
    ]
}

#[test]
fn identity_signature_verifies() {
    let f = fixture();
    let key = f.alice.public_key();
    key.verify("Test", b"content A", &f.signed_a).unwrap();
    key.verify("Test", b"content B", &f.signed_b).unwrap();
}

#[test]
fn forging_any_one_of_the_three_signatures_is_refused() {
    // Each time one component is a real signature by the same key, but over other content: the
    // other two are genuine, so only the "and" rule catches it.
    let f = fixture();
    let genuine = split(&f.signed_a);
    let other = split(&f.signed_b);
    for (index, component) in [
        Component::MlDsa87,
        Component::SlhDsaSha2_256s,
        Component::EcdsaP384,
    ]
    .into_iter()
    .enumerate()
    {
        let mut parts = genuine.clone();
        parts[index] = other[index].clone();
        let forged = IdentitySignature::decode(&parts.concat()).unwrap();
        assert_eq!(
            f.alice.public_key().verify("Test", b"content A", &forged),
            Err(Error::BadSignature(component)),
            "forged {component:?}"
        );
    }
}

#[test]
fn a_flipped_bit_in_any_component_is_refused() {
    let f = fixture();
    let bytes = f.signed_a.encode().unwrap();
    // A byte inside each component: ML-DSA, SLH-DSA and both halves of ECDSA.
    for position in [
        100,
        2 + 4627 + 4 + 15_000,
        bytes.len() - 60,
        bytes.len() - 1,
    ] {
        let mut tampered = bytes.clone();
        tampered[position] ^= 0x01;
        let refused = IdentitySignature::decode(&tampered).and_then(|signature| {
            f.alice
                .public_key()
                .verify("Test", b"content A", &signature)
        });
        assert!(refused.is_err(), "byte {position} flipped and accepted");
    }
}

#[test]
fn a_signature_is_bound_to_its_label_content_and_key() {
    let f = fixture();
    let alice = f.alice.public_key();
    assert!(alice.verify("Other", b"content A", &f.signed_a).is_err());
    assert!(alice.verify("Test", b"content B", &f.signed_a).is_err());
    assert!(
        f.bob
            .public_key()
            .verify("Test", b"content A", &f.signed_a)
            .is_err()
    );
}

#[test]
fn high_s_ecdsa_signature_is_malformed() {
    // (r, n - s) verifies in plain ECDSA; only the low form is accepted, so a third party cannot
    // make a second valid encoding of the same signature.
    let f = fixture();
    let [ml, slh, ecdsa] = split(&f.signed_a);
    // The 96-byte component has a two-byte length prefix (0x40 0x60, RFC 9420 2.1.2).
    let signature = p384::ecdsa::Signature::from_slice(&ecdsa[2..]).unwrap();
    let (r, s) = signature.split_scalars();
    let high = p384::ecdsa::Signature::from_scalars(r, -*s).unwrap();
    let mut high_bytes = vec![0x40, 96];
    high_bytes.extend_from_slice(&high.to_bytes());
    assert_eq!(
        IdentitySignature::decode(&[ml, slh, high_bytes].concat()),
        Err(Error::MalformedSignature(Component::EcdsaP384))
    );
}

#[test]
fn identity_id_is_sha384_of_the_canonical_key() {
    let f = fixture();
    let key = f.alice.public_key();
    let decoded = IdentityPublicKey::decode(key.encode()).unwrap();
    assert_eq!(decoded, *key);
    assert_eq!(decoded.id(), key.id());
    assert_ne!(key.id(), f.bob.public_key().id());
    // An independent computation of RFC 9420 RefHash with SHA-384:
    // label<V> = "Lystuvalka 1 Identity" (21 bytes), value<V> = the encoding (4-byte prefix).
    use sha2::{Digest, Sha384};
    let mut input = vec![21];
    input.extend_from_slice(b"Lystuvalka 1 Identity");
    let length = key.encode().len() as u32;
    input.extend_from_slice(&(0x4000 | length as u16).to_be_bytes()[..]);
    input.extend_from_slice(key.encode());
    assert!(length < 1 << 14, "the encoding needs the two-byte prefix");
    assert_eq!(key.id().0, <[u8; 48]>::from(Sha384::digest(&input)));
}

#[test]
fn public_key_decoding_refuses_bad_input() {
    let f = fixture();
    let good = f.alice.public_key().encode().to_vec();
    // Unknown algorithm.
    let mut unknown = good.clone();
    unknown[1] = 0x02;
    assert_eq!(
        IdentityPublicKey::decode(&unknown),
        Err(Error::UnsupportedIdentityAlgorithm(2))
    );
    // Compressed P-384 point instead of the uncompressed one.
    let mut compressed = good.clone();
    let ecdsa_start = good.len() - 97;
    compressed[ecdsa_start] = 0x02;
    assert_eq!(
        IdentityPublicKey::decode(&compressed),
        Err(Error::InvalidKey(Component::EcdsaP384))
    );
    // A point that is not on the curve.
    let mut off_curve = good.clone();
    let last = good.len() - 1;
    off_curve[last] ^= 0x01;
    assert_eq!(
        IdentityPublicKey::decode(&off_curve),
        Err(Error::InvalidKey(Component::EcdsaP384))
    );
    // Every truncation and one extra byte.
    for length in 0..good.len() {
        assert!(IdentityPublicKey::decode(&good[..length]).is_err());
    }
    let mut longer = good.clone();
    longer.push(0);
    assert!(matches!(
        IdentityPublicKey::decode(&longer),
        Err(Error::TrailingBytes { .. })
    ));
}

#[test]
fn certificate_verifies_and_round_trips() {
    let f = fixture();
    let alice = f.alice.public_key().id();
    f.certificate.verify(&alice, NOW).unwrap();
    let bytes = f.certificate.encode().unwrap();
    let decoded = DeviceCertificate::decode(&bytes, DEV).unwrap();
    assert_eq!(decoded, f.certificate);
    decoded.verify(&alice, NOW).unwrap();
    assert_eq!(decoded.device_key(), &f.device_key[..]);
    assert_eq!(decoded.suite(), SUITE);
    assert_eq!(decoded.reference(), f.certificate.reference());
}

#[test]
fn certificate_of_another_person_is_refused() {
    let f = fixture();
    let bob = f.bob.public_key().id();
    assert_eq!(f.certificate.verify(&bob, NOW), Err(Error::WrongIdentity));
}

#[test]
fn certificate_from_the_future_is_refused() {
    let f = fixture();
    let alice = f.alice.public_key().id();
    let early = NOW - syrnyk_msg::ALLOWED_CLOCK_SKEW_SECS;
    f.certificate.verify(&alice, early).unwrap();
    assert_eq!(
        f.certificate.verify(&alice, early - 1),
        Err(Error::IssuedInFuture)
    );
}

#[test]
fn tampered_certificate_content_is_refused() {
    let f = fixture();
    let alice = f.alice.public_key().id();
    let mut bytes = f.certificate.encode().unwrap();
    // The last byte of issued_at, just before the signature: still a valid structure.
    let issued_at_end = 2 + 2 + f.alice.public_key().encode().len() + 1 + 97 + 8;
    bytes[issued_at_end - 1] ^= 0x01;
    let tampered = DeviceCertificate::decode(&bytes, DEV).unwrap();
    assert_eq!(
        tampered.verify(&alice, NOW + 10),
        Err(Error::BadSignature(Component::MlDsa87))
    );
}

#[test]
fn certificate_suite_must_be_in_the_registry() {
    let f = fixture();
    // Development suite on software switched on for people.
    let bytes = f.certificate.encode().unwrap();
    assert_eq!(
        DeviceCertificate::decode(&bytes, Deployment::Public),
        Err(Error::SuiteNotAllowed {
            version: 1,
            suite: 0x0017
        })
    );
    // A suite outside the registry, on the wire and when issuing.
    let mut outside = bytes.clone();
    outside[2..4].copy_from_slice(&0x0022u16.to_be_bytes());
    assert_eq!(
        DeviceCertificate::decode(&outside, DEV),
        Err(Error::SuiteNotAllowed {
            version: 1,
            suite: 0x0022
        })
    );
    assert!(
        DeviceCertificate::issue(
            &f.alice,
            ProtocolVersion::V1,
            CipherSuite(0x0001),
            &f.device_key,
            NOW,
            DEV
        )
        .is_err()
    );
}

#[test]
fn certificate_with_a_bad_device_key_is_not_issued() {
    let f = fixture();
    let mut compressed = f.device_key.clone();
    compressed[0] = 0x02;
    for key in [&f.device_key[..96], &compressed[..], &[0u8; 97][..]] {
        assert_eq!(
            DeviceCertificate::issue(&f.alice, ProtocolVersion::V1, SUITE, key, NOW, DEV)
                .map(|_| ()),
            Err(Error::InvalidKey(Component::EcdsaP384))
        );
    }
}

#[test]
fn every_truncated_certificate_is_refused() {
    let f = fixture();
    let bytes = f.certificate.encode().unwrap();
    // Every length would decode ~37 000 times; every 97th length still crosses each field.
    for length in (0..bytes.len()).step_by(97).chain([bytes.len() - 1]) {
        assert!(DeviceCertificate::decode(&bytes[..length], DEV).is_err());
    }
}

fn envelope_bytes(suite: u16) -> Vec<u8> {
    let mut bytes = vec![0, 1];
    bytes.extend_from_slice(&suite.to_be_bytes());
    bytes.extend_from_slice(&[1, 3, b'm', b'l', b's']);
    bytes
}

#[test]
fn envelope_round_trips() {
    let envelope = Envelope::new(
        ProtocolVersion::V1,
        SUITE,
        PayloadType::MlsMessage,
        b"mls".to_vec(),
        DEV,
    )
    .unwrap();
    let bytes = envelope.encode().unwrap();
    assert_eq!(bytes, envelope_bytes(0x0017));
    assert_eq!(Envelope::decode(&bytes, DEV).unwrap(), envelope);
}

#[test]
fn envelope_with_a_suite_outside_the_registry_is_refused() {
    for suite in [0x0001, 0x0007, 0x0022, 0xfffe] {
        assert_eq!(
            Envelope::decode(&envelope_bytes(suite), DEV),
            Err(Error::SuiteNotAllowed { version: 1, suite })
        );
    }
    assert_eq!(
        Envelope::decode(&envelope_bytes(0x0017), Deployment::Public),
        Err(Error::SuiteNotAllowed {
            version: 1,
            suite: 0x0017
        })
    );
    assert!(Envelope::decode(&envelope_bytes(0x0014), Deployment::Public).is_ok());
}

#[test]
fn envelope_of_an_unknown_version_is_refused() {
    let mut bytes = envelope_bytes(0x0017);
    bytes[1] = 2;
    assert_eq!(
        Envelope::decode(&bytes, DEV),
        Err(Error::UnsupportedVersion(2))
    );
}

#[test]
fn every_truncated_envelope_is_refused() {
    let bytes = envelope_bytes(0x0017);
    for length in 0..bytes.len() {
        assert!(
            matches!(
                Envelope::decode(&bytes[..length], DEV),
                Err(Error::Truncated { .. })
            ),
            "length {length}"
        );
    }
}

#[test]
fn envelope_with_bytes_after_the_payload_is_refused() {
    let mut bytes = envelope_bytes(0x0017);
    bytes.push(0);
    assert!(matches!(
        Envelope::decode(&bytes, DEV),
        Err(Error::TrailingBytes { count: 1, .. })
    ));
}

#[test]
fn envelope_of_an_unknown_payload_type_is_refused() {
    let mut bytes = envelope_bytes(0x0017);
    bytes[4] = 9;
    assert_eq!(
        Envelope::decode(&bytes, DEV),
        Err(Error::UnsupportedPayload(9))
    );
}

#[test]
fn oversized_envelope_is_refused() {
    // The largest payload that fits, then one byte more, both when building and when reading.
    let largest = MAX_ENVELOPE_LEN - 9;
    let fits = Envelope::new(
        ProtocolVersion::V1,
        SUITE,
        PayloadType::MlsMessage,
        vec![0; largest],
        DEV,
    )
    .unwrap();
    let bytes = fits.encode().unwrap();
    assert_eq!(bytes.len(), MAX_ENVELOPE_LEN);
    assert_eq!(Envelope::decode(&bytes, DEV).unwrap(), fits);
    assert!(matches!(
        Envelope::new(
            ProtocolVersion::V1,
            SUITE,
            PayloadType::MlsMessage,
            vec![0; largest + 1],
            DEV
        ),
        Err(Error::TooLong { .. })
    ));
    let mut over = bytes;
    over.push(0);
    assert!(matches!(
        Envelope::decode(&over, DEV),
        Err(Error::TooLong {
            what: "envelope",
            ..
        })
    ));
}

#[test]
fn envelope_carries_a_certificate() {
    let f = fixture();
    let certificate = f.certificate.encode().unwrap();
    let envelope = Envelope::new(
        ProtocolVersion::V1,
        SUITE,
        PayloadType::DeviceCertificate,
        certificate,
        DEV,
    )
    .unwrap();
    let received = Envelope::decode(&envelope.encode().unwrap(), DEV).unwrap();
    assert_eq!(received.payload_type(), PayloadType::DeviceCertificate);
    let decoded = DeviceCertificate::decode(received.payload(), DEV).unwrap();
    decoded.verify(&f.alice.public_key().id(), NOW).unwrap();
}
