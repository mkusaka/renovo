//! The shared pnpm branch is local, explicit, and bound to a complete tree.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const API: &str = "apps/api/package.json";
const WEB: &str = "apps/web/package.json";
const LOCK: &str = "pnpm-lock.yaml";
const ROSTER: &str = "pnpm-workspace.yaml";
const BAD: &[u8] = b"renovo: invalid pnpm workspace transaction\n";
const STAGE_HOLD: &[u8] = b"renovo: pnpm workspace reviewed local stage check failed\n";
const RESTORE_HOLD: &[u8] = b"renovo: pnpm workspace restoration failed\n";
const ARCHIVE: &str = "H4sIAAAAAAACA+3NMQoCMRBG4dSeQqaWOAlhC28TNCwqmywbtRHvbtRiwVpE8H3NG/5mxrg9xj6tx1ftoZZsPkybLoRnm/eqBj/fj925znuzVPMF53qKU3tv/tNVchySbGSXhiIruaSp7ktug7POqtwWBgAAAAAAAAAAAAAAAADwg+6O1l+LACgAAA==";
const INTEGRITY: &str = "sha512-NXc0H8SWdpgwVJyacB/KpZEe2Ejxl296LOBrCK7z9uT6mgSip1nyNxU1g755n8h325//NVEUQcikT3xnZKiU7w==";

fn fixture(virtual_root: bool) -> Value {
    let old = format!("sha512-{}==", "A".repeat(86));
    let keep = format!("sha512-{}AA==", "B".repeat(84));
    let lock = format!(
        "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n{}\n  apps/api:\n    dependencies:\n      demo:\n        specifier: 1.0.0\n        version: 1.0.0\n\n  apps/web:\n    devDependencies:\n      demo:\n        specifier: 1.0.2\n        version: 1.0.2\n\npackages:\n\n  demo@1.0.0:\n    resolution: {{integrity: {old}}}\n\n  demo@1.0.2:\n    resolution: {{integrity: {keep}}}\n\nsnapshots:\n\n  demo@1.0.0: {{}}\n\n  demo@1.0.2: {{}}\n",
        if virtual_root { "" } else { "\n  .: {}\n" },
    );
    let mut files = json!({
        (ROSTER): "packages:\n  - apps/api\n  - apps/web\n",
        (LOCK): lock,
        (API): r#"{"name":"api","private":true,"version":"1.0.0","dependencies":{"demo":"1.0.0"}}"#,
        (WEB): r#"{"name":"web","private":true,"version":"1.0.0","devDependencies":{"demo":"1.0.2"}}"#,
    });
    if !virtual_root {
        files["package.json"] = r#"{"name":"root","private":true,"version":"1.0.0"}"#.into();
    }
    json!({
        "revision": "a".repeat(40),
        "files": files,
        "group": {"name":"trial","updates":[{"dep":{"manager":"npm","datasource":"npm",
            "file":API,"name":"demo","current":"1.0.0"},"next":"1.1.0"}]},
        "trusted":[{"manager":"npm","file":API,"package":"demo","version":"1.1.0",
            "resolved":"https://registry.npmjs.org/demo/-/demo-1.1.0.tgz","integrity":INTEGRITY}],
        "archives":[{"package":"demo","tgz_base64":ARCHIVE}],
    })
}

