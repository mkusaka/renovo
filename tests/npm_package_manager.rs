//! Tool names, exact npm registry identities and original declaration spans.
use renovo::{Group, Update, planner, providers, publish};
use std::collections::BTreeMap;

const FILE: &str = "web/package.json";
fn plan(
    source: &str,
    config: &str,
    registry: &str,
    releases: Vec<String>,
) -> Result<Vec<Group>, String> {
    let files = BTreeMap::from([(FILE.to_owned(), source.to_owned())]);
    let deps = providers::extract(FILE, source)?;
    let releases = BTreeMap::from([(format!("npm:{registry}"), releases)]);
    let (groups, warnings) = planner::plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty(), "{warnings:?}");
    Ok(groups)
}

#[test]
fn nested_versions_preserve_surrounding_fields_and_unrelated_values() -> Result<(), String> {
    let source = "{\r\n  \"description\":\"9.1.2\",\r\n  \"devEngines\":{\"runtime\":{\"name\":\"node\",\"version\":\"9.1.2\"},\"packageManager\":{\"onFail\":\"warn\",\"version\":\"9.1.2\",\"name\":\"pnpm\"}}\r\n}\r\n";
    let config = "{rangeStrategy:'auto',packageRules:[{matchDepTypes:['devEngines.packageManager'],groupName:'tools'}]}";
    let groups = plan(source, config, "pnpm", vec!["9.2.3".into()])?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "tools");
    let update = &groups[0].updates[0];
    let edited = providers::edit(source, update)?;
    assert_eq!(
        edited,
        source.replace("\"9.1.2\",\"name\":\"pnpm\"", "\"9.2.3\",\"name\":\"pnpm\"")
    );
    assert!(providers::edit(&edited, update).is_err());
    let files = BTreeMap::from([(FILE.to_owned(), source.to_owned())]);
    let proposal = BTreeMap::from([(FILE.to_owned(), source.replace("9.1.2", "9.2.3"))]);
    let rev = "d".repeat(40);
    assert!(publish::validate(&groups[0], &files, &proposal, &rev, &rev).is_err());
    Ok(())
}

#[test]
fn yarn_major_line_controls_registry_without_changing_local_name() -> Result<(), String> {
    for (current, target, package) in [
        ("0.3.4", "0.3.5", "yarn"),
        ("1.22.20", "1.22.22", "yarn"),
        ("4.4.0", "4.5.0", "@yarnpkg/cli-dist"),
    ] {
        let body = format!(r#"{{"packageManager":"yarn@{current}"}}"#);
        let config = "{groupName:'{{depName}} {{packageName}}',separateMajorMinor:false}";
        let mut catalog = vec![target.to_string()];
        catalog.extend((0..40).map(|i| {
            if package == "yarn" {
                format!("4.1.{i}")
            } else {
                format!("99.0.{i}+sha512.bad")
            }
        }));
        let groups = plan(&body, config, package, catalog)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, format!("yarn {package}"));
        let update = &groups[0].updates[0];
        assert_eq!(update.dep.name, package);
        assert_eq!(
            providers::edit(&body, update)?,
            body.replace(current, target)
        );
    }
    let nested = r#"{"devEngines":{"packageManager":{"name":"yarn","version":"1.22.22"}}}"#;
    assert!(plan(nested, "{}", "yarn", vec!["4.0.0".into()])?.is_empty());
    let dep = providers::extract(FILE, nested)?.remove(0);
    assert!(
        providers::edit(
            nested,
            &Update {
                dep,
                next: "4.0.0".into()
            }
        )
        .is_err()
    );
    // A normal dependency named yarn is not a package manager declaration.
    assert_eq!(
        plan(
            r#"{"dependencies":{"yarn":"1.0.0"}}"#,
            "{}",
            "yarn",
            vec!["2.0.0".into()]
        )?
        .len(),
        1
    );
    Ok(())
}

#[test]
fn integrity_and_unsupported_shapes_never_turn_into_plain_pins() -> Result<(), String> {
    let hash = "a".repeat(128);
    for body in [
        format!(r#"{{"packageManager":"pnpm@9.1.2+sha512.{hash}"}}"#),
        format!(
            r#"{{"devEngines":{{"packageManager":{{"name":"pnpm","version":"9.1.2+sha512.{hash}"}}}}}}"#
        ),
        r#"{"devEngines":{"packageManager":[{"name":"pnpm","version":"9.1.2"}]}}"#.into(),
        r#"{"devEngines":{"packageManager":["pnpm","9.1.2","warn"]}}"#.into(),
        r#"{"devEngines":{"packageManager":{"name":"pnpm","version":"^9.1.2"}}}"#.into(),
        r#"{"devEngines":{"packageManager":{"name":"pnpm","version":"9.1.2","version":"9.2.3"}}}"#
            .into(),
        r#"{"devEngines":{"packageManager":{"name":"pnpm","version":"9.1.2","onFail":"unknown"}}}"#
            .into(),
        r#"{"devEngines":{"packageManager":{"name":"pnpm","version":"9.1.\u0032"}}}"#.into(),
        r#"{"other":{"packageManager":{"name":"pnpm","version":"9.1.2"}}}"#.into(),
        r#"{"devEngines":{"packageManager":{"name":"custom","version":"9.1.2"}}}"#.into(),
    ] {
        assert!(providers::extract(FILE, &body)?.is_empty());
    }
    let top = r#"{"packageManager":"pnpm@9.1.2"}"#;
    let dep = providers::extract(FILE, top)?.remove(0);
    let next = format!("9.1.3+sha512.{hash}");
    assert!(plan(top, "{}", "pnpm", vec![next.clone()])?.is_empty());
    assert!(providers::edit(top, &Update { dep, next }).is_err());
    Ok(())
}

#[test]
fn multiple_tool_fields_are_held_in_either_order() {
    let top = r#""packageManager":"npm@10.0.0""#;
    let nested = r#""devEngines":{"packageManager":{"name":"npm","version":"10.0.0"}}"#;
    for (first, last) in [(top, top), (top, nested), (nested, top), (nested, nested)] {
        assert!(providers::extract(FILE, &format!("{{{first},{last}}}")).is_err());
    }
}
