//! Ordinary offline GitHub release observations. Never contact GitHub.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const SOURCE: &[u8] = include_bytes!("../fixtures/github-release-literals.reference.json");
const TF: &str = "github-releases:hashicorp/terraform";
const NOW: u64 = 1_727_740_800;

fn invoke(args: &[&str], request: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .args(args)
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|f| ("LLVM_PROFILE_FILE", f)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn success(args: &[&str], request: &Value) -> Value {
    let out = invoke(args, request);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn reference() -> Value {
    serde_json::from_slice(SOURCE).unwrap()
}

fn input(case: &Value, expected: &Value) -> Value {
    assert_eq!(case["label"], expected["label"]);
    let key = format!("github-releases:{}", case["packageName"].as_str().unwrap());
    let file = case["packageFile"].as_str().unwrap();
    json!({
        "files": {(file): case["manifest"], "README.md": "unchanged\n"},
        "config": case["config"].to_string(), "releases": {}, "time": {"now": NOW},
        "github_release_pages": {(key): {
            "observed_at": NOW, "query": expected["source"]["query"],
            "payload": {"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":case["nodes"]}
        }}
    })
}

fn control(label: &str) -> Value {
    let source = reference();
    let cases = source["synthetic_release_cases"].as_array().unwrap();
    let i = cases
        .iter()
        .position(|case| case["label"] == label)
        .unwrap();
    input(&cases[i], &source["observed"]["rows"][i])
}

fn single(request: &Value) -> Value {
    let report = success(&["plan"], request);
    assert_eq!(report["warnings"], json!([]));
    let [group] = report["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one ready group: {report}")
    };
    assert_eq!(group["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(group["jobs"][0]["updates"].as_array().unwrap().len(), 1);
    group.clone()
}

#[test]
fn three_managers_match_ready_updates_exact_edits_and_fresh_source_replans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "45681d84aa11fba8bffaae5be9985774e1540648ee38fc69810ffbd21f6ecbd9"
    );
    let source = reference();
    let cases = source["synthetic_release_cases"].as_array().unwrap();
    let rows = source["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    for (case, row) in cases.iter().zip(rows) {
        let mut request = input(case, row);
        let file = case["packageFile"].as_str().unwrap();
        let group = single(&request);
        let dep = json!({"file":file, "manager":case["manager"], "datasource":"github-releases",
                         "name":case["packageName"], "current":row["first"]["currentValue"]});
        let target = &row["first"]["updates"][0];
        assert_eq!(target["pending"], false);
        assert_eq!(group["checked_files"], json!([file]));
        assert_eq!(
            group["jobs"][0]["updates"][0],
            json!({"dep":dep, "next":target["value"]})
        );
        let edited = success(&["patch", group["name"].as_str().unwrap()], &request);
        assert_eq!(edited, json!({(file): row["edited"]}));
        request["files"][file] = edited[file].clone();
        let replan = success(&["plan"], &request);
        assert_eq!(replan["warnings"], json!([]));
        assert_eq!(replan["groups"], json!([]));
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
fn source_prereleases_do_not_hide_the_previous_numeric_maximum() {
    let mut q = control("terraform-version/source_prerelease");
    let nodes = &mut q["github_release_pages"][TF]["payload"]["nodes"];
    let seed = nodes[4].clone();
    *nodes = Value::Array(
        (0..40)
            .rev()
            .map(|n| {
                let mut row = seed.clone();
                row["version"] = json!(format!("v12.0.{n}"));
                row["id"] = json!(n);
                row["isPrerelease"] = json!(n == 39);
                row
            })
            .collect(),
    );
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "12.0.38");
    q["config"] =
        json!("{packageRules:[{matchManagers:['terraform-version'],ignoreUnstable:false}]}");
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "12.0.39");
}

#[test]
fn default_half_hour_buffer_applies_only_to_supplied_release_pages() {
    let mut q = control("terraform-version/young");
    q["config"] = json!("{minimumReleaseAge:'3 days'}");
    let boundary = 1_727_654_400 + 3 * 86_400 + 30 * 60;
    q["time"]["now"] = json!(boundary - 1);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "12.0.1");
    q["time"]["now"] = json!(boundary);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "12.0.2");
    q["time"]["now"] = json!(boundary - 1);
    q["config"] = json!("{minimumReleaseAge:'3 days',minimumReleaseAgeBuffer:null}");
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "12.0.2");
    q.as_object_mut().unwrap().remove("github_release_pages");
    q["config"] = json!("{minimumReleaseAge:'3 days'}");
    q["releases"][TF] = json!(["12.0.2"]);
    q["time"]["published"][TF] = json!({"12.0.2": 1_727_654_400});
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "12.0.2");
}

