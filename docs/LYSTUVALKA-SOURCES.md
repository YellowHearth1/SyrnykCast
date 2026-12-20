# Where the Lystuvalka code comes from

[Українською](LYSTUVALKA-SOURCES.uk.md)

The encryption of Lystuvalka and of its SyrnykCast profile, Lystuvalka Lite, is built from known
open protocols and libraries, not from cryptography of our own (requirement В-762). This page
lists each of them with its source, the exact version we use, its licence, the standard it
implements and the audits we could find, and then lists separately what we wrote ourselves. The
design is in [MESSENGER-PROTOCOL.md](MESSENGER-PROTOCOL.md), section 3.5.

Audits were looked up on 13 December 2026 on the pages of the projects and the auditors, not from
memory. "No audit found" means exactly that: we searched and found none.

## Protocols and standards

| What | Standard | Status |
|---|---|---|
| Groups and conversations | [RFC 9420](https://www.rfc-editor.org/rfc/rfc9420) (MLS) | RFC |
| Post-quantum MLS cipher suites 0x0014 and 0x0017 | [draft-ietf-mls-pq-ciphersuites](https://datatracker.ietf.org/doc/draft-ietf-mls-pq-ciphersuites/) | draft |
| Key exchange ML-KEM-1024 | [FIPS 203](https://csrc.nist.gov/pubs/fips/203/final) | standard |
| Identity signatures ML-DSA-87 | [FIPS 204](https://csrc.nist.gov/pubs/fips/204/final) | standard |
| Identity signatures SLH-DSA-SHA2-256s | [FIPS 205](https://csrc.nist.gov/pubs/fips/205/final) | standard |
| ECDSA on P-384 | [FIPS 186-5](https://csrc.nist.gov/pubs/fips/186-5/final), deterministic nonces [RFC 6979](https://www.rfc-editor.org/rfc/rfc6979) | standard |
| SHA-384 | [FIPS 180-4](https://csrc.nist.gov/pubs/fips/180-4/upd1/final) | standard |
| HPKE inside MLS | [RFC 9180](https://www.rfc-editor.org/rfc/rfc9180); hybrid KEM 0x0051 from [draft-ietf-hpke-pq](https://datatracker.ietf.org/doc/draft-ietf-hpke-pq/) | RFC; draft |
| Identity key combining three signatures | the "all must verify" rule of [draft-ietf-lamps-pq-composite-sigs](https://datatracker.ietf.org/doc/draft-ietf-lamps-pq-composite-sigs/) | draft |

## Libraries in use now

Versions are those in [Cargo.lock](../Cargo.lock); the crates of the protocol itself are pinned
exactly (`=x.y.z`) in [crates/syrnyk-msg/Cargo.toml](../crates/syrnyk-msg/Cargo.toml).

| Library | Version | Licence | Implements | Audits |
|---|---|---|---|---|
| [ml-dsa](https://github.com/RustCrypto/signatures/tree/master/ml-dsa) (RustCrypto) | 0.1.3 | Apache-2.0 OR MIT | FIPS 204 | none: its README says it "has never been independently audited" |
| [slh-dsa](https://github.com/RustCrypto/signatures/tree/master/slh-dsa) (RustCrypto) | 0.2.0 | Apache-2.0 OR MIT | FIPS 205 | none: the same statement in its README |
| [p384](https://github.com/RustCrypto/elliptic-curves/tree/master/p384) (RustCrypto) | 0.14.0 | Apache-2.0 OR MIT | P-384 arithmetic | none: its README says the arithmetic "has never been independently audited" |
| [ecdsa](https://github.com/RustCrypto/signatures/tree/master/ecdsa) (RustCrypto) | 0.17.1 | Apache-2.0 OR MIT | ECDSA, RFC 6979 | none: the same statement in its README |
| [primeorder](https://github.com/RustCrypto/elliptic-curves/tree/master/primeorder), [elliptic-curve](https://github.com/RustCrypto/traits/tree/master/elliptic-curve) | 0.14.0, 0.14.3 | Apache-2.0 OR MIT | curve formulas, shared traits | primeorder: none, stated in its README; elliptic-curve: no audit found |
| [crypto-bigint](https://github.com/RustCrypto/crypto-bigint) (RustCrypto) | 0.7.11 | Apache-2.0 OR MIT | constant-time big integers | [NCC Group review](https://www.nccgroup.com/us/research-blog/public-report-entropyrust-cryptography-review/) of an earlier version; its README notes the code "has diverged significantly since the last audit" |
| [sha2](https://github.com/RustCrypto/hashes/tree/master/sha2) (RustCrypto) | 0.11.3 | MIT OR Apache-2.0 | FIPS 180-4 | no audit found |

Tests against the official NIST ACVP vectors for ML-DSA-87 and SLH-DSA-SHA2-256s (key generation,
signing, verification, including signatures NIST modified on purpose) are in
[crates/syrnyk-msg/tests/acvp.rs](../crates/syrnyk-msg/tests/acvp.rs), with the source of the
vectors in [tests/vectors/README.md](../crates/syrnyk-msg/tests/vectors/README.md).

## Libraries planned for the next slices

Not in Cargo.lock yet; the versions are the newest on crates.io on 13 December 2026 and will be
pinned when added.

| Library | Version | Licence | Implements | Audits |
|---|---|---|---|---|
| [OpenMLS](https://github.com/openmls/openmls) | 0.10.0-rc.2 (stable 0.9.2) | MIT | RFC 9420, PQ suites | [security audit by SRLabs](https://blog.openmls.tech/posts/2026-05-27-independent-audit/), sponsored by the Sovereign Tech Agency, announced 27 May 2026: 8 issues, one "High", fixed in OpenMLS 0.8.1 and 0.7.3 except one "Low"; versions after it are not audited as a whole |
| [openmls_rust_crypto](https://github.com/openmls/openmls/tree/main/openmls_rust_crypto) | 0.7.0-rc.2 (stable 0.6.0) | MIT | OpenMLS provider on RustCrypto | covered only as part of OpenMLS, as far as we could tell |
| [hpke-rs](https://crates.io/crates/hpke-rs) | 0.8.2 | MPL-2.0 | RFC 9180 | no audit found; [RUSTSEC-2026-0071](https://rustsec.org/advisories/RUSTSEC-2026-0071) (nonce reuse, fixed in 0.6.0) and other findings of the paper below |
| [ml-kem](https://github.com/RustCrypto/KEMs/tree/master/ml-kem) (RustCrypto) | 0.3.8 | Apache-2.0 OR MIT | FIPS 203 | none: its README says it "has never been independently audited" |
| [libcrux-ml-kem](https://crates.io/crates/libcrux-ml-kem), libcrux-ml-dsa | 0.0.13 | Apache-2.0 | FIPS 203, FIPS 204 | no audit found; parts are formally verified by its authors ([Cryspen](https://cryspen.com/post/ml-kem-verification/)); [ePrint 2026/192](https://eprint.iacr.org/2026/192), "Verification Theatre", reports vulnerabilities in libcrux and hpke-rs that the verification did not catch |

Two independent ML-KEM implementations (RustCrypto `ml-kem` and `libcrux-ml-kem`) will be checked
against each other in the tests (slice 2), because neither has an independent audit.

## What we wrote ourselves

All of it is in [crates/syrnyk-msg](../crates/syrnyk-msg), without `unsafe`, without I/O, and is
covered by tests and a fuzz target (`fuzz/fuzz_targets/msg_envelope.rs`). None of it is a new
cipher; it is glue and formats:

- the reader and writer of the TLS presentation language with MLS variable-length vectors
  (`codec.rs`);
- the envelope format: protocol version, cipher suite, payload type, payload (`envelope.rs`);
- the registry of cipher suites and the refusal of anything outside it, without negotiating down
  (`registry.rs`);
- the identity key: how the three signatures are combined, labelled and encoded, and the identity
  ID as a labelled SHA-384 hash (`identity.rs`);
- the device certificate format (`certificate.rs`).

Planned, and listed here when written: the relay and delivery on the site, the recovery file, and
the provider that adds suite 0x0014 to OpenMLS if OpenMLS does not ship it (slice 7a).

## How we keep up with the sources

- Versions are pinned: `Cargo.lock` is committed and the checks build with `--locked`; the young
  post-quantum crates are pinned with `=`. An update is a deliberate change that runs the vectors
  and all tests again.
- `scripts/check.sh` runs before every change. It runs `cargo audit` (the
  [RustSec](https://rustsec.org/) database) and `cargo deny` (known vulnerabilities, yanked
  versions, licences, sources). A dependency with a known vulnerability stops the check, so no
  change is accepted until it is updated.
- A security fix of a source is taken as soon as it is published: the dependency is updated, the
  tests and the vectors run again, and the fix goes into the next build.
- GitHub security advisories are seen only once they are also in RustSec; a separate watch of GitHub
  is not set up yet. Release notes of OpenMLS, RustCrypto and libcrux are read whenever a version is
  changed.
