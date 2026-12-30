//! Literal rule predicates never evaluate repository-supplied code.
use renovo::{planner::plan_with_files, providers, publish};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[test]
fn alternatives_group_across_managers_with_exact_case_and_registry_identity() -> Result<(), String>
{
    let files = BTreeMap::from([
        (
            "Pipfile".to_string(),
            "[packages]\nhttpx='==1.0.0'".to_string(),
        ),
        (
            "web/package.json".to_string(),
            r#"{"dependencies":{"client":"npm:@acme/api@1.0.0"}}"#.to_string(),
        ),
    ]);
    let mut deps = Vec::new();
    for (path, body) in &files {
        deps.extend(providers::extract(path, body)?);
    }
    assert_eq!(deps.len(), 2);
    let config=json!({"packageRules":[
        {"matchJsonata":["manager = 'pipenv' and packageFile = 'Pipfile'","datasource=\"npm\" and packageName=\"@acme/api\""],"groupName":"runtime"},
        {"matchJsonata":["packageName='client'","packageFile='pipfile'","manager='npm' and datasource='pypi'"],"enabled":false},
        {"matchJsonata":["manager='pipenv'"],"matchDepTypes":["dev-packages"],"enabled":false}
    ]}).to_string();
    let releases = BTreeMap::from([
        ("pypi:httpx".into(), vec!["1.1.0".into()]),
        ("npm:@acme/api".into(), vec!["1.1.0".into()]),
    ]);
    let (groups, warnings) = plan_with_files(
        &[&config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "runtime");
    assert_eq!(groups[0].updates.len(), 2);
    let patch = publish::reconstruct(&groups[0], &files)?;
    assert_eq!(patch.len(), 2);
    for (path, body) in files {
        assert_eq!(patch[&path], body.replace("1.0.0", "1.1.0"));
    }
    Ok(())
}

#[test]
fn unsupported_expressions_fail_before_planning_without_echoing_the_input() {
    for invalid in [
        Value::Null,
        json!([]),
        json!("manager='npm'"),
        json!([""]),
        json!([false]),
        json!(["manager='npm'", "manager='npm' or (manager='pipenv')"]),
        json!(["manager='npm' or "]),
        json!(["manager='npm' or packageName!=='private-marker'"]),
        json!(vec!["manager='npm' or manager='pipenv'"; 17]),
        json!(["packageName ! = 'private-marker'"]),
        json!(["$detectPlatform(sourceUrl) != 'github'"]),
        json!(["packageName! in ['private-marker']"]),
        json!(["$contains(packageName!,'private-marker')"]),
        json!(["packageName != depName"]),
        json!(["packageName != 'x' and packageName = 'y'"]),
        json!(["manager='npm' and manager='bun'"]),
        json!(["newValue='1.1.0'"]),
        json!(["packageName='*'"]),
        json!(["manager in []"]),
        json!(["manager in ['npm',]"]),
        json!(["manager in ['npm', manager]"]),
        json!(["manager in ['npm'] and manager='npm'"]),
        json!(["$detectPlatform(sourceUrl) in ['github','unknown']"]),
        json!([format!("manager in [{}]", ["'x'"; 33].join(","))]),
        json!(["manager=manager"]),
        json!(["$not($detectPlatform(sourceUrl)='github')"]),
        json!(["$not($not(depName='private-marker'))"]),
        json!(["$not(depName='private-marker' or manager='npm')"]),
        json!(["$not($contains(packageName,depName))"]),
        json!(["$not(packageFile='x') and packageFile!='y'"]),
        json!(["$not(depType='dependencies'"]),
        json!(["$contains(packageName,/private-marker/)"]),
        json!(["$contains(packageName,depName)"]),
        json!(["$contains(packageName,'')"]),
        json!(["$contains(packageName,'a','b')"]),
        json!(["$contains($detectPlatform(sourceUrl),'github')"]),
        json!(["$contains(packageFile,'web') and packageFile='web'"]),
        json!(["packageFile='x\\n'"]),
        json!([format!("manager='{}'", "x".repeat(504))]),
        json!(vec!["manager='npm'"; 33]),
    ] {
        let config = json!({"packageRules":[{"matchJsonata":invalid,"enabled":false}]}).to_string();
        let result = plan_with_files(
            &[&config],
            &BTreeMap::new(),
            &[],
            &BTreeMap::new(),
            None,
            None,
            None,
        );
        assert!(result.is_err_and(|error| !error.contains("private-marker")));
    }
}
