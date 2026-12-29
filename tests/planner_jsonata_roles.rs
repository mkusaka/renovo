//! The local name and role must satisfy the same alternative.
use renovo::{Group, planner::plan_with_files, providers};
use serde_json::json;
use std::collections::BTreeMap;

fn run(path: &str, body: &str, clauses: &[&str]) -> Result<Vec<Group>, String> {
    let deps = providers::extract(path, body)?;
    assert_eq!(deps.len(), 1);
    let config=json!({"groupName":"default","packageRules":[{"matchJsonata":clauses,"groupName":"selected"}]}).to_string();
    let files = BTreeMap::from([(path.into(), body.into())]);
    let releases = BTreeMap::from([(
        format!("{}:{}", deps[0].datasource, deps[0].name),
        vec!["1.1.0".into()],
    )]);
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
    Ok(groups)
}

#[test]
fn terms_cannot_cross_alternatives_or_confuse_aliases_and_packages() -> Result<(), String> {
    for (path, body) in [
        (
            "Cargo.toml",
            "[dependencies]\nlocal={package='library',version='1.0.0'}",
        ),
        (
            "package.json",
            r#"{"dependencies":{"local":"npm:library@1.0.0"}}"#,
        ),
    ] {
        let matching = run(
            path,
            body,
            &[
                "depType='peerDependencies'",
                "depName='local' and depType='dependencies' and packageName='library'",
            ],
        )?;
        assert_eq!(matching[0].name, "selected");
        assert_eq!(matching[0].updates[0].dep.name, "library");
        let miss = run(
            path,
            body,
            &[
                "depName='library' and depType='dependencies'",
                "depName='local' and depType='devDependencies'",
            ],
        )?;
        assert_eq!(miss[0].name, "default");
        assert_eq!(run(path, body, &["depName='local'"])?[0].name, "selected");
    }
    Ok(())
}

#[test]
fn unresolved_roles_only_block_when_they_can_affect_the_result() -> Result<(), String> {
    let path = "requirements.txt";
    let body = "widget==1.0.0\n";
    for clauses in [
        ["depType='dependencies'", "manager='pip_requirements'"],
        ["packageName='widget'", "depType='dependencies'"],
    ] {
        assert_eq!(run(path, body, &clauses)?[0].name, "selected");
    }
    assert_eq!(
        run(path, body, &["depType='dependencies' and manager='cargo'"])?[0].name,
        "default"
    );
    assert!(
        run(
            path,
            body,
            &["depType='dependencies' and manager='pip_requirements'"]
        )
        .is_err()
    );
    Ok(())
}
