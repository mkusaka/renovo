//! Bounded source-backed manifests for independently compared literal modes.
use crate::{Dependency, unique_json::Unique};
use semver::Version;
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn packagist(name: &str) -> bool {
    let Some((vendor, package)) = name.split_once('/') else {
        return false;
    };
    [vendor, package].iter().all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
    })
}

fn stable_numeric(value: &str) -> bool {
    super::versioning::numeric_pin(value).is_some_and(|(version, width)| {
        width == 3 && version.major.max(version.minor).max(version.patch) < 1_u64 << 53
    })
}

const COMPOSER_HOLD: &str =
    "Composer literal profile requires an unlocked canonical Packagist manifest";
const BAZEL_HOLD: &str = "Bazel literal profile requires a canonical module and default registry";

/// One snapshot pass and one manifest parse, regardless of dependency count.
#[derive(Default)]
pub(super) struct Index {
    composer: BTreeMap<String, BTreeMap<String, String>>,
    composer_locks: Option<BTreeSet<String>>,
    bazel_config_dirs: Option<BTreeSet<String>>,
    hex: BTreeMap<String, BTreeMap<String, String>>,
}

fn composer_manifest(body: &str) -> Result<BTreeMap<String, String>, String> {
    let Unique(raw) = serde_json::from_str::<Unique<true>>(body).map_err(|_| COMPOSER_HOLD)?;
    let root = raw.as_object().ok_or(COMPOSER_HOLD)?;
    // Do not approximate PHP, alternative sources, platform resolution,
    // constraints outside the compared slice or duplicate package owners.
    if [
        "repositories",
        "replace",
        "provide",
        "conflict",
        "minimum-stability",
        "prefer-stable",
        "config",
    ]
    .iter()
    .any(|key| root.contains_key(*key))
    {
        return Err(COMPOSER_HOLD.into());
    }
    let mut names = BTreeMap::new();
    for section in ["require", "require-dev"] {
        let Some(value) = root.get(section) else {
            continue;
        };
        for (name, value) in value.as_object().ok_or(COMPOSER_HOLD)? {
            let value = value.as_str().ok_or(COMPOSER_HOLD)?;
            if !packagist(name)
                || !stable_numeric(value.strip_prefix('^').unwrap_or(value))
                || names.insert(name.clone(), value.to_owned()).is_some()
            {
                return Err(COMPOSER_HOLD.into());
            }
        }
    }
    Ok(names)
}

impl Index {
    pub(super) fn hex(&mut self, files: Option<&Files>, dep: &Dependency) -> Result<(), String> {
        const HOLD: &str =
            "Hex exact profile requires an unlocked canonical Mix or Rebar declaration";
        let files = files.ok_or(HOLD)?;
        if !self.hex.contains_key(&dep.file) {
            let targets = crate::providers::solver_companions::ExtendedTargets::new(
                std::iter::once(dep.file.as_str()),
            );
            if files.keys().any(|path| targets.conflicts(path)) {
                return Err(HOLD.into());
            }
            let body = files.get(&dep.file).ok_or(HOLD)?;
            let mut values = BTreeMap::new();
            for row in crate::providers::hex::declarations(&dep.file, body)? {
                if row.manager != dep.manager
                    || row.datasource != "hex"
                    || !crate::providers::hex::exact(&row.current)
                    || values.insert(row.name, row.current).is_some()
                {
                    return Err(HOLD.into());
                }
            }
            self.hex.insert(dep.file.clone(), values);
        }
        if self.hex.get(&dep.file).and_then(|rows| rows.get(&dep.name)) != Some(&dep.current) {
            return Err(HOLD.into());
        }
        Ok(())
    }

