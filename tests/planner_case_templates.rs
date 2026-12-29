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
