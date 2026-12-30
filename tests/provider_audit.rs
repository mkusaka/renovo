use renovo::{
    Dependency, Update,
    protocol::{
        Native, Provider,
        audit::{Snapshot, compare},
    },
};
use std::collections::BTreeMap;

struct Diverging(bool);
impl Provider for Diverging {
    fn extract(&self, file: &str, contents: &str) -> Result<Vec<Dependency>, String> {
        let mut deps = Native.extract(file, contents)?;
        if self.0 {
            deps.reverse();
        }
        Ok(deps)
    }
    fn edit(&self, contents: &str, update: &Update) -> Result<String, String> {
        if update.dep.name == "b" {
            return Ok(format!("{contents} "));
        }
        Native.edit(contents, update)
    }
    fn releases(&self, _: &str, _: &[u8]) -> Result<Vec<String>, String> {
        panic!("offline comparison")
    }
}

#[test]
fn extraction_and_each_sequential_edit_must_match() {
    let files = BTreeMap::from([(
        "package.json".into(),
        r#"{"dependencies":{"a":"1.0.0","b":"1.0.0"}}"#.into(),
    )]);
    let releases = BTreeMap::from([
        ("npm:a".into(), vec!["1.1.0".into()]),
        ("npm:b".into(), vec!["1.2.0".into()]),
    ]);
    let presets = BTreeMap::new();
    let snapshot = || Snapshot {
        files: &files,
        config: "{groupName:'deps'}",
        presets: &presets,
        releases: &releases,
        time: None,
        sources: None,
    };
    let report = compare(&Native, snapshot()).unwrap();
    assert_eq!(
        (
            report.manifests,
            report.groups,
            report.dependencies,
            report.edits
        ),
        (1, 1, 2, 2)
    );
    for reverse in [false, true] {
        assert!(matches!(
            compare(&Diverging(reverse), snapshot()),
            Err("provider comparison failed")
        ));
    }
}

#[cfg(unix)]
#[test]
fn supervisor_cli_emits_only_counts_and_rejects_untrusted_paths() {
    use std::{io::Write, process::Stdio};
    let executable = env!("CARGO_BIN_EXE_renovo");
    for path in [executable, "relative-private-marker"] {
        let mut child = clean_exec::command()
            .env_clear()
            .args(["check-provider", path])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(include_bytes!("../fixtures/mixed.json"))
            .unwrap();
        let result = child.wait_with_output().unwrap();
        if path == executable {
            assert!(result.status.success() && result.stderr.is_empty());
            let data: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(
                data,
                serde_json::json!({"schema":1,"manifests":2,"groups":1,"dependencies":2,"edits":2,"custom_dependencies":0})
            );
        } else {
            assert!(!result.status.success() && result.stdout.is_empty());
            assert!(result.stderr == b"renovo: provider unavailable\n");
        }
    }
}

#[cfg(unix)]
#[path = "support/clean_exec.rs"]
mod clean_exec;

#[test]
fn internal_alias_skip_keeps_extraction_counts_and_later_bun_wire_identity() {
    let files = BTreeMap::from([
        (
            "app/package.json".into(),
            r#"{"workspaces":["pkg/*"],"dependencies":{"lib":"npm:private-target@1.0.0"}}"#.into(),
        ),
        (
            "app/pkg/lib/package.json".into(),
            r#"{"name":"lib","version":"1.0.0"}"#.into(),
        ),
        (
            "z/package.json".into(),
            r#"{"dependencies":{"tool":"1.0.0"},"catalog":{"shared":"1.0.0"}}"#.into(),
        ),
        ("z/bun.lock".into(), String::new()),
    ]);
    let releases = BTreeMap::from([
        ("npm:tool".into(), vec!["1.1.0".into()]),
        ("npm:shared".into(), vec!["1.1.0".into()]),
    ]);
    let presets = BTreeMap::new();
    let snapshot = |config| Snapshot {
        files: &files,
        config,
        presets: &presets,
        releases: &releases,
        time: None,
        sources: None,
    };
    let report = compare(&Native, snapshot("{groupName:'tools'}")).unwrap();
    assert_eq!(
        (
            report.manifests,
            report.dependencies,
            report.groups,
            report.edits
        ),
        (4, 3, 1, 2)
    );
    assert!(matches!(
        compare(&Native, snapshot("{updateInternalDeps:true}")),
        Err("incomplete provider comparison")
    ));
}
