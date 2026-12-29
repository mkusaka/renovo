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

#[test]
fn one_file_preserves_every_byte_and_ignores_independent_edit_order() -> Result<(), String> {
    let path = "packages/app/package.json";
    let body = "{\r\n  \"dependencies\": {\"local\":\"npm:two@1.0.0\", \"one\":\"1.0.0\"},\r\n  \"extra\":\"1.0.0\"\r\n}\r\n";
    let files = BTreeMap::from([(path.to_owned(), body.to_owned())]);
    let mut group = plan(path);
    group.updates[0].next = "2.0.0".to_owned();
    group.updates[1].next = "18446744073709551615.10.0".to_owned();
    for _ in 0..2 {
        let expected = group
            .updates
            .iter()
            .try_fold(body.to_owned(), |text, update| {
                renovo::providers::edit(&text, update)
            })?;
        assert_eq!(publish::reconstruct(&group, &files)?[path], expected);
        assert!(expected.contains("\"extra\":\"1.0.0\""));
        group.updates.reverse();
    }
    group.updates[0].next = "18446744073709551616.10.0".to_owned();
    assert!(publish::reconstruct(&group, &files).is_err());
    for bad in [".git/package.json", "../package.json"] {
        let unsafe_files = BTreeMap::from([(bad.to_owned(), BODY.to_owned())]);
        assert!(publish::reconstruct(&plan(bad), &unsafe_files).is_err());
    }
    Ok(())
}

#[test]
fn dense_mixed_width_edits_match_sequential_bytes_in_both_orders() -> Result<(), String> {
    let path = "apps/frontend/package.json";
    for size in [2_usize, 7, 17, 42, 79] {
        let mut rows = Vec::new();
        let mut targets = Vec::new();
        for i in 0..size {
            let width = 1 + (i * 7 + size) % 19;
            let old = format!("0.{i}.{}", "1".repeat(width));
            let next = format!("{}.0.{}", "2".repeat(20 - width), i + size);
            // Exercise both growing and shrinking substitutions. JSON escapes
            // are in object keys, never in the version token being rewritten.
            let (key, alias) = match i % 4 {
                0 => (format!(r#"\u0064ep-{i}"#), String::new()),
                1 => (format!("short-{i}"), format!("npm:@scope/dep-{i}@")),
                2 => (format!(r#"\u006cocal-{i}"#), format!("npm:dep-{i}@")),
                _ => (format!("dep-{i}"), String::new()),
            };
            rows.push(format!(r#""{key}" : "{alias}{old}""#));
            targets.push(format!(r#""{key}" : "{alias}{next}""#));
        }
        let manifest = |entries: &[String]| {
            format!(
                "{{\r\n  \"description\":\"café 1.0.0\",\r\n  \"dependencies\":{{\r\n{}\r\n  }}\r\n}}\r\n",
                entries.join(",\r\n")
            )
        };
        let body = manifest(&rows);
        let expected = manifest(&targets);
        let files = BTreeMap::from([(path.to_owned(), body.clone())]);
        let deps = renovo::providers::extract(path, &body)?;
        assert_eq!(deps.len(), size);
        let mut group = Group {
            name: "dense".into(),
            updates: deps
                .into_iter()
                .enumerate()
                .map(|(i, dep)| {
                    let width = 1 + (i * 7 + size) % 19;
                    Update {
                        dep,
                        next: format!("{}.0.{}", "2".repeat(20 - width), i + size),
                    }
                })
                .collect(),
        };
        group.updates.rotate_left(size / 3);
        for _ in 0..2 {
            let replay = group
                .updates
                .iter()
                .try_fold(body.clone(), |text, update| {
                    renovo::providers::edit(&text, update)
                })?;
            assert_eq!(replay, expected);
            assert_eq!(publish::reconstruct(&group, &files)?[path], replay);
            assert_eq!(
                publish::check_plan(&group, &files, &CustomManagers::default())?,
                [path]
            );
            group.updates.reverse();
        }
    }
    Ok(())
}

#[test]
fn decoded_duplicate_keys_and_misdirected_edits_never_produce_a_partial_map() {
    let path = "a/package.json";
    let group = plan(path);
    for body in [
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.0","\u006fne":"1.0.0"}}"#,
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.0"},"\u0064ependencies":{"x":"1.0.0"}}"#,
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.0","\u0061lias":"npm:two@1.0.0"}}"#,
        r#"{"dependencies":{"one":"1.0.0","two":"1.0.\u0030"}}"#,
    ] {
        let sequential = group
            .updates
            .iter()
            .try_fold(body.to_owned(), |text, update| {
                renovo::providers::edit(&text, update)
            });
        assert!(sequential.is_err());
        compare(body, &group, false, false);
    }
    let files = BTreeMap::from([(path.to_owned(), BODY.to_owned())]);
    for index in 0..group.updates.len() {
        let mut wrong_file = group.clone();
        wrong_file.updates[index].dep.file = "b/package.json".into();
        assert!(publish::check_plan(&wrong_file, &files, &CustomManagers::default()).is_err());
        assert!(publish::reconstruct(&wrong_file, &files).is_err());
    }
}
