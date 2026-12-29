//! Offline pnpm inputs must not lend npm credentials to a workflow manager.
use renovo::{
    Update,
    isolation::{Denied, lookup},
    planner, providers, publish,
};
use serde_json::json;
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/ci.yml";
const DISABLE: &str = "{packageRules:[{matchManagers:['github-actions'],matchDatasources:['npm'],enabled:false},{matchDatasources:['github-tags'],versioning:'loose'}]}";
fn workflow(action: &str, tool: &str) -> String {
    format!(
        "jobs:\r\n  ci:\r\n    steps:\r\n      - name: Tool\r\n        uses: pnpm/action-setup@{action}\r\n        with:\r\n          version: {tool} # tool\r\n"
    )
}

#[test]
fn separate_action_update_does_not_require_a_disabled_catalog() -> Result<(), String> {
    let source = workflow("v3", "9");
    let deps = providers::extract(FILE, &source)?;
    assert_eq!(deps.len(), 2);
    let catalog = BTreeMap::from([("github-tags:pnpm/action-setup".into(), vec!["v4".into()])]);
    let (groups, warnings) = planner::plan_with_diagnostics(DISABLE, &deps, &catalog)?;
    assert!(warnings.is_empty());
    let [group] = groups.as_slice() else {
        return Err("expected action group".into());
    };
    let files = BTreeMap::from([(FILE.into(), source)]);
    assert_eq!(
        publish::reconstruct(group, &files)?[FILE],
        workflow("v4", "9")
    );
    let (_, warnings) = planner::plan_with_diagnostics("{versioning:'loose'}", &deps, &catalog)?;
    assert_eq!(warnings, ["npm:pnpm: missing releases"]);
    let tool = &deps[1];
    let scope = json!({"repository":"example/sample","workspace":".github/workflows","manager":tool.manager,"datasource":tool.datasource,"package":tool.name});
    let request = json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.npmjs.org/pnpm","mode":"public","ttl_seconds":30}});
    assert_eq!(
        lookup::check(request.to_string().as_bytes()),
        Err(Denied::OutsideJob)
    );
    Ok(())
}

#[test]
fn stable_full_catalog_projects_only_the_requested_precision() -> Result<(), String> {
    let sha = "a1".repeat(20);
    for (current, next) in [("9", "10"), ("'9.3'", "'10.4'"), ("9.3.1", "10.4.7")] {
        let source = workflow(&sha, current);
        let deps = providers::extract(FILE, &source)?;
        assert_eq!(deps.len(), 1);
        let mut releases = vec![
            "11.0.0-alpha.1".into(),
            "11.0.0+build".into(),
            "12".into(),
            "v13.0.0".into(),
            "10.4.7".into(),
        ];
        releases.extend((0..40).map(|i| format!("9.3.{i}")));
        let catalog = BTreeMap::from([("npm:pnpm".into(), releases)]);
        let config = "{separateMajorMinor:false}";
        let groups = planner::plan(config, &deps, &catalog)?;
        let [group] = groups.as_slice() else {
            return Err("expected tool group".into());
        };
        let after = providers::edit(&source, &group.updates[0])?;
        assert_eq!(after, workflow(&sha, next));
        assert!(planner::plan(config, &providers::extract(FILE, &after)?, &catalog)?.is_empty());
        for bad in ["9", "9.3", "8.0.0", "11.0.0-alpha.1", "v11.0.0"] {
            assert!(
                providers::edit(
                    &source,
                    &Update {
                        dep: deps[0].clone(),
                        next: bad.into()
                    }
                )
                .is_err()
            );
        }
    }
    Ok(())
}

#[test]
fn no_cross_step_script_or_expression_matches() -> Result<(), String> {
    let sha = "a1".repeat(20);
    for value in [
        "latest",
        "9.10",
        "9.x",
        "09",
        "${{ matrix.version }}",
        "9 # folded\r\n          version: 10",
    ] {
        let result = providers::extract(FILE, &workflow(&sha, value));
        if value.contains("folded") {
            assert!(result.is_err());
        } else {
            assert!(result?.is_empty(), "{value}");
        }
    }
    for step in [
        "uses: other/action@v1\n        with:\n          version: 9",
        "uses: pnpm/action-setup/sub@v1\n        with:\n          version: 9",
        "uses: pnpm/action-setup@v1\n      - uses: other/action@v1\n        with:\n          version: 9",
        "run: |\n          uses: pnpm/action-setup@v1\n          with:\n            version: 9",
        "uses: pnpm/action-setup@v1\n        env:\n          version: 9",
    ] {
        let source = format!("jobs:\n  test:\n    steps:\n      - {step}\n");
        assert!(
            !providers::extract(FILE, &source)?
                .iter()
                .any(|d| d.datasource == "npm"),
            "{step}"
        );
    }
    Ok(())
}
