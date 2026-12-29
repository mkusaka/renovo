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
            "web/packages/nested/ui/package.json"
        ]
    );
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
        "foo/{a,b}",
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
        ("Cargo.toml".into(), "[workspace]\nmembers=['app/*']".into()),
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
