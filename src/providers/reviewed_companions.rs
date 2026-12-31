//! Owner inventory for Cargo and Bundler, whose reviewed paired paths remain
//! available. A plain manifest-only write cannot stand in for their lock review.
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const HOLD: &str = "Cargo or Bundler lock requires paired verification";
pub(crate) const CARGO_LOCK_ONLY: &str =
    "Cargo lock-only candidate requires reviewed local verification";

pub(crate) fn cargo_lock_path(path: &str) -> bool {
    basename(path).eq_ignore_ascii_case("Cargo.lock")
}

fn basename(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(['.', ' '])
}
fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(root, _)| root)
}

#[derive(Default)]
pub(crate) struct Targets<'a> {
    cargo: BTreeSet<&'a str>,
    bundler: BTreeSet<&'a str>,
}

// The inventory is separate from the requested changes. Ambiguous basename
// aliases on case-insensitive filesystems cannot authorize a paired write.
#[derive(Default)]
pub(crate) struct Inventory {
    cargo: BTreeMap<String, Option<String>>,
    bundler: BTreeMap<String, Option<String>>,
}

fn record(map: &mut BTreeMap<String, Option<String>>, path: &str) {
    map.entry(directory(path).to_owned())
        .and_modify(|owner| *owner = None)
        .or_insert_with(|| Some(path.to_owned()));
}

fn at<'a>(map: &'a BTreeMap<String, Option<String>>, dir: &str) -> Result<Option<&'a str>, String> {
    match map.get(dir) {
        None => Ok(None),
        Some(Some(path)) => Ok(Some(path)),
        Some(None) => Err(HOLD.into()),
    }
}

fn cargo_owner<'a>(
    map: &'a BTreeMap<String, Option<String>>,
    mut dir: &str,
) -> Result<Option<&'a str>, String> {
    loop {
        if let Some(path) = at(map, dir)? {
            return Ok(Some(path));
        }
        if dir.is_empty() {
            return Ok(None);
        }
        dir = directory(dir);
    }
}

fn bundler_owner<'a>(
    map: &'a BTreeMap<String, Option<String>>,
    dir: &str,
) -> Result<Option<&'a str>, String> {
    // Fixed Renovate chooses `${packageFilePath}.lock` if present,
    // otherwise exactly root `Gemfile.lock` (NOT any intermediate parent).
    if let Some(path) = at(map, dir)? {
        return Ok(Some(path));
    }
    at(map, "")
}

fn relevant_ancestor(roots: &BTreeSet<&str>, path: &str) -> bool {
    let dir = directory(path);
    if roots.contains(dir) {
        return true;
    }
    if dir.is_empty() {
        return !roots.is_empty();
    }
    // Retain the slash to distinguish app and app-other, and only inspect
    // the first sorted after-or-at candidate for an ancestor prefix.
    let prefix = &path[..=dir.len()];
    roots
        .range(prefix..)
        .next()
        .is_some_and(|root| root.starts_with(prefix))
}

impl<'a> Targets<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        let mut targets = Self::default();
        for path in paths {
            let name = basename(path);
            if name.eq_ignore_ascii_case("Cargo.toml") {
                targets.cargo.insert(directory(path));
            } else if name.eq_ignore_ascii_case("Gemfile") {
                targets.bundler.insert(directory(path));
            }
        }
        targets
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.cargo.is_empty() && self.bundler.is_empty()
    }

    pub(crate) fn observe(&self, inventory: &mut Inventory, path: &str) {
        let name = basename(path);
        if name.eq_ignore_ascii_case("Cargo.lock") && relevant_ancestor(&self.cargo, path) {
            record(&mut inventory.cargo, path);
        } else if name.eq_ignore_ascii_case("Gemfile.lock") {
            let dir = directory(path);
            if self.bundler.contains(dir) || (dir.is_empty() && !self.bundler.is_empty()) {
                record(&mut inventory.bundler, path);
            }
        }
    }

    /// Every changed Cargo lock needs a changed canonical manifest whose
    /// nearest committed Cargo lock is that exact path. This reverse test
    /// complements require_pairs; it never infers semantic lock integrity.
    /// For generic recovery, only actual regular same-mode content changes
    /// qualify. Generic stage has already checked these raw records.
    pub(crate) fn require_cargo_lock_pairs(
        inventory: &Inventory,
        changes: &BTreeSet<&str>,
        qualified: Option<&BTreeSet<&str>>,
    ) -> Result<(), String> {
        if !changes.iter().any(|path| cargo_lock_path(path)) {
            return Ok(());
        }
        let is_qualified = |path: &str| qualified.is_none_or(|paths| paths.contains(path));
        let mut owners = BTreeSet::new();
        for &path in changes {
            if path.rsplit('/').next() != Some("Cargo.toml") || !is_qualified(path) {
                continue;
            }
            if let Some(owner) = cargo_owner(&inventory.cargo, directory(path))? {
                owners.insert(owner);
            }
        }
        for &path in changes {
            if cargo_lock_path(path)
                && (path.rsplit('/').next() != Some("Cargo.lock")
                    || !is_qualified(path)
                    || !owners.contains(path))
            {
                return Err(CARGO_LOCK_ONLY.into());
            }
        }
        Ok(())
    }

    /// A local checked patch may include independently reviewed matching
    /// locks. For generic stage/restore this is only an ownership/completeness
    /// guard, not proof that a Git candidate carries valid artifact receipts.
    pub(crate) fn require_pairs(
        &self,
        inventory: &Inventory,
        changes: &BTreeSet<&str>,
    ) -> Result<(), String> {
        for dir in &self.cargo {
            if let Some(owner) = cargo_owner(&inventory.cargo, dir)?
                && !changes.contains(owner)
            {
                return Err(HOLD.into());
            }
        }
        for dir in &self.bundler {
            if let Some(owner) = bundler_owner(&inventory.bundler, dir)?
                && !changes.contains(owner)
            {
                return Err(HOLD.into());
            }
        }
        Ok(())
    }
}

