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
fn category_predicates_evaluate_each_category_before_negating() -> Result<(), String> {
    let (mut deps, releases) = input(&["one", "two", "three"]);
    deps[1].manager = "terraform".into();
    deps[2].manager = "uncategorized".into();
    for (expression, expected) in [
        ("'iac' in categories", vec!["two"]),
        (
            "$matchRegexOrGlob(categories,['*','!iac'])",
            vec!["one", "two"],
        ),
        (
            "$not($matchRegexOrGlob(categories,['*','!iac']))",
            vec!["three"],
        ),
        ("$not('terraform' in categories)", vec!["one", "three"]),
    ] {
        let cfg = serde_json::json!({"packageRules":[{"matchJsonata":[expression],"groupName":"selected"}]});
        let groups = plan(&cfg.to_string(), &deps, &releases)?;
        let selected = groups
            .iter()
            .find(|group| group.name == "selected")
            .ok_or("missing selected group")?;
        let actual = selected
            .updates
            .iter()
            .map(|update| update.dep.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{expression}");
    }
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

#[test]
fn live_preset_reference_matches_exact_group_contents() -> Result<(), String> {
    let input: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/oracle/presets.snapshot.json")).unwrap();
    let captured: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/oracle/presets.reference.json")).unwrap();
    let deps = renovo::providers::extract(
        "package.json",
        input["files"]["package.json"].as_str().unwrap(),
    )?;
    let releases = serde_json::from_value(input["releases"].clone()).unwrap();
    let (groups, warnings) =
        plan_with_diagnostics(input["config"].as_str().unwrap(), &deps, &releases)?;
    let mut expected: Vec<renovo::Group> =
        serde_json::from_value(captured["groups"].clone()).unwrap();
    expected.sort_by(|a, b| a.name.cmp(&b.name));
    for group in &mut expected {
        group.updates.sort_by(|a, b| a.dep.name.cmp(&b.dep.name));
    }
    assert_eq!(groups, expected);
    assert_eq!(serde_json::json!(warnings), captured["warnings"]);
    Ok(())
}

#[test]
fn selector_inheritance_concatenates_package_names() -> Result<(), String> {
    let (deps, releases) = input(&["jest", "phpunit/phpunit", "extra"]);
    let groups = plan(
        "{packageRules:[{extends:['packages:unitTest'],matchPackageNames:['extra'],groupName:'checks',separateMajorMinor:false}]}",
        &deps,
        &releases,
    )?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 3);
    Ok(())
}

#[test]
fn unsupported_bundles_cannot_be_shadowed_by_empty_snapshots() {
    for name in [
        "group:monorepos",
        "config:recommended",
        "config:best-practices",
        "group:recommended",
    ] {
        let catalog = BTreeMap::from([(name.to_owned(), "{}".to_owned())]);
        let config = format!("{{extends:['{name}']}}");
        assert!(plan_layers(&[&config], &catalog, &[], &BTreeMap::new()).is_err());
    }
}

#[test]
fn package_based_monorepo_presets_compile_and_reject_source_based_presets() -> Result<(), String> {
    let ids = [
        "angularmaterial",
        "apache-camel",
        "apache-poi",
        "aws-java-sdk",
        "aws-java-sdk-v2",
        "axis2",
        "babel6",
        "clarity",
        "embroider",
        "forge",
        "fullcalendar",
        "oracle-database",
        "oxlint",
        "prometheus-simpleclient",
        "russh",
        "solid",
        "spfx",
        "spock",
        "syncfusion-dotnet",
        "testing-library",
        "wordpress",
    ];
    let presets: Vec<_> = ids.iter().map(|id| format!("group:{id}Monorepo")).collect();
    let config = serde_json::json!({"extends":presets,"major":{"enabled":false}}).to_string();
    let (deps, releases) = input(&[
        "@testing-library/react",
        "@testing-library/dom",
        "russh-keys",
        "russh",
    ]);
    let groups = plan(&config, &deps, &releases)?;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].name, "russh monorepo");
    assert_eq!(groups[1].name, "testing-library monorepo");
    assert!(plan("{extends:['group:reactMonorepo']}", &[], &BTreeMap::new()).is_err());
    Ok(())
}

#[test]
fn literal_package_exception_keeps_an_in_range_floor_but_permits_major_replacement()
-> Result<(), String> {
    let (deps, mut releases) = input(&["@org/kit", "@org/kit-extra"]);
    for candidates in releases.values_mut() {
        *candidates = vec!["1.0.0".into(), "1.2.0".into(), "2.0.0".into()];
    }
    let root = "{extends:[':doNotPinPackage(@org/kit)'],rangeStrategy:'bump'}";
    let groups = plan(root, &deps, &releases)?;
    let count = |name: &str| {
        groups
            .iter()
            .flat_map(|g| &g.updates)
            .filter(|u| u.dep.name == name)
            .count()
    };
    assert_eq!(count("@org/kit"), 1);
    assert_eq!(count("@org/kit-extra"), 2);
    assert!(
        groups
            .iter()
            .flat_map(|g| &g.updates)
            .any(|u| u.dep.name == "@org/kit" && u.next == "^2.0.0")
    );
    let overridden = "{extends:[':doNotPinPackage(@org/kit)'],rangeStrategy:'bump',packageRules:[{matchPackageNames:['@org/kit'],rangeStrategy:'bump'}]}";
    assert_eq!(
        plan(overridden, &deps, &releases)?
            .iter()
            .map(|g| g.updates.len())
            .sum::<usize>(),
        4
    );
    for arg in [
        "",
        "kit,extra",
        "@org/*",
        "!test",
        "@scope/kit/extra",
        "{{depName}}",
        "../private",
        "pkg || other",
    ] {
        let config = format!("{{extends:[':doNotPinPackage({arg})']}}");
        assert!(plan(&config, &deps, &releases).is_err(), "{arg}");
    }
    Ok(())
}

#[test]
fn major_presets_follow_datasource_and_exact_package_precedence() -> Result<(), String> {
    let mut deps = renovo::providers::extract("Dockerfile", "FROM demo:1.0.0\n")?;
    deps.extend(renovo::providers::extract(
        "package.json",
        r#"{"dependencies":{"@types/node":"1.0.0","@types/node-extra":"1.0.0"}}"#,
    )?);
    assert_eq!(deps.len(), 3);
    let disable = "docker:disableMajor";
    let enable = "docker:enableMajor";
    let node = "helpers:disableTypesNodeMajor";
    for (extends, image, types) in [
        ([disable, node], false, false),
        ([disable, enable], true, true),
        ([enable, disable], false, true),
        ([node, enable], true, false),
    ] {
        let config = serde_json::json!({"extends":extends}).to_string();
        for version in ["1.0.1", "1.1.0", "2.0.0"] {
            let releases = ["docker:demo", "npm:@types/node", "npm:@types/node-extra"]
                .into_iter()
                .map(|key| (key.to_owned(), vec![version.to_owned()]))
                .collect();
            let groups = plan(&config, &deps, &releases)?;
            let names: Vec<_> = groups
                .iter()
                .flat_map(|g| g.updates.iter().map(|u| u.dep.name.as_str()))
                .collect();
            assert!(names.contains(&"@types/node-extra"));
            assert_eq!(names.contains(&"demo"), image || version != "2.0.0");
            assert_eq!(names.contains(&"@types/node"), types || version != "2.0.0");
        }
    }
    Ok(())
}
