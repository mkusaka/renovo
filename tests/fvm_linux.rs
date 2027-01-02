//! Stable Linux dates in the archived FVM source and the local CLI.
//! No Flutter SDK, downloaded archive, project or package manager.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/fvm-linux.reference.json");
const FILE: &str = ".fvmrc";
const PACKAGE: &str = "flutter/flutter";
const INDEX: &str =
    "https://storage.googleapis.com/flutter_infra_release/releases/releases_linux.json";

fn request(data: &Value, case: &Value) -> Value {
    json!({
        "files":{(FILE):case["manifest"]}, "config":case["config"].to_string(),
        "releases":{}, "time":{"now":case["now"]},
        "fvm_linux":{
            "observed_at":case["now"],
            "query":{"packageName":PACKAGE,"registryUrl":data["registry"]},
            "responses":data["responses"]
        }
    })
}

fn control(label: &str) -> Value {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let case = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["label"] == label)
        .unwrap();
    request(&data, case)
}

fn no_ready(q: &Value) {
    let report = success(&["plan"], q);
    assert_eq!(report["dependencies"], 1);
    assert_eq!(report["groups"], json!([]));
    assert_eq!(report["warnings"], json!([]));
}

#[test]
fn fvm_matches_source_edits_and_fresh_scans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "fe437630adf2f4ef86a1b811f73b4d7eb4e530707ae3c7647bac5d5e8304bfff"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (8, 8));
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let mut q = request(&data, case);
        if row["after"] == case["manifest"] {
            no_ready(&q);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([FILE]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], "fvm");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({"file":FILE,"manager":"fvm",
                "datasource":"flutter-version","name":"flutter","current":case["current"]})
            );
            assert_eq!(update["next"], row["replan"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(FILE):row["after"]}));
            q["files"][FILE] = patch[FILE].clone();
            edits += 1;
        }
        no_ready(&q);
    }
    assert_eq!(edits, 5);
}

#[test]
fn stable_age_windows_respect_both_fractional_cutoffs() {
    let mut q = control("prior-before");
    no_ready(&q);
    for (now, expected) in [
        (1_647_839_259, "2.10.2"),
        (1_648_869_662, "2.10.2"),
        (1_648_869_663, "2.10.3"),
    ] {
        q["time"]["now"] = json!(now);
        assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], expected);
    }
}

#[test]
fn missing_or_competing_stable_dates_hold_the_same_group() {
    let q = control("latest");
    let ready = single(&q);
    let mut undated = q.clone();
    let releases = &mut undated["fvm_linux"]["responses"][INDEX]["releases"];
    assert_eq!(releases[1]["version"], "2.10.3");
    releases[1].as_object_mut().unwrap().remove("release_date");
    selector::held(&undated, &ready, "unsupported supplied Flutter Linux index");
    let mut competing = q;
    let releases = competing["fvm_linux"]["responses"][INDEX]["releases"]
        .as_array_mut()
        .unwrap();
    let mut duplicate = releases[1].clone();
    duplicate["release_date"] = releases[2]["release_date"].clone();
    releases.push(duplicate);
    selector::held(
        &competing,
        &ready,
        "unsupported supplied Flutter Linux index",
    );
}