fn git(root: &Path, args: &[&str]) -> String {
    let result = Command::new("git")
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
    assert!(result.status.success());
    String::from_utf8(result.stdout).unwrap()
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn setup(root: &Path, virtual_root: bool, format: &str) -> Value {
    setup_request(root, fixture(virtual_root), format)
}

fn setup_request(root: &Path, mut input: Value, format: &str) -> Value {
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
    for (path, source) in input["files"].as_object().unwrap() {
        write(root, path, source.as_str().unwrap());
    }
    write(root, "README.md", "base\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    input["revision"] = git(root, &["rev-parse", "HEAD"]).trim().into();
    input
}

fn invoke(root: &Path, args: &[&str], input: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .env("PATH", std::env::var_os("PATH").unwrap())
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

fn cli(root: &Path, command: &str, input: &Value) -> Output {
    invoke(
        root,
        &[command, "trial", input["revision"].as_str().unwrap()],
        Some(input),
    )
}

fn unchanged(root: &Path, input: &Value) {
    let before = git(root, &["show-ref"]);
    let out = cli(root, "branch-pnpm-workspace", input);
    assert!(!out.status.success() && out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), before);
}

fn accepted(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn typed_held(root: &Path, args: &[&str], input: &Value, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = invoke(root, args, Some(input));
    assert_eq!(out.status.code(), Some(1), "{args:?}");
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

#[test]
fn local_workspace_branch_is_an_atomic_reviewed_patch_and_remote_stage_stays_held() {
    for format in ["sha1", "sha256"] {
        for virtual_root in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let input = setup(root, virtual_root, format);
            let verified = cli(root, "verify-pnpm-workspace", &input);
            assert!(verified.status.success() && verified.stderr.is_empty());
            let patch: Value = serde_json::from_slice(&verified.stdout).unwrap();
            assert_eq!(patch.as_object().unwrap().len(), 2);
            assert!(patch.get(WEB).is_none());
            write(root, "README.md", "staged\n");
            git(root, &["add", "README.md"]);
            write(root, "README.md", "working\n");
            write(root, ".npmrc", "untracked\n");
            let status = git(root, &["status", "--porcelain"]);
            let staged = git(root, &["show", ":README.md"]);
            let index = git(root, &["write-tree"]);
            let out = cli(root, "branch-pnpm-workspace", &input);
            assert!(out.status.success() && out.stderr.is_empty());
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report["created"], true);
            let base = input["revision"].as_str().unwrap();
            let commit = report["commit"].as_str().unwrap();
            assert_eq!(
                git(root, &["rev-parse", &format!("{commit}^")]).trim(),
                base
            );
            for (path, source) in patch.as_object().unwrap() {
                assert_eq!(git(root, &["show", &format!("{commit}:{path}")]), *source);
            }
            for path in [WEB, ROSTER, "README.md"] {
                assert_eq!(
                    git(root, &["show", &format!("{commit}:{path}")]),
                    git(root, &["show", &format!("{base}:{path}")])
                );
            }
            let changed = git(root, &["diff", "--name-only", base, commit]);
            assert_eq!(changed.lines().collect::<Vec<_>>(), [API, LOCK]);
            assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), base);
            assert_eq!(git(root, &["status", "--porcelain"]), status);
            assert_eq!(git(root, &["show", ":README.md"]), staged);
            assert_eq!(
                fs::read_to_string(root.join("README.md")).unwrap(),
                "working\n"
            );
            let retry = cli(root, "branch-pnpm-workspace", &input);
            let retry: Value = serde_json::from_slice(&retry.stdout).unwrap();
            assert_eq!(retry["created"], false);
            assert_eq!(retry["commit"], commit);
            let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
            let tree = tree.trim();
            let review = ["stage-check-pnpm-workspace", "trial", base, tree, commit];
            let recover = ["restore-pnpm-workspace", "trial", base, tree, commit];
            let observation = json!({"files":2,"tree":tree,"commit":commit,"revision":base,
                                   "reviewed_only":true,"remote_stage":false});
            let refs = git(root, &["show-ref"]);
            assert_eq!(accepted(invoke(root, &review, Some(&input))), observation);
            assert_eq!(git(root, &["show-ref"]), refs);
            typed_held(root, &recover, &input, RESTORE_HOLD);
            let stage = invoke(root, &["stage-check", base, tree, commit], None);
            assert!(!stage.status.success() && stage.stdout.is_empty());
            assert_eq!(
                accepted(invoke(root, &["withdraw-local", base, tree, commit], None)),
                json!({"restored":false,"commit":commit})
            );
            typed_held(root, &review, &input, STAGE_HOLD);
            let generic = invoke(root, &["restore-local", base, tree, commit], None);
            assert_eq!(generic.status.code(), Some(1));
            assert!(generic.stdout.is_empty());
            assert_eq!(generic.stderr, b"renovo: unsupported project layout\n");
            unchanged(root, &input);
            assert_eq!(
                accepted(invoke(root, &recover, Some(&input))),
                json!({"restored":true,"commit":commit})
            );
            assert_eq!(accepted(invoke(root, &review, Some(&input))), observation);
            typed_held(root, &recover, &input, RESTORE_HOLD);
            let repeat = accepted(cli(root, "branch-pnpm-workspace", &input));
            assert_eq!(repeat["created"], false);
            assert_eq!(repeat["commit"], commit);
            let stage = invoke(root, &["stage-check", base, tree, commit], None);
            assert_eq!(stage.status.code(), Some(1));
            assert!(stage.stdout.is_empty());
            assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), base);
            assert_eq!(git(root, &["status", "--porcelain"]), status);
            assert_eq!(git(root, &["write-tree"]), index);
        }
    }
}

