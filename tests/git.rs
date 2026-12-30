#[path = "support/clean_exec.rs"]
mod clean_exec;

use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(git_raw(dir, args)?.trim().to_owned())
}
fn git_raw(dir: &Path, args: &[&str]) -> Result<String> {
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
    Ok(String::from_utf8(output.stdout)?)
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
    create_and_retry("--object-format=sha1")?;
    create_and_retry("--object-format=sha256")
}

fn create_and_retry(format: &str) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main", format])?;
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
    let change = |command: &str, tip: &str| {
        Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir)
            .args([command, &base, &tree, tip])
            .output()
    };
    assert!(!change("withdraw-local", &base)?.status.success());
    let reference = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    git(dir, &["update-ref", &recovery, &base])?;
    assert!(!change("withdraw-local", commit)?.status.success());
    // The failed move leaves both tips intact. Neither staging nor retry
    // may interpret the surviving branch as approval while the hold exists.
    assert_eq!(git(dir, &["rev-parse", &reference])?, commit);
    assert!(!check(&tree)?.status.success());
    assert!(!branch(dir, &base, &input)?.status.success());
    assert_eq!(git(dir, &["rev-parse", &recovery])?, base);
    git(dir, &["update-ref", "-d", &recovery, &base])?;
    assert!(check(&tree)?.status.success());

    let backup = "refs/heads/backup";
    let missing = "refs/heads/missing";
    git(dir, &["update-ref", backup, commit])?;
    git(dir, &["update-ref", "-d", &reference, commit])?;
    for target in [backup, missing] {
        git(dir, &["symbolic-ref", &reference, target])?;
        assert!(!branch(dir, &base, &input)?.status.success());
        assert!(!check(&tree)?.status.success());
        assert!(!change("withdraw-local", commit)?.status.success());
        assert_eq!(git(dir, &["symbolic-ref", &reference])?, target);
        git(dir, &["symbolic-ref", "--delete", &reference])?;
    }
    assert!(git(dir, &["for-each-ref", missing])?.is_empty());
    assert_eq!(git(dir, &["rev-parse", backup])?, commit);
    git(dir, &["update-ref", &reference, commit])?;
    git(dir, &["symbolic-ref", &recovery, missing])?;
    assert!(!check(&tree)?.status.success());
    assert!(!branch(dir, &base, &input)?.status.success());
    assert!(!change("withdraw-local", commit)?.status.success());
    assert_eq!(git(dir, &["symbolic-ref", &recovery])?, missing);
    git(dir, &["symbolic-ref", "--delete", &recovery])?;
    let linked = tempfile::tempdir()?;
    let linked_path = linked.path().join("linked");
    let path = linked_path.to_str().ok_or("path")?;
    git(
        dir,
        &[
            "worktree",
            "add",
            "--no-checkout",
            path,
            &format!("renovo/{base}/{tree}"),
        ],
    )?;
    assert!(!change("withdraw-local", commit)?.status.success());
    git(dir, &["worktree", "remove", "--force", path])?;
    assert!(change("withdraw-local", commit)?.status.success());
    let held = branch(dir, &base, &input)?;
    assert!(!held.status.success() && held.stdout.is_empty());
    assert!(!check(&tree)?.status.success());
    assert!(!change("withdraw-local", commit)?.status.success());
    assert_eq!(
        git(
            dir,
            &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
        )?,
        commit
    );
    git(dir, &["symbolic-ref", &reference, missing])?;
    assert!(!change("restore-local", commit)?.status.success());
    assert_eq!(git(dir, &["symbolic-ref", &reference])?, missing);
    assert_eq!(git(dir, &["rev-parse", &recovery])?, commit);
    git(dir, &["symbolic-ref", "--delete", &reference])?;
    assert!(change("restore-local", commit)?.status.success());
    let restored: Value = serde_json::from_slice(&branch(dir, &base, &input)?.stdout)?;
    assert_eq!(restored["created"], false);
    assert_eq!(restored["commit"], commit);
    assert!(check(&tree)?.status.success());
    assert!(!change("restore-local", commit)?.status.success());
    assert_eq!(git(dir, &["show", ":web/package.json"])?, "staged");
    assert_eq!(
        fs::read_to_string(dir.join("web/package.json"))?,
        "unstaged"
    );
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
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha512};
    let opaque = [31, 139, 8, 1, 2, 3];
    let integrity = format!("sha512-{}", STANDARD.encode(Sha512::digest(opaque)));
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
                if input.get("payloads").is_some() {
                    "branch-verified"
                } else if input.get("candidates").is_some() {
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
    request["payloads"] = serde_json::json!([{"manager":"npm","file":"package.json","package":"demo","version":"1.0.1","data_base64":"AAAA"}]);
    assert!(!run(&request)?.status.success());
    assert!(git(dir, &["branch", "--list", "renovo/*"])?.is_empty());
    request["payloads"][0]["data_base64"] = STANDARD.encode(opaque).into();
    let mut conflict = request.clone();
    conflict["snapshot"]["files"]["npm-shrinkwrap.json"] = "{}".into();
    assert!(!run(&conflict)?.status.success());
    assert!(git(dir, &["branch", "--list", "renovo/*"])?.is_empty());
    let output = run(&request)?;
    request.as_object_mut().unwrap().remove("payloads");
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

    fs::write(dir.join("npm-shrinkwrap.json"), "{}")?;
    git(dir, &["add", "npm-shrinkwrap.json"])?;
    git(dir, &["commit", "-qm", "competing lock"])?;
    let now = git(dir, &["rev-parse", "HEAD"])?;
    request["snapshot"]["revision"] = now.clone().into();
    request["trusted"][0]["version"] = "1.0.1".into();
    assert!(!locked(dir, "branch-npm", &request)?.status.success());
    request["candidates"]["package-lock.json"] = lock("1.0.1").into();
    assert!(!locked(dir, "branch-locked", &request)?.status.success());
    request["payloads"] = conflict["payloads"].clone();
    assert!(!locked(dir, "branch-verified", &request)?.status.success());
    let refs = format!("renovo/{now}/*");
    assert!(git(dir, &["branch", "--list", &refs])?.is_empty());
    let mut previous = "npm-shrinkwrap.json";
    for other in ["bun.lock", "bun.lockb", "yarn.lock", "pnpm-lock.yaml"] {
        git(dir, &["rm", "-q", previous])?;
        fs::write(dir.join(other), "unreviewed competing lock")?;
        git(dir, &["add", other])?;
        git(dir, &["commit", "-qm", "different competing lock"])?;
        let now = git(dir, &["rev-parse", "HEAD"])?;
        request["snapshot"]["revision"] = now.clone().into();
        let denied = locked(dir, "branch-verified", &request)?;
        assert!(!denied.status.success() && denied.stdout.is_empty());
        let refs = format!("renovo/{now}/*");
        assert!(git(dir, &["branch", "--list", &refs])?.is_empty());
        previous = other;
    }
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
    locked(dir, "resolve-locked", request)
}
fn locked(dir: &Path, command: &str, request: &Value) -> Result<Output> {
    let mut launcher = clean_exec::command();
    for key in ["HOME", "XDG_RUNTIME_DIR", "LLVM_PROFILE_FILE"] {
        if let Some(value) = std::env::var_os(key) {
            launcher.env(key, value);
        }
    }
    let mut cmd = launcher
        .env("PATH", "/usr/bin:/bin")
        .current_dir(dir)
        .args([
            command,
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

fn paired_cargo_snapshot(dir: &Path) -> Result<Value> {
    let mut input = cargo_snapshot(dir)?;
    fs::create_dir(dir.join("second"))?;
    for name in ["Cargo.toml", "Cargo.lock"] {
        let target = format!("second/{name}");
        let body = input["snapshot"]["files"][name]
            .as_str()
            .ok_or("source")?
            .replace("probe", "second_probe")
            .replace("1.0.0", "1.0.1");
        fs::write(dir.join(&target), &body)?;
        input["snapshot"]["files"][target] = body.into();
    }
    git(dir, &["add", "second"])?;
    git(dir, &["commit", "-qm", "second package"])?;
    input["snapshot"]["revision"] = git(dir, &["rev-parse", "HEAD"])?.into();
    let mut grant = input["trusted"][0].clone();
    grant["file"] = "second/Cargo.toml".into();
    input["trusted"]
        .as_array_mut()
        .ok_or("grants")?
        .insert(0, grant);
    Ok(input)
}

// Exercise a toolchain only on opt-in, empty crates and our own directory
// source. No repository content, user cache or inherited compiler wrapper.
fn offline_cargo_lock(edited: &str, previous: &str) -> Result<String> {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    for subpath in ["src", "vendor/demo/src", ".cargo"] {
        fs::create_dir_all(work.join(subpath))?;
    }
    fs::write(work.join("src/lib.rs"), "")?;
    fs::write(work.join("Cargo.toml"), edited)?;
    fs::write(work.join("Cargo.lock"), previous)?;
    fs::write(
        work.join(".cargo/config.toml"),
        "[source.crates-io]\nreplace-with = \"fixture\"\n[source.fixture]\ndirectory = \"vendor\"\n",
    )?;
    fs::write(work.join("vendor/demo/src/lib.rs"), "")?;
    fs::write(
        work.join("vendor/demo/Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"1.1.0\"\nedition = \"2021\"\n",
    )?;
    fs::write(
        work.join("vendor/demo/.cargo-checksum.json"),
        serde_json::to_vec(&serde_json::json!({"files":{},"package":format!("{:064}",1)}))?,
    )?;
    let mut cargo = Command::new("cargo");
    cargo.current_dir(work).env_clear();
    for key in [
        "PATH",
        "HOME",
        "RUSTUP_HOME",
        "RUSTUP_TOOLCHAIN",
        "LD_LIBRARY_PATH",
    ] {
        if let Some(v) = std::env::var_os(key) {
            cargo.env(key, v);
        }
    }
    let result = cargo
        .env("CARGO_HOME", work.join("home"))
        .env("CARGO_NET_OFFLINE", "true")
        .args(["generate-lockfile", "--offline"])
        .output()?;
    assert!(
        result.status.success(),
        "synthetic offline Cargo resolution failed"
    );
    Ok(fs::read_to_string(work.join("Cargo.lock"))?)
}

fn exercise_paired_cargo(dir: &Path, mut input: Value, workers: bool) -> Result<()> {
    let mut expected = serde_json::Map::new();
    let mut locks = serde_json::Map::new();
    for (prefix, old) in [("", "1.0.0"), ("second/", "1.0.1")] {
        let manifest = format!("{prefix}Cargo.toml");
        let lock = format!("{prefix}Cargo.lock");
        let edited = input["snapshot"]["files"][&manifest]
            .as_str()
            .ok_or("manifest")?
            .replace(old, "1.1.0");
        let previous = input["snapshot"]["files"][&lock].as_str().ok_or("lock")?;
        let candidate = previous
            .replace(old, "1.1.0")
            .replace(&"a".repeat(64), &format!("{:064}", 1));
        if !workers && std::env::var("RENOVO_TEST_OFFLINE_CARGO").as_deref() == Ok("1") {
            let generated = offline_cargo_lock(&edited, previous)?;
            assert_eq!(generated, candidate);
            locks.insert(lock.clone(), generated.into());
        } else {
            locks.insert(lock.clone(), candidate.clone().into());
        }
        expected.insert(manifest, edited.into());
        expected.insert(lock, candidate.into());
    }
    let command = if workers {
        input["runtime"]["managers"]["cargo"]["image"] =
            std::env::var("RENOVO_CARGO_IMAGE")?.into();
        "resolve-locked"
    } else {
        input.as_object_mut().ok_or("request")?.remove("runtime");
        input["candidates"] = locks.into();
        "branch-locked"
    };
    let before = git(dir, &["show-ref"])?;
    let mut stale = input.clone();
    stale["snapshot"]["files"]["second/Cargo.lock"] = "stale".into();
    let denied = locked(dir, command, &stale)?;
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert_eq!(git(dir, &["show-ref"])?, before);
    let mut wrong = input.clone();
    wrong["trusted"][0]["checksum"] = format!("{:064}", 2).into();
    let denied = locked(dir, command, &wrong)?;
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(String::from_utf8(denied.stderr)?.contains("artifact verification failed"));
    assert_eq!(git(dir, &["show-ref"])?, before);

    let first = locked(dir, command, &input)?;
    assert!(first.status.success() && first.stderr.is_empty());
    let report: Value = serde_json::from_slice(&first.stdout)?;
    assert_eq!(report["created"], true);
    let id = report["commit"].as_str().ok_or("commit")?;
    assert_eq!(
        git(dir, &["rev-parse", "HEAD"])?,
        input["snapshot"]["revision"]
    );
    assert_eq!(
        git(dir, &["rev-parse", &format!("{id}^")])?,
        input["snapshot"]["revision"]
    );
    assert_eq!(
        git(dir, &["diff", "--name-only", "HEAD", id])?
            .lines()
            .count(),
        4
    );
    for (file, text) in expected {
        assert_eq!(
            git_raw(dir, &["show", &format!("{id}:{file}")])?,
            text.as_str().ok_or("content")?
        );
    }
    let refs = git(dir, &["show-ref"])?;
    let replay = locked(dir, command, &input)?;
    assert!(replay.status.success());
    let repeated: Value = serde_json::from_slice(&replay.stdout)?;
    assert_eq!(repeated["commit"], id);
    assert_eq!(repeated["created"], false);
    assert!(git(dir, &["status", "--porcelain"])?.is_empty());
    assert_eq!(git(dir, &["show-ref"])?, refs);
    Ok(())
}

#[test]
fn paired_cargo_candidates_are_atomic_and_file_scoped() -> Result<()> {
    let temp = tempfile::tempdir()?;
    exercise_paired_cargo(temp.path(), paired_cargo_snapshot(temp.path())?, false)
}

#[test]
#[ignore = "requires the provisioned offline Cargo image and rootless Podman"]
fn resolve_cargo_into_a_checked_branch() -> Result<()> {
    let temp = tempfile::tempdir()?;
    exercise_paired_cargo(temp.path(), paired_cargo_snapshot(temp.path())?, true)
}

fn migration(dir: &Path, path: &str, base: &str) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .args(["migrate-branch", path, base])
        .stdin(Stdio::null())
        .output()?)
}

#[test]
fn migration_uses_committed_config_and_never_moves_existing_refs() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    fs::create_dir(dir.join(".github"))?;
    let file = ".github/renovate.json5";
    let input = "{packages:[{packageName:'demo',stabilityDays:2}]}";
    fs::write(dir.join(file), input)?;
    fs::write(dir.join("package.json"), input)?;
    fs::write(dir.join("renovate.json"), "{hostRules:[],stabilityDays:1}")?;
    fs::write(dir.join(".renovaterc"), "{enabled: true}")?;
    fs::write(
        dir.join(".renovaterc.jsonc"),
        "{stabilityDays:1,stabilityDays:2}",
    )?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("package.json", dir.join("renovate.json5"))?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "config"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    fs::write(dir.join(file), "staged")?;
    git(dir, &["add", file])?;
    fs::write(dir.join(file), "unstaged")?;

    for path in [
        "package.json",
        "renovate.json",
        ".renovaterc",
        ".renovaterc.jsonc",
        "renovate.json5",
        "./.github/renovate.json5",
    ] {
        let out = migration(dir, path, &base)?;
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
    assert!(!migration(dir, file, &"0".repeat(40))?.status.success());
    assert!(git(dir, &["for-each-ref", "refs/heads/renovo/"])?.is_empty());

    let out = migration(dir, file, &base)?;
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(report.as_object().unwrap().len(), 3);
    assert_eq!(report["created"], true);
    let commit = report["commit"].as_str().ok_or("commit")?;
    let branch = report["branch"].as_str().ok_or("branch")?;
    let tree = git(dir, &["rev-parse", &format!("{commit}^{{tree}}")])?;
    assert_eq!(branch, format!("renovo/{base}/{tree}"));
    assert_eq!(git(dir, &["diff", "--name-only", &base, commit])?, file);
    assert_eq!(
        git(dir, &["show", &format!("{commit}:{file}")])?,
        renovo::planner::migrate::migrate(input)?
    );
    assert_eq!(git(dir, &["show", &format!(":{file}")])?, "staged");
    assert_eq!(fs::read_to_string(dir.join(file))?, "unstaged");
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);

    let retry: Value = serde_json::from_slice(&migration(dir, file, &base)?.stdout)?;
    assert_eq!(retry["created"], false);
    assert_eq!(retry["commit"], commit);
    git(dir, &["branch", "-f", branch, &base])?;
    assert!(!migration(dir, file, &base)?.status.success());
    assert_eq!(git(dir, &["rev-parse", branch])?, base);
    Ok(())
}

#[test]
fn migration_check_reads_only_committed_data_and_preserves_annotations() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let cases = [
        (
            "renovate.jsonc",
            "{// keep this rationale\nstabilityDays:1}",
            "review_comments",
        ),
        (
            ".renovaterc.json5",
            "{stabilityDays:1 /* generated */}",
            "review_comments",
        ),
        (".renovaterc", "{// no changes\nenabled: true}", "current"),
        (
            "renovate.json5",
            r#"{stabilityDays:1,$schema:'https://example.invalid/schema',groupName:'don\'t /* erase */ // this'}"#,
            "ready",
        ),
    ];
    for (file, body, _) in cases {
        fs::write(dir.join(file), body)?;
    }
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "config"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    fs::write(dir.join("renovate.json5"), "{enabled:false}")?;
    git(dir, &["add", "renovate.json5"])?;
    let index = fs::read(dir.join(".git/index"))?;
    let objects = git(dir, &["count-objects", "-v"])?;
    let refs = git(dir, &["show-ref"])?;
    for (file, _, status) in cases {
        let out = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir)
            .env("TMPDIR", dir.join("absent"))
            .args(["migrate-check", file, &base])
            .stdin(Stdio::null())
            .output()?;
        assert!(out.status.success(), "{file}");
        assert!(out.stderr.is_empty());
        let report: Value = serde_json::from_slice(&out.stdout)?;
        assert_eq!(report, serde_json::json!({"revision":base,"status":status}));
        if status != "ready" {
            assert!(!migration(dir, file, &base)?.status.success());
        }
    }
    assert_eq!(git(dir, &["count-objects", "-v"])?, objects);
    assert_eq!(git(dir, &["show-ref"])?, refs);
    assert_eq!(fs::read(dir.join(".git/index"))?, index);
    assert_eq!(
        fs::read_to_string(dir.join("renovate.json5"))?,
        "{enabled:false}"
    );
    Ok(())
}

