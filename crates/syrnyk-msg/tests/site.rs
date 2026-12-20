//! Slice 5 of docs/MESSENGER-PROTOCOL.md (section 8), the part without storage: the site key
//! document and signed requests between sites, with the refusals the plan lists — a forged
//! signature, another site's key, a replay, an old time, a document for another domain.

// The fixture and its helpers are not `#[test]` functions, so clippy.toml's test exemption does not
// reach them; a failure there is a failed test all the same.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use rand::SeedableRng;
use rand::rngs::StdRng;
use syrnyk_msg::site::{
    MAX_WORKING_KEY_LIFETIME_SECS, REQUEST_WINDOW_SECS, ReplayGuard, Request, RequestSignature,
    SiteDocumentFields, SiteKeyDocument, SiteSecret, VerifiedSite, WorkingSecret,
};
use syrnyk_msg::{CipherSuite, Component, Error, ProtocolVersion};

const NOW: u64 = 1_797_000_000;
const DAY: u64 = 24 * 60 * 60;
const V1: ProtocolVersion = ProtocolVersion::V1;
const INBOX: &str = "/api/v1/lystuvalka/inbox";

struct Site {
    key: SiteSecret,
    working: WorkingSecret,
    document: Vec<u8>,
}

/// Two sites, made once: ML-DSA-87 key generation is quick, but there is no need to repeat it.
struct Fixture {
    a: Site,
    b: Site,
}

fn fields(domain: &str) -> SiteDocumentFields {
    SiteDocumentFields {
        version: V1,
        suites: vec![CipherSuite::MLKEM1024_P384],
        domain: domain.to_owned(),
        working_key_expires: NOW + 30 * DAY,
        inbox: INBOX.to_owned(),
        proxy: false,
        issued_at: NOW,
    }
}

fn site(rng: &mut StdRng, domain: &str) -> Site {
    let key = SiteSecret::generate(rng).unwrap();
    let working = WorkingSecret::generate(rng);
    let document = SiteKeyDocument::issue(&key, &working, fields(domain), None)
        .unwrap()
        .encode()
        .unwrap();
    Site {
        key,
        working,
        document,
    }
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let mut rng = StdRng::seed_from_u64(5);
        Fixture {
            a: site(&mut rng, "a.example.ua"),
            b: site(&mut rng, "b.example.ua"),
        }
    })
}

fn verified_a() -> VerifiedSite {
    SiteKeyDocument::decode(&fixture().a.document)
        .unwrap()
        .verify("a.example.ua", NOW)
        .unwrap()
}

const BODY: &[u8] = b"{\"type\":\"profile\"}";

fn request() -> Request<'static> {
    Request {
        method: "POST",
        path: INBOX,
        origin: "a.example.ua",
        destination: "b.example.ua",
        body: BODY,
    }
}

/// A's signature on [`request`], sent at `sent_at`, after a trip through its wire encoding.
fn signed(sent_at: u64) -> RequestSignature {
    let signature = RequestSignature::sign(&fixture().a.working, V1, &request(), sent_at).unwrap();
    RequestSignature::decode(&signature.encode().unwrap()).unwrap()
}

#[test]
fn a_document_verifies_for_its_domain() {
    let site = verified_a();
    assert_eq!(site.fields().domain, "a.example.ua");
    assert_eq!(site.fields().inbox, INBOX);
    assert_eq!(site.site_key().id(), fixture().a.key.public_key().id());
    // Served again, it is byte for byte what the site made.
    assert_eq!(site.document().encode().unwrap(), fixture().a.document);
}

#[test]
fn a_document_fetched_from_another_domain_is_refused() {
    let document = SiteKeyDocument::decode(&fixture().a.document).unwrap();
    assert_eq!(
        document.verify("b.example.ua", NOW),
        Err(Error::WrongDomain)
    );
}

#[test]
fn a_document_dated_in_the_future_is_refused() {
    let document = SiteKeyDocument::decode(&fixture().a.document).unwrap();
    assert_eq!(
        document.verify("a.example.ua", NOW - 3600),
        Err(Error::IssuedInFuture)
    );
}

