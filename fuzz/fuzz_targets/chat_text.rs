//! A chat message from anyone (В-714): the guard of `syrnyk_core::chat_guard` (В-701), the link
//! picked for a preview and a `!command`. Nothing panics; a tamed message keeps the limits and
//! taming it again changes nothing; a link is a whole `http(s)://` word of the message.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_core::chat_guard::{
    MAX_BYTES, MAX_LINES, MAX_MARKS_PER_LETTER, is_combining_mark, tame,
};
use syrnyk_core::commands::{self, MAX_ARGS_CHARS};
use syrnyk_core::links::first_link;

fuzz_target!(|text: &str| {
    let tamed = tame(text);
    assert!(tamed.len() <= MAX_BYTES, "a message past the byte limit");
    assert!(
        tamed.matches('\n').count() < MAX_LINES,
        "a message past the line limit"
    );
    assert!(
        tamed.chars().all(|c| c == '\n' || !c.is_control()),
        "a control character survived"
    );
    let mut marks = 0;
    for c in tamed.chars() {
        marks = if is_combining_mark(c) { marks + 1 } else { 0 };
        assert!(marks <= MAX_MARKS_PER_LETTER, "a stack of marks survived");
    }
    assert_eq!(tame(&tamed), tamed, "taming twice changes the message");

    if let Some(link) = first_link(text) {
        assert!(text.contains(&link), "a link that is not in the message");
        assert!(link.starts_with("http://") || link.starts_with("https://"));
        assert!(
            !link.chars().any(char::is_whitespace),
            "a link with a space"
        );
    }
    if let Some((_, args)) = commands::parse(text) {
        assert!(
            args.chars().count() <= MAX_ARGS_CHARS,
            "command text past its limit"
        );
    }
});
