//! Run fixed checks before the artifact bridge consumes any input.
use super::{Limits, PID_LIMIT};

// No arguments, environment or policy text are interpolated into this script.
// Read the status of the shell itself, including its effective and saved IDs.
pub(super) const CHECK: &str = r#"
set -eu
test "$HOME" = /tmp
test "$(pwd)" = /tmp
# Check presence only. Never expand or print a credential value.
test -z "${NPM_TOKEN+x}${NODE_AUTH_TOKEN+x}${BUNDLE_RUBYGEMS__ORG+x}"
test -z "${CARGO_REGISTRY_TOKEN+x}${DOCKER_AUTH_CONFIG+x}${REGISTRY_AUTH_FILE+x}"
test -z "${GH_TOKEN+x}${GITHUB_TOKEN+x}${GITLAB_TOKEN+x}${RENOVATE_TOKEN+x}"
test -z "${CARGO_REGISTRIES_CRATES_IO_TOKEN+x}"
test -z "${NPM_AUTH_TOKEN+x}${YARN_NPM_AUTH_TOKEN+x}${YARN_NPM_AUTH_IDENT+x}"
test -z "${NPM_CONFIG_USERCONFIG+x}${NPM_CONFIG_GLOBALCONFIG+x}"
test -z "${npm_config_userconfig+x}${npm_config_globalconfig+x}"
test -z "${GEM_HOST_API_KEY+x}${RUBYGEMS_API_KEY+x}${BUNDLE_LOCALHOST+x}"
test -z "${DOCKER_CONFIG+x}${NUGET_AUTH_TOKEN+x}${COMPOSER_AUTH+x}"
test -z "${GH_ENTERPRISE_TOKEN+x}${GITHUB_ENTERPRISE_TOKEN+x}${RENOVATE_HOST_RULES+x}"
test -z "${HTTP_PROXY+x}${HTTPS_PROXY+x}${ALL_PROXY+x}"
test -z "${http_proxy+x}${https_proxy+x}${all_proxy+x}"
# A connected socket can carry authority across a network namespace.
# The glob may include its own directory descriptor, closed before the loop.
for fd in 0 1 2; do test -L "/proc/self/fd/$fd"; done
for fd in /proc/self/fd/*; do
    case "$fd" in /proc/self/fd/[012]) continue ;; esac
    test ! -L "$fd"
done
uid=0 gid=0 groups_seen=0 restricted=0 filtered=0
inh=0 prm=0 eff=0 bnd=0 amb=0
while read -r key a b c d tail; do
    case "$key" in
        Uid:) test "$uid:$a $b $c $d:$tail" = "0:65534 65534 65534 65534:"; uid=1 ;;
        Gid:) test "$gid:$a $b $c $d:$tail" = "0:65534 65534 65534 65534:"; gid=1 ;;
        Groups:)
            test "$groups_seen:$b" = 0:
            case "$a" in ''|65534) groups_seen=1 ;; *) exit 1 ;; esac ;;
        CapInh:|CapPrm:|CapEff:|CapBnd:|CapAmb:)
            test "$a" = 0000000000000000
            test -z "$b"
            case "$key" in
                CapInh:) test "$inh" = 0; inh=1 ;;
                CapPrm:) test "$prm" = 0; prm=1 ;;
                CapEff:) test "$eff" = 0; eff=1 ;;
                CapBnd:) test "$bnd" = 0; bnd=1 ;;
                CapAmb:) test "$amb" = 0; amb=1 ;;
            esac ;;
        NoNewPrivs:) test "$restricted:$a:$b" = 0:1:; restricted=1 ;;
        Seccomp:) test "$filtered:$a:$b" = 0:2:; filtered=1 ;;
    esac
done < /proc/self/status
test "$uid$gid$groups_seen$restricted$filtered" = 11111
test "$inh$prm$eff$bnd$amb" = 11111
# Check every row, including names with whitespace and truncated records.
(
    read -r heading rest
    test "$heading" = 'Inter-|'
    read -r heading rest
    test "$heading" = face
    read -r iface rest
    test "$iface" = lo:
    extra=
    if IFS= read -r extra || test -n "$extra"; then exit 1; fi
) < /proc/net/dev
(
    read -r heading rest
    test "$heading" = Iface
    while read -r iface rest; do test "$iface" = lo; done
    test -z "$iface$rest"
) < /proc/net/route
if test -e /proc/net/ipv6_route; then
    while read -r a b c d e f g h i iface extra; do
        test "$iface" = lo
        test -z "$extra"
    done < /proc/net/ipv6_route
    test -z "$a$b$c$d$e$f$g$h$i$iface$extra"
fi
root=0 scratch=0 unified=0
while read -r device point kind options tail; do
    case "$point" in
        /)
            test "$root" = 0
            case "$options," in ro,*) root=1 ;; *) exit 1 ;; esac ;;
        /tmp)
            test "$scratch" = 0
            test "$kind" = tmpfs
            # Linux reports the requested 32 MiB as a KiB count.
            case ",$options," in *,ro,*|*,size=*,size=*,*) exit 1 ;; esac
            for flag in rw nosuid nodev noexec size=32768k; do
                case ",$options," in
                    *,"$flag",*) ;;
                    *) exit 1 ;;
                esac
            done
            scratch=1 ;;
        # A separate mount can shadow a private workspace or inject
        # credentials even when the containing filesystem is read-only.
        /tmp/*|/run/secrets|/run/secrets/*|/var/run/secrets|/var/run/secrets/*) exit 1 ;;
        */.npmrc|*/.netrc|*/.cargo|*/.cargo/*|*/.bundle|*/.bundle/*) exit 1 ;;
        */.docker|*/.docker/*|*/containers/auth.json|*/docker.sock|*/podman.sock) exit 1 ;;
        /sys/fs/cgroup)
            test "$unified" = 0
            test "$kind" = cgroup2
            unified=1 ;;
    esac
