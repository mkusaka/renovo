use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
const BASE: &str = "4444444444444444444444444444444444444444";
const NOW: u64 = 1_798_711_200;
const ENDPOINT: &str = "https://static.rust-lang.org/manifests.txt";
fn sha(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}
fn seal(r: &mut Value) {
    let o = &mut r["observation"];
    o["sha256"] = json!(sha(o["body"].as_str().unwrap()));
    let roster = json!([
        o["base"],
        o["package"],
        o["endpoint"],
        o["status"],
        o["observed_at"],
        o["sha256"]
    ]);
    r["trusted"]["observation_sha256"] = json!(sha(&roster.to_string()));
    r["trusted"]["files_sha256"] = json!(sha(&r["files"].to_string()));
}
fn fixture() -> Value {
    let mut r = json!({"schema":1,"base":BASE,"file":"rust-toolchain.toml","files":{"rust-toolchain.toml":"# inert\r\n[toolchain]\r\nchannel = '1.82' # pin\r\ncomponents = ['rustfmt']\r\n","README.md":"inert\n"},"observation":{"base":BASE,"package":"rust","endpoint":ENDPOINT,"status":200,"observed_at":NOW-50,"body":"static.rust-lang.org/dist/2024-10-19/channel-rust-1.82.0.toml\nstatic.rust-lang.org/dist/2024-10-18/channel-rust-1.82.0.toml\nstatic.rust-lang.org/dist/2024-10-20/channel-rust-1.82.1.toml\nstatic.rust-lang.org/dist/2024-11-05/channel-rust-1.83.0-beta.1.toml\nstatic.rust-lang.org/dist/2024-11-25/channel-rust-1.83.0.toml\nstatic.rust-lang.org/dist/2025-02-01/channel-rust-2.0.0.toml\nstatic.rust-lang.org/dist/2025-11-23/channel-rust-nightly.toml\nstatic.rust-lang.org/dist/2025-11-25/channel-rust-nightly.toml\nstatic.rust-lang.org/dist/2025-11-25/channel-rust-stable.toml\n"},"trusted":{"base":BASE,"package":"rust","now":NOW,"max_response_age_seconds":50,"minimum_release_age_seconds":0,"minimum_release_age_buffer_seconds":0,"range_strategy":"pin","ignore_unstable":true}});
    seal(&mut r);
    r
}
fn run(r: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("inspect-rust-toolchain-channel")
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
    for k in ["full_config_supported", "artifact_complete", "executable"] {
        assert_eq!(v[k], false);
    }
    v
}
fn held(r: &Value) {
    let out = run(r);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        out.stderr,
        b"renovo: invalid reviewed Rust toolchain channel metadata\n"
    );
    assert!(out.stdout.is_empty());
}
#[test]
fn actual_partial_pin_and_ordinary_replace_do_not_conflate_target_label() {
    let base = fixture();
    let r = report(&base);
    assert_eq!(r["lookup_current"], "1.82.1");
    assert_eq!(r["constraint"], "1.82");
    assert_eq!(r["duplicate_manifest_rows"], 1);
    assert_eq!(r["ignored_dated_channels"], 1);
    assert_eq!(r["projection_complete"], true);
    let candidates = r["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 3);
    for (c, (selected, value, kind)) in candidates.iter().zip([
        ("1.82.1", "1.82.1", "pin"),
        ("1.83.0", "1.83", "minor"),
        ("2.0.0", "2.0", "major"),
    ]) {
        assert_eq!(c["selected_version"], selected);
        assert_eq!(c["new_value"], value);
        assert_eq!(c["update_type"], kind);
        assert_eq!(c["value_is_exact_target"], selected == value);
        assert_eq!(
            c["manifest"],
            base["files"]["rust-toolchain.toml"]
                .as_str()
                .unwrap()
                .replace("1.82", value)
        );
    }
    let mut named = base.clone();
    named["files"]["rust-toolchain.toml"] = json!("[toolchain]\nchannel='nightly'\n");
    seal(&mut named);
    let r = report(&named);
    assert_eq!(r["lookup_current"], "nightly-2025-11-25");
    assert_eq!(r["candidates"][0]["new_value"], "nightly-2025-11-25");
    named["trusted"]["range_strategy"] = json!("replace");
    assert_eq!(report(&named)["candidates"], json!([]));
    named["files"]["rust-toolchain.toml"] =
        json!("[toolchain]\nchannel='nightly-2025-11-23-x86_64-unknown-linux-gnu'\n");
    seal(&mut named);
    let r = report(&named);
    assert_eq!(r["lookup_current"], "nightly-2025-11-25");
    assert_eq!(r["host_specific_hold"], true);
    assert_eq!(r["projection_complete"], false);
    assert_eq!(r["candidates"], json!([]));
}
#[test]
fn invalid_source_roster_and_caller_receipt_fail_closed() {
    let base = fixture();
    for path in [
        "rust-toolchain",
        "nested/rust-toolchain.toml",
        "Rust-Toolchain.toml",
        "README.MD",
    ] {
        let mut r = base.clone();
        r["files"][path] = json!("inert");
        seal(&mut r);
        held(&r);
    }
    for bad in [
        "[toolchain]\npath='./local'\n",
        "[toolchain]\nchannel='nightly-2025-02-30'\n",
        "[toolchain]\nchannel='1.82.0'\nchannel='1.83.0'\n",
    ] {
        let mut r = base.clone();
        r["files"]["rust-toolchain.toml"] = json!(bad);
        seal(&mut r);
        held(&r);
    }
    let mut wrong = base.clone();
    wrong["observation"]["endpoint"] = json!("https://wrong.invalid/manifests.txt");
    seal(&mut wrong);
    held(&wrong);
    let mut stale = base;
    stale["trusted"]["max_response_age_seconds"] = json!(49);
    let r = report(&stale);
    assert_eq!(r["projection_complete"], false);
    assert_eq!(r["response_fresh"], false);
    assert_eq!(r["candidates"], json!([]));
}
