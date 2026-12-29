//! Embedded action steps use the existing tag catalogs, never a workflow SHA grant.
use renovo::{
    planner,
    providers::{self, digest},
    publish,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn composite(version: &str, tag: &str) -> String {
    format!(
        r#"name: Checks
description: |
  runs:
    using: composite
    steps:
      - uses: example/tools@v1.2.3
runs:
  using: 'composite' # comment
  steps:
    - uses: example/tools/init@{version}
    - name: Finish
      uses: "example/tools/analyze@{version}" # preserve
      with:
        uses: example/tools@v1.2.3
    - run: |
        uses: example/tools@v1.2.3
        - uses: docker://busybox:1.0.0
      shell: bash
    - uses: example/tools/check@{sha} # v1.2.3
    - uses: docker://busybox:{tag}
    - uses: ./local
branding:
  icon: check
"#,
        sha = "a1".repeat(20)
    )
    .replace('\n', "\r\n")
}

#[test]
fn repeated_subpaths_and_docker_step_change_together() -> Result<(), String> {
    for file in ["action.yml", ".github/actions/check/action.yaml"] {
        let source = composite("v1.2.3", "1.0.0");
        let deps = providers::extract(file, &source)?;
        assert_eq!(deps.len(), 2);
        assert!(deps.iter().all(|dep| dep.manager == "github-actions"));
        let releases = BTreeMap::from([
            ("github-tags:example/tools".into(), vec!["v1.2.4".into()]),
            ("docker:busybox".into(), vec!["1.0.1".into()]),
        ]);
        let config = "{packageRules:[{matchManagers:['github-actions'],groupName:'tools'}]}";
        let groups = planner::plan(config, &deps, &releases)?;
        let [group] = groups.as_slice() else {
            return Err("expected grouped updates".into());
        };
        assert_eq!(group.updates.len(), 2);
        let output = publish::reconstruct(group, &BTreeMap::from([(file.into(), source.clone())]))?;
        assert_eq!(output[file], composite("v1.2.4", "1.0.1"));
        assert!(
            planner::plan(config, &providers::extract(file, &output[file])?, &releases)?.is_empty()
        );
        for update in &group.updates {
            assert!(providers::edit(&output[file], update).is_err());
        }
        let approval = digest::Approval {
            file,
            source_sha256: Sha256::digest(source.as_bytes()).into(),
            action: "example/tools/check",
            current: &"a1".repeat(20),
            next: &"b2".repeat(20),
            occurrences: 1,
        };
        assert!(digest::apply(file, &source, &approval).is_err());
    }
    Ok(())
}

#[test]
fn image_update_is_confined_to_docker_runtime() -> Result<(), String> {
    let file = ".github/actions/run/action.yml";
    let source = "runs:\n  image: 'docker://org/tool:1.2-slim' # preserve\n  using: docker\n  args:\n    - docker://org/tool:1.2-slim\n";
    let mut deps = providers::extract(file, source)?;
    assert_eq!(deps.len(), 1);
    let mut update = renovo::Update {
        dep: deps.remove(0),
        next: "1.11-slim".into(),
    };
    assert_eq!(
        providers::edit(source, &update)?,
        source.replacen("1.2-slim", "1.11-slim", 1)
    );
    update.next = "1.11".into();
    assert!(providers::edit(source, &update).is_err());
    for value in [
        "Dockerfile",
        "docker://tool:latest",
        "docker://tool:1.2@sha256:abc",
        "${{ inputs.image }}",
    ] {
        assert!(
            providers::extract(file, &format!("runs:\n  using: docker\n  image: {value}\n"))?
                .is_empty()
        );
    }
    for path in [
        "other/action.yml",
        ".github/actions/../action.yml",
        ".github/actions/x/tool.yml",
    ] {
        assert!(providers::extract(path, source)?.is_empty());
    }
    Ok(())
}

#[test]
fn ambiguous_runtimes_and_conflicting_keys_are_held() {
    for runs in [
        "  using: docker\n  image: docker://tool:1\n  image: docker://tool:2",
        "  using: composite\n  using: docker\n  image: docker://tool:1",
        "  image: docker://tool:1\n  using: docker\n  steps:\n    - uses: org/tool@v1",
        "  using: composite\n  steps:\n    - uses: org/tool@v1\n      uses: org/tool@v1",
        "  using: composite\n  steps:\n    - uses: org/tool@v1\n      run: echo",
        "  using: composite\n  steps:\n    - uses: org/tool@v1\n    - uses: org/tool@v2",
        "  using: composite\n  steps:\n    - uses: org/tool@v1\nruns:\n  using: node24",
    ] {
        assert!(
            providers::extract("action.yaml", &format!("runs:\n{runs}\n")).is_err(),
            "{runs}"
        );
    }
}
