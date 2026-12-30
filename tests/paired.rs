#![cfg(unix)]
#![forbid(unsafe_code)]

#[cfg(unix)]
#[path = "support/clean_exec.rs"]
mod clean_exec;
use renovo::{
    isolation::{Denied, paired},
    sandbox::Cancellation,
};
use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
    time::Duration,
};

#[test]
fn resource_bounds_and_preexisting_cancellation_reject_before_spawn() {
    let stop = Cancellation::default();
    let limit = Duration::from_secs(3);
    for invalid in [&[][..], &vec![b' '; 65537]] {
        assert_eq!(paired::run(invalid, limit, &stop), Err(Denied::OutsideJob));
    }
    assert_eq!(
        paired::run(b"{}", Duration::ZERO, &stop),
        Err(Denied::Expired)
    );
    stop.cancel();
    assert_eq!(paired::run(b"{}", limit, &stop), Err(Denied::OutsideJob));
}

#[test]
fn paired_processes_reject_mismatched_job_and_invalid_ttl_without_output() {
    let scope = json!({"repository":"org/project","workspace":"web","manager":"npm","datasource":"npm","package":"demo"});
    for mismatch in [true, false] {
        let mut envelope = json!({
            "job":scope, "grant":{"scope":scope,"mode":"bearer","ttl_seconds":3,
                "endpoint":"https://registry.example.invalid/demo"},
            "bearer":"synthetic-envelope"
        });
        if mismatch {
            envelope["job"]["workspace"] = json!("api");
        } else {
            envelope["grant"]["ttl_seconds"] = json!(0);
        }
        let mut child = clean_exec::command()
            .arg("lookup-paired")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&envelope).unwrap())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(result.stderr == b"renovo: paired metadata lookup failed\n");
    }
}

