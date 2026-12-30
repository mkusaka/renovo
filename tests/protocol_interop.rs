//! Independent stdlib Python peer, invoked only against synthetic data on Linux.
#![cfg(target_os = "linux")]
use renovo::{
    Update,
    protocol::{
        Native, Provider,
        client::{Client, Frame},
        process::exchange,
    },
};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const SOURCE: &str = "{\r\n  \"label\": \"update \u{1f680}\",\r\n  \"dependencies\": {\"alpha\": \"1.0.0\", \"beta\": \"1.0.0\"}\r\n}\r\n";
const TIMEOUT: Duration = Duration::from_secs(10);

// The coverage runner can execute all tests in one process. Forking while
// a sibling writes an executable fixture can temporarily retain a writable
// descriptor in the child, even with CLOEXEC. Keep installation and exec
// in separate test lifetimes. Process-per-test runners remain independent.
static FIXTURES: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn peer(mode: &str) -> (tempfile::TempDir, PathBuf) {
    install(mode, include_bytes!("support/provider.py"))
}

fn install(mode: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(mode);
    fs::write(&file, bytes).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    (dir, file)
}

#[test]
fn python_round_trip_preserves_framing_and_rejects_a_stale_edit() -> Result<(), String> {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (_dir, file) = peer("normal");
    let cli = Client::connect(|msg, out| exchange(&file, TIMEOUT, msg, out))?;
    let input = format!("{}{SOURCE}", " ".repeat(300_000));
    let deps = cli.extract("lib/package.json", &input)?;
    assert_eq!(deps, Native.extract("lib/package.json", &input)?);
    let body = br#"{"versions":{"1.2.0":{},"1.10.0":{}}}"#;
    let releases = cli.releases("npm", body)?;
    assert_eq!(releases, Native.releases("npm", body)?);
    assert_eq!(releases, ["1.10.0", "1.2.0"]);
    let update = Update {
        dep: deps[1].clone(),
        next: releases[0].clone(),
    };
    let edited = cli.edit(&input, &update)?;
    assert_eq!(edited, Native.edit(&input, &update)?);
    assert_eq!(
        cli.edit(&edited, &update).unwrap_err(),
        "provider rejected operation"
    );
    assert_eq!(
        cli.extract("lib/package.json", &edited)?[1].current,
        "1.10.0"
    );
    Ok(())
}

#[test]
fn python_audit_keeps_policy_local_and_detects_trailing_space() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let data = json!({"files":{"package.json": SOURCE},
        "config":"{groupName:'local-only'}","releases":{"npm:alpha":["1.1.0"],"npm:beta":["1.2.0"]}});
    for mode in ["normal", "drift"] {
        let (_dir, path) = peer(mode);
        let result = audit(&path, &data);
        if mode == "normal" {
            assert!(result.status.success() && result.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&result.stdout).unwrap(),
                json!({"schema":1,"manifests":1,"dependencies":2,"custom_dependencies":0,"groups":1,"edits":2})
            );
        } else {
            assert!(!result.status.success() && result.stdout.is_empty());
            assert_eq!(result.stderr, b"renovo: provider comparison failed\n");
        }
    }
}

#[test]
fn complete_json_requires_a_supported_schema_and_timely_successful_exit() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for (mode, error) in [
        ("future", "invalid provider response"),
        ("truncated", "invalid provider response"),
        ("exit-error", "provider unavailable"),
    ] {
        let (_dir, file) = peer(mode);
        let reply = Client::connect(|msg, out| {
            exchange(&file, TIMEOUT, msg, out).inspect_err(|e| {
                eprintln!(
                    "fixture {mode}: {:?}, OS code {:?}",
                    e.kind(),
                    e.raw_os_error()
                );
            })
        });
        assert_eq!(reply.err().as_deref(), Some(error), "fixture {mode}");
    }
    let (_dir, path) = peer("delay-exit");
    let start = Instant::now();
    let request = br#"{"id":1,"min_schema":1,"max_schema":1,"request":{"op":"describe"}}"#;
    let err = exchange(
        &path,
        Duration::from_secs(1),
        request,
        &mut Frame::default(),
    )
    .unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
    assert!(start.elapsed() < TIMEOUT);
}

