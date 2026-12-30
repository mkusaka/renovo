//! One disposable registry in the broker's offline namespace. No host
//! trust changes, external interfaces, inherited environment or real keys.
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn openssl() -> Command {
    let mut command = Command::new("/usr/bin/openssl");
    command.env_clear().stderr(Stdio::null());
    command
}

pub(super) fn start() -> Child {
    // The scratch image points curl's system CA file at this tmpfs file.
    // The EC private key is created after startup and never leaves tmpfs.
    assert!(
        openssl()
            .args([
                "req",
                "-x509",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:prime256v1",
                "-nodes",
                "-days",
                "1",
                "-config",
                "/dev/null",
                "-subj",
                "/CN=127.0.0.1",
                "-addext",
                "subjectAltName=IP:127.0.0.1",
                "-keyout",
                "key.pem",
                "-out",
                "cert.pem",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .unwrap()
            .success()
    );
    let mut server = openssl()
        .args([
            "s_server",
            "-quiet",
            "-naccept",
            "1",
            "-accept",
            "127.0.0.1:18443",
            "-cert",
            "cert.pem",
            "-key",
            "key.pem",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Check readiness without consuming the server's single connection.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(server.try_wait().unwrap().is_none());
        if fs::read_to_string("/proc/net/tcp")
            .unwrap()
            .lines()
            .skip(1)
            .any(|line| {
                let mut columns = line.split_ascii_whitespace();
                columns.nth(1) == Some("0100007F:480B") && columns.nth(1) == Some("0A")
            })
        {
            fs::remove_file("key.pem").unwrap();
            return server;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
}

fn matches_request(headers: &str, manager: &str, nonce: &str) -> bool {
    let mut lines = headers.split("\r\n");
    if lines.next() != Some(&format!("GET /split/{manager} HTTP/1.1")) {
        return false;
    }
    let mut host = false;
    let mut authorization = false;
    for line in lines {
        let Some((key, value)) = line.split_once(": ") else {
            return false;
        };
        match key.to_ascii_lowercase().as_str() {
            "host" if !host && value == "127.0.0.1:18443" => host = true,
            "authorization" if !authorization && value == format!("Bearer {nonce}") => {
                authorization = true;
            }
            "accept" | "user-agent" => (),
            _ => return false,
        }
    }
    host && authorization
}

pub(super) fn serve(mut server: Child, manager: &str, nonce: &str) {
    let source = server.stdout.take().unwrap().take(4096);
    let mut reader = BufReader::new(source);
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut headers).unwrap() != 0);
    }
    assert!(matches_request(
        headers.strip_suffix("\r\n\r\n").unwrap(),
        manager,
        nonce
    ));
    let body = match manager {
        "npm" => r#"{"name":"demo","versions":{"1.2.3":{}}}"#,
        "bundler" => r#"[{"number":"3.4.5"}]"#,
        _ => panic!("unexpected source"),
    };
    let mut response = server.stdin.take().unwrap();
    write!(
        response,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    response.flush().unwrap();
    assert!(server.wait().unwrap().success());
}

#[test]
fn accepts_only_the_single_approved_get_and_bearer() {
    let headers = "GET /split/npm HTTP/1.1\r\nHost: 127.0.0.1:18443\r\nUser-Agent: curl\r\nAccept: */*\r\nAuthorization: Bearer demo";
    assert!(matches_request(headers, "npm", "demo"));
    assert!(!matches_request(headers, "bundler", "demo"));
    assert!(!matches_request(headers, "npm", "other"));
    for invalid in [
        headers.replace("GET ", "POST "),
        headers.replace("18443", "18444"),
        headers.replace("Bearer", "Basic"),
        format!("{headers}\r\nauthorization: Bearer demo"),
        format!("{headers}\r\nProxy-Authorization: Bearer demo"),
        format!("{headers}\r\nHost: 127.0.0.1:18443"),
    ] {
        assert!(!matches_request(&invalid, "npm", "demo"));
    }
}
