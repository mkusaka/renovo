//! Run the registry fuzz callback without nightly Rust or live endpoints.
#[path = "../fuzz/registry_input.rs"]
mod registry_input;

#[test]
fn registry_seeds_and_mutations_preserve_normalization() {
    let matrix: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/registry-matrix.json")).unwrap();
    for (source, page) in matrix.as_object().unwrap() {
        let body = page
            .as_str()
            .map_or_else(|| page.to_string(), str::to_owned);
        for package in ["widget", "other", "", "invalid\rname"] {
            let header = format!("{source}\n{package}\n");
            let mut bytes = format!("{header}{body}").into_bytes();
            registry_input::check(&bytes);
            for i in (header.len()..bytes.len()).step_by(17) {
                registry_input::check(&bytes[..i]);
                let original = bytes[i];
                for replacement in [0, b'"', b'9', 255] {
                    bytes[i] = replacement;
                    registry_input::check(&bytes);
                }
                bytes[i] = original;
            }
        }
    }
}

#[test]
fn route_mutations_never_enable_credentials_in_a_dry_run() {
    use serde_json::json;
    let scope = json!({"repository":"example/sample","workspace":".",
                       "manager":"npm","datasource":"npm","package":"widget"});
    for mode in ["public", "bearer"] {
        let grant = json!({"scope":scope,"mode":mode,"ttl_seconds":30,
                           "endpoint":"https://registry.example.invalid/widget"});
        let frame = json!({"job":scope,"grant":grant}).to_string();
        renovo::isolation::lookup::check_route(frame.as_bytes()).unwrap();
        let mut input = format!("@route\n{frame}").into_bytes();
        registry_input::check(&input);
        for i in 7..input.len() {
            registry_input::check(&input[..i]);
            let prior = input[i];
            input[i] = 0xff;
            registry_input::check(&input);
            input[i] = prior;
        }
    }
}

#[test]
fn quay_page_seed_reaches_complete_ordered_catalog() {
    let seed = include_bytes!("../fuzz/seeds/registry/quay-pages");
    let body = seed.strip_prefix(b"@quay-pages\n").unwrap();
    assert_eq!(
        renovo::registry::planning_quay_pages("quay.io/team/fixture", body).unwrap(),
        ["2", "1", "3"]
    );
    registry_input::check(seed);
    for offset in (12..seed.len()).step_by(7) {
        registry_input::check(&seed[..offset]);
        let mut changed = seed.to_vec();
        changed[offset] = 255;
        registry_input::check(&changed);
    }
}