#[test]
fn hidden_tracked_workspace_inputs_and_aliases_prevent_branch_creation() {
    for hidden in [
        "apps/idle/package.json",
        "apps/api/PACKAGE.JSON",
        "Apps/api/file.ts",
        "apps/web/pnpm-lock.yaml",
        "nested/pnpm-workspace.yaml",
        ".npmrc",
        "apps/api/.pnpmfile.cjs",
        "other/yarn.lock",
        "other/package-lock.json",
        "docs/資料.txt",
        "package.json", // virtual root omitted from the submitted snapshot
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut data = setup(root, true, "sha1");
        write(root, hidden, "{}");
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "hidden input"]);
        data["revision"] = git(root, &["rev-parse", "HEAD"]).trim().into();
        assert!(cli(root, "verify-pnpm-workspace", &data).status.success());
        unchanged(root, &data);
    }
}

#[test]
fn unchanged_member_and_marker_must_match_the_same_base() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let data = setup(root, false, "sha1");
    let mut stale = data.clone();
    stale["files"][WEB] = format!(" {}", data["files"][WEB].as_str().unwrap()).into();
    assert!(cli(root, "verify-pnpm-workspace", &stale).status.success());
    unchanged(root, &stale);
    stale = data.clone();
    stale["files"][ROSTER] = "packages: [apps/api, apps/web]\n".into();
    assert!(cli(root, "verify-pnpm-workspace", &stale).status.success());
    unchanged(root, &stale);
    write(root, "README.md", "main advanced\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "advance"]);
    unchanged(root, &data);
}

