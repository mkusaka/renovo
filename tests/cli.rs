//! Drive the public stdin/stdout boundary without writing any snapshots to disk.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};

const MIXED: &[u8] = include_bytes!("../fixtures/mixed.json");
const CANARY: &str = "synthetic-private-marker";

fn plan(input: &[u8]) -> std::io::Result<Output> {
    invoke(&["plan"], input)
}

fn invoke(args: &[&str], input: &[u8]) -> std::io::Result<Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("no stdin pipe"))?;
    stdin.write_all(input)?;
    drop(stdin);
    child.wait_with_output()
}

fn reject(input: &[u8]) -> std::io::Result<()> {
    let out = plan(input)?;
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(message.starts_with("renovo: "));
    assert!(!message.contains(CANARY));
    Ok(())
}

#[test]
fn mixed_snapshot_is_deterministic() -> Result<(), Box<dyn std::error::Error>> {
    let first = plan(MIXED)?;
    let second = plan(MIXED)?;
    assert!(first.status.success() && second.status.success());
    assert!(first.stderr.is_empty() && second.stderr.is_empty());
    assert_eq!(first.stdout, second.stdout);
    let report: Value = serde_json::from_slice(&first.stdout)?;
    assert_eq!(report["schema"], 1);
    assert_eq!(report["warnings"], json!([]));
    assert_eq!(report["dependencies"], 2);
    let groups = report["groups"].as_array().ok_or("missing groups")?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["name"], "weekly");
    assert_eq!(
        groups[0]["checked_files"],
        json!(["api/Gemfile", "web/package.json"])
    );
    assert_eq!(groups[0]["jobs"].as_array().ok_or("missing jobs")?.len(), 2);
    Ok(())
}

#[test]
fn reject_unsafe_paths_before_extraction() -> std::io::Result<()> {
    for path in [
        "/package.json",
        "a/../package.json",
        "./package.json",
        ".git/config",
        "sub/.git/config",
        "a//package.json",
        "a\\package.json",
        "X:/package.json",
        "a\nfile",
    ] {
        let input = json!({"files":{(path):"{}"}, "config":"{}", "releases":{}});
        reject(&serde_json::to_vec(&input)?)?;
    }
    Ok(())
}

#[test]
fn errors_do_not_echo_untrusted_input() -> std::io::Result<()> {
    reject(CANARY.as_bytes())?;
    for input in [
        json!({"files":{}, "config":"{}", "releases":{}, "unknown":CANARY}),
        json!({"files":{}, "config":format!("{{invalid:'{CANARY}'}}"), "releases":{}}),
        json!({"files":{"package.json":CANARY}, "config":"{}", "releases":{}}),
    ] {
        reject(&serde_json::to_vec(&input)?)?;
    }
    Ok(())
}

#[test]
fn report_does_not_emit_manifest_contents() -> std::io::Result<()> {
    let mut input: Value = serde_json::from_slice(MIXED)?;
    input["files"]["web/package.json"] =
        json!({"description":CANARY, "dependencies":{"example":"1.0.0"}})
            .to_string()
            .into();
    let out = plan(&serde_json::to_vec(&input)?)?;
    assert!(out.status.success());
    assert!(!String::from_utf8_lossy(&out.stdout).contains(CANARY));
    assert!(out.stderr.is_empty());
    Ok(())
}

