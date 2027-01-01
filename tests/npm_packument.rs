//! Compare the actual pin decisions, exact buffers and fresh observations.
//! The capture uses both full archives and projected selection data;
//! the independent CLI driver also replays both through the Rust planner.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/npm-packument.reference.json");
const PATH: &str = "package.json";

fn request(data: &Value, case: &Value) -> Value {
    let manifest: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
    let mut supplied = json!({});
    for section in ["dependencies", "devDependencies"] {
        if let Some(dependencies) = manifest[section].as_object() {
            for name in dependencies.keys() {
                supplied[format!("npm:{name}")] = json!({
                    "observed_at":case["now"],
                    "query":data["observed"]["catalogs"][name]["query"],
                    "body":data["packuments"][name]
                });
            }
        }
    }
    json!({
        "files":{(PATH):case["manifest"],"README.md":"untouched\n"},
        "config":case["config"].to_string(), "time":{"now":case["now"]},
        "releases":{}, "npm_packuments":supplied
    })
}

fn check(q: &Value, row: &Value, remaining: &[Value]) {
    let plan = success(&["plan"], q);
    assert_eq!(plan["dependencies"], row["first"].as_array().unwrap().len());
    assert_eq!(plan["warnings"], json!([]));
    if remaining.is_empty() {
        assert_eq!(plan["groups"], json!([]));
        return;
    }
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected a single ready group: {plan}");
    };
    assert_eq!(group["checked_files"], json!([PATH]));
    let [job] = group["jobs"].as_array().unwrap().as_slice() else {
        panic!("expected one manifest job: {group}");
    };
    assert_eq!(job["manager"], "npm");
    let updates = job["updates"].as_array().unwrap();
    assert_eq!(updates.len(), remaining.len());
    for source_edit in remaining {
        let index = source_edit["depIndex"].as_u64().unwrap() as usize;
        let original = &row["first"][index];
        let update = updates
            .iter()
            .find(|u| u["dep"]["name"] == original["packageName"])
            .unwrap();
        assert_eq!(update["dep"]["manager"], "npm");
        assert_eq!(update["dep"]["file"], PATH);
        assert_eq!(update["dep"]["datasource"], "npm");
        assert_eq!(update["dep"]["current"], original["current"]);
        assert_eq!(update["next"], row["replan"][index]["current"]);
    }
    let edit = success(&["patch", group["name"].as_str().unwrap()], q);
    assert_eq!(edit, json!({(PATH):row["after"]}));
}

#[test]
fn exact_packuments_match_pinned_latest_deprecation_and_millisecond_age() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (9, 9));
    assert_eq!(data["observed"]["requests"], 44);
    let mut distribution = [0; 3];
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let mut q = request(&data, case);
        let edits = row["edits"].as_array().unwrap();
        distribution[edits.len()] += 1;
        check(&q, row, edits);
        if edits.len() == 2 {
            q["files"][PATH] = edits[0]["after"].clone();
            check(&q, row, &edits[1..]);
        }
        q["files"][PATH] = row["after"].clone();
        check(&q, row, &[]);
    }
    assert_eq!(distribution, [2, 6, 1]);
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

#[test]
fn an_explicit_zero_buffer_takes_precedence_over_the_observed_default() {
    // Native composition on the same archived body, not a new source case.
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "age-before");
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["minimumReleaseAgeBuffer"] = "0 seconds".into();
    q["config"] = config.to_string().into();
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "1.16.0");
}

#[test]
fn a_normal_package_rule_can_keep_a_ready_sibling_unchanged() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "combined-age");
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["packageRules"] = json!([{"matchPackageNames":["q"],"enabled":false}]);
    q["config"] = config.to_string().into();
    let group = single(&q);
    let update = &group["jobs"][0]["updates"][0];
    assert_eq!(update["dep"]["name"], "coffeelint");
    assert_eq!(update["next"], "1.15.0");
    let expected = q["files"][PATH]
        .as_str()
        .unwrap()
        .replace("1.14.2", "1.15.0");
    let edit = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(edit, json!({(PATH):expected}));
    q["files"][PATH] = edit[PATH].clone();
    let fresh = success(&["plan"], &q);
    assert_eq!(fresh["groups"], json!([]));
    assert_eq!(fresh["warnings"], json!([]));
}
