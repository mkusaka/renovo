//! Requires a trusted, preloaded Linux image with a static /bin/busybox.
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
while test "$i" -lt 12; do
    test ! -e "/tmp/$2";
    test "$(/bin/busybox cat /tmp/workspace/owner)" = "$1";
    /bin/busybox sleep 1;
    i=$((i+1));
done
"#;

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
                timeout_secs: 40,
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
            if let Some(rows) = running_probes()
                && let Some(a) = probe_id(&rows, image, &npm)
                && let Some(b) = probe_id(&rows, image, &bundler)
                && a != b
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
        "concurrent offline isolation test failed: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "child harness did not run the requested probe"
    );
}
