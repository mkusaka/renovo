//! Bound the entire Podman invocation, including preflight and attached I/O.
//! A worker has no control over the supervisor-generated cleanup target.
use super::{Limits, SandboxError};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Default)]
pub struct Cancellation(Arc<Signal>);

#[derive(Default)]
struct Signal {
    stopped: AtomicBool,
    remaining_output: Option<AtomicUsize>,
}

impl Cancellation {
    /// Share a cumulative artifact stdout limit across this signal's clones.
    /// Use one fresh signal per batch. Returned bytes remain charged even
    /// after a worker exits. Container memory limits remain independent.
    #[must_use]
    pub fn with_output_limit(bytes: usize) -> Self {
        Self(Arc::new(Signal {
            stopped: AtomicBool::new(false),
            remaining_output: Some(AtomicUsize::new(bytes)),
        }))
    }

    /// Snapshot of unclaimed artifact bytes. Control operations such as
    /// Podman preflight and cleanup do not count towards this limit.
    #[must_use]
    pub fn remaining_output_bytes(&self) -> Option<usize> {
        self.0
            .remaining_output
            .as_ref()
            .map(|n| n.load(Ordering::Relaxed))
    }

    pub fn cancel(&self) {
        self.0.stopped.store(true, Ordering::Release);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.stopped.load(Ordering::Acquire)
    }

    pub(super) fn check(&self) -> Result<(), SandboxError> {
        if self.is_cancelled() {
            return Err(SandboxError::Cancelled);
        }
        Ok(())
    }
}

#[cfg(not(unix))]
pub(super) fn run(
    _: Vec<String>,
    _: Limits,
    _: &Cancellation,
    _: Option<&[u8]>,
    _: usize,
) -> Result<Vec<u8>, SandboxError> {
    Err(SandboxError::Unavailable)
}

#[cfg(unix)]
pub(super) use unix::{run, run_recorded, supervise};

