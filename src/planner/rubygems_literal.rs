//! Bind an exact ordinary Gemfile or gemspec declaration to the supplied
//! RubyGems responses. Never evaluate the manifest or expand a range.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::RubyGemsLiteral, snapshot::Input};

const INVALID: &str = "unsupported supplied RubyGems literal";

fn owner(input: &Input, dep: &Dependency) -> bool {
    if input.files.len() != 1 || dep.datasource != "rubygems" {
        return false;
    }
    let expected = match (dep.manager.as_str(), dep.file.as_str()) {
        ("bundler", "Gemfile") => format!(
            "source 'https://rubygems.org'\ngem '{}', '{}'",
            dep.name, dep.current
        ),
        ("gemspec", file)
            if file.strip_suffix(".gemspec").is_some_and(|stem| {
                !stem.is_empty()
                    && stem
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            }) =>
        {
            format!(
                "Gem::Specification.new do |spec|\n  spec.add_dependency '{}', '{}'\nend",
                dep.name, dep.current
            )
        }
        _ => return false,
    };
    input
        .files
        .get(&dep.file)
        .is_some_and(|text| text.lines().eq(expected.lines()))
}

impl PreparedPlan {
    pub(super) fn bind_rubygems_literal(
        &mut self,
        page: RubyGemsLiteral,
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
        {
            return Err(INVALID);
        }
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page.catalog(&dep.name, clock.now)?;
        // Both implicit orders agree for canonical stable triples. Do not
        // enable the existing Bundler-only Ruby override on gemspec files.
        if !catalog.contains_key(&dep.current)
            || catalog
                .keys()
                .any(|label| Versioning::Ruby.current(label).is_none())
        {
            return Err(INVALID);
        }
        let key = format!("rubygems:{}", dep.name);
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
