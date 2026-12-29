//! Every rule order must behave identically on the indexed and linear paths.
use renovo::{Dependency, Group, planner, providers};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn package_index_preserves_alias_type_kind_and_override_order() -> Result<(), String> {
    let path = "web/package.json";
    let files = BTreeMap::from([(
        path.to_owned(),
        String::from(
            r#"{"dependencies":{"my-alias":"npm:registry-tool@1.0.0","other":"1.0.0","hidden":"1.0.0"}}"#,
        ),
    )]);
    let deps = providers::extract_in_snapshot(path, &files)?;
    let releases = BTreeMap::from([
        (
            "npm:registry-tool".into(),
            vec!["1.1.0".into(), "2.0.0".into()],
        ),
        ("npm:other".into(), vec!["1.1.0".into()]),
        ("npm:hidden".into(), vec!["1.1.0".into()]),
    ]);
    // Padding dependencies never enter policy evaluation. They only activate
    // the index, so both plans use the exact same expanded configuration.
    let mut indexed = deps.clone();
    indexed.extend((0..20).map(|i| Dependency {
        manager: "cargo".into(),
        datasource: "crate".into(),
        file: "Cargo.toml".into(),
        name: format!("ignored-{i}"),
        current: "1.0.0".into(),
    }));
    let mut rules: Vec<_> = (0..40)
        .map(|i| json!({"matchPackageNames":[format!("absent-{i}")],"enabled":false}))
        .collect();
    rules.extend([
        json!({"matchPackageNames":["REGISTRY-TOOL"], "groupName":"first"}),
        json!({"matchManagers":["npm"],"groupName":"general"}),
        json!({"matchPackageNames":["registry-tool"], "matchDepNames":["MY-ALIAS"],
            "matchDepTypes":["dependencies"], "groupName":"local"}),
        json!({"matchPackageNames":["my-alias"],"enabled":false}),
        json!({"matchPackageNames":["hidden"],"enabled":false}),
        json!({"matchPackageNames":["!hidden","!other"],"matchUpdateTypes":["minor"],
            "groupName":"fallback"}),
        json!({"matchPackageNames":["/registry-.*/"],"matchUpdateTypes":["major"],
            "enabled":false}),
        json!({"matchPackageNames":["other","unused"],"groupName":"array"}),
        json!({"matchPackageNames":["OThER","!other"],"enabled":false}),
    ]);
    let run = |deps: &[Dependency], rules: &[serde_json::Value]| {
        let config = json!({"enabledManagers":["npm"],"packageRules":rules}).to_string();
        planner::plan_with_files(
            &[&config],
            &BTreeMap::new(),
            deps,
            &releases,
            None,
            None,
            Some(&files),
        )
    };
    let labels = |groups: Vec<Group>| groups.into_iter().map(|g| g.name).collect::<Vec<_>>();
    let linear = run(&deps, &rules)?;
    assert_eq!(run(&indexed, &rules)?, linear);
    assert!(linear.1.is_empty());
    assert_eq!(labels(linear.0), ["array", "fallback"]);
    rules.push(
        json!({"matchPackageNames":["ReGiStRy-ToOl"], "matchDepNames":["my-alias"],
        "matchCurrentVersion":"1.0.0","matchUpdateTypes":["minor"],"groupName":"last"}),
    );
    let linear = run(&deps, &rules)?;
    assert_eq!(run(&indexed, &rules)?, linear);
    assert_eq!(labels(linear.0), ["array", "last"]);
    Ok(())
}

#[test]
fn interleaved_exact_and_general_selectors_match_for_every_rotation() -> Result<(), String> {
    let deps = (0..40)
        .map(|i| Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            file: "package.json".into(),
            name: format!("dep-{i}"),
            current: "1.0.0".into(),
        })
        .collect::<Vec<_>>();
    let releases = deps
        .iter()
        .map(|dep| {
            (
                format!("npm:{}", dep.name),
                vec!["1.1.0".into(), "2.0.0".into()],
            )
        })
        .collect();
    let mut rules = Vec::new();
    for i in 0..40 {
        rules.push(
            json!({"matchPackageNames":[format!("DEP-{i}")],"groupName":format!("exact-{i}")}),
        );
        if i % 8 == 0 {
            rules.push(json!({"matchPackageNames":["dep-*"],"groupName":format!("glob-{i}")}));
        }
    }
    for _ in 0..5 {
        let run = |rules: &[serde_json::Value]| {
            planner::plan(&json!({"packageRules":rules}).to_string(), &deps, &releases)
        };
        let indexed = run(&rules)?;
        let mut fallback = rules.clone();
        // A negative pattern that matches none of this corpus keeps all
        // selectors on the ordinary matcher path.
        for rule in &mut fallback {
            rule["matchPackageNames"]
                .as_array_mut()
                .unwrap()
                .push(json!("!never-selected"));
        }
        assert_eq!(indexed, run(&fallback)?);
        assert_eq!(indexed.iter().map(|g| g.updates.len()).sum::<usize>(), 80);
        rules.rotate_left(7);
    }
    Ok(())
}
