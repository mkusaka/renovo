//! Supply historical npm package data to the normal offline planner.
//! Account for every direct declaration in the unlocked manifests
//! before adding any release labels or treating its dates as complete.
use super::{
    Age, PreparedPlan, RangeStrategy, Versioning,
    operations::composite::{npm_exact_admitted, npm_rank},
};
use crate::{
    Dependency,
    registry::NpmPackument,
    snapshot::Input,
    unique_json::{Unique, from_object},
    workspace::node_lock_name,
};
use semver::{Version, VersionReq};
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "unsupported npm packument snapshot";
const MANIFEST: &str = "package.json";
const DENO: &str = "deno.json";

fn npm_declarations<'a>(
    doc: &'a serde_json::Value,
    manifest: &str,
    independent: bool,
) -> Option<BTreeMap<&'a str, &'a str>> {
    let mut declared = BTreeMap::new();
    for (field, value) in doc.as_object()? {
        match field.as_str() {
            "name" | "version" | "description" | "license" if value.is_string() => {}
            "private" if value.is_boolean() => {}
            "type" if matches!(value.as_str(), Some("module" | "commonjs")) => {}
            // Preserve script names and commands as text. They are neither
            // declarations nor an instruction to run a package manager.
            "scripts"
                if value
                    .as_object()?
                    .values()
                    .all(serde_json::Value::is_string) => {}
            "dependencies" | "devDependencies" | "optionalDependencies" => {
                for (name, current) in value.as_object()? {
                    if declared.insert(name.as_str(), current.as_str()?).is_some() {
                        return None;
                    }
                }
            }
            _ => return None,
        }
    }
    if !declared.values().any(|spec| spec.starts_with("npm:")) {
        return Some(declared);
    }
    // A root alias has two identities. Verify its physical key and
    // section against extraction before indexing its registry name.
    // All siblings must be exact and each packument has one owner.
    if independent {
        return None;
    }
    let extracted = crate::providers::npm_dep_types(MANIFEST, manifest).ok()?;
    let mut packages = BTreeMap::new();
    for (local, spec) in declared {
        let (name, current, alias) = if let Some(target) = spec.strip_prefix("npm:") {
            let (name, current) = target.rsplit_once('@')?;
            if name == local || !crate::lockfile::package_name(local) {
                return None;
            }
            (name, current, Some(local))
        } else {
            (local, spec, None)
        };
        let owner = extracted.get(name, current)?;
        if owner.alias.as_deref() != alias
            || doc.get(owner.section)?.get(local)?.as_str()? != spec
            || !npm_rank(current)?.pre.is_empty()
            || packages.insert(name, current).is_some()
        {
            return None;
        }
    }
    Some(packages)
}

// Deno import keys are aliases. Only a complete npm:NAME@VERSION
// scalar owns a registry observation. A sibling lock is unsupported
// even if the manifest also contains "lock": false.
fn deno_declarations(doc: &serde_json::Value) -> Option<BTreeMap<&str, &str>> {
    let fields = doc.as_object()?;
    if fields.iter().any(|(key, value)| match key.as_str() {
        "imports" => false,
        "lock" => value.as_bool() != Some(false),
        _ => true,
    }) {
        return None;
    }
    let mut declared = BTreeMap::new();
    for (alias, spec) in fields.get("imports")?.as_object()? {
        let (name, current) = spec.as_str()?.strip_prefix("npm:")?.rsplit_once('@')?;
        if alias.is_empty()
            || !npm_rank(current)?.pre.is_empty()
            || declared.insert(name, current).is_some()
        {
            return None;
        }
    }
    Some(declared)
}

type Owners<'a> = BTreeMap<&'a str, Vec<&'a Dependency>>;

