#![cfg(unix)]
#[cfg(unix)]
#[path = "support/clean_exec.rs"]
mod clean_exec;
use serde_json::json;
use std::{
    io::{Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::Duration,
};

fn command(verb: &str) -> Command {
    let mut cmd = clean_exec::command();
    cmd.env_clear()
        .arg(verb)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

#[test]
fn worker_only_receives_an_unnamed_channel() {
    let (mut server, client) = UnixStream::pair().unwrap();
    server
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let child = command("read-channel")
        .stdin(Stdio::from(OwnedFd::from(client)))
        .spawn()
        .unwrap();
    let mut bytes = Vec::new();
    server.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"RENOVO/1 RELEASES\n");
    server.write_all(br#"["1.0.0","1.1.0"]"#).unwrap();
    drop(server);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Vec<String>>(&out.stdout).unwrap(),
        ["1.0.0", "1.1.0"]
    );
    assert!(!command("read-channel").output().unwrap().status.success());
}

#[test]
fn gateway_scope_mismatch_releases_no_bytes_to_worker() {
    let (server, client) = UnixStream::pair().unwrap();
    let mut gateway = command("lookup-channel")
        .stdout(Stdio::from(OwnedFd::from(server)))
        .spawn()
        .unwrap();
    let worker = command("read-channel")
        .stdin(Stdio::from(OwnedFd::from(client)))
        .spawn()
        .unwrap();
    let scope = json!({"repository":"org/project","workspace":"web","manager":"npm","datasource":"npm","package":"demo"});
    let mut request = json!({"job":scope,"grant":{"scope":scope,"mode":"bearer","ttl_seconds":3,"endpoint":"https://registry.example.invalid/demo"},"bearer":"synthetic-only"});
    request["job"]["manager"] = json!("bundler");
    gateway
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&request).unwrap())
        .unwrap();
    for output in [
        gateway.wait_with_output().unwrap(),
        worker.wait_with_output().unwrap(),
    ] {
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("synthetic-only"));
    }
}

fn envelope(manager: &str, source: &str, token: &str) -> serde_json::Value {
    let scope = json!({
        "repository":"org/project", "workspace":"web", "manager":manager,
        "datasource":source, "package":"demo"
    });
    json!({
        "job":scope,
        "grant":{"scope":scope,"mode":"bearer","ttl_seconds":10,
                 "endpoint":"https://registry.example.invalid/demo"},
        "bearer":token
    })
}

fn broker(stream: UnixStream, request: &serde_json::Value) -> std::process::Child {
    let mut child = command("lookup-channel")
        .stdout(Stdio::from(OwnedFd::from(stream)))
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), request).unwrap();
    child
}

fn reader(stream: UnixStream) -> std::process::Child {
    command("read-channel")
        .stdin(Stdio::from(OwnedFd::from(stream)))
        .spawn()
        .unwrap()
}

fn denied(child: std::process::Child) {
    let result = child.wait_with_output().unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    // Reject unexpected diagnostics without printing any captured data.
    assert!(matches!(
        result.stderr.as_slice(),
        b"renovo: metadata gateway failed\n" | b"renovo: metadata worker failed\n"
    ));
}

#[test]
fn distinct_valid_job_routes_cannot_exchange_grants() {
    // Keep the same package spelling, workspace and repository to isolate
    // the manager and datasource binding. Both routes are valid separately.
    let mut npm = envelope("npm", "npm", "synthetic-npm");
    let mut ruby = envelope("bundler", "rubygems", "synthetic-bundler");
    std::mem::swap(&mut npm["job"], &mut ruby["job"]);
    let (a, b) = UnixStream::pair().unwrap();
    let (c, d) = UnixStream::pair().unwrap();
    let workers = [reader(b), reader(d)];
    let gateways = [broker(a, &npm), broker(c, &ruby)];
    for child in gateways.into_iter().chain(workers) {
        denied(child);
    }
}

