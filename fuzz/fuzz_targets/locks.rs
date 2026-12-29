#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;

#[path = "../locks_input.rs"]
mod locks_input;

fuzz_target!(|bytes: &[u8]| locks_input::check(bytes));
