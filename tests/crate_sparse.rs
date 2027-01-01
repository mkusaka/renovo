//! Replay the pinned source's unlocked edits without invoking Cargo or a registry.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/crate-sparse.reference.json");
const FILE: &str = "Cargo.toml";

fn request(data: &Value, case: &Value) -> Value {
    let name = case["name"].as_str().unwrap();
    let key = format!("crate:{name}");
    let observed = &data["observed"]["catalogs"][name];
    let mut config = case["config"].clone();
    config["versioning"] = json!("cargo");
    json!({
        "files":{(FILE):case["manifest"],"README.md":"unchanged\n"},
        "releases":{}, "config":config.to_string(), "time":{"now":case["now"]},
        "crate_sparse":{(key):{
            "observed_at":case["now"],
            "query":{"packageName":name,"registryUrl":observed["registry"],"url":observed["calls"][0]},
            "config":data["controlled_config"],
            "body":data["records"][name]
        }}
    })
}

fn unchanged(input: &Value) {
    let plan = success(&["plan"], input);
    assert_eq!(plan["dependencies"], 1);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["groups"], json!([]));
}

#[test]
fn sparse_catalogs_preserve_all_six_edits_and_six_unchanged_manifests() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "7003b48d3eb2861ab2a3dec6e11559a81ebf24f24ee6b76c52cecfcbf5d1b90b"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    let mut count = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let mut q = request(&data, case);
        if case["manifest"] == row["after"] {
            unchanged(&q);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([FILE]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], "cargo");
            let update = &job["updates"][0];
            assert_eq!(update["dep"]["datasource"], "crate");
            assert_eq!(update["dep"]["file"], FILE);
            assert_eq!(update["dep"]["name"], case["name"]);
            assert_eq!(update["dep"]["current"], case["value"]);
            assert_eq!(update["next"], row["replan"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(FILE):row["after"]}));
            q["files"][FILE] = patch[FILE].clone();
            count += 1;
        }
        unchanged(&q);
    }
    assert_eq!(count, 6);
}

#[test]
fn explicit_zero_buffer_keeps_the_ordinary_caller_override() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let case = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == "last-before")
        .unwrap();
    let mut q = request(&data, case);
    unchanged(&q);
    q["config"] = json!({"versioning":"cargo","minimumReleaseAge":"1 day",
        "minimumReleaseAgeBuffer":"0 minutes"})
    .to_string()
    .into();
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "=0.1.2");
}
