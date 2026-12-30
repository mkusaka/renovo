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
fn discard(mut stream: &UnixStream, budget: &mut usize, exited: bool) -> io::Result<()> {
    let mut scratch = zeroize::Zeroizing::new([0; 4096]);
    loop {
        match stream.read(&mut scratch[..]) {
            Ok(0) => return Ok(()),
            Ok(count) => {
                *budget = budget
                    .checked_sub(count)
                    .ok_or_else(|| io::Error::other("provider diagnostic limit"))?;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && !exited => return Ok(()),
            Err(e) => return Err(e),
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
    let (diagnostics, sink) = UnixStream::pair()?;
    diagnostics.set_nonblocking(true)?;
    let mut budget = STDERR_LIMIT;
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
            discard(&diagnostics, &mut budget, false)?;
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
            discard(&diagnostics, &mut budget, false)?;
            socket.set_read_timeout(Some(remaining(deadline)?.min(IO_SLICE)))?;
            let n = match socket.read(&mut buf) {
                Err(error) if stalled(&error) => continue,
                result => result?,
            };
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
        }
        loop {
            let left = remaining(deadline)?;
            if let Some(status) = child.try_wait()? {
                discard(&diagnostics, &mut budget, true)?;
                return if status.success() {
                    Ok(Outcome::Delivered)
                } else if status.code().is_none() && out.is_fresh() && budget == STDERR_LIMIT {
                    // The complete request was sent and the socket reached EOF.
                    // try_wait already reaped this child. Never concatenate replies.
                    Ok(Outcome::Lost)
                } else {
                    Err(io::Error::other("provider failed"))
                };
            }
            discard(&diagnostics, &mut budget, false)?;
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
