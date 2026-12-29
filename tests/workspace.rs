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