/// Byte offsets of the two signatures at the end of a document: the ECDSA one is the last 96
/// bytes, the ML-DSA one sits before it; each follows a two-byte length.
fn signature_offsets(document: &[u8]) -> (usize, usize) {
    let ecdsa = document.len() - 96;
    let ml_dsa = ecdsa - 2 - 4627;
    (ml_dsa, ecdsa)
}

#[test]
fn a_forged_half_of_the_site_signature_is_refused() {
    let (ml_dsa, _) = signature_offsets(&fixture().a.document);
    let mut forged = fixture().a.document.clone();
    forged[ml_dsa + 100] ^= 1;
    let refused = SiteKeyDocument::decode(&forged).and_then(|d| d.verify("a.example.ua", NOW));
    assert!(matches!(
        refused,
        Err(Error::BadSignature(Component::MlDsa87) | Error::MalformedSignature(Component::MlDsa87))
    ));
}

#[test]
fn a_changed_field_breaks_the_site_signature() {
    // The content ends with the proxy flag, `has_previous` (0) and the 8-byte time, right before
    // the ML-DSA signature's two-byte length: flip the flag from 0 to 1.
    let mut changed = fixture().a.document.clone();
    let (ml_dsa, _) = signature_offsets(&changed);
    let proxy = ml_dsa - 2 - 8 - 1 - 1;
    assert_eq!(changed[proxy], 0);
    changed[proxy] = 1;
    let document = SiteKeyDocument::decode(&changed).unwrap();
    assert!(document.fields().proxy);
    assert_eq!(
        document.verify("a.example.ua", NOW),
        Err(Error::BadSignature(Component::MlDsa87))
    );
}

#[test]
fn another_sites_key_cannot_sign_for_a() {
    // B signs a document claiming A's domain: it verifies only as B's key, so a site that
    // remembers A's first key (section 4.2) sees a different identifier.
    let f = fixture();
    let fake =
        SiteKeyDocument::issue(&f.b.key, &f.b.working, fields("a.example.ua"), None).unwrap();
    let verified = fake.verify("a.example.ua", NOW).unwrap();
    assert_ne!(verified.site_key().id(), f.a.key.public_key().id());
}

#[test]
fn a_document_with_trailing_bytes_or_too_long_is_refused() {
    let mut longer = fixture().a.document.clone();
    longer.push(0);
    assert!(matches!(
        SiteKeyDocument::decode(&longer),
        Err(Error::TrailingBytes { .. })
    ));
    assert!(matches!(
        SiteKeyDocument::decode(&vec![0; 17 * 1024]),
        Err(Error::TooLong { .. })
    ));
    for cut in [0, 1, 10, 3000, fixture().a.document.len() - 1] {
        assert!(SiteKeyDocument::decode(&fixture().a.document[..cut]).is_err());
    }
}