#[test]
fn same_manager_cannot_reuse_another_scope() {
    for (field, other) in [
        ("repository", "org/other"),
        ("workspace", "api"),
        ("package", "other"),
    ] {
        let mut message = envelope("npm", "npm", "synthetic-npm");
        message["job"][field] = json!(other);
        let (a, b) = UnixStream::pair().unwrap();
        let worker = reader(b);
        denied(broker(a, &message));
        denied(worker);
    }
}

// Interpose a test-only relay so the supervisor can hold back a single
// request byte. A complete frame can never reach the network transport.
fn interrupted_request(expire: bool) {
    use std::{net::Shutdown, time::Instant};
    let (mut downstream, client) = UnixStream::pair().unwrap();
    let (mut upstream, server) = UnixStream::pair().unwrap();
    for stream in [&downstream, &upstream] {
        stream
            .set_read_timeout(Some(Duration::from_secs(12)))
            .unwrap();
    }
    let worker = reader(client);
    let mut frame = Vec::new();
    downstream.read_to_end(&mut frame).unwrap();
    assert!(frame == b"RENOVO/1 RELEASES\n");
    upstream.write_all(&frame[..frame.len() - 1]).unwrap();
    let mut request = envelope("npm", "npm", "synthetic-expiring");
    if expire {
        request["grant"]["ttl_seconds"] = json!(1);
    }
    let start = Instant::now();
    let gateway = broker(server, &request);
    if !expire {
        // Cancel delivery without producing a complete frame. Shutdown
        // wakes the blocking reader and allows both processes to terminate.
        upstream.shutdown(Shutdown::Write).unwrap();
    }
    let mut response = Vec::new();
    upstream.read_to_end(&mut response).unwrap();
    assert!(response.is_empty());
    downstream.shutdown(Shutdown::Write).unwrap();
    denied(gateway);
    denied(worker);
    if expire {
        // Distinguish real deadline expiry from immediate schema rejection.
        assert!(start.elapsed() >= Duration::from_millis(950));
    }
}

#[test]
fn gateway_deadline_expires_while_worker_frame_is_incomplete() {
    interrupted_request(true);
}

#[test]
fn supervisor_cancellation_before_admission_delivers_no_payload() {
    interrupted_request(false);
}

#[test]
fn cancelling_one_reader_preserves_the_other_private_channel() {
    use std::net::Shutdown;
    let (mut cancelled, a) = UnixStream::pair().unwrap();
    let (mut active, b) = UnixStream::pair().unwrap();
    let first = reader(a);
    let second = reader(b);
    for socket in [&mut cancelled, &mut active] {
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut request = Vec::new();
        socket.read_to_end(&mut request).unwrap();
        assert!(request == b"RENOVO/1 RELEASES\n");
    }
    cancelled.shutdown(Shutdown::Both).unwrap();
    denied(first);
    active.write_all(br#"["3.2.1"]"#).unwrap();
    active.shutdown(Shutdown::Write).unwrap();
    let result = second.wait_with_output().unwrap();
    assert!(result.status.success() && result.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Vec<String>>(&result.stdout).unwrap(),
        ["3.2.1"]
    );
}

#[test]
fn planning_channel_rejects_a_bearer_even_for_a_matching_scope() {
    let (server, client) = UnixStream::pair().unwrap();
    let mut gateway = command("public-channel")
        .stdout(Stdio::from(OwnedFd::from(server)))
        .spawn()
        .unwrap();
    let worker = reader(client);
    let request = envelope("npm", "npm", "synthetic-planning-marker");
    serde_json::to_writer(gateway.stdin.take().unwrap(), &request).unwrap();
    let result = gateway.wait_with_output().unwrap();
    assert!(!result.status.success() && result.stdout.is_empty());
    assert!(result.stderr == b"renovo: public metadata gateway failed\n");
    denied(worker);
}
