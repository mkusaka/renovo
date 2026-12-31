//! Manifest requirements are distinct from the release selected by policy.
use super::{Dependency, Versioning, numeric_pin};
use semver::Version;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, btree_map::Entry};

/// Index original manifests only for section, alias or npm auto policies.
#[derive(Default)]
pub(super) struct Sections<'a> {
    npm: BTreeMap<&'a str, crate::providers::NpmDepTypes>,
    images: BTreeMap<&'a str, Cow<'a, str>>,
    pub(super) typed: crate::providers::declaration_index::Index<'a>,
}

fn docker_names(dep: &Dependency) -> bool {
    dep.datasource == "docker"
        && matches!(
            dep.manager.as_str(),
            "dockerfile" | "docker-compose" | "github-actions"
        )
}

impl<'a> Sections<'a> {
    /// The pinned Dockerfile reader also supplies names to workflow and
    /// Compose readers. The display name must never become a lookup key.
    pub(super) fn index_image(&mut self, dep: &'a Dependency) -> bool {
        if !docker_names(dep) {
            return false;
        }
        let package = dep.name.as_str();
        let Entry::Vacant(entry) = self.images.entry(package) else {
            return true;
        };
        // Prefixes are stripped once each, in the reference reader's order.
        let mut name = package;
        for prefix in ["amd64/", "arm64/", "library/"] {
            name = name.strip_prefix(prefix).unwrap_or(name);
        }
        if let Some((port, path)) = name
            .strip_prefix("quay.io:")
            .and_then(|s| s.split_once('/'))
            && !port.starts_with('0')
            && port.bytes().all(|c| c.is_ascii_digit())
            && port.parse::<u16>().is_ok()
            && !path.is_empty()
        {
            entry.insert(Cow::Owned(format!("quay.io/{path}")));
        } else if name != package && !name.is_empty() {
            entry.insert(Cow::Borrowed(name));
        } else {
            return false;
        }
        true
    }

    /// Read only declarations already indexed during planning. Borrow the
    /// manifest key for labels without cloning it into every update.
    pub(super) fn dep_name<'s>(&'s self, dep: &'s Dependency) -> &'s str {
        if docker_names(dep)
            && let Some(image) = self.images.get(dep.name.as_str())
        {
            return image;
        }
        if matches!(dep.manager.as_str(), "cargo" | "terraform" | "elm") {
            return self.typed.alias(dep).unwrap_or(&dep.name);
        }
        if matches!(dep.manager.as_str(), "npm" | "bun")
            && dep.datasource == "npm"
            && let Some(alias) = self
                .npm
                .get(dep.file.as_str())
                .and_then(|index| index.get(&dep.name, &dep.current))
                .and_then(|item| item.alias.as_deref())
        {
            return alias;
        }
        &dep.name
    }