#[test]
fn typed_shared_workspace_requires_exact_complete_multi_importer_candidate() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut multi = fixture(true);
    let mut update = multi["group"]["updates"][0].clone();
    update["dep"]["file"] = WEB.into();
    update["dep"]["current"] = "1.0.2".into();
    multi["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .push(update);
    let mut receipt = multi["trusted"][0].clone();
    receipt["file"] = WEB.into();
    multi["trusted"].as_array_mut().unwrap().push(receipt);
    let mut data = setup_request(root, multi, "sha256");
    let base = data["revision"].as_str().unwrap().to_owned();
    let patch = accepted(cli(root, "verify-pnpm-workspace", &data));
    assert_eq!(patch.as_object().unwrap().len(), 3);
    for kind in [
        "partial",
        "marker",
        "stale",
        "mode",
        "wrong-path",
        "wrong-parent",
    ] {
        git(root, &["reset", "--hard", &base]);
        write(root, API, patch[API].as_str().unwrap());
        write(root, LOCK, patch[LOCK].as_str().unwrap());
        if !matches!(kind, "partial" | "wrong-path") {
            let contents = patch[WEB].as_str().unwrap();
            if kind == "stale" {
                write(root, WEB, &format!("{contents} "));
            } else {
                write(root, WEB, contents);
            }
        }
        if kind == "wrong-path" {
            write(
                root,
                "apps/other/package.json",
                patch[WEB].as_str().unwrap(),
            );
        }
        if kind == "marker" {
            write(root, ROSTER, "packages: [apps/api, apps/web]\n");
        }
        git(root, &["add", "."]);
        if kind == "mode" {
            git(root, &["update-index", "--chmod=+x", API]);
        }
        let tree = git(root, &["write-tree"]).trim().to_owned();
        let commit = if kind == "wrong-parent" {
            git(root, &["commit-tree", &tree, "-m", "other parent"])
        } else {
            git(
                root,
                &["commit-tree", &tree, "-p", &base, "-m", "candidate fixture"],
            )
        }
        .trim()
        .to_owned();
        let live = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &live, &commit]);
        typed_held(
            root,
            &["stage-check-pnpm-workspace", "trial", &base, &tree, &commit],
            &data,
            STAGE_HOLD,
        );
        git(root, &["update-ref", "-d", &live, &commit]);
        git(root, &["update-ref", &recovery, &commit]);
        typed_held(
            root,
            &["restore-pnpm-workspace", "trial", &base, &tree, &commit],
            &data,
            RESTORE_HOLD,
        );
        git(root, &["update-ref", "-d", &recovery, &commit]);
    }
    git(root, &["reset", "--hard", &base]);
    let first = accepted(cli(root, "branch-pnpm-workspace", &data));
    let commit = first["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")])
        .trim()
        .to_owned();
    let review = ["stage-check-pnpm-workspace", "trial", &base, &tree, commit];
    let recover = ["restore-pnpm-workspace", "trial", &base, &tree, commit];
    let observed = json!({"files":3,"tree":tree,"commit":commit,"revision":base,
                       "reviewed_only":true,"remote_stage":false});
    assert_eq!(accepted(invoke(root, &review, Some(&data))), observed);
    let changed = git(root, &["diff", "--name-only", &base, commit]);
    assert_eq!(changed.lines().collect::<Vec<_>>(), [API, WEB, LOCK]);
    let mut stale = data.clone();
    stale["files"][ROSTER] = "packages: [apps/api, apps/web]\n".into();
    accepted(cli(root, "verify-pnpm-workspace", &stale));
    typed_held(root, &review, &stale, STAGE_HOLD);
    for (pointer, bad) in [
        ("/group/updates/1/dep/current", json!("1.0.0")),
        ("/trusted/1/integrity", json!("sha512:invalid")),
        ("/archives/0/tgz_base64", json!("UEsDBA==")),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut invalid = data.clone();
        *invalid.pointer_mut(pointer).unwrap() = bad;
        typed_held(root, &review, &invalid, BAD);
        typed_held(root, &recover, &invalid, BAD);
    }
    let live = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    let alias = "refs/heads/fixture-pnpm-workspace";
    git(root, &["update-ref", alias, commit]);
    git(root, &["update-ref", "-d", &live, commit]);
    git(root, &["symbolic-ref", &live, alias]);
    typed_held(root, &review, &data, STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &live]);
    git(root, &["update-ref", &live, commit]);
    git(
        root,
        &["symbolic-ref", &recovery, "refs/heads/absent-workspace"],
    );
    typed_held(root, &review, &data, STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &recovery]);
    accepted(invoke(
        root,
        &["withdraw-local", &base, &tree, commit],
        None,
    ));
    typed_held(root, &recover, &stale, RESTORE_HOLD);
    accepted(invoke(root, &recover, Some(&data)));
    assert_eq!(accepted(invoke(root, &review, Some(&data))), observed);
    assert_eq!(
        invoke(root, &["stage-check", &base, &tree, commit], None)
            .status
            .code(),
        Some(1)
    );
    accepted(invoke(
        root,
        &["withdraw-local", &base, &tree, commit],
        None,
    ));
    write(root, ".npmrc", "unreported tracked config\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "new head"]);
    typed_held(root, &review, &data, STAGE_HOLD);
    typed_held(root, &recover, &data, RESTORE_HOLD);
    let newer = git(root, &["rev-parse", "HEAD"]).trim().to_owned();
    data["revision"] = newer.clone().into();
    accepted(cli(root, "verify-pnpm-workspace", &data));
    for (path, contents) in patch.as_object().unwrap() {
        write(root, path, contents.as_str().unwrap());
    }
    git(root, &["add", "."]);
    let tree = git(root, &["write-tree"]).trim().to_owned();
    let commit = git(
        root,
        &[
            "commit-tree",
            &tree,
            "-p",
            &newer,
            "-m",
            "omitted workspace input",
        ],
    )
    .trim()
    .to_owned();
    let live = format!("refs/heads/renovo/{newer}/{tree}");
    let recovery = format!("refs/renovo/recovery/{newer}/{tree}");
    git(root, &["update-ref", &live, &commit]);
    typed_held(
        root,
        &[
            "stage-check-pnpm-workspace",
            "trial",
            &newer,
            &tree,
            &commit,
        ],
        &data,
        STAGE_HOLD,
    );
    git(root, &["update-ref", "-d", &live, &commit]);
    git(root, &["update-ref", &recovery, &commit]);
    typed_held(
        root,
        &["restore-pnpm-workspace", "trial", &newer, &tree, &commit],
        &data,
        RESTORE_HOLD,
    );
}

