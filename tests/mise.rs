//! Offline mise pins and local or monorepo ownership of companion locks.
use renovo::{Group, Update, providers, publish};
use std::collections::BTreeMap;

#[test]
fn lock_scope_uses_complete_directory_segments() -> Result<(), String> {
    let path = "service/app/.mise.toml";
    let manifest = "[tools]\nnode='22.1.0'\n";
    let deps = providers::extract(path, manifest)?;
    let [dep] = deps.as_slice() else {
        return Err("missing node".into());
    };
    let group = Group {
        name: "weekly".into(),
        updates: vec![Update {
            dep: dep.clone(),
            next: "22.1.1".into(),
        }],
    };
    for (lock, allowed) in [
        ("mise.lock", false),
        (".config/mise.lock", false),
        ("service/mise.lock", false),
        ("service/.config/mise.lock", false),
        ("service/app/mise.lock", false),
        ("service/app/MISE.LOCK", false),
        ("service/app2/mise.lock", true),
        ("service/ap/mise.lock", true),
        ("service/ap.config/mise.lock", true),
        ("services/.config/mise.lock", true),
        ("service/app/nested/mise.lock", true),
        ("service/app/mise.test.lock", true),
    ] {
        let files = BTreeMap::from([
            (path.to_owned(), manifest.to_owned()),
            (lock.to_owned(), String::new()),
        ]);
        assert_eq!(
            publish::reconstruct(&group, &files).is_ok(),
            allowed,
            "{lock}"
        );
        assert_eq!(
            publish::check_plan(&group, &files, &Default::default()).is_ok(),
            allowed,
            "{lock}"
        );
    }
    Ok(())
}

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn inline_and_single_element_nodes_are_tool_declarations() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/mise-profile.json"),
        "toolchain",
        2,
        2,
    )
}

#[test]
fn node_selection_does_not_guess_between_versions_or_backends() -> Result<(), String> {
    let path = "mise.toml";
    let source = "[tools]\r\nnode = [ { version = '22.1.0' } ] # keep 22.1.0\r\n";
    let deps = providers::extract(path, source)?;
    let [dep] = deps.as_slice() else {
        return Err("expected one node".into());
    };
    assert_eq!(dep.name, "node");
    assert_eq!(dep.datasource, "node-version");
    let mut update = Update {
        dep: dep.clone(),
        next: "22.1.1".into(),
    };
    assert_eq!(
        providers::edit(source, &update)?,
        source.replacen("22.1.0", "22.1.1", 1)
    );
    for selector in [
        "[]",
        "['22.1.0','24.0.0']",
        "[{version='22.1.0'},'22.1.0']",
        "{ version = '22.1.0', version_prefix = 'v' }",
        "{version='latest'}",
        "['22']",
        "['22.1.0+build']",
        "[['22.1.0']]",
        "{ version = 'ref:main' }",
        r#"[ "22.1.\u0030" ]"#,
    ] {
        let changed = format!("[tools]\nnode = {selector}\n");
        assert!(providers::extract(path, &changed)?.is_empty(), "{selector}");
        assert!(providers::edit(&changed, &update).is_err());
    }
    assert!(providers::extract(path, &format!("{source}nodejs='22.1.0'\n")).is_err());
    assert!(
        providers::extract(path, &format!("{source}[tasks.setup]\nrun='ignored'\n"))?.is_empty()
    );
    assert!(providers::extract(".prototools", "node = { version = '22.1.0' }")?.is_empty());
    update.next = "22.1.1+build".into();
    assert!(providers::edit(source, &update).is_err());
    Ok(())
}
