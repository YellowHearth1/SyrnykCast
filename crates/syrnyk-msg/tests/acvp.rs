//! Official NIST ACVP vectors for the two post-quantum halves of the identity key: ML-DSA-87
//! (FIPS 204) and SLH-DSA-SHA2-256s (FIPS 205). Key generation, deterministic signing and
//! verification, including signatures NIST modified on purpose. The vectors and their source are
//! described in `tests/vectors/README.md`.

// The vectors are trusted test data: a malformed one is a failed test, so unwrapping is the point.
// The expanded ML-DSA key form (`from_expanded`, `to_expanded`) is deprecated because it can panic
// on a forged key; the vectors give keys only in that form, and the protocol code never uses it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, deprecated)]

use ml_dsa::signature::Keypair;
use ml_dsa::{EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, MlDsa87};
use serde_json::Value;
use slh_dsa::Sha2_256s;

fn vectors(file: &str) -> Value {
    let path = format!("{}/tests/vectors/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect(&path);
    serde_json::from_str(&text).unwrap()
}

/// The tests of one mode, after checking that the group is the one the identity key uses.
fn tests<'a>(doc: &'a Value, mode: &str, parameter_set: &str) -> &'a [Value] {
    let group = &doc[mode]["testGroup"];
    assert_eq!(group["parameterSet"], parameter_set);
    if mode != "keyGen" {
        assert_eq!(group["signatureInterface"], "external");
        assert_eq!(group["preHash"], "pure");
    }
    if mode == "sigGen" {
        assert_eq!(group["deterministic"], true);
    }
    let tests = group["tests"].as_array().unwrap();
    assert!(!tests.is_empty());
    tests
}

fn bytes(test: &Value, field: &str) -> Vec<u8> {
    let hex = test[field].as_str().unwrap_or_else(|| panic!("no {field}"));
    assert!(hex.len().is_multiple_of(2), "{field}: odd hex length");
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn id(test: &Value) -> u64 {
    test["tcId"].as_u64().unwrap()
}

#[test]
fn ml_dsa_87_key_generation() {
    let doc = vectors("acvp-ml-dsa-87.json");
    for test in tests(&doc, "keyGen", "ML-DSA-87") {
        let seed = ml_dsa::Seed::try_from(&bytes(test, "seed")[..]).unwrap();
        let key = ml_dsa::SigningKey::<MlDsa87>::from_seed(&seed);
        assert_eq!(
            key.verifying_key().encode().as_slice(),
            bytes(test, "pk"),
            "tcId {}",
            id(test)
        );
        let expanded = ExpandedSigningKey::<MlDsa87>::from_seed(&seed);
        assert_eq!(
            expanded.to_expanded().as_slice(),
            bytes(test, "sk"),
            "tcId {}",
            id(test)
        );
    }
}

#[test]
fn ml_dsa_87_deterministic_signing() {
    let doc = vectors("acvp-ml-dsa-87.json");
    for test in tests(&doc, "sigGen", "ML-DSA-87") {
        let sk = bytes(test, "sk");
        let key = ExpandedSigningKey::<MlDsa87>::from_expanded(&sk[..].try_into().unwrap());
        let signature = key
            .sign_deterministic(&bytes(test, "message"), &bytes(test, "context"))
            .unwrap();
        assert_eq!(
            signature.encode().as_slice(),
            bytes(test, "signature"),
            "tcId {}",
            id(test)
        );
    }
}

#[test]
fn ml_dsa_87_verification() {
    let doc = vectors("acvp-ml-dsa-87.json");
    let tests = tests(&doc, "sigVer", "ML-DSA-87");
    assert!(tests.iter().any(|t| t["testPassed"] == true));
    assert!(tests.iter().any(|t| t["testPassed"] == false));
    for test in tests {
        let pk = EncodedVerifyingKey::<MlDsa87>::try_from(&bytes(test, "pk")[..]).unwrap();
        let key = ml_dsa::VerifyingKey::<MlDsa87>::decode(&pk);
        let encoded = EncodedSignature::<MlDsa87>::try_from(&bytes(test, "signature")[..]).unwrap();
        // A modified signature may already fail to decode; that is a refusal too.
        let verified = ml_dsa::Signature::<MlDsa87>::decode(&encoded).is_some_and(|signature| {
            key.verify_with_context(&bytes(test, "message"), &bytes(test, "context"), &signature)
        });
        assert_eq!(
            verified,
            test["testPassed"].as_bool().unwrap(),
            "tcId {}: {}",
            id(test),
            test["reason"]
        );
    }
}

#[test]
fn slh_dsa_sha2_256s_key_generation() {
    let doc = vectors("acvp-slh-dsa-sha2-256s.json");
    for test in tests(&doc, "keyGen", "SLH-DSA-SHA2-256s") {
        let key = slh_dsa::SigningKey::<Sha2_256s>::slh_keygen_internal(
            &bytes(test, "skSeed"),
            &bytes(test, "skPrf"),
            &bytes(test, "pkSeed"),
        );
        assert_eq!(
            key.to_bytes().as_slice(),
            bytes(test, "sk"),
            "tcId {}",
            id(test)
        );
        assert_eq!(
            key.verifying_key().to_bytes().as_slice(),
            bytes(test, "pk"),
            "tcId {}",
            id(test)
        );
    }
}

#[test]
fn slh_dsa_sha2_256s_deterministic_signing() {
    let doc = vectors("acvp-slh-dsa-sha2-256s.json");
    for test in tests(&doc, "sigGen", "SLH-DSA-SHA2-256s") {
        let key = slh_dsa::SigningKey::<Sha2_256s>::try_from(&bytes(test, "sk")[..]).unwrap();
        let signature = key
            .try_sign_with_context(&bytes(test, "message"), &bytes(test, "context"), None)
            .unwrap();
        assert_eq!(
            signature.to_bytes().as_slice(),
            bytes(test, "signature"),
            "tcId {}",
            id(test)
        );
    }
}

#[test]
fn slh_dsa_sha2_256s_verification() {
    let doc = vectors("acvp-slh-dsa-sha2-256s.json");
    let tests = tests(&doc, "sigVer", "SLH-DSA-SHA2-256s");
    assert!(tests.iter().any(|t| t["testPassed"] == true));
    assert!(tests.iter().any(|t| t["testPassed"] == false));
    for test in tests {
        let key = slh_dsa::VerifyingKey::<Sha2_256s>::try_from(&bytes(test, "pk")[..]).unwrap();
        let verified = slh_dsa::Signature::<Sha2_256s>::try_from(&bytes(test, "signature")[..])
            .is_ok_and(|signature| {
                key.try_verify_with_context(
                    &bytes(test, "message"),
                    &bytes(test, "context"),
                    &signature,
                )
                .is_ok()
            });
        assert_eq!(
            verified,
            test["testPassed"].as_bool().unwrap(),
            "tcId {}: {}",
            id(test),
            test["reason"]
        );
    }
}
