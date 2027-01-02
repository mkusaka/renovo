//! Compare four independent manifests to the NuGet source. No
//! installation, package, tool, project or restore is run here.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/nuget-v3-registration.reference.json");
const SCRIPT_SOURCE: &[u8] = include_bytes!("../fixtures/nuget-paket-cake.reference.json");
const PAKET: &str = "paket.dependencies";
const CAKE: &str = "build.cake";
const PROJECT: &str = "App.csproj";
const TOOL: &str = "dotnet-tools.json";
const PACKAGE: &str = "NUnit";
const REG: &str = "https://api.nuget.org/v3/registration5-gz-semver2/nunit/index.json";

fn request(data: &Value, case: &Value) -> Value {
    json!({
        "files":{(case["file"].as_str().unwrap()):case["manifest"]}, "config":case["config"].to_string(),
        "releases":{}, "time":{"now":case["now"]},
        "nuget_v3_registration":{
            "observed_at":case["now"],
            "query":{"packageName":PACKAGE,"registryUrl":data["registry"]},
            "responses":data["responses"]
        }
    })
}

fn control(file: &str, label: &str) -> Value {
    let bytes = if matches!(file, PAKET | CAKE) {
        SCRIPT_SOURCE
    } else {
        SOURCE
    };
    let data: Value = serde_json::from_slice(bytes).unwrap();
    let case = data["records"][file]["cases"]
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
fn bare_project_and_exact_tool_match_source_edits_and_fresh_scans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "18984646d394524d43509eafc97f61ee3f4c057327976a78120cd61ddeb85f11"
    );
    verify_edits(SOURCE, [(PROJECT, "nuget"), (TOOL, "dotnet-tools")]);
}

#[test]
fn bare_paket_and_explicit_cake_match_source_edits_and_fresh_scans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SCRIPT_SOURCE)),
        "e9463cb82ded05ac9e22c55e5c57b8ec10ffdba24258180a8b3d228f579e1477"
    );
    verify_edits(SCRIPT_SOURCE, [(PAKET, "paket"), (CAKE, "cake")]);
}

fn verify_edits(source: &[u8], owners: [(&str, &str); 2]) {
    let data: Value = serde_json::from_slice(source).unwrap();
    for (file, manager) in owners {
        let record = &data["records"][file];
        let cases = record["cases"].as_array().unwrap();
        let rows = record["observed"]["rows"].as_array().unwrap();
        assert_eq!((cases.len(), rows.len()), (6, 6));
        let mut edits = 0;
        for (case, row) in cases.iter().zip(rows) {
            assert_eq!(case["label"], row["label"]);
            let mut q = request(&data, case);
            if row["after"] == case["manifest"] {
                no_ready(&q);
            } else {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], manager);
                let update = &job["updates"][0];
                assert_eq!(
                    update["dep"],
                    json!({"file":file,"manager":manager,
                "datasource":"nuget","name":PACKAGE,"current":case["current"]})
                );
                assert_eq!(update["next"], row["replan"]["currentValue"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                edits += 1;
            }
            no_ready(&q);
        }
        assert_eq!(edits, 4);
    }
}

#[test]
fn partial_registration_missing_date_and_lock_keep_the_same_group_on_hold() {
    let q = control(PROJECT, "latest");
    let ready = single(&q);
    let mut partial = q.clone();
    partial["nuget_v3_registration"]["responses"][REG]["items"][0]
        .as_object_mut()
        .unwrap()
        .remove("items");
    selector::held(
        &partial,
        &ready,
        "unsupported supplied NuGet V3 registration",
    );
    let mut no_date = q.clone();
    no_date["nuget_v3_registration"]["responses"][REG]["items"][0]["items"][5]["catalogEntry"]
        .as_object_mut()
        .unwrap()
        .remove("published");
    selector::held(
        &no_date,
        &ready,
        "unsupported supplied NuGet V3 registration",
    );
    let mut locked = q;
    locked["files"]["packages.lock.json"] = json!("{\"version\":1,\"dependencies\":{}}");
    selector::held(&locked, &ready, "unsupported supplied NuGet package owner");
}

#[test]
fn the_same_tool_observation_matures_after_the_fractional_boundary() {
    let mut q = control(TOOL, "before");
    no_ready(&q);
    q["time"]["now"] = json!(1_557_968_069);
    let ready = single(&q);
    assert_eq!(ready["jobs"][0]["updates"][0]["next"], "3.12.0");
    q["files"][TOOL] = json!(
        r#"{"version":1,"isRoot":true,"tools":{"NUnit":{"version":"2.6.2","commands":["example"]},"second":{"version":"2.6.2","commands":["other"]}}}"#
    );
    selector::held(&q, &ready, "unsupported supplied NuGet package owner");
}

#[test]
fn cake_bump_is_explicit_for_the_one_directive() {
    let mut q = control(CAKE, "latest");
    let ready = single(&q);
    let mut no_bump = q.clone();
    no_bump["config"] = json!(r#"{"separateMajorMinor":false}"#);
    selector::held(&no_bump, &ready, "unsupported supplied NuGet package owner");
    q["files"][CAKE] = json!("#tool nuget:?package=NUnit&version=2.6.1\n");
    selector::held(&q, &ready, "unsupported supplied NuGet package owner");
}

#[test]
fn bare_paket_requires_one_unlocked_main_group() {
    let mut q = control(PAKET, "earlier");
    let ready = single(&q);
    assert_eq!(ready["jobs"][0]["updates"][0]["next"], "2.6.2");
    let mut grouped = q.clone();
    grouped["files"][PAKET] = json!("group Test\nnuget NUnit 2.6.1\n");
    selector::held(&grouped, &ready, "unsupported supplied NuGet package owner");
    q["files"]["paket.lock"] = json!("NUGET\n  specs:\n    NUnit (2.6.1)\n");
    selector::held(&q, &ready, "unsupported supplied NuGet package owner");
}
