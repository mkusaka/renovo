//! Supervisor for one trusted Renovo executable and one metadata grant.
//! Assumes the controller has closed unrelated descriptors on exec.
//! This separates data flow. It does not isolate OS users or networks.
use super::{Denied, RESPONSE_LIMIT};
use crate::sandbox::Cancellation;
use std::{
    io::{ErrorKind, Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const INPUT_LIMIT: usize = 64 * 1024;

struct Process(Option<Child>);

impl Process {
    fn start(mut cmd: Command, input: UnixStream, output: UnixStream) -> Result<Self, Denied> {
        let child = cmd
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::from(OwnedFd::from(input)))
            .stdout(Stdio::from(OwnedFd::from(output)))
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Denied::Transport)?;
        Ok(Self(Some(child)))
    }

    fn poll(&mut self) -> Result<bool, Denied> {
        if let Some(child) = &mut self.0 {
            let Some(status) = child.try_wait().map_err(|_| Denied::Transport)? else {
                return Ok(false);
            };
            self.0 = None;
            if !status.success() {
                return Err(Denied::Transport);
            }
        }
        Ok(true)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn check(deadline: Instant, cancel: &Cancellation) -> Result<(), Denied> {
    if cancel.is_cancelled() {
        Err(Denied::OutsideJob)
    } else if Instant::now() >= deadline {
        Err(Denied::Expired)
    } else {
        Ok(())
    }
}

/// Call only from the trusted Renovo CLI, installed at an immutable path.
/// The caller owns and clears the bounded grant buffer. Neither child gets
/// grant data through arguments or environment variables. The caller must
/// discard the result on cancellation. Termination reaps both direct children
/// but cannot revoke a registry request, or a curl subprocess already started.
/// Process creation and kernel reaping are outside the polling time bound.
pub fn run(input: &[u8], timeout: Duration, cancel: &Cancellation) -> Result<Vec<String>, Denied> {
    run_mode(input, timeout, cancel, "lookup-channel")
}

pub(super) fn public_plan(input: &[u8]) -> Result<Vec<String>, Denied> {
    run_mode(
        input,
        Duration::from_secs(15),
        &Cancellation::default(),
        "public-channel",
    )
}

fn run_mode(
    input: &[u8],
    timeout: Duration,
    cancel: &Cancellation,
    broker: &'static str,
) -> Result<Vec<String>, Denied> {
    let deadline = Instant::now() + timeout.min(Duration::from_secs(30));
    check(deadline, cancel)?;
    if input.is_empty() || input.len() > INPUT_LIMIT {
        return Err(Denied::OutsideJob);
    }
    #[cfg(target_os = "linux")]
    let executable = std::path::PathBuf::from("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let executable = std::env::current_exe().map_err(|_| Denied::Transport)?;
    if !executable.is_absolute() {
        return Err(Denied::Transport);
    }
    let mut gateway = Command::new(&executable);
    gateway.arg(broker);
    let mut worker = Command::new(&executable);
    worker.arg("read-channel");
    supervise(input, deadline, cancel, gateway, worker)
}

fn supervise(
    mut input: &[u8],
    deadline: Instant,
    cancel: &Cancellation,
    gateway: Command,
    worker: Command,
) -> Result<Vec<String>, Denied> {
    let (server, client) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let (mut grant, private) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let (output, mut result) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    grant.set_nonblocking(true).map_err(|_| Denied::Transport)?;
    result
        .set_nonblocking(true)
        .map_err(|_| Denied::Transport)?;
    // Child descriptors come from CLOEXEC socket pairs. In particular,
    // only the broker receives the reading end of the grant stream.
    let mut broker = Process::start(gateway, private, server)?;
    check(deadline, cancel)?;
    let mut reader = Process::start(worker, client, output)?;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let mut eof = false;
    loop {
        check(deadline, cancel)?;
        let mut progress = false;
        if !input.is_empty() {
            match grant.write(input) {
                Ok(0) => return Err(Denied::Transport),
                Ok(n) => {
                    input = &input[n..];
                    if input.is_empty() {
                        grant
                            .shutdown(std::net::Shutdown::Write)
                            .map_err(|_| Denied::Transport)?;
                    }
                    progress = true;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => return Err(Denied::Transport),
            }
        }
        if !eof {
            match result.read(&mut chunk) {
                Ok(0) => eof = true,
                Ok(n) => {
                    if n > RESPONSE_LIMIT - bytes.len() {
                        return Err(Denied::InvalidResponse);
                    }
                    bytes.extend_from_slice(&chunk[..n]);
                    progress = true;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => return Err(Denied::Transport),
            }
        }
        let broker_done = broker.poll()?;
        let reader_done = reader.poll()?;
        if eof && broker_done && reader_done {
            if !input.is_empty() {
                return Err(Denied::Transport);
            }
            let versions = serde_json::from_slice(&bytes).map_err(|_| Denied::InvalidResponse)?;
            check(deadline, cancel)?;
            return Ok(versions);
        }
        if !progress {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    // Substitute only the child roles. Exercise the production descriptor
    // setup, cancellation, exit status checks and bounded result collection.
    fn child(program: &str) -> Command {
        let mut command = Command::new("/usr/bin/python3");
        command.env("RENOVO_SHOULD_BE_CLEARED", "sentinel");
        command.args(["-I", "-c", program]);
        command
    }

    const GRANT: &[u8] = b"synthetic-envelope";
    const GATEWAY: &str = r#"import os, socket, sys
assert set(os.environ) <= {"LC_CTYPE"}
assert len(sys.argv) == 1 and len(sys.stdin.buffer.read()) == 18
s = socket.socket(fileno=1)
assert s.makefile("rb").read() == b"RENOVO/1 RELEASES\n"
s.sendall(b'["1.2.3"]')
"#;
    const WORKER: &str = r#"import os, socket, sys
assert set(os.environ) <= {"LC_CTYPE"}
assert len(sys.argv) == 1
s = socket.socket(fileno=0)
s.sendall(b"RENOVO/1 RELEASES\n")
s.shutdown(socket.SHUT_WR)
data = s.makefile("rb").read()
assert data == b'["1.2.3"]'
sys.stdout.buffer.write(data)
"#;

    #[test]
    fn private_streams_and_both_statuses_are_required() {
        for (gateway, worker, accepted) in [
            (GATEWAY.to_owned(), WORKER.to_owned(), true),
            (format!("{GATEWAY}\nsys.exit(1)"), WORKER.to_owned(), false),
            (GATEWAY.to_owned(), format!("{WORKER}\nsys.exit(1)"), false),
        ] {
            let result = supervise(
                GRANT,
                Instant::now() + Duration::from_secs(10),
                &Cancellation::default(),
                child(&gateway),
                child(&worker),
            );
            if accepted {
                assert_eq!(result.unwrap(), ["1.2.3"]);
            } else {
                assert_eq!(result, Err(Denied::Transport));
            }
        }
    }

    #[test]
    fn cancellation_and_timeout_interrupt_blocked_peers() {
        for cancel in [false, true] {
            let signal = Cancellation::default();
            let blocked = "import time; time.sleep(20)";
            let start = Instant::now();
            let result = std::thread::scope(|scope| {
                if cancel {
                    scope.spawn(|| {
                        std::thread::sleep(Duration::from_millis(100));
                        signal.cancel();
                    });
                }
                let limit = if cancel {
                    Duration::from_secs(10)
                } else {
                    Duration::from_millis(100)
                };
                supervise(
                    GRANT,
                    start + limit,
                    &signal,
                    child(blocked),
                    child(blocked),
                )
            });
            assert_eq!(
                result,
                Err(if cancel {
                    Denied::OutsideJob
                } else {
                    Denied::Expired
                })
            );
            assert!(start.elapsed() < Duration::from_secs(10));
        }
    }
}
