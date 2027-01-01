//! The archived source exercised the actual PyPI adapter, extraction,
//! lookup, edit and fresh lookup. Replay those records through the CLI.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/pypi-project.reference.json");

fn request(data: &Value, case: &Value) -> Value {
    let key = format!("pypi:{}", case["packageName"].as_str().unwrap());
    let project = case["project"].as_str().unwrap();
    let file = case["packageFile"].as_str().unwrap();
    json!({
        "files":{(file):case["manifest"],"README.md":"unchanged\n"},
        "config":case["config"].to_string(),
        "releases":{},
        "time":{"now":case["now"]},
        "pypi_projects":{(key):{
            "observed_at":case["now"],
            "query":data["observed"]["catalogs"][project]["query"],
            "body":data["projects"][project]
        }}
    })
}

fn scenario(data: &Value, label: &str) -> Value {
    let case = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == label)
        .unwrap();
    request(data, case)
}

fn unchanged(q: &Value) {
    let plan = success(&["plan"], q);
    assert_eq!(plan["dependencies"], 1);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["groups"], json!([]));
}

#[test]
fn project_pins_match_all_fifteen_original_results_and_fresh_manifests() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "fb3e006f171ed55610cad74336598ae17e054159871a431d8cffc5054905ea1f"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (15, 15));
    assert_eq!(data["observed"]["requests"], 30);
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let file = case["packageFile"].as_str().unwrap();
        let mut q = request(&data, case);
        if row["after"] == case["manifest"] {
            unchanged(&q);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([file]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], case["manager"]);
            let update = &job["updates"][0];
            assert_eq!(update["dep"]["name"], case["packageName"]);
            assert_eq!(update["dep"]["current"], case["current"]);
            assert_eq!(update["next"], row["replan"]["currentVersion"]);
            let edited = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(edited, json!({(file):row["after"]}));
            q["files"][file] = edited[file].clone();
            edits += 1;
        }
        unchanged(&q);
    }
    assert_eq!(edits, 12);
}

#[test]
fn a_mixed_release_stays_available_but_its_upgrade_depends_on_the_current_pin() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let body = &data["projects"]["azure-latest-mixed"];
    let available = success(&["releases", "pypi"], body);
    let labels = available.as_array().unwrap();
    assert!(labels.iter().any(|v| v == "0.1.6"));
    assert!(labels.iter().any(|v| v == "0.1.7"));

    let mut q = scenario(&data, "latest-mixed:pipenv");
    unchanged(&q);
    let deprecated = scenario(&data, "current-mixed:pipenv");
    assert_eq!(
        single(&deprecated)["jobs"][0]["updates"][0]["next"],
        "0.1.7"
    );

    // The existing label-only input has no per-version yanked flag.
    q.as_object_mut().unwrap().remove("pypi_projects");
    q["releases"]["pypi:azure-cli-monitor"] = available;
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "0.1.7");
}

#[test]
fn the_observed_age_buffer_respects_an_explicit_zero() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "ordinary:pip_requirements");
    // The latest upload is 394 minutes old. The observed default is 30
    // minutes; version 0.1.6 is deprecated, leaving no ready update.
    q["config"] = json!({"minimumReleaseAge":"380 minutes"})
        .to_string()
        .into();
    unchanged(&q);
    q["config"] = json!({"minimumReleaseAge":"380 minutes","minimumReleaseAgeBuffer":"0 minutes"})
        .to_string()
        .into();
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "0.1.7");
}
