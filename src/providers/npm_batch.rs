//! Canonical same-operator npm pins can be edited independently when replacement cannot
//! change a package's identity. Observer-driven edits remain sequential.
use super::{Update, locate, numeric_pin};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Exact,
    Caret,
    Tilde,
}

fn canonical_shape(text: &str) -> Option<Shape> {
    let (shape, numeric) = if let Some(raw) = text.strip_prefix('^') {
        (Shape::Caret, raw)
    } else if let Some(raw) = text.strip_prefix('~') {
        (Shape::Tilde, raw)
    } else {
        (Shape::Exact, text)
    };
    matches!(numeric_pin(numeric), Some((_, 3))).then_some(shape)
}

fn same_shape(current: &str, next: &str) -> bool {
    canonical_shape(current).is_some_and(|shape| canonical_shape(next) == Some(shape))
}

/// Return None when the general editor is required. Only canonical stable
/// three-component pins with the same exact/caret/tilde operator can take
/// this path. Sequential edit_scoped preserves the original operator and
/// replaces its numeric suffix; replacing the entire *matched raw span* with
/// a canonical label with the same operator emits identical bytes. Neither
/// edit can change JSON syntax, a registry alias name, or later token
/// identities. Yarn uses different registry names depending on its major
/// version, so tool identities always use ordered replay.
fn visit(
    file: &str,
    original: &str,
    updates: &[Update],
    mut emit: impl FnMut(&str, &str),
) -> Result<Option<usize>, String> {
    if updates.len() < 2
        || file.rsplit('/').next() != Some("package.json")
        || !updates.iter().all(|u| {
            u.dep.manager == "npm"
                && u.dep.datasource == "npm"
                && u.dep.file == file
                && !super::package_manager::registry_name(&u.dep.name)
                && same_shape(&u.dep.current, &u.next)
        })
    {
        return Ok(None);
    }
    let mut pending = BTreeMap::new();
    for update in updates {
        if update.dep.current == update.next {
            return Err("empty manifest edit".into());
        }
        if pending
            .insert(update.dep.name.as_str(), (update, false))
            .is_some()
        {
            return Err("duplicate planned dependency".into());
        }
    }
    // Use the dispatcher's own locator, including special paths that take
    // precedence over the package.json basename. Keep matched entries until
    // EOF so repeated declarations can't disappear from the ambiguity check.
    let mut end = 0;
    for hit in locate(file, original)? {
        let Some((expected, seen)) = pending.get_mut(hit.dep.name.as_str()) else {
            continue;
        };
        if hit.dep != expected.dep {
            continue;
        }
        if *seen || hit.span.start < end || original.get(hit.span.clone()) != Some(&hit.dep.current)
        {
            return Err("ambiguous dependency location".into());
        }
        *seen = true;
        emit(&original[end..hit.span.start], &expected.next);
        end = hit.span.end;
    }
    if pending.values().any(|(_, found)| !found) {
        return Err("stale or unsupported dependency".into());
    }
    Ok(Some(end))
}

pub(crate) fn check(file: &str, original: &str, updates: &[Update]) -> Result<bool, String> {
    Ok(visit(file, original, updates, |_, _| {})?.is_some())
}

/// Emit in source order. No bytes escape until every target has matched
/// once and the rest of the file has been checked for duplicate matches.
pub(crate) fn reconstruct(
    file: &str,
    original: &str,
    updates: &[Update],
) -> Result<Option<String>, String> {
    let mut output = String::new();
    let tail = visit(file, original, updates, |unchanged, next| {
        output.push_str(unchanged);
        output.push_str(next);
    })?;
    Ok(tail.map(|end| {
        output.push_str(&original[end..]);
        output
    }))
}

#[cfg(test)]
mod tests {
    use super::{Update, check, reconstruct};

