use renovo::{
    Dependency,
    planner::{numeric_pin, plan, plan_with_diagnostics},
};
use std::collections::BTreeMap;

fn input(current: &str, releases: &[&str]) -> (Vec<Dependency>, BTreeMap<String, Vec<String>>) {
    let dep = Dependency {
        manager: "github-actions".into(),
        datasource: "github-tags".into(),
        name: "actions/checkout".into(),
        file: ".github/workflows/check.yml".into(),
        current: current.into(),
    };
    (
        vec![dep],
        BTreeMap::from([(
            "github-tags:actions/checkout".into(),
            releases.iter().map(|s| s.to_string()).collect(),
        )]),
    )
}

#[test]
fn canonical_numeric_only() {
    for (raw, padded, width) in [
        ("0", "0.0.0", 1),
        ("1.10", "1.10.0", 2),
        ("1.2.3", "1.2.3", 3),
    ] {
        let (v, n) = numeric_pin(raw).unwrap();
        assert_eq!(v.to_string(), padded);
        assert_eq!(width, n);
    }
    for bad in [
        "",
        "1.",
        ".1",
        "1..0",
        "v2",
        "1.2.3.4",
        "1.02",
        "1.-3",
        "1.2+build",
        "1.2.3-rc",
        " 1",
        "1\n",
        "+1",
        "＊",
        "18446744073709551616",
    ] {
        assert!(numeric_pin(bad).is_none(), "{bad}");
    }
}

#[test]
fn action_tags_preserve_prefix_and_precision() -> Result<(), String> {
    let (deps, releases) = input(
        "v4",
        &["v5", "v10", "11", "v11.0", "v12.0.0", "v09", "v999-beta"],
    );
    let (groups, warnings) = plan_with_diagnostics("{}", &deps, &releases)?;
    assert!(groups.is_empty());
    assert_eq!(warnings.len(), 1);
    let groups = plan(
        "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}",
        &deps,
        &releases,
    )?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates[0].next, "v10");
    Ok(())
}

#[test]
fn dotted_docker_tags_use_numeric_order_and_existing_release_lines() -> Result<(), String> {
    let (mut deps, _) = input("1.9", &[]);
    deps[0].manager = "dockerfile".into();
    deps[0].datasource = "docker".into();
    deps[0].file = "Dockerfile".into();
    deps[0].name = "node".into();
    let releases = BTreeMap::from([(
        "docker:node".into(),
        [
            "1.10",
            "1.9.5",
            "1.11-alpine",
            "v1.12",
            "2.0",
            "2.0.7",
            "3.0",
        ]
        .map(String::from)
        .to_vec(),
    )]);
    let groups = plan(
        "{versioning:'loose',allowedVersions:'<3'}",
        &deps,
        &releases,
    )?;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].updates[0].next, "1.10");
    assert_eq!(groups[1].updates[0].next, "2.0");
    Ok(())
}

#[test]
fn no_implicit_shortening_and_last_matching_rule_wins() -> Result<(), String> {
    let (deps, releases) = input("v2", &["v3.1.1", "v3.0", "4"]);
    assert!(plan("{versioning:'loose'}", &deps, &releases)?.is_empty());
    let (groups, warnings) = plan_with_diagnostics(
        "{versioning:'loose',packageRules:[{matchManagers:['github-actions'],versioning:'semver'}]}",
        &deps,
        &releases,
    )?;
    assert!(groups.is_empty());
    assert_eq!(warnings.len(), 1);
    Ok(())
}

#[test]
fn config_rejects_ambiguous_versioning_order() {
    for config in [
        "{versioning:'unknown'}",
        "{packageRules:[{versioning:'loose',matchUpdateTypes:['minor']}]}",
        "{packageRules:[{versioning:'loose',matchCurrentVersion:'<2'}]}",
    ] {
        assert!(plan(config, &[], &BTreeMap::new()).is_err());
    }
}

#[test]
fn docker_selection_matches_pinned_compatibility_and_ordering() -> Result<(), String> {
    let capture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/oracle/docker.json")).unwrap();
    for row in capture["results"].as_array().unwrap() {
        let current = row["current"].as_str().unwrap();
        let (mut deps, _) = input(current, &[]);
        deps[0].datasource = "docker".into();
        deps[0].manager = "dockerfile".into();
        deps[0].file = "Dockerfile".into();
        deps[0].name = "widget".into();
        let releases = BTreeMap::from([(
            "docker:widget".into(),
            serde_json::from_value(row["releases"].clone()).unwrap(),
        )]);
        let (groups, warnings) = plan_with_diagnostics(
            "{versioning:'docker',separateMajorMinor:false}",
            &deps,
            &releases,
        )?;
        assert!(warnings.is_empty());
        let updates = groups
            .iter()
            .flat_map(|g| &g.updates)
            .map(|u| u.next.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            updates,
            row["upstream"].as_str().into_iter().collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[test]
fn default_docker_keeps_flavor_and_prefix_even_when_unstable_updates_enabled() -> Result<(), String>
{
    for (current, next) in [("v1.2.3-slim", "v1.3.0-slim"), ("1.2.3", "1.3.0")] {
        let (mut deps, _) = input(current, &[]);
        deps[0].datasource = "docker".into();
        deps[0].manager = "dockerfile".into();
        deps[0].name = "widget".into();
        let releases = BTreeMap::from([(
            "docker:widget".into(),
            [
                next,
                "v2.0.0",
                "2.0.0-slim",
                "1.4.0+build",
                "3.0.0-bookworm",
            ]
            .map(String::from)
            .to_vec(),
        )]);
        let groups = plan("{ignoreUnstable:false}", &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates[0].next, next);
    }
    Ok(())
}

#[test]
fn explicit_npm_versioning_preserves_compatible_floors_and_widens_peers() -> Result<(), String> {
    use renovo::planner::plan_with_files;
    let body = r#"{"dependencies":{"app":"^1.2.3"},"peerDependencies":{"host":"^1.2.3"}}"#;
    let deps = renovo::providers::extract("package.json", body)?;
    let files = BTreeMap::from([("package.json".to_owned(), body.to_owned())]);
    let releases = BTreeMap::from([
        ("npm:app".into(), vec!["1.2.3".into(), "1.8.0".into()]),
        ("npm:host".into(), vec!["1.2.3".into(), "2.0.0".into()]),
    ]);
    for config in [
        "{versioning:'npm'}",
        "{packageRules:[{matchManagers:['npm'],versioning:'npm'}]}",
    ] {
        let (groups, warnings) = plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        let changes: Vec<_> = groups.iter().flat_map(|g| &g.updates).collect();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].dep.name, "host");
        assert_eq!(changes[0].next, "^1.2.3 || ^2.0.0");
    }
    let (foreign, other) = input("v1.0.0", &["v1.1.0"]);
    assert!(plan("{versioning:'npm'}", &foreign, &other).is_err());
    Ok(())
}
