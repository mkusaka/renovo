//! Exact local Git transitions for the separately reviewed Yarn dedupe receipt.
//! The independent fixed Yarn runtime comparator checks inert archives and
//! frozen graph acceptance; these tests exercise only Rust and disposable Git.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn cases() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("support/yarn_dedupe.json")).unwrap()["cases"]
        .as_array()
        .unwrap()
        .clone()
}

fn sha(source: &Value) -> String {
    format!("{:x}", Sha256::digest(source.as_str().unwrap().as_bytes()))
}

fn reviewed(case: &Value, base: &str) -> Value {
    let input = &case["input"];
    let after = &case["expected"];
    json!({"schema":1,"revision":base,"input":input,
           "frozen":{"yarn_version":"1.22.22",
                     "yarn_archive_sha256":"c17d3797fb9a9115bf375e31bfd30058cac6bc9c3b8807a3d8cb2094794b51ca",
                     "manifest_sha256":sha(&input["manifest"]),
                     "before_lock_sha256":sha(&input["lock"]),
                     "after_lock_sha256":sha(&after["lock"])}})
}

fn git(path: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(path)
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
    assert!(out.status.success(), "disposable Git fixture failed");
    String::from_utf8(out.stdout).unwrap()
}

fn cli(path: &Path, args: &[&str], value: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(path)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(if value.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(value) = value {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(value).unwrap())
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    for data in [&out.stdout, &out.stderr] {
        assert!(!String::from_utf8_lossy(data).contains("H4sIA"));
    }
    out
}

fn success(out: Output) -> Value {
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "reviewed command failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn hold(out: Output) {
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

fn setup(path: &Path, format: &str, case: &Value) -> String {
    git(
        path,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ],
    );
    let source = &case["input"];
    fs::write(
        path.join("package.json"),
        source["manifest"].as_str().unwrap(),
    )
    .unwrap();
    fs::write(path.join("yarn.lock"), source["lock"].as_str().unwrap()).unwrap();
    fs::write(path.join("README.md"), "original\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-qm", "base"]);
    git(path, &["rev-parse", "HEAD"]).trim().to_owned()
}

fn refs(path: &Path) -> String {
    git(path, &["show-ref"])
}

