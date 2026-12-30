//! Replay the trusted shell bridge on the supervisor's real socket pair.
//! The stand-in resolver only retains the input files and emits a marker.
use super::{Cancellation, MAX_BYTES, Recipe, SandboxError, frame, memory, script, supervisor};
use std::{
    fs,
    io::Read,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

const OUTPUT: &[u8] = b"verified\0RENOVO-MEMORY/1\n67108864\n4194304\n";

#[test]
fn resolver_only_inherits_its_own_toolchain_directories() {
    use std::os::unix::fs::symlink;

    let bin = tempfile::tempdir().unwrap();
    for command in ["env", "mkdir", "touch"] {
        symlink(format!("/usr/bin/{command}"), bin.path().join(command)).unwrap();
    }
    // A sibling process may briefly inherit a writable script descriptor
    // across fork, so link each tool name to the same immutable fixture.
    let probe = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/resolver_probe.sh");
    for (manager, tool) in [("npm", "npm"), ("bundler", "bundle"), ("cargo", "cargo")] {
        symlink(&probe, bin.path().join(tool)).unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let result = Command::new("/bin/sh")
            .env_clear()
            .env("PATH", bin.path())
            .env("HOME", "/tmp")
            .env("DOCKER_CONFIG", "synthetic")
            .env("NPM_CONFIG_USERCONFIG", "synthetic")
            .env("BUNDLE_PRIVATE__INVALID", "synthetic")
            .env("CARGO_REGISTRIES_DEMO_TOKEN", "synthetic")
            .env("UNRELATED", "synthetic")
            .env("HTTPS_PROXY", "synthetic")
            .env("GEM_HOME", "gem home")
            .env("GEM_PATH", "gem path")
            .env("CARGO_HOME", "cargo home")
            .env("RUSTUP_HOME", "rustup home")
            .current_dir(workspace.path())
            .args(["-eu", "-c", super::recipe(manager).unwrap().generate])
            .output()
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"checked");
    }
}

fn run(dir: &Path, payload: &[u8], limit: usize) -> Result<Vec<u8>, SandboxError> {
    let fake = Recipe {
        manifest: "manifest",
        lockfile: "lock",
        generate: "mv lock previous && printf verified > lock",
    };
    fs::write(dir.join("cgroup.controllers"), "memory\n").unwrap();
    fs::write(dir.join("memory.max"), "67108864\n").unwrap();
    fs::write(dir.join("memory.peak"), "4194304\n").unwrap();
    let mut command = Command::new("/bin/sh");
    let mut source = script(&fake, true, "");
    source.push_str(&memory::TRAILER.replace("/sys/fs/cgroup/", "../"));
    command.env_clear().current_dir(dir).args(["-c", &source]);
    supervisor::supervise(
        command,
        Instant::now() + Duration::from_secs(60),
        &Cancellation::default(),
        Some(payload),
        limit,
    )
}

fn check_stream(file: &Path, expected: &[u8]) {
    let mut reader = fs::File::open(file).unwrap();
    let mut chunk = [0_u8; 16384];
    for block in expected.chunks(chunk.len()) {
        reader.read_exact(&mut chunk[..block.len()]).unwrap();
        assert!(&chunk[..block.len()] == block);
    }
    assert_eq!(reader.read(&mut chunk).unwrap(), 0);
}

#[test]
fn supervisor_signals_eof_after_two_full_payloads_and_preserves_the_meter() {
    let dir = tempfile::tempdir().unwrap();
    let mut manifest = String::with_capacity(2 * MAX_BYTES + 32);
    manifest.extend(std::iter::repeat_n('m', MAX_BYTES));
    let data = frame(manifest, Some(&"p".repeat(MAX_BYTES)));
    let header = format!("{MAX_BYTES}:{MAX_BYTES}\n");
    let payload = data.strip_prefix(&header).unwrap();
    assert_eq!(payload.len(), 2 * MAX_BYTES);
    let result = run(dir.path(), data.as_bytes(), OUTPUT.len()).unwrap();
    assert_eq!(result, OUTPUT);
    let workspace = dir.path().join("workspace");
    let (manifest, lock) = payload.as_bytes().split_at(MAX_BYTES);
    check_stream(&workspace.join("manifest"), manifest);
    check_stream(&workspace.join("previous"), lock);
}

#[test]
fn controller_refuses_truncation_and_accounts_for_the_entire_meter() {
    let data = frame("first".into(), Some("second"));
    let dir = tempfile::tempdir().unwrap();
    let truncated = &data.as_bytes()[..data.len() - 1];
    assert_eq!(
        run(dir.path(), truncated, OUTPUT.len()),
        Err(SandboxError::Failed)
    );
    assert!(!dir.path().join("workspace/previous").exists());
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        run(dir.path(), data.as_bytes(), OUTPUT.len() - 1),
        Err(SandboxError::InvalidArtifact)
    );
}