#[test]
fn combined_pages_keep_manager_scoped_policy_and_legacy_sibling() {
    let mut q = control("terraform-version/source_prerelease");
    for manager in ["terragrunt-version", "scalafmt"] {
        let other = control(&format!("{manager}/source_prerelease"));
        for field in ["github_release_pages", "files"] {
            q[field]
                .as_object_mut()
                .unwrap()
                .extend(other[field].as_object().unwrap().clone());
        }
    }
    q["files"][".node-version"] = json!("20.1.0\n");
    q["releases"]["node-version:node"] = json!(["20.1.1"]);
    q["config"] = json!(
        "{groupName:'runtime tools',packageRules:[{matchManagers:['terraform-version'],ignoreUnstable:false}]}"
    );
    let report = success(&["plan"], &q);
    assert_eq!(report["warnings"], json!([]));
    assert_eq!(report["groups"].as_array().unwrap().len(), 1);
    let group = &report["groups"][0];
    assert_eq!(group["jobs"].as_array().unwrap().len(), 4);
    let edited = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(
        edited,
        json!({
            ".terraform-version":"12.0.2\n",".terragrunt-version":"12.0.1\n",
            ".scalafmt.conf":"version = \"3.8.1\"",".node-version":"20.1.1\n"
        })
    );
    q["files"]
        .as_object_mut()
        .unwrap()
        .extend(edited.as_object().unwrap().clone());
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
}

#[test]
fn source_rule_uses_the_package_identity_and_the_original_date_only_format() {
    let mut q = control("terraform-version/source_prerelease");
    q["github_release_pages"][TF]["payload"]["nodes"][2]["releaseTimestamp"] = json!("2024-09-24");
    q["config"] = json!(
        "{minimumReleaseAge:'6 days',minimumReleaseAgeBuffer:null,packageRules:[{matchSourceUrls:['https://github.com/hashicorp/terraform'],ignoreUnstable:false}]}"
    );
    let group = single(&q);
    assert_eq!(group["jobs"][0]["updates"][0]["next"], "12.0.2");
    q["config"] = json!(
        "{minimumReleaseAge:'6 days',minimumReleaseAgeBuffer:null,packageRules:[{matchSourceUrls:['https://github.com/gruntwork-io/terragrunt'],ignoreUnstable:false}]}"
    );
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "12.0.1");
}

#[test]
fn unfinished_catalog_and_unreviewed_consumers_are_not_partial_updates() {
    let q = control("terraform-version/stable");
    let mut partial = q.clone();
    partial["github_release_pages"][TF]["payload"]["pageInfo"]["hasNextPage"] = json!(true);
    let mut conflict = q.clone();
    conflict["releases"][TF] = json!(["12.0.2"]);
    let mut shared = q.clone();
    shared["files"][".tool-versions"] = json!("terraform 12.0.0\n");
    for held in [partial, conflict, shared] {
        let out = invoke(&["plan"], &held);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    let out = invoke(&["plan-evidence"], &q);
    assert!(!out.status.success() && out.stdout.is_empty());
}
