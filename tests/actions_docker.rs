//! Docker tag updates in steps stay scoped to their workflow and datasource.
use renovo::{
    isolation::{Denied, lookup},
    planner, providers, publish,
};
use serde_json::json;
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/build.yml";

fn workflow(tag: &str) -> String {
    format!(
        r#"jobs:
  check:
    steps:
      - uses: "docker://org/tool:{tag}" # preserve
      - name: Tool
        uses: 'docker://org/tool:{tag}'
      - run: |
          uses: docker://org/tool:1.2-slim
      - uses: docker://org/tool:1.2-slim@sha256:{digest}
  other:
    container: org/tool:{tag}
    services:
      helper:
        image: org/tool:{tag}
    steps:
      - uses: docker://org/tool:{tag}
"#,
        digest = "a".repeat(64)
    )
    .replace('\n', "\r\n")
}

#[test]
fn repeated_step_and_container_edits_preserve_scripts_and_digests() -> Result<(), String> {
    let before = workflow("1.2-slim");
    let deps = providers::extract(FILE, &before)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].manager, "github-actions");
    assert_eq!(deps[0].datasource, "docker");
    let config = "{versioning:'docker'}";
    let releases = BTreeMap::from([(
        "docker:org/tool".into(),
        vec![
            "1.12-slim".into(),
            "1.13-alpine".into(),
            "1.14.0-slim".into(),
        ],
    )]);
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected a single image group".into());
    };
    let files = BTreeMap::from([(FILE.into(), before.clone())]);
    let output = publish::reconstruct(group, &files)?;
    assert_eq!(output[FILE], workflow("1.12-slim"));
    let partial = BTreeMap::from([(FILE.into(), before.replacen("1.2-slim", "1.12-slim", 1))]);
    let revision = "a".repeat(40);
    assert!(publish::validate(group, &files, &partial, &revision, &revision).is_err());
    assert!(providers::edit(&output[FILE], &group.updates[0]).is_err());
    assert!(
        planner::plan(config, &providers::extract(FILE, &output[FILE])?, &releases)?.is_empty()
    );
    Ok(())
}

#[test]
fn same_named_repository_and_image_keep_their_own_catalog_and_scope() -> Result<(), String> {
    let body = "jobs:\n  check:\n    steps:\n      - uses: docker://org/tool:1.2.3\n      - uses: org/tool/sub@v1.2.3\n  reusable:\n    uses: org/tool/.github/workflows/test.yml@v1.2.3\n";
    let deps = providers::extract(FILE, body)?;
    assert_eq!(deps.len(), 2);
    let config = "{packageRules:[{matchManagers:['github-actions'],groupName:'tools'}]}";
    let releases = BTreeMap::from([
        ("docker:org/tool".into(), vec!["1.2.4".into()]),
        ("github-tags:org/tool".into(), vec!["v1.2.5".into()]),
    ]);
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected grouped updates".into());
    };
    let files = BTreeMap::from([(FILE.into(), body.into())]);
    assert_eq!(group.updates.len(), 2);
    assert_eq!(
        publish::reconstruct(group, &files).unwrap_err(),
        "duplicate planned dependency"
    );
    for update in &group.updates {
        let expected = match update.dep.datasource.as_str() {
            "docker" => body.replace(":1.2.3", ":1.2.4"),
            "github-tags" => body.replace("@v1.2.3", "@v1.2.5"),
            _ => return Err("unexpected datasource".into()),
        };
        let single = renovo::Group {
            name: group.name.clone(),
            updates: vec![update.clone()],
        };
        assert_eq!(publish::reconstruct(&single, &files)?[FILE], expected);
    }
    let image = deps
        .iter()
        .find(|dep| dep.datasource == "docker")
        .ok_or("missing Docker dependency")?;
    let scope = json!({"repository":"example/sample","workspace":".github/workflows","manager":image.manager,"datasource":image.datasource,"package":image.name});
    let request = json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.example.invalid/releases","mode":"public","ttl_seconds":30}});
    assert_eq!(lookup::check(request.to_string().as_bytes()), Ok(()));
    for (field, value) in [
        ("manager", "dockerfile"),
        ("manager", "npm"),
        ("datasource", "github-tags"),
        ("package", "org/other"),
    ] {
        let mut foreign = request.clone();
        foreign["grant"]["scope"][field] = value.into();
        assert_eq!(
            lookup::check(foreign.to_string().as_bytes()),
            Err(Denied::OutsideJob)
        );
    }
    Ok(())
}

#[test]
fn only_literal_numeric_step_images_are_eligible() -> Result<(), String> {
    for row in [
        "uses: docker://org/tool:1.0.0",
        "steps:\n      - run: >-\n          - uses: docker://org/tool:1",
        "steps:\n      - 'run': |\n          uses: docker://org/tool:1",
        "steps:\n      - name: Check\n        run: |\n          uses: docker://org/tool:1",
        "steps:\n      - uses: |\n          docker://org/tool:1",
        "steps:\n      - with:\n          uses: docker://org/tool:1",
        "steps:\n      # - uses: docker://org/tool:1",
        "steps:\n      - uses: docker://tool:latest",
        "steps:\n      - uses: docker://org/tool:${{ inputs.tag }}",
        "steps:\n      - uses: docker://org//tool:1",
        "steps:\n      - uses: docker://Org/tool:1",
        "steps:\n      - uses: docker://registry:65536/org/tool:1",
        "steps:\n      - uses: 'docker://org/tool:1\"",
    ] {
        assert!(
            providers::extract(FILE, &format!("jobs:\n  check:\n    {row}\n"))?.is_empty(),
            "{row}"
        );
    }
    for row in [
        "        uses: docker://tool:1",
        "      - uses: docker://tool:2",
        "    container: tool:2",
    ] {
        let source = format!("jobs:\n  check:\n    steps:\n      - uses: docker://tool:1\n{row}\n");
        assert!(providers::extract(FILE, &source).is_err(), "{row}");
    }
    Ok(())
}