#[cfg(unix)]
mod unix {
    use super::*;
    use crate::sandbox::{check_host, podman};
    use std::io::{ErrorKind, Read, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const POLL: Duration = Duration::from_millis(10);
    const CLEANUP: Duration = Duration::from_secs(5);

    fn socket() -> Result<(UnixStream, Stdio), SandboxError> {
        let (ours, theirs) = UnixStream::pair().map_err(|_| SandboxError::Unavailable)?;
        ours.set_nonblocking(true)
            .map_err(|_| SandboxError::Unavailable)?;
        Ok((ours, Stdio::from(OwnedFd::from(theirs))))
    }

    struct Guard(Option<Child>);
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(mut process) = self.0.take() {
                let _ = process.kill();
                let _ = process.wait();
            }
        }
    }

    fn alive(deadline: Instant, cancellation: &Cancellation) -> Result<(), SandboxError> {
        cancellation.check()?;
        if Instant::now() >= deadline {
            return Err(SandboxError::TimedOut);
        }
        Ok(())
    }

    pub(in crate::sandbox) fn supervise(
        command: Command,
        deadline: Instant,
        cancellation: &Cancellation,
        input: Option<&[u8]>,
        limit: usize,
    ) -> Result<Vec<u8>, SandboxError> {
        // Podman info, inspection and cleanup are control operations.
        supervise_stream(command, deadline, cancellation, input, limit, None)
    }

    mod output;
    use output::claim;

    // Round short reads to powers of two. Cap each growth step at
    // 512 KiB of slack, or 8 MiB across sixteen active batch workers.
    fn reserve_chunk(incoming: &mut Vec<u8>, additional: usize, limit: usize) -> bool {
        let required = incoming.len() + additional; // Checked by append_chunk.
        let capacity = incoming.capacity();
        if required <= capacity {
            return true;
        }
        let requested = required
            .checked_next_power_of_two()
            .unwrap_or(limit)
            .min(capacity.saturating_add(512 * 1024))
            .max(required)
            .min(limit);
        incoming
            .try_reserve_exact(requested - incoming.len())
            .is_ok()
    }

    fn finish_output(incoming: Vec<u8>) -> Vec<u8> {
        // Retain no growth slack across completed jobs, including outputs
        // converted to String without copying by artifact readers.
        incoming.into_boxed_slice().into_vec()
    }

    // Reserve before retaining. A read already in flight may complete
    // after a sibling cancels, but still needs its own byte reservation.
    fn append_chunk(
        incoming: &mut Vec<u8>,
        chunk: &[u8],
        limit: usize,
        batch: Option<&AtomicUsize>,
        cancellation: &Cancellation,
    ) -> Result<(), SandboxError> {
        if chunk.len() > limit.saturating_sub(incoming.len())
            || batch.is_some_and(|remaining| !claim(remaining, chunk.len()))
            || !reserve_chunk(incoming, chunk.len(), limit)
        {
            if batch.is_some() {
                cancellation.cancel();
            }
            return Err(SandboxError::InvalidArtifact);
        }
        incoming.extend_from_slice(chunk);
        Ok(())
    }

    #[cfg(test)]
    mod output_replay;

    fn supervise_stream(
        mut command: Command,
        deadline: Instant,
        cancellation: &Cancellation,
        input: Option<&[u8]>,
        limit: usize,
        batch: Option<&AtomicUsize>,
    ) -> Result<Vec<u8>, SandboxError> {
        alive(deadline, cancellation)?;
        let mut writer = None;
        let mut reader = None;
        if input.is_some() {
            let (stream, fd) = socket()?;
            writer = Some(stream);
            command.stdin(fd);
        }
        if limit > 0 {
            let (stream, fd) = socket()?;
            reader = Some(stream);
            command.stdout(fd);
        }
        let process = command.spawn().map_err(|_| SandboxError::Unavailable)?;
        drop(command);
        let mut child = Guard(Some(process));
        let mut incoming = Vec::new();
        let mut outgoing = input.unwrap_or_default();
        let mut chunk = [0; 16 * 1024];
        loop {
            alive(deadline, cancellation)?;
            let mut progress = false;
            if let Some(stream) = &mut writer {
                if !outgoing.is_empty() {
                    match stream.write(outgoing) {
                        Ok(0) => return Err(SandboxError::Failed),
                        Ok(n) => {
                            outgoing = &outgoing[n..];
                            progress = true;
                        }
                        Err(e)
                            if matches!(
                                e.kind(),
                                ErrorKind::WouldBlock | ErrorKind::Interrupted
                            ) => {}
                        Err(_) => return Err(SandboxError::Failed),
                    }
                }
                if outgoing.is_empty() {
                    writer = None;
                }
            }
            if let Some(stream) = &mut reader {
                match stream.read(&mut chunk) {
                    Ok(0) => reader = None,
                    Ok(n) => {
                        append_chunk(&mut incoming, &chunk[..n], limit, batch, cancellation)?;
                        progress = true;
                    }
                    Err(e)
                        if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                    Err(_) => return Err(SandboxError::Failed),
                }
            }
            if let Some(process) = &mut child.0
                && let Some(status) = process.try_wait().map_err(|_| SandboxError::Failed)?
            {
                child.0 = None;
                if !status.success() || !outgoing.is_empty() {
                    return Err(SandboxError::Failed);
                }
            }
            if child.0.is_none() && reader.is_none() {
                alive(deadline, cancellation)?;
                return Ok(finish_output(incoming));
            }
            if !progress {
                std::thread::sleep(POLL);
            }
        }
    }

    fn remove(name: &str) -> Result<(), SandboxError> {
        let mut rm = podman();
        rm.args(["rm", "--force", "--ignore", "--time=0", name]);
        supervise(
            rm,
            Instant::now() + CLEANUP,
            &Cancellation::default(),
            None,
            0,
        )
        .map(|_| ())
        .map_err(|_| SandboxError::CleanupFailed)
    }

    pub(in crate::sandbox) fn run(
        flags: Vec<String>,
        limits: Limits,
        cancellation: &Cancellation,
        input: Option<&[u8]>,
        limit: usize,
    ) -> Result<Vec<u8>, SandboxError> {
        run_recorded(flags, limits, cancellation, input, limit, |_| Ok(()))
    }

    pub(in crate::sandbox) fn run_recorded(
        mut flags: Vec<String>,
        limits: Limits,
        cancellation: &Cancellation,
        input: Option<&[u8]>,
        limit: usize,
        record: impl FnOnce(&str) -> Result<(), SandboxError>,
    ) -> Result<Vec<u8>, SandboxError> {
        let deadline = Instant::now() + Duration::from_secs(limits.timeout_secs.into());
        let mut info = podman();
        info.args(["info", "--format", "json"]);
        let host = supervise(info, deadline, cancellation, None, 1024 * 1024)?;
        check_host(&host)?;

        // Use a random process-local name so cleanup can address a container
        // even when the run client stalled before emitting an ID.
        let nonce = tempfile::Builder::new()
            .prefix("renovo-")
            .rand_bytes(24)
            .tempdir()
            .map_err(|_| SandboxError::Unavailable)?;
        let name = nonce
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(SandboxError::Unavailable)?;
        // The trusted supervisor may persist the identity before the first
        // launch attempt. Failure to record must never start a container.
        alive(deadline, cancellation)?;
        record(name)?;
        alive(deadline, cancellation)?;
        flags.insert(1, format!("--name={name}"));
        let mut command = podman();
        command.args(flags);
        let result = supervise_stream(
            command,
            deadline,
            cancellation,
            input,
            limit,
            cancellation.0.remaining_output.as_ref(),
        );
        if result.is_err() {
            remove(name)?;
        }
        result
    }

    #[cfg(all(test, target_os = "linux"))]
    mod tests {
        use super::*;

        fn idle() -> Command {
            let mut c = Command::new("/bin/sleep");
            c.arg("10").env_clear();
            c
        }

        fn collect(
            signal: &Cancellation,
            data: &[u8],
            limit: usize,
        ) -> Result<Vec<u8>, SandboxError> {
            supervise_stream(
                Command::new("/bin/cat"),
                Instant::now() + Duration::from_secs(10),
                signal,
                Some(data),
                limit,
                signal.0.remaining_output.as_ref(),
            )
        }

        #[test]
        fn control_reads_do_not_spend_the_artifact_budget() {
            let signal = Cancellation::with_output_limit(3);
            let probe = |token: &Cancellation| {
                supervise(
                    Command::new("/bin/cat"),
                    Instant::now() + Duration::from_secs(5),
                    token,
                    Some(b"control"),
                    32,
                )
            };
            assert_eq!(probe(&signal).unwrap(), b"control");
            assert_eq!(signal.remaining_output_bytes(), Some(3));
            assert_eq!(collect(&signal, b"abc", 8).unwrap(), b"abc");
            assert_eq!(signal.remaining_output_bytes(), Some(0));
            assert_eq!(probe(&signal).unwrap(), b"control");
            assert!(!signal.is_cancelled());
            assert_eq!(
                collect(&signal, b"x", 8),
                Err(SandboxError::InvalidArtifact)
            );
            assert!(signal.is_cancelled());
            // Cleanup uses an independent, uncharged signal.
            assert_eq!(probe(&Cancellation::default()).unwrap(), b"control");
            assert_eq!(Cancellation::default().remaining_output_bytes(), None);
        }

        #[test]
        fn overlarge_read_is_never_partially_debited() {
            let remaining = AtomicUsize::new(16_383);
            assert!(!claim(&remaining, 16_384));
            assert!(!claim(&remaining, usize::MAX));
            assert_eq!(remaining.load(Ordering::Relaxed), 16_383);
            assert!(claim(&remaining, 16_383));
            assert!(!claim(&remaining, 1));
            let signal = Cancellation::with_output_limit(32);
            assert_eq!(
                collect(&signal, b"oversized", 2),
                Err(SandboxError::InvalidArtifact)
            );
            assert!(signal.is_cancelled());
        }

        #[test]
        fn concurrent_streams_share_a_single_cumulative_output_limit() {
            let bytes = vec![b'x'; 128 * 1024];
            for shortfall in [0, 1] {
                let signal = Cancellation::with_output_limit(2 * bytes.len() - shortfall);
                let gate = std::sync::Barrier::new(2);
                let run = || {
                    let worker = signal.clone();
                    gate.wait();
                    collect(&worker, &bytes, bytes.len())
                };
                let results = std::thread::scope(|scope| {
                    let other = scope.spawn(run);
                    [run(), other.join().unwrap()]
                });
                if shortfall == 0 {
                    assert!(results.iter().all(|result| result.as_ref() == Ok(&bytes)));
                    assert_eq!(signal.remaining_output_bytes(), Some(0));
                    assert!(!signal.is_cancelled());
                } else {
                    assert!(results.contains(&Err(SandboxError::InvalidArtifact)));
                    assert!(signal.is_cancelled());
                    assert_eq!(collect(&signal, b"x", 1), Err(SandboxError::Cancelled));
                }
            }
        }

        #[test]
        fn returned_socket_output_keeps_no_spare_capacity() {
            let data = vec![b'x'; 131_073];
            let signal = Cancellation::with_output_limit(data.len());
            let result = collect(&signal, &data, 200_000).unwrap();
            assert_eq!(result.capacity(), data.len());
            assert_eq!(result, data);
            assert_eq!(signal.remaining_output_bytes(), Some(0));
        }

        #[test]
        fn bounded_output_and_backpressure() {
            let bytes = vec![b'x'; 512 * 1024];
            let execute = |size| {
                supervise(
                    Command::new("/bin/cat"),
                    Instant::now() + Duration::from_secs(5),
                    &Cancellation::default(),
                    Some(&bytes),
                    size,
                )
            };
            assert_eq!(execute(bytes.len()).unwrap(), bytes);
            assert_eq!(execute(3), Err(SandboxError::InvalidArtifact));
        }

        #[test]
        fn deadline_interrupts_blocked_writes() {
            let pending = vec![0; 1024 * 1024];
            assert_eq!(
                supervise(
                    idle(),
                    Instant::now() + Duration::from_millis(50),
                    &Cancellation::default(),
                    Some(&pending),
                    32
                ),
                Err(SandboxError::TimedOut)
            );
        }

        #[test]
        fn cross_thread_cancellation_interrupts_blocked_reads() {
            let cancel = Cancellation::default();
            let other = cancel.clone();
            let worker = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                other.cancel();
            });
            assert_eq!(
                supervise(
                    idle(),
                    Instant::now() + Duration::from_secs(5),
                    &cancel,
                    None,
                    32
                ),
                Err(SandboxError::Cancelled)
            );
            worker.join().unwrap();
            let never = Command::new("unavailable-command");
            assert_eq!(
                supervise(
                    never,
                    Instant::now() + Duration::from_secs(5),
                    &cancel,
                    None,
                    0
                ),
                Err(SandboxError::Cancelled)
            );
        }
    }
}
