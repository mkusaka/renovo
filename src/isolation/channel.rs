//! A private, one-use Unix socket pair. The supervisor provisions one per
//! pre-authorized package. The worker gets one endpoint, never the grant.
use super::{Denied, RESPONSE_LIMIT, RegistryGateway, ResponseBuffer};
use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

const REQUEST: &[u8] = b"RENOVO/1 RELEASES\n";

pub struct Broker<G = RegistryGateway> {
    socket: UnixStream,
    gateway: G,
    revoked: Arc<AtomicBool>,
}

pub struct Worker(UnixStream);
pub struct Revocation(UnixStream, Arc<AtomicBool>);

/// All three endpoints close on exec unless explicitly passed to a child.
pub fn bind(gateway: RegistryGateway) -> Result<(Broker, Worker, Revocation), Denied> {
    pair(gateway)
}

pub type ScopedBroker<'a, H> = Broker<super::scoped::Approved<'a, H>>;

/// Bind one preflighted package without reading a token. The controller
/// keeps the broker and revoker. Only the worker endpoint crosses the boundary.
pub fn bind_scoped<H>(
    grant: super::scoped::Approved<'_, H>,
) -> Result<(ScopedBroker<'_, H>, Worker, Revocation), Denied> {
    remaining(grant.expires())?;
    pair(grant)
}

fn pair<G>(gateway: G) -> Result<(Broker<G>, Worker, Revocation), Denied> {
    let (broker, worker) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let revoke = broker.try_clone().map_err(|_| Denied::Transport)?;
    let revoked = Arc::new(AtomicBool::new(false));
    Ok((
        Broker {
            revoked: Arc::clone(&revoked),
            socket: broker,
            gateway,
        },
        Worker(worker),
        Revocation(revoke, revoked),
    ))
}

impl Revocation {
    /// Stop new requests and response delivery. This cannot retract an HTTPS
    /// operation already accepted upstream.
    pub fn revoke(self) -> Result<(), Denied> {
        self.1.store(true, Ordering::Release);
        self.0
            .shutdown(Shutdown::Both)
            .map_err(|_| Denied::Transport)
    }
}

impl Broker {
    pub fn serve(self) -> Result<(), Denied> {
        let deadline = self.gateway.proxy.expires;
        self.respond(deadline, Ok)
    }
}

impl<H> Broker<super::scoped::Approved<'_, H>> {
    /// The resolver never runs for an incomplete or already revoked request.
    /// Resolution and transport consume the same original grant deadline.
    pub fn serve_with(
        self,
        resolve: impl FnOnce(H) -> Result<zeroize::Zeroizing<String>, Denied>,
    ) -> Result<(), Denied> {
        self.serve_scoped(|handle, _| resolve(handle))
    }

    /// A bound credential store must see the validated grant in addition to
    /// the opaque handle. Neither value crosses the worker socket.
    pub fn serve_scoped(
        self,
        resolve: impl FnOnce(H, &super::RegistryGrant<'_>) -> Result<zeroize::Zeroizing<String>, Denied>,
    ) -> Result<(), Denied> {
        let deadline = self.gateway.expires();
        self.respond(deadline, |grant| grant.issue_scoped(resolve))
    }
}

impl<G> Broker<G> {
    fn respond(
        self,
        deadline: Instant,
        issue: impl FnOnce(G) -> Result<RegistryGateway, Denied>,
    ) -> Result<(), Denied> {
        if self.revoked.load(Ordering::Acquire) {
            return Err(Denied::OutsideJob);
        }
        serve(self.socket, deadline, move || {
            if self.revoked.load(Ordering::Acquire) {
                return Err(Denied::OutsideJob);
            }
            let gateway = issue(self.gateway)?;
            if self.revoked.load(Ordering::Acquire) {
                return Err(Denied::OutsideJob);
            }
            gateway.releases()
        })
    }
}

fn remaining(deadline: Instant) -> Result<Duration, Denied> {
    let time = deadline.saturating_duration_since(Instant::now());
    if time.is_zero() {
        Err(Denied::Expired)
    } else {
        Ok(time)
    }
}

