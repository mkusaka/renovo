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
    let mut source = script(&fake, true);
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
