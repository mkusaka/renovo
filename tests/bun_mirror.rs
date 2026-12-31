//! Sealed standalone Bun explicit private mirror leaf reviews, no remote.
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

fn capture(mode: &str) -> Value {
    let data: Value =
        serde_json::from_str(include_str!("support/bun_1_5_0_private_review.json")).unwrap();
    data[mode].clone()
}
fn request(mode: &str) -> Value {
    capture(mode)["request"].take()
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
fn exact_actual_pair_and_unchanged_range_maintenance_have_typed_local_lifecycles() {
    for mode in ["paired", "maintenance"] {
        for object in ["sha1", "sha256"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let request = baseline(root, object, request(mode));
            let base = request["revision"].as_str().unwrap();
            let git = |args: &[&str]| transaction::git(root, args);
            let before = git(&["show-ref"]);
            let expected = capture(mode)["expected"].clone();
            assert_eq!(
                success(run(
                    root,
                    &["verify-bun-mirror", mode, base],
                    Some(&request)
                )),
                expected
            );
            assert_eq!(git(&["show-ref"]), before);
            let mut bad = request.clone();
            bad["trusted"][0]["old"]["tgz_base64"] = json!("H4sIAAAA");
            held(run(root, &["branch-bun-mirror", mode, base], Some(&bad)));
            assert_eq!(git(&["show-ref"]), before);
            let branch = success(run(
                root,
                &["branch-bun-mirror", mode, base],
                Some(&request),
            ));
            let commit = branch["commit"].as_str().unwrap();
            let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")]);
            let tree = tree.trim();
            let changed = git(&[
                "diff-tree",
                "--no-commit-id",
                "--name-only",
                "-r",
                base,
                commit,
            ]);
            let expected_set: std::collections::BTreeSet<_> = expected
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(
                changed.lines().collect::<std::collections::BTreeSet<_>>(),
                expected_set
            );
            for path in ["package.json", "bun.lock", "bunfig.toml"] {
                let raw = expected
                    .get(path)
                    .unwrap_or(&request["files"][path])
                    .as_str()
                    .unwrap();
                assert_eq!(git(&["show", &format!("{commit}:{path}")]), raw);
            }
            let stage = ["stage-check-bun-mirror", mode, base, tree, commit];
            let restore = ["restore-bun-mirror", mode, base, tree, commit];
            let report = success(run(root, &stage, Some(&request)));
            assert_eq!(report["files"], expected.as_object().unwrap().len());
            assert_eq!(report["publication_authorized"], false);
            held(run(root, &stage, Some(&bad)));
            success(run(root, &["withdraw-local", base, tree, commit], None));
            held(run(root, &stage, Some(&request)));
            held(run(root, &restore, Some(&bad)));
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
                &["branch-bun-mirror", mode, base],
                Some(&request),
            ));
            assert_eq!(retry["created"], false);
            assert_eq!(retry["commit"], commit);
            assert_eq!(git(&["rev-parse", "HEAD"]).trim(), base);
            assert!(git(&["status", "--porcelain"]).is_empty());
        }
    }
}

#[test]
fn exact_raw_authority_receipt_and_mode_reject_drift() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for mode in ["paired", "maintenance"] {
        let original = request(mode);
        let base = original["revision"].as_str().unwrap();
        let args = ["verify-bun-mirror", mode, base];
        assert_eq!(
            success(run(root, &args, Some(&original))),
            capture(mode)["expected"]
        );
        let mut bad = Vec::new();
        let mut changed = original.clone();
        changed["registry"] = json!("https://example.invalid/");
        bad.push(changed);
        let mut changed = original.clone();
        changed["files"]["bunfig.toml"] =
            json!("[install]\nregistry = \"http://127.0.0.1:18445/\"\n");
        bad.push(changed);
        let mut changed = original.clone();
        changed["mode"] = json!(if mode == "paired" {
            "maintenance"
        } else {
            "paired"
        });
        bad.push(changed);
        let mut changed = original.clone();
        let old = changed["files"]["bun.lock"]
            .as_str()
            .unwrap()
            .replace("http://127.0.0.1:18444/", "https://registry.npmjs.org/");
        changed["files"]["bun.lock"] = old.into();
        bad.push(changed);
        let mut changed = original.clone();
        changed["trusted"].as_array_mut().unwrap().pop();
        bad.push(changed);
        let mut changed = original.clone();
        changed["trusted"][1]["new"]["version"] = json!("2.0.1");
        bad.push(changed);
        let mut changed = original.clone();
        changed["trusted"][0]["old"]["tgz_base64"] = json!("H4sIAAAA");
        bad.push(changed);
        let mut changed = original.clone();
        changed["trusted"][0]["new"]["resolved"] =
            json!("https://registry.npmjs.org/renovo-bun-leaf/-/renovo-bun-leaf-1.1.0.tgz");
        bad.push(changed);
        let mut changed = original.clone();
        changed["trusted"][0]["new"]["script_free_leaf"] = json!(false);
        bad.push(changed);
        let mut changed = original.clone();
        let row = changed["trusted"][0].clone();
        changed["trusted"].as_array_mut().unwrap().push(row);
        bad.push(changed);
        let mut changed = original.clone();
        let manifest = changed["files"]["package.json"].as_str().unwrap().replace(
            "\"dependencies\": {",
            "\"scripts\": {\"postinstall\": \"fixture\"}, \"dependencies\": {",
        );
        changed["files"]["package.json"] = manifest.into();
        bad.push(changed);
        let mut changed = original.clone();
        let selected = changed["trusted"][0]["old"].clone();
        let retained_digest = changed["trusted"][1]["old"]["integrity"]
            .as_str()
            .unwrap()
            .to_owned();
        for side in ["old", "new"] {
            changed["trusted"][1][side]["integrity"] = selected["integrity"].clone();
            changed["trusted"][1][side]["tgz_base64"] = selected["tgz_base64"].clone();
        }
        let lock = changed["files"]["bun.lock"]
            .as_str()
            .unwrap()
            .replace(&retained_digest, selected["integrity"].as_str().unwrap());
        changed["files"]["bun.lock"] = lock.into();
        bad.push(changed);
        for variant in bad {
            held(run(root, &args, Some(&variant)));
        }
    }
}

#[test]
fn closed_committed_mirror_control_and_roster_are_required() {
    for marker in [
        ".npmrc",
        ".bunfig.toml",
        "nested/bunfig.toml",
        "BUNFIG.TOML",
        "nested/package.json",
        "bun.lockb",
        "node_modules/fixture.txt",
        "yarn.lock",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mode = "maintenance";
        let mut request = baseline(root, "sha1", request(mode));
        let file = root.join(marker);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "inert competing marker").unwrap();
        transaction::git(root, &["add", marker]);
        transaction::git(root, &["commit", "-qm", "marker"]);
        let base = transaction::git(root, &["rev-parse", "HEAD"]);
        let base = base.trim();
        request["revision"] = base.into();
        let refs = transaction::git(root, &["show-ref"]);
        held(run(
            root,
            &["branch-bun-mirror", mode, base],
            Some(&request),
        ));
        assert_eq!(transaction::git(root, &["show-ref"]), refs);
    }
}
