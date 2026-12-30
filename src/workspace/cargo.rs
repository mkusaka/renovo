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

// Cargo treats an immediate directory matched by prefix/* as a package
// even when the only observed file below it is documentation. A regular
// file at the wildcard level is not a directory. Never inspect the host.
pub(super) fn missing_manifest(
    files: &BTreeMap<String, String>,
    root: &str,
    patterns: &[String],
    rules: &[Selector<'_>],
    remaining: &mut usize,
) -> Result<bool, String> {
    let mut prefixes = BTreeSet::new();
    let mut manifest = String::new();
    for raw in patterns {
        if !raw.contains('*') {
            continue;
        }
        let text = super::selector_text(raw)?;
        let Some(parent) = text.strip_suffix('*') else {
            continue;
        };
        if (!parent.is_empty() && !parent.ends_with('/'))
            || parent.contains(['*', '?'])
            || !prefixes.insert(parent)
        {
            continue;
        }
        let prefix = at(root, parent);
        let mut last = None;
        for (path, _) in files.range(prefix.clone()..) {
            let Some(tail) = path.strip_prefix(&prefix) else {
                break;
            };
            *remaining = remaining
                .checked_sub(1)
                .ok_or("Cargo workspace path budget exceeded")?;
            let Some((child, _)) = tail.split_once('/') else {
                continue;
            };
            if last == Some(child) {
                continue;
            }
            last = Some(child);
            manifest.clear();
            manifest.push_str(&prefix);
            manifest.push_str(child);
            manifest.push_str("/Cargo.toml");
            if files.contains_key(&manifest) {
                continue;
            }
            *remaining = remaining
                .checked_sub(rules.len())
                .ok_or("Cargo workspace path budget exceeded")?;
            let dir = format!("{parent}{child}");
            if !rules.iter().any(|rule| !rule.include && rule.matches(&dir)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

// Cargo checks default-members after following local paths. Defaults select
// commands at the workspace root and never change who shares Cargo.lock.
pub(super) fn invalid_defaults(
    files: &BTreeMap<String, String>,
    root: &str,
    defaults: &[String],
    rules: &[Selector<'_>],
    members: &[String],
    remaining: &mut usize,
) -> Result<bool, String> {
    let prefix = root.strip_suffix("Cargo.toml").unwrap_or_default();
    let mut manifest = String::new();
    let mut invalid = false;
    let mut seen = BTreeSet::new();
    for raw in defaults {
        let path = super::selector_text(raw)?;
        if path == "." || !seen.insert(path) {
            continue;
        }
        let mut accepted = |dir: &str, budget: &mut usize| -> Result<bool, String> {
            *budget = budget
                .checked_sub(prefix.len() + dir.len() + rules.len())
                .ok_or("Cargo workspace path budget exceeded")?;
            manifest.clear();
            manifest.push_str(prefix);
            manifest.push_str(dir);
            manifest.push('/');
            let directory_len = manifest.len();
            manifest.push_str("Cargo.toml");
            if members.binary_search(&manifest).is_ok() {
                return Ok(true);
            }
            // An exclusion is valid only when the unfiltered members list
            // also selected that observed directory, even without a manifest.
            manifest.truncate(directory_len);
            Ok(rules.iter().any(|r| !r.include && r.matches(dir))
                && rules.iter().any(|r| r.include && r.matches(dir))
                && files
                    .range(manifest.clone()..)
                    .next()
                    .is_some_and(|(key, _)| key.starts_with(&manifest)))
        };
        if !path.contains(['*', '?']) {
            // Cargo filters regular files out of literal and glob expansions.
            if !files.contains_key(&at(directory(root), path)) {
                invalid |= !accepted(path, remaining)?;
            }
            continue;
        }
        let rule = Selector::parse(raw, true)?;
        let mut matched = false;
        // Visit observed directories only. The shared budget bounds repeated
        // ancestors without constructing a second directory inventory.
        for (file, _) in files.range(prefix.to_owned()..) {
            let Some(relative) = file.strip_prefix(prefix) else {
                break;
            };
            let mut component = relative;
            loop {
                *remaining = remaining
                    .checked_sub(component.len() + 1)
                    .ok_or("Cargo workspace path budget exceeded")?;
                if rule.matches(component) {
                    // A glob matching only ordinary files is filtered to an
                    // empty list. Cargo retains a wholly unmatched pattern.
                    matched = true;
                    if component != relative {
                        invalid |= !accepted(component, remaining)?;
                    }
                }
                let Some((parent, _)) = component.rsplit_once('/') else {
                    break;
                };
                component = parent;
            }
        }
        invalid |= !matched;
    }
    Ok(invalid)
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
