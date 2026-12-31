//! Explicit same-major mode keeps same-line releases out of manifest updates.
use renovo::{Dependency, planner};
use std::collections::BTreeMap;

fn dep(name: &str, current: &str) -> Dependency {
    Dependency {
        current: current.into(),
        datasource: "npm".into(),
        file: "package.json".into(),
        manager: "npm".into(),
        name: name.into(),
    }
}

fn plan(current: &str, versions: &[&str]) -> Result<Vec<String>, String> {
    let groups = planner::plan(
        "{versioning:'same-major',separateMajorMinor:true}",
        &[dep("fixture", current)],
        &BTreeMap::from([(
            "npm:fixture".into(),
            versions.iter().map(|s| (*s).into()).collect(),
        )]),
    )?;
    Ok(groups
        .into_iter()
        .flat_map(|g| g.updates.into_iter().map(|u| u.next))
        .collect())
}

#[test]
fn same_major_uses_catalog_winner_but_never_advances_within_line() -> Result<(), String> {
    assert_eq!(
        plan(
            "1.2.3",
            &["1.2.3", "1.2.4", "1.3.0", "2.0.0", "2.1.0", "3.0.0"]
        )?,
        ["3.0.0"]
    );
    assert!(plan("1.2.3", &["1.2.4", "1.3.0"])?.is_empty());
    assert!(plan("0.2.3", &["0.3.0", "1.0.0"])?.is_empty());
    assert_eq!(plan("v1.2.3", &["v1.3.0", "v2.3.0", "v2.3.1"])?, ["v2.3.1"]);
    assert_eq!(plan("1.2.3", &["2.2.0", "1.0.0", "2.1.9"])?, ["2.2.0"]);
    Ok(())
}

#[test]
fn unsupported_coercions_and_constraints_never_produce_partial_plan() {
    for current in [
        "^1.2.3",
        "1.2",
        "1.2.3-rc.1",
        "01.2.3",
        "9007199254740992.0.0",
    ] {
        assert!(plan(current, &["2.0.0"]).is_err(), "{current}");
    }
    for candidate in [
        "v2.0.0",
        "2.0",
        "2.0.0-rc.1",
        "02.0.0",
        "9007199254740992.0.0",
    ] {
        assert!(plan("1.2.3", &["2.0.0", candidate]).is_err(), "{candidate}");
    }
    let d = dep("fixture", "1.2.3");
    let versions = BTreeMap::from([("npm:fixture".into(), vec!["2.0.0".into()])]);
    for config in [
        "{versioning:'same-major',allowedVersions:'^2.0.0'}",
        "{versioning:'same-major',rangeStrategy:'replace'}",
        "{versioning:'same-major',packageRules:[{matchCurrentVersion:'^1.0.0',enabled:false}]}",
    ] {
        assert!(planner::plan(config, std::slice::from_ref(&d), &versions).is_err());
    }
}

#[test]
fn same_major_scope_does_not_change_unrelated_literal_updates() -> Result<(), String> {
    let deps = [dep("one", "1.2.3"), dep("two", "1.2.3")];
    let versions = BTreeMap::from([
        ("npm:one".into(), vec!["1.3.0".into()]),
        ("npm:two".into(), vec!["1.2.4".into()]),
    ]);
    let groups = planner::plan(
        "{packageRules:[{matchPackageNames:['one'],versioning:'same-major'}]}",
        &deps,
        &versions,
    )?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 1);
    assert_eq!(groups[0].updates[0].dep.name, "two");
    Ok(())
}
