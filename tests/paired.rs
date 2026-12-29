#![cfg(unix)]
#![forbid(unsafe_code)]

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
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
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

    for interrupt in [false, true] {
        let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        server.set_nonblocking(true).unwrap();
        let scope = json!({"repository":"org/project","workspace":"web","manager":"npm","datasource":"npm","package":"demo"});
        let request = serde_json::to_vec(&json!({
            "job":scope, "grant":{"scope":scope,"mode":"public","ttl_seconds":30,
            "endpoint":format!("https://{}/demo",server.local_addr().unwrap())}
        }))
        .unwrap();

        let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
        cmd.env_clear().stderr(Stdio::piped());
        let mut lease = None;
        let mut peer = None;
        if interrupt {
            cmd.arg("lookup-paired")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
        } else {
            let (controller, grant) = UnixStream::pair().unwrap();
            let (channel, mut worker) = UnixStream::pair().unwrap();
            worker.write_all(b"RENOVO/1 RELEASES\n").unwrap();
            worker.shutdown(Shutdown::Write).unwrap();
            cmd.arg("lookup-channel")
                .stdin(Stdio::from(OwnedFd::from(grant)))
                .stdout(Stdio::from(OwnedFd::from(channel)));
            lease = Some(controller);
            peer = Some(worker);
        }
        let mut child = cmd.spawn().unwrap();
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
                _ => {
                    drop(lease);
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("no loopback connection");
                }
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
        if let Some(control) = lease {
            control.shutdown(Shutdown::Both).unwrap();
        } else {
            child.kill().unwrap();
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
        let output = child.wait_with_output().unwrap();
        assert!(!output.status.success() && output.stdout.is_empty());
        assert!(
            disconnected && elapsed < Duration::from_secs(3),
            "curl outlived its lease"
        );
        if let Some(mut worker) = peer {
            assert_eq!(worker.read(&mut buf).unwrap(), 0);
        }
    }
}
