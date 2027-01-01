//! Run a pure local review and retain the runner's profile destination.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};

pub fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn inspect(command: &str, request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg(command)
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|f| ("LLVM_PROFILE_FILE", f)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), request).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{command}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
