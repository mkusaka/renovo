use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()?;
    assert!(
        output.status.success(),
        "fixture Git command failed: {args:?}"
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
fn branch(dir: &Path, base: &str, snapshot: &Value) -> Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .args(["branch", "weekly", base])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    cmd.stdin
        .take()
        .ok_or("missing pipe")?
        .write_all(&serde_json::to_vec(snapshot)?)?;
    Ok(cmd.wait_with_output()?)
}
#[test]
fn create_only_retry_preserves_worktree_and_index() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let mut input: Value = serde_json::from_str(include_str!("../fixtures/mixed.json"))?;
    for (path, data) in input["files"].as_object().ok_or("files")? {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().ok_or("directory")?)?;
        fs::write(target, data.as_str().ok_or("text")?)?;
    }
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "base"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    fs::write(dir.join("web/package.json"), "staged")?;
    git(dir, &["add", "web/package.json"])?;
    fs::write(dir.join("web/package.json"), "unstaged")?;
    let captured = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .args(["snapshot", "web/package.json", "api/Gemfile"])
        .output()?;
    assert!(captured.status.success());
    let snapshot: Value = serde_json::from_slice(&captured.stdout)?;
    assert_eq!(snapshot["files"], input["files"]);
    assert_eq!(snapshot["revision"], base);
    let first = branch(dir, &base, &input)?;
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let report: Value = serde_json::from_slice(&first.stdout)?;
    assert_eq!(report["created"], true);
    let commit = report["commit"].as_str().ok_or("commit")?;
    let tree = git(dir, &["rev-parse", &format!("{commit}^{{tree}}")])?;
    let check = |tree_id: &str| {
        Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir)
            .args(["stage-check", &base, tree_id, commit])
            .output()
    };
    let inspected = check(&tree)?;
    assert!(inspected.status.success());
    let metadata: Value = serde_json::from_slice(&inspected.stdout)?;
    assert_eq!(metadata["files"], 2);
    assert_eq!(metadata["tree"], tree);
    assert_eq!(metadata.as_object().unwrap().len(), 4);
    assert!(!check(&base)?.status.success());
    assert!(!check("--help")?.status.success());
    assert_eq!(
        git(dir, &["show", &format!("{commit}:api/Gemfile")])?,
        "gem 'sample', '2.1.0'"
    );
    assert_eq!(git(dir, &["show", ":web/package.json"])?, "staged");
    assert_eq!(
        fs::read_to_string(dir.join("web/package.json"))?,
        "unstaged"
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
    let second: Value = serde_json::from_slice(&branch(dir, &base, &input)?.stdout)?;
    assert_eq!(second["created"], false);
    assert_eq!(second["commit"], commit);
    assert!(!branch(dir, commit, &input)?.status.success());
    input["files"]["api/Gemfile"] = Value::String("gem 'sample', '2.0.1'".into());
    assert!(!branch(dir, &base, &input)?.status.success());
    Ok(())
}

#[test]
fn checked_manifest_and_lock_are_one_transaction() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let manifest = r#"{"dependencies":{"demo":"1.0.0"}}"#;
    let integrity = format!("sha512-{}==", "A".repeat(86));
    let lock = |v: &str| {
        serde_json::json!({"lockfileVersion":3,"packages":{
        "":{"dependencies":{"demo":v}},
        "node_modules/demo":{"version":v,"resolved":format!("https://example.invalid/demo-{v}.tgz"),"integrity":integrity}
    }}).to_string()
    };
    fs::write(dir.join("package.json"), manifest)?;
    fs::write(dir.join("package-lock.json"), lock("1.0.0"))?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "base"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let mut request = serde_json::json!({
        "snapshot":{"revision":base,"config":"{packageRules:[{matchManagers:['npm'],groupName:'weekly'}]}",
            "files":{"package.json":manifest,"package-lock.json":lock("1.0.0")},
            "releases":{"npm:demo":["1.0.1"]}},
        "trusted":[{"manager":"npm","file":"package.json","package":"demo","version":"1.0.1",
            "resolved":"https://example.invalid/demo-1.0.1.tgz","integrity":integrity}],
        "candidates":{"package-lock.json":lock("1.0.2")}
    });
    let run = |input: &Value| -> Result<Output> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir)
            .args([
                if input.get("candidates").is_some() {
                    "branch-locked"
                } else {
                    "branch-npm"
                },
                "weekly",
                &base,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        cmd.stdin
            .take()
            .ok_or("pipe")?
            .write_all(&serde_json::to_vec(input)?)?;
        Ok(cmd.wait_with_output()?)
    };
    assert!(!run(&request)?.status.success());
    assert!(git(dir, &["branch", "--list", "renovo/*"])?.is_empty());
    request["candidates"]["package-lock.json"] = lock("1.0.1").into();
    let output = run(&request)?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout)?;
    let id = report["commit"].as_str().ok_or("commit")?;
    assert_eq!(
        git(dir, &["show", &format!("{id}:package-lock.json")])?,
        lock("1.0.1")
    );
    assert_eq!(
        git(dir, &["show", &format!("{id}:package.json")])?,
        manifest.replace("1.0.0", "1.0.1")
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
    request.as_object_mut().unwrap().remove("candidates");
    let generated = run(&request)?;
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    let replay: Value = serde_json::from_slice(&generated.stdout)?;
    assert_eq!(replay["commit"], id);
    assert_eq!(replay["created"], false);
    request["trusted"][0]["version"] = "1.0.2".into();
    assert!(!run(&request)?.status.success());
    Ok(())
}

