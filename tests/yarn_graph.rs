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
    for (accepted, input) in [
        (true, json!({"schema":1,"manifest":ROOT,"lock":graph()})),
        (
            false,
            json!({"schema":1,"manifest":ROOT,"lock":"private-sentinel"}),
        ),
        (false, json!([1, ROOT, graph()])),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("verify-yarn-graph")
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

#[test]
fn classic_workspace_keeps_local_links_separate_from_locked_descriptors() -> Result<(), String> {
    use renovo::{
        Dependency, Group, Update,
        workspace::{Blocker, discover_for_plan, ensure_independent},
    };
    use std::collections::BTreeMap;
    let app = "site/modules/app/package.json";
    let lib = "site/modules/lib/package.json";
    let root = "site/package.json";
    let lock = "site/yarn.lock";
    let group = Group {
        name: "weekly".into(),
        updates: vec![Update {
            dep: Dependency {
                current: "^1.0.0".into(),
                datasource: "npm".into(),
                file: app.into(),
                manager: "npm".into(),
                name: "alpha".into(),
            },
            next: "^1.1.0".into(),
        }],
    };
    let mut files = BTreeMap::from([
        (
            root.into(),
            r#"{"private":true,"workspaces":["modules/*"]}"#.into(),
        ),
        (
            app.into(),
            r#"{"name":"app","version":"0.1.0","dependencies":{"lib":"1.2.3","alpha":"^1.0.0"}}"#
                .to_owned(),
        ),
        (
            lib.into(),
            r#"{"name":"lib","version":"1.2.3","devDependencies":{"@org/beta":"2"}}"#.into(),
        ),
        (lock.into(), graph()),
    ]);
    let check = |files: &BTreeMap<String, String>, hold: Option<Blocker>| -> Result<(), String> {
        let plan = discover_for_plan(files, std::slice::from_ref(&group))?;
        let owner = &plan.workspaces[0];
        assert_eq!(owner.members, [app, lib]);
        let shared = owner.shared_lock.as_ref().unwrap();
        assert_eq!(shared.affected_groups["weekly"], [app]);
        let mut expected = vec![Blocker::SharedResolutionDisabled];
        expected.extend(hold);
        assert_eq!(shared.blockers, expected);
        assert!(ensure_independent(files, [app].into_iter()).is_err());
        Ok(())
    };
    check(&files, None)?;
    for (range, valid) in [
        ("^1.0.0", true),
        ("*", true),
        ("1.2.4", false),
        ("workspace:*", false),
        ("~1.1.0", false),
    ] {
        let mut changed = files.clone();
        changed.insert(app.into(), files[app].replace("1.2.3", range));
        check(
            &changed,
            (!valid).then_some(Blocker::UnverifiedYarnWorkspace),
        )?;
    }
    for (path, body) in [
        (root, files[root].replace("true", "false")),
        (lib, files[lib].replace(r#""version":"1.2.3","#, "")),
        (lib, files[lib].replace("1.2.3", "1.2.3-beta")),
        (lib, files[lib].replace("@org/beta", "unknown")),
        (app, files[app].replace("1.2.3", &"x".repeat(257))),
        (app, files[app].replace("alpha", "@org/beta")),
        (lock, files[lock].replace("~1.1.0", "~1.0.0")),
        (lock, String::new()),
    ] {
        let mut changed = files.clone();
        changed.insert(path.into(), body);
        check(&changed, Some(Blocker::UnverifiedYarnWorkspace))?;
    }
    files.insert(
        lock.into(),
        "# Generated\n\n__metadata:\n  version: 8\n".into(),
    );
    check(&files, Some(Blocker::UnsupportedYarnBerry))?;
    files.insert(
        app.into(),
        r#"{"name":"app","version":"0.1.0","dependencies":{"lib":"1.2.3"}}"#.into(),
    );
    files.insert(lib.into(), r#"{"name":"lib","version":"1.2.3"}"#.into());
    files.insert(lock.into(), HEADER.into());
    check(&files, None)?;
    files.insert(lock.into(), graph());
    check(&files, Some(Blocker::UnverifiedYarnWorkspace))
}