/// Hold TLS before the handshake completes. This exercises an actual
/// blocking curl transfer without passing credentials or changing trust.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires loopback networking and system curl"]
fn in_flight_curl_disconnects_on_revocation_and_supervisor_death() {
    use std::{
        io::{ErrorKind, Read},
        net::{Shutdown, TcpListener},
        os::{fd::OwnedFd, unix::net::UnixStream},
        thread,
        time::Instant,
    };

    enum Stop {
        Revoke,
        InvalidTrailingData,
        SupervisorDeath,
    }

    struct Reap(std::process::Child);
    impl Drop for Reap {
        fn drop(&mut self) {
            if !matches!(self.0.try_wait(), Ok(Some(_))) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
    }

    for stop in [
        Stop::Revoke,
        Stop::InvalidTrailingData,
        Stop::SupervisorDeath,
    ] {
        let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        server.set_nonblocking(true).unwrap();
        let scope = json!({"repository":"org/project","workspace":"web","manager":"npm","datasource":"npm","package":"demo"});
        let request = serde_json::to_vec(&json!({
            "job":scope, "grant":{"scope":scope,"mode":"public","ttl_seconds":30,
            "endpoint":format!("https://{}/demo",server.local_addr().unwrap())}
        }))
        .unwrap();

        let mut cmd = clean_exec::command();
        cmd.env_clear().stderr(Stdio::piped());
        let mut lease = None;
        let mut peer = None;
        if matches!(stop, Stop::SupervisorDeath) {
            cmd.arg("lookup-paired")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
        } else {
            let (controller, grant) = UnixStream::pair().unwrap();
            let (channel, mut worker) = UnixStream::pair().unwrap();
            worker.write_all(b"RENOVO/1 RELEASES\n").unwrap();
            worker.shutdown(Shutdown::Write).unwrap();
            let broker = match stop {
                Stop::InvalidTrailingData => "public-channel",
                _ => "lookup-channel",
            };
            cmd.arg(broker)
                .stdin(Stdio::from(OwnedFd::from(grant)))
                .stdout(Stdio::from(OwnedFd::from(channel)));
            lease = Some(controller);
            peer = Some(worker);
        }
        let mut guard = Reap(cmd.spawn().unwrap());
        let child = &mut guard.0;
        drop(cmd);
        if let Some(control) = lease.as_mut() {
            control.write_all(&[0]).unwrap();
            control
                .write_all(&(request.len() as u32).to_be_bytes())
                .unwrap();
            control.write_all(&request).unwrap();
        } else {
            child.stdin.take().unwrap().write_all(&request).unwrap();
        }

        let start = Instant::now();
        let mut connection = loop {
            match server.accept() {
                Ok((connection, _)) => break connection,
                Err(e)
                    if e.kind() == ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(8) =>
                {
                    assert!(
                        child.try_wait().unwrap().is_none(),
                        "broker stopped before TLS"
                    );
                    thread::sleep(Duration::from_millis(10));
                }
                _ => panic!("no loopback connection"),
            }
        };
        // Curl's connect timeout also covers TLS setup and is five seconds.
        // Require an established ClientHello and a much earlier disconnect.
        connection
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut handshake = [0; 1];
        connection.read_exact(&mut handshake).unwrap();
        assert_eq!(handshake, [22]);
        let started = Instant::now();
        match stop {
            Stop::Revoke => lease.as_ref().unwrap().shutdown(Shutdown::Write).unwrap(),
            // Keep the grant socket open. A byte after a complete frame
            // must itself revoke the transfer, even without a disconnect.
            Stop::InvalidTrailingData => lease.as_mut().unwrap().write_all(b"x").unwrap(),
            Stop::SupervisorDeath => child.kill().unwrap(),
        }
        let mut buf = [0; 4096];
        let disconnected = loop {
            match connection.read(&mut buf) {
                Ok(0) => break true,
                Ok(_) => continue,
                Err(e) => break e.kind() == ErrorKind::ConnectionReset,
            }
        };
        let elapsed = started.elapsed();
        drop(connection);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            assert!(
                started.elapsed() < Duration::from_secs(3),
                "broker did not exit"
            );
            thread::sleep(Duration::from_millis(10));
        };
        assert!(!status.success());
        assert!(
            disconnected && elapsed < Duration::from_secs(3),
            "curl outlived its lease"
        );
        if let Some(mut worker) = peer {
            worker
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            assert_eq!(worker.read(&mut buf).unwrap(), 0);
        } else {
            assert_eq!(child.stdout.as_mut().unwrap().read(&mut buf).unwrap(), 0);
        }
        let mut stderr = Vec::new();
        child
            .stderr
            .as_mut()
            .unwrap()
            .read_to_end(&mut stderr)
            .unwrap();
        let expected: &[u8] = match stop {
            Stop::SupervisorDeath => b"",
            Stop::Revoke => b"renovo: metadata gateway failed\n",
            Stop::InvalidTrailingData => b"renovo: public metadata gateway failed\n",
        };
        assert!(stderr == expected, "unexpected cancellation diagnostic");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn metadata_roles_reject_ambient_authority_before_reading_or_writing() {
    // Hold both channels open without sending anything. If preflight is
    // skipped, reading the first grant byte would wait until the timeout.
    let mut harness = Command::new("/usr/bin/python3");
    harness
        .env_clear()
        .args([
            "-I",
            "-c",
            r#"
import os, socket, subprocess, sys
for role, error in (
    ("lookup", b"metadata lookup failed"),
    ("lookup-paired", b"paired metadata lookup failed"),
    ("lookup-channel", b"metadata gateway failed"),
    ("read-channel", b"invalid worker channel"),
):
    for authority in ("descriptor", "credential", "empty", "npm", "bundler"):
        owner, grant = socket.socketpair()
        reader, output = socket.socketpair()
        unrelated, ambient = socket.socketpair()
        with owner, grant, reader, output, unrelated, ambient:
            env = {}
            if "LLVM_PROFILE_FILE" in os.environ:
                env["LLVM_PROFILE_FILE"] = os.environ["LLVM_PROFILE_FILE"]
            extra = ()
            if authority == "descriptor":
                extra = (ambient.fileno(),)
            elif authority == "npm":
                env["npm_config_//packages.example.invalid/:_authToken"] = "synthetic"
            elif authority == "bundler":
                env["BUNDLE_GEMS__EXAMPLE__INVALID"] = "synthetic"
            else:
                env["DOCKER_AUTH_CONFIG"] = "" if authority == "empty" else "synthetic"
            result = subprocess.run([sys.argv[1], role], env=env,
                stdin=grant, stdout=output, stderr=subprocess.PIPE, timeout=5,
                pass_fds=extra)
            assert result.returncode == 1
            assert result.stderr == b"renovo: " + error + b"\n"
            grant.close()
            output.close()
            for peer in (reader, owner):
                peer.settimeout(2)
                assert peer.recv(1) == b""
"#,
        ])
        .arg(env!("CARGO_BIN_EXE_renovo"));
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        harness.env("LLVM_PROFILE_FILE", profile);
    }
    assert!(
        harness.output().unwrap().status.success(),
        "metadata role did not reject inherited authority"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn private_socket_grants_cannot_fall_back_to_standalone_json() {
    let mut harness = Command::new("/usr/bin/python3");
    harness
        .env_clear()
        .args([
            "-I",
            "-c",
            r#"
import os, socket, subprocess, sys

# The owner stays connected. Invalid endpoints and a bad marker must not
# wait for the rest of the grant or for EOF. Linux autobind supplies an
# abstract name without a filesystem path.
for case in ("marker", "worker", "owner", "grant"):
    owner, grant = socket.socketpair()
    reader, output = socket.socketpair()
    with owner, grant, reader, output:
        if case == "marker":
            owner.sendall(b"{")
        else:
            {"worker": reader, "owner": owner, "grant": grant}[case].bind(b"")
        result = subprocess.run([sys.argv[1], "lookup-channel"], env=dict(os.environ),
            stdin=grant, stdout=output, stderr=subprocess.PIPE, timeout=5)
        assert result.returncode == 1
        assert result.stderr == b"renovo: metadata gateway failed\n"
        output.close()
        reader.settimeout(2)
        assert reader.recv(1) == b""
"#,
        ])
        .arg(env!("CARGO_BIN_EXE_renovo"));
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        harness.env("LLVM_PROFILE_FILE", profile);
    }
    assert!(
        harness.output().unwrap().status.success(),
        "invalid private grant channel was not rejected before reading"
    );
}
