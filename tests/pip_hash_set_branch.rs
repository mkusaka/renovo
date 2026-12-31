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
const STAGE_HOLD: &[u8] =
    b"renovo: hashed requirements artifact-set reviewed local stage check failed\n";
const RESTORE_HOLD: &[u8] = b"renovo: hashed requirements artifact-set restoration failed\n";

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
        let review_local = ["stage-check-pip-hash-set", "weekly", &base, &tree, commit];
        let recover = ["restore-pip-hash-set", "weekly", &base, &tree, commit];
        let observed = json!({"files":1,"tree":tree,"commit":commit,"revision":base,
                            "reviewed_only":true,"remote_stage":false});
        let refs = git(root, &["show-ref"]);
        assert_eq!(ok(cli(root, &review_local, Some(&req))), observed);
        assert_eq!(git(root, &["show-ref"]), refs);
        held(root, &recover, Some(&req), RESTORE_HOLD);
        held(
            root,
            &["stage-check", &base, &tree, commit],
            None,
            b"renovo: remote state differs from approval\n",
        );
        let withdrawn = ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
        assert_eq!(withdrawn, json!({"restored":false,"commit":commit}));
        held(root, &review_local, Some(&req), STAGE_HOLD);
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
        assert_eq!(
            ok(cli(root, &recover, Some(&req))),
            json!({"restored":true,"commit":commit})
        );
        assert_eq!(ok(cli(root, &review_local, Some(&req))), observed);
        held(root, &recover, Some(&req), RESTORE_HOLD);
        held(
            root,
            &["stage-check", &base, &tree, commit],
            None,
            b"renovo: remote state differs from approval\n",
        );
        let repeat = ok(cli(root, &branch, Some(&req)));
        assert_eq!(repeat["created"], false);
        assert_eq!(repeat["commit"], commit);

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

