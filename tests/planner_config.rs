//! Focused offline configuration fixtures. These are not upstream parity claims.
use renovo::{
    Dependency,
    planner::{plan, plan_layers, plan_with_diagnostics},
};
use std::collections::BTreeMap;

fn input() -> (Vec<Dependency>, BTreeMap<String, Vec<String>>) {
    let mut deps = Vec::new();
    let mut releases = BTreeMap::new();
    for name in ["widget", "widget-old", "other"] {
        deps.push(Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            file: format!("{name}/package.json"),
            name: name.into(),
            current: "^1.0.0".into(),
        });
        releases.insert(
            format!("npm:{name}"),
            ["1.0.1", "1.1.0", "1.2.0-beta.1", "2.0.0"]
                .map(String::from)
                .to_vec(),
        );
    }
    (deps, releases)
}

#[test]
fn presets_expand_in_order_and_local_rules_override() -> Result<(), String> {
    let (deps, releases) = input();
    let presets = BTreeMap::from([
        (
            "org:base".into(),
            "{extends:['group:all', ':disableMajorUpdates']}".into(),
        ),
        (
            "org:custom".into(),
            "{extends:['org:base'],packageRules:[{matchPackageNames:['widget*'],enabled:false}]}"
                .into(),
        ),
    ]);
    let (groups, warnings) = plan_layers(
        &[
            "{extends:['org:custom']}",
            "{packageRules:[{matchPackageNames:['widget-old'],matchUpdateTypes:['minor'],enabled:true}]}",
        ],
        &presets,
        &deps,
        &releases,
    )?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "all dependencies");
    assert_eq!(groups[0].updates.len(), 2);
    assert!(
        groups[0]
            .updates
            .iter()
            .all(|u| u.next == "^1.1.0" && u.dep.name != "widget")
    );
    Ok(())
}

#[test]
fn unknown_and_recursive_presets_fail_without_network() {
    let (deps, releases) = input();
    let presets = BTreeMap::from([
        ("a".into(), "{extends:['b']}".into()),
        ("b".into(), "{extends:['a']}".into()),
    ]);
    for config in [
        "{extends:['a']}",
        "{extends:['remote:missing']}",
        "{extends:'invalid'}",
    ] {
        assert!(plan_layers(&[config], &presets, &deps, &releases).is_err());
    }
}

#[test]
fn matches_regex_globs_ranges_and_raw_values() -> Result<(), String> {
    let (deps, releases) = input();
    let config = r#"{
        ignorePaths:["other/**"],
        ignoreUnstable:false,
        packageRules:[
            {matchDepNames:["WIDGET*"], enabled:false},
            {matchPackageNames:["/^WIDGET/i", "!/-old$/"],
             matchFileNames:["**/package.json"],
             matchCurrentVersion:">=1.0.0, <2.0.0", matchCurrentValue:"/^\\^1/",
             allowedVersions:"!/^2/",enabled:true,groupName:"allowed"}
        ]
    }"#;
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 1);
    assert_eq!(groups[0].updates[0].next, "^1.2.0-beta.1");
    Ok(())
}

#[test]
fn filtered_packages_do_not_block_non_major_group() -> Result<(), String> {
    let (deps, mut releases) = input();
    releases.remove("npm:widget-old");
    let (groups, warnings) = plan_with_diagnostics(
        "{extends:['group:allNonMajor'],ignoreDeps:['widget-old'],major:{enabled:false}}",
        &deps,
        &releases,
    )?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "all non-major dependencies");
    assert_eq!(groups[0].updates.len(), 2);
    Ok(())
}

#[test]
fn major_go_updates_require_import_path_migration() -> Result<(), String> {
    let (mut deps, releases) = input();
    deps[0].manager = "gomod".into();
    let groups = plan("{}", &deps[..1], &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates[0].next, "^1.1.0");
    Ok(())
}
