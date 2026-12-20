//! The font checker (`syrnyk_core::font_check`, В-713) under any input: it never panics, and a
//! font it accepts keeps no more than the file had and passes again exactly as it is kept. A
//! failure here is a font a stranger with the right to upload one could send.
#![no_main]

use libfuzzer_sys::fuzz_target;
use syrnyk_core::font_check::check_font;

fuzz_target!(|data: &[u8]| {
    let Ok(checked) = check_font(data) else {
        return;
    };
    assert!(checked.len <= data.len(), "the kept font grew");
    assert_eq!(
        check_font(&data[..checked.len]),
        Ok(checked),
        "a kept font is refused or changes"
    );
});
