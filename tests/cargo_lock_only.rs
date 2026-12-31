//! Sealed standalone Cargo default-caret resolution-only local branch/recovery, no remote.
#[allow(dead_code)]
#[path = "support/leaf.rs"]
mod transaction;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn capture() -> Value {
    serde_json::from_str(include_str!("support/cargo_lock_only_caret_review.json")).unwrap()
}
fn request() -> Value {
    capture()["request"].take()
}
fn run(root: &Path, args: &[&str], value: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|value| ("LLVM_PROFILE_FILE", value)))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let written = value.map(|value| {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(value).unwrap())
    });
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    if let Some(Err(err)) = written {
        assert_eq!(err.kind(), std::io::ErrorKind::BrokenPipe);
        assert!(!output.status.success());
    }
    output
}
fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}
fn held(output: Output) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
}
fn baseline(root: &Path, object: &str, mut request: Value) -> Value {
    transaction::git(
        root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={object}"),
        ],
    );
    for (path, body) in request["files"].as_object().unwrap() {
        fs::write(root.join(path), body.as_str().unwrap()).unwrap();
    }
    fs::write(root.join("README.md"), "unrelated fixture").unwrap();
    transaction::git(root, &["add", "."]);
    transaction::git(root, &["commit", "-qm", "base"]);
    request["revision"] = transaction::git(root, &["rev-parse", "HEAD"]).trim().into();
    request
}

#[test]
fn lock_only_typed_branch_stage_restore_rechecks_full_receipt_and_unchanged_manifest() {
    for object in ["sha1", "sha256"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let request = baseline(root, object, request());
        let base = request["revision"].as_str().unwrap();
        let before = transaction::git(root, &["show-ref"]);
        let view = success(run(
            root,
            &["verify-cargo-lock-only", "weekly", base],
            Some(&request),
        ));
        assert_eq!(view.as_object().unwrap().len(), 1);
        assert_eq!(view, capture()["expected"]);
        assert_eq!(transaction::git(root, &["show-ref"]), before);
        let refs = transaction::git(root, &["show-ref"]);
        let mut bad = request.clone();
        bad["old_archives"][0]["crate_base64"] = json!("H4sIAAAA");
        held(run(
            root,
            &["branch-cargo-lock-only", "weekly", base],
            Some(&bad),
        ));
        assert_eq!(transaction::git(root, &["show-ref"]), refs);
        let branch = success(run(
            root,
            &["branch-cargo-lock-only", "weekly", base],
            Some(&request),
        ));
        let commit = branch["commit"].as_str().unwrap();
        let tree = transaction::git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        let tree = tree.trim();
        assert_eq!(
            transaction::git(
                root,
                &[
                    "diff-tree",
                    "--no-commit-id",
                    "--name-only",
                    "-r",
                    base,
                    commit
                ]
            )
            .trim(),
            "Cargo.lock"
        );
        assert_eq!(
            transaction::git(root, &["show", &format!("{commit}:Cargo.lock")]),
            view["Cargo.lock"].as_str().unwrap()
        );
        assert_eq!(
            transaction::git(root, &["show", &format!("{commit}:Cargo.toml")]),
            request["files"]["Cargo.toml"].as_str().unwrap()
        );
        let stage = ["stage-check-cargo-lock-only", "weekly", base, tree, commit];
        let restore = ["restore-cargo-lock-only", "weekly", base, tree, commit];
        let report = success(run(root, &stage, Some(&request)));
        assert_eq!(report["files"], 1);
        assert_eq!(report["publication_authorized"], false);
        held(run(root, &stage, Some(&bad)));
        success(run(root, &["withdraw-local", base, tree, commit], None));
        held(run(root, &stage, Some(&request)));
        held(run(root, &restore, Some(&bad)));
        let recovered = transaction::git(
            root,
            &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")],
        );
        assert_eq!(recovered.trim(), commit);
        success(run(root, &restore, Some(&request)));
        assert_eq!(success(run(root, &stage, Some(&request))), report);
        let retry = success(run(
            root,
            &["branch-cargo-lock-only", "weekly", base],
            Some(&request),
        ));
        assert_eq!(retry["created"], false);
        assert_eq!(retry["commit"], commit);
        assert_eq!(transaction::git(root, &["rev-parse", "HEAD"]).trim(), base);
        assert!(transaction::git(root, &["status", "--porcelain"]).is_empty());
    }
}

#[test]
fn closed_standalone_roster_holds_hidden_managers_and_controls() {
    for marker in [
        ".cargo/config.toml",
        "other/Cargo.toml",
        "rust-toolchain.toml",
        "build.rs",
        "CARGO.LOCK",
        "vendor/archive.crate",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut request = baseline(root, "sha1", request());
        let file = root.join(marker);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "inert fixture marker").unwrap();
        transaction::git(root, &["add", marker]);
        transaction::git(root, &["commit", "-qm", "hidden"]);
        let base = transaction::git(root, &["rev-parse", "HEAD"]);
        let base = base.trim();
        request["revision"] = base.into();
        let refs = transaction::git(root, &["show-ref"]);
        held(run(
            root,
            &["branch-cargo-lock-only", "weekly", base],
            Some(&request),
        ));
        assert_eq!(transaction::git(root, &["show-ref"]), refs);
    }
}

#[test]
fn verify_cargo_lock_only_binds_old_archive_and_actual_range() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = request();
    let base = original["revision"].as_str().unwrap();
    let args = ["verify-cargo-lock-only", "weekly", base];
    assert_eq!(
        success(run(root, &args, Some(&original))),
        capture()["expected"]
    );
    let mut variants = Vec::new();
    let mut exact = original.clone();
    let manifest = exact["files"]["Cargo.toml"]
        .as_str()
        .unwrap()
        .replace("fixture-leaf = \"1.0.0\"", "fixture-leaf = \"=1.0.0\"");
    exact["files"]["Cargo.toml"] = manifest.into();
    exact["group"]["updates"][0]["dep"]["current"] = json!("=1.0.0");
    variants.push(exact);
    let mut source_alias = original.clone();
    source_alias["files"]["Cargo.toml"] = original["files"]["Cargo.toml"]
        .as_str()
        .unwrap()
        .replace(
            "fixture-leaf = \"1.0.0\"",
            "fixture-leaf = { version = \"1.0.0\", registry = \"alternate\" }",
        )
        .into();
    variants.push(source_alias);
    let mut incompatible = original.clone();
    incompatible["group"]["updates"][0]["next"] = json!("2.0.0");
    incompatible["trusted"][0]["version"] = json!("2.0.0");
    variants.push(incompatible);
    let mut old_missing = original.clone();
    old_missing["old_archives"] = json!([]);
    variants.push(old_missing);
    let mut duplicate = original.clone();
    let row = duplicate["old_archives"][0].clone();
    duplicate["old_archives"].as_array_mut().unwrap().push(row);
    variants.push(duplicate);
    let mut unknown = original.clone();
    unknown["old_archives"][0]["source"] = json!("fixture");
    variants.push(unknown);
    let mut bad_digest = original.clone();
    bad_digest["old_archives"][0]["checksum"] = json!("f".repeat(64));
    variants.push(bad_digest);
    let mut yanked = original.clone();
    yanked["trusted"][0]["yanked"] = json!(true);
    variants.push(yanked);
    let mut hidden = original.clone();
    hidden["files"]["Cargo.toml"] = format!(
        "{}[workspace]\n",
        original["files"]["Cargo.toml"].as_str().unwrap()
    )
    .into();
    variants.push(hidden);
    for variant in variants {
        held(run(root, &args, Some(&variant)));
    }
}
