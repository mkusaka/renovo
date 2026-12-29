use renovo::{
    Dependency,
    planner::{TimeContext, plan, plan_at, plan_layers, plan_with_diagnostics},
};
use std::collections::BTreeMap;

fn input(names: &[&str]) -> (Vec<Dependency>, BTreeMap<String, Vec<String>>) {
    let mut deps = Vec::new();
    let mut releases = BTreeMap::new();
    for name in names {
        deps.push(Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            file: "clients/web/package.json".into(),
            name: name.to_string(),
            current: "^1.0.0".into(),
        });
        releases.insert(format!("npm:{name}"), vec!["1.2.0".into()]);
    }
    (deps, releases)
}

#[test]
fn grouping_presets_and_nested_rules() -> Result<(), String> {
    let (deps, releases) = input(&[
        "vite",
        "@vitejs/plugin-react",
        "react",
        "@types/react-dom",
        "eslint",
        "@typescript-eslint/parser",
        "eslint-config-old",
    ]);
    let groups = plan(
        r#"{
        extends:["group:vite",":group(packages:react, React stack)",":group(packages:eslint,Lint)"],
        packageRules:[{extends:["packages:eslint"], matchDepNames:["*-old"],enabled:false}]
    }"#,
        &deps,
        &releases,
    )?;
    assert_eq!(
        groups
            .iter()
            .map(|g| (g.name.as_str(), g.updates.len()))
            .collect::<Vec<_>>(),
        vec![("Lint", 2), ("React stack", 2), ("Vite packages", 2)]
    );
    Ok(())
}

#[test]
fn inherited_rule_precedence_and_bad_chain() -> Result<(), String> {
    let (deps, releases) = input(&["react", "other"]);
    let mut presets = BTreeMap::from([(
        "internal:ui".into(),
        "{extends:['packages:react'],enabled:false}".into(),
    )]);
    let config = "{packageRules:[{extends:['internal:ui'],enabled:true,groupName:'ui'}]}";
    let (groups, _) = plan_layers(&[config], &presets, &deps, &releases)?;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[1].name, "ui");
    presets.insert("internal:ui".into(), "{extends:['internal:ui']}".into());
    assert!(plan_layers(&[config], &presets, &deps, &releases).is_err());
    assert!(plan("{packageRules:[{extends:['group:all']}]}", &deps, &releases).is_err());
    Ok(())
}

#[test]
fn group_templates_resolve_before_incomplete_group_suppression() -> Result<(), String> {
    let (deps, mut releases) = input(&["react", "react-dom"]);
    let config = "{groupName:'{{manager}} {{{datasource}}} {{packageFileDir}} ({{parentDir}}) {{updateType}}'}";
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups[0].name, "npm npm clients/web (web) minor");
    assert_eq!(groups[0].updates.len(), 2);
    releases.remove("npm:react");
    let (groups, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
    assert!(groups.is_empty());
    assert_eq!(warnings.len(), 1);
    Ok(())
}

#[test]
fn unsupported_templates_rejected_even_without_inputs() {
    for label in [
        "{{unknown}}",
        "{{manager",
        "{{{manager}}",
        "{{#if enabled}}",
        "{{manager}}}",
    ] {
        let config = format!("{{groupName:'{label}'}}");
        assert!(plan(&config, &[], &BTreeMap::new()).is_err());
    }
}

#[test]
fn category_selector_matches_any_manager_category() -> Result<(), String> {
    let (mut deps, releases) = input(&["one", "two", "three"]);
    deps[1].manager = "terraform".into();
    deps[2].manager = "uncategorized".into();
    let groups = plan(
        "{packageRules:[{matchCategories:['js','iac'],groupName:'selected'}]}",
        &deps,
        &releases,
    )?;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[1].name, "selected");
    assert_eq!(groups[1].updates.len(), 2);
    Ok(())
}

#[test]
fn weekly_utc_preset_requires_trusted_clock() -> Result<(), String> {
    let (deps, releases) = input(&["vite"]);
    let config = "{extends:['schedule:weekly',':timezone(UTC)']}";
    assert!(plan(config, &deps, &releases).is_err());
    for (now, n) in [(4 * 86400, 1), (4 * 86400 + 4 * 3600, 0), (5 * 86400, 0)] {
        let clock = TimeContext {
            now,
            published: BTreeMap::new(),
        };
        let (groups, _) = plan_at(&[config], &BTreeMap::new(), &deps, &releases, Some(&clock))?;
        assert_eq!(groups.len(), n);
    }
    Ok(())
}
