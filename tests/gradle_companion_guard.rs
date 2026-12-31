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
const XML: &str = "gradle/verification-metadata.xml";
const RECEIPT_HOLD: &[u8] = b"renovo: unsupported Gradle verification transaction\n";
const REVIEW_HOLD: &[u8] = b"renovo: Gradle reviewed local stage check failed\n";
const RECOVERY_HOLD: &[u8] = b"renovo: Gradle verification restoration failed\n";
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

fn reviewed_held(root: &Path, args: &[&str], input: &Value, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    held(invoke(root, args, Some(input)), diagnostic);
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

fn setup_reviewed(root: &Path, mut input: Value, object: &str) -> Value {
    git(
        root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={object}"),
        ],
    );
    for (path, source) in input["files"].as_object().unwrap() {
        write(root, path, source.as_str().unwrap());
    }
    write(root, "README.md", "base\n");
    write(root, "notes.txt", "base\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    input["revision"] = git(root, &["rev-parse", "HEAD"]).into();
    input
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
    for object in ["sha1", "sha256"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let request = setup_reviewed(root, sample["request"].clone(), object);
        let base = request["revision"].as_str().unwrap();
        let verified = transaction::cli(root, "verify-gradle", "weekly", &request);
        assert_eq!(accepted(verified), sample["expected"]);
        write(root, CATALOG, "dirty catalog\n");
        write(root, XML, "dirty verification\n");
        write(root, "README.md", "dirty readme\n");
        write(root, "notes.txt", "staged note\n");
        git(root, &["add", "notes.txt"]);
        let status = git(root, &["status", "--porcelain"]);
        let index = git(root, &["write-tree"]);
        let branch = accepted(transaction::cli(root, "branch-gradle", "weekly", &request));
        let commit = branch["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        let review = ["stage-check-gradle", "weekly", base, &tree, commit];
        let recover = ["restore-gradle", "weekly", base, &tree, commit];
        let observation = json!({"files":2,"tree":tree,"commit":commit,"revision":base,
                               "reviewed_only":true,"remote_stage":false});
        let refs = git(root, &["show-ref"]);
        assert_eq!(accepted(invoke(root, &review, Some(&request))), observation);
        assert_eq!(git(root, &["show-ref"]), refs);
        reviewed_held(root, &recover, &request, RECOVERY_HOLD);
        stage_and_restore(root, base, &tree, commit, HOLD);
        reviewed_held(root, &review, &request, REVIEW_HOLD);
        assert_eq!(
            accepted(invoke(root, &recover, Some(&request))),
            json!({"restored":true,"commit":commit})
        );
        assert_eq!(accepted(invoke(root, &review, Some(&request))), observation);
        reviewed_held(root, &recover, &request, RECOVERY_HOLD);
        held(
            invoke(root, &["stage-check", base, &tree, commit], None),
            STAGE,
        );
        let retry = accepted(transaction::cli(root, "branch-gradle", "weekly", &request));
        assert_eq!(retry["created"], false);
        assert_eq!(retry["commit"], commit);
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index);
    }
    transaction::reject(sample["request"].clone(), "branch-gradle", "versions.lock");
}

#[test]
fn reviewed_gradle_stage_restore_bind_exact_pair_known_artifact_layout_and_receipts() {
    let sample: Value =
        serde_json::from_str(include_str!("support/gradle_verification.json")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut data = setup_reviewed(root, sample["request"].clone(), "sha256");
    let base = data["revision"].as_str().unwrap().to_owned();
    let patch = accepted(transaction::cli(root, "verify-gradle", "weekly", &data));
    for kind in [
        "extra",
        "missing",
        "stale",
        "mode",
        "wrong-path",
        "wrong-parent",
    ] {
        git(root, &["reset", "--hard", &base]);
        write(root, CATALOG, patch[CATALOG].as_str().unwrap());
        if !matches!(kind, "missing" | "wrong-path") {
            let candidate = patch[XML].as_str().unwrap();
            if kind == "stale" {
                write(root, XML, &format!("{candidate}\n"));
            } else {
                write(root, XML, candidate);
            }
        }
        if kind == "extra" {
            write(root, "README.md", "unreviewed change\n");
        }
        if kind == "wrong-path" {
            write(
                root,
                "sub/gradle/verification-metadata.xml",
                patch[XML].as_str().unwrap(),
            );
        }
        git(root, &["add", "."]);
        if kind == "mode" {
            git(root, &["update-index", "--chmod=+x", CATALOG]);
        }
        let tree = git(root, &["write-tree"]);
        let commit = if kind == "wrong-parent" {
            git(root, &["commit-tree", &tree, "-m", "different parent"])
        } else {
            git(
                root,
                &["commit-tree", &tree, "-p", &base, "-m", "candidate fixture"],
            )
        };
        let live = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &live, &commit]);
        reviewed_held(
            root,
            &["stage-check-gradle", "weekly", &base, &tree, &commit],
            &data,
            REVIEW_HOLD,
        );
        git(root, &["update-ref", "-d", &live, &commit]);
        git(root, &["update-ref", &recovery, &commit]);
        reviewed_held(
            root,
            &["restore-gradle", "weekly", &base, &tree, &commit],
            &data,
            RECOVERY_HOLD,
        );
        git(root, &["update-ref", "-d", &recovery, &commit]);
    }
    git(root, &["reset", "--hard", &base]);
    let first = accepted(transaction::cli(root, "branch-gradle", "weekly", &data));
    let commit = first["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let review = ["stage-check-gradle", "weekly", &base, &tree, commit];
    let recover = ["restore-gradle", "weekly", &base, &tree, commit];
    assert_eq!(accepted(invoke(root, &review, Some(&data)))["files"], 2);
    let mut other = data.clone();
    let old = format!("{}\n", data["files"][XML].as_str().unwrap());
    let new = format!("{}\n", patch[XML].as_str().unwrap());
    use sha2::{Digest, Sha256};
    other["before"][XML] = format!("{:x}", Sha256::digest(old.as_bytes())).into();
    other["after"][XML] = format!("{:x}", Sha256::digest(new.as_bytes())).into();
    other["files"][XML] = old.into();
    accepted(transaction::cli(root, "verify-gradle", "weekly", &other));
    reviewed_held(root, &review, &other, REVIEW_HOLD);
    for (pointer, invalid) in [
        ("/trusted/0/old/0/sha256", json!("0".repeat(64))),
        ("/trusted/0/new/0/data_base64", json!("UEsDBA==")),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(pointer).unwrap() = invalid;
        reviewed_held(root, &review, &bad, RECEIPT_HOLD);
        reviewed_held(root, &recover, &bad, RECEIPT_HOLD);
    }
    for (bad_tree, bad_commit) in [("HEAD", commit), (tree.as_str(), base.as_str())] {
        reviewed_held(
            root,
            &["stage-check-gradle", "weekly", &base, bad_tree, bad_commit],
            &data,
            REVIEW_HOLD,
        );
    }
    let live = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    let alias = "refs/heads/fixture-gradle";
    git(root, &["update-ref", alias, commit]);
    git(root, &["update-ref", "-d", &live, commit]);
    git(root, &["symbolic-ref", &live, alias]);
    reviewed_held(root, &review, &data, REVIEW_HOLD);
    git(root, &["symbolic-ref", "--delete", &live]);
    git(root, &["update-ref", &live, commit]);
    git(
        root,
        &["symbolic-ref", &recovery, "refs/heads/absent-gradle"],
    );
    reviewed_held(root, &review, &data, REVIEW_HOLD);
    git(root, &["symbolic-ref", "--delete", &recovery]);
    accepted(invoke(
        root,
        &["withdraw-local", &base, &tree, commit],
        None,
    ));
    reviewed_held(root, &recover, &other, RECOVERY_HOLD);
    write(
        root,
        "sub/versions.lock",
        "hidden tracked solver artifact\n",
    );
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "new head"]);
    reviewed_held(root, &review, &data, REVIEW_HOLD);
    reviewed_held(root, &recover, &data, RECOVERY_HOLD);
    let newer = git(root, &["rev-parse", "HEAD"]);
    data["revision"] = newer.clone().into();
    accepted(transaction::cli(root, "verify-gradle", "weekly", &data));
    write(root, CATALOG, patch[CATALOG].as_str().unwrap());
    write(root, XML, patch[XML].as_str().unwrap());
    git(root, &["add", "--", CATALOG, XML]);
    let tree = git(root, &["write-tree"]);
    let commit = git(
        root,
        &["commit-tree", &tree, "-p", &newer, "-m", "omitted artifact"],
    );
    let live = format!("refs/heads/renovo/{newer}/{tree}");
    let recovery = format!("refs/renovo/recovery/{newer}/{tree}");
    git(root, &["update-ref", &live, &commit]);
    reviewed_held(
        root,
        &["stage-check-gradle", "weekly", &newer, &tree, &commit],
        &data,
        REVIEW_HOLD,
    );
    git(root, &["update-ref", "-d", &live, &commit]);
    git(root, &["update-ref", &recovery, &commit]);
    reviewed_held(
        root,
        &["restore-gradle", "weekly", &newer, &tree, &commit],
        &data,
        RECOVERY_HOLD,
    );
}