#[path = "support/clean_exec.rs"]
mod clean_exec;

fn audit(path: &Path, data: &Value) -> std::process::Output {
    audit_options(path, data, false)
}

fn audit_options(path: &Path, data: &Value, recover: bool) -> std::process::Output {
    let mut child = clean_exec::command()
        .arg("check-provider")
        .args(recover.then_some("--recover"))
        .arg(path)
        .env_clear()
        // Keep instrumented child output out of the disposable repository.
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .env("RENOVO_SENTINEL", "local-only")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

const REQUIREMENTS: &[u8] = include_bytes!("../examples/provider_requirements.py");

#[test]
fn requirements_peer_replays_two_pinned_matrix_entries() -> Result<(), String> {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (_dir, path) = install("requirements", REQUIREMENTS);
    let matrix: Value =
        serde_json::from_str(include_str!("../fixtures/provider-matrix.json")).unwrap();
    let pages: Value =
        serde_json::from_str(include_str!("../fixtures/registry-matrix.json")).unwrap();
    let client = Client::connect(|msg, reply| exchange(&path, TIMEOUT, msg, reply))?;
    let versions = client.releases("pypi", pages["pypi"].to_string().as_bytes())?;
    let mut input = json!({"config":matrix["config"],"files":{},"releases":{}});
    for (file, key) in [
        ("requirements.in", "pypi:sample"),
        ("requirements.txt", "pypi:foo"),
    ] {
        assert_eq!(json!(versions), matrix["releases"][key]);
        input["files"][file] = matrix["files"][file].clone();
        input["releases"][key] = json!(versions);
    }
    let result = audit(&path, &input);
    assert!(result.status.success() && result.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap(),
        json!({"schema":1,"manifests":2,"dependencies":2,"custom_dependencies":0,"groups":1,"edits":2})
    );
    Ok(())
}

#[test]
fn requirements_peer_groups_named_profiles_and_preserves_repeated_pins() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (_dir, path) = install("requirements", REQUIREMENTS);
    for (widget, sample, groups, edits) in [("1.0.0", "2.0.0", 1, 3), ("1.1.0", "2.0.1", 0, 0)] {
        let data = json!({
            "config":"{groupName:'python'}",
            "files":{
                "requirements-dev.txt":format!("widget[cli]=={widget} # keep 1.0.0\r\n"),
                "ci/requirements.test.txt":format!("widget=={widget}\n"),
                "ci/requirements_py312.txt":format!("sample=={sample}\n")
            },
            "releases":{"pypi:widget":["1.1.0"],"pypi:sample":["2.0.1"]}
        });
        let result = audit(&path, &data);
        assert!(result.status.success() && result.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&result.stdout).unwrap(),
            json!({"schema":1,"manifests":3,"dependencies":3,"custom_dependencies":0,
                   "groups":groups,"edits":edits})
        );
    }
}

#[test]
fn requirements_peer_preserves_source_and_rejects_uncertain_inputs() -> Result<(), String> {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (_dir, path) = install("requirements", REQUIREMENTS);
    let peer = Client::connect(|msg, reply| exchange(&path, TIMEOUT, msg, reply))?;
    let file = "app/requirements.txt";
    let text = "# dependency \u{2603} 1.2.3\r\n  sample[one,two] == 1.2.3 ; python_version >= '3.9' # 1.2.3\r\n";
    let deps = peer.extract(file, text)?;
    assert_eq!(deps, Native.extract(file, text)?);
    let update = Update {
        dep: deps[0].clone(),
        next: "1.2.4".into(),
    };
    let out = peer.edit(text, &update)?;
    assert_eq!(out, text.replace("== 1.2.3", "== 1.2.4"));
    assert_eq!(out, Native.edit(text, &update)?);
    assert!(peer.edit(&out, &update).is_err());
    for extra in [
        "-r other.in",
        "sample>=2",
        "Sample==1.2.4",
        "unparsed",
        "foo==1.2.3 \\",
    ] {
        assert!(peer.extract(file, &format!("{text}{extra}")).is_err());
    }
    let body =
        br#"{"releases":{"1.0.0":[],"1.1.0":[{"yanked":true}],"1.2.0":[{"yanked":true},{}]}}"#;
    assert_eq!(peer.releases("pypi", body)?, Native.releases("pypi", body)?);
    assert!(peer.releases("npm", body).is_err());
    assert!(
        peer.releases("pypi", br#"{"releases":{"1.0.0":[{},{"yanked":1}]}}"#)
            .is_err()
    );
    Ok(())
}

#[test]
fn blocked_socket_io_has_the_same_deadline_as_waiting_for_exit() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (_dir, path) = install("silent", b"#!/bin/sh\nexec /bin/sleep 15\n");
    let slow_write = vec![b' '; 1 << 20];
    for request in [b"{}".as_slice(), slow_write.as_slice()] {
        let start = Instant::now();
        let err = exchange(
            &path,
            Duration::from_millis(200),
            request,
            &mut Frame::default(),
        )
        .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert!(start.elapsed() < TIMEOUT);
    }
}