#[test]
fn four_moving_graphs_create_exact_lock_only_and_typed_recover_in_both_git_formats() {
    for case in cases() {
        if case["expected"].is_null() || case["expected"]["moved_selectors"] == 0 {
            continue;
        }
        for fmt in ["sha1", "sha256"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path();
            let base = setup(path, fmt, &case);
            let review = reviewed(&case, &base);
            // Dirty checkout and independent staged content must be preserved,
            // not consulted as frozen evidence.
            fs::write(path.join("README.md"), "operator index\n").unwrap();
            git(path, &["add", "README.md"]);
            fs::write(path.join("README.md"), "operator worktree\n").unwrap();
            fs::write(path.join("yarn.lock"), "operator local lock\n").unwrap();
            let index = fs::read(path.join(".git/index")).unwrap();
            let preserved = || {
                assert_eq!(git(path, &["rev-parse", "HEAD"]).trim(), base);
                assert_eq!(fs::read(path.join(".git/index")).unwrap(), index);
                assert_eq!(
                    fs::read_to_string(path.join("README.md")).unwrap(),
                    "operator worktree\n"
                );
                assert_eq!(
                    fs::read_to_string(path.join("yarn.lock")).unwrap(),
                    "operator local lock\n"
                );
            };
            let first = success(cli(
                path,
                &["branch-yarn-dedupe-highest", &base],
                Some(&review),
            ));
            assert_eq!(first["created"], true);
            let commit = first["commit"].as_str().unwrap();
            let tree = git(path, &["rev-parse", &format!("{commit}^{{tree}}")])
                .trim()
                .to_owned();
            assert_eq!(first["branch"], format!("renovo/{base}/{tree}"));
            assert_eq!(
                git(path, &["show", "-s", "--format=%P", commit]).trim(),
                base
            );
            assert_eq!(
                git(path, &["diff", "--name-only", &base, commit]),
                "yarn.lock\n"
            );
            assert_eq!(
                git(path, &["show", &format!("{commit}:package.json")]),
                case["input"]["manifest"]
            );
            assert_eq!(
                git(path, &["show", &format!("{commit}:yarn.lock")]),
                case["expected"]["lock"]
            );
            assert_eq!(
                git(path, &["show", &format!("{commit}:README.md")]),
                "original\n"
            );
            preserved();
            let live = refs(path);
            let stage = || {
                cli(
                    path,
                    &["stage-check-yarn-dedupe-highest", &base, &tree, commit],
                    Some(&review),
                )
            };
            let generic = || cli(path, &["stage-check", &base, &tree, commit], None);
            let checked = success(stage());
            assert_eq!(
                checked,
                json!({"files":1,"revision":base,"tree":tree,"commit":commit,
                                     "reviewed_only":true,"remote_stage":false})
            );
            hold(generic());
            assert_eq!(refs(path), live);
            let mut mismatch = review.clone();
            mismatch["frozen"]["after_lock_sha256"] = "1".repeat(64).into();
            hold(cli(
                path,
                &["stage-check-yarn-dedupe-highest", &base, &tree, commit],
                Some(&mismatch),
            ));
            assert_eq!(refs(path), live);
            let retry = success(cli(
                path,
                &["branch-yarn-dedupe-highest", &base],
                Some(&review),
            ));
            assert_eq!(retry["created"], false);
            assert_eq!(retry["commit"], commit);
            success(cli(path, &["withdraw-local", &base, &tree, commit], None));
            let withdrawn = refs(path);
            hold(stage());
            hold(cli(path, &["restore-local", &base, &tree, commit], None));
            hold(cli(
                path,
                &["branch-yarn-dedupe-highest", &base],
                Some(&review),
            ));
            hold(cli(
                path,
                &["restore-yarn-dedupe-highest", &base, &tree, commit],
                Some(&mismatch),
            ));
            assert_eq!(refs(path), withdrawn);
            preserved();
            let restored = success(cli(
                path,
                &["restore-yarn-dedupe-highest", &base, &tree, commit],
                Some(&review),
            ));
            assert_eq!(restored, json!({"restored":true,"commit":commit}));
            assert_eq!(refs(path), live);
            assert_eq!(success(stage()), checked);
            hold(generic());
            assert_eq!(
                success(cli(
                    path,
                    &["branch-yarn-dedupe-highest", &base],
                    Some(&review)
                ))["created"],
                false
            );
            preserved();
        }
    }
}

#[test]
fn bad_receipts_or_noop_never_create_local_refs() {
    let cases = cases();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let base = setup(path, "sha1", &cases[0]);
    let review = reviewed(&cases[0], &base);
    let before = refs(path);
    for (pointer, value) in [
        ("/schema", json!(2)),
        ("/revision", json!("a".repeat(40))),
        ("/input/schema", json!(2)),
        ("/input/trusted/0/tgz_base64", json!("H4sIAAAA")),
        ("/input/trusted/0/script_free", json!(false)),
        ("/input/trusted/0/dependencies", json!({"other":"1.0.0"})),
        ("/frozen/yarn_version", json!("1.22.19")),
        ("/frozen/yarn_archive_sha256", json!("f".repeat(64))),
        ("/frozen/manifest_sha256", json!("f".repeat(64))),
        ("/frozen/before_lock_sha256", json!("f".repeat(64))),
        ("/frozen/after_lock_sha256", json!("f".repeat(64))),
        ("/input", json!([1, "manifest", "lock", []])),
        ("/frozen", json!(["1.22.22", "a", "b", "c"])),
    ] {
        let mut bad = review.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        hold(cli(
            path,
            &["branch-yarn-dedupe-highest", &base],
            Some(&bad),
        ));
        assert_eq!(refs(path), before);
    }
    let mut bad = review.clone();
    bad["input"]["trusted"].as_array_mut().unwrap().pop();
    hold(cli(
        path,
        &["branch-yarn-dedupe-highest", &base],
        Some(&bad),
    ));
    assert_eq!(refs(path), before);
    let noop = cases.iter().find(|case| case["name"] == "no-op").unwrap();
    let other = tempfile::tempdir().unwrap();
    let base = setup(other.path(), "sha256", noop);
    let before = refs(other.path());
    hold(cli(
        other.path(),
        &["branch-yarn-dedupe-highest", &base],
        Some(&reviewed(noop, &base)),
    ));
    assert_eq!(refs(other.path()), before);
}

