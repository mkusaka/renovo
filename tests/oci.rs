//! Requires a trusted, preloaded Linux image with a static /bin/busybox.
#[cfg(target_os = "linux")]
#[path = "support/clean_exec.rs"]
mod clean_exec;

use renovo::sandbox::Limits;

#[test]
#[ignore = "requires rootless Podman, delegated cgroup v2 and RENOVO_TEST_IMAGE"]
fn offline_jobs_are_unprivileged_and_disposable() {
    let image =
        std::env::var("RENOVO_TEST_IMAGE").expect("set RENOVO_TEST_IMAGE to a local image ID");
    assert_eq!(renovo::sandbox::probe(&image), Ok(()));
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

fn running_probes() -> Option<String> {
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
    String::from_utf8(output.stdout).ok()
}

fn find_probe(image: &str, marker: &str) -> Option<String> {
    probe_id(&running_probes()?, image, marker)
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
        confirm_absent(&id);
    }
    // Start the batch after the single-worker checks to limit concurrent
    // Podman startups when the ignored tests run on small CI hosts.
    cancel_running_batch(&image);
}

fn confirm_absent(id: &str) {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        // Exit 1 means absent. Any other failure is inconclusive.
        if observe(&["container", "exists", id]).status.code() == Some(1) {
            break;
        }
        assert!(
            Instant::now() < until,
            "could not confirm container removal"
        );
        thread::sleep(Duration::from_millis(150));
    }
}

