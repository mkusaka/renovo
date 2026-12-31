//! An omitted or deleted working-tree Go companion does not establish
//! that the approved committed module has no artifact requirements.
use super::{BTreeMap, Path, check_tree, read_blobs};
use crate::providers::go_companion::{HOLD, check_locked, companion, directory, manifest};
use std::collections::BTreeSet;

const LIMIT: usize = 8 * 1024 * 1024;

pub(super) fn check(base: &str, changes: &BTreeMap<String, String>) -> Result<(), String> {
    if changes.keys().any(|path| companion(path).is_some()) {
        return Err(HOLD.into());
    }
    let targets = changes
        .keys()
        .map(String::as_str)
        .filter(|path| manifest(path))
        .collect::<BTreeSet<_>>();
    if targets.is_empty() {
        return Ok(());
    }
    if targets.len() > 256 {
        return Err(HOLD.into());
    }
    let directories = targets.iter().map(|path| directory(path)).collect();
    let mut locked = BTreeSet::new();
    check_tree(base, |path, _, _| {
        if let Some(owner) = companion(path)
            && owner.conflicts(&directories)
        {
            locked.extend(targets.iter().filter(|file| owner.owns(file)).copied());
        }
        true
    })?;
    if locked.is_empty() {
        return Ok(());
    }
    let paths: Vec<_> = locked.into_iter().map(str::to_owned).collect();
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    for (file, source) in read_blobs(index, base, &paths, LIMIT)? {
        check_locked(&source, changes.get(&file).ok_or(HOLD)?)?;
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
        if companion(path).is_some() {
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
