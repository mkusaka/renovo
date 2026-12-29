//! Source-derived GitHub Actions dependency types and patch boundaries.
use renovo::{
    Dependency, Group,
    planner::{plan, plan_with_files},
    providers, publish,
};
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/ci.yml";
const RULES: &str = r#"{
    versioning:'loose',groupSingleUpdates:true,
    packageRules:[
        {matchManagers:['github-actions'],matchDepTypes:['*','!workflow'],enabled:false},
        {matchDepTypes:['workflow'],groupName:'pipelines'},
        {matchDepTypes:['/^uses-/'],enabled:true,groupName:'tools'}
    ]
}"#;
const BODY: &str = "jobs:
  remote:
    uses: 'example/shared/.github/workflows/ci.yml@v1'
  local:
    runs-on: ubuntu-22.04
    steps:
      - uses: pnpm/action-setup@v3
        with:
          version: 9
      - uses: example/shared-actions/setup@v2
";

fn run(
    config: &str,
    deps: &[Dependency],
    files: &BTreeMap<String, String>,
) -> Result<Vec<Group>, String> {
    let releases = BTreeMap::from([
        ("github-tags:example/shared".into(), vec!["v2".into()]),
        ("npm:pnpm".into(), vec!["10.2.7".into()]),
        (
            "github-releases:actions/node-versions".into(),
            vec!["22.1.2-1".into()],
        ),
        (
            "github-releases:actions/python-versions".into(),
            vec!["3.13.2-1".into()],
        ),
        (
            "github-releases:actions/go-versions".into(),
            vec!["1.24.1-1".into()],
        ),
    ]);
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
fn workflow_and_step_inputs_patch_independently() -> Result<(), String> {
    let deps = providers::extract(FILE, BODY)?;
    assert_eq!(deps.len(), 5);
    let files = BTreeMap::from([(FILE.into(), BODY.into())]);
    let groups = run(RULES, &deps, &files)?;
    assert_eq!(groups.len(), 2);
    for (group, name, expected) in [
        (&groups[0], "pipelines (major)", BODY.replace("@v1", "@v2")),
        (
            &groups[1],
            "tools (major)",
            BODY.replace("version: 9", "version: 10"),
        ),
    ] {
        assert_eq!(group.name, name);
        assert_eq!(group.updates.len(), 1);
        assert_eq!(publish::reconstruct(group, &files)?[FILE], expected);
    }
    Ok(())
}

#[test]
fn setup_runtime_inputs_do_not_inherit_the_action_type() -> Result<(), String> {
    let body = "jobs:
  test:
    steps:
      - uses: actions/setup-node@v4
        with:
          node-version: '20.1.1'
      - uses: actions/setup-python@v5
        with:
          python-version: '3.12.1'
      - uses: actions/setup-go@v5
        with:
          go-version: '1.23.1'
";
    let deps = providers::extract(FILE, body)?;
    assert_eq!(deps.len(), 6);
    let files = BTreeMap::from([(FILE.into(), body.into())]);
    let config = RULES.replace(
        "versioning:'loose'",
        "versioning:'loose',separateMajorMinor:false",
    );
    let groups = run(&config, &deps, &files)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "tools");
    assert_eq!(groups[0].updates.len(), 3);
    assert_eq!(
        publish::reconstruct(&groups[0], &files)?[FILE],
        body.replace("20.1.1", "22.1.2")
            .replace("3.12.1", "3.13.2")
            .replace("1.23.1", "1.24.1")
    );
    Ok(())
}

#[test]
fn reject_missing_stale_or_mixed_occurrences() -> Result<(), String> {
    let deps = providers::extract(FILE, BODY)?;
    assert!(plan(RULES, &deps, &BTreeMap::new()).is_err());
    for body in [
        BODY.replace("@v1", "@v2"),
        BODY.replace("shared-actions/setup@v2", "shared/setup@v1"),
    ] {
        let files = BTreeMap::from([(FILE.into(), body)]);
        assert!(run(RULES, &deps, &files).is_err());
    }
    let body = BODY
        .replace("example/shared-actions/setup@v2", "docker://alpine:3.19")
        .replace("    steps:", "    container: alpine:3.19\n    steps:");
    let files = BTreeMap::from([(FILE.into(), body.clone())]);
    let deps = providers::extract(FILE, &body)?;
    assert!(run(RULES, &deps, &files).is_err());
    Ok(())
}

#[test]
fn action_manifest_subpaths_are_not_workflows() -> Result<(), String> {
    let file = "action.yml";
    let body = "runs:
  using: composite
  steps:
    - uses: example/shared/nested/ci.yaml@v1
    - uses: example/shared/repeat@v1
";
    let deps = providers::extract(file, body)?;
    assert_eq!(deps.len(), 1);
    let files = BTreeMap::from([(file.into(), body.into())]);
    assert!(run(RULES, &deps, &files)?.is_empty());
    let groups = run(&RULES.replace("workflow", "action"), &deps, &files)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(
        publish::reconstruct(&groups[0], &files)?[file],
        body.replace("@v1", "@v2")
    );
    Ok(())
}

#[test]
fn classify_literal_and_object_image_roles_before_grouping() -> Result<(), String> {
    let body = "jobs:
  test:
    container:
      image: alpine:3.18
    services:
      db: postgres:13
      cache:
        image: redis:6
    steps:
      - uses: docker://busybox:1.35
  build:
    container: alpine:3.18
";
    let files = BTreeMap::from([(FILE.into(), body.into())]);
    let deps = providers::extract(FILE, body)?;
    assert_eq!(deps.len(), 4);
    let config = "{versioning:'docker',separateMajorMinor:false,groupSingleUpdates:true,
        packageRules:[
            {matchDepTypes:['container'],groupName:'job'},
            {matchDepTypes:['service'],groupName:'db'},
            {matchDepTypes:['docker'],groupName:'step'}
        ]}";
    let releases = BTreeMap::from([
        ("docker:alpine".into(), vec!["3.19".into()]),
        ("docker:postgres".into(), vec!["14".into()]),
        ("docker:redis".into(), vec!["7".into()]),
        ("docker:busybox".into(), vec!["1.36".into()]),
    ]);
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
    assert_eq!(groups.len(), 3);
    for g in &groups {
        let expected = match g.name.as_str() {
            "job" => body.replace("alpine:3.18", "alpine:3.19"),
            "db" => body
                .replace("postgres:13", "postgres:14")
                .replace("redis:6", "redis:7"),
            "step" => body.replace("busybox:1.35", "busybox:1.36"),
            _ => return Err("unexpected image role".into()),
        };
        assert_eq!(publish::reconstruct(g, &files)?[FILE], expected);
    }
    Ok(())
}

#[test]
fn action_manifest_image_is_a_docker_action() -> Result<(), String> {
    let file = "action.yaml";
    let body = "runs:\n  using: docker\n  image: docker://alpine:3.18\n";
    let files = BTreeMap::from([(file.into(), body.into())]);
    let deps = providers::extract(file, body)?;
    assert_eq!(deps.len(), 1);
    let config = "{packageRules:[{matchDepTypes:['docker'],enabled:false}]}";
    assert!(run(config, &deps, &files)?.is_empty());
    Ok(())
}
