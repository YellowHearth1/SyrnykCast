//! The picture rebuilder (`syrnyk_core::image_clean`, В-713) under any input: it never panics,
//! and whatever it accepts comes back no longer than the input, rebuilds to exactly itself and
//! keeps its frame count. A failure here is a file a stranger could upload.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_core::image_clean::{check_pixels, clean, jpeg_size};

fuzz_target!(|data: &[u8]| {
    let _ = jpeg_size(data);
    let Ok(cleaned) = clean(data) else {
        return;
    };
    assert!(cleaned.bytes.len() <= data.len(), "the rebuilt file grew");
    assert!(cleaned.frames >= 1, "a picture without frames");
    let again = clean(&cleaned.bytes).expect("a rebuilt picture is refused");
    assert_eq!(again, cleaned, "rebuilding twice changes the picture");
    if let Some((width, height)) = jpeg_size(&cleaned.bytes) {
        let _ = check_pixels(width, height, cleaned.frames);
    }
});