#[test]
fn recovery_is_opt_in_and_limited_to_one_empty_signalled_exchange_per_audit() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let data = json!({"files":{"package.json":SOURCE},"config":"{groupName:'local-only'}",
        "releases":{"npm:alpha":["1.1.0"],"npm:beta":["1.2.0"]}});
    for (mode, enabled, expected) in [
        ("loss-always", false, 1),
        ("loss-always", true, 2),
        ("loss-partial", true, 1),
        ("loss-status", true, 1),
        ("loss-diagnostic", true, 1),
        ("loss-replaced", true, 1),
        ("loss-permissions", true, 1),
        ("loss-twice", true, 3),
        ("loss-edit", true, 5),
    ] {
        let (dir, path) = peer(mode);
        let output = audit_options(&path, &data, enabled);
        let calls: Vec<Value> = fs::read_to_string(dir.path().join("calls"))
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(calls.len(), expected, "{mode}");
        if mode == "loss-edit" {
            assert!(output.status.success() && output.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&output.stdout).unwrap()["edits"],
                2
            );
            assert_eq!(calls[2][1], "edit");
            assert_eq!(calls[2], calls[3]);
            assert_ne!(calls[3][0], calls[4][0]);
        } else {
            assert!(!output.status.success() && output.stdout.is_empty());
            assert_eq!(
                output.stderr,
                if mode == "loss-twice" {
                    b"renovo: provider comparison failed\n".as_slice()
                } else {
                    b"renovo: provider unavailable\n".as_slice()
                }
            );
            if expected > 1 {
                assert_eq!(calls[0], calls[1]);
            }
        }
    }
}

#[test]
fn provider_diagnostics_are_bounded_and_never_enter_the_reply() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Request and diagnostics both exceed a typical socket send buffer.
    let (_dir, path) = peer("diagnostic-before");
    let body = br#"{"id":1,"min_schema":1,"max_schema":1,"request":{"op":"describe"}}"#;
    let mut request = body.to_vec();
    request.resize(1 << 20, b' ');
    let error = exchange(&path, TIMEOUT, &request, &mut Frame::default()).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Other);
    let data = json!({"files":{"package.json":SOURCE},"config":"{groupName:'local-only'}",
        "releases":{"npm:alpha":["1.1.0"],"npm:beta":["1.2.0"]}});
    for mode in ["diagnostic-before", "diagnostic-after", "diagnostic-limit"] {
        let (_dir, path) = peer(mode);
        let output = audit_options(&path, &data, true);
        if mode == "diagnostic-limit" {
            assert!(output.status.success() && output.stderr.is_empty());
            let report = serde_json::from_slice::<Value>(&output.stdout).unwrap();
            assert_eq!(report["dependencies"], 2);
        } else {
            assert!(!output.status.success() && output.stdout.is_empty());
            assert!(output.stderr == b"renovo: provider unavailable\n");
        }
    }
}

