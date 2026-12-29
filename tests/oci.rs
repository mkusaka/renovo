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
