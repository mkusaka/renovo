//! Test-only PID 1 and transport adapter for a private scratch image.
//! No external networking, shell, third-party crates or production credentials.
#![forbid(unsafe_code)]
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

mod paired_tls;

const HIT: &str = "/tmp/metadata-request";
const CLI: &str = "/renovo";
const MARKER: &str = "RENOVO_SUPERVISOR_ONLY=synthetic";
const REQUEST: &str = r#"{
  "job":{"repository":"org/project","workspace":"web","manager":"npm","datasource":"npm","package":"demo"},
  "grant":{"scope":{"repository":"org/project","workspace":"web","manager":"npm","datasource":"npm","package":"demo"},
  "endpoint":"https://127.0.0.1/demo","ttl_seconds":20,"mode":"bearer"},
  "bearer":"synthetic-oci"
}"#;

fn loopback(devices: &str, routes: &str, v6: &str) -> bool {
    let mut names = devices.lines().skip(2).map(|s| s.split_whitespace().next());
    names.next() == Some(Some("lo:"))
        && names.next().is_none()
        && routes
            .lines()
            .next()
            .is_some_and(|s| s.starts_with("Iface"))
        && routes
            .lines()
            .skip(1)
            .all(|r| r.split_whitespace().next() == Some("lo"))
        && v6
            .lines()
            .all(|r| r.split_whitespace().last() == Some("lo"))
}

fn check_network() {
    let v6 = match fs::read_to_string("/proc/net/ipv6_route") {
        Ok(lines) => lines,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => panic!("cannot verify IPv6 routes"),
    };
    assert!(loopback(
        &fs::read_to_string("/proc/net/dev").unwrap(),
        &fs::read_to_string("/proc/net/route").unwrap(),
        &v6
    ));
}

// Only inspect the three known roles in our own private PID namespace.
// The reader may still be entering exec when the adapter starts.
fn roles_ready() -> bool {
    let mut seen = [false; 3];
    for entry in fs::read_dir("/proc").unwrap().flatten() {
        let dir = entry.path();
        if fs::read_link(dir.join("exe")).ok().as_deref() != Some(Path::new(CLI)) {
            continue;
        }
        let Ok(cmd) = fs::read(dir.join("cmdline")) else {
            continue;
        };
        let index = match cmd.as_slice() {
            b"/renovo\0lookup-paired\0" => 0,
            b"/proc/self/exe\0lookup-channel\0" => 1,
            b"/proc/self/exe\0read-channel\0" => 2,
            _ => continue,
        };
        let environment = fs::read(dir.join("environ")).unwrap();
        if index == 0 {
            assert!(environment.strip_suffix(&[0]) == Some(MARKER.as_bytes()));
        } else {
            assert!(environment.is_empty());
        }
        assert!(!seen[index]);
        seen[index] = true;
    }
    seen.iter().all(|x| *x)
}

// Each side has one anonymous socket to the trusted local CLI. The host
// relays only the fixed request and a checked release array over stdio.
mod split {
    use super::{CLI, HIT, REQUEST};
    use std::{
        fs,
        io::{Read, Write},
        net::Shutdown,
        os::{
            fd::OwnedFd,
            unix::{fs::MetadataExt, net::UnixStream},
        },
        path::Path,
        process::{Command, Stdio},
    };

    const NONCE: &str = "/tmp/broker-fixture";
    const GET: &[u8] = b"RENOVO/1 RELEASES\n";
    const NPM: &[u8] = br#"["1.2.3"]"#;
    const GEMS: &[u8] = br#"["3.4.5"]"#;

    fn bounded(input: impl Read) -> Vec<u8> {
        let mut message = Vec::new();
        input.take(65).read_to_end(&mut message).unwrap();
        assert!(message.len() <= 64);
        message
    }

    fn emit(bytes: &[u8]) {
        let mut out = std::io::stdout().lock();
        out.write_all(bytes).unwrap();
        out.flush().unwrap();
    }

    fn within_budget(memory: &str, pids: &str, cpu: &str) -> bool {
        fn positive(raw: &str) -> Option<u64> {
            if raw.starts_with('0') || !raw.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            raw.parse().ok()
        }
        let limit = |line: &str| line.strip_suffix('\n').and_then(positive);
        let Some((quota, period)) = cpu.strip_suffix('\n').and_then(|s| s.split_once(' ')) else {
            return false;
        };
        limit(memory).is_some_and(|m| m <= 256 * 1024 * 1024)
            && limit(pids).is_some_and(|p| p <= 64)
            && positive(quota)
                .zip(positive(period))
                .is_some_and(|(q, p)| q <= p)
    }