#[test]
fn session_rejects_retargeted_executables_before_the_next_request() {
    use renovo::protocol::process::Session;
    use std::os::unix::fs::symlink;

    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (dir, first) = peer("normal");
    let (_second_dir, second) = install("other", b"#!/bin/sh\n: > \"${0%/*}/calls\"\nexit 1\n");
    let active = dir.path().join("active");
    symlink(&first, &active).unwrap();
    let session = Session::new(&active, TIMEOUT, true).unwrap();
    let client = Client::connect(|req, out| session.exchange(req, out)).unwrap();
    fs::remove_file(&active).unwrap();
    symlink(&second, &active).unwrap();
    assert!(client.extract("package.json", SOURCE).is_err());
    assert!(!dir.path().join("calls").exists());
    assert!(Session::new(dir.path(), TIMEOUT, true).is_err());
    for mode in [0o600, 0o4700, 0o2700] {
        fs::set_permissions(&first, fs::Permissions::from_mode(mode)).unwrap();
        assert!(Session::new(&first, TIMEOUT, false).is_err());
    }
}

#[test]
fn check_provider_rejects_inherited_authority_before_negotiation() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (dir, path) = peer("loss-always");
    let mut harness = Command::new("/usr/bin/python3");
    harness
        .env_clear()
        .args([
            "-I",
            "-S",
            "-c",
            r#"
import os, socket, subprocess, sys
owner, input_fd = socket.socketpair()
extra, other = socket.socketpair()
with owner, input_fd, extra, other, open("/dev/null", "rb") as file:
    read_fd, write_fd = os.pipe()
    try:
        for fd in (read_fd, write_fd, extra.fileno(), file.fileno()):
            # A preflight that waits for any snapshot bytes will time out.
            result = subprocess.run([sys.argv[1], "check-provider", "--recover", sys.argv[2]],
                stdin=input_fd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                env=dict(os.environ), timeout=5, pass_fds=(fd,))
            assert result.returncode == 1 and not result.stdout
            assert result.stderr == b"renovo: provider unavailable\n"
    finally:
        os.close(read_fd)
        os.close(write_fd)
"#,
            env!("CARGO_BIN_EXE_renovo"),
        ])
        .arg(path);
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        harness.env("LLVM_PROFILE_FILE", profile);
    }
    assert!(harness.output().unwrap().status.success());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn recovery_cannot_extend_the_original_deadline() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    use renovo::protocol::process::Session;
    let (dir, path) = peer("loss-always");
    let session = Session::new(&path, Duration::from_millis(1), true).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let error = session.exchange(b"{}", &mut Frame::default()).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn oversized_replies_cancel_the_peer_and_poison_even_a_complete_prefix() {
    use renovo::protocol::process::Session;

    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for mode in ["full", "overflow", "exit-error"] {
        let (dir, path) = peer(mode);
        let session = Session::new(&path, TIMEOUT, true).unwrap();
        let result = Client::connect(|request, out| {
            let status = session.exchange(request, out);
            if mode == "full" {
                return status;
            }
            assert_eq!(status.unwrap_err().kind(), std::io::ErrorKind::Other);
            assert!(out.write_all(b"{}").is_err());
            // Even an adapter ignoring the transport failure cannot approve the prefix.
            Ok(())
        });
        if mode == "full" {
            assert!(result.is_ok());
        } else {
            assert_eq!(result.err().as_deref(), Some("invalid provider response"));
        }
        if mode != "exit-error" {
            let marker = fs::read_to_string(dir.path().join("started")).unwrap();
            let pid: u32 = marker.parse().unwrap();
            assert!(!Path::new(&format!("/proc/{pid}")).exists());
        }
    }
}

#[test]
fn native_preflight_precedes_negotiation_and_limits_policy_disclosure() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for (config, expected) in [
        ("{}", "incomplete provider comparison"),
        ("{schedule:'* 1 * * *'}", "invalid provider snapshot"),
    ] {
        let (dir, path) = peer("loss-record");
        let data = json!({"files":{"package.json":SOURCE},"config":config,"releases":{}});
        let output = audit_options(&path, &data, true);
        assert!(!output.status.success() && output.stdout.is_empty());
        assert_eq!(output.stderr, format!("renovo: {expected}\n").as_bytes());
        assert!(!dir.path().join("calls").exists());
    }
    for (config, edits) in [("{enabled:false}", 0), ("{ignoreDeps:['alpha']}", 1)] {
        let (dir, path) = peer("loss-record");
        let data = json!({"files":{"package.json":SOURCE},"config":config,"releases":{"npm:beta":["1.2.0"]}});
        let output = audit(&path, &data);
        assert!(output.status.success() && output.stderr.is_empty());
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            report,
            json!({"schema":1,"manifests":1,"dependencies":2,"groups":edits,"edits":edits,"custom_dependencies":0})
        );
        let records = fs::read_to_string(dir.path().join("calls")).unwrap();
        let operations: Vec<Value> = records
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()[1].take())
            .collect();
        assert_eq!(operations, ["describe", "extract", "edit"][..2 + edits]);
    }
}

