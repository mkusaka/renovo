use renovo::lockfile::cargo::validate_request;
use serde_json::{Value, json};

fn request() -> Value {
    let lock = |version: &str, hash: &str| {
        format!(
            r#"version = 4

[[package]]
name = "app"
version = "0.1.0"
dependencies = ["demo", "extra"]

[[package]]
name = "demo"
version = "{version}"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "{hash}"

[[package]]
name = "extra"
version = "1.0.2"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "{}"
"#,
            "c".repeat(64)
        )
    };
    json!({
        "file":"app/Cargo.toml",
        "original_manifest":"[package]\nname = \"app\"\nversion = \"0.1.0\"\n[dependencies]\ndemo = \"=1.0.0\"\nextra = \"1.0.2\"\n",
        "original_lock":lock("1.0.0", &"a".repeat(64)),
        "candidate_lock":lock("1.10.0", &"b".repeat(64)),
        "trusted":[{"package":"demo","version":"1.10.0","checksum":"b".repeat(64)}]
    })
}

fn verify(input: &Value) -> Result<Value, String> {
    validate_request(&serde_json::to_vec(input).unwrap())
}

#[test]
fn verifies_single_and_grouped_upgrades() {
    let mut input = request();
    assert_eq!(
        verify(&input).unwrap(),
        json!({"schema":1,"verified":true,"updates":1})
    );
    input["trusted"]
        .as_array_mut()
        .unwrap()
        .push(json!({"package":"extra","version":"2.0.0","checksum":"d".repeat(64)}));
    input["candidate_lock"] = input["candidate_lock"]
        .as_str()
        .unwrap()
        .replace("1.0.2", "2.0.0")
        .replace(&"c".repeat(64), &"d".repeat(64))
        .into();
    assert_eq!(verify(&input).unwrap()["updates"], 2);
}

#[test]
fn rejects_unapproved_changes_or_unsupported_graphs() {
    for (key, from, to) in [
        ("file", "app/", "../"),
        ("candidate_lock", "1.0.2", "1.0.3"),
        ("candidate_lock", "bbbb", "abba"),
        ("candidate_lock", "github.com", "example.org"),
        ("candidate_lock", "version = 4", "version = 3"),
        ("original_lock", "1.0.0", "0.9.0"),
        ("original_manifest", "=1.0.0", "^1.0.0"),
        ("original_manifest", "[package]", "[workspace]\n[package]"),
    ] {
        let mut input = request();
        input[key] = input[key].as_str().unwrap().replace(from, to).into();
        assert!(verify(&input).is_err());
    }
    for (from, to) in [
        ("name = \"extra\"", "name = \"demo\""),
        ("github.com", "example.org"),
        (
            "name = \"demo\"",
            "name = \"demo\"\ndependencies = [\"extra\"]",
        ),
        ("\"demo\", \"extra\"", "\"demo\", \"demo\""),
    ] {
        let mut input = request();
        for key in ["original_lock", "candidate_lock"] {
            input[key] = input[key].as_str().unwrap().replace(from, to).into();
        }
        assert!(verify(&input).is_err());
    }
}

#[test]
fn refuses_missing_duplicate_or_invalid_grants() {
    let mut input = request();
    let grant = input["trusted"][0].clone();
    for trusted in [
        json!([]),
        json!([grant, grant]),
        json!([{"package":"demo","version":"1.10.0","checksum":"BAD"}]),
    ] {
        input["trusted"] = trusted;
        assert!(verify(&input).is_err());
    }
}

#[test]
fn rejects_downgrades_and_malformed_metadata_even_when_candidate_agrees() {
    for (version, checksum) in [
        ("0.9.0", "b".repeat(64)),
        ("1.0.0", "b".repeat(64)),
        ("1.1.0-beta.1", "b".repeat(64)),
        ("1.10.0", "b".repeat(63)),
        ("1.10.0", "B".repeat(64)),
    ] {
        let mut input = request();
        input["candidate_lock"] = input["candidate_lock"]
            .as_str()
            .unwrap()
            .replace("1.10.0", version)
            .replace(&"b".repeat(64), &checksum)
            .into();
        input["trusted"][0]["version"] = version.into();
        input["trusted"][0]["checksum"] = checksum.into();
        assert!(verify(&input).is_err());
    }
}

#[test]
fn exact_comparison_checks_prefix_replacements_gaps_and_suffix() {
    for (before, after) in [
        ("version = 4", "# changed\nversion = 4"),
        ("1.10.0", "1.10"),
        ("1.10.0\"\nsource", "1.10.0\"\n\nsource"),
        ("1.10.0", "1.10.0.1"),
    ] {
        let mut input = request();
        let candidate = input["candidate_lock"].as_str().unwrap();
        assert!(candidate.contains(before));
        input["candidate_lock"] = candidate.replace(before, after).into();
        assert!(verify(&input).is_err());
    }
    let mut input = request();
    let candidate = input["candidate_lock"].as_str().unwrap().to_owned();
    for suffix in [candidate.trim_end().to_owned(), format!("{candidate}\n")] {
        input["candidate_lock"] = suffix.into();
        assert!(verify(&input).is_err());
    }
}
