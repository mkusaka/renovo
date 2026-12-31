//! The independent fixed Go SDK fixture defines exact h1 history-retaining updates.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BAD: &[u8] = b"renovo: invalid or unsupported Go leaf checksum transaction\n";

fn fixture() -> Value {
    serde_json::from_str(include_str!("support/go_leaf_sums.json")).unwrap()
}

fn invoke(root: &Path, args: &[&str], input: &Value) -> Output {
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
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn invoke_no_input(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

fn verify(root: &Path, input: &Value) -> Output {
    invoke(root, &["verify-go-leaf-sums", "go-leaf", BASE], input)
}

fn held(root: &Path, input: &Value) {
    let output = verify(root, input);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, BAD);
    assert!(output.stdout.is_empty());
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
fn all_reviewed_direct_leaf_sums_and_existing_history_are_preserved() {
    let dir = tempfile::tempdir().unwrap();
    for case in fixture()["cases"].as_array().unwrap() {
        let input = &case["payload"];
        let expected = &case["expected"];
        let file = case["manifest"].as_str().unwrap();
        let sum_file = case["lock"].as_str().unwrap();
        let patch = accepted(verify(dir.path(), input));
        assert_eq!(&patch, expected, "{}", case["name"]);
        let coverage = accepted(invoke(
            dir.path(),
            &["inspect-go-sums"],
            &json!({"schema":1,"manifest":patch[file],"lock":patch[sum_file]}),
        ));
        assert_eq!(coverage["complete"], true);
        let mut releases = serde_json::Map::new();
        for receipt in input["trusted"].as_array().unwrap() {
            let name = format!("go:{}", receipt["module"].as_str().unwrap());
            let version = receipt["version"].as_str().unwrap();
            let options = releases.entry(name).or_insert_with(|| json!([]));
            options.as_array_mut().unwrap().push(version.into());
        }
        let snapshot =
            json!({"files":input["files"],"config":"{groupName:'go-leaf'}","releases":releases});
        let plan = accepted(invoke(dir.path(), &["plan"], &snapshot));
        assert_eq!(plan["groups"].as_array().unwrap().len(), 1);
        let ordinary = invoke(dir.path(), &["patch", "go-leaf"], &snapshot);
        assert_eq!(ordinary.status.code(), Some(1));
        assert_eq!(
            ordinary.stderr,
            b"renovo: Go module artifact verification required\n"
        );
        let mut updated = snapshot;
        updated["files"] = patch.clone();
        assert_eq!(
            accepted(invoke(dir.path(), &["plan"], &updated))["groups"],
            json!([])
        );
        let mut stale = input.clone();
        stale["files"] = patch;
        held(dir.path(), &stale);
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn receipt_binding_and_unsupported_module_shapes_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let document = fixture();
    let original = &document["cases"][0]["payload"];
    for case in 0..16 {
        let mut data = original.clone();
        match case {
            0 => data["trusted"][0]["leaf"] = false.into(),
            1 => data["trusted"][0]["zip_sum"] = data["trusted"][1]["zip_sum"].clone(),
            2 => data["trusted"][2]["mod_sum"] = data["trusted"][0]["mod_sum"].clone(),
            3 => data["trusted"][2]["files_base64"]["leaf.go"] = "!".into(),
            4 => data["trusted"][2]["files_base64"]["../outside"] = "YQ==".into(),
            5 => {
                data["trusted"].as_array_mut().unwrap().pop();
            }
            6 => {
                let duplicate = data["trusted"][0].clone();
                data["trusted"].as_array_mut().unwrap().push(duplicate);
            }
            7 => data["trusted"][2]["unexpected"] = true.into(),
            8 => data["group"]["updates"][0]["dep"]["datasource"] = "npm".into(),
            9 => data["revision"] = "b".repeat(40).into(),
            10 => data["files"]["go.work"] = "go 1.24.0\n".into(),
            11 => {
                data["files"]["go.mod"] = (data["files"]["go.mod"].as_str().unwrap().to_owned()
                    + "\nreplace example.invalid/leaf => ../leaf\n")
                    .into()
            }
            12 => {
                data["files"]["go.mod"] = data["files"]["go.mod"]
                    .as_str()
                    .unwrap()
                    .replace(
                        "example.invalid/leaf v1.0.0",
                        "example.invalid/leaf v1.0.0 // indirect",
                    )
                    .into()
            }
            13 => {
                let sum = data["files"]["go.sum"].as_str().unwrap();
                data["files"]["go.sum"] =
                    (sum.to_owned() + sum.lines().next().unwrap() + "\n").into();
            }
            14 => {
                let sum = data["files"]["go.sum"].as_str().unwrap();
                data["files"]["go.sum"] = sum.lines().skip(1).collect::<Vec<_>>().join("\n").into();
            }
            _ => data["group"]["updates"][0]["next"] = "v2.0.0".into(),
        }
        held(dir.path(), &data);
    }
    for recomputed in document["bad_evidence"].as_array().unwrap() {
        let mut data = original.clone();
        data["trusted"][2] = recomputed.clone();
        held(dir.path(), &data);
    }
    // An already recorded target digest may be reused only if it agrees.
    let mut conflict = document["cases"][2]["payload"].clone();
    let exact = conflict["trusted"][2]["zip_sum"].as_str().unwrap();
    conflict["files"]["go.sum"] = conflict["files"]["go.sum"]
        .as_str()
        .unwrap()
        .replace(exact, conflict["trusted"][0]["zip_sum"].as_str().unwrap())
        .into();
    held(dir.path(), &conflict);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

const BRANCH_HOLD: &[u8] = b"renovo: Go leaf branch publication failed\n";
const ARTIFACT_HOLD: &[u8] = b"renovo: Go module artifact verification required\n";
const APP: &str = "package project\nimport (\"example.invalid/leaf\";\"example.invalid/keep\")\nvar _ = leaf.Value\nvar _ = keep.Value\n";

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
    output.stdout
}

fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git_bytes(root, args))
        .unwrap()
        .trim()
        .to_owned()
}

fn write(root: &Path, path: &str, source: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, source).unwrap();
}