fn plain_declarations<'a>(
    files: &BTreeMap<String, String>,
    deps: &'a [Dependency],
) -> Option<(&'static str, Owners<'a>)> {
    let deno = deps
        .iter()
        .any(|dep| dep.manager == "deno" && dep.datasource == "npm");
    let manager = if deno { "deno" } else { "npm" };
    let mut manifests = BTreeMap::new();
    for path in files.keys() {
        let name = path.rsplit('/').next()?;
        if node_lock_name(name).is_some()
            || (name.eq_ignore_ascii_case(MANIFEST) && (deno || name != MANIFEST))
            || (deno
                && path != DENO
                && [DENO, "deno.jsonc", "deno.lock"]
                    .iter()
                    .any(|other| name.eq_ignore_ascii_case(other)))
            || [
                ".npmrc",
                ".yarnrc.yml",
                "pnpm-workspace.yaml",
                "pnpm-workspace.yml",
            ]
            .iter()
            .any(|item| name.eq_ignore_ascii_case(item))
        {
            return None;
        }
        if name == MANIFEST || (deno && path == DENO) {
            manifests.insert(path.as_str(), Vec::new());
        }
    }
    if manifests.is_empty() {
        return None;
    }
    for dep in deps {
        if dep.manager != manager
            && dep.datasource != "npm"
            && !manifests.contains_key(dep.file.as_str())
        {
            continue;
        }
        if dep.manager != manager || dep.datasource != "npm" {
            return None;
        }
        manifests.get_mut(dep.file.as_str())?.push(dep);
    }

    // A package's metadata can be shared only after accounting for
    // each declaration at its actual path. Ranges are still confined
    // to the unlocked root package.json profile.
    let independent = !deno && (manifests.len() > 1 || !manifests.contains_key(MANIFEST));
    let mut owners = Owners::new();
    for (path, members) in manifests {
        let manifest = files.get(path)?;
        let Unique(doc) = from_object::<Unique<true>>(manifest.as_bytes()).ok()?;
        let mut declared = if deno {
            deno_declarations(&doc)?
        } else {
            npm_declarations(&doc, manifest, independent)?
        };
        if declared.is_empty() {
            return None;
        }
        for dep in members {
            if declared.remove(dep.name.as_str()) != Some(dep.current.as_str())
                || (independent && dep.current.starts_with(['^', '~']))
            {
                return None;
            }
            owners.entry(dep.name.as_str()).or_default().push(dep);
        }
        if !declared.is_empty() {
            return None;
        }
    }
    Some((manager, owners))
}

// A lock-free npm auto requirement resolves the same current as
// replace. Prefer non-deprecated satisfying releases, then fall back
// to the full range. A matching latest wins: it is present and clean
// by catalog validation, and the source caps the range at that tag.
fn unlocked_current<'a>(
    declared: &str,
    latest: &Version,
    versions: impl Iterator<Item = (&'a str, bool)>,
) -> Option<(Version, bool)> {
    // Only an explicit caret or tilde plus a stable full triplet.
    // The declared floor need not itself have been published.
    let floor = npm_rank(declared.strip_prefix(['^', '~'])?)?;
    if !floor.pre.is_empty() {
        return None;
    }
    let requirement = VersionReq::parse(declared).ok()?;
    if requirement.matches(latest) {
        return Some((latest.clone(), false));
    }
    let mut best = None;
    for (label, deprecated) in versions {
        let version = npm_rank(label)?;
        if requirement.matches(&version) {
            let candidate = (!deprecated, version);
            if best.as_ref().is_none_or(|previous| candidate > *previous) {
                best = Some(candidate);
            }
        }
    }
    best.map(|(clean, version)| (version, !clean))
}

// Two files can use the same name on opposite sides of the latest
// tag, or use a deprecated and a clean current. Neither a union nor
// an intersection of eligible versions preserves both decisions.
pub(super) struct SharedCatalog {
    latest: Version,
    deprecated: BTreeSet<Version>,
}

impl SharedCatalog {
    pub(super) fn admits(&self, current: &Version, target: &Version) -> bool {
        npm_exact_admitted(
            current,
            &self.latest,
            target,
            self.deprecated.contains(current),
            self.deprecated.contains(target),
        )
    }
}

struct BoundCatalog {
    dates: BTreeMap<String, u64>,
    shared: Option<SharedCatalog>,
}