    pub(super) fn declaration(
        &mut self,
        dep: &'a Dependency,
        files: Option<&BTreeMap<String, String>>,
    ) -> Result<&crate::providers::NpmDeclaration, String> {
        if !matches!(dep.manager.as_str(), "npm" | "bun") || dep.datasource != "npm" {
            return Err("dependency type unavailable for this manager".into());
        }
        let index = match self.npm.entry(dep.file.as_str()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let manifest = files
                    .and_then(|all| all.get(&dep.file))
                    .ok_or("dependency type requires the original manifest")?;
                entry.insert(crate::providers::npm_dep_types(&dep.file, manifest)?)
            }
        };
        index
            .get(&dep.name, &dep.current)
            .ok_or_else(|| "dependency type not found in manifest".into())
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum RangeStrategy {
    Auto,
    Replace,
    Bump,
    Pin,
}

#[derive(Clone, Copy)]
pub(super) enum Projection {
    Exact,
    Tilde,
    Caret,
    WidenPeer,
    WidenTildePeer,
    Major,
    Keep,
    RubyBump(usize),
}

impl Projection {
    pub(super) fn resolve(
        strategy: RangeStrategy,
        dep: &Dependency,
        mode: Versioning,
        prefix: &str,
        raw: &str,
        npm_section: Option<&str>,
    ) -> Result<Self, String> {
        if matches!(strategy, RangeStrategy::Pin) {
            return Err("pin requires a reviewed Node plan".into());
        }
        if matches!(strategy, RangeStrategy::Auto) {
            match npm_section {
                Some("peerDependencies")
                    if matches!(mode, Versioning::Semver | Versioning::Npm) =>
                {
                    if prefix.is_empty() && numeric_pin(raw).is_some_and(|(_, n)| n == 3) {
                        return Ok(Self::Exact);
                    }
                    crate::providers::peer_floor(&dep.current)
                        .ok_or("unsupported npm peer range")?;
                    return Ok(if prefix == "~" {
                        Self::WidenTildePeer
                    } else {
                        Self::WidenPeer
                    });
                }
                Some("peerDependencies") => return Err("unsupported npm peer range".into()),
                Some(
                    "dependencies"
                    | "devDependencies"
                    | "optionalDependencies"
                    | "packageManager"
                    | "devEngines.packageManager",
                ) if matches!(prefix, "" | "^" | "~") => {}
                _ => return Err("auto requires a supported npm declaration".into()),
            }
        }
        if dep.manager == "bundler" && dep.datasource == "rubygems" {
            let (_, precision) = numeric_pin(raw).ok_or("unsupported Ruby requirement")?;
            if !matches!(mode, Versioning::Semver) {
                return Err("unsupported Ruby versioning override".into());
            }
            if prefix.starts_with(">=") && precision == 3 {
                return Ok(match strategy {
                    RangeStrategy::Auto => return Err("auto requires npm".into()),
                    RangeStrategy::Replace => Self::Keep,
                    RangeStrategy::Bump => Self::Exact,
                    RangeStrategy::Pin => return Err("pin requires a reviewed Node plan".into()),
                });
            }
            if !prefix.starts_with("~>") {
                return Err("unsupported Ruby requirement".into());
            }
            // Ruby's pessimistic operator permits only patch updates when
            // three fields are present. One or two fields allow every
            // compatible minor, including when the major component is zero.
            return Ok(match (strategy, precision) {
                (RangeStrategy::Replace, 1 | 2) => Self::Major,
                (RangeStrategy::Replace, 3) => Self::Tilde,
                (RangeStrategy::Bump, 1 | 2) => Self::RubyBump(precision),
                _ => Self::Exact,
            });
        }
        let cargo = match (dep.manager.as_str(), dep.datasource.as_str()) {
            ("cargo", "crate") => true,
            ("npm" | "bun", "npm") => false,
            _ => return Err("unsupported requirement for rangeStrategy".into()),
        };
        let short = cargo && prefix.is_empty() && matches!(strategy, RangeStrategy::Replace);
        if !matches!(mode, Versioning::Semver | Versioning::Npm)
            || !matches!(prefix, "" | "=" | "~" | "^")
            || numeric_pin(raw).is_none_or(|(_, n)| n != 3 && !short)
        {
            return Err("unsupported requirement for rangeStrategy".into());
        }
        Ok(match (strategy, prefix) {
            (RangeStrategy::Replace | RangeStrategy::Auto, "~") => Self::Tilde,
            (RangeStrategy::Replace | RangeStrategy::Auto, "^") => Self::Caret,
            (RangeStrategy::Replace, "") if cargo => Self::Caret,
            _ => Self::Exact,
        })
    }

    pub(super) fn widens_peer(self) -> bool {
        matches!(self, Self::WidenPeer | Self::WidenTildePeer)
    }

    pub(super) fn changes(self, raw: &str, current: &Version, next: &Version) -> bool {
        // Compatible releases do not warrant lowering an existing range.
        !matches!(self, Self::Keep)
            && !raw.starts_with('v')
            && next.pre.is_empty()
            && next.build.is_empty()
            && self.lower_bound(next) > *current
    }

    // Renovate appends a second >= comparator if retaining the original
    // precision would discard a nonzero component of the requested bump.
    pub(super) fn needs_companion(self, next: &Version) -> bool {
        match self {
            Self::RubyBump(1) => next.minor != 0 || next.patch != 0,
            Self::RubyBump(2) => next.patch != 0,
            _ => false,
        }
    }

