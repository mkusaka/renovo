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

#[test]
fn prepared_policy_reuses_validated_layers_and_preserves_custom_manager_scope() -> Result<(), String>
{
    let preset = r#"{
        customManagers:[{customType:'regex',managerFilePatterns:['*.env'],
            matchStrings:['(?<datasource>[a-z]+):(?<packageName>[a-z]+)=(?<currentValue>[0-9.]+)']}],
        packageRules:[{matchManagers:['custom.regex'],groupName:'environment'}]
    }"#;
    let presets = BTreeMap::from([("org:shared".to_owned(), preset.to_owned())]);
    let files = BTreeMap::from([("tools.env".to_owned(), "npm:widget=1.0.0".to_owned())]);
    let releases = BTreeMap::from([("npm:widget".into(), vec!["1.0.1".into()])]);
    for (local, enabled) in [
        ("{}", true),
        ("{enabled:false}", false),
        ("{enabledManagers:['npm']}", false),
        ("{enabledManagers:['custom.regex']}", true),
    ] {
        let layers = ["{extends:['org:shared']}", local];
        let (prepared, custom) = planner::prepare(&layers, &presets)?;
        let deps = custom.extract("tools.env", &files["tools.env"])?;
        assert_eq!(deps.len(), usize::from(enabled));
        let actual = planner::plan_prepared(prepared, &deps, &releases, None, None, Some(&files))?;
        let legacy = planner::plan_report_with_files(
            &layers,
            &presets,
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert_eq!(actual.groups, legacy.groups);
        assert_eq!(actual.display_names, legacy.display_names);
        assert_eq!(actual.warnings, legacy.warnings);
        assert_eq!(actual.groups.len(), usize::from(enabled));
        if enabled {
            assert_eq!(actual.groups[0].name, "environment");
            let patched = renovo::publish::reconstruct_with(&actual.groups[0], &files, &custom)?;
            assert_eq!(patched["tools.env"], "npm:widget=1.0.1");
        }
    }
    assert!(planner::prepare(&["{enabled:false,customManagers:[{}]}"], &presets).is_err());
    Ok(())
}

#[test]
fn four_part_docker_constraints_only_reject_otherwise_applicable_rules() -> Result<(), String> {
    let deps = (0..32)
        .map(|i| Dependency {
            manager: "dockerfile".into(),
            datasource: "docker".into(),
            name: format!("image-{i}"),
            current: "1.2.3.9".into(),
            file: format!("projects/{i}/Dockerfile"),
        })
        .collect::<Vec<_>>();
    let releases = deps
        .iter()
        .map(|dep| (format!("docker:{}", dep.name), vec!["1.2.3.10".into()]))
        .collect();
    let mut rules = (0..64).map(|i| json!({"matchPackageNames":[format!("absent-{i}")],"matchCurrentVersion":"<2","enabled":false})).collect::<Vec<_>>();
    rules.push(json!({"matchPackageNames":["image-0"],"matchManagers":["npm"],"matchCurrentVersion":"<2","enabled":false}));
    let run = |rules: &[serde_json::Value]| {
        planner::plan(
            &json!({"versioning":"docker","packageRules":rules,"groupName":"images"}).to_string(),
            &deps,
            &releases,
        )
    };
    assert_eq!(run(&rules)?[0].updates.len(), 32);
    // Guard on selector applicability before interpreting a four-component
    // tag as a SemVer. The constraint itself need not match three components.
    rules.push(json!({"matchPackageNames":["IMAGE-0"],"matchCurrentVersion":"<1","enabled":false}));
    assert!(run(&rules).is_err());
    Ok(())
}