fn release_dates(owners: &[&Dependency], package: NpmPackument, now: u64) -> Option<BoundCatalog> {
    let (dep, rest) = owners.split_first()?;
    let catalog = package.catalog(&dep.name, now)?;
    let latest = npm_rank(&catalog.latest)?;
    if !latest.pre.is_empty() {
        return None;
    }
    if rest.iter().any(|other| other.current != dep.current) {
        for owner in owners {
            if !npm_rank(&owner.current)?.pre.is_empty()
                || !catalog.versions.contains_key(&owner.current)
            {
                return None;
            }
        }
        let mut dates = BTreeMap::new();
        let mut deprecated = BTreeSet::new();
        for (label, release) in catalog.versions {
            let version = npm_rank(&label)?;
            if release.deprecated {
                deprecated.insert(version);
            }
            dates.insert(label, release.published);
        }
        return Some(BoundCatalog {
            dates,
            shared: Some(SharedCatalog { latest, deprecated }),
        });
    }
    let (current, deprecated) = if dep.current.starts_with(['^', '~']) {
        unlocked_current(
            &dep.current,
            &latest,
            catalog
                .versions
                .iter()
                .map(|(version, row)| (version.as_str(), row.deprecated)),
        )?
    } else {
        let exact = npm_rank(&dep.current)?;
        if !exact.pre.is_empty() {
            return None;
        }
        (exact, catalog.versions.get(&dep.current)?.deprecated)
    };
    let mut dates = BTreeMap::new();
    for (label, release) in catalog.versions {
        let target = npm_rank(&label)?;
        // The resolved current remains available to the planner. A release
        // above the latest tag can be considered only if current is too.
        if target == current
            || npm_exact_admitted(&current, &latest, &target, deprecated, release.deprecated)
        {
            dates.insert(label, release.published);
        }
    }
    Some(BoundCatalog {
        dates,
        shared: None,
    })
}

impl PreparedPlan {
    pub(super) fn bind_npm_packuments(
        &mut self,
        mut packages: BTreeMap<String, NpmPackument>,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let (manager, owners) = plain_declarations(&input.files, deps).ok_or(INVALID)?;
        if packages.len() != owners.len()
            || !matches!(self.cfg.versioning, Versioning::Semver | Versioning::Npm)
            || self.cfg.package_rules.iter().any(|rule| {
                rule.uses_source() || rule.versioning.is_some() || rule.match_current_age.is_some()
            })
        {
            return Err(INVALID);
        }
        let ranges = owners
            .values()
            .flatten()
            .any(|dep| dep.current.starts_with(['^', '~']));
        let strategy = self.cfg.manager_range(manager).or(self.cfg.range_strategy);
        if manager == "deno" {
            let automatic = |value| matches!(value, None | Some(RangeStrategy::Auto));
            if !automatic(strategy)
                || self
                    .cfg
                    .package_rules
                    .iter()
                    .any(|rule| !automatic(rule.range_strategy))
            {
                return Err(INVALID);
            }
        }
        if ranges {
            let unsupported =
                |setting| matches!(setting, Some(RangeStrategy::Bump | RangeStrategy::Pin));
            // The ordinary rule engine sees the declared floor, not the
            // observed current, for matchCurrentVersion. Do not conflate them.
            if unsupported(strategy)
                || self.cfg.package_rules.iter().any(|rule| {
                    unsupported(rule.range_strategy) || rule.match_current_version.is_some()
                })
            {
                return Err(INVALID);
            }
        }
        let clock = input.time.as_mut().ok_or(INVALID)?;
        let mut validated = Vec::with_capacity(owners.len());
        for (name, group) in owners {
            let key = format!("npm:{name}");
            let package = packages.remove(&key).ok_or(INVALID)?;
            if input.releases.contains_key(&key)
                || clock.published.contains_key(&key)
                || input
                    .sources
                    .as_ref()
                    .is_some_and(|sources| sources.contains_key(&key))
            {
                return Err(INVALID);
            }
            let bound = release_dates(&group, package, clock.now).ok_or(INVALID)?;
            validated.push((key, bound));
        }
        for (key, BoundCatalog { dates, shared }) in validated {
            if let Some(shared) = shared {
                self.npm_shared.insert(key.clone(), shared);
            }
            input
                .releases
                .insert(key.clone(), dates.keys().cloned().collect());
            clock.published.insert(key, dates);
        }
        // Project selected releases back onto their npm compatibility
        // lines. Keep the exact-only and label-only policies unchanged.
        if ranges && strategy.is_none() {
            self.cfg.managers.entry("npm").or_default().range_strategy = Some(RangeStrategy::Auto);
        }
        // All observed declarations are covered. Keep explicit root, manager
        // and narrower buffers, including an explicit zero.
        if self.cfg.minimum_release_age_buffer.is_none() {
            self.cfg
                .managers
                .entry(manager)
                .or_default()
                .minimum_release_age_buffer
                .get_or_insert(Age(30 * 60));
        }
        Ok(())
    }
}
