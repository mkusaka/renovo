//! Diagnostic projection only. A Classic workspace can omit local edges
//! from yarn.lock. Never use this projection for a single-package edit.
use super::{package_name, parse, permits, version, walk};
use crate::workspace::Workspace;
use serde_json::{Map, Value, map::Entry};
use std::collections::BTreeMap;

pub(crate) fn berry(lock: &str) -> bool {
    lock.lines()
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        == Some("__metadata:")
}

pub(crate) fn matches(
    owner: &Workspace,
    files: &BTreeMap<String, String>,
    lock: &str,
) -> Option<()> {
    if owner.members.is_empty() || owner.members.len() > 1024 || lock.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut bytes = 4 * 1024 * 1024usize;
    let mut remaining = 4096usize;
    let mut locals = BTreeMap::new();
    let mut selectors = Map::new();
    // Drop the rest of each decoded document before parsing another.
    for path in std::iter::once(&owner.manifest).chain(&owner.members) {
        let text = files.get(path)?;
        bytes = bytes.checked_sub(text.len())?;
        if text.len() > 1024 * 1024 {
            return None;
        }
        let Value::Object(mut fields) = parse(text).ok()? else {
            return None;
        };
        if path == &owner.manifest {
            if fields.get("private")? != true
                || !fields.remove("workspaces")?.as_array()?.iter().all(|item| {
                    item.as_str().is_some_and(|s| {
                        let prefix = s.strip_suffix("/*").unwrap_or(s);
                        crate::git::valid_path(prefix)
                            && !prefix.contains(['!', '*', '?', '{', '['])
                    })
                })
            {
                return None;
            }
        } else {
            let Value::String(name) = fields.remove("name")? else {
                return None;
            };
            let number = version(fields.get("version")?.as_str()?)?;
            if [number.major, number.minor, number.patch]
                .into_iter()
                .any(|part| part > 9_007_199_254_740_991)
                || !package_name(&name)
                || locals.insert(name, number).is_some()
            {
                return None;
            }
        }
        if let (Some(Value::Object(prod)), Some(Value::Object(dev))) =
            (fields.get("dependencies"), fields.get("devDependencies"))
            && prod.keys().any(|name| dev.contains_key(name))
        {
            return None;
        }
        for section in ["dependencies", "devDependencies"] {
            let Some(value) = fields.remove(section) else {
                continue;
            };
            let Value::Object(deps) = value else {
                return None;
            };
            remaining = remaining.checked_sub(deps.len())?;
            for (name, range) in deps {
                if !package_name(&name) || range.as_str()?.len() > 256 {
                    return None;
                }
                match selectors.entry(name) {
                    Entry::Vacant(entry) => {
                        entry.insert(range);
                    }
                    Entry::Occupied(entry) if entry.get() == &range => (),
                    Entry::Occupied(_) => return None,
                }
            }
        }
        if fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "name" | "version" | "private" | "license" | "description" | "main" | "scripts"
            )
        }) {
            return None;
        }
    }
    // A mismatch may legitimately fall back to the registry in Classic.
    // Leave that case unverified, even if a corresponding record exists.
    for (name, number) in &locals {
        if let Some(pin) = selectors.remove(name)
            && !permits(pin.as_str()?, number)
        {
            return None;
        }
    }
    if selectors.is_empty() {
        let mut lines = lock.lines();
        return (lines.next()?.starts_with("# ")
            && lines.next()? == "# yarn lockfile v1"
            && lines.next()?.is_empty()
            && lines.all(str::is_empty))
        .then_some(());
    }
    let mut manifest = Value::Object(Map::new());
    manifest["dependencies"] = Value::Object(selectors);
    let mut shadowed = false;
    walk(&manifest, lock, |_, (name, _), _| {
        shadowed |= locals.contains_key(name);
    })?;
    (!shadowed).then_some(())
}
