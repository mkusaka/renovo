#![cfg(unix)]
use renovo::protocol::{
    Provider,
    client::{Client, Frame},
    process::exchange,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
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
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("fixture");
    fs::write(&script, "#!/bin/sh\nexec /bin/sleep 30\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let start = Instant::now();
    let err = run(&script, short).unwrap_err();
    assert!(matches!(
        err.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    ));
    assert!(start.elapsed() < Duration::from_secs(10));
    assert!(run(Path::new("/bin/false"), short).is_err());
}