    pub(super) fn composer(
        &mut self,
        files: Option<&Files>,
        dep: &Dependency,
    ) -> Result<(), String> {
        let files = files.ok_or(COMPOSER_HOLD)?;
        let (directory, name) = split(&dep.file);
        let owners = self.composer_locks.get_or_insert_with(|| {
            files
                .keys()
                .filter_map(|path| {
                    let (owner, artifact) = split(path);
                    artifact
                        .trim_end_matches(['.', ' '])
                        .eq_ignore_ascii_case("composer.lock")
                        .then(|| owner.to_owned())
                })
                .collect()
        });
        if name != "composer.json" || owners.contains(directory) {
            return Err(COMPOSER_HOLD.into());
        }
        if !self.composer.contains_key(&dep.file) {
            let body = files.get(&dep.file).ok_or(COMPOSER_HOLD)?;
            self.composer
                .insert(dep.file.clone(), composer_manifest(body)?);
        }
        if self
            .composer
            .get(&dep.file)
            .and_then(|known| known.get(&dep.name))
            != Some(&dep.current)
        {
            return Err(COMPOSER_HOLD.into());
        }
        Ok(())
    }

    pub(super) fn bazel(&mut self, files: Option<&Files>, dep: &Dependency) -> Result<(), String> {
        let files = files.ok_or(BAZEL_HOLD)?;
        let owners = self.bazel_config_dirs.get_or_insert_with(|| {
            files
                .keys()
                .filter_map(|path| {
                    let (owner, name) = split(path);
                    name.trim_end_matches(['.', ' '])
                        .eq_ignore_ascii_case(".bazelrc")
                        .then(|| owner.to_owned())
                })
                .collect()
        });
        let (directory, name) = split(&dep.file);
        if name != "MODULE.bazel" || !files.contains_key(&dep.file) || owners.contains(directory) {
            return Err(BAZEL_HOLD.into());
        }
        Ok(())
    }
}

pub(super) fn devbox_generic(name: &str) -> bool {
    // The pinned manager supplies its own versioning for these six package
    // names. The generic Devbox comparator is not an equivalent fallback.
    !matches!(
        name,
        "nodejs" | "ruby" | "python" | "jdk" | "postgresql" | "go"
    )
}

pub(super) fn caret_contains(current: &Version, release: &Version) -> bool {
    release >= current
        && (release.major == current.major)
        && (current.major != 0 || release.minor == current.minor)
        && (current.major != 0 || current.minor != 0 || release.patch == current.patch)
}

// A Composer default caret replacement specifies a lower-bound value, not a
// concrete selected archive. Do not treat this synthesized range as a receipt.
pub(super) fn caret_replacement(release: &Version) -> Version {
    let minor = if release.major == 0 { release.minor } else { 0 };
    let patch = if release.major == 0 && release.minor == 0 {
        release.patch
    } else {
        0
    };
    Version::new(release.major, minor, patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composer_index_keeps_exact_current_identity_and_deduplicates_manifest_checks() {
        let files = Files::from([(
            "composer.json".into(),
            r#"{"require":{"org/widget":"^1.2.3","org/other":"1.0.0"}}"#.into(),
        )]);
        let mut dep = Dependency {
            current: "^1.2.3".into(),
            datasource: "packagist".into(),
            file: "composer.json".into(),
            manager: "composer".into(),
            name: "org/widget".into(),
        };
        let mut index = Index::default();
        assert!(index.composer(Some(&files), &dep).is_ok());
        assert_eq!(index.composer.len(), 1);
        dep.current = "^1.2.4".into();
        assert!(index.composer(Some(&files), &dep).is_err());
        dep.name = "org/other".into();
        dep.current = "1.0.0".into();
        assert!(index.composer(Some(&files), &dep).is_ok());
        assert_eq!(index.composer.len(), 1);
    }

    #[test]
    fn caret_zero_boundaries_are_explicit() {
        for (current, target, contains, floor) in [
            ((1, 2, 3), (1, 3, 4), true, (1, 0, 0)),
            ((1, 2, 3), (2, 3, 4), false, (2, 0, 0)),
            ((0, 2, 3), (0, 2, 4), true, (0, 2, 0)),
            ((0, 2, 3), (0, 3, 1), false, (0, 3, 0)),
            ((0, 0, 3), (0, 0, 4), false, (0, 0, 4)),
        ] {
            let a = Version::new(current.0, current.1, current.2);
            let b = Version::new(target.0, target.1, target.2);
            assert_eq!(caret_contains(&a, &b), contains);
            assert_eq!(
                caret_replacement(&b),
                Version::new(floor.0, floor.1, floor.2)
            );
        }
    }
}
