//! An XML bare version and an explicitly bumped Cake floor are NuGet
//! constraints. Bare Paket and dotnet tool values are exact. Only the
//! verified single-owner cases share the stable three-part selector.
use super::{Age, PreparedPlan, RangeStrategy, Versioning};
use crate::{Dependency, registry::NugetV3Registration, snapshot::Input};
use roxmltree::{Document, Node};
use serde_json::Value;

const INVALID: &str = "unsupported supplied NuGet package owner";

fn only_child<'a, 'input>(parent: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    let mut children = parent.children().filter(Node::is_element);
    let node = children.next()?;
    (node.has_tag_name(tag) && children.next().is_none()).then_some(node)
}

fn project(text: &str, dep: &Dependency) -> Option<()> {
    let xml = Document::parse(text).ok()?;
    let root = xml.root_element();
    let group = only_child(root, "ItemGroup")?;
    let row = only_child(group, "PackageReference")?;
    (root.has_tag_name("Project")
        && root.attributes().len() == 1
        && root.attribute("Sdk")? == "Microsoft.NET.Sdk"
        && group.attributes().next().is_none()
        && row.attributes().len() == 2
        && row.attribute("Include")? == dep.name
        && row.attribute("Version")? == dep.current
        && !row.children().any(|n| n.is_element()))
    .then_some(())
}

fn tool(text: &str, dep: &Dependency) -> Option<()> {
    // The JSON provider has already established unique keys and a
    // writable version span. The command list is inert manifest data.
    let root: Value = serde_json::from_str(text).ok()?;
    let tools = root.get("tools")?.as_object()?;
    let entry = tools.get(&dep.name)?;
    let [command] = entry.get("commands")?.as_array()?.as_slice() else {
        return None;
    };
    (root.as_object()?.len() == 3
        && root.get("version")? == 1
        && root.get("isRoot")?.as_bool()?
        && tools.len() == 1
        && entry.as_object()?.len() == 2
        && entry.get("version")?.as_str()? == dep.current
        && !command.as_str()?.is_empty())
    .then_some(())
}

enum Owner {
    Project,
    Tool,
    Paket,
    Cake,
}

fn owner(input: &Input, dep: &Dependency) -> Option<Owner> {
    if input.files.len() != 1 || dep.datasource != "nuget" {
        return None;
    }
    let text = input.files.get(&dep.file)?;
    match (dep.file.as_str(), dep.manager.as_str()) {
        ("App.csproj", "nuget") => project(text, dep).map(|()| Owner::Project),
        ("dotnet-tools.json", "dotnet-tools") => tool(text, dep).map(|()| Owner::Tool),
        // The existing extractors already located the numeric span.
        // Establish ownership over the entire declaration: no Paket
        // sources, groups, ranges, Cake script or second directive.
        ("paket.dependencies", "paket") => text
            .lines()
            .eq([format!("nuget {} {}", dep.name, dep.current)])
            .then_some(Owner::Paket),
        ("build.cake", "cake") => text
            .lines()
            .eq([format!(
                "#addin nuget:?package={}&version={}",
                dep.name, dep.current
            )])
            .then_some(Owner::Cake),
        _ => None,
    }
}

impl PreparedPlan {
    pub(super) fn bind_nuget_v3_registration(
        &mut self,
        page: NugetV3Registration,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        let owner = owner(input, dep).ok_or(INVALID)?;
        let cfg = &self.cfg;
        let supported_strategy = match owner {
            Owner::Cake => matches!(cfg.range_strategy, Some(RangeStrategy::Bump)),
            Owner::Project | Owner::Tool | Owner::Paket => cfg.range_strategy.is_none(),
        };
        if cfg.root_versioning_explicit
            || !matches!(cfg.versioning, Versioning::Semver)
            || cfg.separate_major_minor != Some(false)
            || cfg.separate_multiple_major == Some(true)
            || cfg.separate_multiple_minor == Some(true)
            || cfg.separate_minor_patch == Some(true)
            || !supported_strategy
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
        {
            return Err(INVALID);
        }
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page
            .catalog(
                &dep.name,
                &dep.current,
                matches!(owner, Owner::Tool),
                clock.now,
            )
            .ok_or("unsupported supplied NuGet V3 registration")?;
        let key = format!("nuget:{}", dep.name);
        input
            .releases
            .insert(key.clone(), catalog.keys().cloned().collect());
        clock.published.insert(key, catalog);
        if matches!(owner, Owner::Cake) {
            // The validated three-part NuGet floor advances by replacing
            // its bare text, just like the project default bump. Consume
            // this policy only here, never in generic range projection.
            self.cfg.range_strategy = None;
        }
        self.cfg
            .minimum_release_age_buffer
            .get_or_insert(Age(30 * 60));
        Ok(())
    }
}