#[test]
fn typed_hash_set_stage_recovery_bind_exact_repo_roster_receipt_and_candidate() {
    let path = "service/requirements-prod.txt";
    let (mut req, expected) = fixture(path);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let base = init(root, "sha256", &mut req);
    let patch = expected[path].as_str().unwrap();
    for kind in [
        "extra",
        "missing",
        "stale",
        "mode",
        "wrong-path",
        "wrong-parent",
    ] {
        git(root, &["reset", "--hard", &base]);
        if !matches!(kind, "missing" | "wrong-path") {
            if kind == "stale" {
                write(root, path, &format!("{patch}\n"));
            } else {
                write(root, path, patch);
            }
        }
        if kind == "extra" {
            write(root, "README.md", "other unreviewed change\n");
        }
        if kind == "wrong-path" {
            write(root, "service/requirements-other.txt", patch);
        }
        git(root, &["add", "."]);
        if kind == "mode" {
            git(root, &["update-index", "--chmod=+x", path]);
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
        held(
            root,
            &["stage-check-pip-hash-set", "weekly", &base, &tree, &commit],
            Some(&req),
            STAGE_HOLD,
        );
        git(root, &["update-ref", "-d", &live, &commit]);
        git(root, &["update-ref", &recovery, &commit]);
        held(
            root,
            &["restore-pip-hash-set", "weekly", &base, &tree, &commit],
            Some(&req),
            RESTORE_HOLD,
        );
        git(root, &["update-ref", "-d", &recovery, &commit]);
    }
    git(root, &["reset", "--hard", &base]);
    let first = ok(cli(
        root,
        &["branch-pip-hash-set", "weekly", &base],
        Some(&req),
    ));
    let commit = first["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let stage = ["stage-check-pip-hash-set", "weekly", &base, &tree, commit];
    let restore = ["restore-pip-hash-set", "weekly", &base, &tree, commit];
    assert_eq!(ok(cli(root, &stage, Some(&req)))["files"], 1);
    let mut stale = req.clone();
    let old = format!(
        "# other independent source\n{}",
        req["files"][path].as_str().unwrap()
    );
    let new = format!("# other independent source\n{patch}");
    stale["files"][path] = old.clone().into();
    stale["source_sha256"] = format!("{:x}", Sha256::digest(old.as_bytes())).into();
    stale["replacement_sha256"] = format!("{:x}", Sha256::digest(new.as_bytes())).into();
    ok(cli(
        root,
        &["verify-pip-hash-set", "weekly", &base],
        Some(&stale),
    ));
    held(root, &stage, Some(&stale), STAGE_HOLD);
    for (pointer, bad) in [
        ("/trusted/0/new/0/data_base64", json!("UEsDBA==")),
        ("/trusted/0/old/0/yanked", json!(true)),
        ("/replacement_sha256", json!("0".repeat(64))),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut invalid = req.clone();
        *invalid.pointer_mut(pointer).unwrap() = bad;
        held(root, &stage, Some(&invalid), BAD);
        held(root, &restore, Some(&invalid), BAD);
    }
    let mut legacy: Value = serde_json::from_str(include_str!("support/pip_hashes.json")).unwrap();
    legacy["request"]["revision"] = base.clone().into();
    held(root, &stage, Some(&legacy["request"]), BAD);
    held(root, &restore, Some(&legacy["request"]), BAD);
    held(
        root,
        &["stage-check-pip-hashes", "weekly", &base, &tree, commit],
        Some(&req),
        b"renovo: invalid hashed requirements review\n",
    );
    held(
        root,
        &["restore-pip-hashes", "weekly", &base, &tree, commit],
        Some(&req),
        b"renovo: invalid hashed requirements review\n",
    );
    for (wrong_tree, wrong_commit) in [("HEAD", commit), (tree.as_str(), base.as_str())] {
        held(
            root,
            &[
                "stage-check-pip-hash-set",
                "weekly",
                &base,
                wrong_tree,
                wrong_commit,
            ],
            Some(&req),
            STAGE_HOLD,
        );
    }
    let live = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    let alias = "refs/heads/fixture-pip-hash-set";
    git(root, &["update-ref", alias, commit]);
    git(root, &["update-ref", "-d", &live, commit]);
    git(root, &["symbolic-ref", &live, alias]);
    held(root, &stage, Some(&req), STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &live]);
    git(root, &["update-ref", &live, commit]);
    git(
        root,
        &["symbolic-ref", &recovery, "refs/heads/absent-hash-set"],
    );
    held(root, &stage, Some(&req), STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &recovery]);
    ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
    held(root, &restore, Some(&stale), RESTORE_HOLD);
    write(root, "other/constraints.txt", "hidden constraint fixture\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "new head"]);
    held(root, &stage, Some(&req), STAGE_HOLD);
    held(root, &restore, Some(&req), RESTORE_HOLD);
    let newer = git(root, &["rev-parse", "HEAD"]);
    req["revision"] = newer.clone().into();
    ok(cli(
        root,
        &["verify-pip-hash-set", "weekly", &newer],
        Some(&req),
    ));
    write(root, path, patch);
    git(root, &["add", "--", path]);
    let tree = git(root, &["write-tree"]);
    let commit = git(
        root,
        &[
            "commit-tree",
            &tree,
            "-p",
            &newer,
            "-m",
            "omitted tracked input",
        ],
    );
    let live = format!("refs/heads/renovo/{newer}/{tree}");
    let recovery = format!("refs/renovo/recovery/{newer}/{tree}");
    git(root, &["update-ref", &live, &commit]);
    held(
        root,
        &["stage-check-pip-hash-set", "weekly", &newer, &tree, &commit],
        Some(&req),
        STAGE_HOLD,
    );
    git(root, &["update-ref", "-d", &live, &commit]);
    git(root, &["update-ref", &recovery, &commit]);
    held(
        root,
        &["restore-pip-hash-set", "weekly", &newer, &tree, &commit],
        Some(&req),
        RESTORE_HOLD,
    );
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