done < /proc/mounts
test "$root$scratch$unified" = 111
# A tmpfs can start with copied image files even without a nested mount.
# The verified workdir is HOME. Check directory entries only, never file
# contents. Check ancestors before leaves so links cannot redirect a test.
test ! -L workspace
test ! -e workspace
for dir in .bundle .docker .gem .local .local/share .local/share/gem \
    .cargo cargo .config .config/git .config/containers; do
    test ! -L "$dir"
done
for file in .npmrc .netrc .git-credentials .bundle/config .docker/config.json \
    .gem/credentials .local/share/gem/credentials .cargo/credentials .cargo/credentials.toml \
    cargo/credentials cargo/credentials.toml .config/git/credentials \
    .config/containers/auth.json; do
    test ! -L "$file"
    test ! -e "$file"
done
# The Cargo recipe retains the image's CARGO_HOME. Resolve absolute
# directory names one component at a time, without following links or
# opening any credentials. Relative names start inside the new workspace.
case "/${CARGO_HOME-}/" in */../*) exit 1 ;; esac
case "${CARGO_HOME-}" in
    /*)
        remaining=$CARGO_HOME
        prefix=
        while test -n "$remaining"; do
            part=${remaining%%/*}
            case "$remaining" in
                */*) remaining=${remaining#*/} ;;
                *) remaining= ;;
            esac
            case "$part" in ''|.) continue ;; esac
            prefix=$prefix/$part
            test ! -L "$prefix"
            if test -e "$prefix"; then
                test -d "$prefix"
                test -x "$prefix"
            fi
        done
        for leaf in credentials credentials.toml; do
            test ! -L "$prefix/$leaf"
            test ! -e "$prefix/$leaf"
        done ;;
esac
# The combined memory and swap request equals the memory reservation.
# A kernel without swap accounting may omit memory.swap.max entirely.
if test -e /sys/fs/cgroup/memory.swap.max; then
    (
        IFS= read -r swap
        test "$swap" = 0
        extra=
        if IFS= read -r extra || test -n "$extra"; then exit 1; fi
    ) < /sys/fs/cgroup/memory.swap.max
