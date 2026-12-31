//! Immutable local Git guard for hashed requirement candidates; no remote.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const STAGE_HOLD: &[u8] = b"renovo: remote state differs from approval\n";
const RESTORE_HOLD: &[u8] = b"renovo: hashed requirements require paired verification\n";
const REVIEW_HOLD: &[u8] = b"renovo: hashed requirements reviewed local stage check failed\n";
const RECOVERY_HOLD: &[u8] = b"renovo: hashed requirements restoration failed\n";
const OLD: &str = "demo==1.0.0\n";
const NEW: &str = "demo==1.1.0\n";
const HASHED: &str = "demo==1.0.0 \\\n    --hash=sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n";

fn git_raw(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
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
    assert!(out.status.success(), "{args:?}");
    out.stdout
}

fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git_raw(root, args))
        .unwrap()
        .trim()
        .to_owned()
}

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn init(root: &Path, object: &str, path: &str, source: &str) -> String {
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
    write(root, path, source);
    write(root, "notes.txt", "original\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "original"]);
    git(root, &["rev-parse", "HEAD"])
}

fn cli(root: &Path, args: &[&str], body: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|value| ("LLVM_PROFILE_FILE", value)))
        .args(args)
        .stdin(if body.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(data) = body {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(data).unwrap())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn denied(root: &Path, args: &[&str], diagnostic: &[u8]) {
    reviewed_denied(root, args, None, diagnostic);
}

fn reviewed_denied(root: &Path, args: &[&str], body: Option<&Value>, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = cli(root, args, body);
    assert_eq!(out.status.code(), Some(1), "{args:?}");
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

#[test]
fn generic_stage_and_restore_require_receipt_for_old_or_new_hashes_only() {
    for (path, original, candidate, hold) in [
        ("requirements.txt", HASHED, NEW, true),
        ("Requirements.txt", OLD, HASHED, true),
        ("service/CONSTRAINTS-dev.txt", HASHED, NEW, true),
        (
            "Requirements/dev.txt",
            OLD,
            "--require-hashes\ndemo==1.1.0\n",
            true,
        ),
        (
            "nested/requirements.pins",
            "--require-hashes\ndemo==1.0.0\n",
            NEW,
            true,
        ),
        ("requirements.txt", OLD, NEW, false),
        ("constraints-dev.txt", OLD, NEW, false),
        ("docs/hash-example.txt", OLD, HASHED, false),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base = init(root, "sha1", path, original);
        // Entire disposable candidate tree with only the exact selected
        // path changed. No receipt exists for this generic operation.
        write(root, path, candidate);
        git(root, &["add", "--", path]);
        let tree = git(root, &["write-tree"]);
        let commit = git(root, &["commit-tree", &tree, "-p", &base, "-m", "fixture"]);
        let live = format!("refs/heads/renovo/{base}/{tree}");
        git(root, &["update-ref", &live, &commit]);
        git(root, &["reset", "--hard", &base]);
        // The committed blobs determine classification, not the dirty
        // requirements or unrelated staged files.
        write(root, path, "dirty unrelated source\n");
        write(root, "notes.txt", "staged\n");
        git(root, &["add", "notes.txt"]);
        let status = git(root, &["status", "--porcelain"]);
        let index = git(root, &["write-tree"]);
        let stage = ["stage-check", &base, &tree, &commit];
        let restore = ["restore-local", &base, &tree, &commit];
        if hold {
            denied(root, &stage, STAGE_HOLD);
        } else {
            assert_eq!(ok(cli(root, &stage, None))["files"], 1);
        }
        assert_eq!(
            ok(cli(root, &["withdraw-local", &base, &tree, &commit], None))["restored"],
            false
        );
        if hold {
            denied(root, &restore, RESTORE_HOLD);
            assert_eq!(
                git(
                    root,
                    &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
                ),
                commit
            );
        } else {
            assert_eq!(
                ok(cli(root, &restore, None)),
                json!({"restored":true,"commit":commit})
            );
            assert_eq!(ok(cli(root, &stage, None))["files"], 1);
        }
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index);
    }
}

#[test]
fn explicit_legacy_local_branch_retry_and_withdraw_still_work() {
    let sample: Value = serde_json::from_str(include_str!("support/pip_hashes.json")).unwrap();
    let path = "requirements.txt";
    let mut data = sample["request"].clone();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let base = init(root, "sha256", path, data["files"][path].as_str().unwrap());
    data["revision"] = base.clone().into();
    let args = ["branch-pip-hashes", "weekly", &base];
    let verified = ok(cli(
        root,
        &["verify-pip-hashes", "weekly", &base],
        Some(&data),
    ));
    assert_eq!(verified, sample["expected"]);
    let first = ok(cli(root, &args, Some(&data)));
    let commit = first["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    assert_eq!(first["created"], true);
    assert_eq!(
        git_raw(root, &["show", &format!("{commit}:{path}")]),
        verified[path].as_str().unwrap().as_bytes()
    );
    let repeated = ok(cli(root, &args, Some(&data)));
    assert_eq!(repeated["created"], false);
    assert_eq!(repeated["commit"], commit);
    denied(root, &["stage-check", &base, &tree, commit], STAGE_HOLD);
    let review = ["stage-check-pip-hashes", "weekly", &base, &tree, commit];
    let restore = ["restore-pip-hashes", "weekly", &base, &tree, commit];
    let expected = json!({"files":1,"tree":tree,"commit":commit,"revision":base,
                          "reviewed_only":true,"remote_stage":false});
    let refs = git(root, &["show-ref"]);
    assert_eq!(ok(cli(root, &review, Some(&data))), expected);
    assert_eq!(git(root, &["show-ref"]), refs);
    reviewed_denied(root, &restore, Some(&data), RECOVERY_HOLD);
    let moved = ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
    assert_eq!(moved, json!({"restored":false,"commit":commit}));
    denied(root, &["restore-local", &base, &tree, commit], RESTORE_HOLD);
    reviewed_denied(root, &review, Some(&data), REVIEW_HOLD);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
    assert_eq!(
        git(
            root,
            &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
        ),
        commit
    );
    let bad = serde_json::from_str::<Value>(include_str!("support/pip_hash_set.json")).unwrap();
    reviewed_denied(
        root,
        &restore,
        Some(&bad["request"]),
        b"renovo: invalid hashed requirements review\n",
    );
    assert_eq!(
        ok(cli(root, &restore, Some(&data))),
        json!({"restored": true, "commit": commit})
    );
    assert_eq!(ok(cli(root, &review, Some(&data))), expected);
    let repeat = ok(cli(root, &args, Some(&data)));
    assert_eq!(repeat["created"], false);
    assert_eq!(repeat["commit"], commit);
    denied(root, &["stage-check", &base, &tree, commit], STAGE_HOLD);
    reviewed_denied(root, &restore, Some(&data), RECOVERY_HOLD);
    assert_eq!(git(root, &["status", "--porcelain"]), "");
}

#[test]
fn explicit_legacy_review_refuses_wrong_receipt_or_candidate_and_rechecks_current_base() {
    let sample: Value = serde_json::from_str(include_str!("support/pip_hashes.json")).unwrap();
    let mut data = sample["request"].clone();
    let path = "requirements.txt";
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    init(root, "sha1", path, data["files"][path].as_str().unwrap());
    // Preserve the existing explicit one-file legacy transaction even
    // with another tracked Python file: it is not a solver/roster proof.
    write(
        root,
        "other/pyproject.toml",
        "[project]\nname = \"other\"\n",
    );
    git(root, &["add", "other/pyproject.toml"]);
    git(root, &["commit", "-qm", "other independent project"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    data["revision"] = base.clone().into();
    let candidate = sample["expected"][path].as_str().unwrap();
    for kind in ["extra", "stale", "mode", "wrong-parent"] {
        git(root, &["reset", "--hard", &base]);
        write(
            root,
            path,
            if kind == "stale" {
                "different bytes\n"
            } else {
                candidate
            },
        );
        if kind == "extra" {
            write(root, "notes.txt", "other change\n");
        }
        git(root, &["add", "."]);
        if kind == "mode" {
            git(root, &["update-index", "--chmod=+x", path]);
        }
        let tree = git(root, &["write-tree"]);
        let commit = if kind == "wrong-parent" {
            git(root, &["commit-tree", &tree, "-m", "parentless candidate"])
        } else {
            git(root, &["commit-tree", &tree, "-p", &base, "-m", "fixture"])
        };
        let live = format!("refs/heads/renovo/{base}/{tree}");
        let recover = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &live, &commit]);
        reviewed_denied(
            root,
            &["stage-check-pip-hashes", "weekly", &base, &tree, &commit],
            Some(&data),
            REVIEW_HOLD,
        );
        git(root, &["update-ref", "-d", &live, &commit]);
        git(root, &["update-ref", &recover, &commit]);
        reviewed_denied(
            root,
            &["restore-pip-hashes", "weekly", &base, &tree, &commit],
            Some(&data),
            RECOVERY_HOLD,
        );
        git(root, &["update-ref", "-d", &recover, &commit]);
    }
    git(root, &["reset", "--hard", &base]);
    let published = ok(cli(
        root,
        &["branch-pip-hashes", "weekly", &base],
        Some(&data),
    ));
    let commit = published["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let review = ["stage-check-pip-hashes", "weekly", &base, &tree, commit];
    let recover = ["restore-pip-hashes", "weekly", &base, &tree, commit];
    assert_eq!(ok(cli(root, &review, Some(&data)))["files"], 1);
    for (pointer, bad) in [
        ("/trusted/0/old/0/yanked", json!(true)),
        ("/trusted/0/new/0/data_base64", json!("UEsDBA==")),
        ("/source_sha256", json!("0".repeat(64))),
        ("/replacement_sha256", json!("0".repeat(64))),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut invalid = data.clone();
        *invalid.pointer_mut(pointer).unwrap() = bad;
        for args in [&review, &recover] {
            reviewed_denied(
                root,
                args,
                Some(&invalid),
                b"renovo: invalid hashed requirements review\n",
            );
        }
    }
    // An independently valid old/new review with different comments
    // and digests is still not the actual committed original blob.
    let mut stale = data.clone();
    let old = format!(
        "# different original\n{}",
        data["files"][path].as_str().unwrap()
    );
    let new = format!("# different original\n{candidate}");
    use sha2::{Digest, Sha256};
    stale["source_sha256"] = format!("{:x}", Sha256::digest(old.as_bytes())).into();
    stale["replacement_sha256"] = format!("{:x}", Sha256::digest(new.as_bytes())).into();
    stale["files"][path] = old.into();
    ok(cli(
        root,
        &["verify-pip-hashes", "weekly", &base],
        Some(&stale),
    ));
    reviewed_denied(root, &review, Some(&stale), REVIEW_HOLD);
    for (bad_tree, bad_commit) in [("HEAD", commit), (tree.as_str(), base.as_str())] {
        reviewed_denied(
            root,
            &[
                "stage-check-pip-hashes",
                "weekly",
                &base,
                bad_tree,
                bad_commit,
            ],
            Some(&data),
            REVIEW_HOLD,
        );
    }
    ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
    reviewed_denied(root, &recover, Some(&stale), RECOVERY_HOLD);
    write(root, "notes.txt", "later head\n");
    git(root, &["add", "notes.txt"]);
    git(root, &["commit", "-qm", "new head"]);
    reviewed_denied(root, &recover, Some(&data), RECOVERY_HOLD);
    assert_eq!(
        git(
            root,
            &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
        ),
        commit
    );
}
