//! Deterministic replay of the in-memory lock verifier fuzz callback.
#[path = "../fuzz/locks_input.rs"]
mod locks_input;

const SEEDS: &[&[u8]] = &[
    include_bytes!("../fuzz/seeds/locks/nuget_leaf"),
    include_bytes!("../fuzz/seeds/locks/nuget_central"),
    include_bytes!("../fuzz/seeds/locks/yarn_pins"),
    include_bytes!("../fuzz/seeds/locks/pnpm_pins"),
    include_bytes!("../fuzz/seeds/locks/graph_manifest"),
    include_bytes!("../fuzz/seeds/locks/bun"),
    include_bytes!("../fuzz/seeds/locks/yarn"),
    include_bytes!("../fuzz/seeds/locks/pnpm"),
    include_bytes!("../fuzz/seeds/locks/pnpm_archive"),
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
    include_bytes!("../fuzz/seeds/locks/swift_receipt"),
    include_bytes!("../fuzz/seeds/locks/terraform_receipt"),
    include_bytes!("../fuzz/seeds/locks/pip_receipt"),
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
    assert_eq!(selectors, b"ABCFGJKNPSTYbfhimnprsuvw");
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
    let pnpm = include_str!("../fuzz/seeds/locks/pnpm");
    let extra = pnpm.replace("  excludeLinks", "  dedupePeers: true\n  excludeLinks");
    locks_input::check(extra.as_bytes());
    for selector in *b"wbrpABCFGJKNPSTY" {
        let mut data = vec![b'['; 8193];
        data[0] = selector;
        for len in [8191, 8192, 8193] {
            locks_input::check(&data[..len]);
        }
    }
}

#[test]
fn pin_seeds_reach_successful_edits() {
    use renovo::lockfile::{pnpm, yarn};
    let yarn = yarn::pins::preview(&include_bytes!("../fuzz/seeds/locks/yarn_pins")[1..]).unwrap();
    let pnpm = pnpm::pins::preview(&include_bytes!("../fuzz/seeds/locks/pnpm_pins")[1..]).unwrap();
    for edit in [yarn, pnpm] {
        assert_eq!(edit.pins, 1);
        assert_eq!(edit.manifest, r#"{"devDependencies":{"demo":"1.0.0"}}"#);
    }
}

#[test]
fn synthetic_nuget_seeds_reach_verified_edits() {
    for seed in [
        include_bytes!("../fuzz/seeds/locks/nuget_leaf").as_slice(),
        include_bytes!("../fuzz/seeds/locks/nuget_central").as_slice(),
    ] {
        let patch = renovo::lockfile::nuget::verify(
            &seed[1..],
            "leaf",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .unwrap();
        assert_eq!(patch.as_object().unwrap().len(), 2);
    }
}

#[test]
fn all_fixed_receipt_rosters_and_field_modes_are_exercised() {
    for (selector, cases) in [(b'S', 4u8), (b'T', 3), (b'F', 1)] {
        for case in 0..cases {
            for mode in 0..10u8 {
                for slot in 0..=2u8 {
                    let mut input = vec![selector, case, mode, slot];
                    input.extend_from_slice(b"not-a-bound-fixture-value");
                    locks_input::check(&input);
                }
            }
        }
    }
}
