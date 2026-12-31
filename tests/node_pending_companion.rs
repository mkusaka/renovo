//! Pending ordinary Node candidate remains local, not artifact-complete.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn write(root: &Path, path: &str, source: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, source).unwrap();
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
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
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn cli(root: &Path, args: &[&str], value: Option<&Value>) -> Output {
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
    if let Some(value) = value {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(value).unwrap())
            .unwrap();
    } else {
        drop(child.stdin.take());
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

fn hold(output: Output, diagnostic: &[u8]) {
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, diagnostic);
    assert!(output.stdout.is_empty());
}

fn init(root: &Path, object: &str) -> String {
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
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["rev-parse", "HEAD"])
}

const PENDING: &[u8] = b"renovo: pending JavaScript manifest requires paired lock verification\n";

fn snapshot(root: &Path, base: &str, files: Value) -> Value {
    let extract = ok(cli(
        root,
        &["extract"],
        Some(&json!({"files":files,"config":"{}","releases":{}})),
    ));
    let mut releases = serde_json::Map::new();
    let stable = regex::Regex::new(r"[0-9]+\.[0-9]+\.[0-9]+").unwrap();
    for dep in extract.as_array().unwrap() {
        let name = dep["name"].as_str().unwrap();
        let package = dep["package_name"]
            .as_str()
            .or_else(|| dep["packageName"].as_str())
            .unwrap_or(name);
        let source = dep["datasource"].as_str().unwrap();
        let version = if name == "demo" {
            "1.1.0"
        } else {
            stable
                .find(dep["current"].as_str().unwrap())
                .unwrap()
                .as_str()
        };
        releases.insert(format!("{source}:{package}"), json!([version]));
    }
    json!({"revision":base,"files":files,"config":"{packageRules:[{groupName:'weekly'}]}","releases":releases})
}

#[test]
fn known_node_lock_pending_branches_remain_local_and_cannot_stage_or_restore() {
    let fixture: Value =
        serde_json::from_str(include_str!("support/node_pending_companions.json")).unwrap();
    for object in ["sha1", "sha256"] {
        for case in fixture["cases"].as_array().unwrap() {
            let path = case["path"].as_str().unwrap();
            let manifest = case["manifest"].as_str().unwrap();
            let lock = case["lock"].as_str().unwrap();
            for hidden in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let root = dir.path();
                write(root, "package.json", manifest);
                write(root, path, lock);
                let base = init(root, object);
                let mut files = json!({"package.json":manifest});
                if hidden {
                    fs::remove_file(root.join(path)).unwrap();
                } else {
                    files[path] = lock.into();
                }
                let before = git(root, &["status", "--porcelain"]);
                let request = snapshot(root, &base, files);
                let plan = ok(cli(root, &["plan"], Some(&request)));
                assert_eq!(plan["groups"].as_array().unwrap().len(), 1);
                assert_eq!(plan["groups"][0]["name"], "weekly");
                assert_eq!(plan["warnings"], json!([]));
                let patch = ok(cli(root, &["patch", "weekly"], Some(&request)));
                assert_eq!(patch.as_object().unwrap().len(), 1);
                let branch = ok(cli(root, &["branch", "weekly", &base], Some(&request)));
                let commit = branch["commit"].as_str().unwrap();
                let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
                assert_eq!(
                    git(
                        root,
                        &[
                            "diff-tree",
                            "--no-commit-id",
                            "--name-only",
                            "-r",
                            &base,
                            commit
                        ]
                    ),
                    "package.json"
                );
                assert_eq!(
                    git(root, &["rev-parse", &format!("{base}:{path}")]),
                    git(root, &["rev-parse", &format!("{commit}:{path}")])
                );
                hold(
                    cli(root, &["stage-check", &base, &tree, commit], None),
                    PENDING,
                );
                ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
                hold(
                    cli(root, &["restore-local", &base, &tree, commit], None),
                    PENDING,
                );
                assert_eq!(
                    git(
                        root,
                        &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
                    ),
                    commit
                );
                assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
                assert_eq!(git(root, &["status", "--porcelain"]), before);
            }
        }
    }
}

