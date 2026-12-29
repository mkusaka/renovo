//! Deterministic replay of the in-memory lock verifier fuzz callback.
#[path = "../fuzz/locks_input.rs"]
mod locks_input;

const SEEDS: &[&[u8]] = &[
    include_bytes!("../fuzz/seeds/locks/batch"),
    include_bytes!("../fuzz/seeds/locks/workspace"),
    include_bytes!("../fuzz/seeds/locks/root"),
    include_bytes!("../fuzz/seeds/locks/member"),
    include_bytes!("../fuzz/seeds/locks/revision"),
    include_bytes!("../fuzz/seeds/locks/integrity"),
    include_bytes!("../fuzz/seeds/locks/url"),
    include_bytes!("../fuzz/seeds/locks/payload"),
    include_bytes!("../fuzz/seeds/locks/manager"),
    include_bytes!("../fuzz/seeds/locks/file"),
    include_bytes!("../fuzz/seeds/locks/name"),
    include_bytes!("../fuzz/seeds/locks/version"),
];

#[test]
fn all_lock_selectors_and_field_mutations_are_exercised() {
    let mut selectors = Vec::new();
    for seed in SEEDS {
        selectors.push(seed[0]);
        locks_input::check(seed);
        let mut bytes = seed.to_vec();
        // Keep the selector intact. Sample longer JSON records and cover
        // every byte of small authorization fields.
        let stride = (bytes.len() / 24).max(1);
        for i in (1..bytes.len()).step_by(stride) {
            locks_input::check(&bytes[..i]);
            let original = bytes[i];
            for replacement in [0, b'"', b'/', b'9', 255] {
                bytes[i] = replacement;
                locks_input::check(&bytes);
            }
            bytes[i] = original;
        }
    }
    selectors.sort_unstable();
    assert_eq!(selectors, b"bfhimnprsuvw");
}

#[test]
fn malformed_json_and_input_boundaries_remain_bounded() {
    for input in [
        b"".as_slice(),
        b"?",
        b"w{",
        b"r{\"name\":1,\"name\":2}",
        b"p////",
        b"s../package.json",
    ] {
        locks_input::check(input);
    }
    for selector in *b"wbrp" {
        let mut data = vec![b'['; 8193];
        data[0] = selector;
        for len in [8191, 8192, 8193] {
            locks_input::check(&data[..len]);
        }
    }
}
