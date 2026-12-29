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
