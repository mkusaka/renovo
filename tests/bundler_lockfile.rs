use renovo::lockfile::bundler::validate_request;
use serde_json::{Value, json};

fn lock(version: &str, checksum: &str) -> String {
    format!(
        "GEM
  remote: https://rubygems.org/
  specs:
    demo ({version})
    extra (2.0.0)

PLATFORMS
  ruby

DEPENDENCIES
  demo (= {version})
  extra (= 2.0.0)

CHECKSUMS
  demo ({version}) sha256={checksum}
  extra (2.0.0) sha256={}

BUNDLED WITH
   2.6.1
",
        "c".repeat(64)
    )
}

fn request() -> Value {
    json!({
        "file":"app/Gemfile",
        "original_manifest":"source 'https://rubygems.org'\n\ngem 'demo', '1.0.0'\ngem \"extra\", \"2.0.0\"\n",
        "original_lock":lock("1.0.0",&"a".repeat(64)),
        "candidate_lock":lock("1.1.0",&"b".repeat(64)),
        "trusted":[{"package":"demo","version":"1.1.0","checksum":"b".repeat(64)}]
    })
}

fn check(input: &Value) -> Result<Value, String> {
    validate_request(&serde_json::to_vec(input).unwrap())
}

#[test]
fn verifies_single_and_grouped_changes() {
    let mut input = request();
    assert_eq!(
        check(&input).unwrap(),
        json!({"schema":1,"verified":true,"updates":1})
    );
    input["trusted"]
        .as_array_mut()
        .unwrap()
        .push(json!({"package":"extra","version":"2.1.0","checksum":"d".repeat(64)}));
    input["candidate_lock"] = input["candidate_lock"]
        .as_str()
        .unwrap()
        .replace("2.0.0", "2.1.0")
        .replace(&"c".repeat(64), &"d".repeat(64))
        .into();
    assert_eq!(check(&input).unwrap()["updates"], 2);
}

#[test]
fn rejects_changes_outside_selected_versions_and_hashes() {
    for (from, to) in [
        ("2.0.0", "2.1.0"),
        ("bbbb", "cccc"),
        ("cccc", "bbbb"),
        ("2.6.1", "2.6.2"),
        ("ruby\n", "ruby\n  java\n"),
        ("gem", "pkg"),
        ("= 1.1.0", "= 1.0.0"),
    ] {
        let mut input = request();
        input["candidate_lock"] = input["candidate_lock"]
            .as_str()
            .unwrap()
            .replace(from, to)
            .into();
        assert!(check(&input).is_err());
    }
}

#[test]
fn rejects_nonleaf_or_ambiguous_inputs_even_if_both_locks_agree() {
    for (from, to) in [
        ("rubygems.org", "example.org"),
        ("    extra", "      other (1.0.0)\n    extra"),
        ("CHECKSUMS", "METADATA"),
        ("  ruby\n", "  ruby\n  java\n"),
        ("sha256=", "sha1="),
        ("  extra (= 2.0.0)", "  extra (= 2.1.0)"),
    ] {
        let mut input = request();
        for key in ["original_lock", "candidate_lock"] {
            input[key] = input[key].as_str().unwrap().replace(from, to).into();
        }
        assert!(check(&input).is_err());
    }
    for statement in [
        "gem 'extra', '2.0.0'",
        "gemspec",
        "source 'https://example.org'",
        "gem 'other', '~> 1.0'",
    ] {
        let mut input = request();
        input["original_manifest"] = format!(
            "{}{statement}\n",
            input["original_manifest"].as_str().unwrap()
        )
        .into();
        assert!(check(&input).is_err());
    }
}

#[test]
fn rejects_invalid_authorizations() {
    for (version, checksum) in [
        ("1.0.0", "a".repeat(64)),
        ("0.9.0", "b".repeat(64)),
        ("1.1.0", "A".repeat(64)),
        ("1.1.0", "1".repeat(63)),
    ] {
        let mut input = request();
        input["candidate_lock"] = lock(version, &checksum).into();
        input["trusted"][0]["version"] = version.into();
        input["trusted"][0]["checksum"] = checksum.into();
        assert!(check(&input).is_err());
    }
    let mut input = request();
    let grant = input["trusted"][0].clone();
    input["trusted"] = json!([grant, grant]);
    assert!(check(&input).is_err());
}
