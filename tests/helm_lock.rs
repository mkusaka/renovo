//! Source-derived Helm v3 digest fixtures. These tests invoke only the
//! Rust read-only inspector; they are not actual Helm runtime/solver evidence.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const CHART: &str = r#"apiVersion: v2
name: fixture-root
version: 0.1.0
dependencies:
  - name: fixture-a
    version: 1.0.0
    repository: https://charts.example.invalid/stable
  - name: fixture-b
    version: 2.0.1
    repository: https://charts.example.invalid/stable
"#;
const LOCK: &str = r#"dependencies:
- name: fixture-a
  repository: https://charts.example.invalid/stable
  version: 1.0.0
- name: fixture-b
  repository: https://charts.example.invalid/stable
  version: 2.0.1
digest: sha256:8992d54234999fba026cb2c1eeba2c021fc2fec3d128428c67a4c268dd920b5b
generated: "2022-01-20T17:48:47.610371241+01:00"
"#;
const OLD_DIGEST: &str = "sha256:8992d54234999fba026cb2c1eeba2c021fc2fec3d128428c67a4c268dd920b5b";
const NEW_DIGEST: &str = "sha256:f9b75f9830a70904138e28403b0fece49e649b65736848fe3b514225a16d549e";

fn cli(input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(["inspect-helm-chart-lock"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn inspect(chart: &str, lock: &str) -> Result<Value, ()> {
    let request = json!({"schema":1,"chart":chart,"lock":lock});
    let out = cli(&request);
    if out.status.success() {
        assert!(out.stderr.is_empty());
        Ok(serde_json::from_slice(&out.stdout).unwrap())
    } else {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert_eq!(
            out.stderr,
            b"renovo: invalid or unsupported Helm Chart.lock\n"
        );
        Err(())
    }
}

fn sha(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

#[test]
fn digest_matches_exact_ordered_literal_chart_and_lock_without_artifact_authority() {
    for (chart, lock, digest) in [
        (CHART.to_owned(), LOCK.to_owned(), OLD_DIGEST),
        (
            CHART.replace("version: 1.0.0", "version: 1.1.0"),
            LOCK.replace("version: 1.0.0", "version: 1.1.0")
                .replace(OLD_DIGEST, NEW_DIGEST),
            NEW_DIGEST,
        ),
        (
            format!("# separately reviewed metadata\n{CHART}"),
            LOCK.replace(
                "2022-01-20T17:48:47.610371241+01:00",
                "2026-12-31T19:56:55+09:00",
            ),
            OLD_DIGEST,
        ),
    ] {
        assert_eq!(
            inspect(&chart, &lock).unwrap(),
            json!({
                "schema":1,"dependencies":2,"chart_sha256":sha(&chart),
                "lock_sha256":sha(&lock),"digest":digest,"consistent":true,
                "artifact_verified":false
            })
        );
    }
}

#[test]
fn stale_or_reordered_lock_held_even_if_recomputed_for_a_mismatched_pair() {
    let new = CHART.replace("version: 1.0.0", "version: 1.1.0");
    assert!(inspect(&new, LOCK).is_err());
    let stale = LOCK.replace(
        OLD_DIGEST,
        "sha256:fbbd2fc4790172b6e88866b44c000dc746819ec553a32b4e7aedbafe438e4b85",
    );
    assert!(inspect(&new, &stale).is_err());
    let parts = LOCK.split_once("- name: fixture-b").unwrap();
    let (second, metadata) = parts.1.split_once("digest: ").unwrap();
    let first = parts.0.strip_prefix("dependencies:\n").unwrap();
    let reversed = format!("dependencies:\n- name: fixture-b{second}{first}digest: {metadata}")
        .replace(
            OLD_DIGEST,
            "sha256:0290b0d1653e210526bfa9dc95e08d804902de0855a135b6299e05803fdc94b7",
        );
    assert!(inspect(CHART, &reversed).is_err());
    for changed in [
        LOCK.replace(OLD_DIGEST, &format!("sha256:{}", "0".repeat(64))),
        LOCK.replace("name: fixture-b", "name: fixture-a"),
        LOCK.replace("version: 2.0.1", "version: 2.0.2"),
        LOCK.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: https://other.example.invalid/stable",
        ),
        LOCK.replace("generated: \"", "generated: \"invalid"),
    ] {
        assert!(inspect(CHART, &changed).is_err());
    }
}

#[test]
fn noncanonical_yaml_and_unsupported_authority_never_report_consistency() {
    let cases = [
        CHART.replace("apiVersion: v2", "apiVersion: v1"),
        CHART.replace("apiVersion: v2\n", ""),
        CHART.replace("name: fixture-root\n", ""),
        CHART.replace("version: 0.1.0\n", ""),
        CHART.replace("version: 1.0.0", "version: ^1.0.0"),
        CHART.replace("version: 1.0.0", "version: v1.0.0"),
        CHART.replace("version: 1.0.0", "version: 1.0.0-rc.1"),
        CHART.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: file://another",
        ),
        CHART.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: oci://registry.example.invalid/charts",
        ),
        CHART.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: '@stable'",
        ),
        CHART.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: https://user@charts.example.invalid/stable",
        ),
        CHART.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: https://charts.example.invalid/stable?q=x",
        ),
        CHART.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: https://charts.example.invalid/stable#digest",
        ),
        CHART.replace(
            "repository: https://charts.example.invalid/stable",
            "repository: https://charts.example.invalid/%2e%2e",
        ),
        CHART.replace("version: 1.0.0", "version: 1.0.0\n    condition: enabled"),
        CHART.replace("version: 1.0.0", "version: 1.0.0\n    alias: other"),
        CHART.replace("version: 1.0.0", "version: 1.0.0\n    enabled: true"),
        CHART.replace("version: 1.0.0", "version: 1.0.0\n    import-values: []"),
        CHART.replace("version: 1.0.0", "version: 1.0.0\n    tags: []"),
        CHART.replace(
            "    version: 1.0.0",
            "    version: 1.0.0\n    version: 1.0.0",
        ),
        CHART.replace("name: fixture-b", "name: fixture-a"),
        CHART.replace("name: fixture-a", "name: &alias fixture-a"),
        CHART.replace("name: fixture-a", "name: *alias"),
        CHART.replace("name: fixture-a", "name: fixture-a # inline"),
        CHART.replace("  - name: fixture-a", "\t- name: fixture-a"),
        CHART.replace('\n', "\r\n"),
        format!("{CHART}---\n"),
        format!("description: unknown\n{CHART}"),
        CHART.replace("dependencies:\n", "dependencies: []\n"),
    ];
    for chart in cases {
        assert!(inspect(&chart, LOCK).is_err(), "{chart}");
    }
    let malformed = cli(&json!({"schema":2,"chart":CHART,"lock":LOCK}));
    assert!(!malformed.status.success() && malformed.stdout.is_empty());
}