fn init(root: &Path, case: &Value, object: &str) -> Value {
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
    let mut request = case["payload"].clone();
    for (path, source) in request["files"].as_object().unwrap() {
        write(root, path, source.as_str().unwrap());
    }
    let manifest = case["manifest"].as_str().unwrap();
    let project = format!("{}project.go", manifest.strip_suffix("go.mod").unwrap());
    write(root, &project, APP);
    write(root, "README.md", "fixture\n");
    write(root, "notes.txt", "fixture\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    request["revision"] = git(root, &["rev-parse", "HEAD"]).into();
    request
}

fn branch(root: &Path, request: &Value, base: &str) -> Output {
    invoke(root, &["branch-go-leaf-sums", "go-leaf", base], request)
}

fn branch_held(root: &Path, request: &Value, base: &str, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let result = branch(root, request, base);
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stderr, diagnostic);
    assert!(result.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
}

#[test]
fn sealed_go_branch_exact_pair_and_history_preserve_unrelated_state() {
    let document = fixture();
    for (index, case) in document["cases"].as_array().unwrap().iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let request = init(
            root,
            case,
            if index.is_multiple_of(2) {
                "sha1"
            } else {
                "sha256"
            },
        );
        let base = request["revision"].as_str().unwrap();
        let manifest = case["manifest"].as_str().unwrap();
        let lock = case["lock"].as_str().unwrap();
        // Neither dirty reviewed files nor unrelated staged changes can
        // be silently used or mutated by the private index publisher.
        write(root, manifest, "dirty manifest only\n");
        write(root, lock, "dirty sum only\n");
        write(root, "README.md", "dirty readme\n");
        write(root, "notes.txt", "staged note\n");
        git(root, &["add", "notes.txt"]);
        let index_tree = git(root, &["write-tree"]);
        let status = git(root, &["status", "--porcelain"]);
        let expected = accepted(invoke(
            root,
            &["verify-go-leaf-sums", "go-leaf", base],
            &request,
        ));
        assert_eq!(expected, case["expected"]);
        let result = accepted(branch(root, &request, base));
        assert_eq!(result["created"], true);
        let commit = result["commit"].as_str().unwrap();
        let tree = git(root, &["show", "-s", "--format=%T", commit]);
        assert_eq!(git(root, &["show", "-s", "--format=%P", commit]), base);
        assert_eq!(result["branch"], format!("renovo/{base}/{tree}"));
        for path in [manifest, lock] {
            assert_eq!(
                git_bytes(root, &["show", &format!("{commit}:{path}")]),
                expected[path].as_str().unwrap().as_bytes()
            );
        }
        let mut expected_paths = vec![manifest];
        if request["files"][lock] != expected[lock] {
            expected_paths.push(lock);
        }
        expected_paths.sort_unstable();
        let changed = git(root, &["diff", "--name-only", base, commit]);
        assert_eq!(changed.lines().collect::<Vec<_>>(), expected_paths);
        let retry = accepted(branch(root, &request, base));
        assert_eq!(retry["created"], false);
        assert_eq!(retry["commit"], commit);
        let checked = accepted(invoke(
            root,
            &["stage-check-go-leaf-sums", "go-leaf", base, &tree, commit],
            &request,
        ));
        restore_held(root, &request, base, &tree, commit, RESTORE_HOLD);
        assert_eq!(
            checked,
            json!({"files":expected_paths.len(),"revision":base,"tree":tree,"commit":commit,
                                    "reviewed_only":true,"remote_stage":false})
        );
        let stage = invoke_no_input(root, &["stage-check", base, &tree, commit]);
        assert_eq!(stage.status.code(), Some(1));
        assert_eq!(
            stage.stderr,
            b"renovo: remote state differs from approval\n"
        );
        assert!(stage.stdout.is_empty());
        let withdrawn = accepted(invoke_no_input(
            root,
            &["withdraw-local", base, &tree, commit],
        ));
        assert_eq!(withdrawn["restored"], false);
        stage_held(root, &request, base, &tree, commit, STAGE_HOLD);
        let restore = invoke_no_input(root, &["restore-local", base, &tree, commit]);
        assert_eq!(restore.status.code(), Some(1));
        assert_eq!(restore.stderr, ARTIFACT_HOLD);
        assert!(restore.stdout.is_empty());
        assert_eq!(
            git(
                root,
                &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
            ),
            commit
        );
        branch_held(root, &request, base, BRANCH_HOLD);
        let recovered = accepted(invoke(
            root,
            &["restore-go-leaf-sums", "go-leaf", base, &tree, commit],
            &request,
        ));
        assert_eq!(recovered, json!({"restored":true,"commit":commit}));
        assert_eq!(
            git(
                root,
                &["rev-parse", &format!("refs/heads/renovo/{base}/{tree}")]
            ),
            commit
        );
        assert!(!git(root, &["show-ref"]).contains(&format!("refs/renovo/recovery/{base}/{tree}")));
        assert_eq!(
            accepted(invoke(
                root,
                &["stage-check-go-leaf-sums", "go-leaf", base, &tree, commit],
                &request
            )),
            checked
        );
        let generic = invoke_no_input(root, &["stage-check", base, &tree, commit]);
        assert_eq!(generic.status.code(), Some(1));
        assert_eq!(
            generic.stderr,
            b"renovo: remote state differs from approval\n"
        );
        assert!(generic.stdout.is_empty());
        let retry = accepted(branch(root, &request, base));
        assert_eq!(retry["created"], false);
        assert_eq!(retry["commit"], commit);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index_tree);
    }
}