fn cancel_running_batch(image: &str) {
    use renovo::sandbox::{Cancellation, SandboxError, run_offline_cancellable};
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let stop = Cancellation::default();
    let npm = format!("renovo-stop-{}-npm", std::process::id());
    let bundler = format!("renovo-stop-{}-bundler", std::process::id());
    let run = |marker: &str, lease: Cancellation| {
        run_offline_cancellable(
            image,
            &[
                "/bin/busybox",
                "sh",
                "-c",
                "exec /bin/busybox sleep 90",
                marker,
            ],
            Limits {
                memory_mib: 128,
                timeout_secs: 45,
            },
            &lease,
        )
    };
    let (ids, first, second) = thread::scope(|scope| {
        let a = stop.clone();
        let b = stop.clone();
        let one = scope.spawn(|| run(&npm, a));
        let two = scope.spawn(|| run(&bundler, b));
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut ids = None;
        while !one.is_finished() && !two.is_finished() && Instant::now() < deadline {
            ids = running_probes().and_then(|rows| pair_ids(&rows, image, &npm, &bundler));
            if ids.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }
        // Cancel even after an inconclusive observation, then join both
        // supervisors before checking either result.
        stop.cancel();
        (ids, one.join(), two.join())
    });
    let (a, b) = ids.expect("batch did not enter running state");
    confirm_absent(&a);
    confirm_absent(&b);
    assert_eq!(first.unwrap(), Err(SandboxError::Cancelled));
    assert_eq!(second.unwrap(), Err(SandboxError::Cancelled));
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

// Both probes claim the same absolute directory with an exclusive mkdir.
// They leave all files in place until the supervisor destroys the containers.
// A failed kernel network check never generates external traffic.
const PAIR_SCRIPT: &str = r#"
set -eu;
test "$HOME" = /tmp;
test "$(pwd)" = /tmp;
test -z "${RENOVO_TEST_IMAGE+x}${RENOVO_TEST_PAIR_CHILD+x}";
test -z "${NPM_TOKEN+x}${BUNDLE_GEMS__EXAMPLE__INVALID+x}";
test -z "${HTTP_PROXY+x}${HTTPS_PROXY+x}${http_proxy+x}${https_proxy+x}";
/bin/busybox awk 'NR > 2 {if ($1 != "lo:") exit 1; seen++} END {if (seen != 1) exit 1}' /proc/net/dev;
/bin/busybox awk 'NR > 1 && $1 != "lo" {exit 1}' /proc/net/route;
if test -e /proc/net/ipv6_route; then
    /bin/busybox awk '$NF != "lo" {exit 1}' /proc/net/ipv6_route;
fi;
/bin/busybox mkdir /tmp/workspace;
printf '%s' "$1" > /tmp/workspace/owner;
printf '%s' "$1" > "/tmp/$1";
i=0;
while test "$i" -lt 20; do
    test ! -e "/tmp/$2";
    test "$(/bin/busybox cat /tmp/workspace/owner)" = "$1";
    /bin/busybox sleep 1;
    i=$((i+1));
done
"#;

fn pair_ids(rows: &str, image: &str, first: &str, second: &str) -> Option<(String, String)> {
    let a = probe_id(rows, image, first)?;
    let b = probe_id(rows, image, second)?;
    (a != b).then_some((a, b))
}

#[test]
fn overlap_requires_distinct_unique_ids_in_one_snapshot() {
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let digest = "c".repeat(64);
    let image = format!("sha256:{digest}");
    let first = format!("{a} {digest} busybox sh pair-npm");
    let second = format!("{b} {digest} busybox sh pair-bundler");
    let observed = |rows: &str| pair_ids(rows, &image, "pair-npm", "pair-bundler").is_some();
    assert!(observed(&format!("{first}\n{second}")));
    assert!(!observed(&first));
    assert!(!observed(&format!("{first} pair-bundler")));
    assert!(!observed(&format!("{first}\n{second}\n{second}")));
}

fn concurrent_pair(image: &str) {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    // A single-line command keeps the Podman ps observation unambiguous.
    let script = PAIR_SCRIPT.replace('\n', " ");
    let npm = format!("renovo-pair-{}-npm", std::process::id());
    let bundler = format!("renovo-pair-{}-bundler", std::process::id());
    let run = |marker: &str, own: &str, other: &str| {
        renovo::sandbox::run_offline(
            image,
            &["/bin/busybox", "sh", "-c", &script, marker, own, other],
            Limits {
                memory_mib: 128,
                timeout_secs: 55,
            },
        )
    };
    thread::scope(|scope| {
        let first = scope.spawn(|| run(&npm, "package.json", "Gemfile"));
        let second = scope.spawn(|| run(&bundler, "Gemfile", "package.json"));
        let start = Instant::now();
        let mut overlap = false;
        while !first.is_finished()
            && !second.is_finished()
            && start.elapsed() < Duration::from_secs(30)
        {
            if running_probes().is_some_and(|rows| pair_ids(&rows, image, &npm, &bundler).is_some())
            {
                overlap = true;
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }
        let npm_result = first.join().expect("npm probe panicked");
        let bundler_result = second.join().expect("Bundler probe panicked");
        assert_eq!(npm_result, Ok(()), "npm isolation probe failed");
        assert_eq!(bundler_result, Ok(()), "Bundler isolation probe failed");
        assert!(
            overlap,
            "did not observe both jobs in the same running snapshot"
        );
    });
}

#[test]
#[ignore = "requires rootless Podman, GNU timeout and RENOVO_TEST_IMAGE"]
fn concurrent_offline_jobs_have_private_writes_and_no_ambient_credentials() {
    use std::process::{Command, Stdio};

    let image =
        std::env::var("RENOVO_TEST_IMAGE").expect("set RENOVO_TEST_IMAGE to a local image ID");
    if std::env::var_os("RENOVO_TEST_PAIR_CHILD").is_some() {
        for name in [
            "NPM_TOKEN",
            "BUNDLE_GEMS__EXAMPLE__INVALID",
            "HTTP_PROXY",
            "HTTPS_PROXY",
        ] {
            assert!(
                std::env::var_os(name).is_some(),
                "missing synthetic probe environment"
            );
        }
        return concurrent_pair(&image);
    }

    // Re-exec only this test so parallel tests never receive our synthetic
    // values and no process-wide environment mutation is needed.
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .current_dir("/")
        .env("PATH", "/usr/bin:/bin")
        .env("RENOVO_TEST_PAIR_CHILD", "1")
        .env("RENOVO_TEST_IMAGE", image)
        .env("NPM_TOKEN", "fixture-npm")
        .env("BUNDLE_GEMS__EXAMPLE__INVALID", "fixture-bundler")
        .env("HTTP_PROXY", "http://proxy.invalid")
        .env("HTTPS_PROXY", "http://proxy.invalid")
        .args([
            "--ignored",
            "--exact",
            "concurrent_offline_jobs_have_private_writes_and_no_ambient_credentials",
            "--test-threads=1",
        ])
        .stdin(Stdio::null());
    for key in ["HOME", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let output = command
        .output()
        .expect("could not launch isolated probe harness");
    assert!(
        output.status.success(),
        "concurrent offline isolation test failed"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "child harness did not run the requested probe"
    );
}

#[cfg(target_os = "linux")]
fn recovery_status(directory: &std::path::Path, counts: Option<(usize, usize)>) -> bool {
    use std::process::Stdio;
    let mut command = clean_exec::command();
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .arg("sandbox-status")
        .arg(directory)
        .stdin(Stdio::null());
    for key in ["HOME", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let Ok(output) = command.output() else {
        return false;
    };
    let Some((absent, running)) = counts else {
        return output.status.code() == Some(1)
            && output.stdout.is_empty()
            && output.stderr == b"renovo: launch ledger unavailable\n";
    };
    output.status.success()
        && output.stderr.is_empty()
        && serde_json::from_slice::<serde_json::Value>(&output.stdout).ok()
            == Some(serde_json::json!({
                "schema": 1, "absent": absent, "running": running, "paused": 0, "exited": 0, "other": 0,
            }))
}

#[cfg(target_os = "linux")]
#[test]
fn status_process_requires_the_supervisor_to_release_the_ledger() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let ledger = renovo::sandbox::inspection::Ledger::open(dir.path()).unwrap();
    assert!(recovery_status(dir.path(), None));
    drop(ledger);
    assert!(recovery_status(dir.path(), Some((0, 0))));
}

#[cfg(all(target_os = "linux", panic = "unwind"))]
#[test]
fn interrupted_dispatch_keeps_recovery_reads_but_no_writer() {
    use renovo::sandbox::{
        SandboxError,
        inspection::{Ledger, Tracked},
    };
    use std::{fs, os::unix::fs::PermissionsExt};

    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let ledger = Ledger::open(dir.path()).unwrap();
    let image = format!("sha256:{}", "7".repeat(64));
    let entry = Tracked {
        name: "renovo-aabbccddeeff001122334455",
        image: &image,
        id: None,
    };
    let interrupted = std::panic::catch_unwind(|| {
        let batch = ledger.reserve_dispatch().unwrap();
        batch.record(entry).unwrap();
        panic!("synthetic coordinator interruption");
    });
    assert!(interrupted.is_err());
    let saved = ledger.entries().unwrap();
    assert!(saved.len() == 1 && saved.get(entry.name) == Some(&image));
    assert!(matches!(
        ledger.reserve_dispatch(),
        Err(SandboxError::Unavailable)
    ));
    assert_eq!(
        ledger.record(Tracked {
            name: "renovo-bbccddeeff00112233445566",
            ..entry
        }),
        Err(SandboxError::Unavailable)
    );
    drop(ledger);

    // Reopening clears the process-local poison, not the durable evidence.
    let reopened = Ledger::open(dir.path()).unwrap();
    assert!(matches!(
        reopened.reserve_dispatch(),
        Err(SandboxError::Command)
    ));
    assert!(reopened.entries().unwrap() == saved);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires rootless Podman, GNU timeout and RENOVO_TEST_IMAGE"]
fn interrupted_supervisor_leaves_a_readable_record_until_runtime_cleanup() {
    use renovo::sandbox::{
        Cancellation,
        inspection::{
            Ledger, Observation, State, Tracked, inspect_registered, run_tracked_offline,
        },
    };
    use std::{
        fs,
        os::unix::{fs::PermissionsExt, process::ExitStatusExt},
        path::Path,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    const CHILD: &str = "RENOVO_TEST_RECOVERY_LEDGER";
    const RETRY: &str = "RENOVO_TEST_RECOVERY_RETRY";
    let image =
        std::env::var("RENOVO_TEST_IMAGE").expect("set RENOVO_TEST_IMAGE to a local image ID");
    let marker = |pid| format!("renovo-recovery-{pid}-probe");

    if let Some(path) = std::env::var_os(CHILD) {
        let ledger = Ledger::open(Path::new(&path)).unwrap();
        let batch = ledger.reserve_dispatch().unwrap();
        let limits = Limits {
            memory_mib: 128,
            timeout_secs: 75,
        };
        let job = ["/bin/busybox", "true"];
        if std::env::var_os(RETRY).is_some() {
            run_tracked_offline(&image, &job, limits, &Cancellation::default(), |entry| {
                batch.record(entry)
            })
            .unwrap();
            return;
        }
        // Preserve one real durable intent cancelled before Podman run.
        let cancelled = Cancellation::default();
        assert_eq!(
            run_tracked_offline(&image, &job, limits, &cancelled, |entry| {
                batch.record(entry)?;
                cancelled.cancel();
                Ok(())
            }),
            Err(renovo::sandbox::SandboxError::Cancelled)
        );
        // No inherited pipes to keep the controller waiting after this
        // process dies. The attached Podman client and --rm remain alive.
        run_tracked_offline(
            &image,
            &[
                "/bin/busybox",
                "sh",
                "-c",
                "exec /bin/busybox sleep 30",
                &marker(std::process::id()),
            ],
            limits,
            &Cancellation::default(),
            |entry| batch.record(entry),
        )
        .unwrap();
        return;
    }

    let ledger_dir = tempfile::tempdir().unwrap();
    fs::set_permissions(ledger_dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    // A killed supervisor cannot drop its scratch directory. Keep that
    // scratch under a separate directory owned by the outer test process.
    let scratch = tempfile::tempdir().unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TMPDIR", scratch.path())
        .env(CHILD, ledger_dir.path())
        .env("RENOVO_TEST_IMAGE", &image)
        .args([
            "--ignored",
            "--exact",
            "interrupted_supervisor_leaves_a_readable_record_until_runtime_cleanup",
            "--test-threads=1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for key in ["HOME", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut supervisor = command
        .spawn()
        .expect("could not start the isolated supervisor");
    let marker = marker(supervisor.id());
    let startup = Instant::now() + Duration::from_secs(35);
    let id = loop {
        if let Some(id) = find_probe(&image, &marker) {
            break Some(id);
        }
        if Instant::now() >= startup || supervisor.try_wait().unwrap().is_some() {
            break None;
        }
        thread::sleep(Duration::from_millis(200));
    };
    let Some(id) = id else {
        // Without a positive match, allow the bounded job to complete under
        // its own supervisor rather than interrupting an unidentified job.
        let _ = supervisor.wait();
        panic!("never observed the dedicated recovery probe");
    };
    let refused = recovery_status(ledger_dir.path(), None);
    let interrupted = supervisor.kill().is_ok();
    let exit = supervisor.wait().expect("could not reap probe supervisor");

    // A new process can reopen the durable record without knowing the ID.
    // Require agreement with the independent pre-interruption observation.
    let mixed = recovery_status(ledger_dir.path(), Some((1, 1)));
    let inspected = (|| {
        let ledger = Ledger::open(ledger_dir.path()).ok()?;
        let records = ledger.entries().ok()?;
        if records.len() != 2 || records.values().any(|stored| stored != &image) {
            return None;
        }
        let report = ledger.inspect().ok()?;
        let (name, _) = report.iter().find(|(_, observation)| {
            matches!(observation,Observation::Present{id:seen,state:State::Running} if seen==&id)
        })?;
        let pinned = inspect_registered(&[Tracked {
            name,
            image: &image,
            id: Some(&id),
        }])
        .ok()?;
        if !matches!(pinned.as_slice(),[Observation::Present{id:seen,state:State::Running}] if seen==&id)
        {
            return None;
        }
        Some(records)
    })();

    // Always wait for the finite sleep and Podman's auto-removal, including
    // when an observation failed. There is no test-side removal command.
    let cleanup = Instant::now() + Duration::from_secs(85);
    loop {
        if observe(&["container", "exists", &id]).status.code() == Some(1) {
            break;
        }
        assert!(
            Instant::now() < cleanup,
            "runtime did not remove the bounded recovery probe"
        );
        thread::sleep(Duration::from_millis(500));
    }
    assert!(
        interrupted && exit.signal() == Some(9),
        "supervisor exited before interruption"
    );
    assert!(refused, "status accepted an active supervisor ledger");
    assert!(
        mixed,
        "fresh status process did not see the surviving job and stale intent"
    );
    let saved = inspected.expect("reopened ledger did not identify the surviving job");
    let reopened = Ledger::open(ledger_dir.path()).unwrap();
    assert!(matches!(
        reopened.reserve_dispatch(),
        Err(renovo::sandbox::SandboxError::Command)
    ));
    assert!(
        reopened.entries().unwrap() == saved,
        "inspection modified the private record"
    );
    let after = reopened.inspect().unwrap();
    assert_eq!(after.len(), 2);
    assert!(after.values().all(|state| *state == Observation::Absent));
    drop(reopened);
    assert!(recovery_status(ledger_dir.path(), Some((2, 0))));

    // Start a fresh supervisor on a separate ledger. Never replay old records.
    let retry = tempfile::tempdir().unwrap();
    fs::set_permissions(retry.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let status = command
        .env(CHILD, retry.path())
        .env(RETRY, "1")
        .status()
        .unwrap();
    assert!(status.success(), "fresh supervisor failed");
    let removal = Instant::now() + Duration::from_secs(15);
    while !recovery_status(retry.path(), Some((1, 0))) {
        assert!(Instant::now() < removal, "retry was not removed");
        thread::sleep(Duration::from_millis(250));
    }
    let entries = Ledger::open(retry.path()).unwrap().entries().unwrap();
    assert!(
        entries.len() == 1
            && entries
                .iter()
                .all(|(name, pinned)| pinned == &image && !saved.contains_key(name))
    );
    assert!(Ledger::open(ledger_dir.path()).unwrap().entries().unwrap() == saved);
}
