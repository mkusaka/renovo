//! The fixed NuGet source and native dotnet-sdk owner use the same
//! in-memory index and channels. No SDK or package manager runs.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/dotnet-sdk-index.reference.json");
const FILE: &str = "global.json";
const PACKAGE: &str = "dotnet-sdk";
const SIX: &str =
    "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata/6.0/releases.json";

fn request(data: &Value, case: &Value) -> Value {
    json!({
        "files":{(FILE):case["manifest"]}, "config":case["config"].to_string(),
        "releases":{}, "time":{"now":case["now"]},
        "dotnet_sdk_index":{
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
fn sdk_pins_match_nuget_source_edits_and_fresh_scans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "36f0a6a9de4925cb46d29d9e16552a0ec33b5b91d8dfde30cb0c7780b351d7f7"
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
            assert_eq!(job["manager"], "dotnet-sdk");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({"file":FILE,"manager":"dotnet-sdk",
                "datasource":"dotnet-version","name":PACKAGE,"current":case["current"]})
            );
            assert_eq!(update["next"], row["replan"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(FILE):row["after"]}));
            q["files"][FILE] = patch[FILE].clone();
            edits += 1;
        }
        no_ready(&q);
    }
    assert_eq!(edits, 6);
}

#[test]
fn three_sdk_bands_from_one_release_mature_together() {
    let mut q = control("earlier");
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "6.0.101");
    q["time"]["now"] = json!(1_663_115_401);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "6.0.401");
    let q = control("current");
    // Both SDKs in channel 7.0 are prereleases; 6.0.401 stays current.
    no_ready(&q);
}

#[test]
fn a_partial_index_or_missing_release_day_has_no_usable_catalog() {
    let q = control("cross");
    let ready = single(&q);
    // The fixed catalog comparison covers stable inputs and targets only.
    let mut previews = q.clone();
    previews["config"] = json!({"separateMajorMinor":false, "ignoreUnstable":false})
        .to_string()
        .into();
    selector::held(
        &previews,
        &ready,
        "unsupported supplied global.json SDK pin",
    );
    let mut partial = q.clone();
    partial["dotnet_sdk_index"]["responses"]
        .as_object_mut()
        .unwrap()
        .remove(SIX);
    selector::held(
        &partial,
        &ready,
        "unsupported supplied SDK index or channels",
    );
    let mut undated = q;
    undated["dotnet_sdk_index"]["responses"][SIX]["releases"][0]
        .as_object_mut()
        .unwrap()
        .remove("release-date");
    selector::held(
        &undated,
        &ready,
        "unsupported supplied SDK index or channels",
    );
}