#[test]
fn requirements_peer_never_receives_local_custom_replacements() {
    let _fixtures = FIXTURES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Record only operation names. Reuse the independent peer's strict
    // schema and pin logic after checking what the controller disclosed.
    let observer = concat!(
        r##"#!/usr/bin/python3 -IS
import io, json, sys
frame = sys.stdin.buffer.read((16 << 20) + 1)
assert len(frame) <= 16 << 20
request = json.loads(frame)["request"]
op = request["op"]
with open(__file__ + ".ops", "a", encoding="ascii") as stream:
    print(op, file=stream)
assert op in ("describe", "extract", "edit")
assert b"7.0.1" not in frame and b"custom.regex" not in frame
if op != "describe":
    assert request["contents"].startswith("# local-tool=7.0.0\n")
sys.stdin = io.TextIOWrapper(io.BytesIO(frame))
"##,
        include_str!("../examples/provider_requirements.py")
    );
    let (dir, path) = install("requirements", observer.as_bytes());
    let trace = dir.path().join("requirements.ops");
    let source = "# local-tool=7.0.0\nalpha==1.2.3\nwidget==2.0.0\n";
    let pattern = "# (?<depName>local-tool)=(?<currentValue>[0-9.]+)";
    let config = json!({"groupName":"python","customManagers":[{"customType":"regex",
        "managerFilePatterns":["requirements.txt"],"matchStrings":[pattern],"datasourceTemplate":"pypi"}]});
    let snapshot = json!({"files":{"requirements.txt":source},"config":config.to_string(),
          "releases":{"pypi:alpha":["1.2.4"],"pypi:widget":["2.0.1"],"pypi:local-tool":["7.0.1"]}});
    for custom_only in [false, true] {
        let mut data = snapshot.clone();
        if custom_only {
            let mut local = config.clone();
            local["enabledManagers"] = json!(["custom.regex"]);
            data["config"] = json!(local.to_string());
            data["releases"] = json!({"pypi:local-tool":["7.0.1"]});
        }
        let result = audit(&path, &data);
        assert!(result.status.success() && result.stderr.is_empty());
        let edits = if custom_only { 0 } else { 2 };
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            report,
            json!({"schema":1,"manifests":1,"dependencies":2,"groups":1,"edits":edits,"custom_dependencies":1})
        );
        let expected = if custom_only {
            "describe\nextract\n"
        } else {
            "describe\nextract\nedit\nedit\n"
        };
        assert_eq!(fs::read_to_string(&trace).unwrap(), expected);
        fs::remove_file(&trace).unwrap();
    }
    for overlap in [
        "(?<depName>alpha)==(?<currentValue>[0-9.]+)".to_owned(),
        format!("{pattern}\nalpha==1.2.3"),
    ] {
        let mut invalid = snapshot.clone();
        let mut local = config.clone();
        local["customManagers"][0]["matchStrings"] = json!([overlap]);
        invalid["config"] = json!(local.to_string());
        let result = audit_options(&path, &invalid, true);
        assert!(!result.status.success() && result.stdout.is_empty());
        assert_eq!(result.stderr, b"renovo: provider comparison failed\n");
        assert!(!trace.exists());
    }
    let mut missing = snapshot;
    missing["releases"]
        .as_object_mut()
        .unwrap()
        .remove("pypi:local-tool");
    let result = audit(&path, &missing);
    assert!(!result.status.success() && result.stdout.is_empty());
    assert_eq!(result.stderr, b"renovo: incomplete provider comparison\n");
    assert!(!trace.exists());
}
