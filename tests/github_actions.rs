//! A repository tag can occur in several independent steps and jobs.
use renovo::{Update, planner, providers, publish};
use std::collections::BTreeMap;

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn quoted_action_and_reusable_workflow_templates_keep_checkout_held() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/actions-peer-profile.json"),
        "actions",
        3,
        2,
    )
}

const FILE: &str = ".github/workflows/ci.yml";
const BODY: &str = r#"jobs:
  unit:
    steps:
      - uses: actions/checkout@v4 # preserve
      - name: second
        uses: "actions/checkout/sub@v4"
      - run: |
          uses: actions/checkout@v4
          - uses: actions/checkout@v4
  other:
    steps:
      - uses: 'actions/checkout@v4'
      - uses: actions/checkout@a123456789012345678901234567890123456789 # v4
      - uses: actions/checkout@1234567890123456789012345678901234567890
  reusable:
    uses: actions/checkout/.github/workflows/reusable.yml@v4
"#;

#[test]
fn one_planned_update_covers_each_authorized_span_and_no_scripts() -> Result<(), String> {
    let deps = providers::extract(FILE, BODY)?;
    assert_eq!(deps.len(), 1);
    let config = "{versioning:'loose'}";
    let releases = BTreeMap::from([(
        "github-tags:actions/checkout".to_owned(),
        vec!["v10".into(), "v11.0".into(), "v12.0.0".into()],
    )]);
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one group".into());
    };
    assert_eq!(group.updates.len(), 1);
    let output = publish::reconstruct(group, &BTreeMap::from([(FILE.into(), BODY.into())]))?;
    let after = &output[FILE];
    assert_eq!(after.matches("@v10").count(), 4);
    assert_eq!(after.matches("@v4").count(), 2);
    assert!(
        after
            .contains("          uses: actions/checkout@v4\n          - uses: actions/checkout@v4")
    );
    assert_eq!(after.replace("@v10", "@v4"), BODY);
    assert!(providers::edit(after, &group.updates[0]).is_err());
    assert!(planner::plan(config, &providers::extract(FILE, after)?, &releases)?.is_empty());
    Ok(())
}

#[test]
fn short_and_full_tag_replacements_keep_original_precision() -> Result<(), String> {
    for (current, target, bad) in [
        ("v4", "v10", "10"),
        ("4.2", "10.11", "10"),
        ("v1.2.3", "v10.11.12", "v10.11"),
    ] {
        let content = format!(
            "jobs:\r\n  test:\r\n    steps:\r\n      - uses: org/tool@{current}\r\n      - uses: org/tool@{current}\r\n"
        );
        let dep = providers::extract(FILE, &content)?.remove(0);
        let mut update = Update {
            dep,
            next: target.into(),
        };
        assert_eq!(
            providers::edit(&content, &update)?,
            content.replace(current, target)
        );
        update.next = bad.into();
        assert!(providers::edit(&content, &update).is_err());
        update.next = "1234567890123456789012345678901234567890".into();
        assert!(providers::edit(&content, &update).is_err());
    }
    Ok(())
}

#[test]
fn conflicting_keys_mixed_tags_and_nested_runs_cannot_be_rewritten() -> Result<(), String> {
    for nested in [
        "- run: |",
        "- run: >-",
        "- name: demo\n        run: |",
        "- 'run': |",
        "- run : |",
    ] {
        let content = format!(
            "jobs:\n  test:\n    steps:\n      {nested}\n          uses: org/tool@v1\n          - uses: org/tool@v1\n"
        );
        assert!(providers::extract(FILE, &content)?.is_empty(), "{nested}");
    }
    for extra in [
        "        uses: org/tool@v1",
        "      - uses: org/tool@v2",
        "      - uses: org/tool@v1.2",
    ] {
        let content = format!("jobs:\n  test:\n    steps:\n      - uses: org/tool@v1\n{extra}\n");
        assert!(providers::extract(FILE, &content).is_err(), "{extra}");
    }
    Ok(())
}
