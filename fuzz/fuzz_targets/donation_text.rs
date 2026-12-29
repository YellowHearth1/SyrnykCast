//! What a donor or a viewer writes around a donation (В-714): the comment with codes of choices
//! (`syrnyk_core::donation_codes`, В-578), the personal wallet code, a YouTube link with a moment
//! in it, and a sum as another service shows it. Nothing panics, and what is read keeps its limits.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_core::{amount, donation_codes, media_requests, wallet};

fuzz_target!(|text: &str| {
    let comment = donation_codes::read(text);
    for code in &comment.codes {
        assert_eq!(code.len(), donation_codes::CODE_CHARS);
        assert_eq!(
            donation_codes::read(code).codes,
            std::slice::from_ref(code),
            "a code that does not read back"
        );
    }
    let again = donation_codes::read(&comment.text);
    assert!(
        again.codes.is_empty() && again.typos == 0,
        "a code is left in the words"
    );
    assert_eq!(again.text, comment.text, "reading twice changes the words");

    if let Some(code) = wallet::find_code(text) {
        assert_eq!(
            wallet::find_code(&code),
            Some(code),
            "a wallet code that does not read back"
        );
    }
    if let Some(id) = media_requests::video_id(text) {
        assert_eq!(id.len(), 11);
        assert!(
            id.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
            "a video id with other characters"
        );
    }
    for moment in [
        media_requests::link_start(text),
        media_requests::parse_time(text),
    ]
    .into_iter()
    .flatten()
    {
        assert!(moment >= 0, "a moment before the start");
        let _ = media_requests::format_time(moment);
    }
    if let Some(found) = amount::parse(text) {
        assert!(
            found.value.is_finite() && found.value >= 0.0,
            "a sum that is no sum"
        );
    }
    if let Some(address) = donation_codes::jar_address(text) {
        assert!(address.starts_with("https://send.monobank.ua/jar/"));
        assert_eq!(donation_codes::jar_address(&address), Some(address));
    }
});
