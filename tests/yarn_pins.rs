use base64::{Engine, engine::general_purpose::STANDARD};
use renovo::lockfile::yarn::{
    pins::{Preview, preview},
    verify,
};
use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
};

const MANIFEST: &str = r#"{"description":"^1.0.0","dependencies":{"prod":"^1.0.0"},"devDependencies":{"@org/dev":"^1.0.0","extra":"~0.1.0"},"peerDependencies":{"@org/dev":"*"}}"#;

fn graph() -> String {
    let fragment = "ab".repeat(20);
    let digest = STANDARD.encode([42; 64]);
    format!(
        r#"# Example lockfile
# yarn lockfile v1

prod@^1.0.0:
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/prod/-/prod-1.2.3.tgz#{fragment}"
  integrity sha512-{digest}
  dependencies:
    "@org/dev" "*"

"@org/dev@*", "@org/dev@^1.0.0":
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/@org/dev/-/dev-1.2.3.tgz#{fragment}"
  integrity sha512-{digest}

extra@~0.1.0:
  version "0.1.3"
  resolved "https://registry.yarnpkg.com/extra/-/extra-0.1.3.tgz#{fragment}"
  integrity sha512-{digest}
"#
    )
}

fn run(manifest: &str, lock: &str) -> Result<Preview, &'static str> {
    let req = json!({"schema":1,"manifest":manifest,"lock":lock}).to_string();
    preview(req.as_bytes())
}

#[test]
fn direct_dev_selectors_only_are_rekeyed() -> Result<(), &'static str> {
    for text in [graph(), graph().replace('\n', "\r\n")] {
        let expected = verify(MANIFEST, &text)?;
        let view = run(MANIFEST, &text)?;
        assert_eq!(view.pins, 2);
        assert_eq!(
            view.manifest,
            MANIFEST
                .replace(r#""@org/dev":"^1.0.0""#, r#""@org/dev":"1.2.3""#)
                .replace("~0.1.0", "0.1.3")
        );
        assert_eq!(
            view.lock,
            text.replace("@org/dev@^1.0.0", "@org/dev@1.2.3")
                .replace("extra@~0.1.0", "extra@0.1.3")
        );
        assert_eq!(verify(&view.manifest, &view.lock)?, expected);
        let again = run(&view.manifest, &view.lock)?;
        assert_eq!(again.pins, 0);
        assert_eq!(again.manifest, view.manifest);
        assert_eq!(again.lock, view.lock);
    }
    Ok(())
}

#[test]
fn incoming_selectors_are_retained_and_exact_selectors_reused() -> Result<(), &'static str> {
    let shared = graph()
        .replace(r#""@org/dev@*", "#, "")
        .replace(r#""@org/dev" "*""#, r#""@org/dev" "^1.0.0""#);
    let collision = graph()
        .replace("@org/dev@*", "@org/dev@1.2.3")
        .replace(r#""@org/dev" "*""#, r#""@org/dev" "1.2.3""#);
    let both = collision.replace(
        "    \"@org/dev\" \"1.2.3\"",
        "    \"@org/dev\" \"1.2.3\"\n    extra \"~0.1.0\"",
    );
    let both = both.replace("extra@~0.1.0:", "extra@0.1.3, extra@~0.1.0:");
    let both = format!("{both}  dependencies:\n    extra \"0.1.3\"\n");
    for (text, expected) in [
        (shared, r#""@org/dev@1.2.3", "@org/dev@^1.0.0":"#),
        (collision, r#""@org/dev@1.2.3":"#),
        (both, r#""@org/dev@1.2.3":"#),
    ] {
        let before = verify(MANIFEST, &text)?;
        let view = run(MANIFEST, &text)?;
        assert_eq!(view.pins, 2);
        assert!(view.lock.lines().any(|line| line == expected));
        assert_eq!(
            view.lock.contains("extra@0.1.3, extra@~0.1.0:"),
            text.contains("extra@0.1.3, extra@~0.1.0:")
        );
        let after = verify(&view.manifest, &view.lock)?;
        assert_eq!(before.edges, after.edges);
        assert_eq!(before.records, after.records);
        let again = run(&view.manifest, &view.lock)?;
        assert_eq!(again.pins, 0);
        assert_eq!(again.lock, view.lock);
    }
    Ok(())
}

#[test]
fn rejects_invalid_ranges_and_inconsistent_graphs() {
    assert!(
        run(
            &MANIFEST.replace("~0.1.0", "0"),
            &graph().replace("~0.1.0", "0")
        )
        .is_err()
    );
    assert!(
        run(
            MANIFEST,
            &graph().replace("@org/dev@^1.0.0", "@org/dev@^2.0.0")
        )
        .is_err()
    );
    assert!(run(&MANIFEST.replace("~0.1.0", r#"~0.1.\u0030"#), &graph()).is_err());
}

#[test]
fn preview_failure_never_prints_input_content() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("preview-yarn-dev-pins")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let data = json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"extra":"private-sentinel"});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("private-sentinel"));
}