#[test]
fn migration_branch_preserves_json5_annotations_in_git() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let path = "renovate.json5";
    let input = "{/* separateMajorReleases */\n  'separateMajorReleases': false, // rationale\n}";
    fs::write(dir.join(path), input)?;
    git(dir, &["add", path])?;
    git(dir, &["commit", "-qm", "annotated config"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let out = migration(dir, path, &base)?;
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout)?;
    let commit = report["commit"].as_str().ok_or("commit")?;
    let blob = Command::new("git")
        .current_dir(dir)
        .args(["cat-file", "blob", &format!("{commit}:{path}")])
        .output()?;
    assert!(blob.status.success());
    assert_eq!(
        blob.stdout,
        input
            .replace("'separateMajorReleases'", "'separateMajorMinor'")
            .as_bytes()
    );
    Ok(())
}

fn workspace_fixture() -> [(&'static str, &'static str); 4] {
    [
        (
            "package.json",
            include_str!("../fixtures/npm-workspace/before/package.json"),
        ),
        (
            "web/package.json",
            include_str!("../fixtures/npm-workspace/before/web/package.json"),
        ),
        (
            "api/package.json",
            include_str!("../fixtures/npm-workspace/before/api/package.json"),
        ),
        (
            "package-lock.json",
            include_str!("../fixtures/npm-workspace/before/package-lock.json"),
        ),
    ]
}

