//! Sealed standalone npm resolution-only local branch/recovery, no remote.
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
            &["verify-npm-lock-only", "weekly", base],
            Some(&request),
        ));
        assert_eq!(view.as_object().unwrap().len(), 1);
        assert!(view.get("package-lock.json").is_some());
        assert_eq!(transaction::git(root, &["show-ref"]), before);
        let refs = transaction::git(root, &["show-ref"]);
        let mut bad = request.clone();
        bad["trusted"][0]["new"]["tgz_base64"] = json!("H4sIAAAA");
        held(run(
            root,
            &["branch-npm-lock-only", "weekly", base],
            Some(&bad),
        ));
        assert_eq!(transaction::git(root, &["show-ref"]), refs);
        let branch = success(run(
            root,
            &["branch-npm-lock-only", "weekly", base],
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
            "package-lock.json"
        );
        assert_eq!(
            transaction::git(root, &["show", &format!("{commit}:package-lock.json")]),
            view["package-lock.json"].as_str().unwrap()
        );
        assert_eq!(
            transaction::git(root, &["show", &format!("{commit}:package.json")]),
            request["files"]["package.json"].as_str().unwrap()
        );
        let stage = ["stage-check-npm-lock-only", "weekly", base, tree, commit];
        let restore = ["restore-npm-lock-only", "weekly", base, tree, commit];
        let report = success(run(root, &stage, Some(&request)));
        assert_eq!(report["files"], 1);
        assert_eq!(report["publication_authorized"], false);
        held(run(root, &stage, Some(&bad)));
        held(run(root, &["stage-check", base, tree, commit], None));
        success(run(root, &["withdraw-local", base, tree, commit], None));
        held(run(root, &stage, Some(&request)));
        held(run(root, &restore, Some(&bad)));
        held(run(root, &["restore-local", base, tree, commit], None));
        let recovered = transaction::git(
            root,
            &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")],
        );
        assert_eq!(recovered.trim(), commit);
        success(run(root, &restore, Some(&request)));
        assert_eq!(success(run(root, &stage, Some(&request))), report);
        let retry = success(run(
            root,
            &["branch-npm-lock-only", "weekly", base],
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
        ".npmrc",
        "other/package.json",
        "yarn.lock",
        "pnpm-workspace.yaml",
        "BUN.LOCK",
        "vendor/archive.tgz",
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
            &["branch-npm-lock-only", "weekly", base],
            Some(&request),
        ));
        assert_eq!(transaction::git(root, &["show-ref"]), refs);
    }
}

