use renovo::workspace::{Graph, discover};
use std::collections::BTreeMap;

fn graph(files: &[(&str, &str)]) -> Result<Graph, String> {
    discover(
        &files
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<BTreeMap<_, _>>(),
    )
}

#[test]
fn same_root_different_managers_and_lockfiles() -> Result<(), String> {
    let result = graph(&[
        (
            "package.json",
            r#"{"workspaces":["libs/*","!libs/server"]}"#,
        ),
        ("libs/widget/package.json", "{}"),
        ("libs/server/package.json", "{}"),
        ("libs/widget/tools/package.json", "{}"),
        (
            "Cargo.toml",
            "[workspace]\nmembers=['.', 'libs/*']\nexclude=['libs/widget']",
        ),
        ("libs/server/Cargo.toml", "[package]\nworkspace='../..'"),
        ("libs/widget/Cargo.toml", ""),
    ])?;
    assert!(result.warnings.is_empty());
    let [cargo, npm] = result.workspaces.as_slice() else {
        panic!("expected both managers");
    };
    assert_eq!(cargo.root, ".");
    assert_eq!(cargo.manager, "cargo");
    assert_eq!(cargo.lockfile, "Cargo.lock");
    assert_eq!(cargo.members, ["libs/server/Cargo.toml"]);
    assert_eq!(npm.manager, "npm");
    assert_eq!(npm.lockfile, "package-lock.json");
    assert_eq!(npm.members, ["libs/widget/package.json"]);
    Ok(())
}

#[test]
fn nested_root_scope_and_negation() -> Result<(), String> {
    let result = graph(&[
        (
            "web/package.json",
            r#"{"workspaces":{"packages":["./packages/**","!packages/a/**","packages/a/once/"]}}"#,
        ),
        ("web/packages/a/once/package.json", "{}"),
        ("web/packages/a/twice/package.json", "{}"),
        ("web/packages/node_modules/b/package.json", "{}"),
        ("web-other/packages/unrelated/package.json", "{}"),
        ("web/packages/nested/ui/package.json", "{}"),
    ])?;
    assert!(result.warnings.is_empty());
    let root = &result.workspaces[0];
    assert_eq!(root.root, "web");
    assert_eq!(root.lockfile, "web/package-lock.json");
    assert_eq!(
        root.members,
        [
            "web/packages/a/once/package.json",
            "web/packages/a/twice/package.json",
            "web/packages/nested/ui/package.json"
        ]
    );
    Ok(())
}