fn workspace_command(dir: &Path, request: &Value, cmd: &str) -> Result<Output> {
    let mut process = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .args([cmd, "weekly", request["revision"].as_str().ok_or("base")?])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    process
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all(&serde_json::to_vec(request)?)?;
    Ok(process.wait_with_output()?)
}

fn check_workspace_envelope(request: &Value) -> Result<()> {
    let base = request["revision"].as_str().ok_or("base")?;
    let accepted = |text: &str| renovo::publish::workspace(text.as_bytes(), "weekly", base, false);
    let original = request.to_string();
    assert!(accepted(&original).is_ok());
    for (field, shadow) in [
        (
            r#""files":{"#,
            r#""files":{"web/packag\u0065.json":"unreviewed","#,
        ),
        (
            r#""candidates":{"#,
            r#""candidates":{"package-lock.js\u006fn":"unreviewed","#,
        ),
    ] {
        let duplicate = original.replacen(field, shadow, 1);
        assert_ne!(duplicate, original);
        assert_eq!(accepted(&duplicate), Err("invalid workspace transaction"));
    }
    let group = &request["group"];
    let update = &group["updates"][0];
    let dep = &update["dep"];
    let archive = &request["archives"][0];
    for (path, positional) in [
        (
            "",
            serde_json::json!([
                request["revision"],
                group,
                request["files"],
                request["members"],
                request["candidates"],
                request["trusted"],
                request["archives"]
            ]),
        ),
        (
            "/group",
            serde_json::json!([group["name"], group["updates"]]),
        ),
        ("/group/updates/0", serde_json::json!([dep, update["next"]])),
        (
            "/group/updates/0/dep",
            serde_json::json!([
                dep["current"],
                dep["datasource"],
                dep["file"],
                dep["manager"],
                dep["name"]
            ]),
        ),
        (
            "/archives/0",
            serde_json::json!([archive["package"], archive["tgz_base64"]]),
        ),
    ] {
        let mut changed = request.clone();
        *changed.pointer_mut(path).ok_or("missing record")? = positional;
        assert_eq!(
            accepted(&changed.to_string()),
            Err("invalid workspace transaction")
        );
    }
    for path in ["/group", "/group/updates/0", "/group/updates/0/dep"] {
        let mut changed = request.clone();
        changed.pointer_mut(path).ok_or("missing record")?["unexpected"] = true.into();
        assert_eq!(
            accepted(&changed.to_string()),
            Err("invalid workspace transaction")
        );
    }
    Ok(())
}

