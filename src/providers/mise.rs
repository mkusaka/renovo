//! Manifest-only updates cannot verify a local or shared mise lock.
//! Keep borrowed directory prefixes, including the separator, so siblings
//! with a common name prefix do not inadvertently hold each other.
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Targets<'a>(BTreeSet<&'a str>);

impl<'a> Targets<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        Self(
            paths
                .filter_map(|path| {
                    let name = path.rsplit('/').next()?;
                    matches!(name, "mise.toml" | ".mise.toml")
                        .then_some(&path[..path.len() - name.len()])
                })
                .collect(),
        )
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn conflicts(&self, path: &str) -> bool {
        let name = path.rsplit('/').next().unwrap_or_default();
        if !name.eq_ignore_ascii_case("mise.lock") {
            return false;
        }
        // A monorepo declared in .config/mise.toml can own the lock for
        // descendants of its parent. The full config graph is unavailable.
        let directory = &path[..path.len() - name.len()];
        let prefix = directory
            .strip_suffix(".config/")
            .filter(|parent| parent.is_empty() || parent.ends_with('/'))
            .unwrap_or(directory);
        self.0
            .range::<str, _>((
                std::ops::Bound::Included(prefix),
                std::ops::Bound::Unbounded,
            ))
            .next()
            .is_some_and(|target| target.starts_with(prefix))
    }
}

pub(crate) fn check(group: &crate::Group, files: &BTreeMap<String, String>) -> Result<(), String> {
    let targets = Targets::new(group.updates.iter().map(|u| u.dep.file.as_str()));
    if !targets.is_empty() && files.keys().any(|path| targets.conflicts(path)) {
        return Err("mise lock verification required".into());
    }
    Ok(())
}