#[test]
fn documents_with_bad_fields_are_not_issued() {
    let f = fixture();
    let issue = |fields| SiteKeyDocument::issue(&f.a.key, &f.a.working, fields, None).map(|_| ());
    for domain in [
        "A.example.ua",
        "a..ua",
        "-a.ua",
        "a.ua:",
        "a.ua:0",
        "a.ua:70000",
        "a b.ua",
        "",
        "стрім.ua",
    ] {
        let mut bad = fields("a.example.ua");
        bad.domain = domain.to_owned();
        assert_eq!(issue(bad), Err(Error::InvalidField("domain")), "{domain:?}");
    }
    for domain in [
        "localhost:8080",
        "xn--80aaxitdbjk.xn--j1amh",
        "a.example.ua",
    ] {
        let mut good = fields("a.example.ua");
        good.domain = domain.to_owned();
        assert_eq!(issue(good), Ok(()), "{domain:?}");
    }
    let mut no_slash = fields("a.example.ua");
    no_slash.inbox = "api/v1/lystuvalka/inbox".to_owned();
    assert_eq!(issue(no_slash), Err(Error::InvalidField("path")));

    let mut forever = fields("a.example.ua");
    forever.working_key_expires = NOW + MAX_WORKING_KEY_LIFETIME_SECS + 1;
    assert_eq!(
        issue(forever),
        Err(Error::InvalidField("working key lifetime"))
    );
    let mut backwards = fields("a.example.ua");
    backwards.working_key_expires = NOW;
    assert_eq!(
        issue(backwards),
        Err(Error::InvalidField("working key lifetime"))
    );

    let mut twice = fields("a.example.ua");
    twice.suites = vec![CipherSuite::MLKEM1024_P384, CipherSuite::MLKEM1024_P384];
    assert_eq!(issue(twice), Err(Error::InvalidField("cipher suites")));
    let mut none = fields("a.example.ua");
    none.suites.clear();
    assert_eq!(issue(none), Err(Error::InvalidField("cipher suites")));

    let mut version = fields("a.example.ua");
    version.version = ProtocolVersion(9);
    assert_eq!(issue(version), Err(Error::UnsupportedVersion(9)));
}

/// A's new document after a key change, with or without the old key's handover.
fn changed_key(handover: bool) -> VerifiedSite {
    let f = fixture();
    let mut rng = StdRng::seed_from_u64(55);
    let new_key = SiteSecret::generate(&mut rng).unwrap();
    let mut changed = fields("a.example.ua");
    changed.proxy = true;
    let previous = handover.then_some(&f.a.key);
    let bytes = SiteKeyDocument::issue(&new_key, &f.a.working, changed, previous)
        .unwrap()
        .encode()
        .unwrap();
    let site = SiteKeyDocument::decode(&bytes)
        .unwrap()
        .verify("a.example.ua", NOW)
        .unwrap();
    assert_eq!(site.site_key().id(), new_key.public_key().id());
    assert!(site.fields().proxy);
    site
}

#[test]
fn a_new_key_handed_over_by_the_old_one_is_accepted() {
    let f = fixture();
    let site = changed_key(true);
    assert_eq!(site.previous(), Some(f.a.key.public_key().id()));
    assert_eq!(site.check_handover(f.a.key.public_key()), Ok(()));
    // Another site's key is not the one that handed it over.
    assert_eq!(
        site.check_handover(f.b.key.public_key()),
        Err(Error::NoHandover)
    );
}

#[test]
fn a_new_key_without_a_handover_is_not_accepted_quietly() {
    let site = changed_key(false);
    assert_eq!(site.previous(), None);
    assert_eq!(
        site.check_handover(fixture().a.key.public_key()),
        Err(Error::NoHandover)
    );
}

#[test]
fn a_signed_request_is_accepted_once() {
    let site = verified_a();
    let signature = signed(NOW);
    assert_eq!(signature.origin(), "a.example.ua");
    assert_eq!(site.check_request(&request(), &signature, NOW + 10), Ok(()));

    let mut guard = ReplayGuard::new(16);
    assert_eq!(guard.record(&request(), &signature, NOW + 10), Ok(()));
    assert_eq!(
        guard.record(&request(), &signature, NOW + 20),
        Err(Error::Replayed)
    );
}

#[test]
fn any_changed_part_of_a_request_breaks_its_signature() {
    let site = verified_a();
    let signature = signed(NOW);
    let original = request();
    let changes = [
        Request {
            method: "PUT",
            ..original
        },
        Request {
            path: "/api/v1/lystuvalka/inbox?x=1",
            ..original
        },
        Request {
            destination: "c.example.ua",
            ..original
        },
        Request {
            body: b"{\"type\":\"profilE\"}",
            ..original
        },
    ];
    for changed in changes {
        assert_eq!(
            site.check_request(&changed, &signature, NOW),
            Err(Error::BadSignature(Component::EcdsaP384)),
            "{changed:?}"
        );
    }
}

