#![cfg(unix)]
use serde_json::json;
use std::{
    io::{Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::Duration,
};

fn command(verb: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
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
