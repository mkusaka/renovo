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
    check_inner(base, paths, false, None)
}

pub(super) fn check_staged<'a>(
    base: &str,
    paths: impl Iterator<Item = &'a str> + Clone,
    qualified: Option<&BTreeSet<&str>>,
) -> Result<(), String> {
    check_inner(base, paths, true, qualified)
}

fn check_inner<'a>(
    base: &str,
    paths: impl Iterator<Item = &'a str> + Clone,
    staged: bool,
    qualified: Option<&BTreeSet<&str>>,
) -> Result<(), String> {
    // No explicit paired verifier currently authorizes these lock formats.
    if paths.clone().any(artifact) {
        return Err(DIRECT.into());
    }
    // An application dependency graph is not a companion file: the
    // pinned artifact verifier reads published metadata for every package.
    // Check the actual committed original even for an omitted caller snapshot.
    let elm: Vec<_> = paths
        .clone()
        .filter(|path| crate::providers::elm::manifest(path))
        .map(str::to_owned)
        .collect();
    if !elm.is_empty() {
        let index = std::path::Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
        if super::read_blobs(index, base, &elm, 16 * 1024 * 1024)?
            .values()
            .any(|source| crate::providers::elm::requires_review(source))
        {
            return Err(crate::providers::elm::HOLD.into());
        }
    }
    let julia: Vec<_> = paths
        .clone()
        .filter(|path| {
            path.rsplit('/').next().is_some_and(|name| {
                ["Project.toml", "JuliaProject.toml"]
                    .iter()
                    .any(|p| name.eq_ignore_ascii_case(p))
            })
        })
        .map(str::to_owned)
        .collect();
    if !julia.is_empty() {
        let index = std::path::Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
        if super::read_blobs(index, base, &julia, 16 * 1024 * 1024)?
            .values()
            .any(|source| crate::providers::julia_requires_review(source))
        {
            return Err(crate::providers::solver_companions::HOLD.into());
        }
    }
    // Ordinary candidate trees cannot establish a coherent editor-version
    // and revision pair. Keep generic stage/restore held even for omitted
    // caller state; withdrawal still preserves the unreviewed candidate.
    if paths.clone().any(crate::providers::unity_editor::manifest) {
        return Err(crate::providers::unity_editor::HOLD.into());
    }
    let cargo_reverse = staged && paths.clone().any(reviewed_companions::cargo_lock_path);
    if cargo_reverse
        && !paths
            .clone()
            .any(|path| path.rsplit('/').next() == Some("Cargo.toml"))
    {
        return Err(reviewed_companions::CARGO_LOCK_ONLY.into());
    }
    let targets = Targets::new(paths.clone());
    let reviewed = reviewed_companions::Targets::new(paths.clone());
    let extended = ExtendedTargets::new(paths.clone());
    let bazel_registry = bazel_registry_guard::Targets::new(paths.clone());
    if targets.is_empty()
        && reviewed.is_empty()
        && extended.is_empty()
        && bazel_registry.is_empty()
        && !cargo_reverse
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
    let changes = paths.collect::<BTreeSet<_>>();
    reviewed.require_pairs(&inventory, &changes)?;
    if cargo_reverse {
        reviewed_companions::Targets::require_cargo_lock_pairs(&inventory, &changes, qualified)?;
    }
    Ok(())
}
