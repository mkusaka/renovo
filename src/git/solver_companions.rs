//! Recheck solver companion ownership against the actual committed base; the
//! supervisor's submitted snapshot alone cannot omit a tracked artifact.
use super::check_tree;
use crate::providers::{
    bazel_registry_guard, reviewed_companions,
    solver_companions::{DIRECT, ExtendedTargets, Targets, artifact},
};
use std::collections::BTreeSet;

pub(super) fn check<'a>(
    base: &str,
    paths: impl Iterator<Item = &'a str> + Clone,
) -> Result<(), String> {
    // No explicit paired verifier currently authorizes these lock formats.
    if paths.clone().any(artifact) {
        return Err(DIRECT.into());
    }
    let targets = Targets::new(paths.clone());
    let reviewed = reviewed_companions::Targets::new(paths.clone());
    let extended = ExtendedTargets::new(paths.clone());
    let bazel_registry = bazel_registry_guard::Targets::new(paths.clone());
    if targets.is_empty() && reviewed.is_empty() && extended.is_empty() && bazel_registry.is_empty()
    {
        return Ok(());
    }
    let mut inventory = reviewed_companions::Inventory::default();
    check_tree(base, |path, _, _| {
        if targets.conflicts(path) || extended.conflicts(path) || bazel_registry.conflicts(path) {
            return false;
        }
        reviewed.observe(&mut inventory, path);
        true
    })?;
    reviewed.require_pairs(&inventory, &paths.collect::<BTreeSet<_>>())
}
