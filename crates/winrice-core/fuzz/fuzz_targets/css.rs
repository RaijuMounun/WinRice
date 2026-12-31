//! `css` (spec 004 §12): see `winrice_core::pack::fuzz::css`.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    winrice_core::pack::fuzz::css(data);
});
