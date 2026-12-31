use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
const BASE: &str = "6666666666666666666666666666666666666666";
const NOW: u64 = 1_798_711_200_000;
const REGISTRY: &str = "https://packages.typst.org/preview/index.json";
const SOURCE: &str = "https://example.invalid/fixture/inert";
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
        o["complete"],
        o["status"],
        o["observed_at_millis"],
        o["sha256"]
    ]);
    r["trusted"]["observation_sha256"] = json!(sha(&row.to_string()));
    r["trusted"]["files_sha256"] = json!(sha(&r["files"].to_string()));
}
fn fixture(current: &str, labels: &[&str]) -> Value {
    let rows:Vec<_>=labels.iter().map(|v|json!({"name":"inert","version":v,"repository":SOURCE,"updatedAt":1700000000000u64})).collect();
    let text = format!("#import \"@preview/inert:{current}\": *\n#let text = \"inert\"\n");
    let mut q = json!({"schema":1,"base":BASE,"file":"main.typ","files":{"main.typ":text},
      "observation":{"base":BASE,"package":"preview/inert","registry":REGISTRY,"status":200,"complete":true,"observed_at_millis":NOW-60000,"body":serde_json::to_string(&rows).unwrap()},
      "trusted":{"base":BASE,"package":"preview/inert","now_millis":NOW,"max_response_age_millis":60000,"minimum_release_age_millis":0,
      "minimum_release_age_buffer_millis":0,"range_strategy":"auto","ignore_unstable":true}});
    seal(&mut q);
    q
}
fn run(q: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("inspect-typst-coerced")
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
        .write_all(q.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn report(q: &Value) -> Value {
    let out = run(q);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    for k in [
        "actual_registry_verified",
        "artifact_complete",
        "typst_runtime_verified",
        "executable",
    ] {
        assert_eq!(r[k], false)
    }
    r
}
fn denied(q: &Value) {
    let out = run(q);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        b"renovo: invalid reviewed Typst package metadata\n"
    );
}
#[test]
fn source_prefix_current_and_raw_selected_target_separate() {
    let labels = ["v1.2.4", "v2.0.0"];
    let q = fixture("1.2.4", &labels);
    let r = report(&q);
    assert_eq!(r["lookup_current"], "v1.2.4");
    assert_eq!(r["proposals"][0]["selected_version"], "v2.0.0");
    assert_eq!(r["proposals"][0]["new_value"], "2.0.0");
    assert_eq!(
        r["proposals"][0]["manifest_preview"],
        "#import \"@preview/inert:2.0.0\": *\n#let text = \"inert\"\n"
    );
    let q = fixture("1.2.3", &labels);
    let r = report(&q);
    assert_eq!(r["lookup_current"], "1.2.3");
    assert_eq!(r["proposals"][1]["new_value"], "v2.0.0");
}
#[test]
fn partial_current_and_source_stability_are_separate() {
    let q = fixture("1.2", &["1.2.3", "v1.2.4", "1.3.0", "v2.0.0"]);
    let r = report(&q);
    assert_eq!(r["lookup_current"], "v1.2.4");
    assert_eq!(r["proposals"][0]["selected_version"], "1.3.0");
    let q = fixture("3", &["1.2.3", "2.0.0"]);
    let r = report(&q);
    assert_eq!(r["lookup_current"], "3");
    assert_eq!(r["proposals"], json!([]));
    let mut q = fixture("1.2.3", &["1.2.3", "1.3.1-beta.1"]);
    assert_eq!(report(&q)["proposals"], json!([]));
    q["trusted"]["ignore_unstable"] = json!(false);
    assert_eq!(
        report(&q)["proposals"][0]["selected_version"],
        "1.3.1-beta.1"
    );
}
#[test]
fn ambiguous_coercion_source_and_identity_hold() {
    let q = fixture("1.2.3", &["1.2.3", "v1.2.3", "v2.0.0"]);
    denied(&q);
    let q = fixture("1.2.3", &["1.2.3", "01.3.0"]);
    denied(&q);
    let base = fixture("1.2.3", &["1.2.3", "1.3.0"]);
    for path in ["extra.typ", "nested/main.typ", "README.MD"] {
        let mut q = base.clone();
        q["files"][path] = json!("inert");
        seal(&mut q);
        denied(&q)
    }
    let mut q = base.clone();
    let mut rows: Value = serde_json::from_str(q["observation"]["body"].as_str().unwrap()).unwrap();
    rows[1]["repository"] = json!("https://example.invalid/fixture/other");
    q["observation"]["body"] = json!(rows.to_string());
    seal(&mut q);
    denied(&q);
    let mut q = base;
    q["trusted"]["max_response_age_millis"] = json!(59999);
    let r = report(&q);
    assert_eq!(r["response_fresh"], false);
    assert_eq!(r["proposals"], json!([]));
}
