//! Requires a trusted, preloaded Linux image with a static /bin/busybox.
use renovo::sandbox::{Limits, run_offline};

#[test]
#[ignore = "requires rootless Podman, delegated cgroup v2 and RENOVO_TEST_IMAGE"]
fn offline_jobs_are_unprivileged_and_disposable() {
    let image =
        std::env::var("RENOVO_TEST_IMAGE").expect("set RENOVO_TEST_IMAGE to a local image ID");
    let limits = Limits {
        memory_mib: 128,
        timeout_secs: 30,
    };
    let probe = r#"
        set -eu
        test "$(/bin/busybox id -u)" = 65534
        test "$(/bin/busybox id -g)" = 65534
        test "$HOME" = /tmp
        test "$(pwd)" = /tmp

        # Check the kernel's network namespace without contacting any host.
        /bin/busybox awk 'NR > 2 { if ($1 != "lo:") exit 1; seen++ }
             END { if (seen != 1) exit 1 }' /proc/net/dev

        # Confirm actual mount types and flags rather than relying on file mode.
        /bin/busybox awk '$2 == "/" && $4 ~ /(^|,)ro(,|$)/ { root = 1 }
             $2 == "/tmp" && $3 == "tmpfs" && $4 ~ /(^|,)rw(,|$)/ { scratch = 1 }
             END { if (!root || !scratch) exit 1 }' /proc/mounts

        test ! -e renovo-job-marker
        printf '%s' isolated > renovo-job-marker
        test "$(/bin/busybox cat renovo-job-marker)" = isolated
    "#;
    // The marker survives within a job and must disappear before the next one.
    for attempt in 1..=2 {
        assert_eq!(
            run_offline(&image, &["/bin/busybox", "sh", "-c", probe], limits),
            Ok(()),
            "offline isolation probe {attempt} failed"
        );
    }
}

// Observe Renovo containers on a dedicated CI account. Never issue removal commands from
// the test. The production supervisor must clean up on its own.
fn observe(args: &[&str]) -> std::process::Output {
    use std::process::{Command, Stdio};
    let mut command = Command::new("/usr/bin/timeout");
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .current_dir("/")
        .args(["--kill-after=1s", "3s", "/usr/bin/podman"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    for key in ["HOME", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.output().expect("unable to inspect probe runtime")
}

fn find_probe(image: &str, marker: &str) -> Option<String> {
    let output = observe(&[
        "ps",
        "--no-trunc",
        "--filter",
        "name=renovo-",
        "--filter",
        "status=running",
        "--format",
        "{{.ID}} {{.ImageID}} {{.Command}}",
    ]);
    if !output.status.success() {
        return None;
    }
    let rows = std::str::from_utf8(&output.stdout).ok()?;
    probe_id(rows, image, marker)
}

fn probe_id(rows: &str, image: &str, marker: &str) -> Option<String> {
    let digest = image.strip_prefix("sha256:")?;
    let mut matches = rows.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let id = fields.next()?;
        let img = fields.next()?;
        ((img == digest || img == image) && fields.any(|word| word.contains(marker))).then_some(id)
    });
    let id = matches.next()?;
    if matches.next().is_some() || id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(id.to_owned())
}

#[test]
#[ignore = "requires rootless Podman, GNU timeout and RENOVO_TEST_IMAGE"]
fn running_busybox_is_removed_after_cancellation_and_deadline() {
    use renovo::sandbox::{Cancellation, SandboxError, run_offline_cancellable};
    use std::{
        thread,
        time::{Duration, Instant},
    };

    let image =
        std::env::var("RENOVO_TEST_IMAGE").expect("set RENOVO_TEST_IMAGE to a local image ID");
    for cancel in [true, false] {
        let marker = format!("renovo-cleanup-{}-{cancel}-probe", std::process::id());
        let limits = Limits {
            memory_mib: 128,
            timeout_secs: if cancel { 30 } else { 10 },
        };
        let token = Cancellation::default();
        let start = Instant::now();
        let (id, result) = thread::scope(|scope| {
            let worker = scope.spawn(|| {
                run_offline_cancellable(
                    &image,
                    &[
                        "/bin/busybox",
                        "sh",
                        "-c",
                        "exec /bin/busybox sleep 90",
                        &marker,
                    ],
                    limits,
                    &token,
                )
            });
            // A cold runtime can take several seconds to start. Signal only
            // after observing this exact probe, never after a fixed sleep.
            let mut id = None;
            while !worker.is_finished() && start.elapsed() < Duration::from_secs(15) {
                id = find_probe(&image, &marker);
                if id.is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
            if cancel || id.is_none() {
                token.cancel();
            }
            (id, worker.join().expect("probe thread panicked"))
        });
        let id = id.expect("never observed a running BusyBox probe");
        if cancel {
            assert_eq!(result, Err(SandboxError::Cancelled));
        } else {
            // Podman's own timeout can win over the supervisor's deadline.
            assert!(matches!(
                result,
                Err(SandboxError::TimedOut | SandboxError::Failed)
            ));
            assert!(start.elapsed() >= Duration::from_secs(u64::from(limits.timeout_secs) - 1));
        }
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            // Exit 1 means absent. Any other failure is inconclusive.
            if observe(&["container", "exists", &id]).status.code() == Some(1) {
                break;
            }
            assert!(
                Instant::now() < until,
                "could not confirm container removal"
            );
            thread::sleep(Duration::from_millis(150));
        }
    }
}

#[test]
fn observation_requires_a_unique_running_probe_for_the_requested_image() {
    let id = "a".repeat(64);
    let digest = "b".repeat(64);
    let image = format!("sha256:{digest}");
    let rows =
        format!("{id} {digest} busybox sleep probe-marker\n{id} {digest} busybox sh other\n");
    assert_eq!(probe_id(&rows, &image, "probe-marker"), Some(id.clone()));
    assert_eq!(
        probe_id(&rows.replace(&digest, &image), &image, "probe-marker"),
        Some(id.clone())
    );
    assert!(probe_id(&rows.repeat(2), &image, "probe-marker").is_none());
    assert!(probe_id(&rows, &format!("sha256:{id}"), "probe-marker").is_none());
    assert!(probe_id(&rows.replace(&id, "short"), &image, "probe-marker").is_none());
}
