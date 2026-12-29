//! Grouping semantics depend on trusted manifest context, never on user-supplied section strings.
use renovo::{
    planner::{plan, plan_with_files},
    providers,
};
use std::collections::BTreeMap;

const JS: &str = r#"{"dependencies":{"alpha":"1.0.0","beta":"1.0.0"},"devDependencies":{"local":"npm:kit@1.0.0","delta":"1.0.0"}}"#;

fn labels(config: &str, file: &str, content: &str) -> Result<BTreeMap<String, String>, String> {
    let deps = providers::extract(file, content)?;
    let releases = deps
        .iter()
        .map(|dep| {
            (
                format!("{}:{}", dep.datasource, dep.name),
                vec!["1.0.1".into(), "v1.0.1".into()],
            )
        })
        .collect();
    let files = BTreeMap::from([(file.to_owned(), content.to_owned())]);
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
    let mut map = BTreeMap::new();
    for group in groups {
        for update in group.updates {
            map.insert(update.dep.name, group.name.clone());
        }
    }
    Ok(map)
}

#[test]
fn sections_partition_without_match_dep_types_and_alias_preserves_identity() -> Result<(), String> {
    let groups = labels(
        "{groupName:'Type {{{depType}}}',groupSlug:'deps-{{lowercase depType}}'}",
        "package.json",
        JS,
    )?;
    assert_eq!(groups.len(), 4);
    assert_eq!(groups["alpha"], "Type dependencies [deps-dependencies]");
    assert_eq!(groups["alpha"], groups["beta"]);
    assert_eq!(groups["kit"], "Type devDependencies [deps-devdependencies]");
    assert_eq!(groups["kit"], groups["delta"]);
    let aliases = labels(
        "{patch:{groupName:'{{uppercase depType}} {{depName}} {{packageName}}'}}",
        "package.json",
        JS,
    )?;
    assert_eq!(aliases["kit"], "DEVDEPENDENCIES local kit");
    Ok(())
}

#[test]
fn context_only_required_for_effective_templates() -> Result<(), String> {
    let deps = providers::extract("package.json", JS)?;
    let releases = deps
        .iter()
        .map(|dep| {
            (
                format!("npm:{}", dep.name),
                vec!["1.0.1".into(), "v1.0.1".into()],
            )
        })
        .collect();
    assert!(plan("{groupName:'{{depType}}'}", &deps, &releases).is_err());
    for config in [
        "{packageRules:[{matchManagers:['cargo'],groupName:'{{depType}}'}]}",
        "{groupName:'{{depType}}',packageRules:[{matchPackageNames:['*'],groupName:'flat'}]}",
    ] {
        assert!(!plan(config, &deps, &releases)?.is_empty());
    }
    assert!(
        labels(
            "{groupName:'{{depType}}'}",
            "package.json",
            r#"{"dependencies":{"a":"1.0.0"},"devDependencies":{"a":"1.0.0"}}"#
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn action_references_get_source_types() -> Result<(), String> {
    let groups = labels(
        "{groupName:'{{depType}}'}",
        ".github/workflows/check.yml",
        "jobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: example/widget@v1.0.0\n",
    )?;
    assert_eq!(groups["example/widget"], "action");
    Ok(())
}

#[test]
fn cargo_types_keep_local_names_separate_from_crate_names() -> Result<(), String> {
    let text = "[dependencies]\nnormal='1.0.0'\n[dev-dependencies]\nlocal={package='checks', version='1.0.0'}\n";
    let groups = labels(
        "{groupName:'{{depType}} {{depName}} {{packageName}}'}",
        "Cargo.toml",
        text,
    )?;
    assert_eq!(groups["normal"], "dependencies normal normal");
    assert_eq!(groups["checks"], "dev-dependencies local checks");
    Ok(())
}
