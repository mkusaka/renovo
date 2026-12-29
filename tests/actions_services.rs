//! Service shorthands share a Docker dependency with other literal image positions.
use renovo::{
    isolation::{Denied, lookup},
    planner, providers, publish,
};
use serde_json::json;
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/integration.yaml";

fn workflow(tag: &str) -> String {
    format!(
        r#"jobs:
  test:
    services: # test dependencies
      primary: 'registry.example:5000/team/db:{tag}' # keep
      secondary:
        image: registry.example:5000/team/db:{tag}
        env:
          REDIS: registry.example:5000/team/db:1.2
    steps:
      - uses: docker://registry.example:5000/team/db:{tag}
      - run: |
          services:
            primary: registry.example:5000/team/db:1.2
  other:
    container:
      image: "registry.example:5000/team/db:{tag}"
    services:
      primary: registry.example:5000/team/db:{tag}
"#
    )
    .replace('\n', "\r\n")
}

#[test]
fn identical_images_across_service_layouts_are_a_single_atomic_update() -> Result<(), String> {
    let source = workflow("1.2");
    let deps = providers::extract(FILE, &source)?;
    let [dep] = deps.as_slice() else {
        return Err("expected one shared image".into());
    };
    assert_eq!(dep.name, "registry.example:5000/team/db");
    assert_eq!(dep.manager, "github-actions");
    assert_eq!(dep.datasource, "docker");
    let releases = BTreeMap::from([(
        format!("docker:{}", dep.name),
        vec!["1.10".into(), "1.11-alpine".into()],
    )]);
    let groups = planner::plan("{versioning:'docker'}", &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one update group".into());
    };
    let files = BTreeMap::from([(FILE.into(), source.clone())]);
    let output = publish::reconstruct(group, &files)?;
    assert_eq!(output[FILE], workflow("1.10"));
    let partial = BTreeMap::from([(FILE.into(), source.replacen("1.2", "1.10", 1))]);
    let revision = "a".repeat(40);
    assert!(publish::validate(group, &files, &partial, &revision, &revision).is_err());
    assert!(providers::edit(&output[FILE], &group.updates[0]).is_err());
    Ok(())
}

#[test]
fn scalar_only_service_requires_its_own_workflow_grant() -> Result<(), String> {
    let source = "jobs:\n  test:\n    services:\n      db-1: \"postgres:10\" # current\n";
    let deps = providers::extract(FILE, source)?;
    let [dep] = deps.as_slice() else {
        return Err("expected a scalar service image".into());
    };
    assert_eq!(dep.name, "postgres");
    let scope = json!({"repository":"example/sample","workspace":".github/workflows","manager":dep.manager,"datasource":dep.datasource,"package":dep.name});
    let mut request = json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.example.invalid/releases","mode":"public","ttl_seconds":30}});
    assert_eq!(lookup::check(request.to_string().as_bytes()), Ok(()));
    request["grant"]["scope"]["manager"] = "docker-compose".into();
    assert_eq!(
        lookup::check(request.to_string().as_bytes()),
        Err(Denied::OutsideJob)
    );
    Ok(())
}

#[test]
fn invalid_values_and_conflicting_service_scopes_are_held() -> Result<(), String> {
    for row in [
        "db: postgres:latest",
        "db: postgres:10@sha256:abc",
        "db: docker://postgres:10",
        "db: postgres:${{ inputs.version }}",
        "db: POSTGRES:10",
        "db: registry:99999/org/db:10",
        "db: postgres:10#not-a-comment",
        "db: |\n        image: postgres:10",
        "db: 'postgres:10\"",
        "- db: postgres:10",
        "db:postgres:10",
        "db:\n        env:\n          MODE: postgres:10",
    ] {
        let source = format!("jobs:\n  test:\n    services:\n      {row}\n");
        assert!(providers::extract(FILE, &source)?.is_empty(), "{row}");
    }
    for scalar in [
        "services: |\n      db:\n        image: postgres:10",
        "container: >-\n      image: postgres:10",
    ] {
        let source = format!("jobs:\n  test:\n    {scalar}\n");
        assert!(providers::extract(FILE, &source)?.is_empty());
    }
    for row in [
        "db: postgres:10",
        "db:\n        image: other:11",
        "other: postgres:11",
    ] {
        let source = format!("jobs:\n  test:\n    services:\n      db: postgres:10\n      {row}\n");
        assert!(providers::extract(FILE, &source).is_err(), "{row}");
    }
    Ok(())
}
