//! Keep manifest-only edits from bypassing unsupported NuGet lock updates.
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

type Files = BTreeMap<String, String>;

static LOCK_SETTING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i-u:NuGetLockFilePath|RestorePackagesWithLockFile|RestoreLockedMode)")
        .expect("MSBuild lock properties")
});

pub(crate) fn manifest(name: &str) -> bool {
    super::xml::nuget_file(name) && name != "packages.config"
}

pub(crate) fn has_lock_setting(source: &str) -> bool {
    LOCK_SETTING.is_match(source)
}

fn shared(name: &str) -> bool {
    name.ends_with(".props") || name.ends_with(".targets")
}

// NuGet.Client probes this name before packages.lock.json. Only spaces
// become underscores. Dots in the project stem remain significant.
fn project_lock(name: &str) -> Option<String> {
    let (stem, _) = name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| format!("packages.{}.lock.json", stem.replace(' ', "_")))
}

fn named_lock(name: &str) -> bool {
    let Some((prefix, rest)) = name.split_once('.') else {
        return false;
    };
    const SUFFIX: &str = ".lock.json";
    prefix.eq_ignore_ascii_case("packages")
        && rest.len() > SUFFIX.len()
        && rest
            .get(rest.len() - SUFFIX.len()..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(SUFFIX))
}

pub(crate) const HOLD: &str = "NuGet lock verification required";

// Reserved default and project-specific NuGet lock basenames. An arbitrary
// custom NuGetLockFilePath still requires separate ownership evidence.
pub(crate) fn standard_lock(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.eq_ignore_ascii_case("packages.lock.json") || named_lock(name)
}

/// A direct ordinary writer must not treat the supported custom NuGet lock
/// suffix as a free-standing manifest. This is conservative artifact-name
/// protection only; it does NOT establish ownership of arbitrary .json files
/// or make a custom suffix an automatic sibling owner in `needs_source`.
pub(crate) fn direct_lock(path: &str) -> bool {
    let name = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(['.', ' ']);
    const SUFFIX: &str = ".lock.json";
    standard_lock(name)
        || (name.len() > SUFFIX.len()
            && name
                .get(name.len() - SUFFIX.len()..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(SUFFIX)))
}

/// Only index proposed manifests. Both snapshot and tracked Git checks
/// inspect each candidate lock once, without folding directory names.
#[derive(Default)]
pub(crate) struct Scope<'a> {
    manifests: BTreeSet<&'a str>,
    directories: BTreeSet<&'a str>,
    named: BTreeSet<(&'a str, String)>,
    ancestors: BTreeSet<&'a str>,
    central: bool,
}

impl<'a> Scope<'a> {
    pub(crate) fn collect(paths: impl Iterator<Item = &'a str>) -> Result<Self, String> {
        let mut scope = Self::default();
        for path in paths {
            let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
            if direct_lock(path) {
                return Err(HOLD.into());
            }
            if scope.central || !manifest(name) || !scope.manifests.insert(path) {
                continue;
            }
            // A shared declaration may affect a project in any subtree.
            if shared(name) {
                scope.central = true;
                // Still inspect later paths for direct lock artifact edits.
                continue;
            }
            scope.directories.insert(dir);
            if let Some(lock) = project_lock(name) {
                scope.named.insert((dir, lock.to_ascii_lowercase()));
            }
            scope.ancestors.insert("");
            for (end, _) in path.match_indices('/') {
                scope.ancestors.insert(&path[..end]);
                if scope.ancestors.len() > 4096 {
                    return Err(HOLD.into());
                }
            }
        }
        Ok(scope)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }

    /// Reject a matching lock immediately. For other files, indicate
    /// whether the caller must inspect the original for lock settings.
    pub(crate) fn needs_source(&self, path: &str) -> Result<bool, String> {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        if (name.eq_ignore_ascii_case("packages.lock.json")
            && (self.central || self.directories.contains(dir)))
            || (named_lock(name)
                && (self.central
                    || self.directories.contains(dir)
                        && self.named.contains(&(dir, name.to_ascii_lowercase()))))
        {
            return Err(HOLD.into());
        }
        Ok(manifest(name)
            && (self.central
                || self.manifests.contains(path)
                || shared(name) && self.ancestors.contains(dir)))
    }
}

pub(crate) fn check(group: &crate::Group, files: &Files) -> Result<(), String> {
    let scope = Scope::collect(group.updates.iter().map(|u| u.dep.file.as_str()))?;
    if !scope.is_empty() {
        for (file, source) in files {
            // Preserve the conservative shared-edit check for legacy
            // snapshot inputs without expanding Git's tracked blob set.
            let legacy = scope.central && file.rsplit('/').next() == Some("packages.config");
            if (scope.needs_source(file)? || legacy) && has_lock_setting(source) {
                return Err(HOLD.into());
            }
        }
    }
    Ok(())
}
