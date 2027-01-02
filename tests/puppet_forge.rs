//! The CLI replay uses the complete archived Forge response. These tests
//! reconstruct just the four observed release rows and their owner fields.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/puppet-forge.reference.json");
const FILE: &str = "Puppetfile";
const MODULE: &str = "puppetlabs-apache";

fn request(data: &Value, case: &Value) -> Value {
    let releases: Vec<_> = [
        ("7.0.0", "2021-10-11 07:47:24 -0700"),
        ("6.5.1", "2021-08-25 04:16:27 -0700"),
        ("6.5.0", "2021-08-24 08:20:22 -0700"),
        ("6.4.0", "2021-08-02 06:49:41 -0700"),
    ]
    .into_iter()
    .map(|(version, created)| {
        let slug = format!("{MODULE}-{version}");
        json!({"slug":slug,"version":version,"created_at":created,"deleted_at":null,
            "uri":format!("/v3/releases/{slug}"),"file_uri":format!("/v3/files/{slug}.tar.gz")})
    })
    .collect();
    json!({
        "files":{(FILE):case["manifest"]}, "config":case["config"].to_string(),
        "releases":{}, "time":{"now":case["now"]},
        "puppet_forge":{
            "observed_at":case["now"],
            "query":{"packageName":MODULE,"registryUrl":data["registry"],"url":data["url"]},
            "body":{
                "uri":format!("/v3/modules/{MODULE}"),"slug":MODULE,
                "name":"apache","owner":{"slug":"puppetlabs"},"releases":releases,
                "deprecated_for":null,"deprecated_at":null,"superseded_by":null
            }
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
fn exact_puppetfile_pins_match_archived_source_edits_and_fresh_scans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "39b4adb06812bffbd81361862aa04d9ef89dfa9ce0d97f77a051b6833db7f37f"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (6, 6));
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
            assert_eq!(job["manager"], "puppet");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({"file":FILE,"manager":"puppet",
                "datasource":"puppet-forge","name":MODULE,"current":case["current"]})
            );
            assert_eq!(update["next"], row["replan"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(FILE):row["after"]}));
            q["files"][FILE] = patch[FILE].clone();
            edits += 1;
        }
        no_ready(&q);
    }
    assert_eq!(edits, 4);
}

#[test]
fn offset_and_release_order_keep_the_older_patch_ready_until_the_major_matures() {
    let mut q = control("earlier");
    q["puppet_forge"]["body"]["releases"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "6.5.1");
    q["time"]["now"] = json!(1634051845);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "7.0.0");
}

#[test]
fn multiple_modules_or_missing_release_dates_stay_outside_this_observation() {
    let mut q = control("latest");
    let ready = single(&q);
    let mut extra = q.clone();
    extra["files"][FILE] = format!(
        "{}mod 'puppetlabs-stdlib', '6.2.0'\n",
        q["files"][FILE].as_str().unwrap()
    )
    .into();
    selector::held(
        &extra,
        &ready,
        "unsupported supplied Puppetfile declaration",
    );
    q["puppet_forge"]["body"]["releases"][0]["created_at"] = Value::Null;
    selector::held(&q, &ready, "unsupported supplied Puppet Forge module");
}
