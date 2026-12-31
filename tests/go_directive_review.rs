use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
const BASE: &str = "6666666666666666666666666666666666666666";
const NOW: u64 = 1_798_711_200;
const REGISTRY: &str = "https://raw.githubusercontent.com/golang/website";
const ENDPOINT: &str =
    "https://raw.githubusercontent.com/golang/website/HEAD/internal/history/release.go";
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
        o["sha256"]
    ]);
    r["trusted"]["observation_sha256"] = json!(sha(&row.to_string()));
    r["trusted"]["files_sha256"] = json!(sha(&r["files"].to_string()));
}
fn fixture(manifest: &str, versions: &[[u64; 3]]) -> Value {
    let mut body = String::from("package history\n\nvar Releases = []*Release{\n");
    for [major, minor, patch] in versions {
        body.push_str(&format!("\t{{\n\t\tVersion: Version{{{major}, {minor}, {patch}}},\n\t\tDate: Date{{2024, 4, 3}},\n\t}},\n"));
    }
    body.push_str("\t{\n\t\tVersion: Version{9, 9, 9},\n\t\tFuture: true,\n\t},\n}\n");
    let mut r = json!({"schema":1,"base":BASE,"file":"go.mod","files":{"go.mod":manifest,"README.md":"inert\n"},
        "observation":{"base":BASE,"package":"go","registry":REGISTRY,"endpoint":ENDPOINT,"status":200,"observed_at":NOW-60,"body":body},
        "trusted":{"base":BASE,"package":"go","now":NOW,"max_response_age_seconds":60,"minimum_release_age_seconds":0,
        "minimum_release_age_buffer_seconds":0,"range_strategy":"bump"}});
    seal(&mut r);
    r
}
fn run(r: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("inspect-go-module-directive")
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
        "full_config_supported",
        "artifact_complete",
        "actual_runtime_verified",
        "executable",
    ] {
        assert_eq!(v[k], false);
    }
    v
}
fn denied(r: &Value) {
    let out = run(r);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        b"renovo: invalid reviewed Go directive metadata\n"
    );
}
#[test]
fn source_floor_target_literal_and_major_rewrite_separate() {
    let r = fixture(
        "module example.invalid/inert\r\n\r\ngo 1.16\r\n",
        &[[1, 16, 0], [1, 19, 5], [2, 0, 0]],
    );
    let out = report(&r);
    let floor = &out["lanes"][0];
    assert_eq!(out["floor_constraint"], "<=1.16.x");
    assert_eq!(out["source_crlf_normalization_boundary"], true);
    assert_eq!(floor["lookup_current"], "1.16.0");
    assert_eq!(floor["proposals"][0]["selected_version"], "1.19.5");
    assert_eq!(floor["proposals"][0]["new_value"], "1.19");
    assert_eq!(
        floor["proposals"][0]["manifest_preview"],
        "module example.invalid/inert\r\n\r\ngo 1.19\r\n"
    );
    assert_eq!(
        floor["proposals"][1]["source_scope"],
        "source_major_rewrite_held"
    );
    assert!(floor["proposals"][1]["manifest_preview"].is_null());
    assert_eq!(out["scope_complete"], false);
    let mut auto = r;
    auto["trusted"]["range_strategy"] = json!("auto");
    let out = report(&auto);
    assert_eq!(out["range_strategy"], "replace");
    assert_eq!(out["lanes"][0]["lookup_current"], "1.19.5");
    assert_eq!(out["lanes"][0]["proposals"].as_array().unwrap().len(), 1);
}
#[test]
fn incompatible_independent_floor_update_holds_while_toolchain_preview_remains() {
    let r = fixture(
        "module example.invalid/inert\ngo 1.20\ntoolchain go1.21.2\n",
        &[[1, 20, 0], [1, 21, 2], [1, 22, 2]],
    );
    let out = report(&r);
    assert_eq!(out["toolchain_constraint"], "1.21.2");
    assert_eq!(
        out["lanes"][0]["proposals"][0]["source_scope"],
        "separate_toolchain_below_proposed_floor"
    );
    assert!(out["lanes"][0]["proposals"][0]["manifest_preview"].is_null());
    assert_eq!(
        out["lanes"][1]["proposals"][0]["manifest_preview"],
        "module example.invalid/inert\ngo 1.20\ntoolchain go1.22.2\n"
    );
}
#[test]
fn checked_release_history_and_exact_owner_scope() {
    let base = fixture(
        "module example.invalid/inert\ngo 1.20\n",
        &[[1, 20, 0], [1, 21, 2]],
    );
    let mut stale = base.clone();
    stale["trusted"]["max_response_age_seconds"] = json!(59);
    let out = report(&stale);
    assert_eq!(out["scope_complete"], false);
    assert_eq!(out["lanes"][0]["proposals"], json!([]));
    for path in ["go.work", "nested/go.mod", "Go.Mod", "vendor/inert"] {
        let mut r = base.clone();
        r["files"][path] = json!("inert");
        seal(&mut r);
        denied(&r);
    }
    let mut r = base.clone();
    r["observation"]["body"] = json!(
        r["observation"]["body"]
            .as_str()
            .unwrap()
            .replace("Date{2024, 4, 3}", "Date{2024, 2, 30}")
    );
    seal(&mut r);
    denied(&r);
}
