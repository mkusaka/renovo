//! A release page normally belongs to one literal manager. Resolve the
//! asdf manifest only when every declared pin has its own observation.
//! No new selector or caller-supplied owner name is accepted.
use super::{ObservedNodeEdits, PreparedPlan};
use crate::{Dependency, snapshot::Input};
use semver::Version;
use std::collections::BTreeMap;

const INVALID: &str = "unsupported mixed asdf snapshot";
const TERRAFORM: &str = "hashicorp/terraform";
const TERRAGRUNT: &str = "gruntwork-io/terragrunt";
type Files = BTreeMap<String, String>;

// A catalog can activate a file only if an extracted asdf declaration
// actually uses it. Unrelated managers keep their existing paths.
fn supplied_asdf(input: &Input, dep: &Dependency) -> bool {
    if dep.manager != "asdf" {
        return false;
    }
    match (dep.datasource.as_str(), dep.name.as_str()) {
        ("node-version", "node") => input.node_index.is_some(),
        ("github-releases", repo @ (TERRAFORM | TERRAGRUNT)) => input
            .github_release_pages
            .as_ref()
            .is_some_and(|pages| pages.contains_key(&format!("github-releases:{repo}"))),
        _ => false,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Owners<'a> {
    pub(super) deps: &'a [Dependency],
    pub(super) files: &'a Files,
    pub(super) asdf: Option<&'a str>,
}

impl<'a> Owners<'a> {
    pub(super) fn plain(deps: &'a [Dependency], files: &'a Files) -> Self {
        Self {
            deps,
            files,
            asdf: None,
        }
    }

    pub(super) fn asdf_repo(self, repo: &str) -> bool {
        self.asdf.is_some() && matches!(repo, TERRAFORM | TERRAGRUNT)
    }

    fn bind_asdf(&mut self, input: &Input) -> Result<(), &'static str> {
        // Require a single unambiguous owner, including physical siblings
        // for which extraction might not return a usable declaration.
        let mut manifests = self
            .files
            .iter()
            .filter(|(path, _)| path.rsplit('/').next() == Some(".tool-versions"));
        let (path, text) = manifests.next().ok_or(INVALID)?;
        if manifests.next().is_some()
            || self.files.keys().any(|file| {
                matches!(
                    file.rsplit('/').next(),
                    Some(".nvmrc" | ".node-version" | ".terraform-version" | ".terragrunt-version")
                )
            })
        {
            return Err(INVALID);
        }

        let mut expected = BTreeMap::new();
        for raw in text.lines() {
            if raw.trim().is_empty() || raw.starts_with('#') {
                continue;
            }
            let code = match raw.split_once('#') {
                None => raw,
                Some((left, comment)) => {
                    let tag = comment.trim_start();
                    if !left.ends_with(' ')
                        || tag.starts_with("renovate:")
                        || tag.starts_with("pyup:")
                    {
                        return Err(INVALID);
                    }
                    left
                }
            };
            // The original plugin takes the first fallback selector. We
            // have observed single pins only; never drop a second selector.
            let (plugin, tail) = code.split_once(' ').ok_or(INVALID)?;
            let identity = match plugin {
                "nodejs" => ("node-version", "node"),
                "terraform" => ("github-releases", TERRAFORM),
                "terragrunt" => ("github-releases", TERRAGRUNT),
                _ => return Err(INVALID),
            };
            let current = tail.trim_matches(' ');
            let version = Version::parse(current).map_err(|_| INVALID)?;
            if !version.pre.is_empty()
                || !version.build.is_empty()
                || text.matches(current).count() != 1
                || expected.insert(identity, current).is_some()
            {
                return Err(INVALID);
            }
        }
        if expected.is_empty() {
            return Err(INVALID);
        }
        // Compare the source grammar to the declarations that will
        // actually be planned. Do not add or suppress a sibling update.
        for dep in self.deps.iter().filter(|dep| &dep.file == path) {
            if !supplied_asdf(input, dep)
                || expected.remove(&(dep.datasource.as_str(), dep.name.as_str()))
                    != Some(dep.current.as_str())
            {
                return Err(INVALID);
            }
        }
        if !expected.is_empty() {
            return Err(INVALID);
        }
        self.asdf = Some(path);
        Ok(())
    }
}

impl PreparedPlan {
    /// Only used by the ordinary offline CLI. All catalogs are checked
    /// against the same immutable files before the planner selects versions.
    #[doc(hidden)]
    pub fn with_supplied_releases(
        mut self,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(Self, Option<ObservedNodeEdits>), &'static str> {
        if let Some(page) = input.ruby_version_index.take() {
            self.bind_ruby_version_index(page, input, deps)?;
        }
        if let Some(page) = input.fvm_linux.take() {
            self.bind_fvm_linux(page, input, deps)?;
        }
        if let Some(page) = input.nuget_v3_registration.take() {
            self.bind_nuget_v3_registration(page, input, deps)?;
        }
        if let Some(page) = input.dotnet_sdk_index.take() {
            self.bind_dotnet_sdk_index(page, input, deps)?;
        }
        if let Some(page) = input.jenkins_plugins.take() {
            self.bind_jenkins_plugins(page, input, deps)?;
        }
        if let Some(page) = input.puppet_forge.take() {
            self.bind_puppet_forge(page, input, deps)?;
        }
        if let Some(page) = input.rubygems_literal.take() {
            self.bind_rubygems_literal(page, input, deps)?;
        }
        if let Some(page) = input.packagist_p2.take() {
            self.bind_packagist_p2(page, input, deps)?;
        }
        if input.maven_literal.is_some() && input.galaxy_role.is_some() {
            return Err("cannot combine supplied Maven and Galaxy observations");
        }
        if let Some(page) = input.maven_literal.take() {
            self.bind_maven_literal(page, input, deps)?;
        }
        if let Some(page) = input.galaxy_role.take() {
            self.bind_galaxy_role(page, input, deps)?;
        }
        if let Some(page) = input.hex_public.take() {
            self.bind_hex_public(page, input, deps)?;
        }
        if let Some(page) = input.helm_index.take() {
            self.bind_helm_index(page, input, deps)?;
        }
        if let Some(pages) = input.crate_sparse.take() {
            self.bind_crate_sparse(pages, input, deps)?;
        }
        if let Some(packages) = input.npm_packuments.take() {
            self.bind_npm_packuments(packages, input, deps)?;
        }
        if let Some(projects) = input.pypi_projects.take() {
            self.bind_pypi_project(projects, input, deps)?;
        }
        let mut owners = Owners::plain(deps, &input.files);
        if deps.iter().any(|dep| supplied_asdf(input, dep)) {
            owners.bind_asdf(input)?;
        }
        if let Some(pages) = input.github_release_pages.take() {
            self = self.with_github_owners(
                pages,
                owners,
                &mut input.releases,
                input.time.as_mut(),
                &mut input.sources,
            )?;
        }
        if let Some(index) = input.node_index.take() {
            let (plan, edits) = self.with_node_owners(
                index,
                owners,
                &mut input.releases,
                input.time.as_mut(),
                &mut input.sources,
            )?;
            Ok((plan, Some(edits)))
        } else {
            Ok((self, None))
        }
    }
}
