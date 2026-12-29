#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]

//! Only synthetic, deliberately unauthorized requests. No network or Podman.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    process::{Command, Stdio},
};

fn rejected(input: &[u8], extra: bool) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .arg("private-artifacts")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if extra {
        command.arg("unexpected");
    }
    let mut child = command.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(output.stderr == b"renovo: private artifact batch failed\n");
}

#[test]
fn malformed_private_inputs_and_surplus_arguments_are_redacted() {
    rejected(b"private-marker", true);
    rejected(b"{\"bearer\":\"private-marker\"}\n{}", false);
    rejected(&vec![b'x'; 65537], false);
}

#[test]
fn private_state_is_consumed_only_after_valid_pin_and_directory_checks() {
    let root = tempfile::tempdir().unwrap();
    let create = |name: &str| {
        let path = root.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let policy = create("policy").join("grant.json");
    let state = create("state");
    let tokens = create("tokens");
    let launches = create("launches");
    let output = create("results");
    let rev = "a".repeat(40);
    let body = serde_json::to_vec(&json!({
            "schema":1,"workers":1,"capacity_mib":128,
            "managers":{"npm":{"image":format!("sha256:{}","a".repeat(64)),"memory_mib":128,"timeout_secs":1}},
            "group":{"name":"private-marker","updates":[{"dep":{"file":"package.json","name":"demo",
                "manager":"npm","datasource":"npm","current":"1.0.0"},"next":"1.1.0"}]},
            "files":{"package.json":"{\"dependencies\":{\"demo\":\"1.0.0\"}}"}
        })).unwrap();
    let bytes=serde_json::to_vec(&json!({
        "schema":2,"batch_sha256":format!("{:x}",Sha256::digest(&body)), "repository":"operator/private-marker","revision":rev,
        "issued_at":1,"expires_at":2,"routes":[{"workspace":".","manager":"npm",
        "datasource":"npm","package":"demo","handle":"private-marker","endpoint":"https://example.invalid/demo"}]
    })).unwrap();
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&policy)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    let valid = json!({
        "schema":1,"repository":"operator/private-marker","revision":rev,
        "policy_sha256":format!("{:x}",Sha256::digest(&bytes)),
        "policy":policy,"secrets":tokens,"state":state,"launches":launches,"output":output
    });
    let attempt = |control: &Value| {
        let mut input = serde_json::to_vec(control).unwrap();
        input.push(b'\n');
        input.extend_from_slice(&body);
        rejected(&input, false);
        for dir in [&output, &launches, &tokens] {
            assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        }
    };
    for (key, field) in [
        ("policy_sha256", json!("0".repeat(64))),
        ("secrets", json!(state)),
        ("output", json!("relative")),
        ("bearer", json!("private-marker")),
    ] {
        let mut invalid = valid.clone();
        invalid[key] = field;
        attempt(&invalid);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 0);
    }
    // Metadata admission fails because the pinned policy is expired.
    // A second invocation cannot consume the same authenticated input.
    for _ in 0..2 {
        attempt(&valid);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
    }
}