fn guarded(
    dir: &Path,
    manager: &str,
    manifest: &str,
    prior: Option<&str>,
    measure: bool,
) -> Result<Vec<u8>, SandboxError> {
    use super::{Job, Limits, invocation, providers, recipe};
    use crate::Update;
    use crate::sandbox::worker::tests::localize;

    let recipe = recipe(manager)?;
    let name = format!("project/{}", recipe.manifest);
    let dep = providers::extract(&name, manifest).unwrap().remove(0);
    let next = match manager {
        "cargo" => "=1.1.0",
        _ => "1.1.0",
    };
    let job = Job {
        manager: manager.into(),
        workspace: "project".into(),
        updates: vec![Update {
            dep,
            next: next.into(),
        }],
    };
    let limits = Limits {
        memory_mib: 64,
        timeout_secs: 30,
    };
    let task = invocation(
        &format!("sha256:{}", "a".repeat(64)),
        &job,
        manifest,
        prior,
        limits,
        measure,
    )?;
    let lock = recipe.lockfile;
    let resolver = format!("test ! -f {lock} || mv {lock} previous; printf verified > {lock}");
    let source = localize(task.flags.last().unwrap());
    assert_eq!(source.matches(recipe.generate).count(), 1);
    let source = source.replace(recipe.generate, &resolver);
    let mut command = Command::new("/bin/sh");
    command
        .env_clear()
        .env("HOME", "/tmp")
        .current_dir(dir)
        .args(["-c", &source]);
    supervisor::supervise(
        command,
        Instant::now() + Duration::from_secs(30),
        &Cancellation::default(),
        Some(task.input.as_bytes()),
        OUTPUT.len(),
    )
}

#[test]
fn all_guarded_recipes_preserve_frame_boundaries_and_the_optional_meter() {
    use crate::sandbox::worker::tests::install;

    let npm = r#"{"name":"fixture","dependencies":{"demo":"1.0.0"}}"#;
    let cargo = "[package]\nname='probe'\nversion='0.1.0'\n[dependencies]\ndemo='=1.0.0'\n";
    let ruby = "source 'https://rubygems.org'\ngem 'rake', '1.0.0'\n";
    for (manager, source) in [("npm", npm), ("cargo", cargo), ("bundler", ruby)] {
        let name = super::recipe(manager).unwrap().manifest;
        for prior in [None, Some(""), Some("prior\r\nλ\n$HOME")] {
            for measure in [false, true] {
                let root = tempfile::tempdir().unwrap();
                let dir = root.path();
                install(dir);
                fs::write(dir.join("cgroup.controllers"), "memory\n").unwrap();
                fs::write(dir.join("memory.peak"), "4194304\n").unwrap();
                let output = guarded(dir, manager, source, prior, measure).unwrap();
                assert_eq!(output, if measure { OUTPUT } else { b"verified" });
                let workspace = dir.join("workspace");
                let edited = fs::read_to_string(workspace.join(name)).unwrap();
                assert_eq!(edited, source.replace("1.0.0", "1.1.0"));
                let previous = workspace.join("previous");
                if let Some(data) = prior {
                    check_stream(&previous, data.as_bytes());
                } else {
                    assert!(!previous.exists());
                }
            }
        }
    }
}

#[test]
fn controller_failure_after_a_successful_resolver_discards_the_lock() {
    use crate::sandbox::worker::tests::install;
    let npm = r#"{"name":"fixture","dependencies":{"demo":"1.0.0"}}"#;
    for (name, data) in [
        ("cgroup.procs", "0\n"),
        ("cgroup.procs", "00\n1\n"),
        ("cgroup.procs", "0\n1\n23\n"),
        ("cgroup.procs", "1\n23\n"),
        ("cgroup.procs", "23\n1\n"),
        ("cgroup.procs", "1\n23"),
        ("cgroup.procs", "1"),
        ("cgroup.procs", ""),
        ("memory.events", "oom 1\noom_kill 0\n"),
        ("memory.events", "oom 0\noom_kill 1\n"),
        ("memory.events", "oom 0\noom_kill 0\noom_group_kill 1\n"),
        ("memory.events", "oom 0\noom_kill 0\noom 0\n"),
        ("memory.events", "oom_kill 0\n"),
        ("pids.events", "max 1\n"),
        ("pids.events", "max 0\nmax 0\n"),
        ("pids.events", "max 0\nmax 1"),
        ("pids.events", ""),
    ] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        install(dir);
        fs::write(dir.join(name), data).unwrap();
        assert_eq!(
            guarded(dir, "npm", npm, None, false),
            Err(SandboxError::Failed)
        );
        assert!(dir.join("workspace/package-lock.json").is_file());
    }
}

#[test]
fn invalid_guard_stops_the_combined_command_before_workspace_creation() {
    let npm = r#"{"name":"fixture","dependencies":{"demo":"1.0.0"}}"#;
    for (name, contents, measure) in [
        ("memory.max", "max\n", false),
        (".netrc", "", false),
        (".bundle/config", "", true),
        ("cargo/credentials.toml", "", false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        crate::sandbox::worker::tests::install(dir);
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
        assert_eq!(
            guarded(dir, "npm", npm, Some("prior"), measure),
            Err(SandboxError::Failed)
        );
        assert!(!dir.join("workspace").exists());
    }
}
