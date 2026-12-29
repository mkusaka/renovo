//! Node stability is evaluated against the trusted snapshot clock only.
use renovo::{planner, providers};
use std::collections::BTreeMap;

fn selected(
    config: &str,
    node: &str,
    current: &str,
    tags: &[&str],
    now: Option<u64>,
) -> Result<Vec<String>, String> {
    let file = ".github/workflows/versions.yml";
    let body = format!(
        "jobs:\n  build:\n    steps:\n      - uses: actions/setup-{node}@{}\n        with:\n          {node}-version: '{current}'\n",
        "a1".repeat(20)
    );
    let deps = providers::extract(file, &body)?;
    assert_eq!(deps.len(), 1);
    let catalog = BTreeMap::from([(
        format!("github-releases:actions/{node}-versions"),
        tags.iter().map(|s| s.to_string()).collect(),
    )]);
    let ctx = now.map(|now| planner::TimeContext {
        now,
        published: BTreeMap::new(),
    });
    let (groups, warnings) =
        planner::plan_at(&[config], &BTreeMap::new(), &deps, &catalog, ctx.as_ref())?;
    assert!(warnings.is_empty());
    Ok(groups
        .into_iter()
        .flat_map(|g| g.updates)
        .map(|u| u.next)
        .collect())
}

#[test]
fn clock_uses_strict_utc_boundaries_and_falls_back_to_eligible_lines() -> Result<(), String> {
    let start = 1_761_609_600;
    let tags = [
        "20.1.2",
        "22.15.0",
        "23.3.1",
        "24.2.0-123",
        "25.6.0",
        "99.0.0",
    ];
    for point in [start - 1, start] {
        assert_eq!(selected("{}", "node", "20", &tags, Some(point))?, ["22"]);
    }
    assert_eq!(
        selected("{}", "node", "20", &tags, Some(start + 1))?,
        ["24"]
    );
    assert_eq!(selected("{}", "node", "20", &tags, None)?, ["99"]);
    assert_eq!(
        selected("{ignoreUnstable:false}", "node", "20", &tags, Some(start))?,
        ["99"]
    );
    Ok(())
}

#[test]
fn same_major_is_allowed_even_for_non_lts_or_unknown_lines() -> Result<(), String> {
    for major in [23, 99] {
        let current = format!("{major}.0.0");
        let patch = format!("{major}.1.7");
        assert_eq!(
            selected(
                "{}",
                "node",
                &current,
                &[&patch, "100.0.0"],
                Some(2_000_000_000)
            )?,
            [patch]
        );
    }
    // Major 27 has a future LTS entry in the pinned schedule.
    assert!(selected("{}", "node", "26", &["27.0.0"], Some(1_823_990_400))?.is_empty());
    assert_eq!(
        selected("{}", "node", "26", &["27.0.0"], Some(1_823_990_401))?,
        ["27"]
    );
    Ok(())
}

#[test]
fn policy_scope_excludes_other_runtime_tools() -> Result<(), String> {
    for tool in ["python", "go"] {
        assert_eq!(
            selected("{}", tool, "2.0.0", &["3.1.2-2"], Some(1))?,
            ["3.1.2"]
        );
    }
    let rule = "{packageRules:[{matchManagers:['github-actions'],matchPackageNames:['actions/node-versions'],ignoreUnstable:false}]}";
    assert_eq!(selected(rule, "node", "22", &["25.0.0"], Some(1))?, ["25"]);
    Ok(())
}