else
    swap_seen=0
    while read -r key count unit extra; do
        if test "$key" = SwapTotal:; then
            test "$swap_seen:$count:$unit:$extra" = 0:0:kB:
            swap_seen=1
        fi
    done < /proc/meminfo
    test "$swap_seen" = 1
fi
"#;

// A resolver may exit successfully despite losing a subprocess. Each job
// owns a fresh cgroup, so all failure counters must still be zero.
pub(super) const VERIFY: &str = r#"
# A surviving helper could still modify the proposed lock. Read the
# private cgroup from this shell without spawning an observer process.
bridge_alone() {
    found=0
    while IFS= read -r pid; do
        # A host-side monitor is outside the private PID namespace.
        # A zero placeholder never substitutes for the bridge PID.
        case "$pid" in
            "$$") found=1 ;;
            0) : ;;
            *) return 1 ;;
        esac
    done < /sys/fs/cgroup/cgroup.procs || return 1
    test "$found:$pid" = 1:
}
bridge_alone
oom=0 killed=0 group_killed=0 denied=0
while read -r key count extra; do
    case "$key" in
        oom) test "$oom:$count:$extra" = 0:0:; oom=1 ;;
        oom_kill) test "$killed:$count:$extra" = 0:0:; killed=1 ;;
        oom_group_kill) test "$group_killed:$count:$extra" = 0:0:; group_killed=1 ;;
    esac
done < /sys/fs/cgroup/memory.events
test -z "$key$count$extra"
test "$oom$killed" = 11
while read -r key count extra; do
    if test "$key" = max; then
        test "$denied:$count:$extra" = 0:0:
        denied=1
    fi
