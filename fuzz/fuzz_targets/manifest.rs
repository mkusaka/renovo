#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use renovo::{
    Update,
    providers::{edit, extract},
};

const FILES: [&str; 5] = [
    "package.json",
    "Cargo.toml",
    "Gemfile",
    "Dockerfile",
    ".github/workflows/check.yml",
];

fuzz_target!(|bytes: &[u8]| {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    for file in FILES {
        let Ok(deps) = extract(file, text) else {
            continue;
        };
        // Bound repeated rescans, even when a fuzzer generates a very large manifest.
        for dep in deps.into_iter().take(4) {
            let update = Update {
                dep,
                next: "1.2.3".into(),
            };
            if let Ok(edited) = edit(text, &update) {
                // Ambiguous references may be rejected. A successful edit must still parse.
                assert!(extract(file, &edited).is_ok());
            }
            let arbitrary = Update {
                dep: update.dep,
                next: text.chars().take(128).collect(),
            };
            let _ = edit(text, &arbitrary);
        }
    }
});
