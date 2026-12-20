//! The head of a stranger's page read for a link preview (`syrnyk_core::links::page_info`,
//! В-461, В-714). Nothing panics, and every shown line is one bounded line without controls.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_core::links::page_info;

fn check(line: &str, limit: usize) {
    assert!(line.chars().count() <= limit + 1, "a line past its limit");
    assert!(
        !line.chars().any(char::is_control),
        "a control character in a line"
    );
    assert!(
        !line.contains("  ") && line.trim() == line,
        "a line with loose spaces"
    );
}

fuzz_target!(|html: &str| {
    let info = page_info(html);
    check(&info.title, 120);
    check(&info.description, 220);
    check(&info.site, 60);
});
