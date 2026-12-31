//! Ordinary Gradle manifests/lock edits and generic staging cannot bypass
//! the independent catalog/verification-metadata artifact receipt.
#[path = "support/leaf.rs"]
mod transaction;

use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const CATALOG: &str = "gradle/libs.versions.toml";
const SOURCE: &str = "[libraries]\nalpha = \"org.example:alpha:1.0.0\"\n";
const HOLD: &[u8] = b"renovo: Gradle dependency artifact verification required\n";
const STAGE: &[u8] = b"renovo: remote state differs from approval\n";
const LAYOUT: &[u8] = b"renovo: unsupported project layout\n";

fn write(root: &Path, path: &str, source: &str) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, source).unwrap();
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn invoke(root: &Path, args: &[&str], input: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(input).unwrap())
            .unwrap();
    } else {
        drop(child.stdin.take());
    }
    child.wait_with_output().unwrap()
}

fn held(output: Output, diagnostic: &[u8]) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, diagnostic);
}

fn accepted(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn stage_and_restore(root: &Path, base: &str, tree: &str, commit: &str, restore: &[u8]) {
    held(
        invoke(root, &["stage-check", base, tree, commit], None),
        STAGE,
    );
    assert!(
        invoke(root, &["withdraw-local", base, tree, commit], None)
            .status
            .success()
    );
    held(
        invoke(root, &["restore-local", base, tree, commit], None),
        restore,
    );
    assert_eq!(
        git(
            root,
            &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
        ),
        commit
    );
    assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
}

fn forged(root: &Path, base: &str, path: &str, replacement: &str, restore: &[u8]) {
    write(root, path, replacement);
    git(root, &["add", path]);
    let tree = git(root, &["write-tree"]);
    let commit = git(
        root,
        &["commit-tree", &tree, "-p", base, "-m", "unreviewed"],
    );
    git(
        root,
        &[
            "update-ref",
            &format!("refs/heads/renovo/{base}/{tree}"),
            &commit,
        ],
    );
    stage_and_restore(root, base, &tree, &commit, restore);
}

fn custom(path: &str) -> Value {
    let config = json!({
        "customManagers":[{
            "customType":"regex",
            "managerFilePatterns":["/(?:\\.lockfile|versions\\.lock|verification-metadata\\.xml)$/i"],
            "matchStrings":["version=(?<currentValue>[0-9.]+)"],
            "depNameTemplate":"fixture/alpha",
            "datasourceTemplate":"github-tags",
            "versioningTemplate":"semver"
        }],
        "packageRules":[{"matchManagers":["custom.regex"],"groupName":"weekly"}]
    });
    json!({"files":{(path):"version=1.0.0\n"},"config":config.to_string(),
           "releases":{"github-tags:fixture/alpha":["1.1.0"]}})
}

#[test]
fn direct_artifact_observation_cannot_be_an_ordinary_custom_replacement() {
    for (format, path, plan_diagnostic) in [
        ("sha1", "gradle.lockfile", HOLD),
        ("sha256", "sub/versions.lock", HOLD),
        ("sha1", "sub/gradle/verification-metadata.xml", HOLD),
        (
            "sha256",
            "gradle/verification-metadata.xml",
            b"renovo: Gradle verification metadata requires paired evidence\n".as_slice(),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(
            root,
            &[
                "init",
                "-q",
                "-b",
                "main",
                &format!("--object-format={format}"),
            ],
        );
        write(root, path, "version=1.0.0\n");
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "base"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        let data = custom(path);
        let extract = accepted(invoke(root, &["extract"], Some(&data)));
        assert_eq!(extract.as_array().unwrap().len(), 1);
        held(invoke(root, &["plan"], Some(&data)), plan_diagnostic);
        held(
            invoke(root, &["patch", "weekly"], Some(&data)),
            plan_diagnostic,
        );
        held(
            invoke(root, &["branch", "weekly", &base], Some(&data)),
            plan_diagnostic,
        );
        assert_eq!(
            fs::read_to_string(root.join(path)).unwrap(),
            "version=1.0.0\n"
        );
        assert!(git(root, &["status", "--porcelain"]).is_empty());
        forged(root, &base, path, "version=1.1.0\n", HOLD);
    }
}

fn catalog_snapshot() -> Value {
    json!({"files":{(CATALOG):SOURCE},"config":"{groupName:'weekly'}",
           "releases":{"maven:org.example:alpha":["1.1.0"]}})
}

#[test]
fn dependency_plan_is_readable_but_snapshot_and_git_companions_hold_writes() {
    for marker in [
        "gradle.lockfile",
        "nested/versions.lock",
        "nested/gradle/verification-metadata.xml",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        write(root, CATALOG, SOURCE);
        write(root, marker, "reviewed fixture\n");
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "base"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        let mut data = catalog_snapshot();
        data["files"][marker] = "reviewed fixture\n".into();
        assert_eq!(
            accepted(invoke(root, &["plan"], Some(&data)))["groups"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        held(invoke(root, &["patch", "weekly"], Some(&data)), HOLD);
        fs::remove_file(root.join(marker)).unwrap();
        let omitted = catalog_snapshot();
        held(
            invoke(root, &["branch", "weekly", &base], Some(&omitted)),
            LAYOUT,
        );
        forged(
            root,
            &base,
            CATALOG,
            &SOURCE.replace("1.0.0", "1.1.0"),
            LAYOUT,
        );
    }
}

#[test]
fn artifact_free_gradle_catalog_keeps_the_existing_ordinary_branch_behavior() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    write(root, CATALOG, SOURCE);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    let data = catalog_snapshot();
    let branch = accepted(invoke(root, &["branch", "weekly", &base], Some(&data)));
    let commit = branch["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    assert!(
        invoke(root, &["stage-check", &base, &tree, commit], None)
            .status
            .success()
    );
}

#[test]
fn explicit_reviewed_pair_keeps_local_branch_but_not_generic_stage_or_restore_authority() {
    let sample: Value =
        serde_json::from_str(include_str!("support/gradle_verification.json")).unwrap();
    transaction::commit(
        sample["request"].clone(),
        sample["expected"].clone(),
        "verify-gradle",
        "branch-gradle",
    );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let request = transaction::baseline(root, sample["request"].clone());
    let base = request["revision"].as_str().unwrap();
    let verified = transaction::cli(root, "verify-gradle", "weekly", &request);
    assert_eq!(accepted(verified), sample["expected"]);
    let branch = accepted(transaction::cli(root, "branch-gradle", "weekly", &request));
    let commit = branch["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    stage_and_restore(root, base, &tree, commit, HOLD);
    transaction::reject(sample["request"].clone(), "branch-gradle", "versions.lock");
}
