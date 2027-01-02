//! Bind the public role metadata to one ordinary, unlocked declaration.
//! Keep the generic label and collection paths independent of this input.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::GalaxyRole, snapshot::Input};

const INVALID: &str = "unsupported supplied Galaxy role";
const FILE: &str = "requirements.yml";

fn owner(input: &Input, dep: &Dependency) -> bool {
    if dep.file != FILE || dep.manager != "ansible-galaxy" || dep.datasource != "galaxy" {
        return false;
    }
    // Extraction alone does not describe alternate source, alias, or sibling
    // declarations. Reconcile the entire supported three-line role block.
    let expected = format!(
        "roles:\n  - name: {}\n    version: \"{}\"",
        dep.name, dep.current
    );
    input
        .files
        .get(FILE)
        .is_some_and(|text| text.lines().eq(expected.lines()))
        && !input.files.keys().any(|path| {
            let leaf = path
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .trim_end_matches(['.', ' ']);
            path != FILE
                && [
                    "requirements.yml",
                    "requirements.yaml",
                    "requirements.ansible.yml",
                    "requirements.ansible.yaml",
                    "galaxy.yml",
                    "galaxy.yaml",
                ]
                .iter()
                .any(|name| leaf.eq_ignore_ascii_case(name))
        })
}

impl PreparedPlan {
    pub(super) fn bind_galaxy_role(
        &mut self,
        page: GalaxyRole,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        if !owner(input, dep)
            || self.optional_npm_timestamp
            || self.cfg.root_versioning_explicit
            || !matches!(self.cfg.versioning, Versioning::Semver)
            || self.cfg.range_strategy.is_some()
            || self.cfg.manager_range("ansible-galaxy").is_some()
            || self.cfg.separate_major_minor != Some(false)
            || self.cfg.separate_multiple_major == Some(true)
            || self.cfg.separate_multiple_minor == Some(true)
            || self.cfg.separate_minor_patch == Some(true)
            || self.cfg.allowed_versions.is_some()
            || !self.cfg.package_rules.is_empty()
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
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page.catalog(&dep.name, clock.now)?;
        // The implicit ordinary order agrees with source PEP 440 only for
        // these canonical, stable, three-component versions. Do not change
        // the existing explicit PEP 440 mode or make it global for roles.
        if !catalog.labels.contains(&dep.current)
            || catalog
                .labels
                .iter()
                .any(|label| Versioning::Pep440.current(label).is_none())
        {
            return Err(INVALID);
        }
        let key = format!("galaxy:{}", dep.name);
        clock.published.insert(key.clone(), catalog.published);
        input.releases.insert(key, catalog.labels);
        self.cfg
            .minimum_release_age_buffer
            .get_or_insert(Age(30 * 60));
        Ok(())
    }
}
