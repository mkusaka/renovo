//! Source-derived npm dependency types. Rule order and matching results were
//! captured from Renovate applyPackageRules at the pinned revision.
use renovo::{
    Dependency, Group,
    planner::{plan, plan_with_files},
    providers,
};
use std::collections::BTreeMap;

const RULES: &str = r#"{
  packageRules: [
    {matchDepTypes:['*Dependencies','!peerDependencies'], groupName:'deps'},
    {matchDepTypes:['/^dev/'], groupName:'dev'},
    {matchDepTypes:'peerDependencies', enabled:false},
    {matchDepTypes:['packageManager'], groupName:'tools'}
  ]
}"#;

fn run(
    config: &str,
    deps: &[Dependency],
    files: &BTreeMap<String, String>,
) -> Result<Vec<Group>, String> {
    let releases = deps
        .iter()
        .map(|dep| {
            (
                format!("{}:{}", dep.datasource, dep.name),
                vec!["1.1.0".into()],
            )
        })
        .collect();
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        deps,
        &releases,
        None,
        None,
        Some(files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn section_selectors_match_the_pinned_npm_rules() -> Result<(), String> {
    let body = r#"{
      "dependencies":{"widget":"1.0.0"},
      "devDependencies":{"test-alias":"npm:test-kit@1.0.0"},
      "optionalDependencies":{"plugin":"1.0.0"},
      "peerDependencies":{"peer":"1.0.0"},
      "packageManager":"npm@1.0.0"
    }"#;
    let deps = providers::extract("web/package.json", body)?;
    assert_eq!(deps.len(), 5);
    let files = BTreeMap::from([("web/package.json".to_owned(), body.into())]);
    let groups = run(RULES, &deps, &files)?;
    let labels: BTreeMap<_, _> = groups
        .iter()
        .flat_map(|group| {
            group
                .updates
                .iter()
                .map(|update| (update.dep.name.as_str(), group.name.as_str()))
        })
        .collect();
    assert_eq!(
        labels,
        BTreeMap::from([
            ("widget", "deps"),
            ("plugin", "deps"),
            ("test-kit", "dev"),
            ("npm", "tools")
        ])
    );
    Ok(())
}

#[test]
fn matching_requires_unambiguous_original_sections() -> Result<(), String> {
    let path = "package.json";
    let deps = providers::extract(path, r#"{"dependencies":{"widget":"1.0.0"}}"#)?;
    assert!(plan(RULES, &deps, &BTreeMap::new()).is_err());
    for body in [
        r#"{"dependencies":{"widget":"1.0.1"}}"#,
        r#"{"dependencies":{"widget":"1.0.0"},"devDependencies":{"widget":"1.0.0"}}"#,
        r#"{"dependencies":{"widget":"1.0.0","widget":"1.0.0"}}"#,
        r#"{"catalog":{"widget":"1.0.0"}}"#,
        "{}",
    ] {
        let files = BTreeMap::from([(path.to_owned(), body.into())]);
        assert!(run(RULES, &deps, &files).is_err());
    }
    Ok(())
}

#[test]
fn resolve_each_manifest_separately_and_skip_unrelated_rules() -> Result<(), String> {
    let mut files = BTreeMap::new();
    let mut deps = Vec::new();
    for (name, section) in [("app", "dependencies"), ("build", "devDependencies")] {
        let path = format!("{name}/package.json");
        let body = serde_json::json!({(section):{"widget":"1.0.0"}}).to_string();
        deps.extend(providers::extract(&path, &body)?);
        files.insert(path, body);
    }
    let groups = run(RULES, &deps, &files)?;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].name, "deps");
    assert_eq!(groups[0].updates[0].dep.file, "app/package.json");
    assert_eq!(groups[1].name, "dev");
    assert_eq!(groups[1].updates[0].dep.file, "build/package.json");
    let docker = providers::extract("Dockerfile", "FROM widget:1.0.0\n")?;
    assert!(run(RULES, &docker, &files).is_err());
    let scoped =
        "{packageRules:[{matchManagers:['npm'],matchDepTypes:['devDependencies'],enabled:false}]}";
    assert_eq!(run(scoped, &docker, &files)?.len(), 1);
    Ok(())
}