    pub(super) fn lower_bound(self, next: &Version) -> Version {
        match self {
            Self::Major => Version::new(next.major, 0, 0),
            Self::Caret | Self::WidenPeer if next.major > 0 => Version::new(next.major, 0, 0),
            Self::Caret | Self::WidenPeer if next.minor > 0 => Version::new(0, next.minor, 0),
            Self::Tilde | Self::WidenTildePeer => Version::new(next.major, next.minor, 0),
            _ => Version::new(next.major, next.minor, next.patch),
        }
    }
}

pub(super) enum CatalogBase {
    Declared,
    Published(Version),
    Empty,
    Unsatisfied,
    Unusable,
}

/// With an npm lock snapshot, the releases are a catalog rather than
/// just preselected edit targets. The lowest satisfying published version
/// is the comparison point for bump, even when the declared floor is absent.
pub(super) fn npm_bump_base(
    dep: &Dependency,
    files: Option<&BTreeMap<String, String>>,
    versions: &[String],
    floor: &Version,
    mode: Versioning,
) -> CatalogBase {
    use CatalogBase::{Declared, Empty, Published, Unsatisfied, Unusable};
    let Some(files) = files else { return Declared };
    let Some(prefix) = dep.file.strip_suffix("package.json") else {
        return Declared;
    };
    if !prefix.is_empty() && !prefix.ends_with('/') {
        return Declared;
    }
    let line = match dep.current.as_bytes().first() {
        Some(b'^') => Projection::Caret,
        Some(b'~') => Projection::Tilde,
        _ => return Declared,
    };
    if !floor.pre.is_empty()
        || !floor.build.is_empty()
        || !files.contains_key(&format!("{prefix}package-lock.json"))
    {
        return Declared;
    }
    if versions.is_empty() {
        return Empty;
    }
    let lower = line.lower_bound(floor);
    let mut minimum = None;
    let mut usable = false;
    for release in versions {
        let Some((candidate, _)) = mode.current(release) else {
            continue;
        };
        usable = true;
        if candidate == *floor {
            return Declared;
        }
        if candidate > *floor
            && candidate.pre.is_empty()
            && candidate.build.is_empty()
            && line.lower_bound(&candidate) == lower
            && minimum.as_ref().is_none_or(|other| candidate < *other)
        {
            minimum = Some(candidate);
        }
    }
    minimum.map_or(if usable { Unsatisfied } else { Unusable }, Published)
}

#[cfg(test)]
mod tests {
    use crate::{planner::plan, providers};
    use std::collections::BTreeMap;

