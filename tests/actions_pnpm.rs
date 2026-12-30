//! Offline npm tool inputs must not lend npm credentials to a workflow manager.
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

#[test]
fn setup_bun_preserves_the_action_tag_and_never_borrows_npm_grants() -> Result<(), String> {
    let source = workflow("v2", "'1.1.0'")
        .replace("pnpm/action-setup", "oven-sh/setup-bun")
        .replace("version:", "bun-version:");
    let deps = providers::extract(FILE, &source)?;
    let [action, tool] = deps.as_slice() else {
        return Err("expected action and Bun input".into());
    };
    assert_eq!(action.name, "oven-sh/setup-bun");
    assert_eq!(tool.name, "bun");
    assert_eq!(tool.manager, "github-actions");
    assert_eq!(tool.datasource, "npm");
    let scope = json!({"repository":"example/sample","workspace":".github/workflows","manager":tool.manager,"datasource":tool.datasource,"package":tool.name});
    let request = json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.npmjs.org/bun","mode":"public","ttl_seconds":30}});
    assert_eq!(
        lookup::check(request.to_string().as_bytes()),
        Err(Denied::OutsideJob)
    );
    let files = BTreeMap::from([(FILE.to_owned(), source.clone())]);
    let config =
        "{versioning:'loose',packageRules:[{matchDepTypes:['uses-with'],groupName:'tools'}]}";
    let releases = BTreeMap::from([
        ("github-tags:oven-sh/setup-bun".into(), vec!["v2".into()]),
        (
            "npm:bun".into(),
            vec!["1.2.3".into(), "2.0.0-beta.1".into()],
        ),
    ]);
    let (groups, warnings) = planner::plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    let [group] = groups.as_slice() else {
        return Err("expected one tool group".into());
    };
    assert_eq!(group.name, "tools");
    let updated = publish::reconstruct(group, &files)?;
    assert_eq!(updated[FILE], source.replace("'1.1.0'", "'1.2.3'"));
    for changed in [
        source.replace("bun-version:", "version:"),
        source.replace("oven-sh/setup-bun", "other/setup-bun"),
        source.replace("with:", "env:"),
        source.replace("'1.1.0'", "latest"),
        source.replace("'1.1.0'", "1.10"),
    ] {
        assert_eq!(providers::extract(FILE, &changed)?.len(), 1);
    }
    Ok(())
}

#[test]
fn biome_and_wrangler_inputs_follow_only_their_own_action() -> Result<(), String> {
    let sha = "a1".repeat(20);
    for (action, key, package, other) in [
        (
            "biomejs/setup-biome",
            "version:",
            "@biomejs/biome",
            "wranglerVersion:",
        ),
        (
            "cloudflare/wrangler-action",
            "wranglerVersion:",
            "wrangler",
            "version:",
        ),
    ] {
        let source = workflow(&sha, "'1.1.0'")
            .replace("pnpm/action-setup", action)
            .replace("version:", key);
        let deps = providers::extract(FILE, &source)?;
        let [tool] = deps.as_slice() else {
            return Err("expected only the tool for a digest-pinned action".into());
        };
        assert_eq!(tool.name, package);
        assert_eq!(tool.manager, "github-actions");
        assert_eq!(tool.datasource, "npm");
        let releases = BTreeMap::from([(format!("npm:{package}"), vec!["1.2.3".into()])]);
        let groups = planner::plan("{}", &deps, &releases)?;
        let [group] = groups.as_slice() else {
            return Err("expected one tool update".into());
        };
        let changed = providers::edit(&source, &group.updates[0])?;
        assert_eq!(changed, source.replace("'1.1.0'", "'1.2.3'"));
        assert!(providers::extract(FILE, &source.replace(key, other))?.is_empty());
        assert!(providers::extract(FILE, &source.replace(key, "WRANGLERVERSION:"))?.is_empty());
        assert!(providers::extract(FILE, &source.replace("'1.1.0'", "'^1.1.0'"))?.is_empty());
    }
    Ok(())
}
