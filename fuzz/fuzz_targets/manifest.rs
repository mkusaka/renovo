#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;

#[path = "../manifest_input.rs"]
mod manifest_input;

fuzz_target!(|bytes: &[u8]| manifest_input::check(bytes));
