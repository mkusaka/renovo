//! Exact private HTTPS uv leaf artifact review and local lifecycle.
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
    serde_json::from_str(include_str!("support/uv_https_leaf_local_review.json")).unwrap()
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
    for (path, key) in [("pyproject.toml", "manifest"), ("uv.lock", "lock")] {
        fs::write(
            root.join(path),
            request["review"]["original"][key].as_str().unwrap(),
        )
        .unwrap();
    }
    fs::write(root.join("README.md"), "unrelated fixture").unwrap();
    transaction::git(root, &["add", "."]);
    transaction::git(root, &["commit", "-qm", "base"]);
    request["revision"] = transaction::git(root, &["rev-parse", "HEAD"]).trim().into();
    request
}

#[test]
fn fixed_private_https_receipt_creates_exact_typed_pair_and_recovery() {
    for object in ["sha1", "sha256"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let request = baseline(root, object, request());
        let base = request["revision"].as_str().unwrap();
        let git = |args: &[&str]| transaction::git(root, args);
        let before = git(&["show-ref"]);
        let expected = capture()["expected"].clone();
        assert_eq!(
            success(run(
                root,
                &["verify-uv-https-leaf-lock-pair", base],
                Some(&request)
            )),
            expected
        );
        assert_eq!(git(&["show-ref"]), before);
        let mut bad = request.clone();
        bad["review"]["original"]["trusted"][0]["data_base64"] = json!("UEsDBAAAAA==");
        held(run(
            root,
            &["branch-uv-https-leaf-lock-pair", base],
            Some(&bad),
        ));
        assert_eq!(git(&["show-ref"]), before);
        let branch = success(run(
            root,
            &["branch-uv-https-leaf-lock-pair", base],
            Some(&request),
        ));
        let commit = branch["commit"].as_str().unwrap();
        let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")]);
        let tree = tree.trim();
        assert_eq!(
            git(&[
                "diff-tree",
                "--no-commit-id",
                "--name-only",
                "-r",
                base,
                commit
            ])
            .trim(),
            "pyproject.toml\nuv.lock"
        );
        for path in ["pyproject.toml", "uv.lock"] {
            assert_eq!(
                git(&["show", &format!("{commit}:{path}")]),
                expected[path].as_str().unwrap()
            );
        }
        let stage = ["stage-check-uv-https-leaf-lock-pair", base, tree, commit];
        let restore = ["restore-uv-https-leaf-lock-pair", base, tree, commit];
        let report = success(run(root, &stage, Some(&request)));
        assert_eq!(report["files"], 2);
        assert_eq!(report["publication_authorized"], false);
        held(run(root, &stage, Some(&bad)));
        held(run(root, &["stage-check", base, tree, commit], None));
        success(run(root, &["withdraw-local", base, tree, commit], None));
        held(run(root, &stage, Some(&request)));
        held(run(root, &restore, Some(&bad)));
        held(run(root, &["restore-local", base, tree, commit], None));
        assert_eq!(
            git(&["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]).trim(),
            commit
        );
        assert_eq!(
            success(run(root, &restore, Some(&request)))["restored"],
            true
        );
        assert_eq!(success(run(root, &stage, Some(&request))), report);
        let retry = success(run(
            root,
            &["branch-uv-https-leaf-lock-pair", base],
            Some(&request),
        ));
        assert_eq!(retry["created"], false);
        assert_eq!(retry["commit"], commit);
        assert_eq!(git(&["rev-parse", "HEAD"]).trim(), base);
        assert!(git(&["status", "--porcelain"]).is_empty());
    }
}

#[test]
fn local_scope_is_narrower_than_the_existing_read_only_authority_report() {
    use sha2::{Digest, Sha256};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = request();
    let base = original["revision"].as_str().unwrap();
    let args = ["verify-uv-https-leaf-lock-pair", base];
    assert_eq!(
        success(run(root, &args, Some(&original))),
        capture()["expected"]
    );
    let mut alternate: Value = serde_json::from_str(&original.to_string().replace(
        "wheels.example.invalid:18443",
        "alternate.example.invalid:18443",
    ))
    .unwrap();
    for side in ["original", "candidate"] {
        let digest = format!(
            "{:x}",
            Sha256::digest(alternate["review"][side]["lock"].as_str().unwrap())
        );
        alternate["review"][side]["lock_sha256"] = digest.into();
    }
    let digest = format!(
        "{:x}",
        Sha256::digest(alternate["review"]["index"]["html"].as_str().unwrap())
    );
    alternate["review"]["index"]["sha256"] = digest.into();
    assert_eq!(
        success(run(
            root,
            &["review-uv-https-leaf-lock-pair"],
            Some(&alternate["review"])
        ))["consistent"],
        true
    );
    held(run(root, &args, Some(&alternate)));
    let mut bad = Vec::new();
    let mut changed = original.clone();
    changed["review"]["candidate"]["trusted"]
        .as_array_mut()
        .unwrap()
        .pop();
    bad.push(changed);
    let mut changed = original.clone();
    changed["revision"] = json!("b".repeat(40));
    bad.push(changed);
    let mut changed = original.clone();
    changed["review"]["tool"]["binary_sha256"] = json!("f".repeat(64));
    bad.push(changed);
    let mut changed = original.clone();
    let lock = changed["review"]["candidate"]["lock"]
        .as_str()
        .unwrap()
        .replace("fixture-root", "different-root");
    let digest = format!("{:x}", Sha256::digest(&lock));
    changed["review"]["candidate"]["lock"] = lock.into();
    changed["review"]["candidate"]["lock_sha256"] = digest.into();
    bad.push(changed);
    for variant in bad {
        held(run(root, &args, Some(&variant)));
    }
}

#[test]
fn committed_hidden_uv_authority_and_other_roster_controls_hold() {
    for marker in [
        "uv.toml",
        "nested/uv.toml",
        ".python-version",
        ".env",
        "other/pyproject.toml",
        "UV.LOCK",
        "requirements-pinned.txt",
        "vendor/fixture.whl",
        "sitecustomize.py",
        "poetry.lock",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut request = baseline(root, "sha1", request());
        let file = root.join(marker);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "inert marker").unwrap();
        transaction::git(root, &["add", marker]);
        transaction::git(root, &["commit", "-qm", "marker"]);
        let base = transaction::git(root, &["rev-parse", "HEAD"]);
        let base = base.trim();
        request["revision"] = base.into();
        let refs = transaction::git(root, &["show-ref"]);
        held(run(
            root,
            &["branch-uv-https-leaf-lock-pair", base],
            Some(&request),
        ));
        assert_eq!(transaction::git(root, &["show-ref"]), refs);
    }
}
