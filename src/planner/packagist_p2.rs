//! One exact unlocked Composer declaration and observed complete P2 pages.
use super::{PreparedPlan, Versioning};
use crate::{Dependency, registry::PackagistP2, snapshot::Input, unique_json::Unique};

const INVALID: &str = "unsupported supplied Composer exact declaration";

fn owner(input: &Input, dep: &Dependency) -> bool {
    if dep.file != "composer.json"
        || dep.manager != "composer"
        || dep.datasource != "packagist"
        || input.files.len() != 1
    {
        return false;
    }
    let Some(text) = input.files.get("composer.json") else {
        return false;
    };
    let Ok(Unique(value)) = serde_json::from_str::<Unique<false>>(text) else {
        return false;
    };
    let Some(map) = value.as_object() else {
        return false;
    };
    let Some((key, section)) = map.iter().next() else {
        return false;
    };
    let Some(section) = section.as_object() else {
        return false;
    };
    map.len() == 1
        && matches!(key.as_str(), "require" | "require-dev")
        && section.len() == 1
        && section.get(&dep.name).and_then(serde_json::Value::as_str) == Some(dep.current.as_str())
}

impl PreparedPlan {
    pub(super) fn bind_packagist_p2(
        &mut self,
        page: PackagistP2,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        let cfg = &self.cfg;
        if !owner(input, dep)
            || !matches!(cfg.versioning, Versioning::Composer)
            || !cfg.root_versioning_explicit
            || cfg.separate_major_minor != Some(false)
            || cfg.separate_multiple_major == Some(true)
            || cfg.separate_multiple_minor == Some(true)
            || cfg.separate_minor_patch == Some(true)
            || cfg.range_strategy.is_some()
            || !cfg.managers.is_empty()
            || !cfg.package_rules.is_empty()
            || cfg.allowed_versions.is_some()
            || self.optional_npm_timestamp
            || [&cfg.major, &cfg.minor, &cfg.patch].iter().any(|kind| {
                kind.minimum_release_age.is_some() || kind.minimum_release_age_buffer.is_some()
            })
            || !input.releases.is_empty()
            || input.sources.is_some()
            || input.github_release_pages.is_some()
            || input.node_index.is_some()
            || input.npm_packuments.is_some()
            || input.pypi_projects.is_some()
            || input.crate_sparse.is_some()
            || input.helm_index.is_some()
            || input.hex_public.is_some()
            || input.html_cdnjs.is_some()
            || input.maven_literal.is_some()
            || input.galaxy_role.is_some()
            || cfg.minimum_release_age.is_none()
            || cfg.minimum_release_age_buffer.is_none()
        {
            return Err(INVALID);
        }
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page.catalog(&dep.name, &dep.current, clock.now)?;
        let key = format!("packagist:{}", dep.name);
        clock.published.insert(key.clone(), catalog.published);
        input.releases.insert(key, catalog.labels);
        Ok(())
    }
}
