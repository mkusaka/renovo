use renovo::{
    Dependency,
    planner::{plan, plan_with_diagnostics},
};
use std::collections::BTreeMap;

fn dep(name: &str) -> Dependency {
    Dependency {
        manager: "npm".into(),
        datasource: "npm".into(),
        name: name.into(),
        file: "Clients/Api/package.json".into(),
        current: "1.0.0".into(),
    }
}

#[test]
fn helpers_change_only_their_argument_and_preserve_job_inputs() -> Result<(), String> {
    let deps = [dep("My-Lib")];
    let releases = BTreeMap::from([("npm:My-Lib".into(), vec!["1.1.0".into()])]);
    let config = r#"{
        groupName:"Tools {{ lowercase packageName }} {{{uppercase manager}}} {{parentDir}} {{uppercase updateType}}",
        groupSlug:"{{lowercase parentDir}}-{{lowercase depName}}"
    }"#;
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Tools my-lib NPM Api MINOR [api-my-lib]");
    assert_eq!(groups[0].updates[0].dep, deps[0]);
    Ok(())
}

#[test]
fn case_helpers_group_before_missing_lookup_suppression() -> Result<(), String> {
    let mut second = dep("Beta");
    second.file = "Other/API/package.json".into();
    let deps = [dep("Alpha"), second];
    let mut releases = BTreeMap::from([
        ("npm:Alpha".into(), vec!["1.1.0".into()]),
        ("npm:Beta".into(), vec!["1.1.0".into()]),
    ]);
    let config = "{groupName:'{{lowercase parentDir}} {{uppercase datasource}}'}";
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "api NPM");
    assert_eq!(groups[0].updates.len(), 2);
    releases.remove("npm:Alpha");
    let (held, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
    assert!(held.is_empty());
    assert_eq!(warnings.len(), 1);
    Ok(())
}

#[test]
fn no_nested_expressions_or_unknown_fields() {
    for expression in [
        "uppercase",
        "lowercase unknown",
        "lowercase manager depName",
        "uppercase (lowercase depName)",
        "uppercase 'literal'",
        "lowercase ../manager",
    ] {
        let config = serde_json::json!({"groupName":format!("{{{{{expression}}}}}")});
        assert!(
            plan(&config.to_string(), &[], &BTreeMap::new()).is_err(),
            "{expression}"
        );
    }
}

#[test]
fn case_conversion_respects_slug_and_expansion_limits() -> Result<(), String> {
    let mut item = dep("@Scope/Core");
    let releases = BTreeMap::from([("npm:@Scope/Core".into(), vec!["1.1.0".into()])]);
    let run = |cfg: &str, item: &Dependency| plan(cfg, std::slice::from_ref(item), &releases);
    let config = "{groupName:'{{uppercase depNameSanitized}}'}";
    assert_eq!(run(config, &item)?[0].name, "SCOPE-CORE");
    assert!(
        run(
            "{groupName:'Tools', groupSlug:'{{uppercase manager}}'}",
            &item
        )
        .is_err()
    );
    item.file = "Foo/ß/package.json".into();
    assert!(run("{groupName:'{{uppercase parentDir}}'}", &item).is_err());
    item.file = format!("{}/package.json", "a".repeat(4097));
    assert!(run("{groupName:'{{lowercase parentDir}}'}", &item).is_err());
    Ok(())
}

#[test]
fn literal_replacement_is_global_nonrecursive_and_precedes_grouping() -> Result<(), String> {
    let deps = [dep("core-core-web"), dep("core-web")];
    let releases = BTreeMap::from([
        ("npm:core-core-web".into(), vec!["1.1.0".into()]),
        ("npm:core-web".into(), vec!["1.1.0".into()]),
    ]);
    let config = r#"{
        groupName:"Libraries {{replace 'core-' '' depName}}",
        groupSlug:'{{{replace "core-" "" packageName}}}'
    }"#;
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Libraries web [web]");
    assert_eq!(groups[0].updates.len(), 2);
    let config = r#"{groupName:"{{replace '-' ' - ' depNameSanitized}}"}"#;
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups[0].name, "core - core - web");
    assert_eq!(groups[1].name, "core - web");
    Ok(())
}

