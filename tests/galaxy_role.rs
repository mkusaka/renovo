//! Reconstruct the V1 identity and date fields from the source observations.
//! The independent CLI comparison uses the complete historical JSON pages.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/galaxy-role.reference.json");
const FILE: &str = "requirements.yml";

fn request(data: &Value, case: &Value) -> Value {
    let name = case["name"].as_str().unwrap();
    let (_, role) = name.split_once('.').unwrap();
    let mut results = Vec::new();
    for (key, catalog) in data["observed"]["catalogs"].as_object().unwrap() {
        let (owner, other) = key.split_once('.').unwrap();
        if other != role {
            continue;
        }
        let mut versions = Vec::new();
        for release in catalog["releases"].as_array().unwrap() {
            let mut item = json!({"name":release["version"]});
            if let Some(ts) = release.get("releaseTimestamp") {
                item["created"] = ts.clone();
            }
            versions.push(item);
        }
        results.push(json!({"name":role,"username":owner,"github_user":owner,
            "github_repo":format!("ansible-{role}"),
            "summary_fields":{"namespace":{"name":owner},"versions":versions}}));
    }
    json!({"files":{(FILE):case["manifest"],"README.md":"unchanged\n"},
        "config":case["config"].to_string(),"releases":{},"time":{"now":case["now"]},
        "galaxy_role":{"observed_at":case["now"],
            "query":{"packageName":name,"registryUrl":data["registry"],"url":case["url"]},
            "body":{"count":results.len(),"next":null,"previous":null,"results":results}}})
}

fn control(label: &str) -> Value {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let case = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == label)
        .unwrap();
    request(&data, case)
}

fn no_ready(q: &Value, undated: bool) {
    let report = success(&["plan"], q);
    assert_eq!(report["dependencies"], 1);
    assert_eq!(report["groups"], json!([]));
    let expected = if undated {
        let name = q["galaxy_role"]["query"]["packageName"].as_str().unwrap();
        json!([format!("galaxy:{name}: missing release timestamp")])
    } else {
        json!([])
    };
    assert_eq!(report["warnings"], expected);
}

#[test]
fn all_role_observations_match_source_literals_and_fresh_decisions() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "1a051a407308b947d1eecf9ae4ce7dbc1a52a82672d3d54485ce1853b1db156e"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    let mut changed = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let mut q = request(&data, case);
        let undated = case["label"].as_str().unwrap().ends_with("-undated");
        if row["after"] == case["manifest"] {
            no_ready(&q, undated);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([FILE]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], "ansible-galaxy");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({"name":case["name"],"current":case["current"],
                "manager":"ansible-galaxy","datasource":"galaxy","file":FILE})
            );
            assert_eq!(update["next"], row["replan"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(FILE):row["after"]}));
            q["files"][FILE] = patch[FILE].clone();
            changed += 1;
        }
        no_ready(&q, undated);
    }
    assert_eq!(changed, 6);
}

#[test]
fn both_same_spelling_owners_are_independent_of_result_position() {
    for (prefix, target) in [("upper", "4.22.0"), ("lower", "4.23.0")] {
        let mut q = control(&format!("{prefix}-minor"));
        let rows = q["galaxy_role"]["body"]["results"].as_array_mut().unwrap();
        assert_eq!(rows.len(), 2);
        rows.reverse();
        assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], target);

        let mut held = control(&format!("{prefix}-undated"));
        // Repeat a historical release_date as a synthetic control on all
        // versions. Without created it cannot satisfy the default age policy.
        let rows = held["galaxy_role"]["body"]["results"]
            .as_array_mut()
            .unwrap();
        for row in rows {
            let versions = row["summary_fields"]["versions"].as_array_mut().unwrap();
            for v in versions {
                v["release_date"] = "2024-01-25T11:04:58+01:00".into();
            }
        }
        no_ready(&held, true);
    }
}

#[test]
fn fractional_created_distinguishes_adjacent_whole_seconds_and_zero_buffer() {
    for (label, expected) in [
        ("before", None),
        ("after", Some("1.2.0")),
        ("older", Some("1.1.0")),
        ("zero", Some("1.2.0")),
    ] {
        let mut q = control(label);
        let newest = &mut q["galaxy_role"]["body"]["results"][0]["summary_fields"]["versions"][2];
        assert_eq!(newest["name"], "1.2.0");
        newest["created"] = "2019-10-28T01:51:11.502959Z".into();
        if let Some(target) = expected {
            assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], target);
        } else {
            no_ready(&q, false);
        }
    }
}

#[test]
fn role_and_collection_siblings_are_outside_the_single_role_observation() {
    let q = control("minor");
    let ready = single(&q);
    for block in [
        "  - name: DataDog.datadog\n    version: \"4.20.0\"\n",
        "collections:\n  - name: org.sample\n    version: \"2.0.0\"\n",
    ] {
        let mut mixed = q.clone();
        mixed["files"][FILE] = format!("{}{block}", q["files"][FILE].as_str().unwrap()).into();
        selector::held(&mixed, &ready, "unsupported supplied Galaxy role");
    }
}
