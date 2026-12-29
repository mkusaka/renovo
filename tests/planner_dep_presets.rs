//! Section exclusion presets must preserve declaration identity and rule order.
use renovo::{
    Group,
    planner::{plan, plan_with_files},
    providers, publish,
};
use serde_json::json;
use std::collections::BTreeMap;

const DEV: &str = ":disableDevDependencies";
const PEER: &str = ":disablePeerDependencies";
const FILE: &str = "package.json";
const SOURCE: &str = r#"{
  "dependencies":{"app":"1.0.0"},
  "devDependencies":{"tool-alias":"npm:tool@1.0.0"},
  "optionalDependencies":{"extra":"1.0.0"},
  "peerDependencies":{"peer":"1.0.0"}
}"#;

type Files = BTreeMap<String, String>;

fn select(config: &str, files: &Files, available: &[&str]) -> Result<Vec<Group>, String> {
    let mut deps = Vec::new();
    for file in files.keys() {
        deps.extend(providers::extract_in_snapshot(file, files)?);
    }
    let releases = available
        .iter()
        .map(|name| (format!("npm:{name}"), vec!["1.1.0".into()]))
        .collect();
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn disabled_sections_neither_require_release_data_nor_enter_a_patch() -> Result<(), String> {
    let files = BTreeMap::from([(FILE.into(), SOURCE.into())]);
    for (parents, expected) in [
        (vec![DEV], vec!["app", "extra", "peer"]),
        (vec![PEER], vec!["app", "extra", "tool"]),
        (vec![DEV, PEER], vec!["app", "extra"]),
    ] {
        let config = json!({"extends":parents,"groupName":"app"}).to_string();
        let groups = select(&config, &files, &expected)?;
        assert_eq!(groups.len(), 1);
        let mut names = groups[0]
            .updates
            .iter()
            .map(|u| u.dep.name.as_str())
            .collect::<Vec<_>>();
        names.sort_unstable();
        assert_eq!(names, expected);
        let patch = publish::reconstruct(&groups[0], &files)?;
        let mut changed = SOURCE.to_owned();
        for name in expected {
            let prefix = if name == "tool" {
                "npm:tool@".to_owned()
            } else {
                format!("{name}\":\"")
            };
            changed = changed.replace(&format!("{prefix}1.0.0"), &format!("{prefix}1.1.0"));
        }
        assert_eq!(patch[FILE], changed);
    }
    Ok(())
}

#[test]
fn local_rules_can_reenable_an_alias_after_preset_inheritance() -> Result<(), String> {
    let config = json!({"extends":[PEER,DEV],"groupName":"app",
        "packageRules":[{"matchPackageNames":["tool"],"enabled":true,"groupName":"tools"}]});
    let files = BTreeMap::from([(FILE.into(), SOURCE.into())]);
    let groups = select(&config.to_string(), &files, &["app", "extra", "tool"])?;
    assert_eq!(groups.len(), 2);
    let group = groups
        .iter()
        .find(|g| g.name == "tools")
        .ok_or("missing tools group")?;
    assert_eq!(group.updates.len(), 1);
    let patch = publish::reconstruct(group, &files)?;
    assert_eq!(
        patch[FILE],
        SOURCE.replace("npm:tool@1.0.0", "npm:tool@1.1.0")
    );
    Ok(())
}

#[test]
fn untyped_targets_and_ambiguous_or_missing_sections_are_rejected() -> Result<(), String> {
    let files = BTreeMap::from([
        (FILE.into(), SOURCE.into()),
        ("requirements.txt".into(), "image==1.0.0\n".into()),
    ]);
    let ambiguous = BTreeMap::from([(
        FILE.into(),
        r#"{"dependencies":{"app":"1.0.0"},"devDependencies":{"app":"1.0.0"}}"#.into(),
    )]);
    let deps = providers::extract(FILE, SOURCE)?;
    for (name, available) in [
        (DEV, ["app", "extra", "peer"]),
        (PEER, ["app", "extra", "tool"]),
    ] {
        let mut options = json!({"extends":[name],"groupName":"selected"});
        let config = options.to_string();
        assert!(plan(&config, &deps, &BTreeMap::new()).is_err());
        assert!(select(&config, &ambiguous, &["app"]).is_err());
        assert!(select(&config, &files, &available).is_err());
        options["enabledManagers"] = json!(["npm"]);
        assert_eq!(
            select(&options.to_string(), &files, &available)?[0]
                .updates
                .len(),
            3
        );
    }
    Ok(())
}

#[test]
fn local_name_and_registry_selectors_remain_distinct_after_exclusion() -> Result<(), String> {
    let files = BTreeMap::from([(FILE.into(), SOURCE.into())]);
    for (selector, enabled) in [
        (json!({"matchDepNames":["tool-alias"]}), true),
        (json!({"matchDepNames":["tool"]}), false),
        (json!({"matchPackageNames":["tool-alias"]}), false),
        (
            json!({"matchPackageNames":["tool"],"matchDepNames":["tool-alias"],"matchDepTypes":["devDependencies"]}),
            true,
        ),
        (
            json!({"matchPackageNames":["tool"],"matchDepNames":["tool-alias"],"matchDepTypes":["peerDependencies"]}),
            false,
        ),
    ] {
        let mut rule = selector;
        rule["enabled"] = json!(true);
        let config = json!({"extends":[DEV,PEER],"groupName":"selected","packageRules":[rule]});
        let mut available = vec!["app", "extra"];
        if enabled {
            available.push("tool");
        }
        let groups = select(&config.to_string(), &files, &available)?;
        assert_eq!(groups.len(), 1);
        let names = groups[0]
            .updates
            .iter()
            .map(|u| u.dep.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, available);
        let patch = publish::reconstruct(&groups[0], &files)?;
        let version = if enabled { "1.1.0" } else { "1.0.0" };
        assert!(patch[FILE].contains(&format!(r#""tool-alias":"npm:tool@{version}""#)));
        assert!(patch[FILE].contains(r#""peer":"1.0.0""#));
    }
    Ok(())
}

#[test]
fn interpolated_local_name_does_not_change_registry_or_edit_identity() -> Result<(), String> {
    let source = r#"{"dependencies":{"@local/widget":"npm:@registry/widget@1.0.0"}}"#;
    let files = BTreeMap::from([(FILE.into(), source.into())]);
    for (options, label) in [
        (
            json!({"groupName":"{{depName}} {{packageName}}","rangeStrategy":"auto"}),
            "@local/widget @registry/widget",
        ),
        (
            json!({"minor":{"groupName":"{{uppercase depName}} {{packageName}}"}}),
            "@LOCAL/WIDGET @registry/widget",
        ),
        (
            json!({"groupName":"Local","groupSlug":"{{depNameSanitized}}"}),
            "Local [local-widget]",
        ),
        (
            json!({"packageRules":[{"matchManagers":["npm"],"groupName":"{{replace 'local-' '' depNameSanitized}} {{packageName}}"}]}),
            "widget @registry/widget",
        ),
    ] {
        let groups = select(&options.to_string(), &files, &["@registry/widget"])?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, label);
        assert_eq!(groups[0].updates[0].dep.name, "@registry/widget");
        let patch = publish::reconstruct(&groups[0], &files)?;
        assert_eq!(patch[FILE], source.replace("1.0.0", "1.1.0"));
    }
    Ok(())
}

#[test]
fn alias_group_identity_is_shared_by_missing_lookup_holds() -> Result<(), String> {
    let source = r#"{"dependencies":{"legacy-app":"npm:widget@1.0.0","app":"1.0.0"}}"#;
    let files = BTreeMap::from([(FILE.into(), source.into())]);
    let config = r#"{groupName:"{{replace 'legacy-' '' depName}}"}"#;
    let groups = select(config, &files, &["widget", "app"])?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "app");
    assert_eq!(groups[0].updates.len(), 2);
    let deps = providers::extract(FILE, source)?;
    let releases = BTreeMap::from([("npm:app".into(), vec!["1.1.0".into()])]);
    let (held, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(held.is_empty());
    assert_eq!(warnings, ["npm:widget: missing releases"]);
    Ok(())
}
