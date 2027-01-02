//! The original NuGet manager exposes an SDK pin and SDK constraint.
//! Renovo owns the same JSON span as dotnet-sdk, not as a NuGet package.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::DotnetSdkIndex, snapshot::Input};
use serde_json::Value;

const INVALID: &str = "unsupported supplied global.json SDK pin";
const FILE: &str = "global.json";

fn owner(input: &Input, dep: &Dependency) -> bool {
    input.files.len() == 1
        && dep.file == FILE
        && dep.manager == "dotnet-sdk"
        && dep.name == "dotnet-sdk"
        && dep.datasource == "dotnet-version"
        && input.files.get(FILE).is_some_and(|text| {
            // The provider has already checked JSON keys and the span.
            // Retain the observed rollForward value, never reinterpret it.
            let Ok(Value::Object(root)) = serde_json::from_str(text) else {
                return false;
            };
            let Some(sdk) = root.get("sdk").and_then(Value::as_object) else {
                return false;
            };
            root.len() == 1
                && sdk.get("version").and_then(Value::as_str) == Some(dep.current.as_str())
                && (sdk.len() == 1
                    || (sdk.len() == 2
                        && sdk.get("rollForward").and_then(Value::as_str) == Some("minor")))
        })
}

impl PreparedPlan {
    pub(super) fn bind_dotnet_sdk_index(
        &mut self,
        page: DotnetSdkIndex,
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
            .ok_or("unsupported supplied SDK index or channels")?;
        if !catalog.contains_key(&dep.current) {
            return Err(INVALID);
        }
        let key = String::from("dotnet-version:dotnet-sdk");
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