#[cfg(unix)]
#[test]
fn tracked_symbolic_link_is_not_a_reviewed_workspace_blob() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut data = setup(root, false, "sha1");
    std::os::unix::fs::symlink("apps/api/package.json", root.join("alias")).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "link"]);
    data["revision"] = git(root, &["rev-parse", "HEAD"]).trim().into();
    unchanged(root, &data);
}

/// Separate ordinary synthetic source variation. Existing fixed SDK
/// comparisons are independent; this test does not assert an actual pnpm
/// runtime capture. Two selected exact owners (root/member) move into the
/// already present target used by an untouched optional member.
fn root_member_optional_cohort(root_optional: bool) -> (Value, Value) {
    let root_section = if root_optional {
        "optionalDependencies"
    } else {
        "dependencies"
    };
    let root_manifest = |version: &str| {
        format!(
            r#"{{"name":"root","private":true,"version":"1.0.0","{root_section}":{{"demo":"{version}"}}}}"#
        )
    };
    let api_manifest = |version: &str| {
        format!(
            r#"{{"name":"api","private":true,"version":"1.0.0","optionalDependencies":{{"demo":"{version}"}}}}"#
        )
    };
    let retained = r#"{"name":"web","private":true,"version":"1.0.0","optionalDependencies":{"demo":"1.1.0"}}"#;
    let old_integrity = format!("sha512-{}==", "A".repeat(86));
    let importer = |dir: &str, section: &str, version: &str| {
        format!(
            "\n  {dir}:\n    {section}:\n      demo:\n        specifier: {version}\n        version: {version}\n"
        )
    };
    let make_lock = |version: &str, old_present: bool| {
        let mut lock = String::from(
            "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n",
        );
        lock.push_str(&importer(".", root_section, version));
        lock.push_str(&importer("apps/api", "optionalDependencies", version));
        lock.push_str(&importer("apps/web", "optionalDependencies", "1.1.0"));
        lock.push_str("\npackages:\n");
        if old_present {
            lock.push_str(&format!(
                "\n  demo@1.0.0:\n    resolution: {{integrity: {old_integrity}}}\n"
            ));
        }
        lock.push_str(&format!(
            "\n  demo@1.1.0:\n    resolution: {{integrity: {INTEGRITY}}}\n"
        ));
        lock.push_str("\nsnapshots:\n");
        if old_present {
            lock.push_str(if root_optional {
                "\n  demo@1.0.0:\n    optional: true\n"
            } else {
                "\n  demo@1.0.0: {}\n"
            });
        }
        lock.push_str(if old_present || root_optional {
            "\n  demo@1.1.0:\n    optional: true\n"
        } else {
            "\n  demo@1.1.0: {}\n"
        });
        lock
    };
    let files = json!({
        (ROSTER):"packages:\n  - apps/api\n  - apps/web\n",
        (LOCK):make_lock("1.0.0",true),
        "package.json":root_manifest("1.0.0"),
        (API):api_manifest("1.0.0"),
        (WEB):retained
    });
    let selected = ["package.json", API];
    let updates:Vec<_>=selected.iter().map(|file|json!({"dep":{"manager":"npm","datasource":"npm","file":file,"name":"demo","current":"1.0.0"},"next":"1.1.0"})).collect();
    let trusted:Vec<_>=selected.iter().map(|file|json!({"manager":"npm","file":file,"package":"demo","version":"1.1.0","resolved":"https://registry.npmjs.org/demo/-/demo-1.1.0.tgz","integrity":INTEGRITY})).collect();
    let request = json!({"revision":"a".repeat(40),"files":files,"group":{"name":"trial","updates":updates},
        "trusted":trusted,"archives":[{"package":"demo","tgz_base64":ARCHIVE}]});
    let expected = json!({"package.json":root_manifest("1.1.0"),(API):api_manifest("1.1.0"),(LOCK):make_lock("1.1.0",false)});
    (request, expected)
}

