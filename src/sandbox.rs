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
}

#[derive(Clone, Copy)]
pub struct Limits {
    pub memory_mib: u32,
    pub timeout_secs: u32,
}

fn spec(image: &str, argv: &[&str], limits: Limits) -> Result<Vec<String>, SandboxError> {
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
        "--pids-limit=64",
        "--cpus=1",
        "--log-driver=none",
        "--sdnotify=ignore",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    flags.extend([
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

/// Run a status-only probe against a preloaded local image ID. Never fall back
/// to native execution. The runtime timer bounds the container, not Podman startup.
pub fn run_offline(image: &str, argv: &[&str], limits: Limits) -> Result<(), SandboxError> {
    let flags = spec(image, argv, limits)?;
    require_rootless()?;
    let status = podman()
        .args(flags)
        .status()
        .map_err(|_| SandboxError::Unavailable)?;
    if status.success() {
        Ok(())
    } else {
        Err(SandboxError::Failed)
    }
}

fn require_rootless() -> Result<(), SandboxError> {
    let info = podman()
        .args(["info", "--format", "json"])
        .stdout(Stdio::piped())
        .output()
        .map_err(|_| SandboxError::Unavailable)?;
    if !info.status.success() {
        return Err(SandboxError::Unavailable);
    }
    check_host(&info.stdout)
}

fn check_host(bytes: &[u8]) -> Result<(), SandboxError> {
    let info: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| SandboxError::Unavailable)?;
    let host = &info["host"];
    if host["security"]["rootless"] != true || host["cgroupVersion"] != "v2" {
        return Err(SandboxError::NotRootless);
    }
    Ok(())
}

mod artifact;
pub use artifact::{Artifact, generate_artifact};

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        memory_mib: 256,
        timeout_secs: 30,
    };

    #[test]
    fn check_structured_rootless_status() {
        let host = br#"{"host":{"security":{"rootless":true},"cgroupVersion":"v2"}}"#;
        assert_eq!(check_host(host), Ok(()));
        for rejected in [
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