done < /sys/fs/cgroup/pids.events
test -z "$key$count$extra"
test "$denied" = 1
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
read_control() {{
    IFS= read -r value
    extra=
    if IFS= read -r extra || test -n "$extra"; then exit 1; fi
}}
read_control < /sys/fs/cgroup/memory.max
memory=$value
bounded "$memory" {memory}
read_control < /sys/fs/cgroup/pids.max
tasks=$value
bounded "$tasks" {PID_LIMIT}
read_control < /sys/fs/cgroup/cpu.max
cpu=$value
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
    const STATUS: &str = "Uid: 65534 65534 65534 65534\nGid: 65534 65534 65534 65534\nGroups:\nCapInh: 0000000000000000\nCapPrm: 0000000000000000\nCapEff: 0000000000000000\nCapBnd: 0000000000000000\nCapAmb: 0000000000000000\nNoNewPrivs: 1\nSeccomp: 2\n";
    const MOUNTS: &str = "root / overlay ro 0 0\nscratch /tmp tmpfs rw,nosuid,nodev,noexec,relatime,size=32768k 0 0\nctrl /sys/fs/cgroup cgroup2 ro 0 0\n";

    const DEV: &str = "Inter-| Receive | Transmit\n face |bytes\n lo: 0\n";
    const ROUTE: &str = "Iface Destination Gateway\n";

    pub(crate) fn install(root: &std::path::Path) -> [(&'static str, &'static str); 7] {
        fs::create_dir(root.join("fd")).unwrap();
        fs::write(root.join("memory.swap.max"), "0\n").unwrap();
        fs::write(root.join("cgroup.procs"), "1\n").unwrap();
        fs::write(root.join("memory.events"), "oom 0\noom_kill 0\n").unwrap();
        fs::write(root.join("pids.events"), "max 0\n").unwrap();
        for number in ["0", "1", "2"] {
            std::os::unix::fs::symlink("/dev/null", root.join("fd").join(number)).unwrap();
        }
        let inputs = [
            ("status", STATUS),
            ("mounts", MOUNTS),
            ("dev", DEV),
            ("route", ROUTE),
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
            .replace("/proc/self/fd", "./fd")
            .replace("/proc/net/route", "./route")
            .replace("/proc/net/ipv6_route", "./ipv6_route")
            .replace("/proc/meminfo", "./meminfo")
            .replace("/proc/self/status", "./status")
            .replace("/proc/net/dev", "./dev")
            .replace("/proc/mounts", "./mounts")
            .replace("/sys/fs/cgroup/", "\"$controls\"/")
            .replace("$$", "1")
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
        let swap = root.path().join("memory.swap.max");
        for invalid in ["max\n", "1\n", "0", "0\n0\n", "0\nextra", ""] {
            fs::write(&swap, invalid).unwrap();
            run(false);
        }
        fs::remove_file(&swap).unwrap();
        run(false);
        let meminfo = root.path().join("meminfo");
        fs::write(&meminfo, "MemTotal: 32768 kB\nSwapTotal:     0 kB\n").unwrap();
        run(true);
        for invalid in [
            "MemTotal: 32768 kB\n",
            "SwapTotal: 1 kB\n",
            "SwapTotal: 0 kB\nSwapTotal: 0 kB\n",
            "SwapTotal: 0 MB\n",
        ] {
            fs::write(&meminfo, invalid).unwrap();
            run(false);
        }
        fs::write(&swap, "0\n").unwrap();
        let status = root.path().join("status");
        fs::write(&status, STATUS.replace("Groups:", "Groups: 65534")).unwrap();
        run(true);
        for group in ["0", "123", "65534 0", "65534 65534"] {
            let changed = STATUS.replace("Groups:", &format!("Groups: {group}"));
            fs::write(&status, changed).unwrap();
            run(false);
        }
        fs::write(&status, STATUS).unwrap();
        let extra = root.path().join("fd/9");
        std::os::unix::fs::symlink("/dev/null", &extra).unwrap();
        run(false);
        fs::remove_file(extra).unwrap();
        let ipv6 = root.path().join("ipv6_route");
        for interface in ["eth0", "lo eth0", "lo", ""] {
            fs::write(&ipv6, format!("0 0 0 0 0 0 0 0 0 {interface}\n")).unwrap();
            run(interface == "lo");
        }
        fs::remove_file(ipv6).unwrap();
        for line in STATUS.lines() {
            for bad in [STATUS.replace(line, ""), format!("{STATUS}{line}\n")] {
                fs::write(root.path().join("status"), bad).unwrap();
                run(false);
            }
            if line.starts_with("Cap") {
                let changed = line.replace("0000000000000000", "0000000000000001");
                fs::write(root.path().join("status"), STATUS.replace(line, &changed)).unwrap();
                run(false);
            }
        }
        fs::write(root.path().join("status"), STATUS).unwrap();
        for point in [
            "/",
            "/tmp",
            "/tmp/workspace",
            "/tmp/.npmrc",
            "/tmp/cargo/credentials.toml",
            "/run/secrets",
            "/var/run/secrets/registry",
            "/home/user/.npmrc",
            "/home/user/.netrc",
            "/usr/local/.cargo",
            "/home/user/.cargo/credentials",
            "/home/user/.bundle/config",
            "/home/user/.docker/config.json",
            "/run/containers/auth.json",
            "/var/run/docker.sock",
            "/run/podman/podman.sock",
            "/sys/fs/cgroup",
        ] {
            let extra = format!("fixture {point} tmpfs ro 0 0\n");
            for mounts in [format!("{MOUNTS}{extra}"), format!("{extra}{MOUNTS}")] {
                fs::write(root.path().join("mounts"), mounts).unwrap();
                run(false);
            }
        }
        fs::write(root.path().join("mounts"), MOUNTS).unwrap();
        for (name, bad) in [
            ("status", STATUS.replace("NoNewPrivs: 1", "NoNewPrivs: 0")),
            ("status", STATUS.replace("65534", "0")),
            ("status", STATUS.replace("Seccomp: 2", "Seccomp: 0")),
            ("status", STATUS.replace("Seccomp: 2", "Seccomp: 1")),
            ("status", STATUS.replace("Seccomp: 2", "Seccomp: 2 0")),
            (
                "status",
                STATUS.replace("0000000000000000", "0000000000000001"),
            ),
            ("mounts", MOUNTS.replace("overlay ro", "overlay rw")),
            ("mounts", MOUNTS.replace("tmpfs", "overlay")),
            ("mounts", MOUNTS.replace("tmpfs rw", "tmpfs ro")),
            ("mounts", MOUNTS.replace("tmpfs rw", "tmpfs ro,rw")),
            ("mounts", format!("{MOUNTS}{MOUNTS}")),
            ("mounts", MOUNTS.replace("nosuid,", "")),
            ("mounts", MOUNTS.replace("nodev,", "")),
            ("mounts", MOUNTS.replace("noexec", "exec")),
            ("mounts", MOUNTS.replace("noexec", "x-noexec")),
            ("mounts", MOUNTS.replace(",size=32768k", "")),
            ("mounts", MOUNTS.replace("32768k", "32769k")),
            ("mounts", MOUNTS.replace("32768k", "32768k,size=65536k")),
            ("mounts", MOUNTS.replace("size=", "nr_inodes=")),
            ("dev", format!("{DEV}eth0: 0\n")),
            ("dev", format!("{DEV}lo: 0\n")),
            ("dev", format!("{DEV}other iface: 0\n")),
            ("dev", format!("{DEV}extra")),
            ("dev", "lo: 0\n".into()),
            ("route", "".into()),
            ("route", format!("{ROUTE}eth0 0 0\n")),
            ("route", format!("{ROUTE}eth0")),
            ("memory.max", "67108865\n".into()),
            ("memory.max", "max\n".into()),
            ("memory.max", "67108864\nmax\n".into()),
            ("memory.max", "67108864".into()),
            ("pids.max", "65\n".into()),
            ("pids.max", "0\n".into()),
            ("pids.max", "64\n65".into()),
            ("cpu.max", "max 100000\n".into()),
            ("cpu.max", "100001 100000\n".into()),
            ("cpu.max", "100000\n".into()),
            ("cpu.max", "100 100 100\n".into()),
            ("cpu.max", "1000 50000\n\n".into()),
            ("cpu.max", "0 50000\n".into()),
            ("cpu.max", "1000 0\n".into()),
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
        fs::write(
            root.path().join("mounts"),
            MOUNTS.replace("nosuid,nodev,noexec", "noexec,nodev,nosuid"),
        )
        .unwrap();
        run(true);
    }

    #[test]
    #[ignore = "requires rootless Podman and all three provisioned resolver images"]
    fn pinned_registry_then_offline_workers_detect_a_surviving_helper() {
        use crate::sandbox::{Cancellation, spec, supervisor};

        let limits = Limits {
            memory_mib: 256,
            timeout_secs: 30,
        };
        let mut probe = preflight(limits);
        probe.push_str(VERIFY);
        probe.push_str(
            r#"
sleep 20 &
helper=$!
if bridge_alone; then exit 1; fi
kill "$helper"
wait "$helper" 2>/dev/null || :
bridge_alone
printf isolated
"#,
        );
        for profile in [
            "RENOVO_NPM_IMAGE",
            "RENOVO_BUNDLER_IMAGE",
            "RENOVO_CARGO_IMAGE",
        ] {
            let image = std::env::var(profile).expect("missing resolver image");
            let flags = spec(&image, &["/bin/sh", "-c", &probe], limits).unwrap();
            let bytes = supervisor::run(flags, limits, &Cancellation::default(), None, 16)
                .expect("worker process check failed");
            assert!(bytes == b"isolated");
        }
    }

    #[test]
    #[ignore = "requires rootless Podman and all three provisioned resolver images"]
    fn pinned_registry_then_offline_workers_reject_foreign_credentials_at_entry() {
        use crate::sandbox::{Cancellation, spec, supervisor};

        // The test launcher adds exactly one synthetic variable. First
        // prove Podman delivered it, then run the unchanged entry guard
        // in a fresh shell so its set -e works independently of this test.
        let limits = Limits {
            memory_mib: 256,
            timeout_secs: 30,
        };
        let guard = preflight(limits);
        for (source, foreign) in [
            ("RENOVO_NPM_IMAGE", "DOCKER_AUTH_CONFIG"),
            ("RENOVO_BUNDLER_IMAGE", "NPM_TOKEN"),
            ("RENOVO_CARGO_IMAGE", "BUNDLE_RUBYGEMS__ORG"),
        ] {
            let image = std::env::var(source).expect("missing resolver image");
            for (key, expected) in [
                ("UNRELATED", "entered"),
                (foreign, "refused"),
                ("EXTRA_FD", "refused"),
            ] {
                let probe = format!(
                    r#"set -eu
test "${{{key}+x}}" = x
for fd in /proc/self/fd/*; do
    case "$fd" in /proc/self/fd/[012]) continue ;; esac
    test ! -L "$fd"
done
if test "{key}" = EXTRA_FD; then
    exec 9</dev/null
    /bin/sh -c 'test -L /proc/self/fd/9'
fi
if test "{key}" = UNRELATED; then
    /bin/sh -c "$1"
    # Exercise a multi-registry setting without changing the image or
    # adding another container. Even an empty value must stop entry.
    if RENOVATE_HOST_RULES= /bin/sh -c "$1"; then exit 1; fi
    # The previous invocation must not affect a fresh process.
    /bin/sh -c "$1"
    # Reuse the positive control container for empty credential files.
    set -C
    mkdir alternate-cache
    CARGO_HOME=/tmp/alternate-cache /bin/sh -c "$1"
    : > alternate-cache/credentials.toml
    if CARGO_HOME=/tmp/alternate-cache /bin/sh -c "$1"; then exit 1; fi
    : > .netrc
    if /bin/sh -c "$1"; then exit 1; fi
    printf entered
elif /bin/sh -c "$1"; then printf entered; else printf refused; fi
"#
                );
                let args = ["/bin/sh", "-c", &probe, "probe", &guard];
                let mut flags = spec(&image, &args, limits).unwrap();
                flags.insert(1, format!("--env={key}=synthetic"));
                let bytes = supervisor::run(flags, limits, &Cancellation::default(), None, 16)
                    .expect("worker entry probe failed");
                assert!(bytes == expected.as_bytes());
            }
        }
    }

    #[test]
    fn scratch_credentials_and_links_stop_entry_while_offline_caches_remain_usable() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        install(root.path());
        let command = format!("{}\nprintf entered", localize(CHECK));
        let run = |allowed| {
            let result = Command::new("/bin/sh")
                .env_clear()
                .env("HOME", "/tmp")
                .current_dir(root.path())
                .args(["-c", &command])
                .output()
                .unwrap();
            assert_eq!(result.status.success(), allowed);
            assert!(result.stderr.is_empty());
            if allowed {
                assert_eq!(result.stdout, b"entered");
            } else {
                assert!(result.stdout.is_empty());
            }
        };
        for cache in [
            ".npm/_cacache",
            ".bundle/cache",
            "cargo/registry",
            ".cargo/git",
        ] {
            fs::create_dir_all(root.path().join(cache)).unwrap();
        }
        run(true);
        for name in [
            ".npmrc",
            ".netrc",
            ".git-credentials",
            ".bundle/config",
            ".docker/config.json",
            ".gem/credentials",
            ".local/share/gem/credentials",
            ".cargo/credentials",
            ".cargo/credentials.toml",
            "cargo/credentials",
            "cargo/credentials.toml",
            ".config/git/credentials",
            ".config/containers/auth.json",
        ] {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"").unwrap();
            run(false);
            fs::remove_file(&path).unwrap();
            symlink("absent", &path).unwrap();
            run(false);
            fs::remove_file(path).unwrap();
        }
        run(true);
        let workspace = root.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        run(false);
        fs::remove_dir(&workspace).unwrap();
        symlink("absent", &workspace).unwrap();
        run(false);
        fs::remove_file(workspace).unwrap();
        run(true);
        fs::rename(root.path().join(".bundle"), root.path().join("cache")).unwrap();
        symlink("cache", root.path().join(".bundle")).unwrap();
        run(false);
    }

    #[test]
    fn explicit_cargo_home_checks_ancestors_and_both_credential_names() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        install(root.path());
        let home = root.path().join("cache with spaces");
        let command = format!("{}\nprintf entered", localize(CHECK));
        let run = |path: &std::path::Path, allowed| {
            let result = Command::new("/bin/sh")
                .env_clear()
                .env("HOME", "/tmp")
                .env("CARGO_HOME", path)
                .current_dir(root.path())
                .args(["-c", &command])
                .output()
                .unwrap();
            assert_eq!(result.status.success(), allowed);
            assert!(result.stderr.is_empty());
            if allowed {
                assert_eq!(result.stdout, b"entered");
            } else {
                assert!(result.stdout.is_empty());
            }
        };
        run(&home, true);
        fs::create_dir_all(home.join("registry")).unwrap();
        run(&home, true);
        run(std::path::Path::new("ordinary cache"), true);
        run(std::path::Path::new("../cache"), false);
        run(&home.join("registry/.."), false);
        let alias = root.path().join("alias");
        symlink(&home, &alias).unwrap();
        run(&alias, false);
        run(&alias.join("registry"), false);
        for leaf in ["credentials", "credentials.toml"] {
            let entry = home.join(leaf);
            fs::write(&entry, []).unwrap();
            run(&home, false);
            fs::remove_file(&entry).unwrap();
            symlink("absent", &entry).unwrap();
            run(&home, false);
            fs::remove_file(entry).unwrap();
        }
        run(&home, true);
    }

    #[test]
    fn credential_variables_block_artifact_and_deployment_checks_without_echo() {
        let root = tempfile::tempdir().unwrap();
        install(root.path());
        let command = format!("{}\nprintf entered", localize(CHECK));
        let run = |name, value| {
            Command::new("/bin/sh")
                .env_clear()
                .env("HOME", "/tmp")
                .env(name, value)
                .args(["-c", &command])
                .current_dir(root.path())
                .output()
                .unwrap()
        };
        let clean = run("UNRELATED", "synthetic");
        assert!(clean.status.success());
        assert_eq!(clean.stdout, b"entered");
        for name in [
            "NPM_TOKEN",
            "NODE_AUTH_TOKEN",
            "BUNDLE_RUBYGEMS__ORG",
            "CARGO_REGISTRY_TOKEN",
            "DOCKER_AUTH_CONFIG",
            "REGISTRY_AUTH_FILE",
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GITLAB_TOKEN",
            "RENOVATE_TOKEN",
            "CARGO_REGISTRIES_CRATES_IO_TOKEN",
            "NPM_AUTH_TOKEN",
            "YARN_NPM_AUTH_TOKEN",
            "YARN_NPM_AUTH_IDENT",
            "NPM_CONFIG_USERCONFIG",
            "NPM_CONFIG_GLOBALCONFIG",
            "npm_config_userconfig",
            "npm_config_globalconfig",
            "GEM_HOST_API_KEY",
            "RUBYGEMS_API_KEY",
            "BUNDLE_LOCALHOST",
            "DOCKER_CONFIG",
            "NUGET_AUTH_TOKEN",
            "COMPOSER_AUTH",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
            "RENOVATE_HOST_RULES",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            for value in ["", "synthetic", "synthetic\nsecond-line"] {
                let denied = run(name, value);
                assert!(!denied.status.success());
                assert!(denied.stdout.is_empty() && denied.stderr.is_empty());
            }
        }
    }
}