#[test]
fn stale_original_or_hidden_project_input_cannot_borrow_typed_authority() {
    let case = &cases()[0];
    for hidden in [
        ".npmrc",
        ".yarnrc.yml",
        ".yarn/releases/tool.js",
        "other/package.json",
        "other/yarn.lock",
        "PNPM-LOCK.YAML",
        "n/vendor/leaf.tgz",
        "README.MD",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        setup(path, "sha1", case);
        fs::create_dir_all(path.join(hidden).parent().unwrap()).unwrap();
        fs::write(path.join(hidden), "unreviewed\n").unwrap();
        git(path, &["add", "."]);
        git(path, &["commit", "-qm", "hidden"]);
        let base = git(path, &["rev-parse", "HEAD"]).trim().to_owned();
        let before = refs(path);
        hold(cli(
            path,
            &["branch-yarn-dedupe-highest", &base],
            Some(&reviewed(case, &base)),
        ));
        assert_eq!(refs(path), before, "{hidden}");
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    setup(path, "sha1", case);
    let source = case["input"]["manifest"].as_str().unwrap();
    fs::write(path.join("package.json"), format!(" {source}")).unwrap();
    git(path, &["add", "package.json"]);
    git(path, &["commit", "-qm", "stale original"]);
    let base = git(path, &["rev-parse", "HEAD"]).trim().to_owned();
    let before = refs(path);
    hold(cli(
        path,
        &["branch-yarn-dedupe-highest", &base],
        Some(&reviewed(case, &base)),
    ));
    assert_eq!(refs(path), before);
}

#[test]
fn exact_diff_and_candidate_blobs_are_rechecked_at_stage_and_restore() {
    let case = &cases()[0];
    for corruption in ["extra", "wrong-lock", "mode"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let base = setup(path, "sha1", case);
        let review = reviewed(case, &base);
        let replacement = case["expected"]["lock"].as_str().unwrap();
        fs::write(
            path.join("yarn.lock"),
            if corruption == "wrong-lock" {
                "different\n"
            } else {
                replacement
            },
        )
        .unwrap();
        git(path, &["add", "yarn.lock"]);
        if corruption == "extra" {
            fs::write(path.join("README.md"), "different\n").unwrap();
            git(path, &["add", "README.md"]);
        }
        if corruption == "mode" {
            git(path, &["update-index", "--chmod=+x", "yarn.lock"]);
        }
        let tree = git(path, &["write-tree"]).trim().to_owned();
        let commit = git(
            path,
            &["commit-tree", &tree, "-p", &base, "-m", "fixture candidate"],
        )
        .trim()
        .to_owned();
        git(
            path,
            &[
                "update-ref",
                &format!("refs/heads/renovo/{base}/{tree}"),
                &commit,
            ],
        );
        git(path, &["reset", "--hard", &base]);
        let before = refs(path);
        hold(cli(
            path,
            &["stage-check-yarn-dedupe-highest", &base, &tree, &commit],
            Some(&review),
        ));
        hold(cli(path, &["stage-check", &base, &tree, &commit], None));
        assert_eq!(refs(path), before);
        success(cli(path, &["withdraw-local", &base, &tree, &commit], None));
        let withdrawn = refs(path);
        hold(cli(
            path,
            &["restore-yarn-dedupe-highest", &base, &tree, &commit],
            Some(&review),
        ));
        hold(cli(path, &["restore-local", &base, &tree, &commit], None));
        assert_eq!(refs(path), withdrawn);
    }
}
