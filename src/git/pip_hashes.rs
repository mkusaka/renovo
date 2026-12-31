//! A generic staging or recovery request has no hashed requirements
//! receipt. Observe both immutable blobs, never dirty/present files.
use crate::lockfile::pip;
use std::{borrow::Cow, path::Path};

const HOLD: &str = "hashed requirements require paired verification";
const LIMIT: usize = 8 * 1024 * 1024;

fn folded(path: &str) -> Cow<'_, str> {
    if path.bytes().any(|byte| byte.is_ascii_uppercase()) {
        Cow::Owned(path.to_ascii_lowercase())
    } else {
        Cow::Borrowed(path)
    }
}

pub(super) fn check<'a>(
    index: &Path,
    base: &str,
    commit: &str,
    paths: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    let mut selected = Vec::new();
    for path in paths {
        if pip::protected_path(&folded(path)) {
            if selected.len() >= 256 || path.len() > 4096 || !super::valid_path(path) {
                return Err(HOLD.into());
            }
            selected.push(path.to_owned());
        }
    }
    if selected.is_empty() {
        return Ok(());
    }
    let originals = super::read_blobs(index, base, &selected, LIMIT)?;
    let candidates = super::read_blobs(index, commit, &selected, LIMIT)?;
    for (path, original) in originals {
        let normalized = folded(&path);
        if pip::protected(&normalized, &original)
            || pip::protected(&normalized, candidates.get(&path).ok_or(HOLD)?)
        {
            return Err(HOLD.into());
        }
    }
    Ok(())
}

// Preserve the existing legacy branch's explicitly reviewed one-file
// contract. This is a review of exact hashed requirements bytes, not a
// resolution of other Python projects or an evaluation of the whole
// repository's solver configuration.
pub(super) fn check_legacy(base: &str, proposal: &pip::LegacyProposal) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let (path, candidate) = changes.first_key_value().ok_or(HOLD)?;
    if originals.len() != 1
        || changes.len() != 1
        || originals.get(path).is_none_or(|source| source == candidate)
    {
        return Err(HOLD.into());
    }
    let (observed, captured) = super::capture(std::slice::from_ref(path))?;
    if observed != base || &captured != originals {
        return Err(HOLD.into());
    }
    Ok(())
}