/// Existing synthetic npm graph fixture, independently fixed archive
/// receipts. Keep both root caret declarations unchanged while updating
/// both selected installed direct rows over their shared transitive chain.
fn dual_caret(line_end: &str) -> (Value, String) {
    let fixture: Value = serde_json::from_str(include_str!("support/npm_graph.json")).unwrap();
    let mut req = fixture["request"].clone();
    for path in ["package.json", "package-lock.json"] {
        let original = req["files"][path].as_str().unwrap();
        assert_eq!(original.matches(r#""widget": "1.0.1""#).count(), 1);
        req["files"][path] = original
            .replace(r#""widget": "1.0.1""#, r#""widget": "^1.0.1""#)
            .replace('\n', line_end)
            .into();
    }
    req["group"]["updates"][0]["next"] = "1.1.0".into();
    req["group"]["updates"][1]["dep"]["current"] = "^1.0.1".into();
    req["group"]["updates"][1]["next"] = "1.1.0".into();
    // The pre-existing fixture's independent paired expected lock already
    // contains both selected new records. Restore only the two root range
    // declarations to derive the independent expected lock-only bytes.
    let paired = fixture["expected"]["package-lock.json"].as_str().unwrap();
    assert_eq!(paired.matches(r#""alpha": "^1.1.0""#).count(), 1);
    assert_eq!(paired.matches(r#""widget": "1.1.0""#).count(), 1);
    let expected = paired
        .replace(r#""alpha": "^1.1.0""#, r#""alpha": "^1.0.0""#)
        .replace(r#""widget": "1.1.0""#, r#""widget": "^1.0.1""#)
        .replace('\n', line_end);
    (req, expected)
}

#[test]
fn ordinary_dual_caret_lock_only_preserves_shared_graph_and_line_endings() {
    for format in ["sha1", "sha256"] {
        for newline in ["\n", "\r\n"] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let (request, expected) = dual_caret(newline);
            let request = baseline(root, format, request);
            let base = request["revision"].as_str().unwrap();
            let refs = transaction::git(root, &["show-ref"]);
            let view = success(run(
                root,
                &["verify-npm-lock-only", "weekly", base],
                Some(&request),
            ));
            assert_eq!(view, json!({"package-lock.json":expected}));
            assert_eq!(transaction::git(root, &["show-ref"]), refs);
            let mut reversed = request.clone();
            reversed["group"]["updates"]
                .as_array_mut()
                .unwrap()
                .reverse();
            reversed["trusted"].as_array_mut().unwrap().reverse();
            assert_eq!(
                success(run(
                    root,
                    &["verify-npm-lock-only", "weekly", base],
                    Some(&reversed)
                )),
                view
            );
            let old: Value =
                serde_json::from_str(request["files"]["package-lock.json"].as_str().unwrap())
                    .unwrap();
            let new: Value = serde_json::from_str(&expected).unwrap();
            assert_eq!(old["packages"][""], new["packages"][""]);
            for name in ["middle", "foundation"] {
                let path = format!("node_modules/{name}");
                assert_eq!(old["packages"][&path], new["packages"][&path]);
            }
            for pair in request["trusted"].as_array().unwrap() {
                let name = pair["package"].as_str().unwrap();
                let path = format!("node_modules/{name}");
                assert_eq!(old["packages"][&path], pair["old"]["node"]);
                assert_eq!(new["packages"][&path], pair["new"]["node"]);
            }
            fs::write(root.join("README.md"), "ordinary staged notes\n").unwrap();
            transaction::git(root, &["add", "README.md"]);
            fs::write(root.join("README.md"), "ordinary working notes\n").unwrap();
            let status = transaction::git(root, &["status", "--porcelain"]);
            let index = transaction::git(root, &["write-tree"]);
            let args = ["branch-npm-lock-only", "weekly", base];
            let created = success(run(root, &args, Some(&request)));
            assert_eq!(created["created"], true);
            let commit = created["commit"].as_str().unwrap();
            let tree = transaction::git(root, &["rev-parse", &format!("{commit}^{{tree}}")])
                .trim()
                .to_owned();
            assert_eq!(
                transaction::git(root, &["show", "-s", "--format=%P", commit]).trim(),
                base
            );
            assert_eq!(
                transaction::git(root, &["diff", "--name-only", base, commit]),
                "package-lock.json\n"
            );
            assert_eq!(
                transaction::git(root, &["show", &format!("{commit}:package-lock.json")]),
                expected
            );
            assert_eq!(
                transaction::git(root, &["show", &format!("{commit}:package.json")]),
                request["files"]["package.json"].as_str().unwrap()
            );
            assert_eq!(
                transaction::git(root, &["show", &format!("{commit}:README.md")]),
                transaction::git(root, &["show", &format!("{base}:README.md")])
            );
            let stage = ["stage-check-npm-lock-only", "weekly", base, &tree, commit];
            let restore = ["restore-npm-lock-only", "weekly", base, &tree, commit];
            let observation = success(run(root, &stage, Some(&request)));
            assert_eq!(observation["files"], 1);
            assert_eq!(observation["publication_authorized"], false);
            assert_eq!(
                success(run(root, &["withdraw-local", base, &tree, commit], None))["restored"],
                false
            );
            assert_eq!(
                success(run(root, &restore, Some(&request))),
                json!({"restored":true,"commit":commit})
            );
            assert_eq!(success(run(root, &stage, Some(&request))), observation);
            let retry = success(run(root, &args, Some(&request)));
            assert_eq!(retry["created"], false);
            assert_eq!(retry["commit"], commit);
            assert_eq!(transaction::git(root, &["rev-parse", "HEAD"]).trim(), base);
            assert_eq!(transaction::git(root, &["status", "--porcelain"]), status);
            assert_eq!(transaction::git(root, &["write-tree"]), index);
            assert_eq!(
                fs::read_to_string(root.join("README.md")).unwrap(),
                "ordinary working notes\n"
            );
        }
    }
}