#[test]
fn npm_auto_preserves_compatible_floors_and_uses_original_sections() -> Result<(), String> {
    let source = r#"{
        "dependencies":{"library":"^1.0.0","runtime":"1.0.0"},
        "devDependencies":{"test-alias":"npm:test-kit@~1.0.0"}
    }"#;
    let deps = providers::extract("package.json", source)?;
    let files = BTreeMap::from([("package.json".to_string(), source.to_string())]);
    let auto = "{rangeStrategy:'auto'}";
    assert!(plan(auto, &deps, &BTreeMap::new()).is_err());
    assert!(run(auto, &deps, &BTreeMap::new()).is_err());
    let groups = run(auto, &deps, &files)?;
    let updates: BTreeMap<_, _> = groups
        .iter()
        .flat_map(|g| g.updates.iter())
        .map(|u| (u.dep.name.as_str(), u.next.as_str()))
        .collect();
    assert_eq!(
        updates,
        BTreeMap::from([("runtime", "1.1.0"), ("test-kit", "~1.1.0")])
    );
    // Omitting the strategy retains the pre-existing minimum bump behavior.
    assert_eq!(run("{}", &deps, &files)?.len(), 3);
    Ok(())
}

#[test]
fn npm_auto_refuses_unsupported_peer_ranges_and_ambiguous_or_unrelated_inputs() -> Result<(), String>
{
    let auto = "{rangeStrategy:'auto'}";
    for (path, body) in [
        (
            "package.json",
            r#"{"peerDependencies":{"widget":"~0.1.0-beta.1"}}"#,
        ),
        (
            "package.json",
            r#"{"dependencies":{"widget":"^1.0.0"},"devDependencies":{"widget":"^1.0.0"}}"#,
        ),
        (
            "package.json",
            r#"{"dependencies":{"alias":"npm:widget@^1.0.0","widget":"^1.0.0"}}"#,
        ),
        ("package.json", r#"{"catalog":{"widget":"^1.0.0"}}"#),
        ("Dockerfile", "FROM widget:1.0.0\n"),
    ] {
        let deps = providers::extract(path, body)?;
        assert!(!deps.is_empty());
        let files = BTreeMap::from([(path.to_string(), body.to_string())]);
        assert!(run(auto, &deps, &files).is_err());
    }
    let body = r#"{"peerDependencies":{"peer":"^1.0.0"},"dependencies":{"widget":"^1.0.0"}}"#;
    let deps = providers::extract("package.json", body)?;
    let files = BTreeMap::from([("package.json".into(), body.into())]);
    let config = "{rangeStrategy:'auto',packageRules:[{matchDepTypes:['peerDependencies'],rangeStrategy:'bump'}]}";
    let groups = run(config, &deps, &files)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates[0].dep.name, "peer");
    assert_eq!(groups[0].updates[0].next, "^1.1.0");
    Ok(())
}

