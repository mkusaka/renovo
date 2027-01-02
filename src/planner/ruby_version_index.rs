//! A single unlocked Ruby version. The source queries package "ruby"
//! for .ruby-version and "ruby-version" for the other three owners.
//! All four native editors retain their existing ruby-version:ruby key.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::RubyVersionIndex, snapshot::Input};

const INVALID: &str = "unsupported supplied Ruby version owner";

fn package(input: &Input, dep: &Dependency) -> Option<&'static str> {
    if input.files.len() != 1 || dep.name != "ruby" || dep.datasource != "ruby-version" {
        return None;
    }
    let current = &dep.current;
    let text = input.files.get(&dep.file)?;
    let (name, expected) = match (dep.manager.as_str(), dep.file.as_str()) {
        ("ruby-version", ".ruby-version") => ("ruby", format!("{current}\n")),
        ("asdf", ".tool-versions") => ("ruby-version", format!("ruby {current}\n")),
        ("proto", ".prototools") => ("ruby-version", format!("ruby = \"{current}\"\n")),
        ("mise", "mise.toml") => ("ruby-version", format!("[tools]\nruby = \"{current}\"\n")),
        _ => return None,
    };
    (text == &expected).then_some(name)
}

impl PreparedPlan {
    pub(super) fn bind_ruby_version_index(
        &mut self,
        page: RubyVersionIndex,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        let package = package(input, dep).ok_or(INVALID)?;
        let cfg = &self.cfg;
        if cfg.root_versioning_explicit
            || !matches!(cfg.versioning, Versioning::Semver)
            || cfg.separate_major_minor != Some(false)
            || cfg.separate_multiple_major == Some(true)
            || cfg.separate_multiple_minor == Some(true)
            || cfg.separate_minor_patch == Some(true)
            || cfg.range_strategy.is_some()
            || !cfg.managers.is_empty()
            || !cfg.package_rules.is_empty()
            || cfg.allowed_versions.is_some()
            || cfg.ignore_unstable == Some(false)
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
            || input.packagist_p2.is_some()
            || input.rubygems_literal.is_some()
            || input.puppet_forge.is_some()
            || input.jenkins_plugins.is_some()
            || input.dotnet_sdk_index.is_some()
            || input.nuget_v3_registration.is_some()
            || input.fvm_linux.is_some()
        {
            return Err(INVALID);
        }
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page
            .catalog(package, clock.now)
            .ok_or("unsupported supplied Ruby release index")?;
        if !catalog.contains_key(&dep.current) {
            return Err(INVALID);
        }
        let key = String::from("ruby-version:ruby");
        input
            .releases
            .insert(key.clone(), catalog.keys().cloned().collect());
        clock.published.insert(key, catalog);
        self.cfg
            .minimum_release_age_buffer
            .get_or_insert(Age(30 * 60));
        Ok(())
    }
}