#[test]
fn replacement_rejects_empty_patterns_regex_and_substitutions_before_planning() {
    for args in [
        "'' 'a' depName",
        "'.' '-' depName",
        "'foo*' 'bar' manager",
        "'foo' '$&' depName",
        "'foo' '$1' depName",
        r"'\d' '-' depName",
        "'x' 'y' unknown",
        "'x' 'y' manager extra",
        "'x' 'y'(lowercase depName)",
        "x 'y' depName",
        "'x''y' depName",
        "'x' 'y depName",
        &format!("'{}' 'y' depName", "x".repeat(129)),
        &format!("'x' '{}' depName", "y".repeat(129)),
    ] {
        let config = serde_json::json!({"groupName":format!("{{{{replace {args}}}}}")});
        assert!(
            plan(&config.to_string(), &[], &BTreeMap::new()).is_err(),
            "{args}"
        );
    }
}

#[test]
fn replacement_keeps_the_expansion_and_slug_bounds() {
    let name = "a".repeat(40);
    let deps = [dep(&name)];
    let releases = BTreeMap::from([(format!("npm:{name}"), vec!["1.1.0".into()])]);
    let config = serde_json::json!({"groupName":format!("{{{{replace 'a' '{}' depName}}}}", "x".repeat(128))});
    assert!(plan(&config.to_string(), &deps, &releases).is_err());
    let invalid_slug = r#"{groupName:'tools',groupSlug:"{{replace 'a' '.' depName}}"}"#;
    assert!(plan(invalid_slug, &deps, &releases).is_err());
}

#[test]
fn replacement_identity_requires_projection_and_an_inherited_slug() -> Result<(), String> {
    let deps = [dep("a"), dep("b")];
    let mut releases = BTreeMap::from([
        ("npm:a".into(), vec!["1.1.0".into()]),
        ("npm:b".into(), vec!["1.1.0".into()]),
    ]);
    let mut config = serde_json::json!({
        "groupName": "Base", "groupSlug":"weekly", "groupSingleUpdates":true,
        "packageRules":[{"matchManagers":["npm"],"groupName":"{{replace 'a' 'c' depName}}"}]
    });
    let ordinary = plan(&config.to_string(), &deps, &releases)?;
    assert_eq!(ordinary.len(), 2);
    config["extends"] = serde_json::json!(["renovo:recommendedGroups"]);
    let projected = config.to_string();
    let sources = BTreeMap::from([("npm:a".into(), None), ("npm:b".into(), None)]);
    let run = |config: &str, versions: &BTreeMap<_, _>| {
        renovo::planner::plan_report_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            versions,
            None,
            Some(&sources),
            None,
        )
    };
    let report = run(&projected, &releases)?;
    let identity = "replace-'a'-'c'-depname";
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.groups[0].name, identity);
    assert_eq!(report.groups[0].updates.len(), 2);
    let labels = report.display_names.ok_or("missing labels")?;
    assert_eq!(labels.get(identity).map(String::as_str), Some("c"));

    config["groupSlug"] = serde_json::Value::Null;
    assert_eq!(run(&config.to_string(), &releases)?.groups.len(), 2);
    config["packageRules"][0]["groupSlug"] = identity.into();
    assert!(run(&config.to_string(), &releases).is_err());

    releases.remove("npm:a");
    let held = run(&projected, &releases)?;
    assert!(held.groups.is_empty());
    assert_eq!(held.warnings.len(), 1);
    Ok(())
}

#[test]
fn split_lookup_projects_fields_and_holds_only_matching_segments() -> Result<(), String> {
    let deps = [dep("api-tools"), dep("db-tools"), dep("db-driver")];
    let mut releases: BTreeMap<_, _> = deps
        .iter()
        .map(|item| (format!("npm:{}", item.name), vec!["1.1.0".into()]))
        .collect();
    let config = r#"{groupName:"{{lookup (split packageFileDir '/') 0}} {{{lookup (split packageName '-') 1}}} {{lookup (split currentValue '.') 0}}"}"#;
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].name, "Clients driver 1");
    assert_eq!(groups[1].name, "Clients tools 1");
    assert_eq!(groups[1].updates.len(), 2);
    releases.remove("npm:api-tools");
    let (held, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
    assert_eq!(warnings.len(), 1);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].name, "Clients driver 1");
    Ok(())
}

