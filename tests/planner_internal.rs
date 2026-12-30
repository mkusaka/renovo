//! Registry lookup must follow the local declaration inside each owner.
use renovo::{planner, providers};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

fn fixture() -> Files {
    Files::from([
        (
            "client/package.json".into(),
            r#"{"private":true,"workspaces":["pkg/*"],"dependencies":{"local":"1.0.0"}}"#.into(),
        ),
        ("client/yarn.lock".into(), String::new()),
        (
            "client/pkg/app/package.json".into(),
            r#"{"name":"app","version":"1.0.0","dependencies":{"local":"^1.0.0"}}"#.into(),
        ),
        (
            "client/pkg/lib/package.json".into(),
            r#"{"name":"local","version":"3.0.0"}"#.into(),
        ),
        (
            "other/package.json".into(),
            r#"{"workspaces":{"packages":["pkg"]},"dependencies":{"local":"1.0.0"}}"#.into(),
        ),
        (
            "other/pkg/package.json".into(),
            r#"{"name":"different"}"#.into(),
        ),
        ("other/package-lock.json".into(), "{}".into()),
    ])
}

fn extracted(files: &Files) -> Result<Vec<renovo::Dependency>, String> {
    let mut deps = Vec::new();
    for path in files.keys().filter(|p| p.ends_with("package.json")) {
        deps.extend(providers::extract_in_snapshot(path, files)?);
    }
    Ok(deps)
}

