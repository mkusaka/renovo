//! Unlocked single-dependency Cargo.toml with a supplied sparse index.
use super::{Age, PreparedPlan, Versioning, unlocked_scopes};
use crate::{Dependency, registry::CrateSparse, snapshot::Input};
use std::collections::BTreeMap;
use toml_edit::ImDocument;

const INVALID: &str = "unsupported crate sparse snapshot";

fn plain_owner(input: &Input, dep: &Dependency) -> Option<()> {
    unlocked_scopes::Memo::new(Some(&input.files))
        .cargo(&dep.file)
        .ok()?;
    if dep.manager != "cargo"
        || dep.datasource != "crate"
        || input.files.contains_key(".cargo/config.toml")
        || input.files.contains_key(".cargo/config")
    {
        return None;
    }
    // Physical declarations must agree with extraction. No aliases,
    // workspace inheritance, renamed sources or unobserved second pins.
    let doc = ImDocument::parse(input.files.get(&dep.file)?).ok()?;
    let package = doc.get("package")?.as_table()?;
    let table = doc.get("dependencies")?.as_table()?;
    if doc.as_table().len() != 2
        || package.len() != 2
        || !package.get("name")?.is_str()
        || !package.get("version")?.is_str()
        || table.len() != 1
        || table.get(&dep.name)?.as_str()? != dep.current
    {
        return None;
    }
    Some(())
}

impl PreparedPlan {
    pub(super) fn bind_crate_sparse(
        &mut self,
        mut pages: BTreeMap<String, CrateSparse>,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        let manager = self.cfg.managers.get("cargo");
        if pages.len() != 1
            || !matches!(self.cfg.versioning, Versioning::Cargo)
            || self.cfg.range_strategy.is_some()
            || manager.is_some_and(|m| m.range_strategy.is_some())
            || !self.cfg.package_rules.is_empty()
            || input.node_index.is_some()
            || input.pypi_projects.is_some()
            || input.npm_packuments.is_some()
            || input.github_release_pages.is_some()
            || !input.releases.is_empty()
            || input.sources.is_some()
        {
            return Err(INVALID);
        }
        plain_owner(input, dep).ok_or(INVALID)?;
        let key = format!("crate:{}", dep.name);
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = pages
            .remove(&key)
            .ok_or(INVALID)?
            .catalog(&dep.name, clock.now)?;
        let current = dep.current.strip_prefix('=').unwrap_or(&dep.current);
        let yanked = catalog.get(current).ok_or(INVALID)?.yanked;
        // An undated record is not a zero timestamp. A partially dated
        // index needs an unobserved lookup; never plan it as complete.
        let dated = catalog.values().filter(|r| r.published.is_some()).count();
        if dated != catalog.len()
            && (dated != 0
                || [
                    self.cfg.minimum_release_age,
                    manager.and_then(|m| m.minimum_release_age),
                    self.cfg.major.minimum_release_age,
                    self.cfg.minor.minimum_release_age,
                    self.cfg.patch.minimum_release_age,
                ]
                .into_iter()
                .flatten()
                .any(|age| age.0 > 0))
        {
            return Err(INVALID);
        }
        let mut labels = Vec::new();
        let mut dates = BTreeMap::new();
        for (label, release) in catalog {
            // The source's default ignoreDeprecated filter depends on
            // the current release. Never remove the current pin itself.
            if yanked || !release.yanked {
                if let Some(stamp) = release.published {
                    dates.insert(label.clone(), stamp);
                }
                labels.push(label);
            }
        }
        if !dates.is_empty() {
            clock.published.insert(key.clone(), dates);
        }
        input.releases.insert(key, labels);
        if self.cfg.minimum_release_age_buffer.is_none() {
            self.cfg
                .managers
                .entry("cargo")
                .or_default()
                .minimum_release_age_buffer
                .get_or_insert(Age(30 * 60));
        }
        Ok(())
    }
}
