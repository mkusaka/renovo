//! Bind a supplied PyPI project to one normal exact pin. A yanked file
//! changes upgrade eligibility, not the old registry inventory.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::PypiProject, snapshot::Input};
use std::collections::BTreeMap;
use toml_edit::ImDocument;

const INVALID: &str = "unsupported PyPI project snapshot";

fn plain_owner(dep: &Dependency, text: &str) -> Option<&'static str> {
    let file = dep.file.rsplit('/').next()?;
    let value = format!("=={}", dep.current);
    if text.matches(&value).count() != 1 {
        return None;
    }
    let requirement = format!("{}{value}", dep.name);
    if dep.manager == "pip_requirements" && file == "requirements.txt" {
        return (text.trim() == requirement).then_some("pip_requirements");
    }
    let doc = ImDocument::parse(text).ok()?;
    if doc.as_table().len() != 1 {
        return None;
    }
    match (dep.manager.as_str(), file) {
        ("pipenv", "Pipfile") => {
            let packages = doc.get("packages")?.as_table()?;
            (packages.len() == 1 && packages.get(&dep.name)?.as_str()? == value).then_some("pipenv")
        }
        ("pep621", "pyproject.toml") => {
            let project = doc.get("project")?.as_table()?;
            if !project
                .iter()
                .all(|(k, v)| k == "dependencies" || (k == "name" && v.is_str()))
            {
                return None;
            }
            let list = project.get("dependencies")?.as_array()?;
            (list.len() == 1 && list.get(0)?.as_str()? == requirement).then_some("pep621")
        }
        _ => None,
    }
}

impl PreparedPlan {
    pub(super) fn bind_pypi_project(
        &mut self,
        projects: BTreeMap<String, PypiProject>,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        // Only a single declaration has been compared. In particular,
        // filtering one catalog globally for two different currents could
        // silently change which release the second declaration selects.
        if projects.len() != 1
            || !matches!(self.cfg.versioning, Versioning::Semver | Versioning::Pep440)
            || self
                .cfg
                .package_rules
                .iter()
                .any(|r| r.uses_source() || r.versioning.is_some())
            || input.files.keys().any(|path| {
                matches!(
                    path.rsplit('/').next(),
                    Some("Pipfile.lock" | "poetry.lock" | "pdm.lock" | "uv.lock" | "pylock.toml")
                )
            })
        {
            return Err(INVALID);
        }
        let (key, project) = projects.into_iter().next().ok_or(INVALID)?;
        let name = key.strip_prefix("pypi:").ok_or(INVALID)?;
        let mut python = deps.iter().filter(|d| d.datasource == "pypi");
        let dep = python.next().ok_or(INVALID)?;
        let clock = input.time.as_mut().ok_or(INVALID)?;
        if dep.name != name
            || python.next().is_some()
            || input.releases.contains_key(&key)
            || clock.published.contains_key(&key)
            || input
                .sources
                .as_ref()
                .is_some_and(|sources| sources.contains_key(&key))
        {
            return Err(INVALID);
        }
        let manager =
            plain_owner(dep, input.files.get(&dep.file).ok_or(INVALID)?).ok_or(INVALID)?;
        if deps.iter().filter(|d| d.manager == manager).count() != 1 {
            return Err(INVALID);
        }
        let catalog = project.catalog(name, clock.now)?;
        let current_deprecated = catalog.get(&dep.current).ok_or(INVALID)?.deprecated;
        let mut dates = BTreeMap::new();
        for (version, release) in catalog {
            // The three managers share the same ordering only within the
            // reviewed family of canonical numeric triples.
            if Versioning::Pep440.current(&version).is_none() {
                return Err(INVALID);
            }
            // The source's default ignoreDeprecated does not filter an
            // upgrade from an already deprecated current release.
            if current_deprecated || !release.deprecated {
                dates.insert(version, release.published);
            }
        }
        // Keep the observed default local to the sole manager pin. Root,
        // manager and narrower explicit buffers (including zero) still win.
        if self.cfg.minimum_release_age_buffer.is_none() {
            self.cfg
                .managers
                .entry(manager)
                .or_default()
                .minimum_release_age_buffer
                .get_or_insert(Age(30 * 60));
        }
        input
            .releases
            .insert(key.clone(), dates.keys().cloned().collect());
        clock.published.insert(key, dates);
        Ok(())
    }
}
