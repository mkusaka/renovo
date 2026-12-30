//! Opt-in cgroup v2 diagnostics from a trusted offline worker image.
use super::{
    Artifact, Cancellation, Job, Limits, MAX_BYTES, SandboxError, admit, invocation, read_result,
    supervisor,
};

/// Read after the package manager has exited and the lock has been streamed.
/// A missing control terminates the trusted shell under the existing set -e.
pub(super) const TRAILER: &str = r#"
test -f /sys/fs/cgroup/cgroup.controllers
IFS= read -r maximum < /sys/fs/cgroup/memory.max
IFS= read -r peak < /sys/fs/cgroup/memory.peak
printf '\000RENOVO-MEMORY/1\n%s\n%s\n' "$maximum" "$peak"
"#;

/// Values reported by the worker. Neither field is process RSS or a
/// security attestation. A transient peak can exceed the memory limit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
pub struct WorkerMemory {
    pub maximum_bytes: u64,
    pub peak_bytes: u64,
}

fn split(bytes: &mut Vec<u8>, limits: Limits) -> Result<WorkerMemory, SandboxError> {
    let bad = SandboxError::Limits;
    let sep = bytes.iter().position(|&b| b == 0).ok_or(bad)?;
    let frame = bytes[sep..]
        .strip_prefix(b"\0RENOVO-MEMORY/1\n")
        .and_then(|v| v.strip_suffix(b"\n"))
        .ok_or(bad)?;
    let (maximum, peak) = std::str::from_utf8(frame)
        .ok()
        .and_then(|s| s.split_once('\n'))
        .ok_or(bad)?;
    let positive = |n: &str| {
        if n.starts_with('0') || !n.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad);
        }
        n.parse::<u64>().map_err(|_| bad)
    };
    let maximum_bytes = positive(maximum)?;
    let peak_bytes = positive(peak)?;
    if sep == 0 || maximum_bytes > u64::from(limits.memory_mib) * 1024 * 1024 {
        return Err(bad);
    }
    bytes.truncate(sep);
    Ok(WorkerMemory {
        maximum_bytes,
        peak_bytes,
    })
}

/// The diagnostic trailer counts against both the stream and batch limits.
/// Reject the entire result when either kernel control is unavailable.
pub fn generate_artifact_memory(
    image: &str,
    job: &Job,
    manifest: &str,
    previous_lock: Option<&str>,
    limits: Limits,
    cancellation: &Cancellation,
) -> Result<(Artifact, WorkerMemory), SandboxError> {
    cancellation.check()?;
    let task = invocation(image, job, manifest, previous_lock, limits, true)?;
    let mut bytes = supervisor::run(
        task.flags,
        limits,
        cancellation,
        Some(task.input.as_bytes()),
        MAX_BYTES,
    )?;
    admit(task.input, cancellation, || {
        let measurement = split(&mut bytes, limits)?;
        let artifact = Artifact {
            path: task.path,
            content: read_result::<false>(job, manifest, bytes)?,
        };
        Ok((artifact, measurement))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const LIMITS: Limits = Limits {
        memory_mib: 64,
        timeout_secs: 30,
    };
    #[test]
    fn measurement_requires_two_positive_controls_and_exact_framing() {
        let mut sample = b"lock\n\0RENOVO-MEMORY/1\n67108864\n8192\n".to_vec();
        assert_eq!(
            split(&mut sample, LIMITS),
            Ok(WorkerMemory {
                maximum_bytes: 67108864,
                peak_bytes: 8192
            })
        );
        assert_eq!(sample, b"lock\n");
        for record in [
            "lock",
            "lock\0RENOVO-MEMORY/2\n1\n1\n",
            "lock\0RENOVO-MEMORY/1\nmax\n1\n",
            "lock\0RENOVO-MEMORY/1\n67108865\n1\n",
            "lock\0RENOVO-MEMORY/1\n1\n0\n",
            "lock\0RENOVO-MEMORY/1\n1\n+1\n",
            "lock\0RENOVO-MEMORY/1\n1\n1",
            "lock\0RENOVO-MEMORY/1\n1\n1\n1\n",
            "lock\0RENOVO-MEMORY/1\n1\n18446744073709551616\n",
            "\0RENOVO-MEMORY/1\n1\n1\n",
            "lock\0extra\0RENOVO-MEMORY/1\n1\n1\n",
        ] {
            assert_eq!(
                split(&mut record.as_bytes().to_vec(), LIMITS),
                Err(SandboxError::Limits)
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn shell_measurement_cannot_succeed_without_memory_peak() {
        use std::{fs, process::Command};
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("cgroup.controllers"), "memory\n").unwrap();
        fs::write(root.path().join("memory.max"), "67108864\n").unwrap();
        let script = format!(
            "set -eu\nprintf 'lock'\n{}",
            TRAILER.replace("/sys/fs/cgroup/", "./")
        );
        let run = || {
            Command::new("/bin/sh")
                .env_clear()
                .current_dir(root.path())
                .args(["-c", &script])
                .output()
                .unwrap()
        };
        let missing = run();
        assert!(!missing.status.success());
        assert_eq!(missing.stdout, b"lock");
        fs::write(root.path().join("memory.peak"), "4194304\n").unwrap();
        let mut result = run();
        assert!(result.status.success());
        let reading = split(&mut result.stdout, LIMITS).unwrap();
        assert_eq!(reading.peak_bytes, 4194304);
        assert_eq!(result.stdout, b"lock");
    }
}
