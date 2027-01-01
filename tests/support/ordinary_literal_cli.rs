//! Shared exact offline command boundaries for supplied release metadata.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

pub fn invoke(args: &[&str], request: &Value) -> Output {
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

pub fn success(args: &[&str], request: &Value) -> Value {
    let out = invoke(args, request);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

pub fn single(request: &Value) -> Value {
    let report = success(&["plan"], request);
    assert_eq!(report["warnings"], json!([]));
    let [group] = report["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one ready group: {report}")
    };
    assert_eq!(group["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(group["jobs"][0]["updates"].as_array().unwrap().len(), 1);
    group.clone()
}
