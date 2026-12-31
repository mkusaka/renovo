//! Deterministic smoke corpus for the same checks exercised by cargo-fuzz.
#[path = "../fuzz/manifest_input.rs"]
mod manifest_input;

#[test]
fn snapshot_map_keys_agree_after_decoding() {
    for prefix in 0..6 {
        for name in [
            b"".as_slice(),
            b"quote\"slash\\",
            b"\xff\x00",
            "更新".as_bytes(),
        ] {
            let mut input = vec![prefix * 16 + 9];
            input.extend_from_slice(name);
            manifest_input::check(&input);
        }
    }
}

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

#[test]
fn numeric_tag_order_is_independent_of_decimal_width() {
    for count in 1..=29 {
        let mut input = vec![9; 1 + count * 2];
        input[0] = 12;
        manifest_input::check(&input);
        for index in 0..count {
            for candidate in [0, 8, 10, 255] {
                input[1 + count + index] = candidate;
                manifest_input::check(&input);
            }
            input[1 + count + index] = 9;
        }
    }
}

#[test]
fn all_series_switches_respect_order_duplicates_and_cache_thresholds() {
    for flags in 0..16 {
        for len in [0, 1, 2, 7, 31, 32, 33, 64] {
            let mut sample = vec![(flags << 4) | 6];
            sample.extend((0..len).map(|i| [1, 8, 64, 7, 99, 0, 8, 255, 17, 128, 72][i % 11]));
            manifest_input::check(&sample);
            sample[1..].reverse();
            manifest_input::check(&sample);
        }
    }
}

#[test]
fn lifecycle_named_record_replays_deterministically() {
    let seed = include_bytes!("../fuzz/seeds/manifest/lifecycle");
    let body = seed.strip_prefix(b"@lifecycle\n").unwrap();
    renovo::reconcile::lifecycle::evaluate(body).unwrap();
    manifest_input::check(seed);
    for offset in (11..seed.len()).step_by(11) {
        manifest_input::check(&seed[..offset]);
        let mut changed = seed.to_vec();
        changed[offset] = 255;
        manifest_input::check(&changed);
    }
}