#[test]
fn split_lookup_handles_empty_parts_sanitized_inputs_and_canonical_slugs() -> Result<(), String> {
    let deps = [dep("@my-org/kit")];
    let releases = BTreeMap::from([("npm:@my-org/kit".into(), vec!["1.1.0".into()])]);
    let config = r#"{groupName:"{{lookup (split depNameSanitized '-') 1}}:{{lookup (split parentDir '-') 20}}end",groupSlug:'group-{{lookup (split depName "/") 1}}'}"#;
    assert_eq!(
        plan(config, &deps, &releases)?[0].name,
        "org:end [group-kit]"
    );
    let bad = r#"{groupName:"valid",groupSlug:"{{lookup (split packageName '/') 4}}"}"#;
    assert!(plan(bad, &deps, &releases).is_err());
    let deps = [dep("a--b")];
    let releases = BTreeMap::from([("npm:a--b".into(), vec!["1.1.0".into()])]);
    let empty = r#"{groupName:"x{{lookup (split packageName '-') 1}}y"}"#;
    assert_eq!(plan(empty, &deps, &releases)?[0].name, "xy");
    Ok(())
}

#[test]
fn split_lookup_does_not_evaluate_expressions_or_object_properties() {
    for args in [
        "(split packageName '-') -1",
        "(split packageName '-') 256",
        "(split packageName '-') 01",
        "(split packageName '-') length",
        "(split packageName '-') 0 extra",
        "(split depName '') 0",
        "(split depName separator) 1",
        "(split (lowercase depName) '-') 0",
        "(split invalid '-') 0",
        "(split depName '-')0",
        "(splitdepName '-') 0",
        "(split depName '-) 1",
        "(split depName 'x\\y') 0",
        "(split depName '.') +1",
        "(split depName '.')",
        "packageName 1",
        &format!("(split depName '{}') 0", "x".repeat(129)),
    ] {
        let config = serde_json::json!({"groupName":format!("{{{{lookup {args}}}}}")});
        assert!(
            plan(&config.to_string(), &[], &BTreeMap::new()).is_err(),
            "{args}"
        );
    }
}

#[test]
fn case_after_segment_selection_groups_distinct_names_without_changing_targets()
-> Result<(), String> {
    let deps = [dep("Api-Core"), dep("Db-CORE")];
    let releases = BTreeMap::from([
        ("npm:Api-Core".into(), vec!["1.1.0".into()]),
        ("npm:Db-CORE".into(), vec!["1.1.0".into()]),
    ]);
    let config = r#"{groupName:"Tools {{lowercase (lookup (split packageName '-') 1)}} {{{uppercase (lookup (split packageFileDir '/') 0)}}}",groupSlug:"{{lowercase (lookup (split packageName '-') 1)}}"}"#;
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Tools core CLIENTS [core]");
    assert_eq!(groups[0].updates.len(), 2);
    for (update, original) in groups[0].updates.iter().zip(&deps) {
        assert_eq!(&update.dep, original);
    }
    for expr in [
        "lowercase (lookup (split depName '-') 1",
        "uppercase (lookup (split depName '-') 01)",
        "uppercase (lookup (split env '-') 1)",
        "lowercase (lookup (split depName '-') 1) 2",
        "lowercase (lookup (split depName '-') 1) extra",
    ] {
        let config = serde_json::json!({"groupName":format!("Tools {{{{{expr}}}}}")});
        assert!(plan(&config.to_string(), &deps, &releases).is_err());
    }
    Ok(())
}

#[test]
fn compare_a_selected_segment_without_coercing_missing_values() -> Result<(), String> {
    let deps = [dep("api-ui"), dep("api--ui"), dep("api")];
    let releases: BTreeMap<_, _> = deps
        .iter()
        .map(|d| (format!("npm:{}", d.name), vec!["1.1.0".into()]))
        .collect();
    let config = r#"{groupName:"{{#if (equals (lookup (split packageName '-') 1) '')}}empty{{else}}other{{/if}}"}"#;
    let groups = plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].name, "empty");
    assert_eq!(groups[0].updates.len(), 1);
    assert_eq!(groups[0].updates[0].dep.name, "api--ui");
    assert_eq!(groups[1].updates.len(), 2);
    for invalid in [
        "equals (lookup (split packageName '-') -1) 'ui'",
        "equals (lookup (split packageName '-') 256) 'ui'",
        "equals (lookup (split packageName '-') 1)'ui'",
        "equals (lookup (split packageName '-') 1) depName",
        "equals (lookup (split env '-') 1) 'ui'",
    ] {
        let config = serde_json::json!({"groupName":format!("{{{{#if ({invalid})}}}}hit{{{{else}}}}miss{{{{/if}}}}")});
        assert!(plan(&config.to_string(), &deps, &releases).is_err());
    }
    Ok(())
}
