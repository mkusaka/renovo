//! Recheck committed Gradle artifacts at every ordinary writing boundary.
//! An explicit verified local catalog/XML pair is allowed locally only;
//! generic staging/recovery no longer has the independent archive receipts.
use super::{BTreeMap, check_tree};
use crate::lockfile::gradle::{
    CATALOG, XML,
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
