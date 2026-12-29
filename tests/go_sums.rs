//! Structural evidence only. None of these hashes authenticate an archive.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use renovo::lockfile::go_sums::inspect;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const MODULE: &str = "module example.invalid/project
go 1.25
toolchain go1.26.1
require example.invalid/alpha v1.0.0

require (
  example.invalid/Beta v1.0.1-0.20251230000001-0123456789ab // indirect
  example.invalid/gamma v2.1.0+incompatible
  example.invalid/delta v0.0.1
)
";

fn sums() -> String {
    let digest = STANDARD.encode([1u8; 32]);
    format!(
        "example.invalid/alpha v1.0.0 h1:{digest}
example.invalid/alpha v1.0.0/go.mod h1:{digest}
example.invalid/Beta v1.0.1-0.20251230000001-0123456789ab/go.mod h1:{digest}
example.invalid/gamma v2.1.0+incompatible h1:{digest}
example.invalid/delta v0.0.2 h1:{digest}
example.invalid/beta v1.0.1-0.20251230000001-0123456789ab h1:{digest}
"
    )
}

#[test]
fn coverage_is_exact_and_does_not_substitute_other_versions() {
    let observed = json!(inspect(MODULE, &sums()).unwrap());
    assert_eq!(
        observed,
        json!({"schema":1,"requirements":4,"both":1,"zip_only":1,
        "go_mod_only":1,"missing":1,"checksum_rows":6,"complete":false})
    );
    let missing = json!(inspect(MODULE, "").unwrap());
    assert_eq!(missing["missing"], 4);
    assert_eq!(missing["complete"], false);
    let one = MODULE.split_once("require (").unwrap().0;
    let complete = json!(inspect(one, &sums()).unwrap());
    assert_eq!(complete["complete"], true);
}

#[test]
fn unsupported_directives_and_malformed_or_duplicate_sum_rows_are_held() {
    for extra in [
        "require (",
        "require example.invalid/alpha v1.0.1",
        "require (\n)",
        "go 1.26",
        "toolchain go1.27.1",
        "replace example.invalid/alpha => ./alpha",
        "exclude example.invalid/alpha v1.0.0",
        "require ../relative v1.2.3",
        "require example.invalid/a v1.2.3+other",
        "require example.invalid/project v0.0.1",
    ] {
        assert!(
            inspect(&format!("{MODULE}{extra}"), &sums()).is_err(),
            "{extra}"
        );
    }
    assert!(inspect(&MODULE.replace("go1.26.1", "go1.24.1"), &sums()).is_err());
    let digest = STANDARD.encode([1u8; 32]);
    for extra in [
        format!("example.invalid/alpha v1.0.0 h1:{digest}"),
        format!("example.invalid/bad v1.0.0 h1:{digest} trailing"),
        format!("example.invalid/bad v1.0.0 h2:{digest}"),
        format!("example.invalid/bad v1.0.0/go.mod/go.mod h1:{digest}"),
        format!("example.invalid/bad v1.0.0 h1:{}F=", &digest[..42]),
        format!("example.invalid/bad v1.0.0 h1:{}", STANDARD.encode([7; 31])),
        "example.invalid/bad v1.0.0 h1:bad".into(),
    ] {
        assert!(inspect(MODULE, &format!("{}{extra}", sums())).is_err());
    }
}

#[test]
fn cli_never_discloses_module_identities_or_checksums() {
    for schema in [1, 2] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("inspect-go-sums")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let body = json!({"schema":schema,"manifest":MODULE,"lock":sums()});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        if schema == 1 {
            assert!(output.status.success() && output.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&output.stdout).unwrap(),
                json!(inspect(MODULE, &sums()).unwrap())
            );
        } else {
            assert!(!output.status.success() && output.stdout.is_empty());
            let message = String::from_utf8_lossy(&output.stderr);
            assert!(!message.contains("example.invalid") && !message.contains("h1:"));
        }
    }
}