fn check_workspace_controls(dir: &Path, request: &Value) -> Result<()> {
    let base = request["revision"].as_str().ok_or("base")?;
    let blob = git(dir, &["rev-parse", "HEAD:web/package.json"])?;
    // Use the disposable index so aliases coexist even on a case-folding
    // checkout. No configuration file is written to the working tree.
    for path in [
        ".npmrc",
        ".NPMRC",
        "Package.json",
        "api/Package.json",
        "API/package.json",
        "api./package.json",
        "web/package-lock.json.",
        "web/yarn.lock/data",
        "API/pnpm-workspace.yml",
        "web/packaGe-loc\u{212a}.json",
        "ap\u{131}/package.json",
        "web/package.j\u{17f}on",
    ] {
        git(dir, &["read-tree", base])?;
        git(
            dir,
            &[
                "-c",
                "core.ignorecase=false",
                "update-index",
                "--add",
                "--cacheinfo",
                "100644",
                &blob,
                path,
            ],
        )?;
        let tree = git(dir, &["write-tree"])?;
        let id = git(dir, &["commit-tree", &tree, "-p", base, "-m", "conflict"])?;
        git(dir, &["update-ref", "HEAD", &id, base])?;
        let refs = git(dir, &["show-ref"])?;
        let mut changed = request.clone();
        changed["revision"] = id.clone().into();
        let held = workspace_command(dir, &changed, "branch-workspace")?;
        assert!(!held.status.success() && held.stdout.is_empty(), "{path}");
        assert_eq!(held.stderr, b"renovo: workspace publication failed\n");
        assert_eq!(git(dir, &["show-ref"])?, refs);
        git(dir, &["update-ref", "HEAD", base, &id])?;
    }
    git(dir, &["read-tree", base])?;
    Ok(())
}

