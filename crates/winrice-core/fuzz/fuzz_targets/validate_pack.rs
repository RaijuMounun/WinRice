//! `validate_pack` (spec 004 §12): see `winrice_core::pack::fuzz::validate_pack`.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    winrice_core::pack::fuzz::validate_pack(data);
});
