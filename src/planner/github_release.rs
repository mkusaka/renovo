//! Bind supplied GitHub pages to ordinary literal declarations, before
//! selection. A shared repo cannot silently opt another manager in.
use super::{PreparedPlan, TimeContext, Versioning, release_owners::Owners};
use crate::{Dependency, providers::actions_inputs, registry::GithubReleasePage};
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "unsupported GitHub release snapshot";

fn owner(repo: &str) -> Option<&'static str> {
    match repo {
        "hashicorp/terraform" => Some("terraform-version"),
        "gruntwork-io/terragrunt" => Some("terragrunt-version"),
        "scalameta/scalafmt" => Some("scalafmt"),
        _ => None,
    }
}

fn supported_file(manager: &str, text: &str, current: &str) -> bool {
    match manager {
        // Native extraction found a single quoted pin. Do not infer that
        // the upstream unanchored matcher sees the same one in a file with
        // another version token or an uncommented, unquoted first value.
        "scalafmt" => {
            text.matches("version").count() == 1
                && text.matches(current).count() == 1
                && text.lines().any(|line| {
                    line.strip_prefix("version")
                        .and_then(|s| s.trim_start_matches(' ').strip_prefix('='))
                        .and_then(|s| s.trim_start_matches(' ').strip_prefix('"'))
                        .and_then(|s| s.strip_prefix(current))
                        .is_some_and(|s| s.starts_with('"'))
                })
        }
        // Extraction already binds this input to a literal setup step.
        // Hold ambiguous repetitions rather than claiming that the source
        // replacement worker would edit a specific occurrence.
        "github-actions" => text.matches(current).count() == 1,
        _ => text.trim() == current,
    }
}

/// A partial tag is a separate dependency, not a runtime release. Keep
/// files where that tag is present in the ordinary labels. No digest,
/// managed lock or unobserved action reference is inferred from the page.
fn observed_workflows<'a>(
    action: &str,
    deps: &'a [Dependency],
    files: &BTreeMap<String, String>,
    labels: &BTreeMap<String, Vec<String>>,
) -> Result<BTreeSet<&'a str>, &'static str> {
    if files.contains_key(".github/workflows/actions.lock") {
        return Err(INVALID);
    }
    let tags: BTreeSet<_> = labels
        .get(&format!("github-tags:{action}"))
        .ok_or(INVALID)?
        .iter()
        .map(String::as_str)
        .collect();
    Ok(deps
        .iter()
        .filter(|d| {
            d.manager == "github-actions"
                && d.datasource == "github-tags"
                && d.name == action
                && d.file.starts_with(".github/workflows/")
                && (d.file.ends_with(".yml") || d.file.ends_with(".yaml"))
                && tags.contains(d.current.as_str())
        })
        .map(|d| d.file.as_str())
        .collect())
}

impl PreparedPlan {
    /// Only for the ordinary offline plan and patch commands. Pages are
    /// supplied observations, not authority to stage or access a provider.
    #[doc(hidden)]
    pub fn with_github_release_pages(
        self,
        pages: BTreeMap<String, GithubReleasePage>,
        deps: &[Dependency],
        files: &BTreeMap<String, String>,
        releases: &mut BTreeMap<String, Vec<String>>,
        time: Option<&mut TimeContext>,
        sources: &mut Option<BTreeMap<String, Option<String>>>,
    ) -> Result<Self, &'static str> {
        self.with_github_owners(pages, Owners::plain(deps, files), releases, time, sources)
    }

    pub(super) fn with_github_owners(
        mut self,
        pages: BTreeMap<String, GithubReleasePage>,
        owners: Owners<'_>,
        releases: &mut BTreeMap<String, Vec<String>>,
        time: Option<&mut TimeContext>,
        sources: &mut Option<BTreeMap<String, Option<String>>>,
    ) -> Result<Self, &'static str> {
        let Owners { deps, files, asdf } = owners;
        let clock = time.ok_or(INVALID)?;
        if pages.is_empty() || pages.len() > 6 || !self.github_prereleases.is_empty() {
            return Err(INVALID);
        }
        for (key, page) in pages {
            let repo = key.strip_prefix("github-releases:").ok_or(INVALID)?;
            let (manager, workflows) = if owners.asdf_repo(repo) {
                ("asdf", None)
            } else if let Some(action) = actions_inputs::runtime_action(repo) {
                (
                    "github-actions",
                    Some(observed_workflows(action, deps, files, releases)?),
                )
            } else {
                (owner(repo).ok_or(INVALID)?, None)
            };
            if releases.contains_key(&key)
                || clock.published.contains_key(&key)
                || sources.as_ref().is_some_and(|map| map.contains_key(&key))
            {
                return Err(INVALID);
            }
            // These registry names differ from the local dependency names.
            // Do not reinterpret local-name selectors/templates as repo names.
            if matches!(manager, "scalafmt" | "github-actions" | "asdf")
                && (self.cfg.uses_dep_name()
                    || self
                        .cfg
                        .managers
                        .get(manager)
                        .is_some_and(|m| !m.ignore_deps.is_empty()))
            {
                return Err(INVALID);
            }
            let catalog = page.literal_catalog(repo, clock.now)?;
            // Exact canonical numeric triples only; enforce JS safe integers
            // for all profiles after applying their distinct tag grammars.
            if catalog
                .dates
                .keys()
                .any(|v| Versioning::Npm.current(v).is_none())
            {
                return Err(INVALID);
            }
            let mut observed = false;
            for dep in deps
                .iter()
                .filter(|d| d.datasource == "github-releases" && d.name == repo)
            {
                let text = files.get(&dep.file).ok_or(INVALID)?;
                let valid_file = if manager == "asdf" {
                    asdf == Some(dep.file.as_str())
                } else {
                    supported_file(manager, text, &dep.current)
                };
                if dep.manager != manager
                    || workflows
                        .as_ref()
                        .is_some_and(|paths| !paths.contains(dep.file.as_str()))
                    || !valid_file
                    || !catalog.dates.contains_key(&dep.current)
                {
                    return Err(INVALID);
                }
                observed = true;
            }
            if !observed {
                return Err(INVALID);
            }
            sources
                .get_or_insert_default()
                .insert(key.clone(), Some(format!("https://github.com/{repo}")));
            releases.insert(key.clone(), catalog.dates.keys().cloned().collect());
            clock.published.insert(key.clone(), catalog.dates);
            self.github_prereleases.insert(key, catalog.prereleases);
        }
        Ok(self)
    }
}
