//! Synthetic wheel and sdist payloads contain package metadata only.
use renovo::{lockfile::pip, providers, publish};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
#[path = "support/leaf.rs"]
mod transaction;

fn sample() -> Value {
    serde_json::from_str(include_str!("support/pip_hashes.json")).unwrap()
}
fn req() -> Value {
    sample()["request"].take()
}
fn source(input: &Value) -> &str {
    input["files"]["requirements.txt"].as_str().unwrap()
}
fn verify(input: &Value) -> Result<Value, &'static str> {
    publish::pip_hashes(
        &serde_json::to_vec(input).unwrap(),
        "weekly",
        &"a".repeat(40),
        false,
    )
}

#[test]
fn plan_and_review_together_without_executing_an_installer() {
    let input = req();
    let snapshot = json!({"schema":1,"files":input["files"],"config":"{groupName:'weekly'}",
        "releases":{"pypi:widget":["1.1.0"],"pypi:sample-lib":["1.1.0"]}});
    let report = pip::inspect(&serde_json::to_vec(&snapshot).unwrap()[..]).unwrap();
    assert_eq!(report["source_sha256"], input["source_sha256"]);
    assert_eq!(report["hashes"], 3);
    assert_eq!(report["groups"], json!([input["group"]]));
    let patch = verify(&input).unwrap();
    assert_eq!(patch, sample()["expected"]);
    let mut next = snapshot;
    next["files"] = patch;
    let after = pip::inspect(&serde_json::to_vec(&next).unwrap()[..]).unwrap();
    assert_eq!(after["source_sha256"], input["replacement_sha256"]);
    assert_eq!(after["groups"], json!([]));
}

#[test]
fn inspection_preserves_shared_catalogs_and_counts_trailing_bytes() {
    use std::io::Read;
    let input = req();
    let mut releases = json!({"pypi:widget":["1.1.0"],"pypi:sample-lib":["1.1.0"]});
    let index = releases.as_object_mut().unwrap();
    for n in 0..16_385 {
        index.insert(format!("pypi:other-{n}"), json!([]));
    }
    index.insert("pypi:other-0".into(), json!(vec!["1.0.0"; 16_385]));
    let raw=serde_json::to_vec(&json!({"schema":1,"files":input["files"],"config":"{groupName:'weekly'}","releases":releases})).unwrap();
    let padding = 4 * 1024 * 1024 - raw.len() as u64;
    let reader = |n| raw.as_slice().chain(std::io::repeat(b' ').take(n));
    let report = pip::inspect(reader(padding)).unwrap();
    assert_eq!(report["groups"], json!([input["group"]]));
    assert!(pip::inspect(reader(padding + 1)).is_err());
}

#[test]
fn inspection_rejects_positional_and_duplicate_catalogs() {
    let files = req()["files"].take();
    let releases = json!({"pypi:widget":["1.1.0"],"pypi:sample-lib":["1.1.0"]});
    let named = json!({"schema":1,"files":files,"config":"{}","releases":releases}).to_string();
    assert!(pip::inspect(named.as_bytes()).is_ok());
    for bad in [
        json!([1, files, "{}", releases]).to_string(),
        named.replacen(
            r#""files":{"#,
            r#""files":{"requirements.tx\u0074":"shadow","#,
            1,
        ),
        named.replacen(
            r#""releases":{"#,
            r#""releases":{"pypi:widge\u0074":[],"#,
            1,
        ),
        format!("{named} null"),
    ] {
        assert_ne!(bad, named);
        assert!(pip::inspect(bad.as_bytes()).is_err());
    }
    let optional = json!({"schema":1,"files":files,"config":null,"releases":null});
    assert!(pip::inspect(optional.to_string().as_bytes()).is_ok());
}

