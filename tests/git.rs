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