pub(super) fn serve(
    mut socket: UnixStream,
    deadline: Instant,
    fetch: impl FnOnce() -> Result<Vec<String>, Denied>,
) -> Result<(), Denied> {
    // The controller may retain a duplicate descriptor for revocation.
    // Shut down both directions even if parsing or the remote read fails.
    let result = (|| {
        let mut request = [0u8; REQUEST.len() + 1];
        let mut offset = 0;
        loop {
            socket
                .set_read_timeout(Some(remaining(deadline)?))
                .map_err(|_| Denied::Transport)?;
            let n = socket
                .read(&mut request[offset..])
                .map_err(|_| Denied::Transport)?;
            if n == 0 {
                break;
            }
            offset += n;
            if !REQUEST.starts_with(&request[..offset]) {
                return Err(Denied::OutsideJob);
            }
        }
        if offset != REQUEST.len() {
            return Err(Denied::OutsideJob);
        }
        remaining(deadline)?;
        let versions = fetch()?;
        let mut body = ResponseBuffer::new(RESPONSE_LIMIT);
        serde_json::to_writer(&mut body, &versions).map_err(|_| Denied::InvalidResponse)?;
        drop(versions);
        let mut bytes = body.bytes.as_slice();
        while !bytes.is_empty() {
            socket
                .set_write_timeout(Some(remaining(deadline)?))
                .map_err(|_| Denied::Transport)?;
            let count = socket.write(bytes).map_err(|_| Denied::Transport)?;
            if count == 0 {
                return Err(Denied::Transport);
            }
            bytes = &bytes[count..];
        }
        Ok(())
    })();
    let _ = socket.shutdown(Shutdown::Both);
    result
}

impl Worker {
    /// Transfer the sole capability into the selected child's process.
    pub fn into_fd(self) -> OwnedFd {
        self.0.into()
    }
    pub fn from_fd(fd: OwnedFd) -> Self {
        Self(UnixStream::from(fd))
    }

    pub fn releases(self, timeout: Duration) -> Result<Vec<String>, Denied> {
        let deadline = Instant::now() + timeout.min(Duration::from_secs(30));
        self.exchange(|| remaining(deadline))
    }

    fn exchange(
        mut self,
        mut budget: impl FnMut() -> Result<Duration, Denied>,
    ) -> Result<Vec<String>, Denied> {
        // A successful partial read must not renew the worker lease.
        let mut request = REQUEST;
        while !request.is_empty() {
            self.0
                .set_write_timeout(Some(budget()?))
                .map_err(|_| Denied::Transport)?;
            let written = self.0.write(request).map_err(socket_error)?;
            if written == 0 {
                return Err(Denied::Transport);
            }
            request = &request[written..];
        }
        self.0
            .shutdown(Shutdown::Write)
            .map_err(|_| Denied::Transport)?;
        let mut data = ResponseBuffer::new(RESPONSE_LIMIT);
        let mut chunk = zeroize::Zeroizing::new([0; 8192]);
        loop {
            self.0
                .set_read_timeout(Some(budget()?))
                .map_err(|_| Denied::Transport)?;
            let end = data.window(chunk.len());
            let size = self.0.read(&mut chunk[..end]).map_err(socket_error)?;
            if size == 0 {
                break;
            }
            data.write_all(&chunk[..size])
                .map_err(|_| Denied::InvalidResponse)?;
        }
        budget()?;
        let versions = serde_json::from_slice(&data.bytes).map_err(|_| Denied::InvalidResponse)?;
        budget()?;
        Ok(versions)
    }
}

fn socket_error(error: std::io::Error) -> Denied {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => Denied::Expired,
        _ => Denied::Transport,
    }
}

/// Exercise a real grant, TLS client and child process against a local registry.
/// Synchronize revocation with a completed request, before broker admission.
#[cfg(all(test, target_os = "linux"))]
pub(super) fn exercise_child(gateway: RegistryGateway, cancel: bool) {
    let (broker, worker, lease) = bind(gateway).unwrap();
    check_child(worker, lease, cancel, || broker.serve());
}

#[cfg(all(test, target_os = "linux"))]
use super::RegistryGrant;