    #[test]
    fn reject_unbounded_or_excessive_controls() {
        let controls = ["268435456\n", "64\n", "100000 100000\n"];
        assert!(within_budget(controls[0], controls[1], controls[2]));
        assert!(within_budget("67108864\n", "32\n", "10000 20000\n"));
        for (index, invalid) in [
            (0, "268435457\n"),
            (1, "65\n"),
            (2, "100001 100000\n"),
            (0, "max\n"),
            (1, "max\n"),
            (2, "max 100000\n"),
            (0, "1\n2\n"),
            (1, "64"),
            (2, "0 20000\n"),
            (2, "1 1 1\n"),
        ] {
            let mut changed = controls;
            changed[index] = invalid;
            assert!(!within_budget(changed[0], changed[1], changed[2]));
        }
    }

    // Match the artifact worker. Only a kernel with no swap controller
    // may use the host's zero-swap fallback. Never ignore a read failure.
    fn swap_disabled(
        control: std::io::Result<String>,
        meminfo: impl FnOnce() -> std::io::Result<String>,
    ) -> bool {
        match control {
            Ok(limit) => limit == "0\n",
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                meminfo().is_ok_and(|info| {
                    let mut totals = info.lines().filter_map(|line| {
                        let mut fields = line.split_ascii_whitespace();
                        (fields.next() == Some("SwapTotal:")).then_some(fields)
                    });
                    info.ends_with('\n')
                        && totals.next().is_some_and(|fields| fields.eq(["0", "kB"]))
                        && totals.next().is_none()
                })
            }
            Err(_) => false,
        }
    }

    #[test]
    fn swap_requires_zero_or_a_kernel_without_swap() {
        use std::io::ErrorKind::{NotFound, PermissionDenied};
        let unused = || -> std::io::Result<String> { panic!("unexpected host fallback") };
        assert!(swap_disabled(Ok("0\n".into()), unused));
        for value in ["max\n", "1\n", "0", "0\n0\n", "00\n"] {
            assert!(!swap_disabled(Ok(value.into()), unused));
        }
        assert!(!swap_disabled(Err(PermissionDenied.into()), unused));
        assert!(!swap_disabled(Err(NotFound.into()), || Err(
            PermissionDenied.into()
        )));
        let fallback = |text: &str| swap_disabled(Err(NotFound.into()), || Ok(text.to_owned()));
        assert!(fallback(
            "MemTotal: 100 kB\nSwapTotal:   0 kB\nSwapFree: 0 kB\n"
        ));
        for value in [
            "",
            "SwapFree: 0 kB\n",
            "SwapTotal: 1 kB\n",
            "SwapTotal: 0 MB\n",
            "SwapTotal: 0 kB",
            "SwapTotal: 0 kB extra\n",
            "SwapTotal: 0 kB\nSwapTotal: 0 kB\n",
        ] {
            assert!(!fallback(value));
        }
    }

    pub(super) fn check_budget() {
        assert!(within_budget(
            &fs::read_to_string("/sys/fs/cgroup/memory.max").unwrap(),
            &fs::read_to_string("/sys/fs/cgroup/pids.max").unwrap(),
            &fs::read_to_string("/sys/fs/cgroup/cpu.max").unwrap(),
        ));
        assert!(swap_disabled(
            fs::read_to_string("/sys/fs/cgroup/memory.swap.max"),
            || fs::read_to_string("/proc/meminfo"),
        ));
    }

    // As in the production worker, check only failure counters. Memory
    // pressure, reclaim attempts and newer event fields can be nonzero.
    fn no_failures(memory: &str, tasks: &str) -> bool {
        fn zero(events: &str, key: &str, required: bool) -> bool {
            let mut counters = events.lines().filter_map(|line| {
                let mut fields = line.split_ascii_whitespace();
                (fields.next() == Some(key)).then_some(fields)
            });
            match counters.next() {
                Some(fields) => fields.eq(["0"]) && counters.next().is_none(),
                None => !required,
            }
        }
        memory.ends_with('\n')
            && tasks.ends_with('\n')
            && zero(memory, "oom", true)
            && zero(memory, "oom_kill", true)
            && zero(memory, "oom_group_kill", false)
            && zero(tasks, "max", true)
    }

    fn probe_alone(procs: &str) -> bool {
        // A monitor outside the PID namespace may appear as PID zero.
        // It never substitutes for the probe, which is always PID one.
        procs.ends_with('\n')
            && procs.lines().any(|pid| pid == "1")
            && procs.lines().all(|pid| matches!(pid, "0" | "1"))
    }

    #[test]
    fn check_all_visible_children_and_cgroup_failures_before_output() {
        let memory = "oom 0\noom_kill 0\n";
        let tasks = "max 0\n";
        assert!(no_failures(memory, tasks));
        assert!(no_failures(
            "max 2\nhigh 3\noom 0\noom_kill 0\noom_group_kill 0\nnew_counter 5\n",
            "max 0\nnew_counter 1\n",
        ));
        for invalid in [
            "oom 1\noom_kill 0\n",
            "oom 0\noom_kill 1\n",
            "oom 0\noom_kill 0\noom_group_kill 1\n",
            "oom 0\n",
            "oom_kill 0\n",
            "oom 0\noom_kill 0\noom 0\n",
            "oom 0\noom_kill 0 extra\n",
            "oom 0\noom_kill 0",
        ] {
            assert!(!no_failures(invalid, tasks));
        }
        for invalid in ["", "other 0\n", "max 1\n", "max 0\nmax 0\n", "max 0"] {
            assert!(!no_failures(memory, invalid));
        }
        assert!(probe_alone("1\n"));
        assert!(probe_alone("0\n1\n0\n"));
        for invalid in ["", "0\n", "1", "1\n2\n", "0\n3\n1\n", "1\n2", "1 0\n"] {
            assert!(!probe_alone(invalid));
        }
    }

    pub(super) fn check_completion() {
        assert!(probe_alone(
            &fs::read_to_string("/sys/fs/cgroup/cgroup.procs").unwrap()
        ));
        assert!(no_failures(
            &fs::read_to_string("/sys/fs/cgroup/memory.events").unwrap(),
            &fs::read_to_string("/sys/fs/cgroup/pids.events").unwrap(),
        ));
    }

    pub(super) fn ready() {
        assert!(!Path::new(NONCE).try_exists().unwrap());
        for ns in ["net", "pid", "mnt"] {
            emit(
                &fs::metadata(format!("/proc/self/ns/{ns}"))
                    .unwrap()
                    .ino()
                    .to_be_bytes(),
            );
        }
    }

    pub(super) fn reader() {
        let (mut relay, channel) = UnixStream::pair().unwrap();
        let mut child = Command::new(CLI)
            .arg("read-channel")
            .env_clear()
            .stdin(Stdio::from(OwnedFd::from(channel)))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let request = bounded(&relay);
        assert!(request == GET);
        emit(&request);
        let body = bounded(std::io::stdin());
        assert!(body == NPM || body == GEMS);
        relay.write_all(&body).unwrap();
        relay.shutdown(Shutdown::Write).unwrap();
        let result = bounded(child.stdout.take().unwrap());
        assert!(child.wait().unwrap().success() && result == body);
        for file in [NONCE, HIT] {
            assert!(!Path::new(file).try_exists().unwrap());
        }
        check_completion();
        emit(&result);
    }

    fn grant_for(manager: &str, nonce: &str) -> (String, &'static [u8]) {
        let (source, expected) = match manager {
            "npm" => ("npm", NPM),
            "bundler" => ("rubygems", GEMS),
            _ => panic!("unknown broker role"),
        };
        let grant = REQUEST
            .replace("synthetic-oci", nonce)
            .replace("127.0.0.1/demo", &format!("127.0.0.1/split/{manager}"))
            .replace(r#""manager":"npm""#, &format!(r#""manager":"{manager}""#))
            .replace(
                r#""datasource":"npm""#,
                &format!(r#""datasource":"{source}""#),
            );
        (grant, expected)
    }

    #[test]
    fn grant_matches_job_and_transport() {
        for (manager, source, expected) in [("npm", "npm", NPM), ("bundler", "rubygems", GEMS)] {
            let (grant, reply) = grant_for(manager, "synthetic-test");
            assert_eq!(reply, expected);
            assert_eq!(
                grant.matches(&format!(r#""manager":"{manager}""#)).count(),
                2
            );
            assert_eq!(
                grant
                    .matches(&format!(r#""datasource":"{source}""#))
                    .count(),
                2
            );
            assert!(grant.contains(&format!("https://127.0.0.1/split/{manager}\"")));
            assert_eq!(grant.matches("synthetic-test").count(), 1);
            assert!(!grant.contains("synthetic-oci"));
        }
    }

    pub(super) fn broker(manager: &str, tls: bool) {
        let request = bounded(std::io::stdin());
        assert!(request == GET);
        // The synthetic proof value exists only inside this disposable
        // broker. The transport verifies it on stdin, never in arguments.
        let mut random = [0; 16];
        fs::File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut random)
            .unwrap();
        let nonce = format!("synthetic-{:032x}", u128::from_ne_bytes(random));
        let (mut grant, expected) = grant_for(manager, &nonce);
        let server = if tls {
            grant = grant.replace("127.0.0.1/", "127.0.0.1:18443/");
            Some(super::paired_tls::start())
        } else {
            fs::File::create_new(NONCE)
                .unwrap()
                .write_all(nonce.as_bytes())
                .unwrap();
            None
        };
        let (mut relay, channel) = UnixStream::pair().unwrap();
        let (mut owner, control) = UnixStream::pair().unwrap();
        let mut child = Command::new(CLI)
            .arg("lookup-channel")
            .env_clear()
            .stdin(Stdio::from(OwnedFd::from(control)))
            .stdout(Stdio::from(OwnedFd::from(channel)))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        owner.write_all(&[0]).unwrap();
        owner
            .write_all(&u32::try_from(grant.len()).unwrap().to_be_bytes())
            .unwrap();
        owner.write_all(grant.as_bytes()).unwrap();
        relay.write_all(&request).unwrap();
        relay.shutdown(Shutdown::Write).unwrap();
        if let Some(server) = server {
            super::paired_tls::serve(server, manager, &nonce);
        }
        let body = bounded(&relay);
        assert!(child.wait().unwrap().success() && body == expected);
        assert_eq!(Path::new(HIT).try_exists().unwrap(), !tls);
        check_completion();
        emit(&body);
    }

    pub(super) fn transport(endpoint: &str, bytes: &[u8]) {
        let nonce = fs::read_to_string(NONCE).unwrap();
        assert!(bytes == format!("Authorization: Bearer {nonce}\n").as_bytes());
        let body = match endpoint {
            "https://127.0.0.1/split/npm" => r#"{"name":"demo","versions":{"1.2.3":{}}}"#,
            "https://127.0.0.1/split/bundler" => r#"[{"number":"3.4.5"}]"#,
            _ => panic!("unexpected endpoint"),
        };
        print!("{body}200");
    }
}

fn adapter() {
    let _hit = fs::File::create_new(HIT).unwrap();
    assert!(env::vars_os().next().is_none());
    let args = env::args().skip(1).collect::<Vec<_>>();
    let endpoint = args.last().unwrap();
    assert!(args.windows(2).any(|pair| pair == ["--header", "@-"]));
    assert!(!args.iter().any(|arg| arg.contains("synthetic")));
    let mut bytes = Vec::new();
    std::io::stdin().take(256).read_to_end(&mut bytes).unwrap();
    if endpoint.starts_with("https://127.0.0.1/split/") {
        return split::transport(endpoint, &bytes);
    }
    assert!(endpoint == "https://127.0.0.1/demo");
    assert!(bytes == b"Authorization: Bearer synthetic-oci\n");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !roles_ready() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    print!(r#"{{"name":"demo","versions":{{"1.2.3":{{}}}},"discard":"synthetic-oci"}}200"#);
}

fn pair(request: &str) -> std::process::Output {
    let mut child = Command::new(CLI)
        .arg("lookup-paired")
        .env_clear()
        .env("RENOVO_SUPERVISOR_ONLY", "synthetic")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn main() {
    assert!(fs::read_link("/proc/1/exe").unwrap() == Path::new("/probe"));
    check_network();
    if env::args().next().as_deref() == Some("/usr/bin/curl") {
        return adapter();
    }
    assert_eq!(std::process::id(), 1);
    split::check_budget();
    assert!(!Path::new(HIT).try_exists().unwrap());
    if let Some(role) = env::args().nth(1) {
        split::ready();
        return match role.as_str() {
            "split-reader" => split::reader(),
            "split-broker" | "split-tls" => {
                split::broker(&env::args().nth(2).unwrap(), role == "split-tls")
            }
            _ => panic!("unknown role"),
        };
    }
    let denied = pair(&REQUEST.replacen("\"web\"", "\"api\"", 1));
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(denied.stderr == b"renovo: paired metadata lookup failed\n");
    assert!(!Path::new(HIT).try_exists().unwrap());
    let approved = pair(REQUEST);
    assert!(approved.status.success() && approved.stderr.is_empty());
    assert!(approved.stdout == b"[\n  \"1.2.3\"\n]");
    assert!(Path::new(HIT).is_file());
    split::check_completion();
}

#[test]
fn reject_non_loopback_interfaces_and_routes() {
    let devices = "first\nsecond\n lo: 0\n";
    let routes = "Iface Destination\n";
    assert!(loopback(devices, routes, ""));
    assert!(loopback(devices, routes, "0 lo\n"));
    assert!(!loopback("first\nsecond\n", routes, ""));
    assert!(!loopback(&format!("{devices}eth0: 0\n"), routes, ""));
    assert!(!loopback(devices, "Iface\neth0 0\n", ""));
    assert!(!loopback(devices, routes, "0 eth0\n"));
}
