//! Supply historical npm package data to the normal offline planner.
//! Account for every direct declaration in a single unlocked manifest
//! before adding any release labels or treating its dates as complete.
use super::{
    Age, PreparedPlan, Versioning,
    operations::composite::{npm_exact_admitted, npm_rank},
};
use crate::{
    Dependency,
    registry::NpmPackument,
    snapshot::Input,
    unique_json::{Unique, from_object},
    workspace::node_lock_name,
};
use std::collections::BTreeMap;

const INVALID: &str = "unsupported npm packument snapshot";
const MANIFEST: &str = "package.json";

fn plain_pins<'a>(
    files: &BTreeMap<String, String>,
    deps: &'a [Dependency],
) -> Option<Vec<&'a Dependency>> {
    for path in files.keys() {
        let name = path.rsplit('/').next()?;
        if node_lock_name(name).is_some()
            || (name.eq_ignore_ascii_case(MANIFEST) && path != MANIFEST)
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
    let Unique(doc) = from_object::<Unique<true>>(files.get(MANIFEST)?.as_bytes()).ok()?;
    let mut pins = BTreeMap::new();
    for (field, value) in doc.as_object()? {
        match field.as_str() {
            "name" | "version" if value.is_string() => {}
            "private" if value.is_boolean() => {}
            "dependencies" | "devDependencies" => {
                for (name, current) in value.as_object()? {
                    if pins.insert(name.as_str(), current.as_str()?).is_some() {
                        return None;
                    }
                }
            }
            _ => return None,
        }
    }
    // Admission depends on covering every physical pin exactly once,
    // not on the number of distinct names in this manifest.
    if pins.is_empty() {
        return None;
    }
    let mut owners = Vec::with_capacity(pins.len());
    for dep in deps {
        if dep.manager != "npm" && dep.datasource != "npm" && dep.file != MANIFEST {
            continue;
        }
        if dep.manager != "npm"
            || dep.datasource != "npm"
            || dep.file != MANIFEST
            || pins.remove(dep.name.as_str()) != Some(dep.current.as_str())
        {
            return None;
        }
        owners.push(dep);
    }
    pins.is_empty().then_some(owners)
}

fn release_dates(
    dep: &Dependency,
    package: NpmPackument,
    now: u64,
) -> Option<BTreeMap<String, u64>> {
    let catalog = package.catalog(&dep.name, now)?;
    let current = npm_rank(&dep.current)?;
    let latest = npm_rank(&catalog.latest)?;
    if !current.pre.is_empty() || !latest.pre.is_empty() {
        return None;
    }
    let deprecated = catalog.versions.get(&dep.current)?.deprecated;
    let mut dates = BTreeMap::new();
    for (label, release) in catalog.versions {
        let target = npm_rank(&label)?;
        // The exact current remains available to the planner. A release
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
        let owners = plain_pins(&input.files, deps).ok_or(INVALID)?;
        if packages.len() != owners.len()
            || !matches!(self.cfg.versioning, Versioning::Semver | Versioning::Npm)
            || self.cfg.package_rules.iter().any(|rule| {
                rule.uses_source() || rule.versioning.is_some() || rule.match_current_age.is_some()
            })
        {
            return Err(INVALID);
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
        // All npm declarations are covered. Keep explicit root, manager
        // and narrower buffers, including an explicit zero.
        if self.cfg.minimum_release_age_buffer.is_none() {
            self.cfg
                .managers
                .entry("npm")
                .or_default()
                .minimum_release_age_buffer
                .get_or_insert(Age(30 * 60));
        }
        Ok(())
    }
}
