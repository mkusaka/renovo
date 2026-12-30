//! Cargo follows in-tree path dependencies of workspace packages. All
//! resolution here is lexical and restricted to the supplied manifest map.
use super::{Selector, at, directory, missing_inheritance};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{Item, TableLike};

// A workspace cannot contain two packages with the same name. Keep
// unescaped names borrowed after the member's parsed document is dropped.
fn identity<'a>(package: &dyn TableLike, source: &'a str) -> Option<Cow<'a, str>> {
    let field = package.get("package")?.get("name")?;
    let name = field.as_str()?;
    if let Some(span) = field.span()
        && span.len() == name.len() + 2
        && let Some(raw) = source.get(span.start + 1..span.end - 1)
        && raw == name
    {
        return Some(Cow::Borrowed(raw));
    }
    Some(Cow::Owned(name.to_owned()))
}

fn resolve(base: &str, path: &str) -> Result<Option<String>, String> {
    if path.is_empty() || path.len() > 4096 || path.starts_with('/') {
        return Err("invalid Cargo dependency path".into());
    }
    let mut dir = directory(base).to_owned();
    for part in path.split('/') {
        match part {
            "" | "." => (),
            ".." if dir == "." => return Ok(None),
            ".." => dir.truncate(dir.rfind('/').unwrap_or_default()),
            name if crate::git::valid_path(name) => {
                if dir == "." {
                    dir.clear();
                } else {
                    dir.push('/');
                }
                dir.push_str(name);
            }
            _ => return Err("invalid Cargo dependency path".into()),
        }
        if dir.is_empty() {
            dir.push('.');
        }
    }
    Ok(Some(at(&dir, "Cargo.toml")))
}

fn paths(
    package: &dyn TableLike,
    workspace: &dyn TableLike,
    mut visit: impl FnMut(bool, &str) -> Result<(), String>,
) -> Result<(), String> {
    let targets = package
        .get("target")
        .and_then(Item::as_table_like)
        .into_iter()
        .flat_map(|items| items.iter().filter_map(|(_, item)| item.as_table_like()));
    for parent in std::iter::once(package).chain(targets) {
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let Some(deps) = parent.get(section).and_then(Item::as_table_like) else {
                continue;
            };
            for (name, spec) in deps.iter() {
                let Some(fields) = spec.as_table_like() else {
                    continue;
                };
                let inherited = fields.get("workspace").and_then(Item::as_bool) == Some(true);
                let path = if inherited {
                    workspace
                        .get("dependencies")
                        .and_then(|deps| deps.get(name))
                        .and_then(|entry| entry.get("path"))
                } else {
                    fields.get("path")
                };
                if let Some(path) = path {
                    let path = path.as_str().ok_or("invalid Cargo dependency path")?;
                    visit(inherited, path)?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn expand<'a>(
    files: &'a BTreeMap<String, String>,
    root: &'a str,
    rules: &[Selector<'_>],
    owners: &mut BTreeMap<&'a str, &'a str>,
    members: &mut Vec<String>,
    warnings: &mut BTreeSet<String>,
    remaining: &mut usize,
) -> Result<(), String> {
    let doc = toml_edit::ImDocument::parse(files[root].as_str())
        .map_err(|_| "invalid Cargo workspace declaration")?;
    let owner = doc
        .as_table()
        .get("workspace")
        .and_then(Item::as_table_like)
        .ok_or("invalid Cargo workspace")?;
    let prefix = root.strip_suffix("Cargo.toml").unwrap_or_default();
    let mut pending = vec![root];
    for file in members.iter() {
        if let Some((key, _)) = files.get_key_value(file) {
            pending.push(key.as_str());
        }
    }
    let exclusions: Vec<_> = rules.iter().filter(|rule| !rule.include).collect();
    let mut names = BTreeSet::new();
    while let Some(file) = pending.pop() {
        // Retain only the owner and the active child document.
        let child;
        let package = if file == root {
            doc.as_table()
        } else {
            child = toml_edit::ImDocument::parse(files[file].as_str())
                .map_err(|_| "invalid Cargo workspace member")?;
            if child.as_table().contains_key("workspace") {
                return Err("ambiguous workspace membership".into());
            }
            child.as_table()
        };
        if let Some(name) = identity(package, &files[file])
            && !names.insert(name)
        {
            return Err("duplicate Cargo workspace identity".into());
        }
        if missing_inheritance(package, Some(owner)) {
            warnings.insert(format!("{file}: unresolved Cargo workspace inheritance"));
        }
        paths(package, owner, |inherited, path| {
            let base = if inherited { root } else { file };
            *remaining = remaining
                .checked_sub(base.len() + path.len() + exclusions.len())
                .ok_or("Cargo workspace path budget exceeded")?;
            let Some(candidate) = resolve(base, path)? else {
                return Ok(());
            };
            let Some(relative) = candidate.strip_prefix(prefix) else {
                return Ok(());
            };
            let dir = directory(relative);
            if candidate == root || exclusions.iter().any(|rule| rule.matches(dir)) {
                return Ok(());
            }
            let Some((key, _)) = files.get_key_value(&candidate) else {
                warnings.insert(format!(
                    "{file}: unresolved Cargo workspace path dependency"
                ));
                return Ok(());
            };
            if let Some(previous) = owners.insert(key, root) {
                if previous != root {
                    return Err("ambiguous workspace membership".into());
                }
            } else {
                pending.push(key.as_str());
                members.push(candidate);
            }
            Ok(())
        })?;
    }
    members.sort_unstable();
    Ok(())
}
