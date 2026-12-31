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
    let mut input = fixture(virtual_root);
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
            let staged = invoke(root, &["stage-check", base, tree.trim(), commit], None);
            assert!(!staged.status.success() && staged.stdout.is_empty());
            assert_eq!(git(root, &["rev-parse", "HEAD"]).trim(), base);
            assert_eq!(git(root, &["status", "--porcelain"]), status);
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
