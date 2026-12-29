use serde_json::json;
use std::{
    fs,
    io::{Seek, Write},
    path::Path,
    process::{Command, Output, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn cli(dir: &Path, args: &[&str], data: &[u8]) -> Result<Output> {
    // Option errors may exit before reading stdin. Prepare all bytes before
    // spawning so those negative cases do not race a write into a closed pipe.
    let mut input = tempfile::tempfile()?;
    input.write_all(data)?;
    input.rewind()?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").ok_or("missing PATH")?)
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Instrumented children otherwise write default.profraw in the directory
    // being checked for side effects. Keep the test runner's sink.
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    Ok(command.output()?)
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").ok_or("missing PATH")?)
        .env("GIT_CONFIG_NOSYSTEM", "1")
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
    assert!(out.status.success(), "fixture git failed");
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

pub fn check(
    command: &str,
    lock: &str,
    manifest: &str,
    body: &str,
    candidate_manifest: &str,
    candidate_lock: &str,
) -> Result<()> {
    let root = tempfile::tempdir()?;
    let dir = root.path();
    git(dir, &["init", "-q"])?;
    fs::write(dir.join(lock), body)?;
    fs::write(dir.join("package.json"), manifest)?;
    fs::write(
        dir.join("renovate.json5"),
        "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}",
    )?;
    let commit = || -> Result<String> {
        git(dir, &["add", "-A"])?;
        git(dir, &["commit", "-qm", "Fixture"])?;
        git(dir, &["rev-parse", "HEAD"])
    };
    let base = commit()?;
    let request =
        json!({"schema":1,"candidate_manifest":candidate_manifest,"candidate_lock":candidate_lock});
    let call = |revision: &str, request: &serde_json::Value| {
        cli(
            dir,
            &[command, "--head", revision, "--selected"],
            request.to_string().as_bytes(),
        )
    };
    fs::write(dir.join("package.json"), "dirty")?;
    fs::write(dir.join(lock), "staged")?;
    git(dir, &["add", lock])?;
    let index = fs::read(dir.join(".git/index"))?;
    let before = git(dir, &["show-ref"])?;
    let objects = git(dir, &["count-objects", "-v"])?;
    let success = call(&base, &request)?;
    assert!(success.status.success() && success.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&success.stdout)?,
        json!({"schema":1,"pins":1,"repeat_pins":0,"full_config_supported":false,"excluded_declarations":1})
    );
    assert!(!call("HEAD", &request)?.status.success());
    assert!(
        !cli(
            dir,
            &[command, "--head", &base],
            request.to_string().as_bytes()
        )?
        .status
        .success()
    );
    for field in ["manifest", "config", "lock"] {
        let mut injected = request.clone();
        injected[field] = json!("private-marker");
        let error = call(&base, &injected)?;
        assert!(!error.status.success() && error.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&error.stderr).contains("private-marker"));
    }
    assert_eq!(fs::read(dir.join(".git/index"))?, index);
    assert_eq!(fs::read(dir.join("package.json"))?, b"dirty");
    assert_eq!(fs::read(dir.join(lock))?, b"staged");
    assert_eq!(git(dir, &["show-ref"])?, before);
    assert_eq!(git(dir, &["count-objects", "-v"])?, objects);
    fs::write(dir.join(lock), body)?;
    fs::write(dir.join("package.json"), manifest)?;
    for conflict in [
        "renovate.json",
        ".github/renovate.json5",
        ".renovaterc",
        "sub/package.json",
        "pnpm-workspace.yaml",
        if lock == "package-lock.json" {
            "yarn.lock"
        } else {
            "package-lock.json"
        },
    ] {
        let path = dir.join(conflict);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(&path, "{}")?;
        let head = commit()?;
        assert!(!call(&head, &request)?.status.success(), "{conflict}");
        fs::remove_file(path)?;
    }
    let head = commit()?;
    assert!(!call(&base, &request)?.status.success());
    assert!(call(&head, &request)?.status.success());
    fs::write(
        dir.join("package.json"),
        manifest.replacen('{', r#"{"renovate":{},"#, 1),
    )?;
    assert!(!call(&commit()?, &request)?.status.success());
    Ok(())
}
