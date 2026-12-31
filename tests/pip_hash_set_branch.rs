//! Explicit local same-identity hash-set branch, no package execution.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const FILE: &str = "requirements.txt";
const HOLD: &[u8] = b"renovo: hashed requirements artifact-set branch publication failed\n";
const BAD: &[u8] = b"renovo: invalid or unsupported hashed requirements artifact set\n";

fn fixture(path: &str) -> (Value, Value) {
    let sample: Value = serde_json::from_str(include_str!("support/pip_hash_set.json")).unwrap();
    let mut req = sample["request"].clone();
    req["files"] = json!({(path):req["files"][FILE]});
    req["group"]["updates"][0]["dep"]["file"] = path.into();
    (req, json!({(path):sample["expected"][FILE]}))
}

fn git_bytes(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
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
    output.stdout
}

fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git_bytes(root, args))
        .unwrap()
        .trim()
        .to_owned()
}

fn write(root: &Path, path: &str, text: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, text).unwrap();
}

fn cli(root: &Path, args: &[&str], input: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|value| ("LLVM_PROFILE_FILE", value)))
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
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
    }
    child.wait_with_output().unwrap()
}

fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn held(root: &Path, args: &[&str], input: Option<&Value>, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = cli(root, args, input);
    assert_eq!(out.status.code(), Some(1), "{args:?}");
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

fn init(root: &Path, object: &str, req: &mut Value) -> String {
    git(
        root,
        &["init", "-qb", "main", &format!("--object-format={object}")],
    );
    for (path, source) in req["files"].as_object().unwrap() {
        write(root, path, source.as_str().unwrap());
    }
    write(root, "README.md", "base\n");
    write(root, "notes.txt", "base\n");
    write(root, "src/app.py", "# inert\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    req["revision"] = base.clone().into();
    base
}

#[test]
fn exact_hash_set_local_branch_closed_roster_sha1_sha256_and_dirty_state() {
    for (object, path) in [
        ("sha1", FILE),
        ("sha256", "service/requirements-prod.txt"),
        ("sha1", "requirements/requirements-dev.txt"),
    ] {
        let (mut req, expected) = fixture(path);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = init(root, object, &mut req);
        let review = ["verify-pip-hash-set", "weekly", &base];
        let branch = ["branch-pip-hash-set", "weekly", &base];
        assert_eq!(ok(cli(root, &review, Some(&req))), expected);
        write(root, path, "dirty requirements\n");
        write(root, "README.md", "dirty readme\n");
        write(root, "notes.txt", "staged note\n");
        git(root, &["add", "notes.txt"]);
        let status = git(root, &["status", "--porcelain"]);
        let index = git(root, &["write-tree"]);
        let first = ok(cli(root, &branch, Some(&req)));
        assert_eq!(first["created"], true);
        let commit = first["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert_eq!(first["branch"], format!("renovo/{base}/{tree}"));
        assert_eq!(git(root, &["rev-parse", &format!("{commit}^")]), base);
        assert_eq!(git(root, &["diff", "--name-only", &base, commit]), path);
        assert_eq!(
            git_bytes(root, &["show", &format!("{commit}:{path}")]),
            expected[path].as_str().unwrap().as_bytes()
        );
        let again = ok(cli(root, &branch, Some(&req)));
        assert_eq!(again["created"], false);
        assert_eq!(again["commit"], commit);
        held(
            root,
            &["stage-check", &base, &tree, commit],
            None,
            b"renovo: remote state differs from approval\n",
        );
        let withdrawn = ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
        assert_eq!(withdrawn, json!({"restored":false,"commit":commit}));
        held(
            root,
            &["restore-local", &base, &tree, commit],
            None,
            b"renovo: hashed requirements require paired verification\n",
        );
        held(
            root,
            &["restore-pip-hashes", "weekly", &base, &tree, commit],
            Some(&req),
            b"renovo: invalid hashed requirements review\n",
        );
        held(root, &branch, Some(&req), HOLD);
        assert_eq!(
            git(
                root,
                &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
            ),
            commit
        );
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
    }
}

#[test]
fn hidden_competing_requirements_solver_config_and_aliases_hold_even_when_omitted() {
    let path = "service/requirements-prod.txt";
    for extra in [
        "other/requirements.txt",
        "service/requirements.in",
        "service/requirements/base.txt",
        "other/constraints-dev.txt",
        "service/pyproject.toml",
        "other/setup.py",
        "setup.cfg",
        "pip.conf",
        "other/.pip/pip.ini",
        ".pypirc",
        "Pipfile.lock",
        "poetry.lock",
        "pyproject.lock",
        "uv.lock",
        "uv.toml",
        "pdm.lock",
        "pylock.toml",
        "pylock.linux.toml",
        "other/.venv/data.txt",
        "service/__pycache__/inert.pyc",
        "wheelhouse/inert.whl",
        "environment.yml",
        ".python-version",
        "vendor/code.txt",
        "SERVICE/notes.txt",
        "README.MD",
    ] {
        let (mut req, _) = fixture(path);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        init(root, "sha1", &mut req);
        if root.join(extra).exists()
            || (extra.starts_with("SERVICE/") && root.join("SERVICE").exists())
        {
            continue; // Physical casefold alias may be unrepresentable; pure roster test covers it.
        }
        write(root, extra, "hidden fixture\n");
        git(root, &["add", "--", extra]);
        git(root, &["commit", "-qm", "hidden committed input"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        req["revision"] = base.clone().into();
        fs::remove_file(root.join(extra)).unwrap();
        ok(cli(
            root,
            &["verify-pip-hash-set", "weekly", &base],
            Some(&req),
        ));
        held(
            root,
            &["branch-pip-hash-set", "weekly", &base],
            Some(&req),
            HOLD,
        );
    }
}

#[test]
fn hash_set_branch_rechecks_complete_receipt_current_head_and_original_blob() {
    let (mut req, expected) = fixture(FILE);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let base = init(root, "sha256", &mut req);
    let branch = ["branch-pip-hash-set", "weekly", &base];
    let mut stale = req.clone();
    let old = format!(
        "# independently reviewed other source\n{}",
        req["files"][FILE].as_str().unwrap()
    );
    let new = format!(
        "# independently reviewed other source\n{}",
        expected[FILE].as_str().unwrap()
    );
    stale["source_sha256"] = format!("{:x}", Sha256::digest(old.as_bytes())).into();
    stale["replacement_sha256"] = format!("{:x}", Sha256::digest(new.as_bytes())).into();
    stale["files"][FILE] = old.into();
    ok(cli(
        root,
        &["verify-pip-hash-set", "weekly", &base],
        Some(&stale),
    ));
    held(root, &branch, Some(&stale), HOLD);
    let mut incomplete = req.clone();
    incomplete["trusted"][0]["old"]
        .as_array_mut()
        .unwrap()
        .pop();
    held(root, &branch, Some(&incomplete), BAD);
    let mut invalid = req.clone();
    invalid["trusted"][0]["new"][0]["sha256"] = "0".repeat(64).into();
    held(root, &branch, Some(&invalid), BAD);
    write(root, "README.md", "new head\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "later"]);
    held(root, &branch, Some(&req), HOLD);
}

#[cfg(unix)]
#[test]
fn unreported_nonregular_entries_hold_explicit_hash_set_branch() {
    let (mut req, _) = fixture(FILE);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init(root, "sha1", &mut req);
    std::os::unix::fs::symlink("README.md", root.join("link")).unwrap();
    git(root, &["add", "link"]);
    git(root, &["commit", "-qm", "hidden symbolic input"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    req["revision"] = base.clone().into();
    fs::remove_file(root.join("link")).unwrap();
    held(
        root,
        &["branch-pip-hash-set", "weekly", &base],
        Some(&req),
        HOLD,
    );
}