#[cfg(all(test, target_os = "linux"))]
pub(super) fn exercise_scoped<H>(
    route: super::scoped::Approved<'_, H>,
    ca: std::path::PathBuf,
    resolve: impl FnOnce(H, &RegistryGrant<'_>) -> Result<zeroize::Zeroizing<String>, Denied>,
    cancel: bool,
) {
    let (broker, worker, lease) = bind_scoped(route).unwrap();
    let deadline = broker.gateway.expires();
    check_child(worker, lease, cancel, || {
        broker.respond(deadline, |grant| {
            let mut gateway = grant.issue_scoped(resolve)?;
            gateway.proxy.transport.test_ca = Some(ca);
            Ok(gateway)
        })
    });
}

#[cfg(all(test, target_os = "linux"))]
fn check_child(
    worker: Worker,
    lease: Revocation,
    cancel: bool,
    serve_request: impl FnOnce() -> Result<(), Denied>,
) {
    use std::process::{Command, Stdio};
    let mut child = Command::new("/usr/bin/python3")
        .env_clear()
        .current_dir("/")
        .args([
            "-I",
            "-c",
            r#"import os, signal, socket, sys
signal.alarm(12)
# CPython can set LC_CTYPE during isolated interpreter startup.
assert set(os.environ).issubset({"LC_CTYPE"})
conn = socket.socket(fileno=0)
conn.settimeout(10)
conn.sendall(b"RENOVO/1 RELEASES\n")
conn.shutdown(socket.SHUT_WR)
sys.stdout.buffer.write(b"!")
sys.stdout.buffer.flush()
try:
    data = conn.makefile("rb").read(1024)
except ConnectionResetError:
    data = b""
assert data == (b"" if sys.argv[1] == "cancel" else b'["1.2.3"]')
"#,
            if cancel { "cancel" } else { "read" },
        ])
        .stdin(Stdio::from(worker.into_fd()))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut ready = [0; 1];
    child.stdout.take().unwrap().read_exact(&mut ready).unwrap();
    assert_eq!(ready, *b"!");
    if cancel {
        lease.revoke().unwrap();
    }
    let result = serve_request();
    let status = child.wait().unwrap();
    assert!(status.success());
    if cancel {
        assert_eq!(result, Err(Denied::OutsideJob));
    } else {
        result.unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    const WAIT: Duration = Duration::from_secs(5);
    #[test]
    fn scoped_channel_defers_resolution_until_request_and_eof() {
        use crate::isolation::{gateway_tests, scoped};
        let job = gateway_tests::job();
        for mode in ["closed", "revoked", "extra", "failed", "during"] {
            let binding = scoped::Binding {
                grant: gateway_tests::grant(),
                handle: 7,
            };
            let route = scoped::preflight("owner/repo", &job, vec![binding])
                .unwrap()
                .pop()
                .unwrap();
            let (broker, mut worker, revoke) = bind_scoped(route).unwrap();
            if mode != "closed" {
                worker.0.write_all(REQUEST).unwrap();
            }
            if mode == "extra" {
                worker.0.write_all(b"x").unwrap();
            }
            worker.0.shutdown(Shutdown::Write).unwrap();
            if mode == "revoked" {
                revoke.revoke().unwrap();
                assert_eq!(
                    broker.serve_with(|_| panic!("unexpected read")),
                    Err(Denied::OutsideJob)
                );
                continue;
            }
            let mut calls = 0;
            let result = broker.serve_scoped(|handle, grant| {
                assert_eq!(handle, 7);
                let expected = gateway_tests::grant();
                assert_eq!(grant.repository, expected.repository);
                assert_eq!(grant.workspace, expected.workspace);
                assert_eq!(grant.manager, expected.manager);
                assert_eq!(grant.datasource, expected.datasource);
                assert_eq!(grant.package, expected.package);
                assert_eq!(grant.endpoint, expected.endpoint);
                calls += 1;
                if mode == "during" {
                    revoke.revoke().unwrap();
                    Ok(zeroize::Zeroizing::new("synthetic".into()))
                } else {
                    Err(Denied::InvalidCredential)
                }
            });
            assert_eq!(calls, usize::from(matches!(mode, "failed" | "during")));
            assert_eq!(
                result,
                Err(if mode == "failed" {
                    Denied::InvalidCredential
                } else {
                    Denied::OutsideJob
                })
            );
            let mut reply = Vec::new();
            worker.0.read_to_end(&mut reply).unwrap();
            assert!(reply.is_empty());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn scoped_socket_checks_file_binding_and_revocation_before_transport() {
        use crate::isolation::{
            gateway_tests,
            scoped::{
                self,
                local::{PrivateFiles, SecretStore},
            },
        };
        use serde_json::json;
        use std::{fs, os::unix::fs::PermissionsExt};
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let file = root.path().join("approved");
        let mut store = PrivateFiles::open_scoped(root.path()).unwrap();
        let job = gateway_tests::job();
        for manager in ["dockerfile", "npm"] {
            let header = json!({
                "schema":1,"handle":"approved","manager":manager,
                "repository":"owner/repo","workspace":"web","package":"demo",
                "datasource":"npm","endpoint":"https://registry.example.invalid/demo"
            });
            fs::write(&file, format!("{header}\nsynthetic")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
            let binding = scoped::Binding {
                grant: gateway_tests::grant(),
                handle: "approved",
            };
            let route = scoped::preflight("owner/repo", &job, vec![binding])
                .unwrap()
                .pop()
                .unwrap();
            let (broker, mut worker, lease) = bind_scoped(route).unwrap();
            worker.0.write_all(REQUEST).unwrap();
            worker.0.shutdown(Shutdown::Write).unwrap();
            let mut resolved = None;
            let result = broker.serve_scoped(|handle, grant| {
                let token = store.resolve_for(handle, grant);
                resolved = Some(token.is_ok());
                // Never contact a registry, even for a valid file.
                lease.revoke()?;
                token
            });
            assert_eq!(resolved, Some(manager == "npm"));
            assert_eq!(result, Err(Denied::OutsideJob));
            let mut reply = Vec::new();
            worker.0.read_to_end(&mut reply).unwrap();
            assert!(reply.is_empty());
        }
    }

    #[test]
    fn worker_does_not_renew_deadline_after_progress() {
        let (mut server, client) = UnixStream::pair().unwrap();
        server.write_all(br#"["1.2.3"]"#).unwrap();
        server.shutdown(Shutdown::Write).unwrap();
        // Permit the request and first read, then expire before EOF.
        let mut budget = [WAIT, WAIT].into_iter();
        let result = Worker(client).exchange(|| budget.next().ok_or(Denied::Expired));
        assert_eq!(result, Err(Denied::Expired));
        let mut request = Vec::new();
        server.read_to_end(&mut request).unwrap();
        assert_eq!(request, REQUEST);
    }

    #[test]
    fn worker_with_no_time_never_sends_a_request() {
        let (mut server, client) = UnixStream::pair().unwrap();
        assert_eq!(
            Worker(client).releases(Duration::ZERO),
            Err(Denied::Expired)
        );
        let mut request = Vec::new();
        server.read_to_end(&mut request).unwrap();
        assert!(request.is_empty());
    }

    #[test]
    fn capability_has_no_address_or_header_fields() {
        let (s, c) = UnixStream::pair().unwrap();
        let _revocation = Revocation(s.try_clone().unwrap(), Arc::default());
        let t = thread::spawn(move || serve(s, Instant::now() + WAIT, || Ok(vec!["1.2.3".into()])));
        let worker = Worker::from_fd(Worker(c).into_fd());
        assert_eq!(worker.releases(WAIT).unwrap(), ["1.2.3"]);
        t.join().unwrap().unwrap();
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn child_receives_a_single_private_descriptor() {
        use std::process::{Command, Stdio};
        let (s, c) = UnixStream::pair().unwrap();
        let child = Command::new("/usr/bin/python3")
            .env_clear()
            .current_dir("/")
            .args([
                "-I",
                "-c",
                r#"import json, os, socket
assert not any("TOKEN" in name for name in os.environ)
conn = socket.socket(fileno=0)
conn.settimeout(10)
conn.sendall(b"RENOVO/1 RELEASES\n")
conn.shutdown(socket.SHUT_WR)
assert json.load(conn.makefile("rb")) == ["1.2.3"]
"#,
            ])
            .stdin(Stdio::from(Worker(c).into_fd()))
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        serve(s, Instant::now() + Duration::from_secs(15), || {
            Ok(vec!["1.2.3".into()])
        })
        .unwrap();
        assert!(child.wait_with_output().unwrap().status.success());
    }

    #[test]
    fn malformed_repeated_and_revoked_requests_do_not_fetch() {
        for packet in [
            b"".as_slice(),
            b"GET /other",
            b"RENOVO/1 RELEASES\nRENOVO/1 RELEASES\n",
        ] {
            let (s, mut c) = UnixStream::pair().unwrap();
            c.write_all(packet).unwrap();
            c.shutdown(Shutdown::Write).unwrap();
            assert_eq!(
                serve(s, Instant::now() + WAIT, || panic!("unexpected read")),
                Err(Denied::OutsideJob)
            );
        }
        let (s, _c) = UnixStream::pair().unwrap();
        Revocation(s.try_clone().unwrap(), Arc::default())
            .revoke()
            .unwrap();
        assert!(serve(s, Instant::now() + WAIT, || panic!("revoked")).is_err());
    }
}
