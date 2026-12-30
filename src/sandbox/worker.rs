//! Run fixed checks before the artifact bridge consumes any input.
use super::{Limits, PID_LIMIT};

// No arguments, environment or policy text are interpolated into this script.
// Read the status of the shell itself, including its effective and saved IDs.
pub(super) const CHECK: &str = r#"
set -eu
test "$HOME" = /tmp
test "$(pwd)" = /tmp
uid=0 gid=0 caps=0 restricted=0
while read -r key a b c d tail; do
    case "$key" in
        Uid:) test "$a $b $c $d" = "65534 65534 65534 65534"; uid=1 ;;
        Gid:) test "$a $b $c $d" = "65534 65534 65534 65534"; gid=1 ;;
        CapEff:) test "$a" = 0000000000000000; caps=1 ;;
        NoNewPrivs:) test "$a" = 1; restricted=1 ;;
    esac
done < /proc/self/status
test "$uid$gid$caps$restricted" = 1111
lo=0
while read -r iface tail; do
    case "$iface" in
        lo:) lo=1 ;;
        *:) exit 1 ;;
    esac
done < /proc/net/dev
test "$lo" = 1
root=0 scratch=0 unified=0
while read -r device point kind options tail; do
    case "$point,$kind,$options," in
        /,*,ro,*) root=1 ;;
        /tmp,tmpfs,rw,*) scratch=1 ;;
        /sys/fs/cgroup,cgroup2,*) unified=1 ;;
    esac
done < /proc/mounts
test "$root$scratch$unified" = 111
"#;

// Only numeric supervisor policy limits enter the script. Keep the
// checks in a separate shell scope with no access to the input frame.
pub(super) fn preflight(limits: Limits) -> String {
    let memory = u64::from(limits.memory_mib) * 1024 * 1024;
    format!(
        r#"set -eu
(
{CHECK}
bounded() {{
    case "$1" in ''|*[!0-9]*|0*) exit 1 ;; esac
    test "$1" -le "$2"
}}
IFS= read -r memory < /sys/fs/cgroup/memory.max
IFS= read -r tasks < /sys/fs/cgroup/pids.max
IFS= read -r cpu < /sys/fs/cgroup/cpu.max
bounded "$memory" {memory}
bounded "$tasks" {PID_LIMIT}
case "$cpu" in *" "*) ;; *) exit 1 ;; esac
period=${{cpu#* }}
case "$period" in ''|*[!0-9]*|0*) exit 1 ;; esac
bounded "${{cpu%% *}}" "$period"
) </dev/null
"#
    )
}

#[cfg(all(test, target_os = "linux"))]
pub(super) mod tests {
    use super::*;
    use std::{fs, process::Command};
    const STATUS: &str = "Uid: 65534 65534 65534 65534\nGid: 65534 65534 65534 65534\nCapEff: 0000000000000000\nNoNewPrivs: 1\n";
    const MOUNTS: &str = "root / overlay ro 0 0\nscratch /tmp tmpfs rw,noexec 0 0\nctrl /sys/fs/cgroup cgroup2 ro 0 0\n";

    pub(crate) fn install(root: &std::path::Path) -> [(&'static str, &'static str); 6] {
        let inputs = [
            ("status", STATUS),
            ("mounts", MOUNTS),
            ("dev", "lo: 0\n"),
            ("memory.max", "67108864\n"),
            ("pids.max", "64\n"),
            ("cpu.max", "100000 100000\n"),
        ];
        for (name, data) in inputs {
            fs::write(root.join(name), data).unwrap();
        }
        inputs
    }

    pub(crate) fn localize(source: &str) -> String {
        let source = source
            .replace("/proc/self/status", "./status")
            .replace("/proc/net/dev", "./dev")
            .replace("/proc/mounts", "./mounts")
            .replace("/sys/fs/cgroup/", "\"$controls\"/")
            .replace("$(pwd)", "/tmp");
        format!("controls=$PWD\n{source}")
    }

    #[test]
    fn artifact_guard_denies_invalid_state_before_the_input_bridge() {
        let root = tempfile::tempdir().unwrap();
        let source = preflight(Limits {
            memory_mib: 64,
            timeout_secs: 30,
        });
        let command = format!("{}\nprintf entered", localize(&source));
        let run = |expected| {
            let result = Command::new("/bin/sh")
                .env_clear()
                .env("HOME", "/tmp")
                .args(["-c", &command])
                .current_dir(root.path())
                .output()
                .unwrap();
            assert_eq!(result.status.success(), expected);
            if expected {
                assert_eq!(result.stdout, b"entered");
            } else {
                assert!(result.stdout.is_empty());
            }
        };
        let inputs = install(root.path());
        run(true);
        for (name, bad) in [
            ("status", STATUS.replace("NoNewPrivs: 1", "NoNewPrivs: 0")),
            ("status", STATUS.replace("65534", "0")),
            (
                "status",
                STATUS.replace("0000000000000000", "0000000000000001"),
            ),
            ("mounts", MOUNTS.replace("overlay ro", "overlay rw")),
            ("mounts", MOUNTS.replace("tmpfs", "overlay")),
            ("dev", "lo: 0\neth0: 0\n".into()),
            ("memory.max", "67108865\n".into()),
            ("memory.max", "max\n".into()),
            ("pids.max", "65\n".into()),
            ("pids.max", "0\n".into()),
            ("cpu.max", "max 100000\n".into()),
            ("cpu.max", "100001 100000\n".into()),
            ("cpu.max", "100000\n".into()),
            ("cpu.max", "100 100 100\n".into()),
        ] {
            let path = root.path().join(name);
            let prior = fs::read(&path).unwrap();
            fs::write(&path, bad).unwrap();
            run(false);
            fs::write(path, prior).unwrap();
        }
        for (name, data) in inputs {
            let path = root.path().join(name);
            fs::remove_file(&path).unwrap();
            run(false);
            fs::write(path, data).unwrap();
        }
        fs::write(root.path().join("cpu.max"), "1000 50000\n").unwrap();
        run(true);
    }
}
