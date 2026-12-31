//! The pinned Bazel extractor consults a sibling `.bazelrc` and its imports
//! for registry options. Ordinary writes cannot assume the default registry
//! when that context is unmodeled. This is not a solver lock artifact guard.
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const HOLD: &str = "Bazel registry metadata requires explicit review";

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(root, _)| root)
}
fn basename(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(['.', ' '])
}
fn module(path: &str) -> bool {
    let name = basename(path);
    const SUFFIX: &str = ".MODULE.bazel";
    name.eq_ignore_ascii_case("MODULE.bazel")
        || name
            .len()
            .checked_sub(SUFFIX.len())
            .and_then(|start| name.get(start..))
            .is_some_and(|tail| tail.eq_ignore_ascii_case(SUFFIX))
}

#[derive(Default)]
pub(crate) struct Targets<'a>(BTreeSet<&'a str>);

impl<'a> Targets<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        Self(paths.filter(|path| module(path)).map(directory).collect())
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn conflicts(&self, path: &str) -> bool {
        basename(path).eq_ignore_ascii_case(".bazelrc") && self.0.contains(directory(path))
    }
}

/// Only ordinary write/reconstruction authority is checked here. Raw
/// dependency observations stay available; canonical BCR planning has a
/// separate scope check for the registry assumption even on a no-op plan.
pub(crate) fn check(group: &crate::Group, files: &BTreeMap<String, String>) -> Result<(), String> {
    let targets = Targets::new(group.updates.iter().map(|update| update.dep.file.as_str()));
    if !targets.is_empty() && files.keys().any(|path| targets.conflicts(path)) {
        return Err(HOLD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_module_siblings_and_bazelrc_aliases_conflict() {
        let targets = Targets::new(["app/MODULE.bazel", "nested/part.MODULE.bazel"].into_iter());
        for marker in ["app/.bazelrc", "nested/.BAZELRC", "nested/.bazelrc."] {
            assert!(targets.conflicts(marker));
        }
        for marker in [
            ".bazelrc",
            "app-old/.bazelrc",
            "app/child/.bazelrc",
            "nested/.bazelrc.bak",
            "nested/MODULE.bazel.lock",
        ] {
            assert!(!targets.conflicts(marker));
        }
        let unrelated = Targets::new(["app/.bazelrc", "app/MODULE.bazel.backup"].into_iter());
        assert!(unrelated.is_empty());
    }
}