#[test]
fn npm_options_override_root_before_package_rules_and_leave_bun_alone() -> Result<(), String> {
    // Pinned getManagerConfig followed by applyPackageRules and resolveRangeStrategy.
    let base = r#"{
        rangeStrategy:'bump', npm:{rangeStrategy:'auto'},
        packageRules:[
            {matchManagers:['npm'],matchPackageNames:['tool'],rangeStrategy:'replace'},
            {matchManagers:['npm'],matchPackageNames:['override'],rangeStrategy:'bump'}
        ]
    }"#;
    let body = r#"{
        "dependencies":{"regular":"^1.0.0","override":"^1.0.0"},
        "peerDependencies":{"tool":"^1.0.0"},
        "catalog":{"bun-only":"^1.0.0"}
    }"#;
    let deps = providers::extract("package.json", body)?;
    assert_eq!(deps.len(), 4);
    let files = BTreeMap::from([("package.json".into(), body.into())]);
    let releases = deps
        .iter()
        .map(|d| (format!("npm:{}", d.name), vec!["1.1.0".into()]))
        .collect();
    for (child, expected) in [
        ("{npm:{}}", vec!["bun-only", "override"]),
        (
            "{npm:{rangeStrategy:'auto',enabled:false}}",
            vec!["bun-only"],
        ),
        ("{rangeStrategy:'replace'}", vec!["override"]),
        (
            "{npm:{rangeStrategy:'bump'}}",
            vec!["bun-only", "override", "regular"],
        ),
    ] {
        let (groups, warnings) = plan_with_files(
            &[base, child],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        let mut names = Vec::new();
        for update in groups.iter().flat_map(|g| &g.updates) {
            assert_eq!(update.next, "^1.1.0");
            names.push(update.dep.name.as_str());
        }
        names.sort_unstable();
        assert_eq!(names, expected, "{child}");
    }
    assert!(plan(base, &deps, &releases).is_err());
    Ok(())
}

#[test]
fn npm_options_reject_misplaced_or_invalid_fields_even_if_shadowed() {
    let valid = "{npm:{rangeStrategy:'auto'}}";
    assert_eq!(
        renovo::planner::inspect::inspect(valid),
        renovo::planner::inspect::Report::default()
    );
    for bad in [
        "{npm:null}",
        "{npm:[]}",
        "{npm:true}",
        "{npm:{rangeStrategy:'pin'}}",
        "{npm:{rangeStrategy:null}}",
        "{npm:{rangeStrategy:'auto',enabled:'false'}}",
        "{npm:{packageRules:[]}}",
        "{packageRules:[{matchManagers:['npm'],npm:{rangeStrategy:'auto'}}]}",
        "{packageRules:[{matchManagers:['npm'],npm:{}}]}",
    ] {
        assert!(
            plan_with_files(
                &[bad, valid],
                &BTreeMap::new(),
                &[],
                &BTreeMap::new(),
                None,
                None,
                None
            )
            .is_err(),
            "{bad}"
        );
    }
}

