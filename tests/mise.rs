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
