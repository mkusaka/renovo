//! Bind NuGet lock checks to tracked blobs at the approved revision.
//! A partial caller snapshot cannot establish the absence of a lock.
use super::{BTreeMap, Path, check_tree, read_blobs};
use crate::providers::nuget::{HOLD, Scope, has_lock_setting, manifest, standard_lock};

pub(super) fn check(base: &str, changes: &BTreeMap<String, String>) -> Result<(), String> {
    let scope = Scope::collect(changes.keys().map(String::as_str))?;
    if scope.is_empty() {
        return Ok(());
    }
    // A custom edit can introduce settings even on a clean original.
    for (path, contents) in changes {
        if manifest(path.rsplit('/').next().unwrap_or(path)) && has_lock_setting(contents) {
            return Err(HOLD.into());
        }
    }
    let mut evidence = Vec::new();
    check_tree(base, |path, _, mode| {
        let Ok(required) = scope.needs_source(path) else {
            return false;
        };
        if required {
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

pub(super) fn restore<'a>(
    index: &Path,
    base: &str,
    commit: &str,
    paths: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    let mut selected = Vec::new();
    for path in paths {
        if standard_lock(path) {
            return Err(HOLD.into());
        }
        if manifest(path.rsplit('/').next().unwrap_or(path)) {
            if !super::valid_path(path) || path.len() > 4096 || selected.len() >= 256 {
                return Err(HOLD.into());
            }
            selected.push(path.to_owned());
        }
    }
    if selected.is_empty() {
        return Ok(());
    }
    check(
        base,
        &read_blobs(index, commit, &selected, 8 * 1024 * 1024)?,
    )
}
