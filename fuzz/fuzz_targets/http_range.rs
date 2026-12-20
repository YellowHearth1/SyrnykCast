//! The `Range` header of a recording request (`syrnyk_core::http_range`, В-714) under any
//! input: it never panics, and a part it answers lies inside the file with at least one byte. A
//! failure here is a header a stranger could send to read past the end of a file.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_core::http_range::{Wanted, wanted};

fuzz_target!(|data: &[u8]| {
    // The first eight bytes are the file's length, the rest is the header.
    let Some((len, header)) = data.split_first_chunk::<8>() else {
        return;
    };
    let len = u64::from_le_bytes(*len);
    let Ok(header) = std::str::from_utf8(header) else {
        return;
    };
    for len in [len, len % 4096] {
        if let Wanted::Part(first, last) = wanted(Some(header), len) {
            assert!(first <= last, "a part that ends before it starts");
            assert!(last < len, "a part past the end of the file");
        }
    }
});
