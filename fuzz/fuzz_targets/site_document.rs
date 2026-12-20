//! The readers of what one SyrnykCast site receives from another (`syrnyk_msg::site`, slice 5 of
//! the Lystuvalka protocol): the site key document and the signature on a request. Under any input
//! they never panic, and whatever they accept encodes back to exactly the same bytes, so one value
//! never has two encodings. A failure here is a request any site on the internet could send.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_msg::site::{RequestSignature, SiteKeyDocument};

fuzz_target!(|data: &[u8]| {
    if let Ok(signature) = RequestSignature::decode(data) {
        assert_eq!(
            signature.encode().unwrap(),
            data,
            "a request signature re-encodes differently"
        );
    }
    let Ok(document) = SiteKeyDocument::decode(data) else {
        return;
    };
    assert_eq!(
        document.encode().unwrap(),
        data,
        "a site key document re-encodes differently"
    );
    // Checking the signatures of whatever decoded must not panic either.
    let domain = document.fields().domain.clone();
    let issued_at = document.fields().issued_at;
    let _ = document.verify(&domain, issued_at);
});