#[test]
fn a_request_from_another_site_is_refused() {
    let site = verified_a();
    // B's working key signs a request that says it is from A.
    let forged = RequestSignature::sign(&fixture().b.working, V1, &request(), NOW).unwrap();
    assert_eq!(
        site.check_request(&request(), &forged, NOW),
        Err(Error::BadSignature(Component::EcdsaP384))
    );
    // A request from B checked against A's document.
    let from_b = Request {
        origin: "b.example.ua",
        destination: "a.example.ua",
        ..request()
    };
    let signature = RequestSignature::sign(&fixture().b.working, V1, &from_b, NOW).unwrap();
    assert_eq!(
        site.check_request(&from_b, &signature, NOW),
        Err(Error::WrongDomain)
    );
}

#[test]
fn an_old_or_future_request_is_refused() {
    let site = verified_a();
    let window = REQUEST_WINDOW_SECS;
    assert_eq!(
        site.check_request(&request(), &signed(NOW - window), NOW),
        Ok(())
    );
    assert_eq!(
        site.check_request(&request(), &signed(NOW + window), NOW),
        Ok(())
    );
    assert_eq!(
        site.check_request(&request(), &signed(NOW - window - 1), NOW),
        Err(Error::StaleRequest)
    );
    assert_eq!(
        site.check_request(&request(), &signed(NOW + window + 1), NOW),
        Err(Error::StaleRequest)
    );
}

#[test]
fn a_request_signed_after_the_working_key_expired_is_refused() {
    let site = verified_a();
    let late = NOW + 30 * DAY;
    assert_eq!(
        site.check_request(&request(), &signed(late), late),
        Err(Error::WorkingKeyExpired)
    );
}

#[test]
fn a_request_signature_must_be_in_its_one_form() {
    let encoded = signed(NOW).encode().unwrap();
    let mut longer = encoded.clone();
    longer.push(0);
    assert!(matches!(
        RequestSignature::decode(&longer),
        Err(Error::TrailingBytes { .. })
    ));
    for cut in 0..encoded.len() {
        assert!(RequestSignature::decode(&encoded[..cut]).is_err(), "{cut}");
    }
    // The high-s twin of a valid signature: s' = n - s. Here only s's last byte is flipped, which
    // is not that twin, but it shows a changed signature never verifies.
    let mut flipped = encoded.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 1;
    if let Ok(changed) = RequestSignature::decode(&flipped) {
        assert_eq!(
            verified_a().check_request(&request(), &changed, NOW),
            Err(Error::BadSignature(Component::EcdsaP384))
        );
    }
}

#[test]
fn a_request_with_a_bad_origin_does_not_decode() {
    let encoded = signed(NOW).encode().unwrap();
    // The origin starts after the 2-byte version and its 1-byte length: make its first letter a
    // capital.
    let mut capital = encoded.clone();
    capital[3] = b'A';
    assert_eq!(
        RequestSignature::decode(&capital),
        Err(Error::InvalidField("domain"))
    );
}

#[test]
fn the_replay_guard_forgets_only_what_has_expired() {
    let mut guard = ReplayGuard::new(2);
    let first = signed(NOW);
    let second = signed(NOW + 1);
    let third = signed(NOW + 2);
    assert_eq!(guard.record(&request(), &first, NOW), Ok(()));
    assert_eq!(guard.record(&request(), &second, NOW + 1), Ok(()));
    // Full, and both are still inside their window: the third waits rather than pushing one out.
    assert_eq!(
        guard.record(&request(), &third, NOW + 2),
        Err(Error::ReplayGuardFull)
    );
    assert_eq!(guard.len(), 2);
    // Once the first window has passed, there is room again, and the first can no longer pass
    // the time check anyway.
    let later = NOW + REQUEST_WINDOW_SECS + 1;
    assert_eq!(guard.record(&request(), &third, later), Ok(()));
    assert_eq!(guard.len(), 2);
    assert_eq!(
        verified_a().check_request(&request(), &first, later),
        Err(Error::StaleRequest)
    );
}
