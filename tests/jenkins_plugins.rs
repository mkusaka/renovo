//! The reference and this ordinary CLI use the same two in-memory
//! update-site responses; no Jenkins, artifact or plugin is executed.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/jenkins-plugins.reference.json");
const FILE: &str = "jenkins/plugins.txt";
const PACKAGE: &str = "foobar";
const VERSIONS: &str = "https://updates.jenkins.io/current/plugin-versions.json";

fn request(data: &Value, case: &Value) -> Value {
    json!({
        "files":{(FILE):case["manifest"]}, "config":case["config"].to_string(),
        "releases":{}, "time":{"now":case["now"]},
        "jenkins_plugins":{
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
fn exact_jenkins_pins_match_update_site_source_edits_and_fresh_scans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "4ed55d80de86e171712a650d5694cf86951bcf5cfa8fe10e6401ac9a0d36d6c6"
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
            assert_eq!(job["manager"], "jenkins");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({"file":FILE,"manager":"jenkins",
                "datasource":"jenkins-plugins","name":PACKAGE,"current":case["current"]})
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
fn build_date_and_release_timestamp_mature_at_their_own_boundaries() {
    let mut q = control("build-before");
    no_ready(&q);
    q["time"]["now"] = json!(1589416201);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "2.0.0");
    let mut q = control("before");
    no_ready(&q);
    q["time"]["now"] = json!(1589416901);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "3.0.0");
}

#[test]
fn multiple_plugins_or_undated_upgrade_rows_stay_outside_the_observation() {
    let mut q = control("latest");
    let ready = single(&q);
    let mut extra = q.clone();
    extra["files"][FILE] = format!("{}other:1.0.0\n", q["files"][FILE].as_str().unwrap()).into();
    selector::held(
        &extra,
        &ready,
        "unsupported supplied Jenkins plugin declaration",
    );
    q["jenkins_plugins"]["responses"][VERSIONS]["plugins"][PACKAGE]["2.0.0"]
        .as_object_mut()
        .unwrap()
        .remove("buildDate")
        .unwrap();
    selector::held(&q, &ready, "unsupported supplied Jenkins update site");
}