fn cargo_snapshot(dir: &Path) -> Result<Value> {
    git(dir, &["init", "-q", "-b", "main"])?;
    let manifest = "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ndemo = \"=1.0.0\"\n";
    let lock = format!(
        r#"# This file is automatically @generated by Cargo.
# It is not intended for manual editing.
version = 4

[[package]]
name = "demo"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "{}"

[[package]]
name = "probe"
version = "0.1.0"
dependencies = [
 "demo",
]
"#,
        "a".repeat(64)
    );
    fs::write(dir.join("Cargo.toml"), manifest)?;
    fs::write(dir.join("Cargo.lock"), &lock)?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "base"])?;
    Ok(serde_json::json!({
        "snapshot":{"revision":git(dir,&["rev-parse","HEAD"])?,
            "config":"{packageRules:[{matchManagers:['cargo'],groupName:'weekly'}]}",
            "files":{"Cargo.toml":manifest,"Cargo.lock":lock},"releases":{"crate:demo":["1.1.0"]}},
        "trusted":[{"manager":"cargo","file":"Cargo.toml","package":"demo","version":"1.1.0","checksum":format!("{:064}",1)}],
        "runtime":{"schema":1,"capacity_mib":512,"workers":1,"managers":{"cargo":{
            "image":"invalid","timeout_secs":60,"memory_mib":512}}}
    }))
}
fn resolve(dir: &Path, request: &Value) -> Result<Output> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .args([
            "resolve-locked",
            "weekly",
            request["snapshot"]["revision"].as_str().ok_or("revision")?,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    cmd.stdin
        .take()
        .ok_or("pipe")?
        .write_all(&serde_json::to_vec(request)?)?;
    Ok(cmd.wait_with_output()?)
}
#[test]
fn resolution_rechecks_base_blobs_and_refuses_mixed_sources() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut request = cargo_snapshot(dir)?;
    let rejected = resolve(dir, &request)?;
    assert!(!rejected.status.success());
    assert!(String::from_utf8(rejected.stderr)?.contains("artifact batch failed"));
    request["snapshot"]["files"]["Cargo.lock"] = "changed".into();
    let stale = resolve(dir, &request)?;
    assert!(!stale.status.success());
    assert!(String::from_utf8(stale.stderr)?.contains("stale resolver input"));
    request["candidates"] = serde_json::json!({});
    let mixed = resolve(dir, &request)?;
    assert!(!mixed.status.success());
    assert!(String::from_utf8(mixed.stderr)?.contains("invalid artifact source"));
    assert!(git(dir, &["branch", "--list", "renovo/*"])?.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires the provisioned offline Cargo image and rootless Podman"]
fn resolve_cargo_into_a_checked_branch() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut request = cargo_snapshot(dir)?;
    request["runtime"]["managers"]["cargo"]["image"] = std::env::var("RENOVO_CARGO_IMAGE")?.into();
    let first = resolve(dir, &request)?;
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let report: Value = serde_json::from_slice(&first.stdout)?;
    let id = report["commit"].as_str().ok_or("commit")?;
    assert_eq!(
        git(dir, &["rev-parse", "HEAD"])?,
        request["snapshot"]["revision"]
    );
    assert!(git(dir, &["show", &format!("{id}:Cargo.toml")])?.contains("=1.1.0"));
    assert!(git(dir, &["show", &format!("{id}:Cargo.lock")])?.contains(&format!("{:064}", 1)));
    let replay = resolve(dir, &request)?;
    assert!(replay.status.success());
    let repeated: Value = serde_json::from_slice(&replay.stdout)?;
    assert_eq!(repeated["commit"], id);
    assert_eq!(repeated["created"], false);
    Ok(())
}