/// Only for the ordinary CLI patch/branch path. Artifact-reviewed callers
/// deliberately reconstruct manifests first and separately bind their locks.
pub(crate) fn ordinary(
    group: &crate::Group,
    files: &BTreeMap<String, String>,
) -> Result<(), String> {
    let targets = Targets::new(group.updates.iter().map(|update| update.dep.file.as_str()));
    if targets.is_empty() {
        return Ok(());
    }
    let mut inventory = Inventory::default();
    for path in files.keys() {
        targets.observe(&mut inventory, path);
    }
    targets.require_pairs(&inventory, &BTreeSet::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_cargo_owner_and_exact_bundler_fallback_preserve_pairs() {
        let targets = Targets::new(["workspace/member/Cargo.toml", "ruby/app/Gemfile"].into_iter());
        let mut inventory = Inventory::default();
        for path in [
            "Cargo.lock",
            "workspace/Cargo.lock",
            "workspace/member-other/Cargo.lock",
            "workspace/member/sub/Cargo.lock",
            "Gemfile.lock",
            "ruby/Gemfile.lock",
        ] {
            targets.observe(&mut inventory, path);
        }
        assert!(
            targets
                .require_pairs(&inventory, &BTreeSet::from(["Cargo.lock", "Gemfile.lock"]))
                .is_err()
        );
        assert!(
            targets
                .require_pairs(
                    &inventory,
                    &BTreeSet::from(["workspace/Cargo.lock", "Gemfile.lock"])
                )
                .is_ok()
        );
        targets.observe(&mut inventory, "workspace/member/Cargo.lock");
        targets.observe(&mut inventory, "ruby/app/Gemfile.lock");
        assert!(
            targets
                .require_pairs(
                    &inventory,
                    &BTreeSet::from(["workspace/Cargo.lock", "Gemfile.lock"])
                )
                .is_err()
        );
        assert!(
            targets
                .require_pairs(
                    &inventory,
                    &BTreeSet::from(["workspace/member/Cargo.lock", "ruby/app/Gemfile.lock"])
                )
                .is_ok()
        );
        targets.observe(&mut inventory, "workspace/member/CARGO.LOCK");
        assert!(
            targets
                .require_pairs(
                    &inventory,
                    &BTreeSet::from(["workspace/member/Cargo.lock", "ruby/app/Gemfile.lock"])
                )
                .is_err()
        );
    }

    #[test]
    fn unrelated_sibling_or_child_locks_do_not_claim_a_manifest() {
        let targets = Targets::new(["a/member/Cargo.toml", "ruby/app/Gemfile"].into_iter());
        let mut inventory = Inventory::default();
        for path in [
            "a/member-other/Cargo.lock",
            "a/member/sub/Cargo.lock",
            "b/Cargo.lock",
            "ruby/Gemfile.lock",
            "ruby/app-old/Gemfile.lock",
        ] {
            targets.observe(&mut inventory, path);
        }
        assert!(targets.require_pairs(&inventory, &BTreeSet::new()).is_ok());
    }
    #[test]
    fn reverse_cargo_owner_requires_exact_qualified_lock_and_manifest() {
        let targets = Targets::new(
            [
                "workspace/member/Cargo.toml",
                "other/Cargo.toml",
                "nested/child/Cargo.toml",
            ]
            .into_iter(),
        );
        let mut inventory = Inventory::default();
        for path in [
            "Cargo.lock",
            "workspace/Cargo.lock",
            "other/Cargo.lock",
            "workspace/member-other/Cargo.lock",
            "nested/child/Cargo.lock",
        ] {
            targets.observe(&mut inventory, path);
        }
        let good = BTreeSet::from([
            "workspace/member/Cargo.toml",
            "workspace/Cargo.lock",
            "other/Cargo.toml",
            "other/Cargo.lock",
        ]);
        assert!(Targets::require_cargo_lock_pairs(&inventory, &good, Some(&good)).is_ok());
        for omitted in [
            "workspace/member/Cargo.toml",
            "workspace/Cargo.lock",
            "other/Cargo.toml",
            "other/Cargo.lock",
        ] {
            let mut qualified = good.clone();
            qualified.remove(omitted);
            assert!(
                Targets::require_cargo_lock_pairs(&inventory, &good, Some(&qualified)).is_err()
            );
        }
        for unrelated in [
            "Cargo.lock",
            "workspace/member-other/Cargo.lock",
            "nested/child/Cargo.lock",
            "WORKSPACE/Cargo.lock",
            "workspace/CARGO.LOCK",
            "workspace/Cargo.lock.",
        ] {
            let mut changed = good.clone();
            changed.insert(unrelated);
            assert!(Targets::require_cargo_lock_pairs(&inventory, &changed, None).is_err());
        }
        assert!(
            Targets::require_cargo_lock_pairs(
                &inventory,
                &BTreeSet::from(["workspace/Cargo.lock", "workspace/member/CARGO.TOML"]),
                None
            )
            .is_err()
        );
    }
}