#[test]
fn hidden_go_controls_aliases_and_other_module_rosters_do_not_authorize_local_branch() {
    let document = fixture();
    // Nested module makes ancestor/sibling and directory aliases observable.
    let case = &document["cases"][1];
    for extra in [
        "go.work",
        "go.work.sum",
        "other/go.mod",
        "other/go.sum",
        "apps/go/vendor/modules.txt",
        "vendor/modules.txt",
        "apps/go/custom.mod",
        "apps/go/custom.sum",
        ".goenv",
        "go.env",
        ".go-version",
        ".tool-versions",
        "apps/go/.mise.toml",
        "other/foreign.go",
        "APPS/go/notes.txt",
        "apps/go/GO.MOD",
        "README.MD",
        "apps/go/aux.txt",
        ".gitmodules",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut request = init(root, case, "sha1");
        // A selected alias that cannot coexist on a case-folding filesystem
        // is still rejected by the pure roster test. Skip only the physical
        // fixture if the host refuses to create distinct names.
        if root.join(extra).exists()
            || (extra.starts_with("APPS/") && root.join("APPS").is_dir())
            || (cfg!(windows) && extra.ends_with("/aux.txt"))
        {
            continue;
        }
        let source = if extra == ".gitmodules" {
            "[submodule \"fixture\"]\n\tpath = hidden\n\turl = https://example.invalid/none\n"
        } else {
            "unreviewed tracked fixture\n"
        };
        write(root, extra, source);
        git(root, &["add", "--", extra]);
        git(root, &["commit", "-qm", "hidden"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        request["revision"] = base.clone().into();
        fs::remove_file(root.join(extra)).unwrap();
        // Read-only verification is still useful when the caller supplies
        // the narrow snapshot. The actual Git branch cannot trust omission.
        assert_eq!(
            accepted(invoke(
                root,
                &["verify-go-leaf-sums", "go-leaf", &base],
                &request
            )),
            case["expected"]
        );
        branch_held(root, &request, &base, BRANCH_HOLD);
    }
}

#[test]
fn stale_go_leaf_inputs_head_and_nonregular_tree_entries_hold() {
    let document = fixture();
    let case = &document["cases"][0];
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut request = init(root, case, "sha1");
    let base = request["revision"].as_str().unwrap().to_owned();
    let mut stale = request.clone();
    stale["files"]["go.sum"] = document["cases"][2]["payload"]["files"]["go.sum"].clone();
    // Another valid history inventory can be independently compared, but
    // it cannot be substituted for the selected committed base bytes.
    accepted(invoke(
        root,
        &["verify-go-leaf-sums", "go-leaf", &base],
        &stale,
    ));
    branch_held(root, &stale, &base, BRANCH_HOLD);
    let mut wrong = request.clone();
    wrong["trusted"][0]["leaf"] = false.into();
    branch_held(root, &wrong, &base, BAD);
    write(root, "README.md", "new baseline\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "changed"]);
    branch_held(root, &request, &base, BRANCH_HOLD);
    let changed = git(root, &["rev-parse", "HEAD"]);
    request["revision"] = changed.clone().into();
    let gitlink = git(root, &["rev-parse", "HEAD"]);
    git(
        root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{gitlink},hidden-module"),
        ],
    );
    git(root, &["commit", "-qm", "gitlink"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    request["revision"] = base.clone().into();
    branch_held(root, &request, &base, BRANCH_HOLD);
}

#[cfg(unix)]
#[test]
fn symlink_anywhere_in_the_selected_go_tree_is_held() {
    let document = fixture();
    let case = &document["cases"][0];
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut request = init(root, case, "sha1");
    std::os::unix::fs::symlink("README.md", root.join("linked-doc")).unwrap();
    git(root, &["add", "linked-doc"]);
    git(root, &["commit", "-qm", "link"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    request["revision"] = base.clone().into();
    fs::remove_file(root.join("linked-doc")).unwrap();
    branch_held(root, &request, &base, BRANCH_HOLD);
}

const STAGE_HOLD: &[u8] = b"renovo: Go reviewed local stage check failed\n";

fn stage_held(
    root: &Path,
    request: &Value,
    base: &str,
    tree: &str,
    commit: &str,
    diagnostic: &[u8],
) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = invoke(
        root,
        &["stage-check-go-leaf-sums", "go-leaf", base, tree, commit],
        request,
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

#[test]
fn go_reviewed_stage_holds_forged_raw_diff_and_unchanged_sum_drift() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let doc = fixture();
    // This exact pre-existing target case requires only a manifest diff;
    // the unchanged sum is nonetheless part of the immutable review.
    let case = &doc["cases"][2];
    let input = init(root, case, "sha1");
    let base = input["revision"].as_str().unwrap();
    let patch = &case["expected"];
    for mode in [
        "extra",
        "sum-bytes",
        "sum-mode",
        "manifest-mode",
        "wrong-manifest",
        "wrong-parent",
        "missing",
    ] {
        git(root, &["reset", "--hard", base]);
        if mode != "missing" {
            write(root, "go.mod", patch["go.mod"].as_str().unwrap());
        }
        if mode == "extra" {
            write(root, "README.md", "unreviewed extra change\n");
        }
        if mode == "sum-bytes" {
            write(
                root,
                "go.sum",
                &format!("{}extra\n", patch["go.sum"].as_str().unwrap()),
            );
        }
        if mode == "wrong-manifest" {
            write(
                root,
                "go.mod",
                &patch["go.mod"]
                    .as_str()
                    .unwrap()
                    .replace("v1.1.0", "v1.2.0"),
            );
        }
        git(root, &["add", "."]);
        if mode == "sum-mode" || mode == "manifest-mode" {
            git(
                root,
                &[
                    "update-index",
                    "--chmod=+x",
                    if mode == "sum-mode" {
                        "go.sum"
                    } else {
                        "go.mod"
                    },
                ],
            );
        }
        let tree = git(root, &["write-tree"]);
        let commit = if mode == "wrong-parent" {
            git(root, &["commit-tree", &tree, "-m", "wrong parent"])
        } else {
            git(root, &["commit-tree", &tree, "-p", base, "-m", "forged"])
        };
        let reference = format!("refs/heads/renovo/{base}/{tree}");
        git(root, &["update-ref", &reference, &commit]);
        stage_held(root, &input, base, &tree, &commit, STAGE_HOLD);
        git(root, &["update-ref", "-d", &reference, &commit]);
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &recovery, &commit]);
        restore_held(root, &input, base, &tree, &commit, RESTORE_HOLD);
        assert!(!git(root, &["show-ref"]).contains(&reference));
        git(root, &["update-ref", "-d", &recovery, &commit]);
    }
}

#[test]
fn reviewed_go_stage_rejects_wrong_receipts_identity_and_head() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let doc = fixture();
    let input = init(root, &doc["cases"][0], "sha256");
    let base = input["revision"].as_str().unwrap();
    let published = accepted(branch(root, &input, base));
    let commit = published["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let mut wrong = input.clone();
    wrong["trusted"][0]["leaf"] = false.into();
    stage_held(root, &wrong, base, &tree, commit, BAD);
    stage_held(root, &input, base, base, commit, STAGE_HOLD);
    stage_held(root, &input, base, &tree, base, STAGE_HOLD);
    stage_held(root, &input, base, "HEAD", commit, STAGE_HOLD);
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    git(root, &["update-ref", &recovery, commit]);
    stage_held(root, &input, base, &tree, commit, STAGE_HOLD);
    git(root, &["update-ref", "-d", &recovery, commit]);
    assert_eq!(
        accepted(invoke(
            root,
            &["stage-check-go-leaf-sums", "go-leaf", base, &tree, commit],
            &input
        ))["files"],
        2
    );
    write(root, "README.md", "new head\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "moved"]);
    stage_held(root, &input, base, &tree, commit, STAGE_HOLD);
}

const RESTORE_HOLD: &[u8] = b"renovo: Go leaf restoration failed\n";

fn restore_held(
    root: &Path,
    request: &Value,
    base: &str,
    tree: &str,
    commit: &str,
    diagnostic: &[u8],
) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = invoke(
        root,
        &["restore-go-leaf-sums", "go-leaf", base, tree, commit],
        request,
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

#[test]
fn explicit_go_restore_rechecks_complete_receipts_recovery_ref_and_head() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let doc = fixture();
    let input = init(root, &doc["cases"][2], "sha256");
    let base = input["revision"].as_str().unwrap();
    let published = accepted(branch(root, &input, base));
    let commit = published["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    restore_held(root, &input, base, &tree, commit, RESTORE_HOLD);
    accepted(invoke_no_input(
        root,
        &["withdraw-local", base, &tree, commit],
    ));
    for (pointer, value) in [
        ("/trusted/0/leaf", json!(false)),
        ("/trusted/0/zip_sum", json!("invalid")),
        ("/trusted/2/files_base64/leaf.go", json!("!")),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut wrong = input.clone();
        *wrong.pointer_mut(pointer).unwrap() = value;
        restore_held(root, &wrong, base, &tree, commit, BAD);
    }
    restore_held(root, &input, base, base, commit, RESTORE_HOLD);
    restore_held(root, &input, base, &tree, base, RESTORE_HOLD);
    restore_held(root, &input, base, "HEAD", commit, RESTORE_HOLD);
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    let candidate = format!("refs/heads/renovo/{base}/{tree}");
    // A live competing candidate and a resolving symbolic recovery ref
    // cannot stand in for the original direct recovery object.
    git(root, &["update-ref", &candidate, commit]);
    restore_held(root, &input, base, &tree, commit, RESTORE_HOLD);
    git(root, &["update-ref", "-d", &candidate, commit]);
    let alias = "refs/heads/fixture-go-recovery-alias";
    git(root, &["update-ref", alias, commit]);
    git(root, &["update-ref", "-d", &recovery, commit]);
    git(root, &["symbolic-ref", &recovery, alias]);
    restore_held(root, &input, base, &tree, commit, RESTORE_HOLD);
    git(root, &["symbolic-ref", "--delete", &recovery]);
    git(root, &["update-ref", &recovery, commit]);
    git(root, &["update-ref", "-d", alias, commit]);
    // A later HEAD does not permit restoring against the old root even
    // while the recovery ref still points at its exact historical tree.
    write(root, "README.md", "later\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "later"]);
    restore_held(root, &input, base, &tree, commit, RESTORE_HOLD);
    assert_eq!(git(root, &["rev-parse", &recovery]), commit);
}
