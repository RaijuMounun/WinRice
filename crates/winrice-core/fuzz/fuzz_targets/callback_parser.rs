//! `callback_parser` (spec 004 §12): see `winrice_core::pack::fuzz::callback_parser`.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    winrice_core::pack::fuzz::callback_parser(data);
});