#[test]
fn scope_filters_before_lookup_without_narrowing_another_owner() -> Result<(), String> {
    let files = fixture();
    let deps = extracted(&files)?;
    assert_eq!(deps.len(), 3);
    let releases = BTreeMap::from([("npm:local".into(), vec!["1.1.0".into()])]);
    for (config, count) in [
        ("{}", 1),
        ("{updateInternalDeps:false}", 1),
        ("{npm:{updateInternalDeps:false}}", 1),
        ("{updateInternalDeps:true}", 3),
        (
            "{updateInternalDeps:true,npm:{updateInternalDeps:false}}",
            1,
        ),
        (
            "{updateInternalDeps:false,npm:{updateInternalDeps:true}}",
            3,
        ),
    ] {
        let layers = ["{groupName:'all'}", config];
        let (policy, _) = planner::prepare(&layers, &BTreeMap::new())?;
        let scoped = policy.workspace(deps.clone(), &files)?;
        assert_eq!(scoped.dependencies().len(), count);
        if count == 1 {
            assert_eq!(scoped.dependencies()[0].file, "other/package.json");
        }
        let (report, graph) = scoped.plan(&releases, None, None)?;
        assert!(report.warnings.is_empty());
        assert_eq!(report.groups[0].updates.len(), count);
        assert_eq!(graph.workspaces[0].manager, "yarn");
        assert_eq!(graph.workspaces[0].shared_lock.is_some(), count == 3);
        assert!(graph.workspaces[1].shared_lock.is_some());
        let (groups, warnings) = planner::plan_with_files(
            &layers,
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert_eq!(groups, report.groups);
        assert!(warnings.is_empty());
    }
    Ok(())
}

#[test]
fn aliases_use_local_keys_and_need_no_metadata_for_skipped_targets() -> Result<(), String> {
    let mut files = fixture();
    files.retain(|name, _| name.starts_with("client/"));
    files.insert("client/package.json".into(),r#"{"private":true,"workspaces":["pkg/*"],"dependencies":{"external-name":"npm:local@1.0.0","local":"npm:external-name@1.0.0"}}"#.into());
    let deps = extracted(&files)?;
    let (policy, _) = planner::prepare(&["{}"], &BTreeMap::new())?;
    let scoped = policy.workspace(deps.clone(), &files)?;
    assert_eq!(scoped.dependencies().len(), 1);
    assert_eq!(scoped.dependencies()[0].name, "local");
    assert_eq!(scoped.dependencies()[0].file, "client/package.json");
    let releases = BTreeMap::from([("npm:local".into(), vec!["1.1.0".into()])]);
    let (groups, warnings) = planner::plan_with_files(
        &["{}"],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    assert_eq!(groups[0].updates.len(), 1);
    assert_eq!(groups[0].updates[0].dep, scoped.dependencies()[0]);
    Ok(())
}

#[test]
fn unseen_inferred_and_ambiguous_members_cannot_hide_lookups() -> Result<(), String> {
    let mut files = fixture();
    let (get, root, member) = (
        "client/pkg/app/package.json",
        "client/package.json",
        "client/pkg/lib/package.json",
    );
    let count = |data: &Files| -> Result<usize, String> {
        let (policy, _) = planner::prepare(&["{}"], &BTreeMap::new())?;
        Ok(policy
            .workspace(extracted(data)?, data)?
            .dependencies()
            .len())
    };
    files.insert(member.into(), r#"{"name":"app"}"#.into());
    assert!(count(&files).is_err());
    files.remove(member);
    files.insert("client/pkg/local/package.json".into(), "{}".into());
    assert_eq!(count(&files)?, 3);
    files.remove("client/pkg/local/package.json");
    files.insert(member.into(), r#"{"name":"local"}"#.into());
    files.insert(root.into(), r#"{"workspaces":["pkg/*","missing"]}"#.into());
    assert_eq!(count(&files)?, 2);
    files.remove(root);
    assert!(files.contains_key(get));
    assert_eq!(count(&files)?, 2);
    for invalid in [
        "{updateInternalDeps:'false'}",
        "{updateInternalDeps:null}",
        "{bun:{updateInternalDeps:true}}",
        "{packageRules:[{matchManagers:['npm'],updateInternalDeps:true}]}",
    ] {
        assert!(planner::prepare(&[invalid], &BTreeMap::new()).is_err());
    }
    Ok(())
}

#[test]
fn sparse_and_full_indexes_agree_on_aliases_owners_and_request_order() -> Result<(), String> {
    for count in [15, 16, 17, 1024] {
        let mut files = Files::from([
            ("web/package.json".into(),r#"{"workspaces":["apps/*"],"dependencies":{"lib":"1.0.0"}}"#.into()),
            ("web/apps/lib/package.json".into(),r#"{"name":"lib"}"#.into()),
            ("web/apps/app/package.json".into(),r#"{"name":"app","dependencies":{"lib":"npm:remote@1.0.0","other":"npm:lib@1.0.0"}}"#.into()),
            ("web-extra/package.json".into(),r#"{"dependencies":{"lib":"1.0.0"}}"#.into()),
        ]);
        for i in 2..count {
            files.insert(
                format!("web/apps/{i}/package.json"),
                format!(r#"{{"name":"sibling-{i}"}}"#),
            );
        }
        let mut deps = extracted(&files)?;
        assert_eq!(deps.len(), 4);
        for _ in 0..4 {
            let (policy, _) = planner::prepare(&["{}"], &BTreeMap::new())?;
            let scoped = policy.workspace(deps.clone(), &files)?;
            let mut lookups = scoped
                .dependencies()
                .iter()
                .map(|d| (d.file.as_str(), d.name.as_str()))
                .collect::<Vec<_>>();
            lookups.sort_unstable();
            assert_eq!(
                lookups,
                [
                    ("web-extra/package.json", "lib"),
                    ("web/apps/app/package.json", "lib")
                ]
            );
            deps.rotate_left(1);
        }
    }
    Ok(())
}

#[test]
fn external_targets_can_still_use_a_local_alias() -> Result<(), String> {
    let root = "package.json";
    let child = "apps/child/package.json";
    let mut files = Files::from([
        (root.into(), r#"{"workspaces":["apps/*"]}"#.into()),
        (child.into(), r#"{"name":"child"}"#.into()),
    ]);
    for (key, expected) in [("other", 1), ("child", 0)] {
        files.insert(
            root.into(),
            serde_json::json!({"workspaces":["apps/*"],"dependencies":{(key):"npm:remote@1.0.0"}})
                .to_string(),
        );
        let (policy, _) = planner::prepare(&["{}"], &BTreeMap::new())?;
        let scoped = policy.workspace(extracted(&files)?, &files)?;
        assert_eq!(scoped.dependencies().len(), expected);
    }
    Ok(())
}

#[test]
fn tool_pins_follow_the_local_name_across_workspace_paths() -> Result<(), String> {
    for (declaration, member, registry, internal) in [
        (r#""packageManager":"npm@10.0.0""#, "npm", "npm", true),
        (r#""packageManager":"yarn@1.0.0""#, "yarn", "yarn", true),
        (
            r#""packageManager":"yarn@4.0.0""#,
            "yarn",
            "@yarnpkg/cli-dist",
            true,
        ),
        (
            r#""packageManager":"yarn@4.0.0""#,
            "@yarnpkg/cli-dist",
            "@yarnpkg/cli-dist",
            false,
        ),
        (
            r#""devEngines":{"packageManager":{"name":"pnpm","version":"8.0.0"}}"#,
            "pnpm",
            "pnpm",
            true,
        ),
        (
            r#""dependencies":{"@yarnpkg/cli-dist":"4.0.0"}"#,
            "yarn",
            "@yarnpkg/cli-dist",
            false,
        ),
    ] {
        let mut files = Files::from([
            (
                "package.json".into(),
                format!(r#"{{"workspaces":["apps/*"],{declaration}}}"#),
            ),
            (
                "apps/child/package.json".into(),
                serde_json::json!({"name":member}).to_string(),
            ),
        ]);
        for count in [1, 4] {
            for i in 1..count {
                files.insert(
                    format!("apps/{i}/package.json"),
                    format!(r#"{{"name":"sibling-{i}"}}"#),
                );
            }
            let deps = extracted(&files)?;
            assert_eq!(deps.len(), 1);
            assert_eq!(deps[0].name, registry);
            for (config, enabled) in [("{}", false), ("{npm:{updateInternalDeps:true}}", true)] {
                let (policy, _) = planner::prepare(&[config], &BTreeMap::new())?;
                let scoped = policy.workspace(deps.clone(), &files)?;
                assert_eq!(
                    scoped.dependencies().is_empty(),
                    internal && !enabled,
                    "{declaration}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn yarn_ignore_uses_the_tool_key_with_or_without_an_unrelated_alias() -> Result<(), String> {
    for alias in ["", r#","dependencies":{"paint":"npm:remote@1.0.0"}"#] {
        let files = Files::from([(
            "package.json".into(),
            format!(r#"{{"packageManager":"yarn@4.0.0"{alias}}}"#),
        )]);
        let releases = BTreeMap::from([("npm:@yarnpkg/cli-dist".into(), vec!["4.1.0".into()])]);
        for (ignored, count) in [("yarn", 0), ("@yarnpkg/cli-dist", 1)] {
            for config in [
                format!("{{ignoreDeps:['paint','{ignored}']}}"),
                format!("{{npm:{{ignoreDeps:['paint','{ignored}']}}}}"),
            ] {
                let (policy, _) = planner::prepare(&[&config], &BTreeMap::new())?;
                let scoped = policy.workspace(extracted(&files)?, &files)?;
                let (report, _) = scoped.plan(&releases, None, None)?;
                assert!(report.warnings.is_empty());
                assert_eq!(report.groups.len(), count);
            }
        }
    }
    Ok(())
}
