//! Fixed ordinary Helm chart pair is a finite local receipt, not authority
//! for broader chart contents, actual registry or archive metadata.
#[allow(dead_code)]
#[path = "support/leaf.rs"]
mod transaction;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn review() -> Value {
    serde_json::from_str(include_str!("support/helm_https_pair.json")).unwrap()
}
fn run(root: &Path, args: &[&str], request: Option<&Value>) -> Output {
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
    let written = request.map(|value| {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(value).unwrap())
    });
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    if let Some(Err(error)) = written {
        assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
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
fn baseline(root: &Path, object: &str) -> Value {
    let review = review();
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
    for (path, key) in [("Chart.yaml", "chart"), ("Chart.lock", "lock")] {
        fs::write(root.join(path), review["original"][key].as_str().unwrap()).unwrap();
    }
    transaction::git(root, &["add", "."]);
    transaction::git(root, &["commit", "-qm", "base"]);
    json!({"revision":transaction::git(root,&["rev-parse","HEAD"]).trim(),"review":review})
}
fn flags(report: &Value) {
    assert_eq!(report["reviewed_chart_lock_pair"], true);
    for key in [
        "runtime_verified",
        "source_verified",
        "archive_metadata_verified",
        "artifact_verified",
        "publication_authorized",
        "remote_stage",
    ] {
        assert_eq!(report[key], false);
    }
}
#[test]
fn fixed_chart_pair_local_lifecycle_preserves_exact_two_file_tree() {
    for object in ["sha1", "sha256"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let request = baseline(root, object);
        let base = request["revision"].as_str().unwrap();
        let git = |args: &[&str]| transaction::git(root, args);
        let initial = git(&["show-ref"]);
        let verified = success(run(
            root,
            &["verify-helm-https-chart-lock-pair", base],
            Some(&request),
        ));
        flags(&verified);
        let files = &verified["files"];
        assert_eq!(
            files,
            &json!({"Chart.yaml":request["review"]["candidate"]["chart"],
                               "Chart.lock":request["review"]["candidate"]["lock"]})
        );
        assert_eq!(git(&["show-ref"]), initial);
        let branch_args = ["branch-helm-https-chart-lock-pair", base];
        let branch = success(run(root, &branch_args, Some(&request)));
        flags(&branch);
        assert_eq!(branch["local"]["created"], true);
        let commit = branch["local"]["commit"].as_str().unwrap();
        let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")]);
        let tree = tree.trim();
        assert_eq!(git(&["rev-parse", &format!("{commit}^")]).trim(), base);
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
            "Chart.lock\nChart.yaml"
        );
        for path in ["Chart.yaml", "Chart.lock"] {
            assert_eq!(
                git(&["show", &format!("{commit}:{path}")]),
                files[path].as_str().unwrap()
            );
        }
        let stage = ["stage-check-helm-https-chart-lock-pair", base, tree, commit];
        let restore = ["restore-helm-https-chart-lock-pair", base, tree, commit];
        let report = success(run(root, &stage, Some(&request)));
        flags(&report);
        assert_eq!(report["files"], 2);
        let mut bad = request.clone();
        bad["review"]["trusted"][0]["new"]["sha256"] = json!("0".repeat(64));
        held(run(root, &stage, Some(&bad)));
        held(run(root, &["stage-check", base, tree, commit], None));
        let live = git(&["show-ref"]);
        let retry = success(run(root, &branch_args, Some(&request)));
        flags(&retry);
        assert_eq!(retry["local"]["created"], false);
        assert_eq!(retry["local"]["commit"], commit);
        success(run(root, &["withdraw-local", base, tree, commit], None));
        held(run(root, &stage, Some(&request)));
        held(run(root, &restore, Some(&bad)));
        held(run(root, &["restore-local", base, tree, commit], None));
        assert_eq!(
            git(&["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]).trim(),
            commit
        );
        let restored = success(run(root, &restore, Some(&request)));
        flags(&restored);
        assert_eq!(restored["restored"], true);
        assert_eq!(success(run(root, &stage, Some(&request))), report);
        assert_eq!(git(&["show-ref"]), live);
        assert_eq!(git(&["rev-parse", "HEAD"]).trim(), base);
        assert!(git(&["status", "--porcelain"]).is_empty());
    }
}

#[test]
fn local_fixture_requires_exact_frozen_pair_but_read_only_review_scope_remains() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let request = baseline(root, "sha1");
    let base = request["revision"].as_str().unwrap();
    let args = ["verify-helm-https-chart-lock-pair", base];
    let refs = transaction::git(root, &["show-ref"]);
    let mut changed = request.clone();
    let lock = changed["review"]["candidate"]["lock"].as_str().unwrap();
    let old = lock
        .lines()
        .find(|line| line.starts_with("generated: "))
        .unwrap();
    let fresh = lock.replace(old, "generated: \"2027-01-01T00:00:00Z\"");
    changed["review"]["candidate"]["lock_sha256"] =
        json!(format!("{:x}", Sha256::digest(fresh.as_bytes())));
    changed["review"]["candidate"]["lock"] = json!(fresh);
    assert_eq!(
        success(run(
            root,
            &["review-helm-chart-lock-pair"],
            Some(&changed["review"])
        ))["consistent"],
        true
    );
    held(run(root, &args, Some(&changed)));
    for (pointer, value) in [
        ("/revision", json!("a".repeat(40))),
        (
            "/review/authority",
            json!("https://other.example.invalid:18443/stable"),
        ),
        ("/review/index/sha256", json!("0".repeat(64))),
        ("/review/trusted/0/new/tgz_base64", json!("H4sIAAAA")),
    ] {
        let mut bad = request.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        held(run(root, &args, Some(&bad)));
        held(run(
            root,
            &["branch-helm-https-chart-lock-pair", base],
            Some(&bad),
        ));
    }
    assert_eq!(transaction::git(root, &["show-ref"]), refs);
}

#[test]
fn exact_closed_committed_chart_roster_and_original_bytes_are_required() {
    for variant in [
        "extra",
        "vendored",
        "alias",
        "mode",
        "missing",
        "stale",
        "different",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut request = baseline(root, "sha1");
        let original = request["revision"].as_str().unwrap().to_owned();
        let git = |args: &[&str]| transaction::git(root, args);
        match variant {
            "extra" => fs::write(root.join("values.yaml"), "fixture: true\n").unwrap(),
            "vendored" => {
                fs::create_dir(root.join("charts")).unwrap();
                fs::write(root.join("charts/fixture-a-1.0.0.tgz"), "inert marker").unwrap();
            }
            "alias" => fs::write(root.join("Chart.LOCK"), "other").unwrap(),
            "mode" => {
                git(&["update-index", "--chmod=+x", "Chart.yaml"]);
            }
            "missing" => fs::remove_file(root.join("Chart.lock")).unwrap(),
            "different" => fs::write(root.join("Chart.yaml"), "different\n").unwrap(),
            "stale" => {}
            _ => unreachable!(),
        }
        if !matches!(variant, "mode" | "stale") {
            git(&["add", "-A"]);
        }
        git(&["commit", "--allow-empty", "-qm", "scope change"]);
        if variant != "stale" {
            request["revision"] = git(&["rev-parse", "HEAD"]).trim().into();
        } else {
            assert_eq!(request["revision"], original);
        }
        let base = request["revision"].as_str().unwrap();
        let refs = git(&["show-ref"]);
        held(run(
            root,
            &["verify-helm-https-chart-lock-pair", base],
            Some(&request),
        ));
        held(run(
            root,
            &["branch-helm-https-chart-lock-pair", base],
            Some(&request),
        ));
        assert_eq!(git(&["show-ref"]), refs);
    }
}