#[test]
fn complete_workspace_publishes_one_local_commit_and_holds_on_conflict() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let mut files = serde_json::json!({});
    let mut updates = Vec::new();
    let mut receipts = Vec::new();
    let members = ["web/package.json", "api/package.json"];
    for (path, content) in workspace_fixture() {
        let dest = dir.join(path);
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::write(dest, content)?;
        files[path] = content.into();
        if members.contains(&path) {
            let dep = renovo::providers::extract(path, content)?
                .into_iter()
                .find(|d| d.name == "picocolors")
                .ok_or("missing member dependency")?;
            updates.push(serde_json::json!({"dep":dep,"next":"1.1.1"}));
            let mut receipt: Value =
                serde_json::from_str(include_str!("../fixtures/npm/release.json"))?;
            receipt["file"] = path.into();
            receipts.push(receipt);
        }
    }
    let candidate = include_str!("../fixtures/npm-workspace/after/package-lock.json");
    for path in [
        "other/.npmrc",
        "other/package-lock.json",
        "資料/package.json",
        "api/docs/yarn.lock",
    ] {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().ok_or("directory")?)?;
        fs::write(target, "unrelated")?;
    }
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "original"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let mut request = serde_json::json!({"revision":base,"group":{"name":"weekly","updates":updates},"files":files,"members":members,"trusted":receipts,"candidates":{"package-lock.json":candidate}});
    // Substitute the SRI for an independently generated, synthetic USTAR.
    let integrity = "sha512-l9auhhHeIERGnqiDC7qq/UiipkOxU8q30WhX5MQNpJa7STcqq+Fda+VdIqTZu2Jr+zBU+qDPXKnPPUS1cX/g4g==";
    let original = request["trusted"][0]["integrity"].as_str().unwrap();
    request["candidates"]["package-lock.json"] = candidate.replace(original, integrity).into();
    for receipt in request["trusted"].as_array_mut().unwrap() {
        receipt["integrity"] = integrity.into();
    }
    assert!(
        !workspace_command(dir, &request, "branch-workspace")?
            .status
            .success()
    );
    request["archives"] = serde_json::json!([{"package":"picocolors","tgz_base64":"H4sIAAAAAAACA+3NuwoCMRCF4al9Cpla1kTWLXybEIKslyQkarP47kZtxFpE8P+mOIfTTHZ+77ZhmZ/Z7WqK8mGmGfr+kc17GrN+6ffd2mFlZW7kC8715Ep7L/9p0uiOQTeaR598OqRSdaGXUOqYYptt106vMwEAAAAAAAAAAAAAAAAA/JQbKFJ1ogAoAAA="}]);
    let mut invalid = request.clone();
    invalid["archives"][0]["tgz_base64"] = "H4sIAAAA".into();
    assert!(
        !workspace_command(dir, &invalid, "branch-workspace")?
            .status
            .success()
    );
    let verified = workspace_command(dir, &request, "verify-workspace")?;
    assert!(
        verified.status.success(),
        "{}",
        String::from_utf8_lossy(&verified.stderr)
    );
    assert!(git(dir, &["branch", "--list", "renovo/*"])?.is_empty());
    let mut partial = request.clone();
    partial["trusted"].as_array_mut().unwrap().pop();
    assert!(
        !workspace_command(dir, &partial, "branch-workspace")?
            .status
            .success()
    );
    check_workspace_envelope(&request)?;
    check_workspace_controls(dir, &request)?;
    let first = workspace_command(dir, &request, "branch-workspace")?;
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let result: Value = serde_json::from_slice(&first.stdout)?;
    let id = result["commit"].as_str().ok_or("missing commit")?;
    assert_eq!(
        git(dir, &["show", &format!("{id}:package-lock.json")])?,
        request["candidates"]["package-lock.json"]
            .as_str()
            .unwrap()
            .trim()
    );
    for member in members {
        assert!(git(dir, &["show", &format!("{id}:{member}")])?.contains("1.1.1"));
    }
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
    let tree = git(dir, &["rev-parse", &format!("{id}^{{tree}}")])?;
    let check = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .args(["stage-check", &base, &tree, id])
        .output()?;
    assert!(check.status.success());
    let retry = workspace_command(dir, &request, "branch-workspace")?;
    assert_eq!(
        serde_json::from_slice::<Value>(&retry.stdout)?["created"],
        false
    );
    fs::write(dir.join("web/yarn.lock"), "competing manager")?;
    git(dir, &["add", "web/yarn.lock"])?;
    git(dir, &["commit", "-qm", "conflict"])?;
    assert!(
        !workspace_command(dir, &request, "branch-workspace")?
            .status
            .success()
    );
    request["revision"] = git(dir, &["rev-parse", "HEAD"])?.into();
    assert!(
        !workspace_command(dir, &request, "branch-workspace")?
            .status
            .success()
    );
    assert_eq!(
        git(dir, &["branch", "--list", "renovo/*"])?.lines().count(),
        1
    );
    Ok(())
}

