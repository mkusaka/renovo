//! Recheck committed Gradle artifacts at every ordinary writing boundary.
//! An explicit verified local catalog/XML pair is allowed locally only;
//! generic staging/recovery no longer has the independent archive receipts.
use super::{BTreeMap, check_tree};
use crate::lockfile::gradle::{
    CATALOG, GradleProposal, XML,
    guard::{HOLD, artifact, catalog, manifest},
};

fn layout(base: &str, paths: &[&str], allow_pair: bool) -> Result<(), String> {
    let paired = allow_pair && paths.len() == 2 && paths.contains(&CATALOG) && paths.contains(&XML);
    if paths.iter().any(|path| artifact(path)) && !paired {
        return Err(HOLD.into());
    }
    if !paired && !paths.iter().any(|path| manifest(path)) {
        return Ok(());
    }
    let strict_catalog = paired || paths.contains(&CATALOG);
    check_tree(base, |path, _, _| {
        if artifact(path) {
            paired && path == XML
        } else {
            !strict_catalog || !catalog(path) || path == CATALOG
        }
    })
}

pub(super) fn check_local(base: &str, changes: &BTreeMap<String, String>) -> Result<(), String> {
    // The root catalog/XML pair can only be supplied by the existing
    // explicit Gradle verifier: ordinary reconstruction refuses the XML.
    layout(
        base,
        &changes.keys().map(String::as_str).collect::<Vec<_>>(),
        true,
    )
}

pub(super) fn check_staged<'a>(
    base: &str,
    paths: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    // A Git candidate does not carry the approved artifact receipts.
    // No generic stage or restore path can authenticate an edited lock.
    layout(base, &paths.collect::<Vec<_>>(), false)
}

/// Bind the existing explicit root catalog/XML branch contract to the
/// sealed same artifact receipt's exact immutable original blobs and
/// current base. This does not evaluate a Gradle dependency graph.
pub(super) fn check_reviewed(base: &str, proposal: &GradleProposal) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if originals.len() != 2
        || changes.len() != 2
        || [CATALOG, XML].into_iter().any(|path| {
            changes
                .get(path)
                .is_none_or(|candidate| originals.get(path).is_none_or(|old| old == candidate))
        })
    {
        return Err(HOLD.into());
    }
    check_local(base, changes)?;
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err(HOLD.into());
    }
    Ok(())
}
