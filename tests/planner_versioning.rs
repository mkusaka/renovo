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
