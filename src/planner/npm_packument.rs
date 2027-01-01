//! Supply historical npm package data to the normal offline planner.
//! Account for every direct declaration in a single unlocked manifest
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
use std::collections::BTreeMap;

const INVALID: &str = "unsupported npm packument snapshot";
const MANIFEST: &str = "package.json";
const DENO: &str = "deno.json";

fn npm_declarations(doc: &serde_json::Value) -> Option<BTreeMap<&str, &str>> {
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
    Some(declared)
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

fn plain_declarations<'a>(
    files: &BTreeMap<String, String>,
    deps: &'a [Dependency],
) -> Option<(&'static str, Vec<&'a Dependency>)> {
    let deno = deps
        .iter()
        .any(|dep| dep.manager == "deno" && dep.datasource == "npm");
    let (manager, manifest) = if deno {
        ("deno", DENO)
    } else {
        ("npm", MANIFEST)
    };
    for path in files.keys() {
        let name = path.rsplit('/').next()?;
        if node_lock_name(name).is_some()
            || (name.eq_ignore_ascii_case(MANIFEST) && path != manifest)
            || (deno
                && path != manifest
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
    }
    let Unique(doc) = from_object::<Unique<true>>(files.get(manifest)?.as_bytes()).ok()?;
    let mut declared = if deno {
        deno_declarations(&doc)?
    } else {
        npm_declarations(&doc)?
    };
    // Admission depends on covering every physical declaration exactly once,
    // not on the number of distinct names in this manifest.
    if declared.is_empty() {
        return None;
    }
    let mut owners = Vec::with_capacity(declared.len());
    for dep in deps {
        if dep.manager != manager && dep.datasource != "npm" && dep.file != manifest {
            continue;
        }
        if dep.manager != manager
            || dep.datasource != "npm"
            || dep.file != manifest
            || declared.remove(dep.name.as_str()) != Some(dep.current.as_str())
        {
            return None;
        }
        owners.push(dep);
    }
    declared.is_empty().then_some((manager, owners))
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

fn release_dates(
    dep: &Dependency,
    package: NpmPackument,
    now: u64,
) -> Option<BTreeMap<String, u64>> {
    let catalog = package.catalog(&dep.name, now)?;
    let latest = npm_rank(&catalog.latest)?;
    if !latest.pre.is_empty() {
        return None;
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
    Some(dates)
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
        let ranges = owners.iter().any(|dep| dep.current.starts_with(['^', '~']));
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
        for dep in owners {
            let key = format!("npm:{}", dep.name);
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
            let dates = release_dates(dep, package, clock.now).ok_or(INVALID)?;
            validated.push((key, dates));
        }
        for (key, dates) in validated {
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
