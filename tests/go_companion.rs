//! Ordinary Go planning remains readable, but a committed artifact cannot
//! be bypassed by submitting a manifest-only snapshot or deleting it locally.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const FILE: &str = "service/app/go.mod";
const SOURCE: &str = "module example.invalid/project\n\ngo 1.24\ntoolchain go1.24.1\n\nrequire example.invalid/leaf v1.0.0\n";
const HOLD: &[u8] = b"renovo: Go module artifact verification required\n";

fn snapshot(toolchain: bool) -> Value {
    json!({
        "files":{(FILE):SOURCE},
        "config":"{groupName:'weekly'}",
        "releases":{
            "go:example.invalid/leaf":if toolchain {json!(["v1.0.0"])} else {json!(["v1.0.0","v1.1.0"])},
            "golang-version:go":if toolchain {json!(["1.24.1","1.24.2"])} else {json!(["1.24.1"])},
        }
    })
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

fn write(root: &Path, file: &str, source: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, source).unwrap();
}

fn init(root: &Path, marker: &str, format: &str) -> String {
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
    write(root, FILE, SOURCE);
    write(root, marker, "reviewed fixture\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["rev-parse", "HEAD"])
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

fn held(output: Output) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, HOLD);
}

fn staged_held(output: Output) {
    // The public stage inspection deliberately redacts the local guard's
    // diagnostic behind its established approval-mismatch boundary.
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        output.stderr,
        b"renovo: remote state differs from approval\n"
    );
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

#[test]
fn read_only_dependency_planning_stays_available_but_patch_needs_artifact_evidence() {
    let dir = tempfile::tempdir().unwrap();
    for marker in [
        "service/app/go.sum",
        "service/app/GO.SUM",
        "go.work",
        "service/go.work.sum",
        "service/vendor/modules.txt",
    ] {
        let mut data = snapshot(false);
        data["files"][marker] = "reviewed fixture\n".into();
        let plan = accepted(invoke(dir.path(), &["plan"], Some(&data)));
        assert_eq!(
            plan["groups"][0]["jobs"][0]["updates"][0]["dep"]["name"],
            "example.invalid/leaf"
        );
        assert_eq!(plan["groups"][0]["checked_files"], json!([FILE]));
        held(invoke(dir.path(), &["patch", "weekly"], Some(&data)));
        let mut toolchain = snapshot(true);
        toolchain["files"][marker] = "reviewed fixture\n".into();
        assert_eq!(
            accepted(invoke(dir.path(), &["patch", "weekly"], Some(&toolchain))),
            json!({(FILE):SOURCE.replace("go1.24.1","go1.24.2")}),
        );
    }
    for marker in [
        "go.sum",
        "service/go.sum",
        "service/ap/go.sum",
        "service/ap/go.work",
        "service/app/child/go.work",
        "service/ap/vendor/modules.txt",
    ] {
        let mut data = snapshot(false);
        data["files"][marker] = "unrelated\n".into();
        assert_eq!(
            accepted(invoke(dir.path(), &["patch", "weekly"], Some(&data))),
            json!({(FILE):SOURCE.replace("v1.0.0","v1.1.0")}),
        );
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn ordinary_direct_companion_edits_are_not_an_artifact_verifier() {
    use renovo::{Dependency, Group, Update};
    for marker in [
        "go.sum",
        "go.work",
        "go.work.sum",
        "service/vendor/modules.txt",
    ] {
        let group = Group {
            name: "custom".to_owned(),
            updates: vec![Update {
                dep: Dependency {
                    manager: "custom.regex".to_owned(),
                    datasource: "go".to_owned(),
                    file: marker.to_owned(),
                    name: "example.invalid/leaf".to_owned(),
                    current: "v1.0.0".to_owned(),
                },
                next: "v1.1.0".to_owned(),
            }],
        };
        let files = std::collections::BTreeMap::from([(marker.to_owned(), "v1.0.0".to_owned())]);
        assert_eq!(
            renovo::publish::reconstruct(&group, &files).unwrap_err(),
            "Go module artifact verification required",
        );
    }
}

#[test]
fn committed_go_companions_cannot_be_omitted_or_deleted_to_create_or_restore_a_branch() {
    for (format, marker) in [
        ("sha1", "service/app/go.sum"),
        ("sha256", "service/go.work"),
        ("sha1", "go.work.sum"),
        ("sha256", "vendor/modules.txt"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = init(root, marker, format);
        fs::remove_file(root.join(marker)).unwrap();
        let input = snapshot(false);
        assert!(invoke(root, &["plan"], Some(&input)).status.success());
        let initial_status = git(root, &["status", "--porcelain"]);
        held(invoke(root, &["branch", "weekly", &base], Some(&input)));
        assert_eq!(git(root, &["status", "--porcelain"]), initial_status);
        assert!(git(root, &["for-each-ref", "refs/heads/renovo"]).is_empty());

        let toolchain = snapshot(true);
        let branch = accepted(invoke(root, &["branch", "weekly", &base], Some(&toolchain)));
        let tip = branch["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{tip}^{{tree}}")]);
        assert!(
            invoke(root, &["stage-check", &base, &tree, tip], None)
                .status
                .success()
        );
        assert_eq!(
            git(root, &["show", &format!("{tip}:{FILE}")]),
            SOURCE.replace("go1.24.1", "go1.24.2").trim()
        );
        assert_eq!(git(root, &["status", "--porcelain"]), initial_status);

        // Construct the exact shape of a stale local candidate in a
        // disposable repository, without invoking the checked publisher.
        write(root, FILE, &SOURCE.replace("v1.0.0", "v1.1.0"));
        git(root, &["add", FILE]);
        let tree = git(root, &["write-tree"]);
        let commit = git(root, &["commit-tree", &tree, "-p", &base, "-m", "stale"]);
        let proposal = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &proposal, &commit]);
        staged_held(invoke(root, &["stage-check", &base, &tree, &commit], None));
        assert!(
            invoke(root, &["withdraw-local", &base, &tree, &commit], None)
                .status
                .success()
        );
        held(invoke(
            root,
            &["restore-local", &base, &tree, &commit],
            None,
        ));
        assert_eq!(git(root, &["rev-parse", &recovery]), commit);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
    }
}