#[test]
fn npm_cancels_entire_exclusions_when_the_later_pattern_matches() -> Result<(), String> {
    let all = ["packages/api/package.json", "packages/web/package.json"];
    let members = |patterns: &str| -> Result<Vec<String>, String> {
        let manifest = format!(r#"{{"workspaces":[{patterns}]}}"#);
        let root = ("package.json", manifest.as_str());
        let files = [root, (all[0], "{}"), (all[1], "{}")];
        let mut result = graph(&files)?;
        assert!(result.warnings.is_empty());
        Ok(result.workspaces.remove(0).members)
    };
    let restored = r#""packages/*","!packages/*","packages/api""#;
    let excluded = r#""packages/*","!packages/api","packages/*""#;
    let adjacent = r#""packages/*","!packages/*","!packages/api","packages/api""#;
    assert_eq!(members(restored)?, all);
    assert_eq!(members(excluded)?, [all[1]]);
    assert_eq!(members(adjacent)?, [all[1]]);
    Ok(())
}

#[test]
fn npm_directory_matching_distinguishes_source_and_filesystem_slashes() -> Result<(), String> {
    let parent = "packages/package.json";
    let nested = "packages/api/package.json";
    let child = "packages/api/lib/package.json";
    for exclusion in ["!packages/api/**", "!packages/api/"] {
        for last in ["packages/api", "packages/api/"] {
            let manifest = serde_json::json!({"workspaces":["packages/**", exclusion, last]});
            let result = graph(&[
                ("package.json", &manifest.to_string()),
                (parent, "{}"),
                (nested, "{}"),
                (child, "{}"),
            ])?;
            assert!(result.warnings.is_empty());
            let members = &result.workspaces[0].members;
            if last.ends_with('/') {
                assert_eq!(members, &[child, nested, parent]);
            } else if exclusion.ends_with('/') {
                assert_eq!(members, &[child, parent]);
            } else {
                assert_eq!(members, &[parent]);
            }
        }
    }
    Ok(())
}

#[test]
fn npm_globs_only_enter_explicit_dot_segments() -> Result<(), String> {
    let paths = [
        "packages/.hidden/b/package.json",
        "packages/.hidden/package.json",
        "packages/api/package.json",
        "packages/ui/.tools/package.json",
    ];
    for (patterns, expected) in [
        (vec!["packages/**"], vec![paths[2]]),
        (vec!["packages/.hidden/**"], vec![paths[0], paths[1]]),
        (vec!["packages/*/.*"], vec![paths[3]]),
        (
            vec!["packages/api", "packages/.hidden/b", "!packages/*/*"],
            vec![paths[2]],
        ),
    ] {
        let manifest = serde_json::json!({"workspaces":patterns}).to_string();
        let mut files = vec![("package.json", manifest.as_str())];
        files.extend(paths.map(|path| (path, "{}")));
        let result = graph(&files)?;
        assert!(result.warnings.is_empty());
        assert_eq!(result.workspaces[0].members, expected);
    }
    let ambiguous = r#"{"workspaces":["packages/**/.tools"]}"#;
    assert!(graph(&[("package.json", ambiguous)]).is_err());
    Ok(())
}

#[test]
fn incomplete_capture_warns_without_inventing_members() -> Result<(), String> {
    let result = graph(&[
        ("web/package.json", r#"{"workspaces":["*"]}"#),
        ("rust/worker/Cargo.toml", "[package]\nworkspace='..'"),
    ])?;
    assert!(result.workspaces[0].members.is_empty());
    assert_eq!(
        result.warnings,
        [
            "rust/worker/Cargo.toml: unresolved Cargo workspace reference",
            "web/package.json: unmatched workspace member pattern"
        ]
    );
    Ok(())
}

#[test]
fn implicit_parent_and_separate_manifests_never_form_a_workspace() -> Result<(), String> {
    assert_eq!(
        graph(&[
            ("Cargo.toml", "[package]\nname='root'"),
            ("sub/Cargo.toml", "[package]\nname='member'"),
            ("package.json", "{}"),
            ("sub/package.json", "{}"),
        ])?,
        Graph::default()
    );
    Ok(())
}

#[test]
fn ambiguous_roots_or_wrong_cargo_parent_rejected() {
    assert!(
        graph(&[
            ("package.json", r#"{"workspaces":["nested/apps/*"]}"#),
            ("nested/package.json", r#"{"workspaces":["apps/*"]}"#),
            ("nested/apps/demo/package.json", "{}"),
        ])
        .is_err()
    );
    assert!(
        graph(&[
            ("Cargo.toml", "[workspace]\nmembers=['crates/*']"),
            ("crates/ui/Cargo.toml", "[package]\nworkspace='..'"),
        ])
        .is_err()
    );
}

#[test]
fn unsafe_paths_and_invalid_metadata_rejected() {
    for pattern in [
        "../bad",
        "/absolute",
        "x/../y",
        "C:/apps",
        "**/.git/**",
        "x//bad",
        "foo/{a}",
        "foo/{a,b}{c,d}",
        "foo/{a,b}/{c,d}",
        "foo/{a,,b}",
        "foo/{a/../x,b}",
        "foo/{.git,b}",
        "foo/{..,b}",
        "foo/{a,b*}",
        "foo/{a,b}/../bar",
        "foo/{a,b}suffix",
        "!foo/{a,b}",
        "!",
    ] {
        let source = serde_json::json!({"workspaces":[pattern]}).to_string();
        assert!(graph(&[("package.json", &source)]).is_err());
    }
    for name in [
        "../package.json",
        "r/.git/Cargo.toml",
        "/Cargo.toml",
        "a\\b/package.json",
    ] {
        assert!(graph(&[(name, "{}")]).is_err());
    }
    assert!(graph(&[("sub/Cargo.toml", "[package]\nworkspace='../..'")]).is_err());
    assert!(graph(&[("Cargo.toml", "[workspace]\nmembers=[1]")]).is_err());
    assert!(graph(&[("package.json", r#"{"workspaces":{}}"#)]).is_err());
    assert!(graph(&[("package.json", r#"{"workspaces":[],"workspaces":[]}"#)]).is_err());
}

fn changes(name: &str, paths: &[&str]) -> renovo::Group {
    renovo::Group {
        name: name.into(),
        updates: paths
            .iter()
            .map(|file| {
                let (manager, datasource) = if file.ends_with("Cargo.toml") {
                    ("cargo", "crate")
                } else {
                    ("npm", "npm")
                };
                renovo::Update {
                    dep: renovo::Dependency {
                        manager: manager.into(),
                        datasource: datasource.into(),
                        name: "widget".into(),
                        current: "1.0.0".into(),
                        file: file.to_string(),
                    },
                    next: "1.1.0".into(),
                }
            })
            .collect(),
    }
}

#[test]
fn distinct_groups_share_a_lock_plan_without_sharing_jobs() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let files = BTreeMap::from([
        ("package.json".into(), r#"{"workspaces":["app/*"]}"#.into()),
        ("app/a/package.json".into(), "{}".into()),
        ("app/b/package.json".into(), "{}".into()),
        ("package-lock.json".into(), "{}".into()),
        (
            "Cargo.toml".into(),
            "[workspace]\nmembers=['app/a']\n[workspace.dependencies]\nserde='1'".into(),
        ),
        (
            "app/a/Cargo.toml".into(),
            "[dependencies]\nserde.workspace=true".into(),
        ),
        ("other/package.json".into(), "{}".into()),
    ]);
    let mut groups = [
        changes(
            "weekly",
            &[
                "app/b/package.json",
                "app/a/package.json",
                "app/a/Cargo.toml",
            ],
        ),
        changes("major", &["package.json", "app/b/package.json"]),
        changes("other", &["other/package.json"]),
    ];
    let graph = discover_for_plan(&files, &groups)?;
    assert!(graph.warnings.is_empty());
    let cargo = graph.workspaces[0].shared_lock.as_ref().unwrap();
    assert_eq!(
        cargo.blockers,
        [Blocker::SharedResolutionDisabled, Blocker::MissingBaseLock]
    );
    assert_eq!(cargo.affected_groups.len(), 1);
    assert_eq!(cargo.affected_groups["weekly"], ["app/a/Cargo.toml"]);
    let npm = graph.workspaces[1].shared_lock.as_ref().unwrap();
    assert_eq!(npm.blockers, [Blocker::SharedResolutionDisabled]);
    assert_eq!(npm.affected_groups.len(), 2);
    assert_eq!(
        npm.affected_groups["major"],
        ["app/b/package.json", "package.json"]
    );
    assert_eq!(
        npm.affected_groups["weekly"],
        ["app/a/package.json", "app/b/package.json"]
    );
    assert!(ensure_independent(&files, ["app/b/package.json"].into_iter()).is_err());
    assert!(ensure_independent(&files, ["Cargo.toml"].into_iter()).is_err());
    ensure_independent(&files, ["other/package.json"].into_iter())?;
    groups.reverse();
    assert_eq!(graph, discover_for_plan(&files, &groups)?);
    Ok(())
}

#[test]
fn npm_alternatives_account_for_each_member_and_group() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let mut files = BTreeMap::from([
        (
            "tools/package.json".into(),
            r#"{"workspaces":{"packages":["packages/{web,api}","!packages/api","packages/api"]}}"#
                .into(),
        ),
        ("tools/package-lock.json".into(), "{}".into()),
        ("tools/packages/api/package.json".into(), "{}".into()),
        ("tools/packages/web/package.json".into(), "{}".into()),
        ("tools/packages/core/package.json".into(), "{}".into()),
    ]);
    let api = "tools/packages/api/package.json";
    let web = "tools/packages/web/package.json";
    let core = "tools/packages/core/package.json";
    let groups = [changes("paired", &[web, api, core]), changes("ui", &[web])];
    let graph = discover_for_plan(&files, &groups)?;
    assert!(graph.warnings.is_empty());
    let workspace = &graph.workspaces[0];
    assert_eq!(workspace.members, [api, web]);
    let lock = workspace.shared_lock.as_ref().unwrap();
    assert_eq!(lock.affected_groups["paired"], [api, web]);
    assert_eq!(lock.affected_groups["ui"], [web]);
    assert_eq!(lock.blockers, [Blocker::SharedResolutionDisabled]);
    assert!(ensure_independent(&files, [api].into_iter()).is_err());
    ensure_independent(&files, [core].into_iter())?;

    files.remove(web);
    let graph = discover_for_plan(&files, &[changes("service", &[api])])?;
    assert_eq!(graph.warnings.len(), 1);
    let lock = graph.workspaces[0].shared_lock.as_ref().unwrap();
    assert!(lock.blockers.contains(&Blocker::IncompleteMembership));
    assert!(ensure_independent(&files, [core].into_iter()).is_err());
    Ok(())
}

#[test]
fn npm_literal_exclusions_follow_brace_expansion() -> Result<(), String> {
    let graph = graph(&[
        (
            "package.json",
            r#"{"workspaces":["{packages,apps}/tool","!packages/tool"]}"#,
        ),
        ("packages/tool/package.json", "{}"),
        ("apps/tool/package.json", "{}"),
    ])?;
    assert!(graph.warnings.is_empty());
    assert_eq!(graph.workspaces[0].members, ["apps/tool/package.json"]);
    Ok(())
}

#[test]
fn brace_expansion_cannot_bypass_budgets_or_cargo_validation() {
    for patterns in [
        vec!["!packages/web", "packages/{api,web}"],
        vec!["packages/{api,web}", "!packages/*", "packages/web"],
        vec!["packages/{api,web}", "!packages/web/"],
        vec!["{a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q}"],
        vec!["{a,b}"; 2049],
    ] {
        let source = serde_json::json!({"workspaces":patterns}).to_string();
        assert!(graph(&[("package.json", &source)]).is_err());
    }
    assert!(graph(&[("Cargo.toml", "[workspace]\nmembers=['{a,b}']")]).is_err());
}

#[test]
fn npm_list_budgets_apply_to_both_shapes_and_decoded_paths() -> Result<(), String> {
    let make = |n, object| {
        let items = vec!["apps/api"; n];
        let members = if object {
            serde_json::json!({"packages":items})
        } else {
            serde_json::json!(items)
        };
        serde_json::json!({"workspaces":members}).to_string()
    };
    for object in [false, true] {
        let source = make(4096, object);
        let result = graph(&[("package.json", &source), ("apps/api/package.json", "{}")])?;
        assert_eq!(result.workspaces[0].members, ["apps/api/package.json"]);
        assert!(graph(&[("package.json", &make(4097, object))]).is_err());
    }
    let escaped = r#"{"workspaces":{"packages":["apps/\u0061pi"],"nohoist":["**"]}}"#;
    let result = graph(&[("package.json", escaped), ("apps/api/package.json", "{}")])?;
    assert!(result.warnings.is_empty());
    assert_eq!(result.workspaces[0].members, ["apps/api/package.json"]);
    for raw in [
        r#"{"workspaces":{"packages":null}}"#,
        r#"{"workspaces":{"packages":{"packages":[]}}}"#,
        r#"{"workspaces":{"packages":[],"packages":[]}}"#,
        r#"{"workspaces":[42]}"#,
    ] {
        assert!(graph(&[("package.json", raw)]).is_err());
    }
    Ok(())
}

#[test]
fn glob_pruning_preserves_warnings_and_cannot_reduce_budget_charges() -> Result<(), String> {
    let npm = r#"{"workspaces":["absent/*","absent/*","!absent/*"]}"#;
    let result = graph(&[("package.json", npm)])?;
    assert_eq!(result.warnings.len(), 1);
    let cargo = "[workspace]\nmembers=['apps/*','apps/*']\nexclude=['apps/*','apps/*']";
    let result = graph(&[("Cargo.toml", cargo), ("apps/api/Cargo.toml", "")])?;
    assert!(result.warnings.is_empty());
    assert!(result.workspaces[0].members.is_empty());
    let over = serde_json::json!({"workspaces": vec!["apps/*"; 4097]});
    assert!(graph(&[("package.json", &over.to_string())]).is_err());
    Ok(())
}

#[test]
fn cargo_lists_reject_excess_before_selector_compilation() {
    for entries in ["'app',".repeat(4097), format!("'{}'", "x".repeat(517))] {
        let manifest = format!("[workspace]\nmembers=[{entries}]");
        assert!(graph(&[("Cargo.toml", &manifest)]).is_err());
    }
}

#[test]
fn npm_identity_collisions_are_scoped_to_selected_members() -> Result<(), String> {
    let root = r#"{"workspaces":["packages/*"]}"#;
    let first = r#"{"name":"shared"}"#;
    let escaped = r#"{"name":"sh\u0061red"}"#;
    let files = BTreeMap::from([
        ("package.json".into(), root.into()),
        ("packages/a/package.json".into(), first.into()),
        ("packages/b/package.json".into(), escaped.into()),
    ]);
    let group = changes("weekly", &["packages/a/package.json"]);
    let error = renovo::workspace::discover_for_plan(&files, &[group]).unwrap_err();
    assert_eq!(error, "duplicate npm workspace identity");
    let paths = ["packages/b/package.json"].into_iter();
    assert!(renovo::workspace::ensure_independent(&files, paths).is_err());

    let result = graph(&[
        (
            "a/package.json",
            r#"{"workspaces":["packages/*","!packages/b"]}"#,
        ),
        ("a/packages/a/package.json", first),
        ("a/packages/b/package.json", escaped),
        ("b/package.json", root),
        ("b/packages/c/package.json", first),
    ])?;
    assert!(result.warnings.is_empty());
    assert_eq!(result.workspaces.len(), 2);
    Ok(())
}

#[test]
fn npm_fallback_names_include_the_immediate_scope() -> Result<(), String> {
    let root = r#"{"workspaces":["*/cli"]}"#;
    for (directory, other) in [
        ("a/cli/package.json", "{}"),
        ("@team/cli/package.json", r#"{"name":"@team/cli"}"#),
    ] {
        let result = graph(&[
            ("package.json", root),
            (directory, "{}"),
            ("b/cli/package.json", other),
        ]);
        assert!(result.is_err());
    }
    let result = graph(&[
        ("package.json", root),
        ("@team/cli/package.json", "{}"),
        ("b/cli/package.json", "{}"),
    ])?;
    assert_eq!(result.workspaces[0].members.len(), 2);
    Ok(())
}

#[test]
fn conflicts_and_missing_workspace_inputs_are_explicit() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan};
    let files = BTreeMap::from([
        (
            "package.json".into(),
            r#"{"workspaces":["app/*","missing"]}"#.into(),
        ),
        ("app/a/package.json".into(), "{}".into()),
        ("app/a/package-lock.json".into(), "{}".into()),
        ("pnpm-lock.yaml".into(), "{}".into()),
    ]);
    let group = changes("weekly", &["app/a/package.json"]);
    let graph = discover_for_plan(&files, std::slice::from_ref(&group))?;
    let lock = graph.workspaces[0].shared_lock.as_ref().unwrap();
    assert_eq!(
        lock.conflicts,
        ["app/a/package-lock.json", "pnpm-lock.yaml"]
    );
    assert_eq!(
        lock.blockers,
        [
            Blocker::SharedResolutionDisabled,
            Blocker::MissingBaseLock,
            Blocker::IncompleteMembership,
            Blocker::ConflictingLocks
        ]
    );
    assert!(discover_for_plan(&files, &[group.clone(), group]).is_err());
    assert!(
        discover_for_plan(&files, &[])?.workspaces[0]
            .shared_lock
            .is_none()
    );
    Ok(())
}

#[test]
fn cargo_path_members_follow_inherited_aliases_and_transitive_edges() -> Result<(), String> {
    use renovo::workspace::{discover_for_plan, ensure_independent};
    let root = r#"[workspace]
members = ["apps/cli"]
exclude = ["libs/excluded"]
[workspace.dependencies]
alias = { package = "engine", path = "libs/core" }
unused = { path = "libs/unused" }
"#;
    let cli = r#"[dependencies]
alias.workspace = true
[dev-dependencies]
excluded = { path = "../../libs/excluded" }
"#;
    let core = "[target.'cfg(unix)'.build-dependencies]\nhelper={path='../helper'}";
    let helper = "[dev-dependencies]\nengine={path='../core'}";
    let mut files = BTreeMap::from([
        ("web/Cargo.toml".into(), root.into()),
        ("web/apps/cli/Cargo.toml".into(), cli.into()),
        ("web/libs/core/Cargo.toml".into(), core.into()),
        ("web/libs/helper/Cargo.toml".into(), helper.into()),
        ("web/libs/excluded/Cargo.toml".into(), String::new()),
        ("web/libs/unused/Cargo.toml".into(), String::new()),
    ]);
    let target = "web/libs/helper/Cargo.toml";
    let plan = discover_for_plan(&files, &[changes("weekly", &[target])])?;
    assert!(plan.warnings.is_empty());
    let workspace = &plan.workspaces[0];
    let cli = "web/apps/cli/Cargo.toml";
    let core = "web/libs/core/Cargo.toml";
    let expected = [cli, core, target];
    assert_eq!(workspace.members, expected);
    let lock = workspace.shared_lock.as_ref().unwrap();
    assert_eq!(lock.affected_groups["weekly"], [target]);
    assert!(ensure_independent(&files, [target].into_iter()).is_err());
    ensure_independent(&files, ["web/libs/excluded/Cargo.toml"].into_iter())?;
    files.remove(target);
    assert_eq!(
        discover(&files)?.warnings,
        ["web/libs/core/Cargo.toml: unresolved Cargo workspace path dependency"]
    );
    Ok(())
}

#[test]
fn cargo_root_path_members_stay_in_scope_and_reject_nested_owners() -> Result<(), String> {
    let project = "[workspace]\n[dependencies]\nlocal={path='./core/'}";
    let outside = "[workspace]\n[dependencies]\nparent={path='..'}";
    let result = graph(&[
        ("Cargo.toml", project),
        ("core/Cargo.toml", ""),
        ("fuzz/Cargo.toml", outside),
    ])?;
    assert!(result.warnings.is_empty());
    assert_eq!(result.workspaces[0].members, ["core/Cargo.toml"]);
    assert!(result.workspaces[1].members.is_empty());
    let nested = ("core/Cargo.toml", "[workspace]");
    assert!(graph(&[("Cargo.toml", project), nested]).is_err());
    for path in ["/absolute", "C:/invalid", ".git", "child/../.git/objects"] {
        let source = format!("[workspace]\n[dependencies]\nx={{path='{path}'}}");
        assert!(graph(&[("Cargo.toml", &source)]).is_err());
    }
    Ok(())
}

#[test]
fn cargo_inheritance_uses_the_owning_workspace_and_dependency_alias() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let root = "[workspace]\nmembers=['member']\n[workspace.dependencies]\n";
    let path = "app/member/Cargo.toml";
    let group = changes("weekly", &[path]);
    for section in [
        "dependencies",
        "build-dependencies",
        "dev-dependencies",
        "target.'cfg(unix)'.dev-dependencies",
    ] {
        let child = format!("[package]\nworkspace='..'\n[{section}]\napi.workspace=true");
        let mut files = BTreeMap::from([
            ("app/Cargo.toml".into(), format!("{root}widget='1'")),
            ("app/Cargo.lock".into(), String::new()),
            (path.into(), child),
            (
                "other/Cargo.toml".into(),
                "[workspace.dependencies]\napi='1'".into(),
            ),
        ]);
        let plan = discover_for_plan(&files, std::slice::from_ref(&group))?;
        assert_eq!(
            plan.warnings,
            ["app/member/Cargo.toml: unresolved Cargo workspace inheritance"]
        );
        let lock = plan.workspaces[0].shared_lock.as_ref().unwrap();
        assert!(lock.blockers.contains(&Blocker::IncompleteMembership));
        assert!(ensure_independent(&files, ["standalone/Cargo.toml"].into_iter()).is_err());
        let owner = format!("{root}api={{package='widget',version='1'}}");
        files.insert("app/Cargo.toml".into(), owner);
        let plan = discover_for_plan(&files, std::slice::from_ref(&group))?;
        assert!(plan.warnings.is_empty());
        let lock = plan.workspaces[0].shared_lock.as_ref().unwrap();
        assert_eq!(lock.blockers, [Blocker::SharedResolutionDisabled]);
    }
    Ok(())
}

#[test]
fn cargo_root_and_member_require_their_inherited_fields() -> Result<(), String> {
    let root = "[workspace]\nmembers=['child']\n[package]\nversion.workspace=true";
    let child = "[package]\nedition.workspace=true\n[lints]\nworkspace=true";
    let check = |owner: &str| graph(&[("Cargo.toml", owner), ("child/Cargo.toml", child)]);
    assert_eq!(check(root)?.warnings.len(), 2);
    let supplied = format!("{root}\n[workspace.package]\nversion='1.0.0'\nedition='2021'");
    assert_eq!(
        check(&supplied)?.warnings,
        ["child/Cargo.toml: unresolved Cargo workspace inheritance"]
    );
    let owner = format!("{supplied}\n[workspace.lints.rust]\nunsafe_code='forbid'");
    assert!(check(&owner)?.warnings.is_empty());
    let metadata = "[package.metadata]\nworkspace=true";
    assert!(graph(&[("Cargo.toml", metadata)])?.warnings.is_empty());
    Ok(())
}

#[test]
fn unresolved_cargo_inheritance_and_ambiguous_roots_fail_closed() -> Result<(), String> {
    for source in [
        "[dependencies]\nserde={workspace=true}",
        "[package]\nversion.workspace=true",
        "[target.'cfg(unix)'.dev-dependencies]\nwidget.workspace=true",
        "[lints]\nworkspace=true",
    ] {
        let g = graph(&[("app/Cargo.toml", source)])?;
        assert_eq!(g.warnings.len(), 1);
    }
    assert!(graph(&[("app/Cargo.toml", "[package]\nworkspace='..'\n[workspace]")]).is_err());
    assert!(graph(&[("app/Cargo.toml", "[package]\nworkspace='.'")]).is_err());
    assert!(graph(&[("package.json", r#"{"workspaces":null}"#)]).is_err());
    Ok(())
}

#[test]
fn pnpm_markers_block_nested_npm_lock_jobs_only_within_their_tree() -> Result<(), String> {
    use renovo::workspace::ensure_independent;
    let root = "app/package.json";
    let member = "app/packages/web/package.json";
    let sibling = "app-other/package.json";
    let cargo = "app/packages/web/Cargo.toml";
    for marker in ["pnpm-workspace.yaml", "pnpm-workspace.yml"] {
        let mut files = BTreeMap::from([
            (format!("app/{marker}"), "packages: ['packages/*']".into()),
            (root.into(), "{}".into()),
            (member.into(), "{}".into()),
            (sibling.into(), "{}".into()),
            (cargo.into(), "[package]".into()),
        ]);
        for file in [root, member] {
            assert!(ensure_independent(&files, [file].into_iter()).is_err());
        }
        ensure_independent(&files, [sibling, cargo].into_iter())?;
        files.insert(marker.into(), String::new());
        assert!(ensure_independent(&files, [sibling].into_iter()).is_err());
        ensure_independent(&files, [cargo].into_iter())?;
    }
    Ok(())
}

#[test]
fn competing_pnpm_marker_is_a_shared_lock_conflict() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan};
    let files = BTreeMap::from([
        ("package.json".into(), r#"{"workspaces":["web"]}"#.into()),
        ("web/package.json".into(), "{}".into()),
        ("package-lock.json".into(), "{}".into()),
        ("web/pnpm-workspace.yml".into(), String::new()),
    ]);
    let group = changes("weekly", &["web/package.json"]);
    let graph = discover_for_plan(&files, &[group])?;
    let lock = graph.workspaces[0].shared_lock.as_ref().unwrap();
    assert!(lock.blockers.contains(&Blocker::ConflictingLocks));
    assert_eq!(lock.conflicts, ["web/pnpm-workspace.yml"]);
    Ok(())
}

#[test]
fn shared_member_never_receives_a_direct_lock_candidate() {
    use renovo::lockfile::{batch::Release, native};
    let release: Release =
        serde_json::from_str(include_str!("../fixtures/npm/release.json")).unwrap();
    let files = BTreeMap::from([
        ("package.json".into(), r#"{"workspaces":["web"]}"#.into()),
        ("web/package.json".into(), "{}".into()),
        (
            "web/package-lock.json".into(),
            include_str!("../fixtures/npm/base.json").into(),
        ),
    ]);
    assert!(native::npm(&files, &[release]).is_err());
}

#[test]
fn shared_lock_reports_intermediate_and_outer_pnpm_markers_once() -> Result<(), String> {
    use renovo::workspace::discover_for_plan;

    let source = r#"{"workspaces":["packages/*"]}"#;
    let web = "app/packages/web/package.json";
    let files = BTreeMap::from([
        ("app/package.json".into(), source.into()),
        ("app/packages/api/package.json".into(), "{}".into()),
        (web.into(), "{}".into()),
        ("pnpm-workspace.yaml".into(), String::new()),
        ("app/packages/pnpm-workspace.yaml".into(), String::new()),
        ("app/packages/pnpm-workspace.yml".into(), String::new()),
        (
            "app/packages-other/pnpm-workspace.yml".into(),
            String::new(),
        ),
        ("app-other/pnpm-workspace.yaml".into(), String::new()),
    ]);
    let graph = discover_for_plan(&files, &[changes("weekly", &[web])])?;
    let lock = graph.workspaces[0].shared_lock.as_ref().unwrap();
    assert_eq!(
        lock.conflicts,
        [
            "app/packages/pnpm-workspace.yaml",
            "app/packages/pnpm-workspace.yml",
            "pnpm-workspace.yaml"
        ]
    );
    Ok(())
}

#[test]
fn noncanonical_locks_are_conflicts_without_changing_ownership() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan};
    let rust = "ui/CARGO.LOCK";
    let shrinkwrap = "ui/NPM-shrinkwrap.json";
    let marker = "ui/apps/PNPM-WORKSPACE.YML";
    let member = "ui/apps/web/YARN.LOCK";
    let sibling = "UI/apps/web/YARN.LOCK";
    let files = BTreeMap::from([
        ("ui/Cargo.toml".into(), "[workspace]".into()),
        (
            "ui/package.json".into(),
            r#"{"workspaces":["apps/*"]}"#.into(),
        ),
        ("ui/apps/web/package.json".into(), "{}".into()),
        ("ui/package-lock.json".into(), "{}".into()),
        (rust.into(), String::new()),
        (shrinkwrap.into(), String::new()),
        (marker.into(), String::new()),
        (member.into(), String::new()),
        (sibling.into(), String::new()),
    ]);
    let groups = [
        changes("locks", &[member, rust, shrinkwrap, sibling]),
        changes("catalog", &[marker]),
    ];
    let graph = discover_for_plan(&files, &groups)?;
    let [cargo, npm] = graph.workspaces.as_slice() else {
        panic!("expected Cargo and npm owners")
    };
    assert_eq!(cargo.lockfile, "ui/Cargo.lock");
    let cargo = cargo.shared_lock.as_ref().unwrap();
    assert_eq!(cargo.affected_groups["locks"], [rust]);
    assert!(cargo.blockers.contains(&Blocker::MissingBaseLock));
    assert_eq!(cargo.conflicts, [rust]);
    assert_eq!(npm.lockfile, "ui/package-lock.json");
    let npm = npm.shared_lock.as_ref().unwrap();
    assert_eq!(npm.affected_groups["locks"], [shrinkwrap, member]);
    assert_eq!(npm.affected_groups["catalog"], [marker]);
    assert_eq!(npm.conflicts, [shrinkwrap, marker, member]);
    assert!(npm.blockers.contains(&Blocker::ConflictingLocks));
    assert!(!npm.blockers.contains(&Blocker::MissingBaseLock));
    Ok(())
}

#[test]
fn linked_lock_updates_keep_their_manager_and_group_scope() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let node = "ui/package-lock.json";
    let rust = "ui/Cargo.lock";
    let other = "ui/libs/tool/yarn.lock";
    let root = r#"{"workspaces":["libs/*"]}"#;
    let files = BTreeMap::from([
        ("ui/Cargo.toml".into(), "[workspace]".into()),
        ("ui/package.json".into(), root.into()),
        ("ui/libs/tool/package.json".into(), "{}".into()),
        (node.into(), "{}".into()),
        (rust.into(), String::new()),
        (other.into(), String::new()),
    ]);
    let groups = [
        changes("tools", &[node, rust, node]),
        changes("secondary", &[other]),
    ];
    let result = discover_for_plan(&files, &groups)?;
    let cargo = result.workspaces[0].shared_lock.as_ref().unwrap();
    let npm = result.workspaces[1].shared_lock.as_ref().unwrap();
    assert_eq!(cargo.affected_groups.len(), 1);
    assert_eq!(cargo.affected_groups["tools"], [rust]);
    assert_eq!(npm.affected_groups["tools"], [node]);
    assert_eq!(npm.affected_groups["secondary"], [other]);
    assert_eq!(npm.conflicts, [other]);
    assert!(npm.blockers.contains(&Blocker::ConflictingLocks));
    for path in [node, rust, other, "ui/libs/tool/npm-shrinkwrap.json"] {
        assert!(ensure_independent(&files, [path].into_iter()).is_err());
    }
    let separate = ["ui/libs/tool/Cargo.lock", "ui-other/yarn.lock"];
    ensure_independent(&files, separate.into_iter())?;
    Ok(())
}

#[test]
fn cargo_rejects_duplicate_package_names_only_within_one_owner() -> Result<(), String> {
    let root = "[workspace]\nmembers=['cli']";
    let cli = "[package]\nname='tool'\n[dependencies]\ncore={path='../core'}";
    let core = r#"[package]
name = "t\u006fol"
version = "2.0.0"
"#;
    let check = |manifest: &str| {
        graph(&[
            ("Cargo.toml", manifest),
            ("cli/Cargo.toml", cli),
            ("core/Cargo.toml", core),
            ("other/Cargo.toml", "[workspace]\n[package]\nname='tool'"),
        ])
    };
    let failure = check(root).unwrap_err();
    assert_eq!(failure, "duplicate Cargo workspace identity");
    let excluded = format!("{root}\nexclude=['core']");
    assert!(check(&excluded)?.warnings.is_empty());
    let conflicting = format!("{excluded}\n[package]\nname='tool'");
    assert!(check(&conflicting).is_err());
    Ok(())
}

#[test]
fn pnpm_package_lists_route_members_and_root_to_one_lock() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let root = "site/package.json";
    let marker = "site/pnpm-workspace.yaml";
    let lock = "site/pnpm-lock.yaml";
    let app = "site/apps/web/package.json";
    let docs = "site/apps/docs/package.json";
    for yaml in [
        "packages:\n  - 'apps/*'\n  - '!apps/docs'\n",
        "packages: ['apps/*', '!apps/docs']",
        "packages: # all\n  - 'apps/*' # include\n  - '!apps/docs' # ignore\n",
        "catalog:\n  react: 18.0.0\npackages: ['apps/*', '!apps/docs',] # selected\n",
        "packages: ['apps/*', '!apps/docs']\ncatalog:\n  react: '^18.0.0'\n  '@s/n': 1.0.0",
    ] {
        let files = BTreeMap::from([
            (marker.into(), yaml.into()),
            (root.into(), "{}".into()),
            (
                lock.into(),
                "lockfileVersion: '9.0'\n\nimporters:\n\n  .: {}\n\n  apps/web: {}\n".into(),
            ),
            (app.into(), "{}".into()),
            (docs.into(), "{}".into()),
        ]);
        let updates = changes("all", &[root, app, docs, marker, lock]);
        let plan = discover_for_plan(&files, &[updates])?;
        assert!(plan.warnings.is_empty());
        let owner = &plan.workspaces[0];
        assert_eq!(owner.manager, "pnpm");
        assert_eq!(owner.lockfile, lock);
        assert_eq!(owner.members, [app]);
        let shared = owner.shared_lock.as_ref().unwrap();
        assert_eq!(shared.blockers, [Blocker::SharedResolutionDisabled]);
        assert_eq!(shared.affected_groups["all"], [app, root, lock, marker]);
        assert!(ensure_independent(&files, [docs].into_iter()).is_err());
    }
    Ok(())
}

#[test]
fn pnpm_root_policy_preserves_ownership_without_enabling_jobs() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let marker = "pnpm-workspace.yaml";
    let root = "package.json";
    let child = "apps/web/package.json";
    let policy = "minimumReleaseAge: 10080\nminimumReleaseAgeStrict: true\nstrictDepBuilds: true\ntrustPolicy: no-downgrade\nblockExoticSubdeps: true\n";
    for (packages, expected) in [
        ("packages:\n- \".\"\n", vec![root]),
        (
            "packages: ['apps/*']\ncatalog:\n  a: 1.0.0\n",
            vec![child, root],
        ),
    ] {
        let files = BTreeMap::from([
            (marker.into(), format!("{packages}{policy}")),
            (root.into(), "{}".into()),
            (child.into(), "{}".into()),
        ]);
        let plan = discover_for_plan(&files, &[changes("all", &[root, child])])?;
        assert!(plan.warnings.is_empty());
        let owner = &plan.workspaces[0];
        assert_eq!(owner.manager, "pnpm");
        assert_eq!(owner.lockfile, "pnpm-lock.yaml");
        let lock = owner.shared_lock.as_ref().unwrap();
        assert_eq!(lock.affected_groups["all"], expected);
        assert_eq!(
            lock.blockers,
            [Blocker::SharedResolutionDisabled, Blocker::MissingBaseLock]
        );
        for path in [root, child] {
            assert!(ensure_independent(&files, [path].into_iter()).is_err());
        }
    }
    for tail in [
        "minimumReleaseAge: 10080",
        "minimumReleaseAgeStrict: true",
        "strictDepBuilds: true",
        "trustPolicy: no-downgrade",
        "blockExoticSubdeps: true",
        "allowBuilds:\n  foo: true",
        "sharedWorkspaceLockfile: false",
    ] {
        let yaml = format!("packages: ['.']\n{policy}{tail}");
        assert!(
            graph(&[(marker, &yaml), (root, "{}")])?
                .workspaces
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn unsupported_pnpm_yaml_remains_a_lock_guard() -> Result<(), String> {
    for source in [
        "packages: *external",
        "packages: ['apps/*']\nminimumReleaseAge: +100",
        "packages: ['apps/*']\nminimumReleaseAge: 010",
        "packages: ['apps/*']\nminimumReleaseAge: 4294967296",
        "packages: ['apps/*']\nstrictDepBuilds: *alias",
        "packages: ['apps/*']\nminimumReleaseAgeStrict: [true]",
        "packages: ['apps/*']\ntrustPolicy: no-downgrade\n  nested: true",
        "packages: ['apps/* # not a comment']",
        "packages: ['apps/*']#not-a-comment",
        "packages: ['apps/*']\ncatalog:\n  react: *anchor",
        "packages: ['apps/*']\ncatalog:\n  react: 1.0.0\n  'react': 2.0.0",
        "packages: ['apps/*']\ncatalog:\n  react: 1.0.0\nsharedWorkspaceLockfile: false",
        "catalog:\n  a: 1.0.0\npackages: ['apps/*']\ncatalog:\n  b: 2.0.0",
        "packages: ['apps/*']\ncatalog:\n  react: 1.0.0\n    nested: 2.0.0",
        "packages: ['apps/*']\nsharedWorkspaceLockfile: false",
        "packages: ['apps/*', '!apps/*', 'apps/web']",
        "packages:\n  - !unquoted\n",
    ] {
        let files = BTreeMap::from([
            ("pnpm-workspace.yaml".into(), source.into()),
            ("package.json".into(), "{}".into()),
            ("apps/web/package.json".into(), "{}".into()),
        ]);
        assert!(discover(&files)?.workspaces.is_empty());
        let paths = ["apps/web/package.json"].into_iter();
        assert!(renovo::workspace::ensure_independent(&files, paths).is_err());
    }
    Ok(())
}

#[test]
fn sole_bun_or_yarn_lock_owns_package_manifest_changes() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let manifest = r#"{"workspaces":["packages/*"]}"#;
    let app = "web/packages/app/package.json";
    for (manager, path) in [
        ("yarn", "web/yarn.lock"),
        ("bun", "web/bun.lock"),
        ("bun", "web/bun.lockb"),
    ] {
        let mut files = BTreeMap::from([
            ("web/package.json".into(), manifest.into()),
            (app.into(), "{}".into()),
            (path.into(), String::new()),
        ]);
        let groups = [changes("member", &[app]), changes("lock", &[path])];
        let plan = discover_for_plan(&files, &groups)?;
        let owner = &plan.workspaces[0];
        assert_eq!(owner.manager, manager);
        assert_eq!(owner.lockfile, path);
        let lock = owner.shared_lock.as_ref().unwrap();
        let mut expected = vec![Blocker::SharedResolutionDisabled];
        if manager == "yarn" {
            expected.push(Blocker::UnverifiedYarnWorkspace);
        }
        assert_eq!(lock.blockers, expected);
        assert_eq!(lock.affected_groups["lock"], [path]);
        assert_eq!(lock.affected_groups["member"], [app]);
        assert!(ensure_independent(&files, [app].into_iter()).is_err());
        files.insert("web/package-lock.json".into(), "{}".into());
        let mixed = discover_for_plan(&files, &groups)?;
        let owner = &mixed.workspaces[0];
        assert_eq!(owner.manager, "npm");
        let lock = owner.shared_lock.as_ref().unwrap();
        assert_eq!(lock.conflicts, [path]);
        assert!(lock.blockers.contains(&Blocker::ConflictingLocks));
    }
    Ok(())
}

#[test]
fn pnpm_virtual_roots_do_not_invent_a_package_manifest() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan};
    let marker = "projects/pnpm-workspace.yaml";
    let app = "projects/apps/cli/package.json";
    let manifest = "packages:\n- 'apps/*'\n";
    let files = BTreeMap::from([
        (marker.into(), manifest.into()),
        (app.into(), "{}".into()),
        ("other/package.json".into(), "{}".into()),
    ]);
    let plan = discover_for_plan(&files, &[changes("all", &[app, marker])])?;
    assert!(plan.warnings.is_empty());
    let owner = &plan.workspaces[0];
    assert_eq!(owner.manifest, marker);
    assert_eq!(owner.members, [app]);
    assert_eq!(owner.lockfile, "projects/pnpm-lock.yaml");
    let shared = owner.shared_lock.as_ref().unwrap();
    assert!(shared.blockers.contains(&Blocker::MissingBaseLock));
    assert_eq!(shared.affected_groups["all"], [app, marker]);
    Ok(())
}

#[test]
fn member_lock_combinations_preserve_conflict_order_and_scope() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan};
    let member = "apps/web/package.json";
    let root = r#"{"workspaces":["apps/web"]}"#;
    let inputs = [
        "apps/web/bun.lock",
        "apps/web/bun.lockb",
        "apps/web/npm-shrinkwrap.json",
        "apps/web/package-lock.json",
        "apps/web/pnpm-lock.yaml",
        "apps/web/yarn.lock",
        "pnpm-workspace.yml",
    ];
    let groups = [changes("weekly", &[member])];
    for bits in 0..(1 << inputs.len()) {
        let mut files = BTreeMap::from([
            ("package.json".into(), root.into()),
            ("package-lock.json".into(), "{}".into()),
            (member.into(), "{}".into()),
            ("apps/web/Cargo.lock".into(), String::new()),
            ("apps/other/yarn.lock".into(), String::new()),
        ]);
        let mut expected = Vec::new();
        for (index, &path) in inputs.iter().enumerate() {
            if bits & (1 << index) != 0 {
                files.insert(path.to_owned(), String::new());
                expected.push(path);
            }
        }
        let graph = discover_for_plan(&files, &groups)?;
        let lock = graph.workspaces[0].shared_lock.as_ref().unwrap();
        assert_eq!(lock.conflicts, expected);
        let blocked = lock.blockers.contains(&Blocker::ConflictingLocks);
        assert_eq!(blocked, bits != 0);
    }
    Ok(())
}

#[test]
fn cargo_defaults_validate_final_ownership_without_narrowing_the_lock() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan};
    let root = "pkg/Cargo.toml";
    let cli = "pkg/apps/cli/Cargo.toml";
    let engine = "pkg/libs/core/Cargo.toml";
    let helper = "pkg/libs/helper/Cargo.toml";
    let mut files = BTreeMap::from([
        ("pkg/Cargo.lock".into(), String::new()),
        (
            cli.into(),
            "[package]\nname='cli'\n[dependencies]\nengine.workspace=true".into(),
        ),
        (
            engine.into(),
            "[package]\nname='engine'\n[build-dependencies]\nhelper={path='../helper'}".into(),
        ),
        (helper.into(), "[package]\nname='helper'".into()),
        (
            "pkg/libs/unused/Cargo.toml".into(),
            "[package]\nname='unused'".into(),
        ),
        ("pkg/apps/docs/README.md".into(), String::new()),
        ("pkg/apps/README.md".into(), String::new()),
        ("pkg-other/apps/spare/Cargo.toml".into(), "[package]".into()),
    ]);
    let groups = [changes("tools", &[cli, helper])];
    for (members, defaults, valid) in [
        ("apps/cli", "[]", true),
        ("apps/cli", "['.']", true),
        ("apps/cli", "['apps/c*']", true),
        ("apps/cli", "['apps/README.md']", true),
        ("apps/cli", "['apps/R*']", true),
        ("apps/cli", "['libs/core', './libs/helper/']", true),
        ("apps/cli", "['libs/*']", false),
        ("apps/cli", "['libs/unused']", false),
        ("apps/cli", "['apps/*']", false),
        ("apps/cli", "['apps/docs']", false),
        ("apps/cli", "['apps/missing']", false),
        ("apps/cli", "['apps/missing*']", false),
        ("apps/*", "['apps/*']", true),
        ("apps/*", "['apps/docs']", true),
        ("apps/*", "['apps/cli','libs/core']", true),
    ] {
        let doc = format!(
            "[workspace]\nmembers=['{members}']\nexclude=['apps/docs']\ndefault-members={defaults}\n[workspace.dependencies]\nengine={{path='libs/core'}}"
        );
        files.insert(root.into(), doc);
        let graph = discover_for_plan(&files, &groups)?;
        let owner = &graph.workspaces[0];
        assert_eq!(owner.members, [cli, engine, helper]);
        let lock = owner.shared_lock.as_ref().unwrap();
        assert_eq!(lock.affected_groups["tools"], [cli, helper]);
        assert!(lock.blockers.contains(&Blocker::SharedResolutionDisabled));
        assert_eq!(
            lock.blockers.contains(&Blocker::IncompleteMembership),
            !valid
        );
        if valid {
            assert!(graph.warnings.is_empty(), "{members} {defaults}");
        } else {
            assert_eq!(
                graph.warnings,
                ["pkg/Cargo.toml: unresolved Cargo default member"]
            );
        }
    }
    Ok(())
}

#[test]
fn cargo_default_patterns_share_declaration_and_matching_limits() {
    let extra = "'x',".repeat(4096);
    for value in ["'x'", "[false]", "['../x']", &format!("[{extra}]")] {
        let source = format!("[workspace]\nmembers=['x']\ndefault-members={value}");
        assert!(graph(&[("Cargo.toml", &source), ("x/Cargo.toml", "[package]")]).is_err());
    }
}

#[test]
fn cargo_partial_wildcard_inventory_blocks_shared_and_independent_jobs() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let member = "web/apps/a/Cargo.toml";
    let source = "[workspace]\nmembers=['./apps/*/']\nexclude=['apps/docs']";
    let mut files = BTreeMap::from([
        ("web/Cargo.toml".into(), source.into()),
        (member.into(), "[package]".into()),
        ("web/apps/a/src/lib.rs".into(), String::new()),
        ("web/apps/docs/README.md".into(), String::new()),
        ("web/apps/README.md".into(), String::new()),
        ("web/apps-other/spare/README.md".into(), String::new()),
    ]);
    let groups = [changes("tooling", &[member])];
    assert!(discover_for_plan(&files, &groups)?.warnings.is_empty());
    files.insert("web/apps/spare/src/lib.rs".into(), String::new());
    let plan = discover_for_plan(&files, &groups)?;
    let missing = "web/Cargo.toml: missing Cargo workspace member manifest";
    assert_eq!(plan.warnings, [missing]);
    let owner = &plan.workspaces[0];
    assert_eq!(owner.members, [member]);
    let lock = owner.shared_lock.as_ref().unwrap();
    assert!(lock.blockers.contains(&Blocker::IncompleteMembership));
    let paths = ["independent/Cargo.toml"].into_iter();
    assert!(ensure_independent(&files, paths).is_err());
    files.insert("web/apps/spare/Cargo.toml".into(), "[package]".into());
    assert!(discover(&files)?.warnings.is_empty());
    Ok(())
}

#[test]
fn pnpm_catalog_updates_reach_every_related_owner_once() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan};
    let marker = "app/pnpm-workspace.yaml";
    let middle = "app/site/apps/pnpm-workspace.yml";
    let manifest = r#"{"workspaces":["apps/*"]}"#;
    let files = BTreeMap::from([
        (marker.into(), "catalog:\n  widget: 1.0.0".into()),
        (middle.into(), "catalog:\n  widget: 1.0.0".into()),
        ("app/Cargo.toml".into(), "[workspace]".into()),
        ("app/site/package.json".into(), manifest.into()),
        ("app/site/apps/a/package.json".into(), "{}".into()),
        ("app/site/apps/b/package.json".into(), "{}".into()),
        ("app/web/package.json".into(), manifest.into()),
        ("app/web/apps/a/package.json".into(), "{}".into()),
        ("other/package.json".into(), manifest.into()),
        ("other/apps/a/package.json".into(), "{}".into()),
    ]);
    let groups = [
        changes("catalog", &[marker, middle, marker]),
        changes("inner", &[middle]),
    ];
    let graph = discover_for_plan(&files, &groups)?;
    let [cargo, site, web, other] = graph.workspaces.as_slice() else {
        panic!("expected independent owners");
    };
    assert!(cargo.shared_lock.is_none() && other.shared_lock.is_none());
    let site = site.shared_lock.as_ref().unwrap();
    assert_eq!(site.affected_groups["catalog"], [marker, middle]);
    assert_eq!(site.affected_groups["inner"], [middle]);
    assert_eq!(site.conflicts, [marker, middle]);
    assert!(site.blockers.contains(&Blocker::ConflictingLocks));
    let web = web.shared_lock.as_ref().unwrap();
    assert_eq!(web.affected_groups.len(), 1);
    assert_eq!(web.affected_groups["catalog"], [marker]);
    assert_eq!(web.conflicts, [marker]);
    Ok(())
}

#[test]
fn readme_only_directories_differ_between_npm_and_cargo_wildcards() -> Result<(), String> {
    let files = [
        ("package.json", r#"{"workspaces":["apps/*"]}"#),
        ("apps/a/package.json", "{}"),
        ("apps/spare/README.md", "No manifest"),
        ("Cargo.toml", "[workspace]\nmembers=['apps/*']"),
        ("apps/a/Cargo.toml", "[package]"),
    ];
    let npm = graph(&files[..3])?;
    assert!(npm.warnings.is_empty());
    let mixed = graph(&files)?;
    let warning = "Cargo.toml: missing Cargo workspace member manifest";
    assert_eq!(mixed.warnings, [warning]);
    assert_eq!(mixed.workspaces[0].members, ["apps/a/Cargo.toml"]);
    assert_eq!(mixed.workspaces[1], npm.workspaces[0]);
    Ok(())
}

#[test]
fn npm_shrinkwrap_precedence_keeps_shared_jobs_blocked() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};
    let root = "web/package.json";
    let app = "web/apps/client/package.json";
    let shrinkwrap = "web/npm-shrinkwrap.json";
    let secondary = "web/package-lock.json";
    let yarn = "web/yarn.lock";
    let mut files = BTreeMap::from([
        (root.into(), r#"{"workspaces":["apps/*"]}"#.into()),
        (app.into(), "{}".into()),
        (shrinkwrap.into(), "{}".into()),
    ]);
    let groups = [changes("tools", &[app, shrinkwrap])];
    for conflicts in [vec![], vec![secondary], vec![secondary, yarn]] {
        for path in &conflicts {
            files.insert((*path).into(), String::new());
        }
        let plan = discover_for_plan(&files, &groups)?;
        let owner = &plan.workspaces[0];
        assert_eq!(owner.manager, "npm");
        assert_eq!(owner.lockfile, shrinkwrap);
        let lock = owner.shared_lock.as_ref().unwrap();
        assert_eq!(lock.affected_groups["tools"], [app, shrinkwrap]);
        let mut expected = vec![Blocker::SharedResolutionDisabled];
        if !conflicts.is_empty() {
            expected.push(Blocker::ConflictingLocks);
        }
        assert_eq!(lock.blockers, expected);
        assert_eq!(lock.conflicts, conflicts);
        for path in [root, app, shrinkwrap, secondary, yarn] {
            assert!(ensure_independent(&files, [path].into_iter()).is_err());
        }
    }
    Ok(())
}

#[test]
fn independent_npm_inputs_reject_shrinkwrap_in_their_own_directory() -> Result<(), String> {
    use renovo::workspace::ensure_independent;
    let files = BTreeMap::from([
        ("npm-shrinkwrap.json".into(), "{}".into()),
        ("web/NPM-SHRINKWRAP.JSON".into(), "{}".into()),
    ]);
    for path in [
        "package.json",
        "package-lock.json",
        "web/package.json",
        "web/package-lock.json",
    ] {
        assert!(ensure_independent(&files, [path].into_iter()).is_err());
    }
    let unrelated = [
        "web/Cargo.toml",
        "web/child/package.json",
        "web-other/package.json",
    ];
    ensure_independent(&files, unrelated.into_iter())
}

#[test]
fn mixed_lock_inventory_distinguishes_manifest_review_from_npm_jobs() -> Result<(), String> {
    use renovo::{publish, workspace::ensure_independent};
    let path = "app/ui/package.json";
    let manifest = r#"{"dependencies":{"widget":"1.0.0"}}"#;
    let group = changes("tools", &[path]);
    let base = "a".repeat(40);
    let mut files = BTreeMap::from([(path.to_string(), manifest.to_string())]);
    let patch = publish::reconstruct(&group, &files)?;
    let check = |files: &BTreeMap<String, String>| {
        let mut actual = changes("tools", &[path]);
        if files.contains_key("app/ui/bun.lock") || files.contains_key("app/ui/bun.lockb") {
            actual.updates[0].dep.manager = "bun".into();
        }
        publish::validate(&actual, files, &patch, &base, &base)
    };
    for name in ["yarn.lock", "pnpm-lock.yaml", "bun.lock", "bun.lockb"] {
        let other = format!("app/ui/{name}");
        files.insert(other.clone(), String::new());
        check(&files)?;
        assert!(ensure_independent(&files, [path].into_iter()).is_err());
        files.insert("app/ui/package-lock.json".into(), "{}".into());
        assert!(check(&files).is_err());
        files.remove(&other);
        check(&files)?;
        ensure_independent(&files, [path].into_iter())?;
        files.remove("app/ui/package-lock.json");
    }
    files.insert("app/ui/yarn.lock".into(), String::new());
    files.insert("app/ui/bun.lock".into(), String::new());
    assert!(check(&files).is_err());
    files.remove("app/ui/yarn.lock");
    files.insert("app/u/pnpm-workspace.yaml".into(), String::new());
    check(&files)?;
    files.insert("app/pnpm-workspace.yml".into(), String::new());
    assert!(check(&files).is_err());
    Ok(())
}

#[test]
fn pnpm_importer_inventory_distinguishes_virtual_and_package_roots() -> Result<(), String> {
    use renovo::workspace::{Blocker, discover_for_plan, ensure_independent};

    let cli = "site/apps/cli/package.json";
    let library = "site/apps/lib/package.json";
    let marker = "site/pnpm-workspace.yaml";
    let path = "site/pnpm-lock.yaml";
    let header = "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n\n";
    // Offline pnpm links do not require a packages or snapshots section.
    let apps = "  apps/cli:\n    dependencies:\n      lib:\n        specifier: workspace:*\n        version: link:../lib\n\n  apps/lib: {}\n";
    let root = "  .: {}\n\n";
    let tool = "---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: 12.30.1\n        version: 12.30.1\n\npackages:\n\n  pnpm@12.30.1:\n    hasBin: true\n\nsnapshots:\n\n  pnpm@12.30.1: {}\n\n---\n";
    let check = |package: bool, lock: String, valid: bool| -> Result<(), String> {
        let mut files = BTreeMap::from([
            (marker.into(), "packages: ['apps/*']".into()),
            (path.into(), lock),
            (
                cli.into(),
                r#"{"name":"cli","dependencies":{"lib":"workspace:*"}}"#.into(),
            ),
            (library.into(), r#"{"name":"lib"}"#.into()),
            ("site/extra/package.json".into(), "{}".into()),
        ]);
        if package {
            files.insert(
                "site/package.json".into(),
                r#"{"name":"site","packageManager":"pnpm@12.30.1"}"#.into(),
            );
        }
        let plan = discover_for_plan(&files, &[changes("all", &[cli])])?;
        let shared = plan.workspaces[0].shared_lock.as_ref().unwrap();
        assert_eq!(shared.affected_groups["all"], [cli]);
        let mut expected = vec![Blocker::SharedResolutionDisabled];
        if !valid {
            expected.push(Blocker::UnverifiedPnpmImporters);
        }
        assert_eq!(shared.blockers, expected);
        assert!(ensure_independent(&files, [cli].into_iter()).is_err());
        Ok(())
    };
    check(false, format!("{header}{apps}"), true)?;
    check(false, format!("{header}{root}{apps}"), false)?;
    check(true, format!("{header}{root}{apps}"), true)?;
    check(true, format!("{header}{apps}"), false)?;
    check(true, format!("{tool}{header}{root}{apps}"), true)?;
    check(true, format!("{tool}{header}{apps}"), false)?;
    check(
        true,
        format!("{}{header}{root}{apps}", tool.replace("12.30.1", "12.30.2")),
        false,
    )?;
    for stale in [
        tool.replacen("pnpm@12.30.1:", "pnpm@12.30.2:", 1),
        tool.replace("pnpm@12.30.1: {}", "pnpm@12.30.2: {}"),
    ] {
        check(true, format!("{stale}{header}{root}{apps}"), false)?;
    }
    let good = format!("{header}{root}{apps}");
    check(true, good.replace("apps/lib:", "'apps/lib':"), true)?;
    for stale in [
        String::new(),
        good.replace("9.0", "6.0"),
        good.replace("  apps/lib: {}", ""),
        good.replace("  apps/lib: {}", "  apps/lib:"),
        good.replace("  apps/lib: {}", "    apps/lib: {}"),
        good.replace("apps/lib:", "site/apps/lib:"),
        good.replace("apps/lib:", "apps/../lib:"),
        good.replace("apps/lib:", "extra:"),
        format!("{good}  extra: {{}}\n"),
        format!("{good}  'apps/lib': {{}}\n"),
        format!("{good}importers:\n  .: {{}}\n"),
        format!("{good}---\n{good}"),
    ] {
        check(true, stale, false)?;
    }
    Ok(())
}

#[test]
fn colocated_manifests_share_the_comparison_budget() -> Result<(), String> {
    // Exactly 4,000 x 1,000. Even a manifest of another ecosystem must
    // still consume the common admission budget.
    let declaration = serde_json::json!({"workspaces": vec!["apps/n0"; 4000]});
    let mut files = BTreeMap::from([
        ("package.json".into(), declaration.to_string()),
        ("Cargo.toml".into(), "[workspace]".into()),
    ]);
    for i in 0..499 {
        files.insert(format!("apps/n{i}/package.json"), "{}".into());
        files.insert(format!("apps/n{i}/Cargo.toml"), String::new());
    }
    let graph = discover(&files)?;
    assert!(graph.warnings.is_empty());
    assert!(graph.workspaces[0].members.is_empty());
    assert_eq!(graph.workspaces[1].members, ["apps/n0/package.json"]);
    files.insert("extra/Cargo.toml".into(), String::new());
    assert_eq!(
        discover(&files).unwrap_err(),
        "workspace matching budget exceeded"
    );
    Ok(())
}
