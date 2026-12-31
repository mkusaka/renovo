//! A partial snapshot does not establish provider lock absence.
use super::{BTreeMap, Path, check_tree, read_blobs};
use crate::providers::terraform::{HOLD, check_locked, manifest, owner};
use std::collections::BTreeSet;

const LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn check(base: &str, changes: &BTreeMap<String, String>) -> Result<(), String> {
    if changes.keys().any(|path| owner(path).is_some()) {
        return Err(HOLD.into());
    }
    let mut pending = changes
        .keys()
        .map(String::as_str)
        .filter(|path| manifest(path))
        .collect::<BTreeSet<_>>();
    if pending.is_empty() {
        return Ok(());
    }
    let mut locked = Vec::new();
    check_tree(base, |path, _, _| {
        if let Some(prefix) = owner(path) {
            while let Some(&file) = pending
                .range(prefix..)
                .next()
                .filter(|file| file.starts_with(prefix))
            {
                if locked.len() >= 256 {
                    return false;
                }
                locked.push(file.to_owned());
                pending.remove(file);
            }
        }
        true
    })?;
    if locked.is_empty() {
        return Ok(());
    }
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    for (file, original) in read_blobs(index, base, &locked, LIMIT)? {
        check_locked(&file, &original, changes.get(&file).ok_or(HOLD)?)?;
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
        if owner(path).is_some() {
            return Err(HOLD.into());
        }
        if manifest(path) {
            if !super::valid_path(path) || path.len() > 4096 || selected.len() >= 256 {
                return Err(HOLD.into());
            }
            selected.push(path.to_owned());
        }
    }
    if selected.is_empty() {
        return Ok(());
    }
    check(base, &read_blobs(index, commit, &selected, LIMIT)?)
}
