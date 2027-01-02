//! Bind one ordinary unlocked, canonical Maven direct dependency to a
//! complete supplied coordinate/POM observation. The existing review remains
//! separate; metadata is used only by the offline planner and literal patch.
use super::{PreparedPlan, Versioning};
use crate::{Dependency, registry::maven_review, snapshot::Input};

const INVALID: &str = "unsupported supplied Maven literal";

impl PreparedPlan {
    pub(super) fn bind_maven_literal(
        &mut self,
        page: maven_review::Request,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        let cfg = &self.cfg;
        if dep.file != "pom.xml"
            || dep.manager != "maven"
            || dep.datasource != "maven"
            || input.files.len() != 1
            || !matches!(cfg.versioning, Versioning::Maven)
            || !cfg.root_versioning_explicit
            || cfg.separate_major_minor != Some(false)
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
        {
            return Err(INVALID);
        }
        let body = input.files.get(&dep.file).ok_or(INVALID)?;
        let clock = input
            .time
            .as_mut()
            .filter(|clock| clock.published.is_empty())
            .ok_or(INVALID)?;
        let age = cfg.minimum_release_age.ok_or(INVALID)?.0;
        let buffer = cfg.minimum_release_age_buffer.ok_or(INVALID)?.0;
        let (labels, dates) =
            maven_review::ordinary_catalog(page, body, dep, clock.now, age, buffer)
                .map_err(|_| INVALID)?;
        let key = format!("maven:{}", dep.name);
        clock.published.insert(key.clone(), dates);
        input.releases.insert(key, labels);
        Ok(())
    }
}
