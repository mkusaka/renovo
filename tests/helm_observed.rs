//! Local Helm metadata comparisons. The standalone oracle reads the complete
//! pinned index. These ordinary CLI tests project the recorded release rows.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

const SOURCE: &[u8] = include_bytes!("../fixtures/helm-index.reference.json");
const FILE: &str = "Chart.yaml";

fn request(data: &Value, case: &Value) -> Value {
    let name = case["name"].as_str().unwrap();
    let registry = data["registry"].as_str().unwrap();
    let releases = data["observed"]["catalogs"][name]["releases"]
        .as_array()
        .unwrap();
    let mut index = format!("apiVersion: v1\nentries:\n  {name}:\n");
    for row in releases {
        let version = row["version"].as_str().unwrap();
        let created = row["releaseTimestamp"].as_str().unwrap();
        let digest = row["newDigest"].as_str().unwrap();
        writeln!(index, "  - name: {name}\n    version: {version}").unwrap();
        writeln!(index, "    created: {created}\n    digest: {digest}").unwrap();
        writeln!(
            index,
            "    urls:\n    - {registry}/packages/{name}-{version}.tgz"
        )
        .unwrap();
    }
    json!({
        "files":{(FILE):case["manifest"],"README.md":"unchanged\n"},
        "releases":{}, "config":case["config"].to_string(), "time":{"now":case["now"]},
        "helm_index":{
            "observed_at":case["now"],
            "query":{"packageName":name,"registryUrl":registry,"url":format!("{registry}/index.yaml")},
            "body":index
        }
    })
}

fn no_ready(input: &Value) {
    let plan = success(&["plan"], input);
    assert_eq!(plan["dependencies"], 1);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["groups"], json!([]));
}

#[test]
fn chart_edits_match_every_recorded_version_and_fresh_plan() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "c705e626c31cc274a88f0b4d74ef427e54cd13ccd7838c7d83996f46044082da"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let mut q = request(&data, case);
        if case["manifest"] == row["after"] {
            no_ready(&q);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([FILE]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], "helmv3");
            let update = &job["updates"][0];
            assert_eq!(update["dep"]["datasource"], "helm");
            assert_eq!(update["dep"]["file"], FILE);
            assert_eq!(update["dep"]["name"], case["name"]);
            assert_eq!(update["dep"]["current"], case["current"]);
            assert_eq!(update["next"], row["replan"]["current"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(FILE):row["after"]}));
            q["files"][FILE] = patch[FILE].clone();
            edits += 1;
        }
        no_ready(&q);
    }
    assert_eq!(edits, 9);
}

#[test]
fn archive_precision_keeps_the_buffered_second_boundary() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    for (label, ready) in [
        ("airflow-before", false),
        ("airflow-after", true),
        ("airflow-no-buffer", true),
    ] {
        let case = data["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["label"] == label)
            .unwrap();
        let mut q = request(&data, case);
        let body = q["helm_index"]["body"].as_str().unwrap();
        let original = "2019-06-02T08:56:36.118847528Z";
        let normalized = "2019-06-02T08:56:36.118Z";
        assert_eq!(body.matches(normalized).count(), 1);
        q["helm_index"]["body"] = body.replace(normalized, original).into();
        if ready {
            assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "2.8.6");
        } else {
            no_ready(&q);
        }
    }
}
