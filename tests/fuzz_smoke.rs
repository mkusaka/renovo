//! Deterministic smoke corpus for the same checks exercised by cargo-fuzz.
#[path = "../fuzz/manifest_input.rs"]
mod manifest_input;

#[test]
fn mutations_of_synthetic_manifests_preserve_parser_invariants() {
    let seeds: &[&[u8]] = &[
        br#"{"dependencies":{"example":"^1.0.0"}}"#,
        b"[dependencies]\nexample = { version = \"1.0.0\" }\n",
        b"gem 'example', '1.0.0'\n",
        br#"{"dependencies":{"a":"npm:alpha@1.2.3","b":"2.0.0"}}"#,
        b"ARG TAG=1.0.0\nFROM example:${TAG}\n",
        b"FROM example:1.0.0\n",
        b"jobs:\n  test:\n    steps:\n      - uses: example/action@v1.0.0\n",
    ];
    for &seed in seeds {
        manifest_input::check(seed);
        for offset in 0..seed.len() {
            manifest_input::check(&seed[..offset]);
            let mut changed = seed.to_vec();
            for byte in [0, b'\n', b'"', b'$', b'9', 255] {
                changed[offset] = byte;
                manifest_input::check(&changed);
            }
            let mut deleted = seed.to_vec();
            deleted.remove(offset);
            manifest_input::check(&deleted);
        }
    }
}

#[test]
fn directory_policy_covers_root_and_manager_resets() {
    for scope in 0..8 {
        for segment in 0..8 {
            manifest_input::check(&[(scope << 4) | 5, 7, 2, segment, 6]);
        }
    }
}