#[test]
fn neighboring_companions_do_not_block_committed_independent_modules() {
    for marker in [
        "service/ap/go.sum",
        "service/go.sum",
        "service/ap/go.work",
        "service/app/child/vendor/modules.txt",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let base = init(dir.path(), marker, "sha1");
        let result = accepted(invoke(
            dir.path(),
            &["branch", "weekly", &base],
            Some(&snapshot(false)),
        ));
        let tip = result["commit"].as_str().unwrap();
        assert_eq!(
            git(dir.path(), &["show", &format!("{tip}:{FILE}")]),
            SOURCE.replace("v1.0.0", "v1.1.0").trim()
        );
        let tree = git(dir.path(), &["rev-parse", &format!("{tip}^{{tree}}")]);
        assert!(
            invoke(dir.path(), &["stage-check", &base, &tree, tip], None)
                .status
                .success()
        );
    }
}

#[test]
fn staged_companion_replacements_are_not_accepted_as_verified_artifacts() {
    for marker in [
        "service/app/go.sum",
        "service/go.work",
        "vendor/modules.txt",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = init(root, marker, "sha1");
        write(root, marker, "unreviewed replacement\n");
        git(root, &["add", marker]);
        let tree = git(root, &["write-tree"]);
        let commit = git(
            root,
            &["commit-tree", &tree, "-p", &base, "-m", "unreviewed"],
        );
        let proposal = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &proposal, &commit]);
        staged_held(invoke(root, &["stage-check", &base, &tree, &commit], None));
        assert!(
            invoke(root, &["withdraw-local", &base, &tree, &commit], None)
                .status
                .success()
        );
        held(invoke(
            root,
            &["restore-local", &base, &tree, &commit],
            None,
        ));
        assert_eq!(git(root, &["rev-parse", &recovery]), commit);
    }
}

#[cfg(unix)]
#[test]
fn tracked_symlink_companion_cannot_be_hidden_from_a_module_update() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let marker = "service/app/go.sum";
    git(root, &["init", "-q", "-b", "main"]);
    write(root, FILE, SOURCE);
    std::os::unix::fs::symlink("missing", root.join(marker)).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "symlink"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    fs::remove_file(root.join(marker)).unwrap();
    held(invoke(
        root,
        &["branch", "weekly", &base],
        Some(&snapshot(false)),
    ));
}
