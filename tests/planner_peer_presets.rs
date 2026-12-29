//! Explicit peer widening is restricted to verified manifest sections.
use renovo::{
    Group, Update,
    planner::{plan, plan_with_files},
    providers, publish,
};
use std::collections::BTreeMap;

const PRESET: &str = "{extends:[':widenPeerDependencies']}";
const RULE: &str = "{packageRules:[{matchDepTypes:['peerDependencies'],rangeStrategy:'widen'}]}";
const FILE: &str = "package.json";

fn select(config: &str, source: &str, version: &str) -> Result<Vec<Group>, String> {
    let deps = providers::extract(FILE, source)?;
    let releases = deps
        .iter()
        .map(|d| (format!("npm:{}", d.name), vec![version.into()]))
        .collect();
    let files = BTreeMap::from([(FILE.into(), source.into())]);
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
    Ok(groups)
}

#[test]
fn preset_and_explicit_rule_widen_aliased_peers_without_changing_ordinary_policy()
-> Result<(), String> {
    let source =
        r#"{"dependencies":{"app":"^1.2.3"},"peerDependencies":{"alias":"npm:widget@^1.2.3"}}"#;
    let groups = select(PRESET, source, "2.3.7")?;
    assert_eq!(groups, select(RULE, source, "2.3.7")?);
    assert_eq!(groups.len(), 2);
    let ordinary = groups
        .iter()
        .find(|g| g.updates[0].dep.name == "app")
        .ok_or("missing app")?;
    assert_eq!(ordinary.updates[0].next, "^2.3.7");
    let peer = groups
        .iter()
        .find(|g| g.updates[0].dep.name == "widget")
        .ok_or("missing peer")?;
    assert_eq!(peer.updates[0].next, "^1.2.3 || ^2.0.0");
    let files = BTreeMap::from([(FILE.into(), source.into())]);
    let patch = publish::reconstruct(peer, &files)?;
    assert_eq!(
        patch[FILE],
        source.replace("npm:widget@^1.2.3", "npm:widget@^1.2.3 || ^2.0.0")
    );
    assert!(publish::reconstruct(peer, &patch).is_err());
    let mut forged = Update {
        dep: ordinary.updates[0].dep.clone(),
        next: peer.updates[0].next.clone(),
    };
    assert!(providers::edit(source, &forged).is_err());
    forged.dep = peer.updates[0].dep.clone();
    forged.next = "^1.2.3 || ^2.0.0 || ^3.0.0".into();
    assert!(providers::edit(source, &forged).is_err());
    Ok(())
}

#[test]
fn exact_peers_stay_exact_and_compatible_ranges_keep_their_floors() -> Result<(), String> {
    let source = r#"{"peerDependencies":{"widget":"1.2.3"}}"#;
    let ranged = source.replace("1.2.3", "^1.2.3");
    for config in [PRESET, RULE, "{rangeStrategy:'auto'}"] {
        for release in ["1.2.4", "1.3.3", "2.5.6"] {
            let groups = select(config, source, release)?;
            assert_eq!(groups.len(), 1);
            let update = &groups[0].updates[0];
            assert_eq!(update.next, release);
            let edited = providers::edit(source, update)?;
            assert_eq!(edited, source.replace("1.2.3", release));
            assert!(select(config, &edited, release)?.is_empty());
        }
        assert!(select(config, &ranged, "1.9.9")?.is_empty());
    }
    Ok(())
}

#[test]
fn ordered_peer_rules_preserve_existing_arms_and_later_overrides() -> Result<(), String> {
    let source = r#"{"peerDependencies":{"widget":"~1.2.3"}}"#;
    let mut current = source.to_owned();
    for (version, target) in [
        ("2.3.7", "~1.2.3 || ~2.3.0"),
        ("3.4.5", "~1.2.3 || ~2.3.0 || ~3.4.0"),
    ] {
        let groups = select(PRESET, &current, version)?;
        assert_eq!(groups.len(), 1);
        current = providers::edit(&current, &groups[0].updates[0])?;
        assert_eq!(current, source.replace("~1.2.3", target));
        assert!(select(PRESET, &current, version)?.is_empty());
    }
    let override_config = "{extends:[':widenPeerDependencies'],packageRules:[{matchPackageNames:['widget'],rangeStrategy:'replace'}]}";
    assert_eq!(
        select(override_config, source, "2.3.7")?[0].updates[0].next,
        "~2.3.0"
    );
    assert!(select(override_config, &current, "4.0.0").is_err());
    Ok(())
}

