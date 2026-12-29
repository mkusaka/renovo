use base64::{Engine, engine::general_purpose::STANDARD};
use renovo::lockfile::yarn::verify;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const ROOT: &str = r#"{"dependencies":{"alpha":"^1.0.0"},"devDependencies":{"@org/beta":"2"},"peerDependencies":{"@org/beta":"*"}}"#;
const HEADER: &str = "# example\n# yarn lockfile v1\n\n";

fn graph() -> String {
    let sri = STANDARD.encode([7_u8; 64]);
    let fragment = "01".repeat(20);
    let legacy = STANDARD.encode([1_u8; 20]);
    format!(
        r#"{HEADER}alpha@^1.0.0, alpha@~1.1.0:
  version "1.1.5"
  resolved "https://registry.yarnpkg.com/alpha/-/alpha-1.1.5.tgz#{fragment}"
  integrity sha512-{sri}
  dependencies:
    "@org/beta" "*"

"@org/beta@*", "@org/beta@2":
  version "2.0.0"
  resolved "https://registry.yarnpkg.com/@org/beta/-/beta-2.0.0.tgz#{fragment}"
  integrity sha1-{legacy}
  dependencies:
    alpha "~1.1.0"
"#
    )
}

#[test]
fn shared_selectors_and_cycles_terminate_with_exact_counts() {
    let graph = graph().replace('\n', "\r\n");
    let report = verify(ROOT, &graph).unwrap();
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        json!({"schema":1,"direct":2,"wildcard_peers":1,"records":2,"selectors":4,"edges":2,"sha512_fields":1,"legacy_sha1_fields":1})
    );
}

#[test]
fn broken_edges_unused_aliases_stale_roots_and_unsupported_forms_are_rejected() {
    let text = graph();
    for invalid in [
        text.replacen("alpha@^1.0.0", "alpha@^1.0.0, alpha@*", 1),
        text.replacen("alpha@^1.0.0", "alpha@^1.0.0, alpha@^1.0.0", 1),
        text.replace("~1.1.0", "~1.0.0"),
        text.replace("alpha \"~1.1.0\"", "alpha \"~1.1.0\"\n    alpha \"~1.1.0\""),
        text.replace("alpha \"~1.1.0\"", "wrong \"~1.1.0\""),
        text.replace("  dependencies:", "  optionalDependencies:"),
        text.replace("registry.yarnpkg.com", "other.example"),
        text.replace("/-/beta-", "/-/other-"),
        text.replace("/alpha/-", "/alias/-"),
        text.replace("tgz#", "tgz?x=1#"),
        text.replace("integrity sha512-", "integrity sha1-"),
        text.replace("sha1-", "sha1-A"),
        text.replace("integrity sha512-", "integrity sha512-!"),
        text.replace("#0101", "#0202"),
        text.replace("yarn lockfile v1", "yarn lockfile v2"),
        format!("{text}\nprivate-sentinel"),
    ] {
        assert!(verify(ROOT, &invalid).is_err())
    }
    for invalid in [
        ROOT.replace("^1.0.0", "^1.0.1"),
        ROOT.replace("*", "^2.0.0"),
        ROOT.replace("\"alpha\":", "\"alpha\":\"*\",\"alpha\":"),
        ROOT.replace("dependencies", "optionalDependencies"),
        ROOT.replace("dependencies", "workspaces"),
    ] {
        assert!(verify(&invalid, &text).is_err())
    }
}

#[test]
fn zero_caret_major_and_exact_requirements_are_checked() {
    let text = graph();
    for (range, number, valid) in [
        ("^0.1.0", "0.1.9", true),
        ("^0.1.0", "0.2.0", false),
        ("^0.0.1", "0.0.2", false),
        ("0.1.1", "0.1.1", true),
        ("0.1.1", "0.1.2", false),
        ("2", "3.1.2", false),
        ("1.x", "1.2.3", false),
        ("01", "1.2.3", false),
        ("^0", "0.1.2", false),
    ] {
        let graph = text
            .replace("~1.1.0", "*")
            .replace("^1.0.0", range)
            .replace("1.1.5", number);
        assert_eq!(
            verify(&ROOT.replace("^1.0.0", range), &graph).is_ok(),
            valid,
            "{range}"
        );
    }
}

#[test]
fn cli_never_outputs_package_or_file_content() {
    for accepted in [true, false] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("verify-yarn-graph")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = json!({"schema":1,"manifest":ROOT,"lock":if accepted{graph()}else{"private-sentinel".to_owned()}});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.success(), accepted);
        if accepted {
            let output: Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(
                output,
                serde_json::to_value(verify(ROOT, &graph()).unwrap()).unwrap()
            );
            assert!(result.stderr.is_empty());
        } else {
            assert!(result.stdout.is_empty());
            assert_eq!(
                result.stderr,
                b"renovo: invalid or unsupported Yarn Classic graph\n"
            );
        }
    }
}
