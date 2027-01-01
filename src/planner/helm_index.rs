//! Bind exactly one unlocked v2 chart to the observed index before using
//! the ordinary plan and literal replacement machinery.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::HelmIndex, snapshot::Input};

const INVALID: &str = "unsupported supplied Helm chart";
const FILE: &str = "Chart.yaml";

fn canonical_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !matches!(name, "true" | "false" | "null")
}

fn owner(input: &Input, dep: &Dependency) -> Option<()> {
    if dep.file != FILE || dep.manager != "helmv3" || dep.datasource != "helm" {
        return None;
    }
    // No second chart, existing solver companion, or sibling ownership.
    if input.files.keys().any(|path| {
        let leaf = path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim_end_matches(['.', ' ']);
        path != FILE
            && ["Chart.yaml", "Chart.yml", "Chart.lock"]
                .iter()
                .any(|name| leaf.eq_ignore_ascii_case(name))
    }) {
        return None;
    }

    // Extraction supplies the literal span, not the repository or the
    // root version. Match those independently, including all declarations.
    let body = input.files.get(FILE)?;
    let mut lines = body.lines();
    let api_version = lines.next()?;
    let name = lines.next()?.strip_prefix("name: ")?;
    let root = lines.next()?.strip_prefix("version: ")?;
    if api_version != "apiVersion: v2"
        || !canonical_name(name)
        || !canonical_name(&dep.name)
        || Versioning::Helm.current(root).is_none()
        || Versioning::Helm.current(&dep.current).is_none()
        || body.matches(&dep.current).count() != 1
        || lines.next()? != "dependencies:"
        || lines.next()?.strip_prefix("  - name: ")? != dep.name
        || lines
            .next()?
            .strip_prefix("    version: \"")?
            .strip_suffix('"')?
            != dep.current
        || lines.next()?.strip_prefix("    repository: ")? != HelmIndex::REGISTRY
        || lines.next().is_some()
    {
        return None;
    }
    Some(())
}

impl PreparedPlan {
    pub(super) fn bind_helm_index(
        &mut self,
        page: HelmIndex,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        // Keep the caller's ordinary (implicit) comparison. The accepted
        // intersection consists only of canonical Helm stable triplets;
        // explicit literal-mode rules and range strategies remain separate.
        if self.cfg.root_versioning_explicit
            || !matches!(self.cfg.versioning, Versioning::Semver)
            || self.cfg.range_strategy.is_some()
            || self.cfg.manager_range("helmv3").is_some()
            || self.cfg.package_rules.iter().any(|rule| {
                rule.uses_source()
                    || rule.versioning.is_some()
                    || rule.range_strategy.is_some()
                    || rule.match_current_age.is_some()
                    || rule.match_current_version.is_some()
            })
            || !input.releases.is_empty()
            || input.sources.is_some()
            || input.github_release_pages.is_some()
            || input.node_index.is_some()
            || input.npm_packuments.is_some()
            || input.pypi_projects.is_some()
            || input.crate_sparse.is_some()
            || input.html_cdnjs.is_some()
        {
            return Err(INVALID);
        }
        owner(input, dep).ok_or(INVALID)?;
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page.catalog(&dep.name, clock.now)?;
        if !catalog.published.contains_key(&dep.current)
            || catalog
                .labels
                .iter()
                .any(|label| Versioning::Helm.current(label).is_none())
        {
            return Err(INVALID);
        }
        // The Helm index schema does not turn a raw deprecated field
        // into a release filter. Use every selected version with its date.
        let key = format!("helm:{}", dep.name);
        clock.published.insert(key.clone(), catalog.published);
        input.releases.insert(key, catalog.labels);
        self.cfg
            .minimum_release_age_buffer
            .get_or_insert(Age(30 * 60));
        Ok(())
    }
}
