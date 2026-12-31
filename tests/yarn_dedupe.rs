//! The read-only projection uses independently constructed inert archive evidence.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const BAD: &[u8] = b"renovo: invalid or unsupported Yarn highest-existing-version preview\n";

fn cases() -> Vec<Value> {
    let fixture: Value = serde_json::from_str(include_str!("support/yarn_dedupe.json")).unwrap();
    fixture["cases"].as_array().unwrap().clone()
}

fn invoke_bytes(root: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        // Keep profiling artifacts out of the disposable project.
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn invoke(root: &Path, args: &[&str], input: &Value) -> Output {
    invoke_bytes(root, args, &serde_json::to_vec(input).unwrap())
}

fn accepted(root: &Path, command: &str, input: &Value) -> Value {
    let output = invoke(root, &[command], input);
    assert!(output.status.success() && output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn held(root: &Path, input: &Value) {
    let output = invoke(root, &["preview-yarn-dedupe-highest"], input);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, BAD);
    assert!(output.stdout.is_empty());
}

#[test]
fn only_highest_compatible_existing_identities_are_reassigned() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cases = cases();
    for case in cases.iter().filter(|case| !case["expected"].is_null()) {
        let expected = &case["expected"];
        let input = &case["input"];
        let output = accepted(root, "preview-yarn-dedupe-highest", input);
        assert_eq!(&output, expected, "{}", case["name"]);
        let before = accepted(
            root,
            "verify-yarn-graph",
            &json!({"schema":1,"manifest":input["manifest"],"lock":input["lock"]}),
        );
        let after = accepted(
            root,
            "verify-yarn-graph",
            &json!({"schema":1,"manifest":output["manifest"],"lock":output["lock"]}),
        );
        assert_eq!(before["selectors"], after["selectors"]);
        assert_eq!(before["direct"], after["direct"]);
        assert_eq!(input["manifest"], output["manifest"]);
        for lock in [&input["lock"], &output["lock"]] {
            let plan = accepted(
                root,
                "plan",
                &json!({"files":{"package.json":input["manifest"],"yarn.lock":lock},
                    "config":"{}","releases":{}}),
            );
            assert_eq!(plan["groups"], json!([]));
        }
        let mut repeated = expected.clone();
        repeated["moved_selectors"] = 0.into();
        repeated["removed_records"] = 0.into();
        assert_eq!(
            accepted(root, "preview-yarn-dedupe-highest", &case["repeat"]),
            repeated,
        );
        // A read-only proposal has no approved group, revision or archive
        // pair envelope and can never substitute for leaf verification.
        let leaf = invoke(root, &["verify-yarn", "dedupe", &"a".repeat(40)], &output);
        assert_eq!(leaf.status.code(), Some(1));
        assert!(leaf.stdout.is_empty());
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn deduplication_never_guesses_metadata_or_backtracks_to_a_lower_record() {
    let dir = tempfile::tempdir().unwrap();
    for case in cases()
        .into_iter()
        .filter(|case| case["expected"].is_null())
    {
        let input = &case["input"];
        // Both original graphs satisfy the general structural inspection;
        // the restricted mode independently holds changed edges and cycles.
        let report = accepted(
            dir.path(),
            "verify-yarn-graph",
            &json!({"schema":1,"manifest":input["manifest"],"lock":input["lock"]}),
        );
        assert!(report["selectors"].as_u64().unwrap() > 0);
        held(dir.path(), input);
    }
}

#[test]
fn complete_receipts_and_supported_authority_are_required() {
    let dir = tempfile::tempdir().unwrap();
    let original = cases().remove(0)["input"].clone();
    for case in 0..14 {
        let mut input = original.clone();
        match case {
            0 => input["trusted"][0]["peer_free"] = false.into(),
            1 => input["trusted"][0]["optional_free"] = false.into(),
            2 => input["trusted"][0]["script_free"] = false.into(),
            3 => input["trusted"][0]["tgz_base64"] = "wrong".into(),
            4 => input["trusted"][0]["dependencies"] = json!({"unknown":"1.0.0"}),
            5 => {
                input["trusted"].as_array_mut().unwrap().pop();
            }
            6 => {
                let duplicate = input["trusted"][0].clone();
                input["trusted"].as_array_mut().unwrap().push(duplicate);
            }
            7 => input["trusted"][0]["version"] = "1.0.1".into(),
            8 => input["trusted"][0]["resolved"] = "https://unknown.invalid/".into(),
            9 => input["trusted"][0]["unexpected"] = true.into(),
            10 => input["lock"] = input["lock"].as_str().unwrap().replace('\n', "\r\n").into(),
            11 => {
                input["lock"] = input["lock"]
                    .as_str()
                    .unwrap()
                    .replace("registry.yarnpkg.com", "registry.npmjs.org")
                    .into();
            }
            12 => {
                let mut manifest: Value =
                    serde_json::from_str(input["manifest"].as_str().unwrap()).unwrap();
                manifest["scripts"] = json!({});
                input["manifest"] = serde_json::to_string(&manifest).unwrap().into();
            }
            _ => {
                let mut manifest: Value =
                    serde_json::from_str(input["manifest"].as_str().unwrap()).unwrap();
                manifest["peerDependencies"] = json!({});
                input["manifest"] = serde_json::to_string(&manifest).unwrap().into();
            }
        }
        held(dir.path(), &input);
    }
    let text = serde_json::to_string(&original).unwrap().replacen(
        "\"dependencies\":{}",
        "\"dependencies\":{\"dup\":\"1.0.0\",\"dup\":\"1.0.0\"}",
        1,
    );
    let output = invoke_bytes(
        dir.path(),
        &["preview-yarn-dedupe-highest"],
        text.as_bytes(),
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, BAD);
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
