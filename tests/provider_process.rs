#![cfg(unix)]
use renovo::protocol::{
    Provider,
    client::{Client, Frame},
    process::exchange,
};
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[test]
fn child_negotiates_and_transfers_large_frames() {
    let executable = Path::new(env!("CARGO_BIN_EXE_renovo"));
    let provider =
        Client::connect(|msg, out| exchange(executable, Duration::from_secs(10), msg, out))
            .unwrap();
    let contents = format!(
        "{}{}",
        " ".repeat(512 * 1024),
        r#"{"dependencies":{"sample":"1.0.0"}}"#
    );
    let dep = provider
        .extract("package.json", &contents)
        .unwrap()
        .remove(0);
    let updated = provider
        .edit(
            &contents,
            &renovo::Update {
                dep,
                next: "1.1.0".into(),
            },
        )
        .unwrap();
    assert!(updated.contains("1.1.0"));
    assert_eq!(
        provider
            .releases("npm", br#"{"versions":{"1.2.3":{}}}"#)
            .unwrap(),
        ["1.2.3"]
    );
}

#[test]
fn rejects_untrusted_path_timeout_and_nonzero_exit() {
    let run = |path: &Path, timeout| exchange(path, timeout, b"{}", &mut Frame::default());
    let short = Duration::from_millis(100);
    assert!(run(Path::new("renovo"), short).is_err());
    // Concurrent child creation can briefly inherit a writable handle
    // to a newly created script. Use an immutable fixture for this test.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/stall_provider.sh");
    let start = Instant::now();
    let err = run(&script, short).unwrap_err();
    assert!(
        matches!(
            err.kind(),
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
        ),
        "unexpected provider error kind {:?}, OS code {:?}",
        err.kind(),
        err.raw_os_error()
    );
    assert!(start.elapsed() < Duration::from_secs(10));
    assert!(run(Path::new("/bin/false"), short).is_err());
}

#[test]
fn provider_process_never_answers_the_first_of_two_messages() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let message = br#"{"id":7,"min_schema":1,"max_schema":1,"request":{"op":"describe"}}"#;
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("provider")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(message).unwrap();
    input.write_all(&[b' '; 8192]).unwrap();
    input.write_all(message).unwrap();
    drop(input);
    let result = child.wait_with_output().unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert_eq!(result.stderr, b"renovo: invalid provider request\n");
}
