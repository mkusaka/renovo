use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "local Git fixture failed");
    String::from_utf8(out.stdout).unwrap()
}

pub fn cli(dir: &Path, command: &str, group: &str, request: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .env_clear()
        // Keep instrumented child output out of the disposable repository.
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .env("PATH", "/usr/bin:/bin")
        .args([command, group, request["revision"].as_str().unwrap()])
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
    let output = child.wait_with_output().unwrap();
    for bytes in [&output.stderr, &output.stdout] {
        assert!(!String::from_utf8_lossy(bytes).contains("H4sIA"));
    }
    if !output.status.success() {
        assert!(output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains(dir.to_str().unwrap()));
    }
    output
}

pub fn baseline(dir: &Path, mut input: Value) -> Value {
    git(dir, &["init", "-q", "-b", "main"]);
    for (path, text) in input["files"].as_object().unwrap() {
        fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        fs::write(dir.join(path), text.as_str().unwrap()).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "initial"]);
    input["revision"] = git(dir, &["rev-parse", "HEAD"]).trim().into();
    input
}

// Keep positional arrays in the exact Rust field order. A derived struct
// deserializer alone would accept each as a complete, valid approval.
fn malformed_reviews(input: &Value) -> [Value; 4] {
    let pair = &input["trusted"][0];
    let positional = |side: &str| {
        let mut bad = input.clone();
        let record = &mut bad["trusted"][0][side];
        if record.is_array() {
            let artifact = &mut record[0];
            *artifact = if artifact.get("yanked").is_some() {
                serde_json::json!([
                    artifact["filename"],
                    artifact["sha256"],
                    artifact["yanked"],
                    artifact["data_base64"]
                ])
            } else {
                serde_json::json!([
                    artifact["filename"],
                    artifact["sha256"],
                    artifact["data_base64"]
                ])
            };
        } else {
            *record = serde_json::json!([
                record["version"],
                record["resolved"],
                record["integrity"],
                record["script_free_leaf"],
                record["tgz_base64"]
            ]);
        }
        bad
    };
    let mut row = input.clone();
    row["trusted"][0] = serde_json::json!([pair["package"], pair["old"], pair["new"]]);
    let mut unknown = input.clone();
    unknown["group"]["updates"][0]["dep"]["unexpected"] = true.into();
    [positional("old"), positional("new"), row, unknown]
}

pub fn commit(request: Value, expected: Value, verify: &str, branch: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let input = baseline(path, request);
    let before = git(path, &["show-ref"]);
    if matches!(
        verify,
        "verify-yarn" | "verify-bun" | "verify-gradle" | "verify-pip-hashes"
    ) {
        for bad in malformed_reviews(&input) {
            assert!(!cli(path, verify, "weekly", &bad).status.success());
            assert!(!cli(path, branch, "weekly", &bad).status.success());
            assert_eq!(git(path, &["show-ref"]), before);
        }
    }
    let verified = cli(path, verify, "weekly", &input);
    assert!(verified.status.success() && verified.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&verified.stdout).unwrap(),
        expected
    );
    assert_eq!(git(path, &["show-ref"]), before);
    let published = cli(path, branch, "weekly", &input);
    assert!(published.status.success() && published.stderr.is_empty());
    let report: Value = serde_json::from_slice(&published.stdout).unwrap();
    let commit = report["commit"].as_str().unwrap();
    assert_eq!(report["created"], true);
    assert_eq!(
        git(path, &["rev-parse", &format!("{commit}^")]).trim(),
        input["revision"]
    );
    for (file, text) in expected.as_object().unwrap() {
        assert_eq!(git(path, &["show", &format!("{commit}:{file}")]), *text);
    }
    assert_eq!(git(path, &["rev-parse", "HEAD"]).trim(), input["revision"]);
    assert!(git(path, &["status", "--porcelain"]).is_empty());
    let again = cli(path, branch, "weekly", &input);
    assert!(again.status.success());
    let retry: Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(retry["created"], false);
    assert_eq!(retry["commit"], commit);
}

pub fn reject(request: Value, branch: &str, config: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut input = baseline(path, request);
    let before = git(path, &["show-ref"]);
    let (first, second, manifest) = if branch == "branch-gradle" {
        (
            "/trusted/0/old/0/data_base64",
            "/trusted/1/new/0/data_base64",
            "gradle/libs.versions.toml",
        )
    } else if branch == "branch-pip-hashes" {
        (
            "/trusted/0/old/0/data_base64",
            "/trusted/1/new/0/data_base64",
            "requirements.txt",
        )
    } else if branch == "branch-cargo-update" {
        (
            "/trusted/0/crate_base64",
            "/trusted/1/crate_base64",
            "Cargo.toml",
        )
    } else {
        (
            "/trusted/0/old/tgz_base64",
            "/trusted/1/new/tgz_base64",
            "package.json",
        )
    };
    for (pointer, value) in [
        (first, "H4sIAAAA"),
        (second, "H4sIAAAA"),
        ("/group/name", "unreviewed"),
        ("/revision", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
    ] {
        let mut bad = input.clone();
        *bad.pointer_mut(pointer).unwrap() = value.into();
        assert!(!cli(path, branch, "weekly", &bad).status.success());
        assert_eq!(git(path, &["show-ref"]), before);
    }
    let mut stale = input.clone();
    stale["files"][manifest] = format!(" {}", input["files"][manifest].as_str().unwrap()).into();
    assert!(!cli(path, branch, "weekly", &stale).status.success());
    assert_eq!(git(path, &["show-ref"]), before);
    if config.is_empty() {
        return;
    }
    fs::create_dir_all(path.join(config).parent().unwrap()).unwrap();
    fs::write(path.join(config), "# project configuration\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-qm", "new workspace"]);
    input["revision"] = git(path, &["rev-parse", "HEAD"]).trim().into();
    let before = git(path, &["show-ref"]);
    assert!(!cli(path, branch, "weekly", &input).status.success());
    assert_eq!(git(path, &["show-ref"]), before);
}
