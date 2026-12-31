//! Custom-manager and staged direct provider-lock edits cannot stand in
//! for explicit independent lock verification.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const HOLD: &[u8] = b"renovo: Terraform provider lock verification required\n";
const LOCK: &str = "provider \"registry.terraform.io/fixture/alpha\" {\n  version = \"1.0.0\"\n}\n";

fn snapshot(path: &str) -> Value {
    let config = json!({
        "customManagers":[{
            "customType":"regex",
            "managerFilePatterns":["/\\.terraform\\.lock\\.hcl$/i"],
            "matchStrings":["version\\s*=\\s*\"(?<currentValue>[0-9.]+)\""],
            "depNameTemplate":"fixture/alpha",
            "datasourceTemplate":"github-tags",
            "versioningTemplate":"semver"
        }],
        "packageRules":[{"matchManagers":["custom.regex"],"groupName":"lock-only"}]
    });
    json!({"files":{(path):LOCK},"config":config.to_string(),
           "releases":{"github-tags:fixture/alpha":["1.1.0"]}})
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

fn held(result: Output, diagnostic: &[u8]) {
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert_eq!(result.stderr, diagnostic);
}

#[test]
fn direct_lock_observation_does_not_authorize_an_ordinary_plan_patch_or_branch() {
    for (format, path) in [
        ("sha1", ".terraform.lock.hcl"),
        ("sha256", "nested/.TERRAFORM.LOCK.HCL"),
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
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, LOCK).unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "base"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        let input = snapshot(path);
        let observed = invoke(root, &["extract"], Some(&input));
        assert!(observed.status.success() && observed.stderr.is_empty());
        let rows: Value = serde_json::from_slice(&observed.stdout).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 1);
        held(invoke(root, &["plan"], Some(&input)), HOLD);
        held(invoke(root, &["patch", "lock-only"], Some(&input)), HOLD);
        held(
            invoke(root, &["branch", "lock-only", &base], Some(&input)),
            HOLD,
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), LOCK);
        assert!(git(root, &["status", "--porcelain"]).is_empty());
        assert!(git(root, &["for-each-ref", "refs/heads/renovo"]).is_empty());

        fs::write(&file, LOCK.replace("1.0.0", "1.1.0")).unwrap();
        git(root, &["add", path]);
        let tree = git(root, &["write-tree"]);
        let commit = git(
            root,
            &["commit-tree", &tree, "-p", &base, "-m", "unreviewed"],
        );
        let branch = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &branch, &commit]);
        held(
            invoke(root, &["stage-check", &base, &tree, &commit], None),
            b"renovo: remote state differs from approval\n",
        );
        assert!(
            invoke(root, &["withdraw-local", &base, &tree, &commit], None)
                .status
                .success()
        );
        held(
            invoke(root, &["restore-local", &base, &tree, &commit], None),
            HOLD,
        );
        assert_eq!(git(root, &["rev-parse", &recovery]), commit);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
    }
}