    // Stable manifest examples from the pinned npm and Cargo getNewValue
    // APIs. A compatible range is represented by no manifest edit.
    #[test]
    fn captured_requirements_round_trip_through_the_editor() -> Result<(), String> {
        for (cargo, current, release, replace, bump) in [
            (false, "1.2.3", "2.3.7", "2.3.7", "2.3.7"),
            (false, "^1.2.3", "1.3.5", "^1.2.3", "^1.3.5"),
            (false, "^1.2.3", "2.3.7", "^2.0.0", "^2.3.7"),
            (false, "~1.2.3", "1.2.4", "~1.2.3", "~1.2.4"),
            (false, "~0.0.1", "0.0.2", "~0.0.1", "~0.0.2"),
            (false, "~1.2.3", "1.3.5", "~1.3.0", "~1.3.5"),
            (false, "^0.4.1", "0.5.5", "^0.5.0", "^0.5.5"),
            (false, "^0.0.0", "0.0.1", "^0.0.1", "^0.0.1"),
            (true, "1.2.3", "1.3.5", "1.2.3", "1.3.5"),
            (true, "1.2.3", "2.3.7", "2.0.0", "2.3.7"),
            (true, "=1.2.3", "2.3.7", "=2.3.7", "=2.3.7"),
            (true, "~1.2.3", "2.3.7", "~2.3.0", "~2.3.7"),
            (true, "0.0.1", "0.1.5", "0.1.0", "0.1.5"),
            (true, "0.4.1", "0.5.5", "0.5.0", "0.5.5"),
        ] {
            let (file, key, source) = if cargo {
                (
                    "Cargo.toml",
                    "crate:a",
                    format!("[dependencies]\na = '{current}'\n"),
                )
            } else {
                (
                    "package.json",
                    "npm:a",
                    format!(r#"{{"dependencies":{{"a":"{current}"}}}}"#),
                )
            };
            let deps = providers::extract(file, &source)?;
            assert_eq!(deps.len(), 1);
            let catalog = BTreeMap::from([(key.to_owned(), vec![release.to_owned()])]);
            for (config, expected) in [
                ("{extends:[':preserveSemverRanges']}", replace),
                ("{rangeStrategy:'replace'}", replace),
                (
                    "{rangeStrategy:'replace',packageRules:[{matchPackageNames:['a'],rangeStrategy:'bump'}]}",
                    bump,
                ),
            ] {
                let groups = plan(config, &deps, &catalog)?;
                if expected == current {
                    assert!(groups.is_empty());
                    continue;
                }
                assert_eq!(groups.len(), 1);
                let edited = providers::edit(&source, &groups[0].updates[0])?;
                assert_eq!(edited, source.replace(current, expected));
                assert!(plan(config, &providers::extract(file, &edited)?, &catalog)?.is_empty());
            }
        }
        Ok(())
    }

    #[test]
    fn reject_ambiguous_scopes_and_unsupported_strategies() -> Result<(), String> {
        let deps = providers::extract("Cargo.toml", "[dependencies]\na = '0.4'\n")?;
        let catalog = BTreeMap::from([("crate:a".to_owned(), vec!["1.3.7".to_owned()])]);
        for config in [
            "{rangeStrategy:'bump'}",
            "{rangeStrategy:'pin'}",
            "{packageRules:[{matchUpdateTypes:['major'],rangeStrategy:'replace'}]}",
            "{rangeStrategy:'replace',versioning:'loose'}",
        ] {
            assert!(plan(config, &deps, &catalog).is_err());
        }
        assert_eq!(
            plan("{rangeStrategy:'replace'}", &deps, &catalog)?[0].updates[0].next,
            "1.0"
        );
        Ok(())
    }

    #[test]
    fn compatible_targets_and_noncanonical_tags_do_not_shadow_eligible_lines() -> Result<(), String>
    {
        let deps = providers::extract("package.json", r#"{"dependencies":{"a":"~1.2.3"}}"#)?;
        let mut releases = vec!["1.2.4".to_owned(); 40];
        releases.extend(["1.3.5", "1.4.7+build", "v1.5.0", "1.6.0-beta"].map(String::from));
        let catalog = BTreeMap::from([("npm:a".to_owned(), releases)]);
        let groups = plan("{rangeStrategy:'replace'}", &deps, &catalog)?;
        assert_eq!(groups[0].updates[0].next, "~1.3.0");
        Ok(())
    }

    #[test]
    fn frozen_cargo_defaults_and_ordered_package_rules() -> Result<(), String> {
        #[derive(serde::Deserialize)]
        struct Snapshot {
            files: BTreeMap<String, String>,
            releases: BTreeMap<String, Vec<String>>,
        }
        let sample: Snapshot = serde_json::from_str(include_str!(
            "../../fixtures/cargo-ranges/self.snapshot.json"
        ))
        .map_err(|_| "invalid self-host fixture")?;
        let mut deps = Vec::new();
        for (file, text) in &sample.files {
            deps.extend(providers::extract(file, text)?);
        }
        assert_eq!(deps.len(), 14);
        let rules = r#"{
          packageRules:[
            {matchManagers:['cargo'],matchDatasources:['crate'],rangeStrategy:'replace',groupName:'Rust'},
            {matchFileNames:['fuzz/Cargo.toml'],groupName:'Fuzz'},
            {matchPackageNames:['serde','regex'],groupName:'Runtime'}
          ]
        }"#;
        let actual = |config: &str| -> Result<Vec<(String, String)>, String> {
            let (groups, warnings) =
                crate::planner::plan_with_diagnostics(config, &deps, &sample.releases)?;
            assert!(warnings.is_empty());
            Ok(groups
                .into_iter()
                .map(|group| {
                    let mut edits = group
                        .updates
                        .into_iter()
                        .map(|u| format!("{}={}", u.dep.name, u.next))
                        .collect::<Vec<_>>();
                    edits.sort();
                    (group.name, edits.join(","))
                })
                .collect::<Vec<_>>())
        };
        for (config, expected) in [
            (
                "{}",
                vec![
                    ("crate:globset", "globset=0.5"),
                    ("crate:globset (major)", "globset=2.0"),
                    ("crate:libfuzzer-sys", "libfuzzer-sys=0.5"),
                    ("crate:libfuzzer-sys (major)", "libfuzzer-sys=2.0"),
                    ("crate:regex (major)", "regex=3"),
                    ("crate:serde (major)", "serde=3"),
                ],
            ),
            (
                rules,
                vec![
                    ("Fuzz", "libfuzzer-sys=0.5"),
                    ("Fuzz (major)", "libfuzzer-sys=2.0"),
                    ("Runtime (major)", "regex=3,serde=3"),
                    ("Rust", "globset=0.5"),
                    ("Rust (major)", "globset=2.0"),
                ],
            ),
        ] {
            assert_eq!(
                actual(config)?,
                expected
                    .into_iter()
                    .map(|(name, edits)| (name.to_owned(), edits.to_owned()))
                    .collect::<Vec<_>>()
            );
        }
        // A matching set of manifest edits on this input cannot authorize
        // dropping the other policies in the complete upstream bundle.
        assert!(actual("{extends:['config:recommended']}").is_err());
        Ok(())
    }
}
