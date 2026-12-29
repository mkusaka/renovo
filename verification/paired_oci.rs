//! Test-only PID 1 and transport adapter for a private scratch image.
//! No networking, shell, third-party crates, or production credentials.
#![forbid(unsafe_code)]
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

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

fn adapter() {
    let _hit = fs::File::create_new(HIT).unwrap();
    assert!(env::vars_os().next().is_none());
    let args = env::args().skip(1).collect::<Vec<_>>();
    assert!(args.last().is_some_and(|s| s == "https://127.0.0.1/demo"));
    assert!(args.windows(2).any(|pair| pair == ["--header", "@-"]));
    assert!(!args.iter().any(|arg| arg.contains("synthetic")));
    let mut bytes = Vec::new();
    std::io::stdin().take(256).read_to_end(&mut bytes).unwrap();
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
    assert!(!Path::new(HIT).try_exists().unwrap());
    let denied = pair(&REQUEST.replacen("\"web\"", "\"api\"", 1));
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(denied.stderr == b"renovo: paired metadata lookup failed\n");
    assert!(!Path::new(HIT).try_exists().unwrap());
    let approved = pair(REQUEST);
    assert!(approved.status.success() && approved.stderr.is_empty());
    assert!(approved.stdout == b"[\n  \"1.2.3\"\n]");
    assert!(Path::new(HIT).is_file());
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
