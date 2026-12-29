#![cfg(unix)]
#![forbid(unsafe_code)]

use renovo::{
    isolation::{Denied, paired},
    sandbox::Cancellation,
};
use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
    time::Duration,
};

#[test]
fn resource_bounds_and_preexisting_cancellation_reject_before_spawn() {
    let stop = Cancellation::default();
    let limit = Duration::from_secs(3);
    for invalid in [&[][..], &vec![b' '; 65537]] {
        assert_eq!(paired::run(invalid, limit, &stop), Err(Denied::OutsideJob));
    }
    assert_eq!(
        paired::run(b"{}", Duration::ZERO, &stop),
        Err(Denied::Expired)
    );
    stop.cancel();
    assert_eq!(paired::run(b"{}", limit, &stop), Err(Denied::OutsideJob));
}

#[test]
fn paired_processes_reject_mismatched_job_and_invalid_ttl_without_output() {
    let scope = json!({"repository":"org/project","workspace":"web","manager":"npm","datasource":"npm","package":"demo"});
    for mismatch in [true, false] {
        let mut envelope = json!({
            "job":scope, "grant":{"scope":scope,"mode":"bearer","ttl_seconds":3,
                "endpoint":"https://registry.example.invalid/demo"},
            "bearer":"synthetic-envelope"
        });
        if mismatch {
            envelope["job"]["workspace"] = json!("api");
        } else {
            envelope["grant"]["ttl_seconds"] = json!(0);
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("lookup-paired")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&envelope).unwrap())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(result.stderr == b"renovo: paired metadata lookup failed\n");
    }
}
