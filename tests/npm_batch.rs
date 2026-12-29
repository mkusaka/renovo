//! The optimized dry run must agree with independent publication replay.
use renovo::{Dependency, Group, Update, custom::CustomManagers, publish};
use std::collections::BTreeMap;

fn plan(file: &str) -> Group {
    Group {
        name: "batch".into(),
        updates: ["one", "two"]
            .map(|name| Update {
                dep: Dependency {
                    manager: "npm".into(),
                    datasource: "npm".into(),
                    file: file.into(),
                    name: name.into(),
                    current: "1.0.0".into(),
                },
                next: "111.22.333".into(),
            })
            .into(),
    }
}

fn compare(body: &str, group: &Group, bun: bool, accepted: bool) {
    let path = group.updates[0].dep.file.clone();
    let mut files = BTreeMap::from([(path.clone(), body.to_owned())]);
    if bun {
        files.insert("bun.lock".into(), String::new());
    }
    let dry = publish::check_plan(group, &files, &CustomManagers::default());
    let staged = publish::reconstruct(group, &files);
    assert_eq!(dry.is_ok(), accepted);
    assert_eq!(staged.is_ok(), accepted);
    if let (Ok(paths), Ok(changed)) = (dry, staged) {
        assert_eq!(paths, vec![path.as_str()]);
        assert_eq!(changed[&path], body.replace("1.0.0", "111.22.333"));
    }
}

const BODY: &str = r#"{"dependencies":{"one":"1.0.0","two":"1.0.0"}}"#;

#[test]
fn batch_keeps_literal_offsets_and_rejects_ambiguity() {
    let group = plan("package.json");
    for body in [
        BODY,
        r#"{"dependencies":{"two":"1.0.0"},"devDependencies":{"alias":"npm:one@1.0.0"}}"#,
        r#"{"peerDependencies":{"two":"1.0.0","one":"1.0.0"}}"#,
        r#"{"name":"café","dependencies":{"two":"1.0.0","one":"1.0.0"}}"#,
    ] {
        compare(body, &group, false, true);
    }
    for body in [
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.0","one":"1.0.0"}}"#,
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.0"},"devDependencies":{"one":"1.0.0"}}"#,
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.0","alias":"npm:one@1.0.0"}}"#,
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.1"}}"#,
        r#"{"dependencies":{"one":"1.0.0"}}"#,
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.0"}}"garbage"#,
    ] {
        compare(body, &group, false, false);
    }
    compare(BODY, &group, true, false);
    compare(BODY, &plan("src/main/features/package.json"), false, false);
}

#[test]
fn batch_rejects_duplicate_targets_empty_edits_and_invalid_versions() {
    let group = plan("package.json");
    let mut repeated = group.clone();
    repeated.updates.push(group.updates[0].clone());
    compare(BODY, &repeated, false, false);
    for invalid in ["1.0.0", "1.0.1\"", "01.2.3", "111.22", "^111.22.333"] {
        let mut changed = group.clone();
        changed.updates[1].next = invalid.into();
        compare(BODY, &changed, false, false);
    }
    let mut ranges = group;
    for u in &mut ranges.updates {
        u.dep.current.insert(0, '^');
        u.next.insert(0, '^');
    }
    compare(&BODY.replace("1.0.0", "^1.0.0"), &ranges, false, true);
}

#[test]
fn dry_check_never_substitutes_for_authoritative_reconstruction() -> Result<(), String> {
    let path = "package.json";
    let mut group = plan(path);
    // The editor checks applicability. Candidate direction belongs to policy.
    group.updates[0].next = "0.9.0".into();
    let files = BTreeMap::from([(path.to_owned(), BODY.to_owned())]);
    let paths = publish::check_plan(&group, &files, &CustomManagers::default())?;
    assert_eq!(paths, [path]);
    let mut staged = publish::reconstruct(&group, &files)?;
    let base = "a".repeat(40);
    assert!(publish::validate(&group, &files, &staged, &base, &base).is_ok());
    staged.get_mut(path).expect("manifest").push(' ');
    assert!(publish::validate(&group, &files, &staged, &base, &base).is_err());
    Ok(())
}

#[test]
fn yarn_major_transition_can_change_later_package_identity() -> Result<(), String> {
    let file = "package.json";
    let original =
        r#"{"packageManager":"yarn@1.0.0","dependencies":{"@yarnpkg/cli-dist":"2.0.0"}}"#;
    let mut group = plan(file);
    group.updates[0].dep.name = "yarn".into();
    group.updates[0].next = "2.0.0".into();
    group.updates[1].dep.name = "@yarnpkg/cli-dist".into();
    group.updates[1].dep.current = "2.0.0".into();
    let files = BTreeMap::from([(file.to_owned(), original.to_owned())]);
    let custom = CustomManagers::default();
    assert!(publish::check_plan(&group, &files, &custom).is_err());
    assert!(publish::reconstruct(&group, &files).is_err());
    // Updating the package before the tool leaves no ambiguous match.
    group.updates.reverse();
    assert!(publish::check_plan(&group, &files, &custom).is_ok());
    assert_eq!(
        publish::reconstruct(&group, &files)?[file],
        r#"{"packageManager":"yarn@2.0.0","dependencies":{"@yarnpkg/cli-dist":"111.22.333"}}"#
    );
    Ok(())
}
