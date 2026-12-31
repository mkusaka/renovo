//! The read-only lock-only proposal keeps the declaration and unrelated bytes.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const LOCK: &str = "package-lock.json";
const MANIFEST: &str = "package.json";
const REV: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn request() -> Value {
    let mut input: Value = serde_json::from_str(include_str!("support/npm_graph.json")).unwrap();
    let request = &mut input["request"];
    request["trusted"].as_array_mut().unwrap().truncate(1);
    request["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    request["group"]["updates"][0]["next"] = json!("1.1.0");
    request.take()
}
fn invoke(request: &Value) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .args(["verify-npm-lock-only", "weekly", REV])
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn held(req: &Value) {
    let output = invoke(req);
    assert!(!output.status.success(), "{:?}", output.stdout);
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"renovo: invalid or unsupported npm graph\n");
}
fn decode(req: &Value) -> Value {
    serde_json::from_str(req["files"][LOCK].as_str().unwrap()).unwrap()
}

#[test]
fn exact_receipts_advance_only_the_selected_resolution() {
    let req = request();
    let old = &req["trusted"][0]["old"]["node"];
    let new = &req["trusted"][0]["new"]["node"];
    let original = req["files"][LOCK].as_str().unwrap();
    let mut expected = original.to_owned();
    for key in ["version", "resolved", "integrity"] {
        let before = format!("\"{key}\": {}", old[key]);
        let after = format!("\"{key}\": {}", new[key]);
        expected = expected.replacen(&before, &after, 1);
    }
    for newline in ["\n", "\r\n"] {
        let mut input = req.clone();
        input["files"][LOCK] = json!(original.replace('\n', newline));
        let output = invoke(&input);
        assert!(output.status.success() && output.stderr.is_empty());
        let proposed: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(proposed, json!({(LOCK): expected.replace('\n', newline)}));
        assert!(proposed.get(MANIFEST).is_none());
        let final_lock: Value = serde_json::from_str(proposed[LOCK].as_str().unwrap()).unwrap();
        let mut expected_lock = decode(&input);
        expected_lock["packages"]["node_modules/alpha"] = new.clone();
        assert_eq!(final_lock, expected_lock);
        // A stale receipt cannot be re-used after advancing the installation.
        input["files"][LOCK] = proposed[LOCK].clone();
        held(&input);
    }
}

#[test]
fn range_identity_receipts_and_all_incoming_edges_are_rechecked() {
    let req = request();
    for (pointer, value) in [
        ("/group/updates/0/next", json!("^1.1.0")),
        ("/group/updates/0/next", json!("1.0.1")),
        ("/group/updates/0/dep/file", json!("web/package.json")),
        ("/group/updates/0/dep/current", json!("^1.0.1")),
        ("/group/updates/0/dep/manager", json!("bun")),
        ("/trusted/0/old/script_free", json!(false)),
        ("/trusted/0/new/script_free", json!(false)),
        ("/trusted/0/new/node/dependencies/middle", json!("1.0.0")),
        (
            "/trusted/0/new/node/integrity",
            req["trusted"][0]["old"]["node"]["integrity"].clone(),
        ),
        (
            "/trusted/0/new/tgz_base64",
            req["trusted"][0]["old"]["tgz_base64"].clone(),
        ),
        ("/trusted", json!([])),
        ("/revision", json!("b".repeat(40))),
    ] {
        let mut bad = req.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        held(&bad);
    }
    for wrong in ["~1.0.0", "1.0.1", "^1.0", "^^1.0.0"] {
        let mut bad = req.clone();
        for file in [MANIFEST, LOCK] {
            let text = bad["files"][file].as_str().unwrap();
            bad["files"][file] = json!(text.replacen(
                "\"alpha\": \"^1.0.0\"",
                &format!("\"alpha\": \"{wrong}\""),
                1
            ));
        }
        bad["group"]["updates"][0]["dep"]["current"] = json!(wrong);
        held(&bad);
    }
    let mut bad = req.clone();
    let mut lock = decode(&bad);
    lock["packages"]["node_modules/foundation"]["dependencies"] = json!({"alpha":"~1.0.0"});
    bad["files"][LOCK] = json!(lock.to_string());
    held(&bad);
    let mut wrong_mode = req;
    wrong_mode["locked_only"] = json!({"before": {}, "after": {}});
    held(&wrong_mode);
}
