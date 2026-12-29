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
            .args(["branch-locked", "weekly", &base])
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
    Ok(())
}
