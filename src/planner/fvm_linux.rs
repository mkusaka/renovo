//! The source package name is flutter/flutter. The existing manifest
//! editor and scheduler use the local flutter-version:flutter key.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::FvmLinux, snapshot::Input};

const INVALID: &str = "unsupported supplied FVM pin";

fn owner(input: &Input, dep: &Dependency) -> bool {
    // The existing FVM extractor recognizes a single literal JSON
    // property with a writable numeric version span, not aliases.
    input.files.len() == 1
        && dep.file == ".fvmrc"
        && dep.manager == "fvm"
        && dep.name == "flutter"
        && dep.datasource == "flutter-version"
        && input.files.get(".fvmrc").is_some_and(|text| {
            serde_json::from_str::<serde_json::Value>(text).is_ok_and(|value| {
                value.as_object().is_some_and(|root| root.len() == 1)
                    && value["flutter"] == dep.current
            })
        })
}

impl PreparedPlan {
    pub(super) fn bind_fvm_linux(
        &mut self,
        page: FvmLinux,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        let cfg = &self.cfg;
        if !owner(input, dep)
            || cfg.root_versioning_explicit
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
        {
            return Err(INVALID);
        }
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page
            .catalog(clock.now)
            .ok_or("unsupported supplied Flutter Linux index")?;
        if !catalog.contains_key(&dep.current) {
            return Err(INVALID);
        }
        let key = String::from("flutter-version:flutter");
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
