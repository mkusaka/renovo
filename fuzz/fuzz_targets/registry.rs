#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;

#[path = "../registry_input.rs"]
mod registry_input;

fuzz_target!(|bytes: &[u8]| registry_input::check(bytes));