#[test]
fn reject_widening_without_exclusive_peer_scope_and_original_sections() -> Result<(), String> {
    for config in [
        "{rangeStrategy:'widen'}",
        "{npm:{rangeStrategy:'widen'}}",
        "{bun:{rangeStrategy:'widen'}}",
        "{packageRules:[{rangeStrategy:'widen'}]}",
        "{packageRules:[{matchDepTypes:['dependencies'],rangeStrategy:'widen'}]}",
        "{packageRules:[{matchDepTypes:['*Dependencies'],rangeStrategy:'widen'}]}",
        "{packageRules:[{matchDepTypes:['peerDependencies','dependencies'],rangeStrategy:'widen'}]}",
        "{packageRules:[{matchDepTypes:['peerDependencies'],matchUpdateTypes:['major'],rangeStrategy:'widen'}]}",
    ] {
        assert!(plan(config, &[], &BTreeMap::new()).is_err(), "{config}");
    }
    let catalog = BTreeMap::from([(
        "org:runtime".into(),
        "{matchDepTypes:['dependencies']}".into(),
    )]);
    let broadened = "{packageRules:[{extends:['org:runtime'],matchDepTypes:['peerDependencies'],rangeStrategy:'widen'}]}";
    assert!(
        plan_with_files(
            &[broadened],
            &catalog,
            &[],
            &BTreeMap::new(),
            None,
            None,
            None
        )
        .is_err()
    );
    let source = r#"{"peerDependencies":{"widget":"^1.2.3"}}"#;
    let deps = providers::extract(FILE, source)?;
    assert!(plan(PRESET, &deps, &BTreeMap::new()).is_err());
    let other = providers::extract("Dockerfile", "FROM widget:1.2.3\n")?;
    assert!(plan(PRESET, &other, &BTreeMap::new()).is_err());
    Ok(())
}

#[test]
fn mixed_projects_can_scope_widening_to_npm_and_bun() -> Result<(), String> {
    let source = r#"{"peerDependencies":{"widget":"^1.2.3"}}"#;
    let files = BTreeMap::from([
        (FILE.into(), source.into()),
        ("client/package.json".into(), source.into()),
        ("client/bun.lock".into(), "{}".into()),
        ("Dockerfile".into(), "FROM sample:1.2.3\n".into()),
    ]);
    let mut deps = Vec::new();
    for path in [FILE, "client/package.json", "Dockerfile"] {
        deps.extend(providers::extract_in_snapshot(path, &files)?);
    }
    let releases = BTreeMap::from([
        ("npm:widget".into(), vec!["2.3.4".into()]),
        ("docker:sample".into(), vec!["2.3.4".into()]),
    ]);
    let run = |config: &str| {
        plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )
    };
    // Dockerfile roles are now known when a snapshot is available.
    // The global peer preset must leave the Docker update unchanged.
    let global = run(PRESET)?;
    let (groups, warnings) = run(
        "{packageRules:[{matchManagers:['npm','bun'],matchDepTypes:'peerDependencies',rangeStrategy:'widen'}]}",
    )?;
    assert_eq!(global, (groups.clone(), warnings.clone()));
    assert!(warnings.is_empty());
    let updates = groups
        .iter()
        .flat_map(|group| &group.updates)
        .map(|u| (u.dep.manager.as_str(), u.next.as_str()))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(
        updates,
        BTreeMap::from([
            ("npm", "^1.2.3 || ^2.0.0"),
            ("bun", "^1.2.3 || ^2.0.0"),
            ("dockerfile", "2.3.4"),
        ])
    );
    Ok(())
}