#[test]
fn approved_gitlink_updates_only_an_existing_entry() -> Result<()> {
    use serde_json::json;
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let old = "a".repeat(40);
    let new = "b".repeat(40);
    fs::write(
        dir.join(".gitmodules"),
        "[submodule \"widget\"]\n  path = lib/widget\n  url = https://example.invalid/widget.git\n",
    )?;
    git(dir, &["add", ".gitmodules"])?;
    git(
        dir,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            "160000",
            &old,
            "lib/widget",
        ],
    )?;
    git(dir, &["commit", "-qm", "base"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let untouched = fs::read(dir.join(".git/index"))?;
    let invoke = |data: &Value| -> Result<Output> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir)
            .args(["branch-gitlink", &base])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        cmd.stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(data)?)?;
        Ok(cmd.wait_with_output()?)
    };
    let request = json!({"revision":base,"path":"lib/widget","current":old,"next":new});
    for (field, value) in [
        ("revision", &old[..]),
        ("path", ".gitmodules"),
        ("path", "lib/../widget"),
        ("current", &base),
        ("next", &old),
        ("next", "main"),
        ("url", "remote"),
    ] {
        let mut bad = request.clone();
        bad[field] = json!(value);
        assert!(!invoke(&bad)?.status.success());
    }
    assert!(git(dir, &["branch", "--list", "renovo/*"])?.is_empty());
    let response = invoke(&request)?;
    assert!(response.status.success());
    let report: Value = serde_json::from_slice(&response.stdout)?;
    let commit = report["commit"].as_str().unwrap();
    assert_eq!(
        git(dir, &["ls-tree", commit, "--", "lib/widget"])?,
        format!("160000 commit {new}\tlib/widget")
    );
    assert_eq!(
        git(dir, &["diff", "--name-only", &base, commit])?,
        "lib/widget"
    );
    let retry: Value = serde_json::from_slice(&invoke(&request)?.stdout)?;
    assert_eq!(retry["created"], false);
    assert_eq!(retry["commit"], commit);
    assert_eq!(fs::read(dir.join(".git/index"))?, untouched);
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
    assert!(!dir.join("lib/widget").exists());
    Ok(())
}

#[test]
fn resolver_preflight_precedes_even_runtime_policy_errors() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut request = cargo_snapshot(dir)?;
    let mut missing = request.clone();
    missing["snapshot"]["files"]
        .as_object_mut()
        .ok_or("files")?
        .remove("Cargo.lock");
    let absent = resolve(dir, &missing)?;
    assert!(!absent.status.success() && absent.stdout.is_empty());
    assert!(String::from_utf8(absent.stderr)?.contains("missing base lock"));
    let mut foreign = request.clone();
    foreign["trusted"][0]["manager"] = "bundler".into();
    let denied = resolve(dir, &foreign)?;
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(String::from_utf8(denied.stderr)?.contains("invalid locked resolver input"));
    let mut invalid = request.clone();
    invalid["trusted"][0]["checksum"] = "untrusted".into();
    let denied = resolve(dir, &invalid)?;
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(String::from_utf8(denied.stderr)?.contains("invalid locked resolver input"));
    let wrong = r#"{"lockfileVersion":3,"packages":{"":{}}}"#;
    fs::write(dir.join("Cargo.lock"), wrong)?;
    git(dir, &["commit", "-qam", "wrong lock type"])?;
    request["snapshot"]["revision"] = git(dir, &["rev-parse", "HEAD"])?.into();
    request["snapshot"]["files"]["Cargo.lock"] = wrong.into();
    let refs = git(dir, &["show-ref"])?;
    let denied = resolve(dir, &request)?;
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(String::from_utf8(denied.stderr)?.contains("invalid locked resolver input"));
    assert_eq!(git(dir, &["show-ref"])?, refs);
    Ok(())
}

#[test]
fn batch_snapshot_is_complete_and_preserves_exact_blob_boundaries() -> Result<()> {
    for format in ["sha1", "sha256"] {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        git(path, &["init", "-q", &format!("--object-format={format}")])?;
        let mut names = (0..257)
            .map(|i| format!("nested/item {i}"))
            .collect::<Vec<_>>();
        names.extend(["-option".into(), "literal*".into(), "empty".into()]);
        fs::create_dir(path.join("nested"))?;
        let mut expected = serde_json::Map::new();
        for (i, name) in names.iter().enumerate() {
            let body = match name.as_str() {
                "empty" => String::new(),
                "literal*" => "é\n".repeat(32769),
                _ => format!("value {i}\r\nlast"),
            };
            fs::write(path.join(name), &body)?;
            expected.insert(name.clone(), body.into());
        }
        fs::write(path.join("literal-other"), "not selected")?;
        git(path, &["add", "."])?;
        git(path, &["commit", "-qm", "Snapshot inputs"])?;
        fs::write(path.join("-option"), "dirty")?;
        names.reverse();
        let snapshot = |args: &[String]| {
            Command::new(env!("CARGO_BIN_EXE_renovo"))
                .current_dir(path)
                .arg("snapshot")
                .args(args)
                .output()
        };
        let report = snapshot(&names)?;
        assert!(report.status.success());
        let data: Value = serde_json::from_slice(&report.stdout)?;
        assert_eq!(data["files"], Value::Object(expected));
        for extra in ["missing", "empty", "nested"] {
            names.push(extra.to_owned());
            let denied = snapshot(&names)?;
            assert!(!denied.status.success() && denied.stdout.is_empty());
            names.pop();
        }
    }
    Ok(())
}

