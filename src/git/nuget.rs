//! Bind NuGet lock checks to tracked blobs at the approved revision.
//! A partial caller snapshot cannot establish the absence of a lock.
use super::{BTreeMap, Path, check_tree, read_blobs};
use crate::providers::nuget::{has_lock_setting, manifest, named_lock, project_lock, shared};
use std::collections::BTreeSet;

const HOLD: &str = "NuGet lock verification required";

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

pub(super) fn check(base: &str, changes: &BTreeMap<String, String>) -> Result<(), String> {
    let mut projects = BTreeSet::new();
    let mut named = BTreeSet::new();
    let mut ancestors = BTreeSet::new();
    let mut central = false;
    for (path, contents) in changes {
        let name = path.rsplit('/').next().unwrap_or(path);
        if !manifest(name) {
            continue;
        }
        // A custom edit can introduce settings even on a clean original.
        if has_lock_setting(contents) {
            return Err(HOLD.into());
        }
        central |= shared(name);
        if !central {
            projects.insert(directory(path));
            if let Some(lock) = project_lock(name) {
                named.insert((directory(path), lock.to_ascii_lowercase()));
            }
            ancestors.insert("");
            for (end, _) in path.match_indices('/') {
                ancestors.insert(&path[..end]);
                if ancestors.len() > 4096 {
                    return Err(HOLD.into());
                }
            }
        }
    }
    if !central && projects.is_empty() {
        return Ok(());
    }

    let mut evidence = Vec::new();
    check_tree(base, |path, name, mode| {
        let dir = directory(path);
        if name.eq_ignore_ascii_case("packages.lock.json") {
            return !central && !projects.contains(dir);
        }
        if named_lock(name) {
            return !central && !named.contains(&(dir, name.to_ascii_lowercase()));
        }
        // A shared declaration can be imported from another project tree.
        // A project-local update only needs the project and its ancestors.
        if manifest(name)
            && (central || changes.contains_key(path) || shared(name) && ancestors.contains(dir))
        {
            if !matches!(mode, "100644" | "100755") || evidence.len() >= 256 {
                return false;
            }
            evidence.push(path.to_owned());
        }
        true
    })?;
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    let originals = read_blobs(index, base, &evidence, 8 * 1024 * 1024)?;
    if originals.values().any(|source| has_lock_setting(source)) {
        return Err(HOLD.into());
    }
    Ok(())
}