#[test]
fn no_known_owner_and_verified_paired_npm_remain_stageable_and_recoverable() {
    let fixture: Value =
        serde_json::from_str(include_str!("support/node_pending_companions.json")).unwrap();
    let case = &fixture["cases"][0];
    for unrelated in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manifest = case["manifest"].as_str().unwrap();
        write(root, "package.json", manifest);
        if unrelated {
            write(
                root,
                "other/package-lock.json",
                case["lock"].as_str().unwrap(),
            );
        }
        let base = init(root, "sha1");
        let request = snapshot(root, &base, json!({"package.json":manifest}));
        let branch = ok(cli(root, &["branch", "weekly", &base], Some(&request)));
        let commit = branch["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        ok(cli(root, &["stage-check", &base, &tree, commit], None));
        ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
        ok(cli(root, &["restore-local", &base, &tree, commit], None));
    }
    let full: Value = serde_json::from_str(include_str!("support/npm_graph.json")).unwrap();
    let mut request = full["request"].clone();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (path, text) in request["files"].as_object().unwrap() {
        write(root, path, text.as_str().unwrap());
    }
    let base = init(root, "sha256");
    request["revision"] = base.clone().into();
    let branch = ok(cli(
        root,
        &["branch-npm-update", "weekly", &base],
        Some(&request),
    ));
    let commit = branch["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    assert_eq!(
        ok(cli(root, &["stage-check", &base, &tree, commit], None))["files"],
        2
    );
    ok(cli(root, &["withdraw-local", &base, &tree, commit], None));
    ok(cli(root, &["restore-local", &base, &tree, commit], None));
    assert_eq!(
        ok(cli(root, &["stage-check", &base, &tree, commit], None))["files"],
        2
    );
}

#[test]
fn recovery_cannot_count_deleted_symlink_or_mode_only_lock_as_regeneration() {
    let fixture: Value =
        serde_json::from_str(include_str!("support/node_pending_companions.json")).unwrap();
    let case = &fixture["cases"][0];
    let path = "package-lock.json";
    for mode in ["delete", "symlink", "chmod"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manifest = case["manifest"].as_str().unwrap();
        write(root, "package.json", manifest);
        write(root, path, case["lock"].as_str().unwrap());
        let base = init(root, "sha1");
        write(
            root,
            "package.json",
            &manifest.replace("\"demo\":\"1.0.0\"", "\"demo\":\"1.1.0\""),
        );
        git(root, &["add", "package.json"]);
        match mode {
            "delete" => {
                git(root, &["rm", "--cached", path]);
            }
            "symlink" => {
                write(root, "synthetic-link-target", "fixture-target");
                let oid = git(root, &["hash-object", "-w", "synthetic-link-target"]);
                git(root, &["update-index", "--cacheinfo", "120000", &oid, path]);
            }
            "chmod" => {
                git(root, &["update-index", "--chmod=+x", path]);
            }
            _ => unreachable!(),
        }
        let tree = git(root, &["write-tree"]);
        let commit = git(
            root,
            &[
                "commit-tree",
                &tree,
                "-p",
                &base,
                "-m",
                "synthetic incomplete prior candidate",
            ],
        );
        let branch = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &branch, &commit]);
        let stage = cli(root, &["stage-check", &base, &tree, &commit], None);
        assert_eq!(stage.status.code(), Some(1));
        assert!(stage.stdout.is_empty());
        ok(cli(root, &["withdraw-local", &base, &tree, &commit], None));
        hold(
            cli(root, &["restore-local", &base, &tree, &commit], None),
            PENDING,
        );
        assert_eq!(git(root, &["rev-parse", &recovery]), commit);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
    }
}

#[test]
fn root_workspace_recovery_cannot_count_unsupported_root_lock_change() {
    for mode in ["delete", "symlink", "chmod"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (path, body) in [
            (
                "package.json",
                include_str!("../fixtures/npm-workspace/before/package.json"),
            ),
            (
                "package-lock.json",
                include_str!("../fixtures/npm-workspace/before/package-lock.json"),
            ),
            (
                "web/package.json",
                include_str!("../fixtures/npm-workspace/before/web/package.json"),
            ),
            (
                "api/package.json",
                include_str!("../fixtures/npm-workspace/before/api/package.json"),
            ),
        ] {
            write(root, path, body);
        }
        let base = init(root, "sha256");
        let member = include_str!("../fixtures/npm-workspace/before/web/package.json");
        write(root, "web/package.json", &member.replace("1.1.0", "1.1.1"));
        git(root, &["add", "web/package.json"]);
        let path = "package-lock.json";
        match mode {
            "delete" => {
                git(root, &["rm", "--cached", path]);
            }
            "symlink" => {
                write(root, "synthetic-link-target", "fixture-target");
                let oid = git(root, &["hash-object", "-w", "synthetic-link-target"]);
                git(root, &["update-index", "--cacheinfo", "120000", &oid, path]);
            }
            "chmod" => {
                git(root, &["update-index", "--chmod=+x", path]);
            }
            _ => unreachable!(),
        }
        let tree = git(root, &["write-tree"]);
        let commit = git(
            root,
            &[
                "commit-tree",
                &tree,
                "-p",
                &base,
                "-m",
                "synthetic incomplete workspace candidate",
            ],
        );
        let branch = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &branch, &commit]);
        let stage = cli(root, &["stage-check", &base, &tree, &commit], None);
        assert_eq!(stage.status.code(), Some(1));
        assert!(stage.stdout.is_empty());
        ok(cli(root, &["withdraw-local", &base, &tree, &commit], None));
        hold(
            cli(root, &["restore-local", &base, &tree, &commit], None),
            PENDING,
        );
        assert_eq!(git(root, &["rev-parse", &recovery]), commit);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
    }
}