    #[test]
    fn tool_registry_identities_always_use_sequential_edits() -> Result<(), String> {
        let path = "package.json";
        for (tool, version, expected) in [
            ("npm", "10.0.0", "npm"),
            ("pnpm", "9.0.0", "pnpm"),
            ("bun", "1.0.0", "bun"),
            ("yarn", "1.0.0", "yarn"),
            ("yarn", "4.0.0", "@yarnpkg/cli-dist"),
        ] {
            for declaration in [
                format!(r#""packageManager":"{tool}@{version}""#),
                format!(
                    r#""devEngines":{{"packageManager":{{"name":"{tool}","version":"{version}"}}}}"#
                ),
            ] {
                let content = format!(r#"{{{declaration},"dependencies":{{"example":"1.0.0"}}}}"#);
                let updates: Vec<_> = crate::providers::extract(path, &content)?
                    .into_iter()
                    .map(|dep| Update {
                        next: dep.current.replace(".0.0", ".0.1"),
                        dep,
                    })
                    .collect();
                assert_eq!(updates.len(), 2);
                assert_eq!(updates[0].dep.name, expected);
                assert!(!check(path, &content, &updates)?);
                assert!(reconstruct(path, &content, &updates)?.is_none());
            }
        }
        let content = r#"{"dependencies":{"npm-extra":"1.0.0","example":"1.0.0"}}"#;
        let updates: Vec<_> = crate::providers::extract(path, content)?
            .into_iter()
            .map(|dep| Update {
                dep,
                next: "1.0.1".into(),
            })
            .collect();
        assert!(check(path, content, &updates)?);
        Ok(())
    }
    #[test]
    fn same_canonical_operator_is_required_for_batched_ranges() {
        for (old, new) in [
            ("1.2.3", "9.8.7"),
            ("^1.2.3", "^9.8.7"),
            ("~18446744073709551615.0.0", "~0.1.0"),
        ] {
            assert!(super::same_shape(old, new), "{old} -> {new}");
        }
        for (old, new) in [
            ("^1.2.3", "1.2.4"),
            ("1.2.3", "^1.2.4"),
            ("^1.2.3", "~1.2.4"),
            ("~1.2.3", "^1.2.4"),
            ("^ 1.2.3", "^1.2.4"),
            ("^1.2.3", "^ 1.2.4"),
            ("^1.2.3 ", "^1.2.4"),
            ("1.2", "1.3"),
            ("~1.2", "~1.3"),
            ("^01.2.3", "^1.2.4"),
            ("^1.2.3", "^1.2.4-rc.1"),
            ("^1.2.3+old", "^1.2.4"),
            ("^1.2.3 || ^2.0.0", "^1.2.4 || ^2.0.0"),
            ("=1.2.3", "=1.2.4"),
            ("v1.2.3", "v1.2.4"),
            ("~~1.2.3", "~~1.2.4"),
            ("^18446744073709551616.0.0", "^1.2.4"),
            ("bad", "bad"),
        ] {
            assert!(!super::same_shape(old, new), "{old} -> {new}");
        }
    }

    fn dense_source() -> String {
        let mut sections = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for i in 0..96 {
            let prefix = ["", "^", "~"][i % 3];
            let raw = if i % 5 == 0 {
                format!("npm:@scoped/package-{i}@{prefix}10.20.30")
            } else {
                format!("{prefix}10.20.30")
            };
            let key = format!("dep-{i}");
            sections[i % 4].push(format!(r#""{key}": "{raw}""#));
        }
        sections[0].push(r#""escaped\u002dkey": "~10.20.30""#.into());
        let [deps, dev, optional, peers] = sections;
        format!(
            "{{\n  \"description\": \"^10.20.30 unchanged\",\n  \"dependencies\": {{ {} }},\n  \"devDependencies\": {{ {} }},\n  \"optionalDependencies\": {{ {} }},\n  \"peerDependencies\": {{ {} }}\n}}\n",
            deps.join(",\n"),
            dev.join(",\n"),
            optional.join(",\n"),
            peers.join(",\n")
        )
    }

    fn same_range_updates(file: &str, content: &str) -> Result<Vec<Update>, String> {
        crate::providers::extract(file, content)?
            .into_iter()
            .enumerate()
            .map(|(i, dep)| {
                let Some(prefix) = dep.current.strip_suffix("10.20.30") else {
                    return Err("unexpected fixture label".into());
                };
                // Both longer and shorter valid strings stress offset changes.
                let next = format!(
                    "{prefix}{}",
                    if i % 2 == 0 { "10.20.3000" } else { "11.0.0" }
                );
                Ok(Update { dep, next })
            })
            .collect()
    }

    fn sequential(content: &str, updates: &[Update]) -> Result<String, String> {
        let mut current = content.to_owned();
        for update in updates {
            current = crate::providers::edit_scoped(&current, update, false, true)?;
        }
        Ok(current)
    }

    #[test]
    fn dense_mixed_exact_caret_tilde_aliases_match_ordered_edits_in_both_directions()
    -> Result<(), String> {
        use std::collections::BTreeMap;
        let file = "web/package.json";
        let original = dense_source();
        let updates = same_range_updates(file, &original)?;
        assert_eq!(updates.len(), 97);
        assert_eq!(
            updates
                .iter()
                .filter(|u| u.dep.name.starts_with("@scoped/"))
                .count(),
            20
        );
        let expected = sequential(&original, &updates)?;
        assert!(expected.contains(r#""description": "^10.20.30 unchanged""#));
        assert!(expected.contains(r#""escaped\u002dkey""#));
        let old = BTreeMap::from([(file.to_owned(), original.clone())]);
        let custom = crate::custom::CustomManagers::default();
        for reverse in [false, true] {
            let mut ordered = updates.clone();
            if reverse {
                ordered.reverse();
            }
            assert!(check(file, &original, &ordered)?);
            assert_eq!(
                reconstruct(file, &original, &ordered)?,
                Some(expected.clone())
            );
            assert_eq!(sequential(&original, &ordered)?, expected);
            let group = crate::Group {
                name: "combine".into(),
                updates: ordered,
            };
            assert_eq!(crate::publish::check_plan(&group, &old, &custom)?, [file]);
            assert_eq!(
                crate::publish::reconstruct_with(&group, &old, &custom)?,
                BTreeMap::from([(file.to_owned(), expected.clone())])
            );
        }

        // Undo the edits in reverse order and compare exact original bytes;
        // every dependency still has its original identity/alias and range
        // operator. A batch must agree with the sequential oracle in reverse.
        let mut inverse = updates
            .iter()
            .rev()
            .map(|update| Update {
                dep: crate::Dependency {
                    current: update.next.clone(),
                    ..update.dep.clone()
                },
                next: update.dep.current.clone(),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            reconstruct(file, &expected, &inverse)?,
            Some(original.clone())
        );
        assert_eq!(sequential(&expected, &inverse)?, original);
        inverse.reverse();
        assert_eq!(
            reconstruct(file, &expected, &inverse)?,
            Some(original.clone())
        );
        assert_eq!(sequential(&expected, &inverse)?, original);
        Ok(())
    }

    #[test]
    fn prefixed_batch_preserves_fallback_and_exact_stale_ambiguity_checks() -> Result<(), String> {
        let file = "package.json";
        let content = r#"{"dependencies":{"a":"^1.2.3","b":"~1.2.3"}}"#;
        let updates: Vec<_> = crate::providers::extract(file, content)?
            .into_iter()
            .map(|dep| Update {
                next: dep.current.replace("1.2.3", "1.2.4"),
                dep,
            })
            .collect();
        assert!(check(file, content, &updates)?);
        for target in ["1.2.4", "~1.2.4", "^1.2", "^1.2.4-rc", "^ 1.2.4"] {
            let mut altered = updates.clone();
            altered[0].next = target.into();
            assert!(!check(file, content, &altered)?);
            assert!(reconstruct(file, content, &altered)?.is_none());
        }
        let mut no_op = updates.clone();
        no_op[0].next = no_op[0].dep.current.clone();
        assert_eq!(
            check(file, content, &no_op),
            Err("empty manifest edit".into())
        );
        let mut duplicate = updates.clone();
        duplicate.push(duplicate[0].clone());
        assert_eq!(
            check(file, content, &duplicate),
            Err("duplicate planned dependency".into())
        );
        assert_eq!(
            check(file, &content.replace("^1.2.3", "^1.2.5"), &updates),
            Err("stale or unsupported dependency".into())
        );

        // Two local aliases to the identical registry+old range are still
        // ambiguous even when only one target changes. Do not match first.
        let aliases = r#"{"dependencies":{"local-a":"npm:registry@^1.2.3","local-b":"npm:registry@^1.2.3","other":"~1.2.3"}}"#;
        let deps = crate::providers::extract(file, aliases)?;
        let ambiguous = [
            Update {
                dep: deps[0].clone(),
                next: "^1.2.4".into(),
            },
            Update {
                dep: deps[2].clone(),
                next: "~1.2.4".into(),
            },
        ];
        assert_eq!(
            check(file, aliases, &ambiguous),
            Err("ambiguous dependency location".into())
        );
        assert_eq!(
            crate::providers::edit_scoped(aliases, &ambiguous[0], false, true),
            Err("ambiguous dependency location".into())
        );
        let distinct = aliases.replace(
            "local-b\":\"npm:registry@^1.2.3",
            "local-b\":\"npm:registry@^1.3.0",
        );
        assert_eq!(
            reconstruct(file, &distinct, &ambiguous)?,
            Some(sequential(&distinct, &ambiguous)?)
        );

        let mut bun = updates.clone();
        for update in &mut bun {
            update.dep.manager = "bun".into();
        }
        assert!(!check(file, content, &bun)?);
        let tool_manifest = r#"{"dependencies":{"pnpm":"^1.2.3","other":"~1.2.3"}}"#;
        let tools = crate::providers::extract(file, tool_manifest)?
            .into_iter()
            .map(|dep| Update {
                next: dep.current.replace("1.2.3", "1.2.4"),
                dep,
            })
            .collect::<Vec<_>>();
        assert!(!check(file, tool_manifest, &tools)?);

        // Dispatcher precedence on a package.json basename must remain the
        // same for batch and ordinary editor, not bypassed by the fast path.
        let special = "src/main/features/package.json";
        let mismatched = updates
            .into_iter()
            .map(|mut update| {
                update.dep.file = special.into();
                update
            })
            .collect::<Vec<_>>();
        assert!(check(special, content, &mismatched).is_err());
        assert!(sequential(content, &mismatched).is_err());
        Ok(())
    }

    #[test]
    fn prefixed_group_observer_can_still_veto_a_sequential_intermediate_edit() -> Result<(), String>
    {
        use std::collections::BTreeMap;
        let file = "package.json";
        let content = r#"{"dependencies":{"a":"^10.20.30","b":"~10.20.30"}}"#;
        let updates = same_range_updates(file, content)?;
        let group = crate::Group {
            name: "review".into(),
            updates,
        };
        let files = BTreeMap::from([(file.to_owned(), content.to_owned())]);
        let custom = crate::custom::CustomManagers::default();
        let expected = sequential(content, &group.updates)?;
        assert_eq!(
            reconstruct(file, content, &group.updates)?,
            Some(expected.clone())
        );
        let mut prior = content.to_owned();
        let mut count = 0;
        let out = crate::publish::reconstruct_observed(
            &group,
            &files,
            &custom,
            |before, update, after| {
                assert_eq!(before, prior);
                assert_eq!(update, &group.updates[count]);
                count += 1;
                prior = after.to_owned();
                if count == 2 {
                    assert_eq!(after, expected);
                    return Err("prefixed observer veto".into());
                }
                assert_ne!(after, expected);
                Ok(())
            },
        );
        assert_eq!(count, 2);
        assert_eq!(out, Err("prefixed observer veto".into()));
        Ok(())
    }
    #[test]
    fn prefixed_batch_keeps_bun_scope_multi_file_and_peer_fallbacks() -> Result<(), String> {
        use std::collections::BTreeMap;
        let content = r#"{"dependencies":{"a":"^10.20.30","b":"~10.20.30"}}"#;
        let custom = crate::custom::CustomManagers::default();
        let a = "a/package.json";
        let b = "b/package.json";
        let mut updates = same_range_updates(a, content)?;
        updates.extend(same_range_updates(b, content)?);
        let group = crate::Group {
            name: "multi".into(),
            updates,
        };
        let files = BTreeMap::from([
            (a.to_owned(), content.to_owned()),
            (b.to_owned(), content.to_owned()),
        ]);
        assert!(!check(a, content, &group.updates)?);
        assert_eq!(crate::publish::check_plan(&group, &files, &custom)?, [a, b]);
        let expected =
            crate::publish::reconstruct_observed(&group, &files, &custom, |_, _, _| Ok(()))?;
        assert_eq!(
            crate::publish::reconstruct_with(&group, &files, &custom)?,
            expected
        );

        let bun_files = BTreeMap::from([
            (a.to_owned(), content.to_owned()),
            ("a/bun.lock".into(), String::new()),
        ]);
        let bun_updates = crate::providers::extract_in_snapshot(a, &bun_files)?
            .into_iter()
            .map(|dep| Update {
                next: dep.current.replace("10.20.30", "10.20.31"),
                dep,
            })
            .collect::<Vec<_>>();
        assert!(bun_updates.iter().all(|u| u.dep.manager == "bun"));
        assert!(!check(a, content, &bun_updates)?);
        let bun_group = crate::Group {
            name: "bun".into(),
            updates: bun_updates,
        };
        assert_eq!(
            crate::publish::check_plan(&bun_group, &bun_files, &custom)?,
            [a]
        );
        assert_eq!(
            crate::publish::reconstruct_with(&bun_group, &bun_files, &custom)?,
            crate::publish::reconstruct_observed(
                &bun_group,
                &bun_files,
                &custom,
                |_, _, _| Ok(())
            )?
        );

        let peer =
            r#"{"dependencies":{"a":"^1.2.3"},"peerDependencies":{"peer":"^1.2.3 || ^2.0.0"}}"#;
        let peers = crate::providers::extract(a, peer)?
            .into_iter()
            .map(|dep| {
                let next = if dep.name == "peer" {
                    format!("{} || ^3.0.0", dep.current)
                } else {
                    "^1.2.4".into()
                };
                Update { dep, next }
            })
            .collect::<Vec<_>>();
        assert_eq!(peers.len(), 2);
        assert!(!check(a, peer, &peers)?);
        assert!(reconstruct(a, peer, &peers)?.is_none());
        Ok(())
    }
}