#[test]
fn operator_commands_use_separate_inputs() -> Result<(), Box<dyn std::error::Error>> {
    let migrated = invoke(&["migrate"], br#"{baseBranches:['main']}"#)?;
    assert!(migrated.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&migrated.stdout)?,
        json!({"baseBranchPatterns":["main"]})
    );
    let versions = invoke(&["releases", "npm"], br#"{"versions":{"1.2.0":{}}}"#)?;
    assert_eq!(
        serde_json::from_slice::<Value>(&versions.stdout)?,
        json!(["1.2.0"])
    );
    let state = invoke(
        &["reconcile"],
        br#"{"desired":[],"open":[],"complete":true}"#,
    )?;
    assert_eq!(serde_json::from_slice::<Value>(&state.stdout)?, json!([]));
    for command in [&["migrate"][..], &["reconcile"], &["releases", "npm"]] {
        let err = invoke(command, CANARY.as_bytes())?;
        assert!(!err.status.success());
        assert!(!String::from_utf8_lossy(&err.stderr).contains(CANARY));
    }
    Ok(())
}

#[test]
fn read_only_scm_envelopes_are_private_and_separate_from_plans() -> std::io::Result<()> {
    // Intentionally omit all repository identifiers. Neither request can open a transport.
    let invalid = serde_json::to_vec(&json!({"bearer":CANARY,"repository":"example/project"}))?;
    for (name, message) in [
        ("gitlab-status", "GitLab inspection failed"),
        ("github-scm", "GitHub snapshot failed"),
    ] {
        for data in [invalid.as_slice(), MIXED] {
            let out = invoke(&[name], data)?;
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            assert_eq!(
                String::from_utf8_lossy(&out.stderr).trim(),
                format!("renovo: {message}")
            );
        }
    }
    Ok(())
}

#[test]
fn offline_github_replay_checks_the_approved_target() -> Result<(), Box<dyn std::error::Error>> {
    let mut input: Value = serde_json::from_str(include_str!("../fixtures/github-replay.json"))?;
    for expected in ["unchanged", "hold_incomplete"] {
        let output = invoke(&["scm"], &serde_json::to_vec(&input)?)?;
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let rows: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(rows[0]["action"], expected);
        input["github_base"]["branch"]["commit"]["sha"] = json!("f".repeat(40));
    }
    Ok(())
}

#[test]
fn offline_gitlab_replay_checks_branch_and_diff_separately()
-> Result<(), Box<dyn std::error::Error>> {
    let snapshot: Value = serde_json::from_str(include_str!("../fixtures/gitlab-replay.json"))?;
    for (path, expected) in [
        (None, "unchanged"),
        (Some("/gitlab_base/branch/commit/id"), "hold_incomplete"),
        (Some("/pages/0/0/diff_refs/start_sha"), "hold_incomplete"),
    ] {
        let mut input = snapshot.clone();
        if let Some(path) = path {
            *input.pointer_mut(path).ok_or("missing fixture path")? = json!("f".repeat(40));
        }
        let output = invoke(&["scm"], &serde_json::to_vec(&input)?)?;
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let rows: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(rows[0]["action"], expected);
    }
    Ok(())
}

#[test]
fn streamed_snapshots_keep_identical_output_and_enforce_the_full_limit() -> std::io::Result<()> {
    let baseline = plan(MIXED)?;
    assert!(baseline.status.success());
    let mut padded = vec![b' '; 1024 * 1024 - 8];
    padded.extend_from_slice(MIXED);
    let result = plan(&padded)?;
    assert!(result.status.success());
    assert_eq!(result.stdout, baseline.stdout);
    padded.push(b'1');
    reject(&padded)?;
    padded.pop();
    padded.resize(16 * 1024 * 1024, b' ');
    let at_limit = plan(&padded)?;
    assert!(at_limit.status.success());
    assert_eq!(at_limit.stdout, baseline.stdout);
    padded.push(b' ');
    reject(&padded)
}

#[test]
fn discovery_flags_are_read_only_and_never_echo_unknown_arguments() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_renovo"))
            .args(args)
            .env_clear()
            .output()
            .unwrap()
    };
    for flag in ["--help", "-h"] {
        let output = run(&[flag]);
        assert!(output.status.success() && output.stderr.is_empty());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("snapshot PATH..."));
        let (_, local) = text.split_once("Local Git writes").unwrap();
        let (local, remote) = local.split_once("GitHub writes").unwrap();
        assert!(local.contains("withdraw-local") && local.contains("branch-pnpm-dev-pins"));
        assert!(remote.contains("github-draft"));
    }
    for flag in ["--version", "-V"] {
        let output = run(&[flag]);
        assert!(output.status.success() && output.stderr.is_empty());
        assert_eq!(
            output.stdout,
            concat!("renovo ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
    }
    let output = run(&["--help", CANARY]);
    assert!(!output.status.success() && output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains(CANARY));
}
