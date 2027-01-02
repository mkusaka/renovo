//! Archived Ruby runtime versions; no Ruby or package-manager execution.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/ruby-version-index.reference.json");
const INDEX: &str = "https://www.ruby-lang.org/en/downloads/releases/";

fn request(data: &Value, file: &str, case: &Value) -> Value {
    let package = if file == ".ruby-version" {
        "ruby"
    } else {
        "ruby-version"
    };
    json!({
        "files":{(file):case["manifest"]}, "config":case["config"].to_string(),
        "releases":{}, "time":{"now":case["now"]},
        "ruby_version_index":{
            "observed_at":case["now"],
            "query":{"packageName":package,"registryUrl":data["registry"]},
            "responses":data["responses"]
        }
    })
}

fn control(file: &str, label: &str) -> Value {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let case = data["records"][file]["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == label)
        .unwrap();
    request(&data, file, case)
}

fn no_ready(q: &Value) {
    let report = success(&["plan"], q);
    assert_eq!(report["dependencies"], 1);
    assert_eq!(report["groups"], json!([]));
    assert_eq!(report["warnings"], json!([]));
}

#[test]
fn ruby_version_index_matches_four_independent_source_owners() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "a1cd49eabc7a524fd20933f6c6b8b6afa60676307ddda4d59cc5403d13067938"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let records = data["records"].as_object().unwrap();
    assert_eq!(records.len(), 4);
    for (file, manager) in [
        (".ruby-version", "ruby-version"),
        (".tool-versions", "asdf"),
        (".prototools", "proto"),
        ("mise.toml", "mise"),
    ] {
        let cases = records[file]["cases"].as_array().unwrap();
        let rows = records[file]["observed"]["rows"].as_array().unwrap();
        assert_eq!((cases.len(), rows.len()), (6, 6));
        let mut edits = 0;
        for (case, row) in cases.iter().zip(rows) {
            assert_eq!(case["label"], row["label"]);
            assert_eq!(row["first"]["manager"], manager);
            let mut q = request(&data, file, case);
            if row["after"] == case["manifest"] {
                no_ready(&q);
            } else {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], manager);
                let update = &job["updates"][0];
                assert_eq!(
                    update["dep"],
                    json!({"file":file,"manager":manager,
                    "datasource":"ruby-version","name":"ruby","current":case["current"]})
                );
                assert_eq!(update["next"], row["replan"]["currentValue"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                edits += 1;
            }
            no_ready(&q);
        }
        assert_eq!(edits, 4);
    }
}

#[test]
fn ruby_release_day_uses_the_observed_midnight_utc_boundary() {
    let mut q = control(".ruby-version", "earlier");
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "2.5.3");
    q["time"]["now"] = json!(1_548_289_800);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "2.6.0");
}

#[test]
fn ruby_lookup_package_depends_on_the_owner_and_manifest_is_standalone() {
    for (file, other) in [
        (".ruby-version", "ruby-version"),
        (".tool-versions", "ruby"),
        (".prototools", "ruby"),
        ("mise.toml", "ruby"),
    ] {
        let q = control(file, "latest");
        let group = single(&q);
        let mut wrong = q.clone();
        wrong["ruby_version_index"]["query"]["packageName"] = json!(other);
        selector::held(&wrong, &group, "unsupported supplied Ruby release index");
        let mut siblings = q;
        siblings["files"][".ruby-gemset"] = json!("app\n");
        selector::held(&siblings, &group, "unsupported supplied Ruby version owner");
    }
}

#[test]
fn ruby_missing_day_or_an_unreviewed_label_holds_the_requested_group() {
    let q = control("mise.toml", "latest");
    let group = single(&q);
    for (old, new) in [("2018-12-25", ""), ("Ruby 2.6.0-rc2", "Ruby 2.6.0-head")] {
        let mut changed = q.clone();
        let body = &mut changed["ruby_version_index"]["responses"][INDEX];
        let original = body.as_str().unwrap();
        assert!(original.contains(old));
        *body = json!(original.replace(old, new));
        selector::held(&changed, &group, "unsupported supplied Ruby release index");
    }
}