#[test]
fn generic_version_and_custom_edits_cannot_leave_old_hashes() {
    let input = req();
    let content = source(&input);
    assert!(
        providers::extract("requirements.txt", content)
            .unwrap()
            .is_empty()
    );
    let update = serde_json::from_value(input["group"]["updates"][0].clone()).unwrap();
    assert!(providers::edit(content, &update).is_err());
    let custom=renovo::custom::CustomManagers::parse(r#"{"customManagers":[{"customType":"regex","managerFilePatterns":["requirements.txt"],"matchStrings":["(?<depName>sample-lib)==(?<currentValue>[0-9.]+)"],"datasourceTemplate":"pypi"}]}"#).unwrap();
    let mut updates = custom.extract("requirements.txt", content).unwrap();
    assert_eq!(updates.len(), 1);
    let group = renovo::Group {
        name: "weekly".into(),
        updates: vec![renovo::Update {
            dep: updates.remove(0),
            next: "1.1.0".into(),
        }],
    };
    assert!(custom.edit(content, &group.updates[0]).is_err());
    let files = serde_json::from_value(input["files"].clone()).unwrap();
    assert!(publish::reconstruct_with(&group, &files, &custom).is_err());
    assert_eq!(
        providers::extract("requirements.txt", "demo==1.0.0\n")
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn malformed_duplicate_dropped_or_stale_rows_hold_the_entire_group() {
    let input = req();
    let original = source(&input);
    let first = input["trusted"][0]["old"][0]["sha256"].as_str().unwrap();
    let second = input["trusted"][0]["old"][1]["sha256"].as_str().unwrap();
    for invalid in [
        original.replace(first, second),
        original.replace(first, &"a".repeat(64)),
        original.replace("sha256:", "sha1:"),
        original.replace("sample-lib", "Sample_Lib"),
        original.replace("widget", "sample-lib"),
        original.replace("    --hash=", "  --hash="),
        original.replace("--require-hashes", "--index-url https://example.invalid"),
        original.replace(&format!("    --hash=sha256:{first} \\\n"), ""),
        format!("{original}widget==1.0.0\n"),
        format!("-r other.txt\n{original}"),
    ] {
        let mut bad = req();
        bad["source_sha256"] = format!("{:x}", Sha256::digest(invalid.as_bytes())).into();
        bad["files"]["requirements.txt"] = invalid.into();
        assert!(verify(&bad).is_err());
    }
    let mut stale = req();
    stale["files"]["requirements.txt"] = format!("# changed\n{original}").into();
    assert!(verify(&stale).is_err());
}

#[test]
fn verify_both_sides_and_every_artifact_identity() {
    for (path, value) in [
        ("/source_sha256", json!("a".repeat(64))),
        ("/replacement_sha256", json!("a".repeat(64))),
        (
            "/trusted/0/new/0/filename",
            json!("widget-1.1.0-py3-none-any.whl"),
        ),
        (
            "/trusted/0/old/0/filename",
            json!("sample_lib-1.1.0-py3-none-any.whl"),
        ),
        ("/trusted/0/new/1/sha256", json!("0".repeat(64))),
        ("/trusted/0/old/1/sha256", json!("0".repeat(64))),
        ("/trusted/0/old/1/yanked", json!(true)),
        ("/trusted/1/new/0/yanked", json!(true)),
        ("/trusted/1/new/0/data_base64", json!("invalid")),
        ("/trusted/0/old/1/data_base64", json!("invalid")),
        ("/trusted/1/package", json!("sample-lib")),
        ("/group/updates/0/dep/file", json!("other.txt")),
        ("/group/updates/0/dep/manager", json!("npm")),
    ] {
        let mut input = req();
        *input.pointer_mut(path).unwrap() = value;
        assert!(verify(&input).is_err());
    }
    for side in ["old", "new"] {
        let mut input = req();
        input["trusted"][0][side].as_array_mut().unwrap().reverse();
        assert!(verify(&input).is_err());
        input["trusted"][0][side].as_array_mut().unwrap().pop();
        assert!(verify(&input).is_err());
    }
}

#[test]
fn complete_hash_transaction_commits_once_and_holds_stale_inputs() {
    transaction::commit(
        req(),
        sample()["expected"].clone(),
        "verify-pip-hashes",
        "branch-pip-hashes",
    );
    transaction::reject(req(), "branch-pip-hashes", "");
}