#[test]
fn staged_batch_enforces_file_count_modes_and_text() -> Result<()> {
    for format in ["sha1", "sha256"] {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        git(path, &["init", "-q", &format!("--object-format={format}")])?;
        for n in 0..257 {
            fs::write(path.join(format!("file {n}")), "first")?;
        }
        git(path, &["add", "."])?;
        git(path, &["commit", "-qm", "base"])?;
        let base = git(path, &["rev-parse", "HEAD"])?;
        let check = |ok: bool| -> Result<()> {
            let tree = git(path, &["write-tree"])?;
            let commit = git(path, &["commit-tree", &tree, "-p", &base, "-m", "fixture"])?;
            git(
                path,
                &[
                    "update-ref",
                    &format!("refs/heads/renovo/{base}/{tree}"),
                    &commit,
                ],
            )?;
            let result = Command::new(env!("CARGO_BIN_EXE_renovo"))
                .current_dir(path)
                .args(["stage-check", &base, &tree, &commit])
                .output()?;
            assert_eq!(result.status.success(), ok);
            if ok {
                assert_eq!(
                    serde_json::from_slice::<Value>(&result.stdout)?["files"],
                    256
                );
            } else {
                assert!(result.stdout.is_empty());
            }
            Ok(())
        };
        for n in 0..256 {
            fs::write(path.join(format!("file {n}")), "updated\n")?;
        }
        git(path, &["add", "."])?;
        check(true)?;
        git(path, &["update-index", "--chmod=+x", "file 0"])?;
        check(false)?;
        git(path, &["update-index", "--chmod=-x", "file 0"])?;
        fs::write(path.join("file 0"), b"bad\0data")?;
        git(path, &["add", "."])?;
        check(false)?;
        fs::write(path.join("file 0"), "text")?;
        fs::write(path.join("file 256"), "too many")?;
        git(path, &["add", "."])?;
        check(false)?;
    }
    Ok(())
}

#[test]
fn a_hidden_shrinkwrap_prevents_staging_and_restoration_but_allows_withdrawal() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let mut snapshot: Value = serde_json::from_str(include_str!("../fixtures/mixed.json"))?;
    for (path, data) in snapshot["files"].as_object().ok_or("files")? {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().ok_or("directory")?)?;
        fs::write(target, data.as_str().ok_or("text")?)?;
    }
    fs::write(dir.join("npm-shrinkwrap.json"), "{}")?;
    fs::create_dir_all(dir.join("web-tools"))?;
    fs::write(dir.join("web-tools/npm-shrinkwrap.json"), "{}")?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "independent"])?;
    let original = git(dir, &["rev-parse", "HEAD"])?;
    assert!(branch(dir, &original, &snapshot)?.status.success());

    fs::write(dir.join("web/NPM-SHRINKWRAP.JSON"), "{}")?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "overlapping"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let denied = branch(dir, &base, &snapshot)?;
    assert!(!denied.status.success() && denied.stdout.is_empty());
    snapshot["files"]["web/NPM-SHRINKWRAP.JSON"] = "{}".into();
    assert!(!branch(dir, &base, &snapshot)?.status.success());

    // Model a proposal created before companion checks were enabled.
    fs::write(dir.join("web/package.json"), "{}")?;
    git(dir, &["add", "web/package.json"])?;
    let tree = git(dir, &["write-tree"])?;
    let commit = git(dir, &["commit-tree", &tree, "-p", &base, "-m", "old"])?;
    let proposal = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    git(dir, &["update-ref", &proposal, &commit])?;
    let run = |action: &str| {
        Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir)
            .args([action, &base, &tree, &commit])
            .output()
    };
    assert!(!run("stage-check")?.status.success());
    assert!(run("withdraw-local")?.status.success());
    assert!(!run("restore-local")?.status.success());
    assert_eq!(git(dir, &["rev-parse", &recovery])?, commit);
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
    Ok(())
}

