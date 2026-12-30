//! Supervisor for one trusted Renovo executable and one metadata grant.
//! Linux checks inherited descriptors before either broker starts.
//! This separates data flow. It does not isolate OS users or networks.
use super::{Denied, RESPONSE_LIMIT, ResponseBuffer};
use crate::sandbox::Cancellation;
use std::{
    io::{ErrorKind, Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const INPUT_LIMIT: usize = 64 * 1024;

// Only used at single-threaded Linux CLI boundaries before grant handling
// or child creation. Never inspect link targets, file contents or socket data.
#[cfg(target_os = "linux")]
pub fn require_private_descriptors() -> Result<(), Denied> {
    use std::{fs, io::BufRead};
    const BAD: Denied = Denied::OutsideJob;
    // Linux fdinfo reports descriptor FD_CLOEXEC using the O_CLOEXEC bit.
    // Sparc uses a different value from the asm-generic ABI.
    #[cfg(any(target_arch = "sparc", target_arch = "sparc64"))]
    const CLOEXEC: u32 = 0x400000;
    #[cfg(not(any(target_arch = "sparc", target_arch = "sparc64")))]
    const CLOEXEC: u32 = 0o2000000;

    for (index, entry) in fs::read_dir("/proc/self/fdinfo")
        .map_err(|_| BAD)?
        .enumerate()
    {
        if index >= 256 {
            return Err(BAD);
        }
        let entry = entry.map_err(|_| BAD)?;
        let number = entry.file_name();
        if number
            .to_str()
            .ok_or(BAD)?
            .parse::<u32>()
            .map_err(|_| BAD)?
            <= 2
        {
            continue;
        }
        let info = fs::File::open(entry.path()).map_err(|_| BAD)?;
        // The first two lines are the offset and octal flags. Bound the
        // prefix even when the descriptor has extensive type-specific data.
        let mut lines = std::io::BufReader::with_capacity(128, info.take(128)).lines();
        let flags = lines.nth(1).ok_or(BAD)?.map_err(|_| BAD)?;
        let octal = flags.strip_prefix("flags:").ok_or(BAD)?.trim();
        if u32::from_str_radix(octal, 8).map_err(|_| BAD)? & CLOEXEC == 0 {
            return Err(BAD);
        }
    }
    Ok(())
}

// Compare ASCII names, including npm's lowercase entries and Bundler's
// per-host variables. Match the key without parsing a registry URL or value.
#[cfg(target_os = "linux")]
fn ambient_credential(name: &mut [u8]) -> bool {
    name.make_ascii_uppercase();
    if let Some(setting) = name.strip_prefix(b"NPM_CONFIG_") {
        let key = setting.rsplit(|&b| b == b':').next().unwrap_or_default();
        return matches!(
            key,
            b"_AUTH"
                | b"_AUTHTOKEN"
                | b"_AUTH_TOKEN"
                | b"AUTH_TOKEN"
                | b"_PASSWORD"
                | b"KEYFILE"
                | b"USERCONFIG"
                | b"GLOBALCONFIG"
        );
    }
    if let Some(host) = name.strip_prefix(b"BUNDLE_") {
        return host == b"LOCALHOST" || host.windows(2).any(|pair| pair == b"__");
    }
    if name.starts_with(b"CARGO_REGISTRIES_") && name.ends_with(b"_TOKEN") {
        return true;
    }
    // NuGet uses a source-specific suffix. Never inspect or report that
    // suffix or the credential value, including when it is not UTF-8.
    if name.starts_with(b"NUGETPACKAGESOURCECREDENTIALS_") {
        return true;
    }
    matches!(
        &*name,
        b"NPM_TOKEN"
            | b"NPM_AUTH_TOKEN"
            | b"NODE_AUTH_TOKEN"
            | b"YARN_NPM_AUTH_TOKEN"
            | b"YARN_NPM_AUTH_IDENT"
            | b"GEM_HOST_API_KEY"
            | b"RUBYGEMS_API_KEY"
            | b"NUGET_AUTH_TOKEN"
            | b"COMPOSER_AUTH"
            | b"CARGO_REGISTRY_TOKEN"
            | b"DOCKER_AUTH_CONFIG"
            | b"DOCKER_CONFIG"
            | b"REGISTRY_AUTH_FILE"
            | b"GH_TOKEN"
            | b"GITHUB_TOKEN"
            | b"GH_ENTERPRISE_TOKEN"
            | b"GITHUB_ENTERPRISE_TOKEN"
            | b"GITLAB_TOKEN"
            | b"RENOVATE_HOST_RULES"
            | b"RENOVATE_TOKEN"
    )
}

// Reject accidental service-wide credentials before touching the control
// stream or consuming a pin. Only the launcher can remove inherited values.
#[cfg(target_os = "linux")]
pub fn require_private_process() -> Result<(), Denied> {
    use std::os::unix::ffi::OsStringExt;
    use zeroize::Zeroize;

    require_private_descriptors()?;
    // vars_os snapshots the whole environment. Drain even after rejection
    // so every copied value is cleared, including non-UTF-8 credentials.
    let mut denied = false;
    for (name, value) in std::env::vars_os() {
        value.into_vec().zeroize();
        let mut name = Zeroizing::new(name.into_vec());
        denied |= ambient_credential(&mut name);
    }
    if denied {
        return Err(Denied::OutsideJob);
    }
    Ok(())
}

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
/// discard the result on cancellation. Closing the private socket signals
/// the broker to reap curl. A registry request already sent cannot be recalled.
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
    require_private_descriptors()?;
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

// Drop the lifetime socket first. Give a responsive broker time to reap
// its HTTP child before falling back to Process's direct kill and wait.
struct Session {
    broker: Process,
    grant: UnixStream,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.grant.shutdown(std::net::Shutdown::Both);
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until && matches!(self.broker.poll(), Ok(false)) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn supervise(
    input: &[u8],
    deadline: Instant,
    cancel: &Cancellation,
    gateway: Command,
    worker: Command,
) -> Result<Vec<String>, Denied> {
    let (server, client) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let (grant, private) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let (output, mut result) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let mut session = Session {
        broker: Process::start(gateway, private, server)?,
        grant,
    };
    check(deadline, cancel)?;
    let mut reader = Process::start(worker, client, output)?;
    // NUL is never the first byte of a JSON envelope. A bounded frame lets
    // the broker wait for EOF as a cancellation signal after the payload.
    let mut frame = Zeroizing::new(Vec::with_capacity(5 + input.len()));
    frame.push(0);
    frame.extend_from_slice(&(input.len() as u32).to_be_bytes());
    frame.extend_from_slice(input);
    let bytes = exchange(
        &frame,
        &mut session.grant,
        &mut result,
        RESPONSE_LIMIT,
        || check(deadline, cancel),
        || {
            let done = session.broker.poll()?;
            Ok(reader.poll()? && done)
        },
        false,
    )?;
    let versions = serde_json::from_slice(&bytes).map_err(|_| Denied::InvalidResponse)?;
    check(deadline, cancel)?;
    Ok(versions)
}

pub(super) fn connected(mut owner: &UnixStream, deadline: Instant) -> Result<(), Denied> {
    if Instant::now() >= deadline {
        return Err(Denied::Expired);
    }
    // A live, fully consumed grant has no further bytes. Reject trailing
    // data and partial failures as well as EOF.
    match owner.read(&mut [0; 1]) {
        Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(()),
        _ => Err(Denied::OutsideJob),
    }
}

pub(super) fn download(
    mut command: Command,
    bearer: Option<&str>,
    owner: &UnixStream,
    deadline: Instant,
) -> Result<Zeroizing<Vec<u8>>, Denied> {
    let (mut writer, stdin) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let (stdout, mut reader) = UnixStream::pair().map_err(|_| Denied::Transport)?;
    let mut header = Zeroizing::new(Vec::with_capacity(32 + bearer.map_or(0, str::len)));
    if let Some(token) = bearer {
        header.extend_from_slice(b"Authorization: Bearer ");
        header.extend_from_slice(token.as_bytes());
        header.push(b'\n');
    }
    connected(owner, deadline)?;
    command
        .stdin(Stdio::from(OwnedFd::from(stdin)))
        .stdout(Stdio::from(OwnedFd::from(stdout)));
    let mut curl = Process(Some(command.spawn().map_err(|_| Denied::Transport)?));
    drop(command);
    exchange(
        &header,
        &mut writer,
        &mut reader,
        RESPONSE_LIMIT + 3,
        || connected(owner, deadline),
        || curl.poll(),
        true,
    )
}

fn exchange(
    mut input: &[u8],
    writer: &mut UnixStream,
    reader: &mut UnixStream,
    limit: usize,
    mut active: impl FnMut() -> Result<(), Denied>,
    mut completed: impl FnMut() -> Result<bool, Denied>,
    mut close_after_write: bool,
) -> Result<Zeroizing<Vec<u8>>, Denied> {
    writer
        .set_nonblocking(true)
        .map_err(|_| Denied::Transport)?;
    reader
        .set_nonblocking(true)
        .map_err(|_| Denied::Transport)?;
    let mut body = ResponseBuffer::new(limit);
    let mut chunk = Zeroizing::new([0u8; 16 * 1024]);
    let mut eof = false;
    loop {
        active()?;
        let mut progress = false;
        if !input.is_empty() {
            match writer.write(input) {
                Ok(0) => return Err(Denied::Transport),
                Ok(n) => {
                    input = &input[n..];
                    progress = true;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => return Err(Denied::Transport),
            }
        }
        if input.is_empty() && close_after_write {
            writer
                .shutdown(std::net::Shutdown::Write)
                .map_err(|_| Denied::Transport)?;
            close_after_write = false;
        }
        if !eof {
            let end = body.window(chunk.len());
            match reader.read(&mut chunk[..end]) {
                Ok(0) => eof = true,
                Ok(n) => {
                    body.write_all(&chunk[..n])
                        .map_err(|_| Denied::InvalidResponse)?;
                    progress = true;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => return Err(Denied::Transport),
            }
        }
        if completed()? && eof {
            if !input.is_empty() {
                return Err(Denied::Transport);
            }
            active()?;
            return Ok(body.bytes);
        }
        if !progress {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn credential_names_distinguish_package_auth_from_ordinary_settings() {
        let check = |key: &str| ambient_credential(&mut key.as_bytes().to_vec());
        for key in [
            "BUNDLE_RUBYGEMS__ORG",
            "BUNDLE_PRIVATE___GEMS__EXAMPLE__INVALID",
            "BUNDLE_LOCALHOST",
            "npm_config_//registry.example.invalid:5443/team/:_authToken",
            "NPM_CONFIG_//registry.example.invalid/:_password",
            "NPM_CONFIG__AUTH",
            "npm_config_keyfile",
            "YARN_NPM_AUTH_IDENT",
            "CARGO_REGISTRIES_INTERNAL_TOKEN",
            "NuGetPackageSourceCredentials_Company.Feed",
            "NUGET_AUTH_TOKEN",
            "COMPOSER_AUTH",
            "gh_enterprise_token",
            "GITHUB_ENTERPRISE_TOKEN",
            "Renovate_Host_Rules",
        ] {
            assert!(check(key));
        }
        for key in [
            "NPM_CONFIG_CACHE",
            "npm_config_offline",
            "BUNDLE_USER_HOME",
            "BUNDLE_WITHOUT",
            "CARGO_REGISTRIES_INTERNAL_INDEX",
            "CARGO_HOME",
            "NUGET_PACKAGES",
            "COMPOSER_HOME",
            "GH_HOST",
            "RENOVATE_LOG_LEVEL",
            "LLVM_PROFILE_FILE",
        ] {
            assert!(!check(key));
        }
    }

    #[test]
    fn private_preflight_excludes_ambient_fds_only() {
        const FLAG: &str = "RENOVO_FD_TEST_CASE";
        if let Ok(case) = std::env::var(FLAG) {
            let _private = UnixStream::pair().unwrap();
            let _private_file = std::fs::File::open("/dev/null").unwrap();
            if case == "private" {
                assert_eq!(require_private_descriptors(), Ok(()));
            } else {
                assert_eq!(case, "inherited");
                assert_eq!(require_private_descriptors(), Err(Denied::OutsideJob));
                assert_eq!(public_plan(b"{}"), Err(Denied::OutsideJob));
                assert_eq!(
                    run(b"{}", Duration::from_secs(5), &Cancellation::default()),
                    Err(Denied::OutsideJob)
                );
            }
            return;
        }
        // Isolate descriptor enumeration from other test threads and
        // explicitly close any descriptors carried by the build runner.
        let mut harness = Command::new("/usr/bin/python3");
        harness.env_clear().args(["-I", "-c", r#"
import os, socket, subprocess, sys
with socket.socketpair()[0] as marker:
    for case in ("private", "inherited"):
        env = {"RENOVO_FD_TEST_CASE": case}
        if "LLVM_PROFILE_FILE" in os.environ:
            env["LLVM_PROFILE_FILE"] = os.environ["LLVM_PROFILE_FILE"]
        subprocess.run([sys.argv[1], "private_preflight_excludes_ambient_fds_only", "--test-threads=1"],
            env=env, check=True, timeout=10,
            pass_fds=((marker.fileno(),) if case == "inherited" else ()))
"#]).arg(std::env::current_exe().unwrap());
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            harness.env("LLVM_PROFILE_FILE", profile);
        }
        let result = harness.output().unwrap();
        assert!(result.status.success(), "descriptor boundary failed");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout)
                .matches("1 passed")
                .count(),
            2
        );
    }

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
assert len(sys.argv) == 1 and sys.stdin.buffer.read(5) == bytes([0,0,0,0,18])
assert len(sys.stdin.buffer.read(18)) == 18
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
