//! `yaml_front_door` (spec 004 §12): see `winrice_core::pack::fuzz::yaml_front_door`.
#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    winrice_core::pack::fuzz::yaml_front_door(data);
});
