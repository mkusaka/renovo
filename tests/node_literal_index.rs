//! Plain supplied Node release indexes. Every case is an offline CLI
//! plan, a checked manifest transformation, or a fresh replan.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{invoke, single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/node-literal-index.reference.json");
const INDEXES: &[u8] = include_bytes!("support/original_node_index_cases.json");
const KEY: &str = "node-version:node";
const NOW: u64 = 1_798_761_600;

fn ordinary(case: &Value) -> Value {
    let data: Value = serde_json::from_slice(INDEXES).unwrap();
    let response = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == case["index"])
        .unwrap();
    let file = case["packageFile"].as_str().unwrap();
    json!({
        "files":{(file):case["manifest"],"README.md":"unchanged\n"},
        "releases":{},"time":{"now":NOW},
        "node_index":response["response"]["response"],
        "config":case["config"].to_string()
    })
}

fn scenario(label: &str) -> Value {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    ordinary(
        data["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["label"] == label)
            .unwrap(),
    )
}

fn next(q: &Value) -> String {
    single(q)["jobs"][0]["updates"][0]["next"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn both_managers_reproduce_ready_source_choices_exact_bytes_and_fresh_lookups() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "b3613531acbd93f8f8b0fdc774b84879be9310fdb6c00153f1668f0e2b9fd376"
    );
    assert_eq!(
        format!("{:x}", Sha256::digest(INDEXES)),
        "b22264ebf0c1525c1622547efedddccf5ccdbcd73f5d619941c0098807122948"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    assert_eq!(data["now"], NOW);
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let mut q = ordinary(case);
        let group = single(&q);
        let file = case["packageFile"].as_str().unwrap();
        let ready = &row["first"]["updates"][0];
        assert_eq!(ready["pending"], false);
        assert_eq!(group["checked_files"], json!([file]));
        assert_eq!(
            group["jobs"][0]["updates"][0],
            json!({
                "dep":{"manager":case["manager"],"file":file,"name":"node",
                       "datasource":"node-version","current":row["first"]["currentValue"]},
                "next":ready["value"],
            })
        );
        let edits = success(&["patch", group["name"].as_str().unwrap()], &q);
        assert_eq!(edits, json!({(file):row["edited"]}));
        q["files"][file] = edits[file].clone();
        let after = success(&["plan"], &q);
        assert_eq!(after["warnings"], json!([]));
        assert_eq!(after["groups"], json!([]));
        assert!(
            row["replan"]["updates"]
                .as_array()
                .unwrap()
                .iter()
                .all(|u| u["pending"] == true)
        );
    }
}

#[test]
fn shared_index_keeps_per_manager_policy_github_flags_and_legacy_labels() {
    let mut q = scenario("nodenv/stable");
    let tf: Value = serde_json::from_str(include_str!(
        "../fixtures/github-release-literals.reference.json"
    ))
    .unwrap();
    let profile = &tf["synthetic_release_cases"][1];
    assert_eq!(profile["label"], "terraform-version/source_prerelease");
    q["files"]["tools/.nvmrc"] = json!("# 東京\r\n  v14.15.0 # pin\r\n");
    q["files"][".terraform-version"] = profile["manifest"].clone();
    q["files"][".ruby-version"] = json!("3.3.0\n");
    q["releases"]["ruby-version:ruby"] = json!(["3.3.1"]);
    q["github_release_pages"] = json!({"github-releases:hashicorp/terraform":{
        "observed_at":tf["now"],"query":tf["observed"]["rows"][1]["source"]["query"],
        "payload":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":profile["nodes"]}
    }});
    q["config"] = json!(
        "{groupName:'runtime tools',separateMajorMinor:false,packageRules:[{matchManagers:['nvm'],ignoreUnstable:false}]}"
    );
    let report = success(&["plan"], &q);
    assert_eq!(report["warnings"], json!([]));
    assert_eq!(report["groups"].as_array().unwrap().len(), 1);
    let group = &report["groups"][0];
    assert_eq!(group["jobs"].as_array().unwrap().len(), 4);
    let patches = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(
        patches,
        json!({
            ".node-version":"14.17.6\n",
            "tools/.nvmrc":"# 東京\r\n  16.9.0 # pin\r\n",
            ".terraform-version":"12.0.1\n",
            ".ruby-version":"3.3.1\n"
        })
    );
    q["files"]
        .as_object_mut()
        .unwrap()
        .extend(patches.as_object().unwrap().clone());
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
}

#[test]
fn source_lts_schedule_and_release_flags_both_apply_past_the_maxima_threshold() {
    let mut q = scenario("nodenv/v_pin");
    let mut index: Vec<Value> = (0..=40)
        .rev()
        .map(|n| {
            let flag = if n == 40 {
                json!(false)
            } else {
                json!("Krypton")
            };
            json!({"version":format!("v24.19.{n}"), "lts":flag})
        })
        .collect();
    index.insert(0, json!({"version":"v26.0.0","lts":"synthetic"}));
    q["node_index"]["body"] = json!(Value::Array(index).to_string());
    q["config"] = json!("{separateMajorMinor:false}");
    let start = 1_793_145_600;
    q["node_index"]["observed_at"] = json!(start);
    q["time"]["now"] = json!(start);
    assert_eq!(next(&q), "24.19.39");
    q["time"]["now"] = json!(start + 1);
    assert_eq!(next(&q), "26.0.0");
}

#[test]
fn release_days_use_the_default_buffer_and_respect_source_overrides() {
    let mut q = scenario("nvm/latest_recent");
    let mut body: Value = serde_json::from_str(q["node_index"]["body"].as_str().unwrap()).unwrap();
    body[0]["date"] = json!("2026-12-29");
    q["node_index"]["body"] = json!(body.to_string());
    q["config"] = json!("{minimumReleaseAge:'3 days'}");
    q["time"]["now"] = json!(NOW + 1799);
    assert_eq!(next(&q), "24.22.2");
    q["time"]["now"] = json!(NOW + 1800);
    assert_eq!(next(&q), "24.22.3");
    q["time"]["now"] = json!(NOW);
    q["config"] = json!(
        "{minimumReleaseAge:'3 days',packageRules:[{matchSourceUrls:['https://github.com/nodejs/node'],minimumReleaseAgeBuffer:null}]}"
    );
    assert_eq!(next(&q), "24.22.3");
}

#[test]
fn old_labels_and_standalone_provider_edits_still_preserve_a_leading_v() {
    let mut q = scenario("nodenv/v_pin");
    let file = ".node-version";
    assert_eq!(next(&q), "24.22.3");
    let source = q["files"][file].as_str().unwrap();
    let dep = renovo::providers::extract(file, source)
        .unwrap()
        .pop()
        .unwrap();
    let update = renovo::Update {
        dep,
        next: "24.22.3".to_owned(),
    };
    assert_eq!(
        renovo::providers::edit(source, &update).unwrap(),
        "v24.22.3\n"
    );
    q.as_object_mut().unwrap().remove("node_index");
    q["releases"][KEY] = json!(["v24.19.0", "v24.22.3"]);
    let group = single(&q);
    assert_eq!(group["jobs"][0]["updates"][0]["next"], "v24.22.3");
    let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(patch, json!({(file):"v24.22.3\n"}));
}

#[test]
fn unsupported_input_is_not_a_partial_or_cross_manager_update() {
    let q = scenario("nvm/stable");
    for (file, content) in [
        (".tool-versions", "nodejs 14.15.0\n"),
        (".node-version", "14.15.0 # NVM syntax only\n"),
        ("nested/.nvmrc", "lts/*\n"),
        ("nested/.node-version", "14.15.1\n"),
    ] {
        let mut conflict = q.clone();
        conflict["files"][file] = json!(content);
        let out = invoke(&["plan"], &conflict);
        assert!(!out.status.success() && out.stdout.is_empty(), "{file}");
    }
    let mut repeated = q.clone();
    repeated["releases"][KEY] = json!(["14.17.6"]);
    let out = invoke(&["plan"], &repeated);
    assert!(!out.status.success() && out.stdout.is_empty());
    let out = invoke(&["plan-evidence"], &q);
    assert!(!out.status.success() && out.stdout.is_empty());
}
