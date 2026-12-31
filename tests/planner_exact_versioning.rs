//! Literal exact versioning must not fall back to numeric ordering.
use renovo::{Dependency, planner, providers};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{Seek, Write},
    process::Command,
};

fn dep(name: &str, current: &str) -> Dependency {
    Dependency {
        current: current.into(),
        datasource: "npm".into(),
        file: "package.json".into(),
        manager: "npm".into(),
        name: name.into(),
    }
}

fn catalog(name: &str, versions: &[&str]) -> BTreeMap<String, Vec<String>> {
    BTreeMap::from([(
        format!("npm:{name}"),
        versions.iter().map(|s| (*s).to_owned()).collect(),
    )])
}

#[test]
fn exact_values_are_not_ordered_or_coerced() -> Result<(), String> {
    for current in ["1.2.3", "^1.2.3", "v1.2.3", "stable", "release.001"] {
        let (groups, warnings) = planner::plan_with_diagnostics(
            "{versioning:'exact'}",
            &[dep("fixture", current)],
            &catalog("fixture", &["1.2.3", "2.0.0", "different"]),
        )?;
        assert!(groups.is_empty() && warnings.is_empty(), "{current}");
    }
    // A Docker manager's numeric fallback must not override explicit exact.
    let docker = providers::extract("Dockerfile", "FROM example:1.2.3\n")?;
    let (groups, warnings) = planner::plan_with_diagnostics(
        "{versioning:'exact'}",
        &docker,
        &BTreeMap::from([("docker:example".into(), vec!["2.0.0".into()])]),
    )?;
    assert!(groups.is_empty() && warnings.is_empty());
    Ok(())
}

#[test]
fn scoped_exact_rule_does_not_suppress_unrelated_versioning() -> Result<(), String> {
    let deps = [dep("frozen", "1.2.3"), dep("regular", "1.2.3")];
    let releases = BTreeMap::from([
        ("npm:frozen".into(), vec!["2.0.0".into()]),
        ("npm:regular".into(), vec!["1.2.4".into()]),
    ]);
    let (groups, warnings) = planner::plan_with_diagnostics(
        "{packageRules:[{matchPackageNames:['frozen'],versioning:'exact'}]}",
        &deps,
        &releases,
    )?;
    assert!(warnings.is_empty());
    let [group] = &groups[..] else {
        panic!("expected one ordinary group")
    };
    let [update] = &group.updates[..] else {
        panic!("expected one ordinary update")
    };
    assert_eq!(update.dep.name, "regular");
    assert_eq!(update.next, "1.2.4");
    Ok(())
}

#[test]
fn exact_refuses_unclassified_numeric_constraints_and_invalid_values() {
    let releases = catalog("fixture", &["1.2.3", "2.0.0"]);
    for config in [
        "{versioning:'exact',allowedVersions:'^1.0.0'}",
        "{versioning:'exact',rangeStrategy:'bump'}",
        "{versioning:'exact',packageRules:[{matchCurrentVersion:'^1.0.0',enabled:false}]}",
    ] {
        assert!(
            planner::plan_with_diagnostics(config, &[dep("fixture", "1.2.3")], &releases).is_err(),
            "{config}"
        );
    }
    for invalid in ["", "bad\nvalue"] {
        assert!(
            planner::plan_with_diagnostics(
                "{versioning:'exact'}",
                &[dep("fixture", invalid)],
                &releases
            )
            .is_err()
        );
    }
}

#[test]
fn absent_exact_catalog_withholds_lifecycle_completeness() {
    for (releases, complete) in [
        (json!({"npm:fixture":["2.0.0"]}), true),
        (json!({"npm:fixture":[]}), false),
        (json!({}), false),
    ] {
        let request = json!({
            "config":"{versioning:'exact'}",
            "files":{"package.json":r#"{"dependencies":{"fixture":"1.2.3"}}"#},
            "releases":releases
        });
        let mut input = tempfile::tempfile().unwrap();
        input
            .write_all(&serde_json::to_vec(&request).unwrap())
            .unwrap();
        input.rewind().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .arg("plan-evidence")
            .stdin(input)
            .output()
            .unwrap();
        assert!(output.status.success() && output.stderr.is_empty());
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["groups"], json!([]));
        assert_eq!(result["complete"], json!(complete));
        assert_eq!(result["unusable_catalog"], json!(!complete));
        assert_eq!(result["warnings"].as_array().unwrap().is_empty(), complete);
    }
}
