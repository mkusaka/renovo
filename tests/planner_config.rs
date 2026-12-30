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
fn grouped_kinds_apply_the_highest_selected_minimum_after_rules() -> Result<(), String> {
    let (mut deps, mut releases) = input();
    deps.truncate(2);
    releases.insert("npm:widget".into(), vec!["1.0.1".into()]);
    releases.insert("npm:widget-old".into(), vec!["1.1.0".into()]);
    let base = "{groupName:'shared',minimumGroupSize:4,patch:{minimumGroupSize:3},minor:{minimumGroupSize:2}}";
    assert!(plan(base, &deps, &releases)?.is_empty());
    for layer in [
        "{patch:{minimumGroupSize:1}}",
        "{packageRules:[{matchUpdateTypes:['patch'],minimumGroupSize:2}]}",
    ] {
        let (groups, warnings) = plan_layers(&[base, layer], &BTreeMap::new(), &deps, &releases)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), 2);
    }
    releases.insert("npm:widget".into(), vec!["2.0.0".into()]);
    assert!(plan("{major:{minimumGroupSize:2}}", &deps[..1], &releases)?.is_empty());
    for invalid in [
        "{patch:{minimumGroupSize:null}}",
        "{minor:{minimumGroupSize:-1}}",
        "{major:{minimumGroupSize:'2'}}",
        "{pinDigest:{minimumGroupSize:1}}",
        "{digest:{minimumGroupSize:1}}",
    ] {
        assert!(plan(invalid, &deps, &releases).is_err());
    }
    Ok(())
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

#[test]
fn separate_series_choose_latest_release_per_line() -> Result<(), String> {
    let (deps, mut releases) = input();
    let config = "{extends:[':separateMultipleMajorReleases',':separateMultipleMinorReleases']}";
    releases.insert(
        "npm:widget".into(),
        [
            "1.0.1", "1.1.0", "1.1.9", "1.2.0", "2.0.0", "2.1.0", "3.0.0",
        ]
        .map(String::from)
        .to_vec(),
    );
    let groups = plan(config, &deps[..1], &releases)?;
    let mut versions = groups
        .iter()
        .map(|g| g.updates[0].next.as_str())
        .collect::<Vec<_>>();
    versions.sort();
    assert_eq!(versions, ["^1.0.1", "^1.1.9", "^1.2.0", "^2.1.0", "^3.0.0"]);
    Ok(())
}

#[test]
fn missing_lookup_suppresses_every_matching_series() -> Result<(), String> {
    let (deps, mut releases) = input();
    releases.remove("npm:widget-old");
    let config = "{groupName:'tools',extends:[':separateMultipleMajorReleases',':separateMultipleMinorReleases']}";
    let (groups, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
    assert!(groups.is_empty());
    assert_eq!(warnings.len(), 1);
    Ok(())
}

#[test]
fn nested_layer_overrides_preserve_earlier_enabled_flag() -> Result<(), String> {
    let (deps, releases) = input();
    let (groups, _) = plan_layers(
        &[
            "{extends:[':disableMajorUpdates']}",
            "{major:{groupName:'overridden'}}",
        ],
        &BTreeMap::new(),
        &deps,
        &releases,
    )?;
    assert!(
        groups
            .iter()
            .all(|g| g.updates.iter().all(|u| u.next == "^1.1.0"))
    );
    Ok(())
}

#[test]
fn bounds_recursive_parsing_without_counting_delimiters_in_literals() {
    let braces = "[".repeat(512);
    let invalid = format!("{{major:{braces}0{}}}", "]".repeat(512));
    let valid = format!("{{/*{braces}*/groupName:'{braces}' // {braces}\n}}");
    assert!(plan(&invalid, &[], &BTreeMap::new()).is_err());
    assert!(plan(&valid, &[], &BTreeMap::new()).is_ok());
}

#[test]
fn exact_versions_unions_and_inclusive_ranges() -> Result<(), String> {
    let (deps, releases) = input();
    for (range, expected) in [
        ("1.0.1", vec!["^1.0.1"]),
        (">=1.0.1 <1.1.0", vec!["^1.0.1"]),
        ("1.0.0 - 1.1.0", vec!["^1.1.0"]),
        ("1.0.1 || 2.0.0", vec!["^1.0.1", "^2.0.0"]),
    ] {
        let groups = plan(
            &format!("{{allowedVersions:'{range}'}}"),
            &deps[..1],
            &releases,
        )?;
        let selected = groups
            .iter()
            .map(|g| g.updates[0].next.as_str())
            .collect::<Vec<_>>();
        assert_eq!(selected, expected);
    }
    Ok(())
}

#[test]
fn accumulated_ignore_list_and_replaceable_path_filters() -> Result<(), String> {
    let (deps, releases) = input();
    let catalog=BTreeMap::from([("org:default".into(),"{description:'base',ignoreDeps:['widget-old'],includePaths:['absent/**'],ignorePaths:['other/**']}".into())]);
    let (groups, warnings) = plan_layers(
        &[
            "{extends:['org:default'],ignoreDeps:['widget'],description:['project']}",
            "{ignoreDeps:[],ignorePaths:[],includePaths:[],packageRules:[{matchManagers:'npm',matchPackageNames:'other',matchUpdateTypes:'major',enabled:false}]}",
        ],
        &catalog,
        &deps,
        &releases,
    )?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 1);
    assert_eq!(groups[0].updates[0].dep.name, "other");
    assert_eq!(groups[0].updates[0].next, "^1.1.0");
    Ok(())
}

#[test]
fn ambiguous_matchers_and_shadowed_bad_shapes_are_rejected() {
    for field in ["matchCurrentValue", "matchCurrentVersion"] {
        let catalog = BTreeMap::from([("org:constraint".into(), format!("{{{field}:'1.0.0'}}"))]);
        let cfg = format!("{{packageRules:[{{extends:['org:constraint'],{field}:'2.0.0'}}]}}");
        assert!(plan_layers(&[&cfg], &catalog, &[], &BTreeMap::new()).is_err());
    }
    for parent in [
        "{enabledManagers:'npm'}",
        "{ignorePaths:[false]}",
        "{ignoreDeps:'other'}",
        "{schedule:[null]}",
        "{description:[{}]}",
        "{minor:{enabled:[]}}",
        "{packageRules:[{matchFileNames:'**'}]}",
        "{major:{hostRules:[]}}",
        "{force:{enabled:true}}",
        "{minimumGroupSize:'1'}",
    ] {
        let child = "{enabledManagers:['npm'],ignorePaths:[],ignoreDeps:[],schedule:[],description:'ok',minor:{enabled:true},minimumGroupSize:1}";
        assert!(
            plan_layers(&[parent, child], &BTreeMap::new(), &[], &BTreeMap::new()).is_err(),
            "{parent}"
        );
    }
}
