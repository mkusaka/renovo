//! Offline OCI probes and lockfile generation. The supervisor owns the local image digest and
//! Podman installation. The supervisor chooses the in-image command. No host bind mounts are exposed.
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SandboxError {
    Image,
    Limits,
    Command,
    NotRootless,
    Unavailable,
    Failed,
    InvalidWorkspace,
    InvalidArtifact,
    Cancelled,
    TimedOut,
    CleanupFailed,
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub memory_mib: u32,
    pub timeout_secs: u32,
}

const PID_LIMIT: u64 = 64;
const PROBE_OUTPUT_LIMIT: usize = 128;

/// Check local ID syntax and resource bounds without launching Podman.
/// The operator must separately establish image provenance and availability.
pub fn validate_policy(image: &str, limits: Limits) -> Result<(), SandboxError> {
    let Some(hash) = image.strip_prefix("sha256:") else {
        return Err(SandboxError::Image);
    };
    if hash.len() != 64
        || !hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(SandboxError::Image);
    }
    if !(64..=4096).contains(&limits.memory_mib) || !(1..=600).contains(&limits.timeout_secs) {
        return Err(SandboxError::Limits);
    }
    Ok(())
}

fn spec(image: &str, argv: &[&str], limits: Limits) -> Result<Vec<String>, SandboxError> {
    validate_policy(image, limits)?;
    let Some((program, args)) = argv.split_first() else {
        return Err(SandboxError::Command);
    };
    if !program.starts_with('/') || argv.iter().any(|s| s.contains('\0')) {
        return Err(SandboxError::Command);
    }
    let mut flags: Vec<String> = [
        "run",
        "--rm",
        "--pull=never",
        "--network=none",
        "--no-hosts",
        "--http-proxy=false",
        "--image-volume=ignore",
        "--read-only",
        "--read-only-tmpfs=false",
        "--tmpfs=/tmp:rw,nosuid,nodev,noexec,size=32m,mode=1777",
        "--workdir=/tmp",
        "--env=HOME=/tmp",
        "--user=65534:65534",
        "--cap-drop=all",
        "--security-opt=no-new-privileges",
        "--ipc=private",
        "--pid=private",
        "--uts=private",
        "--cgroupns=private",
        "--cgroups=enabled",
        "--cpus=1",
        "--log-driver=none",
        "--sdnotify=ignore",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    flags.extend([
        format!("--pids-limit={PID_LIMIT}"),
        format!("--memory={}m", limits.memory_mib),
        format!("--memory-swap={}m", limits.memory_mib),
        format!("--timeout={}", limits.timeout_secs),
        format!("--entrypoint={program}"),
        image.to_owned(),
    ]);
    flags.extend(args.iter().map(|a| (*a).to_owned()));
    Ok(flags)
}

fn podman() -> Command {
    let mut cmd = Command::new("/usr/bin/podman");
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for key in ["HOME", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd
}

/// Run a status-only probe against a preloaded local image ID.
pub fn run_offline(image: &str, argv: &[&str], limits: Limits) -> Result<(), SandboxError> {
    run_offline_cancellable(image, argv, limits, &Cancellation::default())
}

pub fn run_offline_cancellable(
    image: &str,
    argv: &[&str],
    limits: Limits,
    cancellation: &Cancellation,
) -> Result<(), SandboxError> {
    let flags = spec(image, argv, limits)?;
    supervisor::run(flags, limits, cancellation, None, 0).map(|_| ())
}

/// Run only the fixed health probe in two disposable jobs.
/// The image ID comes from the operator, never repository configuration.
pub fn probe(image: &str) -> Result<(), SandboxError> {
    let limits = Limits {
        memory_mib: 128,
        timeout_secs: 30,
    };
    let probe = health_command(limits);
    for _ in 0..2 {
        let flags = spec(image, &["/bin/busybox", "sh", "-c", &probe], limits)?;
        let data = supervisor::run(
            flags,
            limits,
            &Cancellation::default(),
            None,
            PROBE_OUTPUT_LIMIT,
        )?;
        check_cgroup_limits(&data, limits)?;
    }
    Ok(())
}

// Use the exact worker checks before creating any files, then verify that
// no sibling survived and no resource failure occurred before reporting.
fn health_command(limits: Limits) -> String {
    let mut script = worker::preflight(limits);
    script.push_str(
        r#"
test ! -L renovo-job-marker
test ! -e renovo-job-marker
printf '%s' isolated > renovo-job-marker
test "$(/bin/busybox cat renovo-job-marker)" = isolated
"#,
    );
    script.push_str(worker::VERIFY);
    script.push_str(
        "/bin/busybox cat /sys/fs/cgroup/memory.max /sys/fs/cgroup/pids.max /sys/fs/cgroup/cpu.max\n",
    );
    script
}

/// Only the fixed health image may report limits. Parse the kernel's three
/// records without accepting unlimited, missing or ambiguous controller data.
fn check_cgroup_limits(bytes: &[u8], limits: Limits) -> Result<(), SandboxError> {
    let invalid = SandboxError::Limits;
    let text = std::str::from_utf8(bytes).map_err(|_| invalid)?;
    let mut lines = text.strip_suffix('\n').ok_or(invalid)?.split('\n');
    let positive = |value: &str| {
        if !value.bytes().all(|c| c.is_ascii_digit()) {
            return Err(invalid);
        }
        value.parse::<u64>().ok().filter(|n| *n > 0).ok_or(invalid)
    };
    let memory = positive(lines.next().ok_or(invalid)?)?;
    let pids = positive(lines.next().ok_or(invalid)?)?;
    let (quota, period) = lines
        .next()
        .and_then(|line| line.split_once(' '))
        .ok_or(invalid)?;
    // --cpus=1 allows at most one CPU's time per period. Hosts may choose
    // different periods or impose stricter limits than requested.
    if lines.next().is_some()
        || memory > u64::from(limits.memory_mib) * 1024 * 1024
        || pids > PID_LIMIT
        || positive(quota)? > positive(period)?
    {
        return Err(invalid);
    }
    Ok(())
}

fn check_host(bytes: &[u8]) -> Result<(), SandboxError> {
    use crate::unique_json::object;

    #[derive(serde::Deserialize)]
    struct Info {
        #[serde(deserialize_with = "object")]
        host: Host,
    }

    #[derive(serde::Deserialize)]
    struct Host {
        #[serde(deserialize_with = "object")]
        security: Security,
        #[serde(rename = "cgroupVersion")]
        cgroup_version: String,
    }

    #[derive(serde::Deserialize)]
    struct Security {
        rootless: bool,
    }

    let mut decoder = serde_json::Deserializer::from_slice(bytes);
    let info: Info = object(&mut decoder).map_err(|error| {
        if error.is_data() {
            SandboxError::NotRootless
        } else {
            SandboxError::Unavailable
        }
    })?;
    decoder.end().map_err(|_| SandboxError::Unavailable)?;
    if !info.host.security.rootless || info.host.cgroup_version != "v2" {
        return Err(SandboxError::NotRootless);
    }
    Ok(())
}

mod artifact;
#[cfg(target_os = "linux")]
mod deployment;
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod rake;
mod worker;
#[cfg(target_os = "linux")]
pub use deployment::check_deployment;
#[cfg(unix)]
pub mod inspection;
mod supervisor;
#[cfg(target_os = "linux")]
pub(crate) use artifact::check_worker_inputs;
pub use artifact::{
    Artifact, WorkerMemory, generate_artifact, generate_artifact_cancellable,
    generate_artifact_memory, worker_input_bytes,
};
pub use supervisor::Cancellation;

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        memory_mib: 256,
        timeout_secs: 30,
    };

    #[cfg(target_os = "linux")]
    #[test]
    fn health_probe_requires_clean_worker_before_and_after_marker() {
        use std::fs;

        let script = worker::tests::localize(&health_command(LIMITS))
            .replace("/bin/busybox cat", "/bin/cat");
        for (name, contents, marker, success) in [
            ("cgroup.procs", "0\n1\n", true, true),
            ("route", "Iface Destination\neth0 0\n", false, false),
            ("memory.swap.max", "max\n", false, false),
            ("memory.max", "268435457\n", false, false),
            ("cgroup.procs", "1\n2\n", true, false),
            ("memory.events", "oom 0\noom_kill 1\n", true, false),
            ("pids.events", "max 1\n", true, false),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path();
            worker::tests::install(root);
            fs::write(root.join(name), contents).unwrap();
            let result = Command::new("/bin/sh")
                .env_clear()
                .env("HOME", "/tmp")
                .current_dir(root)
                .args(["-c", &script])
                .output()
                .unwrap();
            assert_eq!(root.join("renovo-job-marker").is_file(), marker, "{name}");
            assert_eq!(result.status.success(), success, "{name}");
            assert!(result.stderr.is_empty());
            if success {
                assert_eq!(result.stdout, b"67108864\n64\n100000 100000\n");
                assert_eq!(check_cgroup_limits(&result.stdout, LIMITS), Ok(()));
            } else {
                assert!(result.stdout.is_empty());
            }
        }
    }

    #[test]
    fn finite_cgroup_limits_accept_stricter_caps_and_alternate_periods() {
        for records in [
            b"268435456\n64\n100000 100000\n".as_slice(),
            b"134217728\n32\n10000 20000\n",
        ] {
            assert_eq!(check_cgroup_limits(records, LIMITS), Ok(()));
        }
    }

    #[test]
    fn cgroup_probe_rejects_missing_unlimited_and_over_budget_controls() {
        for records in [
            "max\n64\n100000 100000\n",
            "268435456\nmax\n100000 100000\n",
            "268435456\n64\nmax 100000\n",
            "268435457\n64\n100000 100000\n",
            "268435456\n65\n100000 100000\n",
            "268435456\n64\n100001 100000\n",
            "268435456\n64\n0 10000\n",
            "268435456\n64\n10000 0\n",
            "268435456\n64\n10000 20000\nextra\n",
            "268435456\n64\n10000 20000 0\n",
            "268435456\n64\n",
            "268435456\n64\n10000 20000",
            "18446744073709551616\n64\n100000 100000\n",
            "+1\n64\n100000 100000\n",
        ] {
            assert_eq!(
                check_cgroup_limits(records.as_bytes(), LIMITS),
                Err(SandboxError::Limits)
            );
        }
    }

    #[test]
    fn check_structured_rootless_status() {
        let host = br#"{"host":{"security":{"rootless":true},"cgroupVersion":"v2"}}"#;
        assert_eq!(check_host(host), Ok(()));
        let extended = br#"{"extra":[],"host":{"cgroupVersion":"v2","cpus":2,"security":{"rootless":true,"other":{}}}}"#;
        assert_eq!(check_host(extended), Ok(()));
        for rejected in [
            r#"{"host":{"security":{"rootless":false,"rootless":true},"cgroupVersion":"v2"}}"#,
            r#"{"host":{"security":{"rootless":false,"root\u006cess":true},"cgroupVersion":"v2"}}"#,
            r#"{"host":{"security":{"rootless":true},"cgroupVersion":"v1","cgroupVersio\u006e":"v2"}}"#,
            r#"{"host":{"security":{"rootless":false},"securit\u0079":{"rootless":true},"cgroupVersion":"v2"}}"#,
            r#"{"host":{"security":{"rootless":false},"cgroupVersion":"v2"},"ho\u0073t":{"security":{"rootless":true},"cgroupVersion":"v2"}}"#,
            r#"[{"security":{"rootless":true},"cgroupVersion":"v2"}]"#,
            r#"{"host":[{"rootless":true},"v2"]}"#,
            r#"{"host":{"security":[true],"cgroupVersion":"v2"}}"#,
            r#"{"host":{"security":{"rootless":true},"cgroupVersion":"v2"}}{}"#,
            r#"{"host":{"security":{"rootless":false},"cgroupVersion":"v2"}}"#,
            r#"{"host":{"security":{"rootless":true},"cgroupVersion":"v1"}}"#,
            r#"{"host":{}}"#,
            "oops",
        ] {
            assert!(check_host(rejected.as_bytes()).is_err());
        }
    }

    #[test]
    fn repository_arguments_cannot_add_host_flags() {
        let image = format!("sha256:{}", "a".repeat(64));
        let flags = spec(&image, &["/bin/true", "--network=host"], LIMITS).unwrap();
        assert_eq!(flags[flags.len() - 2], image);
        assert_eq!(flags.last().unwrap(), "--network=host");
        let runtime = &flags[..flags.len() - 2];
        for required in [
            "--network=none",
            "--pull=never",
            "--cap-drop=all",
            "--read-only",
            "--user=65534:65534",
            "--security-opt=no-new-privileges",
            "--cgroupns=private",
            "--cgroups=enabled",
            "--pids-limit=64",
            "--memory=256m",
            "--memory-swap=256m",
            "--cpus=1",
            "--timeout=30",
            "--http-proxy=false",
            "--log-driver=none",
        ] {
            assert!(runtime.iter().any(|f| f == required));
        }
        assert!(
            runtime
                .iter()
                .all(|f| !f.starts_with("--volume") && !f.starts_with("--mount"))
        );
    }

    #[test]
    fn rejects_unpinned_images_and_unbounded_execution() {
        let image = format!("sha256:{}", "0".repeat(64));
        assert_eq!(
            spec("latest", &["/bin/true"], LIMITS),
            Err(SandboxError::Image)
        );
        assert_eq!(
            spec(&image, &["--privileged"], LIMITS),
            Err(SandboxError::Command)
        );
        for limits in [
            Limits {
                memory_mib: 0,
                ..LIMITS
            },
            Limits {
                timeout_secs: 0,
                ..LIMITS
            },
        ] {
            assert_eq!(
                spec(&image, &["/bin/true"], limits),
                Err(SandboxError::Limits)
            );
        }
    }
}
