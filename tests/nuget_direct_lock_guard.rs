//! A reserved NuGet lock basename cannot be edited by a custom manager
//! instead of a separately reviewed manifest and complete checksum proposal.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const HOLD: &[u8] = b"renovo: NuGet lock verification required\n";
const LOCK: &str = "{\"version\":1,\"dependencies\":{\"net10.0\":{\"Demo.Leaf\":{\"type\":\"Direct\",\"requested\":\"[1.0.0, )\",\"resolved\":\"1.0.0\",\"contentHash\":\"fixture\"}}}}\n";
const PROJECT: &str = r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><TargetFramework>net10.0</TargetFramework></PropertyGroup>
  <ItemGroup><PackageReference Include="Demo.Leaf" Version="1.0.0" /></ItemGroup>
</Project>
"#;

fn snapshot(path: &str) -> Value {
    let config = json!({
        "customManagers":[{
            "customType":"regex",
            "managerFilePatterns":["/\\.json$/i"],
            "matchStrings":["\"resolved\"\\s*:\\s*\"(?<currentValue>[0-9.]+)\""],
            "depNameTemplate":"Demo.Leaf",
            "datasourceTemplate":"nuget",
            "versioningTemplate":"semver"
        }],
        "packageRules":[{"matchManagers":["custom.regex"],"groupName":"lock-only"}]
    });
    json!({"files":{(path):LOCK},"config":config.to_string(),
           "releases":{"nuget:Demo.Leaf":["1.1.0"]}})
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

fn prior_candidate(root: &Path, path: &str, changed: &str, base: &str, restore_diagnostic: &[u8]) {
    fs::write(root.join(path), changed).unwrap();
    git(root, &["add", path]);
    let tree = git(root, &["write-tree"]);
    let commit = git(
        root,
        &["commit-tree", &tree, "-p", base, "-m", "unreviewed"],
    );
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    git(root, &["update-ref", &branch, &commit]);
    held(
        invoke(root, &["stage-check", base, &tree, &commit], None),
        b"renovo: remote state differs from approval\n",
    );
    assert!(
        invoke(root, &["withdraw-local", base, &tree, &commit], None)
            .status
            .success()
    );
    held(
        invoke(root, &["restore-local", base, &tree, &commit], None),
        restore_diagnostic,
    );
    assert_eq!(git(root, &["rev-parse", &recovery]), commit);
    assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
}

#[test]
fn direct_lock_observation_does_not_authorize_a_custom_manifest_only_change() {
    for (format, path) in [
        ("sha1", "packages.lock.json"),
        ("sha256", "src/PACKAGES.App.File.LOCK.JSON"),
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
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), LOCK).unwrap();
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
        assert_eq!(fs::read_to_string(root.join(path)).unwrap(), LOCK);
        assert!(git(root, &["status", "--porcelain"]).is_empty());
        prior_candidate(
            root,
            path,
            &LOCK.replace("resolved\":\"1.0.0", "resolved\":\"1.1.0"),
            &base,
            HOLD,
        );
    }
}

#[test]
fn a_shared_manifest_does_not_hide_a_later_direct_standard_lock_edit() {
    use renovo::{Dependency, Group, Update};
    let group = Group {
        name: "mixed".to_owned(),
        updates: ["Directory.Packages.props", "src/packages.App.lock.json"]
            .into_iter()
            .map(|file| Update {
                dep: Dependency {
                    current: "1.0.0".into(),
                    datasource: "nuget".into(),
                    file: file.into(),
                    manager: "custom.regex".into(),
                    name: "Demo.Leaf".into(),
                },
                next: "1.1.0".into(),
            })
            .collect(),
    };
    let files = std::collections::BTreeMap::from([
        ("Directory.Packages.props".to_owned(), "1.0.0".to_owned()),
        ("src/packages.App.lock.json".to_owned(), LOCK.to_owned()),
    ]);
    assert_eq!(
        renovo::publish::reconstruct(&group, &files).unwrap_err(),
        "NuGet lock verification required"
    );
}

#[test]
fn restoring_a_stale_nuget_manifest_candidate_rechecks_the_approved_lock_tree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    fs::write(root.join("App.csproj"), PROJECT).unwrap();
    fs::write(root.join("packages.lock.json"), LOCK).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    fs::remove_file(root.join("packages.lock.json")).unwrap();
    prior_candidate(
        root,
        "App.csproj",
        &PROJECT.replace("1.0.0", "1.1.0"),
        &base,
        b"renovo: unsupported project layout\n",
    );
}

#[test]
fn direct_custom_lock_suffix_cannot_bypass_the_reviewed_path_with_a_hidden_owner() {
    for (format, path) in [
        ("sha1", "locks/App.lock.json"),
        ("sha256", "locks/CUSTOM.LOCK.JSON"),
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
        let source = PROJECT.replace("</PropertyGroup>", &format!(
            "<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile><NuGetLockFilePath>{path}</NuGetLockFilePath></PropertyGroup>"
        ));
        fs::write(root.join("App.csproj"), source).unwrap();
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), LOCK).unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "custom owner"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        let hidden = snapshot(path);
        let observation = invoke(root, &["extract"], Some(&hidden));
        assert!(observation.status.success() && observation.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&observation.stdout)
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        held(invoke(root, &["plan"], Some(&hidden)), HOLD);
        held(invoke(root, &["patch", "lock-only"], Some(&hidden)), HOLD);
        held(
            invoke(root, &["branch", "lock-only", &base], Some(&hidden)),
            HOLD,
        );
        prior_candidate(
            root,
            path,
            &LOCK.replace("resolved\":\"1.0.0", "resolved\":\"1.1.0"),
            &base,
            HOLD,
        );
    }
}

#[test]
fn an_unrelated_json_custom_edit_and_unrelated_suffix_do_not_claim_a_manifest_owner() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    fs::write(root.join("catalog.json"), LOCK).unwrap();
    fs::write(root.join("App.csproj"), PROJECT).unwrap();
    fs::write(root.join("unrelated.lock.json"), LOCK).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "unrelated fixtures"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    let json = snapshot("catalog.json");
    for args in [
        vec!["plan"],
        vec!["patch", "lock-only"],
        vec!["branch", "lock-only", &base],
    ] {
        let result = invoke(root, &args, Some(&json));
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{args:?}"
        );
    }
    let manifest = json!({"files":{"App.csproj":PROJECT,"unrelated.lock.json":LOCK},"config":"{groupName:'weekly'}",
        "releases":{"nuget:Demo.Leaf":["1.1.0"]}});
    let branch = invoke(root, &["branch", "weekly", &base], Some(&manifest));
    assert!(branch.status.success() && branch.stderr.is_empty());
    let report: Value = serde_json::from_slice(&branch.stdout).unwrap();
    let commit = report["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    assert!(
        invoke(root, &["stage-check", &base, &tree, commit], None)
            .status
            .success()
    );
}
