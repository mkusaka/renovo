use renovo::{Dependency, Group, Update, custom::CustomManagers, publish};
use std::collections::BTreeMap;

#[test]
fn dry_check_replays_every_edit_and_only_retains_borrowed_paths() -> Result<(), String> {
    let files: BTreeMap<_, _> = ["a/package.json", "b/package.json"]
        .into_iter()
        .map(|path| {
            (
                String::from(path),
                String::from(r#"{"dependencies":{"one":"1.0.0","two":"1.0.0"}}"#),
            )
        })
        .collect();
    let updates = files
        .keys()
        .flat_map(|path| {
            ["one", "two"].map(|name| Update {
                dep: Dependency {
                    file: path.clone(),
                    name: name.into(),
                    manager: "npm".into(),
                    datasource: "npm".into(),
                    current: "1.0.0".into(),
                },
                next: "1.1.0".into(),
            })
        })
        .collect();
    let mut group = Group {
        name: "all".into(),
        updates,
    };
    let check = |g: &Group| {
        publish::check_plan(g, &files, &CustomManagers::default())
            .map(|v| v.into_iter().map(String::from).collect::<Vec<_>>())
    };
    assert_eq!(
        check(&group)?,
        publish::reconstruct(&group, &files)?
            .into_keys()
            .collect::<Vec<_>>()
    );
    group.updates.swap(1, 2);
    assert!(check(&group).is_err());
    assert!(publish::reconstruct(&group, &files).is_ok());
    group.updates.swap(1, 2);
    group.updates[3].dep.current = "0.1.0".into();
    assert!(check(&group).is_err());
    group.updates[3] = group.updates[2].clone();
    assert!(check(&group).is_err());
    group.updates.clear();
    assert!(check(&group).is_err());
    Ok(())
}
