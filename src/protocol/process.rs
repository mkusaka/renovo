//! One fresh, trusted non-forking provider per protocol call.
use super::{MAX, client::Frame};
use std::{
    io::{self, Read, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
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

// Our socket is blocking with a per-call timeout. Unix can report the
// elapsed socket timer as EAGAIN even when the caller expects a deadline.
fn socket_error(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::WouldBlock {
        io::ErrorKind::TimedOut.into()
    } else {
        error
    }
}

/// Pass this exchange to Client::connect. The operator selects an immutable
/// absolute executable outside the checkout. This does not sandbox the process.
pub fn exchange(
    executable: &Path,
    timeout: Duration,
    mut request: &[u8],
    out: &mut Frame,
) -> io::Result<()> {
    if !executable.is_absolute()
        || timeout.is_zero()
        || timeout > Duration::from_secs(60)
        || request.is_empty()
        || request.len() > MAX
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let deadline = Instant::now() + timeout;
    let dir = tempfile::tempdir()?;
    let (mut socket, peer) = UnixStream::pair()?;
    let mut child = Command::new(executable)
        .arg("provider")
        .current_dir(dir.path())
        .env_clear()
        .stdin(Stdio::from(OwnedFd::from(peer.try_clone()?)))
        .stdout(Stdio::from(OwnedFd::from(peer)))
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| {
        while !request.is_empty() {
            socket.set_write_timeout(Some(remaining(deadline)?))?;
            let written = socket.write(request).map_err(socket_error)?;
            if written == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            request = &request[written..];
        }
        socket.shutdown(Shutdown::Write)?;
        let mut buf = [0; 8192];
        loop {
            socket.set_read_timeout(Some(remaining(deadline)?))?;
            let n = socket.read(&mut buf).map_err(socket_error)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
        }
        loop {
            let left = remaining(deadline)?;
            if let Some(status) = child.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(io::Error::other("provider failed"))
                };
            }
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
