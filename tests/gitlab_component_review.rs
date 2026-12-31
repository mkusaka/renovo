use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
const BASE: &str = "6666666666666666666666666666666666666666";
const NOW: u64 = 1_798_711_200;
const REGISTRY: &str = "https://gitlab.example.invalid";
const PROJECT: &str = "team/project";
const ENDPOINT: &str =
    "https://gitlab.example.invalid/api/v4/projects/team%2Fproject/repository/tags?per_page=100";
fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn seal(r: &mut Value) {
    let o = &mut r["observation"];
    o["sha256"] = json!(sha(o["body"].as_str().unwrap()));
    let row = json!([
        o["base"],
        o["package"],
        o["registry"],
        o["endpoint"],
        o["status"],
        o["observed_at"],
        o["complete"],
        o["sha256"]
    ]);
    r["trusted"]["observation_sha256"] = json!(sha(&row.to_string()));
    r["trusted"]["files_sha256"] = json!(sha(&r["files"].to_string()));
}
fn fixture(current: &str, strategy: &str, labels: &[&str]) -> Value {
    let rows:Vec<_>=labels.iter().enumerate().map(|(i,label)|json!({"name":label,"commit":{"id":format!("{:040x}",i+1),"created_at":"2025-01-01T00:00:00Z"}})).collect();
    let text = format!(
        "include:\n  - component: 'gitlab.example.invalid/team/project/fixture@{current}'\n    inputs:\n      stage: inert\n"
    );
    let mut r = json!({"schema":1,"base":BASE,"file":".gitlab-ci.yml","files":{".gitlab-ci.yml":text},
      "observation":{"base":BASE,"package":PROJECT,"registry":REGISTRY,"endpoint":ENDPOINT,"status":200,"complete":true,"observed_at":NOW-60,"body":serde_json::to_string(&rows).unwrap()},
      "trusted":{"base":BASE,"package":PROJECT,"registry":REGISTRY,"now":NOW,"max_response_age_seconds":60,"minimum_release_age_seconds":0,
        "minimum_release_age_buffer_seconds":0,"range_strategy":strategy,"ignore_unstable":true}});
    seal(&mut r);
    r
}
fn run(r: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("inspect-gitlab-component")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(r.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn report(r: &Value) -> Value {
    let out = run(r);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    for k in [
        "actual_registry_verified",
        "artifact_complete",
        "component_runtime_verified",
        "executable",
    ] {
        assert_eq!(v[k], false)
    }
    v
}
fn denied(r: &Value) {
    let out = run(r);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        b"renovo: invalid reviewed GitLab component metadata\n"
    );
}
#[test]
fn partial_precision_pin_and_selected_raw_tag_distinct() {
    let q = fixture(
        "v1.2",
        "pin",
        &[
            "v1.2.3",
            "1.2.5",
            "1.3.1",
            "v2.1.0",
            "v2.1.1-rc.1",
            "release-2.0.0",
        ],
    );
    let r = report(&q);
    assert_eq!(r["lookup_current"], "1.2.5");
    let p = r["proposals"].as_array().unwrap();
    assert_eq!(p.len(), 3);
    assert_eq!(p[0]["new_value"], "1.2.5");
    assert_eq!(p[0]["update_type"], "pin");
    assert_eq!(p[1]["new_value"], "v1.3");
    assert_eq!(p[1]["selected_version"], "1.3.1");
    assert_eq!(p[2]["new_value"], "v2.1");
    assert_eq!(p[2]["selected_version"], "v2.1.0");
    assert_eq!(r["tags"][5]["canonical_version"], Value::Null);
    assert_eq!(
        p[1]["manifest_preview"],
        "include:\n  - component: 'gitlab.example.invalid/team/project/fixture@v1.3'\n    inputs:\n      stage: inert\n"
    );
}
#[test]
fn latest_missing_partial_and_exact_current_distinct() {
    let q = fixture("~latest", "replace", &["v1.2.3", "v2.1.0"]);
    let r = report(&q);
    assert_eq!(r["lookup_current"], "v2.1.0");
    assert_eq!(r["proposals"], json!([]));
    let q = fixture("3", "replace", &["v1.2.3", "v2.1.0"]);
    let r = report(&q);
    assert_eq!(r["skip_reason"], "invalid-value");
    assert_eq!(r["lookup_current"], Value::Null);
    let q = fixture("1.2.4", "replace", &["v1.2.3", "1.3.1", "v2.1.0"]);
    let r = report(&q);
    assert_eq!(r["lookup_current"], "1.2.4");
    assert_eq!(r["proposals"][0]["selected_version"], "1.3.1");
    let q = fixture("1.2.3", "replace", &["v1.2.3", "1.3.1"]);
    let r = report(&q);
    assert_eq!(r["scope_complete"], false);
    assert_eq!(r["skip_reason"], "ambiguous-raw-current");
}
#[test]
fn exact_scope_and_transport_attestation_holds() {
    let q = fixture("v1.2", "replace", &["v1.2.3", "1.3.1", "v2.1.0"]);
    for path in [
        "nested/.gitlab-ci.yml",
        ".gitlab-ci.yaml",
        "README.MD",
        "renovate.json",
    ] {
        let mut r = q.clone();
        r["files"][path] = json!("inert");
        seal(&mut r);
        denied(&r);
    }
    for k in ["complete", "status", "endpoint"] {
        let mut r = q.clone();
        r["observation"][k] = json!(false);
        seal(&mut r);
        denied(&r);
    }
    let mut r = q.clone();
    r["observation"]["body"] = json!("[{\"name\":\"v1.0.0\",\"name\":\"v2.0.0\"}]");
    seal(&mut r);
    denied(&r);
    let r = fixture("v1.2", "replace", &["v1.2.3", "1.2.3", "v2.1.0"]);
    denied(&r);
    let mut r = q.clone();
    r["trusted"]["max_response_age_seconds"] = json!(59);
    let out = report(&r);
    assert_eq!(out["response_fresh"], false);
    assert_eq!(out["proposals"], json!([]));
}