#[test]
fn ordinary_root_member_optional_cohort_merges_into_retained_target_lifecycle() {
    for format in ["sha1", "sha256"] {
        for root_optional in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            let (request, expected) = root_member_optional_cohort(root_optional);
            let data = setup_request(root, request, format);
            let base = data["revision"].as_str().unwrap();
            let original_refs = git(root, &["show-ref"]);
            assert_eq!(
                accepted(cli(root, "verify-pnpm-workspace", &data)),
                expected
            );
            assert_eq!(git(root, &["show-ref"]), original_refs);
            // Ordinary unrelated local work persists through a separate candidate.
            write(root, "README.md", "staged source notes\n");
            git(root, &["add", "README.md"]);
            write(root, "README.md", "working source notes\n");
            let status = git(root, &["status", "--porcelain"]);
            let index = git(root, &["write-tree"]);
            let created = accepted(cli(root, "branch-pnpm-workspace", &data));
            assert_eq!(created["created"], true);
            let commit = created["commit"].as_str().unwrap();
            let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")])
                .trim()
                .to_owned();
            for (path, body) in expected.as_object().unwrap() {
                assert_eq!(
                    git(root, &["show", &format!("{commit}:{path}")]),
                    body.as_str().unwrap()
                );
            }
            for path in [WEB, ROSTER, "README.md"] {
                assert_eq!(
                    git(root, &["show", &format!("{commit}:{path}")]),
                    git(root, &["show", &format!("{base}:{path}")])
                );
            }
            assert_eq!(
                git(root, &["diff", "--name-only", base, commit]),
                "apps/api/package.json\npackage.json\npnpm-lock.yaml\n"
            );
            assert_eq!(
                git(root, &["show", "-s", "--format=%P", commit]).trim(),
                base
            );
            let patch_lock = expected[LOCK].as_str().unwrap();
            assert_eq!(patch_lock.contains("optional: true"), root_optional);
            assert_eq!(patch_lock.matches("demo@1.1.0:").count(), 2);
            let retry = accepted(cli(root, "branch-pnpm-workspace", &data));
            assert_eq!(retry["created"], false);
            assert_eq!(retry["commit"], commit);
            let stage = ["stage-check-pnpm-workspace", "trial", base, &tree, commit];
            let restore = ["restore-pnpm-workspace", "trial", base, &tree, commit];
            let observation = json!({"files":3,"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false});
            assert_eq!(accepted(invoke(root, &stage, Some(&data))), observation);
            assert_eq!(
                accepted(invoke(root, &["withdraw-local", base, &tree, commit], None))["restored"],
                false
            );
            assert_eq!(
                accepted(invoke(root, &restore, Some(&data))),
                json!({"restored":true,"commit":commit})
            );
            assert_eq!(accepted(invoke(root, &stage, Some(&data))), observation);
            assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), base);
            assert_eq!(git(root, &["status", "--porcelain"]), status);
            assert_eq!(git(root, &["write-tree"]), index);
            assert_eq!(
                fs::read_to_string(root.join("README.md")).unwrap(),
                "working source notes\n"
            );
        }
    }
}
