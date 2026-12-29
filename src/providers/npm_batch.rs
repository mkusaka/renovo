//! Exact npm pins can be edited independently when replacement cannot
//! change a package's identity. Observer-driven edits remain sequential.
use super::{Update, locate, numeric_pin};
use std::collections::BTreeMap;

fn exact(text: &str) -> bool {
    matches!(numeric_pin(text), Some((_, 3)))
}

/// Return None when the general editor is required. Only unprefixed,
/// stable three-component pins can take this path. A plain replacement
/// cannot change JSON syntax or subsequent token identities. Yarn uses
/// different package names depending on its major version, so its
/// packageManager and possible aliases must use ordered replay.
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
                && exact(&u.dep.current)
                && exact(&u.next)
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
}
