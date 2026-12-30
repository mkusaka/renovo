//! One fresh, trusted non-forking provider per protocol call.
use super::{MAX, client::Frame};
use std::{
    cell::Cell,
    io::{self, Read, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::fs::MetadataExt, unix::net::UnixStream},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or(io::ErrorKind::TimedOut.into())
}

const STDERR_LIMIT: usize = 64 * 1024;
const IO_SLICE: Duration = Duration::from_millis(50);

// Drain diagnostics while both reading and writing the protocol socket.
// A peer blocked on stderr must not stall an otherwise valid exchange.
struct Diagnostics {
    socket: UnixStream,
    deadline: Instant,
    budget: usize,
    scratch: zeroize::Zeroizing<[u8; 4096]>,
}

impl Diagnostics {
    fn pair(deadline: Instant) -> io::Result<(Self, UnixStream)> {
        let (socket, sink) = UnixStream::pair()?;
        socket.set_nonblocking(true)?;
        let stream = Self {
            socket,
            deadline,
            budget: STDERR_LIMIT,
            scratch: zeroize::Zeroizing::new([0; 4096]),
        };
        Ok((stream, sink))
    }

    fn discard(&mut self, exited: bool) -> io::Result<()> {
        loop {
            remaining(self.deadline)?;
            // Consume at most one excess byte to detect an overflow.
            let limit = self.scratch.len().min(self.budget + 1);
            match self.socket.read(&mut self.scratch[..limit]) {
                Ok(0) => return Ok(()),
                Ok(count) => {
                    self.budget = self
                        .budget
                        .checked_sub(count)
                        .ok_or_else(|| io::Error::other("provider diagnostic limit"))?;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if exited {
                        return Err(io::Error::other("provider diagnostic socket still open"));
                    }
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
        }
    }
}

fn stalled(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

/// Pass this exchange to Client::connect. The operator selects an immutable
/// absolute executable outside the checkout. This does not sandbox the process.
pub fn exchange(
    executable: &Path,
    timeout: Duration,
    request: &[u8],
    out: &mut Frame,
) -> io::Result<()> {
    Session::new(executable, timeout, false)?.exchange(request, out)
}

/// A single read-only comparison with one absolute deadline. Optional
/// recovery is budgeted across negotiation, extraction and edits together.
/// Only use recovery with side-effect-free providers.
pub struct Session<'a> {
    executable: &'a Path,
    identity: std::fs::Metadata,
    deadline: Instant,
    retry: Cell<bool>,
}

impl<'a> Session<'a> {
    pub fn new(executable: &'a Path, timeout: Duration, recover: bool) -> io::Result<Self> {
        if !executable.is_absolute() || timeout.is_zero() || timeout > Duration::from_secs(60) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let deadline = Instant::now() + timeout;
        let identity = executable.metadata()?;
        if !identity.is_file() || identity.mode() & 0o111 == 0 || identity.mode() & 0o6000 != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            executable,
            identity,
            deadline,
            retry: Cell::new(recover),
        })
    }

    // Detect deployment changes across the audit, including an update
    // between a lost request and its replay. Access time may change on exec.
    fn check_identity(&self) -> io::Result<()> {
        let before = &self.identity;
        let now = self.executable.metadata()?;
        if now.dev() != before.dev()
            || now.ino() != before.ino()
            || now.mode() != before.mode()
            || now.uid() != before.uid()
            || now.gid() != before.gid()
            || now.len() != before.len()
            || now.ctime() != before.ctime()
            || now.ctime_nsec() != before.ctime_nsec()
            || now.mtime() != before.mtime()
            || now.mtime_nsec() != before.mtime_nsec()
        {
            return Err(io::Error::other("provider changed"));
        }
        Ok(())
    }

    pub fn exchange(&self, request: &[u8], out: &mut Frame) -> io::Result<()> {
        if request.is_empty() || request.len() > MAX || !out.is_fresh() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.deliver(request, out).inspect_err(|_| out.reject())
    }

    fn deliver(&self, request: &[u8], out: &mut Frame) -> io::Result<()> {
        loop {
            remaining(self.deadline)?;
            self.check_identity()?;
            let result = attempt(self.executable, self.deadline, request, out)?;
            self.check_identity()?;
            remaining(self.deadline)?;
            match result {
                Outcome::Delivered => return Ok(()),
                Outcome::Lost if self.retry.replace(false) => continue,
                Outcome::Lost => return Err(io::Error::other("provider lost")),
            }
        }
    }
}

enum Outcome {
    Delivered,
    Lost,
}

fn attempt(
    executable: &Path,
    deadline: Instant,
    mut request: &[u8],
    out: &mut Frame,
) -> io::Result<Outcome> {
    let dir = tempfile::tempdir()?;
    let (mut socket, peer) = UnixStream::pair()?;
    let (mut diagnostics, sink) = Diagnostics::pair(deadline)?;
    let mut child = Command::new(executable)
        .arg("provider")
        .current_dir(dir.path())
        .env_clear()
        .stdin(Stdio::from(OwnedFd::from(peer.try_clone()?)))
        .stdout(Stdio::from(OwnedFd::from(peer)))
        .stderr(Stdio::from(OwnedFd::from(sink)))
        .spawn()?;
    let result = (|| {
        while !request.is_empty() {
            diagnostics.discard(false)?;
            socket.set_write_timeout(Some(remaining(deadline)?.min(IO_SLICE)))?;
            let written = match socket.write(request) {
                Err(error) if stalled(&error) => continue,
                result => result?,
            };
            if written == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            request = &request[written..];
        }
        socket.shutdown(Shutdown::Write)?;
        let mut buf = [0; 8192];
        loop {
            diagnostics.discard(false)?;
            socket.set_read_timeout(Some(remaining(deadline)?.min(IO_SLICE)))?;
            let limit = buf.len().min(MAX - out.bytes().len() + 1);
            let n = match socket.read(&mut buf[..limit]) {
                Err(error) if stalled(&error) => continue,
                result => result?,
            };
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
        }
        loop {
            remaining(deadline)?;
            if let Some(status) = child.try_wait()? {
                diagnostics.discard(true)?;
                return if status.success() {
                    Ok(Outcome::Delivered)
                } else if status.code().is_none()
                    && out.is_fresh()
                    && diagnostics.budget == STDERR_LIMIT
                {
                    // The complete request was sent and the socket reached EOF.
                    // try_wait already reaped this child. Never concatenate replies.
                    Ok(Outcome::Lost)
                } else {
                    Err(io::Error::other("provider failed"))
                };
            }
            diagnostics.discard(false)?;
            let left = remaining(deadline)?;
            std::thread::sleep(left.min(Duration::from_millis(2)));
        }
    })();
    if result.is_err() {
        drop(socket);
        let _ = child.kill();
        child.wait()?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_deadline_and_retained_writer_are_not_clean_eof() {
        let deadline = Instant::now() + Duration::from_secs(10);
        let (mut diagnostics, writer) = Diagnostics::pair(deadline).unwrap();
        let mut retained = writer.try_clone().unwrap();
        drop(writer);
        diagnostics.discard(false).unwrap();
        assert!(diagnostics.discard(true).is_err());
        for _ in 0..64 {
            retained.write_all(&[1; 1024]).unwrap();
            diagnostics.discard(false).unwrap();
        }
        assert_eq!(diagnostics.budget, 0);
        retained.write_all(&[1]).unwrap();
        drop(retained);
        assert!(diagnostics.discard(true).is_err());

        let (mut late, _writer) = Diagnostics::pair(Instant::now()).unwrap();
        let error = late.discard(false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