#[test]
fn peer_auto_preserves_every_original_arm_across_replans() -> Result<(), String> {
    let original = "{\r\n  \"peerDependencies\": {\"widget\": \"^1.2.3\"}\r\n}\r\n";
    let file = "package.json";
    let mut source = original.to_owned();
    for (release, target) in [
        ("1.5.0", None),
        ("2.3.7", Some("^1.2.3 || ^2.0.0")),
        ("2.7.0", None),
        ("3.4.5", Some("^1.2.3 || ^2.0.0 || ^3.0.0")),
    ] {
        let deps = providers::extract(file, &source)?;
        assert_eq!(deps.len(), 1);
        let files = BTreeMap::from([(file.to_owned(), source.clone())]);
        let releases = BTreeMap::from([("npm:widget".into(), vec![release.to_owned()])]);
        let (groups, warnings) = plan_with_files(
            &["{npm:{rangeStrategy:'auto'}}"],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        if let Some(next) = target {
            let update = &groups[0].updates[0];
            assert_eq!(update.next, next);
            source = providers::edit(&source, update)?;
            assert_eq!(source, original.replace("^1.2.3", next));
            assert!(providers::edit(&source, update).is_err());
        } else {
            assert!(groups.is_empty());
        }
    }
    let deps = providers::extract(file, &source)?;
    let files = BTreeMap::from([(file.into(), source.clone())]);
    for mode in ["{}", "{rangeStrategy:'replace'}", "{rangeStrategy:'bump'}"] {
        assert!(run(mode, &deps, &files).is_err());
    }
    for next in [
        "^4.0.0",
        "^1.2.3 || ^4.0.0",
        "^1.2.3 || ^2.0.0 || ^3.0.0 || ^3.0.1",
        "^1.2.3 || ^2.0.0 || ^3.0.0 || ^4.0.0 || ^5.0.0",
    ] {
        let update = renovo::Update {
            dep: deps[0].clone(),
            next: next.into(),
        };
        assert!(providers::edit(&source, &update).is_err());
    }
    let non_peer = original.replace("peerDependencies", "dependencies");
    let update = renovo::Update {
        dep: providers::extract(file, &non_peer)?[0].clone(),
        next: "^1.2.3 || ^2.0.0".into(),
    };
    assert!(providers::edit(&non_peer, &update).is_err());
    Ok(())
}

#[test]
fn zero_major_peers_use_the_first_compatible_component() -> Result<(), String> {
    let mut source = r#"{"peerDependencies":{"widget":"^0.0.1"}}"#.to_owned();
    let file = "package.json";
    for (release, next) in [
        ("0.0.2", Some("^0.0.1 || ^0.0.2")),
        ("0.4.1", Some("^0.0.1 || ^0.0.2 || ^0.4.0")),
        ("0.4.9", None),
        ("0.5.5", Some("^0.0.1 || ^0.0.2 || ^0.4.0 || ^0.5.0")),
        (
            "1.2.3",
            Some("^0.0.1 || ^0.0.2 || ^0.4.0 || ^0.5.0 || ^1.0.0"),
        ),
    ] {
        let deps = providers::extract(file, &source)?;
        assert_eq!(deps.len(), 1);
        let releases = BTreeMap::from([("npm:widget".into(), vec![release.into()])]);
        let files = BTreeMap::from([(file.to_owned(), source.clone())]);
        let (groups, warnings) = plan_with_files(
            &["{rangeStrategy:'auto'}"],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        if let Some(expected) = next {
            let update = &groups[0].updates[0];
            assert_eq!(update.next, expected);
            source = providers::edit(&source, update)?;
        } else {
            assert!(groups.is_empty());
        }
    }
    Ok(())
}

#[test]
fn imported_defaults_replace_exact_peers_and_widen_tildes_only_outside_minor_lines()
-> Result<(), String> {
    let config = renovo::planner::migrate::migrate_with_npm_auto("{}")?;
    let path = "package.json";
    for (start, release, expected) in [
        ("1.2.3", "1.2.4", Some("1.2.4")),
        ("1.2.3", "2.5.6", Some("2.5.6")),
        ("~0.0.1", "0.0.3", None),
        ("~0.1.0", "0.2.1", Some("~0.1.0 || ~0.2.0")),
        ("~1.2.3", "1.2.9", None),
        ("~1.2.3", "1.3.3", Some("~1.2.3 || ~1.3.0")),
        ("1.2.3 || ^1.4.5", "1.3.4", None),
        (
            "1.2.3 || ^1.4.5",
            "2.5.6",
            Some("1.2.3 || ^1.4.5 || ^2.0.0"),
        ),
        ("1.2.3 || ~1.2.5", "1.2.4", None),
        (
            "1.2.3 || ~1.2.5",
            "1.3.4",
            Some("1.2.3 || ~1.2.5 || ~1.3.0"),
        ),
        (
            "~1.2.3 || ^1.3.0",
            "2.5.6",
            Some("~1.2.3 || ^1.3.0 || ^2.0.0"),
        ),
        ("1.2.3 || ^2.0.0", "2.5.6", None),
        (
            "1.2.3 || ^2.0.0",
            "3.4.5",
            Some("1.2.3 || ^2.0.0 || ^3.0.0"),
        ),
        (
            "^1.2.3 || ~2.4.5",
            "2.5.6",
            Some("^1.2.3 || ~2.4.5 || ~2.5.0"),
        ),
        ("~1.2.3 || ^2.4.5", "2.5.6", None),
        (
            "~1.2.3 || ^2.4.5",
            "3.4.5",
            Some("~1.2.3 || ^2.4.5 || ^3.0.0"),
        ),
        ("^1.2.3 || ^2.4.5", "2.5.6", None),
        (
            "^1.2.3 || ^2.4.5",
            "3.4.5",
            Some("^1.2.3 || ^2.4.5 || ^3.0.0"),
        ),
        (
            "^0.1.1 || ^0.2.3",
            "0.3.4",
            Some("^0.1.1 || ^0.2.3 || ^0.3.0"),
        ),
        ("~1.2.3 || ~2.4.5", "2.4.8", None),
        (
            "~1.2.3 || ~2.4.5",
            "2.5.6",
            Some("~1.2.3 || ~2.4.5 || ~2.5.0"),
        ),
        (
            "~1.2.3 || ~1.3.0",
            "2.5.6",
            Some("~1.2.3 || ~1.3.0 || ~2.5.0"),
        ),
    ] {
        for alias in ["", "npm:widget@"] {
            let key = if alias.is_empty() { "widget" } else { "alias" };
            let source = format!(r#"{{"peerDependencies":{{"{key}":"{alias}{start}"}}}}"#);
            let catalog = BTreeMap::from([("npm:widget".into(), vec![release.into()])]);
            let select = |source: &str| {
                let deps = providers::extract(path, source)?;
                assert_eq!(deps.len(), 1);
                let files = BTreeMap::from([(path.to_owned(), source.to_owned())]);
                let (groups, warnings) = plan_with_files(
                    &[&config],
                    &BTreeMap::new(),
                    &deps,
                    &catalog,
                    None,
                    None,
                    Some(&files),
                )?;
                assert!(warnings.is_empty());
                Ok::<_, String>(groups)
            };
            let groups = select(&source)?;
            if let Some(next) = expected {
                assert_eq!(groups.len(), 1);
                let update = &groups[0].updates[0];
                assert_eq!(update.next, next);
                let edited = providers::edit(&source, update)?;
                assert_eq!(edited, source.replace(start, next));
                assert!(select(&edited)?.is_empty());
                assert!(providers::edit(&edited, update).is_err());
            } else {
                assert!(groups.is_empty());
            }
        }
    }
    Ok(())
}

#[test]
fn peer_widening_rejects_operator_changes_and_overlapping_tilde_arms() -> Result<(), String> {
    let source = r#"{"peerDependencies":{"widget":"~1.2.3"}}"#;
    let deps = providers::extract("package.json", source)?;
    for arm in [
        "^2.0.0",
        "2.0.0",
        "~1.2.0",
        "~1.3.1",
        "~0.9.0",
        "~1.3.0-beta",
        "~1.3.0 || ~1.4.0",
    ] {
        let update = renovo::Update {
            dep: deps[0].clone(),
            next: format!("~1.2.3 || {arm}"),
        };
        assert!(providers::edit(source, &update).is_err());
    }
    Ok(())
}

#[test]
fn peer_history_rejects_overlaps_and_unsupported_exact_tails() -> Result<(), String> {
    for history in [
        "^1.2.3 || ~1.4.5",
        "~1.2.3 || ^1.2.7",
        "1.2.3 || ^1.2.3",
        "1.2.3 || ~1.2.2",
        "~1.2.3 || 1.2.9 || ~1.3.0",
        "^1.2.3 || 1.4.5 || ^2.0.0",
        "^1.2.3 || 2.4.5",
        "1.2.3 || 1.2.3 || ^2.0.0",
        "1.2.3 || ☃",
    ] {
        let source = format!(r#"{{"peerDependencies":{{"widget":"{history}"}}}}"#);
        assert!(providers::extract("package.json", &source)?.is_empty());
    }
    Ok(())
}
