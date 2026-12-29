//! Composer and Deno declaration identity is bound to the original JSON.
use renovo::{Dependency, Group, planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

const PHP: &str = "app/composer.json";
const DENO: &str = "web/deno.json";
const COMPOSER: &str = r#"{"require":{"vendor/app":"1.0.0"},"require-dev":{"vendor/check":"1.0.0","vendor/skip":"1.0.0"}}"#;
const IMPORTS: &str = r#"{"imports":{"alias":"npm:tool@1.0.0","other":"jsr:@example/lib@1.0.0"}}"#;
const CONFIG: &str = r#"{
    packageRules:[
        {matchDepTypes:['require*'],groupName:'php {{depType}}'},
        {matchDepTypes:['require-dev'],matchPackageNames:['vendor/skip'],enabled:false},
        {matchDepTypes:['imports'],groupName:'deno {{depType}}'}
    ]
}"#;

fn run(
    config: &str,
    deps: &[Dependency],
    files: &BTreeMap<String, String>,
) -> Result<Vec<Group>, String> {
    let releases = deps
        .iter()
        .filter(|d| d.name != "vendor/skip")
        .map(|d| (format!("{}:{}", d.datasource, d.name), vec!["1.1.0".into()]))
        .collect();
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        deps,
        &releases,
        None,
        None,
        Some(files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn select_direct_sections_and_apply_only_the_named_patch() -> Result<(), String> {
    let mut deps = providers::extract(PHP, COMPOSER)?;
    deps.extend(providers::extract(DENO, IMPORTS)?);
    let files = BTreeMap::from([(PHP.into(), COMPOSER.into()), (DENO.into(), IMPORTS.into())]);
    let groups = run(CONFIG, &deps, &files)?;
    assert_eq!(groups.len(), 3);
    for group in groups {
        let (path, expected) = match group.name.as_str() {
            "php require" => (PHP, COMPOSER.replace("app\":\"1.0.0", "app\":\"1.1.0")),
            "php require-dev" => (PHP, COMPOSER.replace("check\":\"1.0.0", "check\":\"1.1.0")),
            "deno imports" => (DENO, IMPORTS.replace("1.0.0", "1.1.0")),
            _ => return Err("unexpected JSON group".into()),
        };
        assert_eq!(
            publish::reconstruct(&group, &files)?,
            BTreeMap::from([(path.into(), expected)])
        );
    }
    Ok(())
}

#[test]
fn labels_can_resolve_a_type_without_a_matching_section_rule() -> Result<(), String> {
    let config = "{groupName:'{{depType}}'}";
    let files = BTreeMap::from([(DENO.into(), IMPORTS.into())]);
    let deps = providers::extract(DENO, IMPORTS)?;
    let groups = run(config, &deps, &files)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "imports");
    assert_eq!(groups[0].updates.len(), 2);
    Ok(())
}

#[test]
fn fail_closed_on_missing_stale_duplicate_or_remapped_sources() -> Result<(), String> {
    for (path, body, bad) in [
        (PHP, COMPOSER, r#"{"require":{"vendor/app":"1.1.0"}}"#),
        (
            PHP,
            COMPOSER,
            r#"{"require":{"vendor/app":"1.0.0"},"require-dev":{"vendor/app":"1.0.0"}}"#,
        ),
        (
            PHP,
            COMPOSER,
            r#"{"repositories":[],"require":{"vendor/app":"1.0.0"}}"#,
        ),
        (
            DENO,
            IMPORTS,
            r#"{"importMap":"other.json","imports":{"a":"npm:tool@1.0.0"}}"#,
        ),
        (
            DENO,
            IMPORTS,
            r#"{"scopes":{},"imports":{"a":"npm:tool@1.0.0"}}"#,
        ),
        (
            DENO,
            IMPORTS,
            r#"{"imports":{"a":"npm:tool@1.0.0","b":"npm:tool@1.0.0"}}"#,
        ),
    ] {
        let deps = providers::extract(path, body)?;
        let first = deps
            .iter()
            .find(|d| matches!(d.name.as_str(), "vendor/app" | "tool"))
            .ok_or("missing fixture")?;
        let selected = std::slice::from_ref(first);
        let files = BTreeMap::from([(path.into(), bad.into())]);
        assert!(run(CONFIG, selected, &files).is_err());
        assert!(run(CONFIG, selected, &BTreeMap::new()).is_err());
    }
    Ok(())
}
