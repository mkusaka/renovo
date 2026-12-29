//! Registry identity must never be inferred from an npm alias's local key.
use renovo::{planner, providers, publish};
use std::collections::BTreeMap;

const FILE: &str = "web/package.json";
const CONFIG: &str = r#"{
    rangeStrategy:'bump',
    packageRules:[
      {matchDepNames:['web-ui'],matchPackageNames:['@example/ui'],groupName:'aliased'},
      {matchDepNames:['@local/tool'],matchPackageNames:['tools'],groupName:'aliased'},
      {matchDepNames:['@example/ui','tools'],enabled:false},
      {matchPackageNames:['web-ui','@local/tool'],enabled:false}
    ]
}"#;

fn files(body: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(FILE.to_owned(), body.to_owned())])
}

fn plan(
    config: &str,
    manifests: &BTreeMap<String, String>,
    releases: &BTreeMap<String, Vec<String>>,
) -> Result<(Vec<renovo::Group>, Vec<String>), String> {
    let deps = providers::extract_in_snapshot(FILE, manifests)?;
    planner::plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        releases,
        None,
        None,
        Some(manifests),
    )
}

#[test]
fn registry_names_control_releases_and_local_names_control_dep_selectors() -> Result<(), String> {
    let source = "{\r\n  \"dependencies\":{\"web-ui\":\"npm:@example/ui@^1.2.3\"},\r\n  \"devDependencies\":{\"@local/tool\":\"npm:tools@~1.2.3\"}\r\n}\r\n";
    let mut manifests = files(source);
    let releases = BTreeMap::from([
        ("npm:@example/ui".into(), vec!["1.3.4".into()]),
        ("npm:tools".into(), vec!["1.3.4".into()]),
        ("npm:web-ui".into(), vec!["9.9.9".into()]),
        ("npm:@local/tool".into(), vec!["9.9.9".into()]),
    ]);
    for manager in ["npm", "bun"] {
        if manager == "bun" {
            manifests.insert("web/bun.lock".into(), "{}".into());
        }
        let (groups, warnings) = plan(CONFIG, &manifests, &releases)?;
        assert!(warnings.is_empty());
        let [group] = groups.as_slice() else {
            return Err("expected one alias group".into());
        };
        assert_eq!(group.name, "aliased");
        assert_eq!(group.updates.len(), 2);
        assert!(
            group
                .updates
                .iter()
                .all(|u| u.dep.manager == manager && u.dep.datasource == "npm")
        );
        let output = publish::reconstruct(group, &manifests)?;
        assert_eq!(output, files(&source.replace("1.2.3", "1.3.4")));
        let revision = "e".repeat(40);
        let altered = files(&output[FILE].replace("web-ui", "other"));
        assert!(publish::validate(group, &manifests, &altered, &revision, &revision).is_err());
        let mut after = manifests.clone();
        after.extend(output);
        let (groups, warnings) = plan(CONFIG, &after, &releases)?;
        assert!(groups.is_empty() && warnings.is_empty());
    }
    Ok(())
}

#[test]
fn alias_metadata_never_substitutes_for_missing_registry_releases() -> Result<(), String> {
    let manifests = files(r#"{"dependencies":{"web-ui":"npm:@example/ui@^1.2.3"}}"#);
    let releases = BTreeMap::from([("npm:web-ui".into(), vec!["9.9.9".into()])]);
    let (groups, warnings) = plan(CONFIG, &manifests, &releases)?;
    assert!(groups.is_empty());
    assert_eq!(warnings, ["npm:@example/ui: missing releases"]);
    Ok(())
}

#[test]
fn local_rules_bind_to_the_original_section_and_exact_identity() -> Result<(), String> {
    let cfg =
        "{packageRules:[{matchDepNames:['web-ui'],matchDepTypes:['dependencies'],enabled:false}]}";
    let releases = BTreeMap::from([("npm:@example/ui".into(), vec!["1.3.4".into()])]);
    let body = r#"{"dependencies":{"web-ui":"npm:@example/ui@1.2.3"}}"#;
    let (groups, warnings) = plan(cfg, &files(body), &releases)?;
    assert!(groups.is_empty() && warnings.is_empty());
    assert_eq!(
        plan(
            cfg,
            &files(&body.replace("dependencies", "devDependencies")),
            &releases
        )?
        .0
        .len(),
        1
    );
    for duplicate in [
        r#"{"dependencies":{"web-ui":"npm:@example/ui@1.2.3","other":"npm:@example/ui@1.2.3"}}"#,
        r#"{"dependencies":{"web-ui":"npm:@example/ui@1.2.3","@example/ui":"1.2.3"}}"#,
    ] {
        assert!(plan(cfg, &files(duplicate), &releases).is_err());
    }
    Ok(())
}

#[test]
fn local_negative_selectors_and_versioning_are_bound_per_manifest() -> Result<(), String> {
    let first = "a/package.json";
    let second = "b/package.json";
    let source = r#"{"dependencies":{"web-ui":"npm:@example/ui@1.2.3"}}"#;
    let manifests = BTreeMap::from([
        (first.to_string(), source.to_string()),
        (second.to_string(), source.replace("web-ui", "other-ui")),
    ]);
    let mut deps = providers::extract_in_snapshot(second, &manifests)?;
    deps.extend(providers::extract_in_snapshot(first, &manifests)?);
    for (cfg, next) in [
        (
            "{packageRules:[{matchDepNames:['!web-ui'],enabled:false}]}",
            "1.4.5",
        ),
        (
            "{ignoreUnstable:false,packageRules:[{matchDepNames:['other-ui'],versioning:'loose'}]}",
            "1.4.5-rc.1",
        ),
    ] {
        let releases = BTreeMap::from([("npm:@example/ui".into(), vec![next.into()])]);
        let (groups, warnings) = planner::plan_with_files(
            &[cfg],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&manifests),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), 1);
        assert_eq!(groups[0].updates[0].dep.file, first);
    }
    Ok(())
}

#[test]
fn singleton_labels_count_local_names_across_files() -> Result<(), String> {
    let cfg = "{groupName:'UI',groupSingleUpdates:false}";
    for (other_key, other_package, eligible) in [
        ("mobile-ui", "@example/ui", true),
        ("web-ui", "@example/ui", false),
        ("web-ui", "@example/mobile", false),
    ] {
        let manifests = BTreeMap::from([
            (
                "a/package.json".to_owned(),
                r#"{"dependencies":{"web-ui":"npm:@example/ui@1.2.3"}}"#.to_owned(),
            ),
            (
                "b/package.json".to_owned(),
                format!(r#"{{"dependencies":{{"{other_key}":"npm:{other_package}@1.2.3"}}}}"#),
            ),
        ]);
        let releases = BTreeMap::from([
            ("npm:@example/ui".into(), vec!["1.3.4".into()]),
            ("npm:@example/mobile".into(), vec!["1.3.4".into()]),
        ]);
        let mut deps = Vec::new();
        for file in manifests.keys() {
            deps.extend(providers::extract_in_snapshot(file, &manifests)?);
        }
        let report = planner::plan_report_with_files(
            &[cfg],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&manifests),
        )?;
        assert!(report.warnings.is_empty());
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].updates.len(), 2);
        let labels = report.display_names.ok_or("missing display projection")?;
        assert_eq!(
            labels.get("UI").map(String::as_str),
            eligible.then_some("UI")
        );
    }
    Ok(())
}