#[test]
fn tracked_ancestor_membership_cannot_be_hidden_by_a_partial_snapshot() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let snapshot: Value = serde_json::from_str(include_str!("../fixtures/mixed.json"))?;
    for (path, data) in snapshot["files"].as_object().ok_or("files")? {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().ok_or("directory")?)?;
        fs::write(target, data.as_str().ok_or("text")?)?;
    }
    for (manifest, allowed) in [
        (r#"{"workspaces":["web-tools"]}"#, true),
        (r#"{"workspaces":["*","!web"]}"#, true),
        (r#"{"workspaces":["web"]}"#, false),
        (r#"{"workspaces":{"packages":["web/**"]}}"#, false),
        (r#"{"workspaces":null}"#, false),
    ] {
        fs::write(dir.join("package.json"), manifest)?;
        git(dir, &["add", "."])?;
        git(dir, &["commit", "-qm", "workspace owner"])?;
        let base = git(dir, &["rev-parse", "HEAD"])?;
        // The guard must consult the approved tree even with an edited checkout.
        fs::write(dir.join("package.json"), "{}")?;
        let result = branch(dir, &base, &snapshot)?;
        assert_eq!(result.status.success(), allowed, "{manifest}");
        let refs = format!("renovo/{base}/*");
        assert_eq!(git(dir, &["branch", "--list", &refs])?.is_empty(), !allowed);
    }
    Ok(())
}

#[test]
fn nuget_publication_reads_lock_owners_from_the_approved_tree() -> Result<()> {
    const PROJECT: &str = "src/App.csproj";
    const CENTRAL: &str = "Directory.Packages.props";
    const SETTING: &str = "<Project><PropertyGroup><NuGetLockFilePath>$(MSBuildThisFileDirectory)/locks/$(MSBuildProjectName).json</NuGetLockFilePath></PropertyGroup></Project>";
    for format in ["--object-format=sha1", "--object-format=sha256"] {
        for (path, companion, contents, allowed) in [
            (PROJECT, "src/packages.lock.json", "{}", false),
            (PROJECT, "Directory.Build.props", SETTING, false),
            (PROJECT, "src/Directory.Build.targets", SETTING, false),
            (PROJECT, "other/packages.lock.json", "{}", true),
            (PROJECT, "other/Directory.Build.props", SETTING, true),
            (PROJECT, "Directory.Build.props", "<Project/>", true),
            (CENTRAL, "other/packages.lock.json", "{}", false),
            (CENTRAL, "other/App.fsproj", SETTING, false),
        ] {
            let temp = tempfile::tempdir()?;
            let dir = temp.path();
            git(dir, &["init", "-q", "-b", "main", format])?;
            let tag = if path == CENTRAL {
                "PackageVersion"
            } else {
                "PackageReference"
            };
            let xml = format!(
                r#"<Project><ItemGroup><{tag} Include="Alpha" Version="1.0.0" /></ItemGroup></Project>"#
            );
            for (file, body) in [(path, xml.as_str()), (companion, contents)] {
                let dest = dir.join(file);
                fs::create_dir_all(dest.parent().ok_or("directory")?)?;
                fs::write(dest, body)?;
            }
            git(dir, &["add", "."])?;
            git(dir, &["commit", "-qm", "base"])?;
            let base = git(dir, &["rev-parse", "HEAD"])?;
            // The work tree and the input snapshot both omit the companion.
            fs::remove_file(dir.join(companion))?;
            let input = serde_json::json!({
                "revision":base, "files":{(path):xml},
                "config":"{packageRules:[{matchManagers:['nuget'],groupName:'weekly'}]}",
                "releases":{"nuget:Alpha":["1.1.0"]}
            });
            let result = branch(dir, &base, &input)?;
            assert_eq!(result.status.success(), allowed, "{path} {companion}");
            let (tree, commit) = if allowed {
                let report: Value = serde_json::from_slice(&result.stdout)?;
                let commit = report["commit"].as_str().ok_or("commit")?.to_owned();
                (
                    git(dir, &["rev-parse", &format!("{commit}^{{tree}}")])?,
                    commit,
                )
            } else {
                assert!(result.stdout.is_empty());
                assert!(git(dir, &["branch", "--list", "renovo/*"])?.is_empty());
                // Simulate a candidate prepared before the publication guard.
                fs::write(dir.join(path), xml.replace("1.0.0", "1.1.0"))?;
                git(dir, &["add", path])?;
                let tree = git(dir, &["write-tree"])?;
                let commit = git(dir, &["commit-tree", &tree, "-p", &base, "-m", "prior"])?;
                git(
                    dir,
                    &[
                        "update-ref",
                        &format!("refs/heads/renovo/{base}/{tree}"),
                        &commit,
                    ],
                )?;
                (tree, commit)
            };
            let inspected = Command::new(env!("CARGO_BIN_EXE_renovo"))
                .current_dir(dir)
                .args(["stage-check", &base, &tree, &commit])
                .output()?;
            assert_eq!(inspected.status.success(), allowed, "{path} {companion}");
            assert_eq!(inspected.stdout.is_empty(), !allowed);
            assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
        }
    }
    Ok(())
}

#[test]
fn hidden_mise_monorepo_lock_prevents_staging_and_restore() -> Result<()> {
    hidden_manifest_lock(
        "service/app/.mise.toml",
        "[tools]\nnode='22.1.0'\n",
        "mise",
        "node-version:node",
        "mise.lock",
        "service/.config/mise.lock",
    )
}

#[test]
fn hidden_terraform_lock_only_holds_provider_edits() -> Result<()> {
    hidden_manifest_lock(
        "service/app/main.tf",
        r#"terraform {
  required_version = "1.8.1"
  required_providers {
    aws = {
      source = "hashicorp/aws"
      version = "22.1.0"
    }
  }
}
"#,
        "terraform",
        "terraform-provider:hashicorp/aws",
        ".terraform.lock.hcl",
        "service/.terraform.lock.hcl",
    )
}

fn hidden_manifest_lock(
    path: &str,
    source: &str,
    manager: &str,
    release: &str,
    lock: &str,
    owned: &str,
) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let mut snapshot = serde_json::json!({
        "files":{(path):source},
        "config":format!("{{packageRules:[{{matchManagers:['{manager}'],groupName:'weekly'}}]}}"),
        "releases":{(release):["22.1.1"]}
    });
    if manager == "terraform" {
        // Keep the other declaration current. A missing lookup holds the
        // entire weekly group before the publisher can inspect the tree.
        snapshot["releases"]["github-releases:hashicorp/terraform"] = serde_json::json!(["1.8.1"]);
    }
    fs::create_dir_all(dir.join("service/app"))?;
    fs::write(dir.join(path), source)?;
    fs::create_dir_all(dir.join("service/ap"))?;
    fs::write(dir.join("service/ap").join(lock), "")?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "separate tree"])?;
    let original = git(dir, &["rev-parse", "HEAD"])?;
    assert!(branch(dir, &original, &snapshot)?.status.success());

    let hidden = dir.join(owned);
    fs::create_dir_all(hidden.parent().ok_or("lock parent")?)?;
    fs::write(&hidden, "")?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "shared lock"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    fs::remove_file(hidden)?;
    let denied = branch(dir, &base, &snapshot)?;
    assert!(!denied.status.success() && denied.stdout.is_empty());

    if manager == "terraform" {
        let mut cli = snapshot.clone();
        cli["releases"][release] = serde_json::json!(["22.1.0"]);
        cli["releases"]["github-releases:hashicorp/terraform"] = serde_json::json!(["1.8.2"]);
        assert!(branch(dir, &base, &cli)?.status.success());
    }
    fs::write(dir.join(path), source.replace("22.1.0", "22.1.1"))?;
    git(dir, &["add", path])?;
    let tree = git(dir, &["write-tree"])?;
    let commit = git(dir, &["commit-tree", &tree, "-p", &base, "-m", "prior"])?;
    let proposal = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    git(dir, &["update-ref", &proposal, &commit])?;
    let run = |action: &str| {
        Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir)
            .args([action, &base, &tree, &commit])
            .output()
    };
    assert!(!run("stage-check")?.status.success());
    assert!(run("withdraw-local")?.status.success());
    assert!(!run("restore-local")?.status.success());
    assert_eq!(git(dir, &["rev-parse", &recovery])?, commit);
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
    Ok(())
}
