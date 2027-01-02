//! Parse a single supplied registry response. Pagination and transport belong to callers.
mod buildpacks;
mod cocoapods;
pub mod conan_review;
mod crate_sparse;
pub use crate_sparse::CrateSparse;
mod dotnet_sdk_index;
pub use dotnet_sdk_index::DotnetSdkIndex;
mod fvm_linux;
pub use fvm_linux::FvmLinux;
pub mod eks_addon_review;
mod galaxy;
mod galaxy_observation;
mod packagist_p2;
pub use galaxy_observation::GalaxyRole;
pub use packagist_p2::PackagistP2;
mod github_release;
pub use github_release::GithubReleasePage;
pub mod gitlab_component_review;
pub mod go_directive_review;
mod gradle;
pub use gradle::review as gradle_review;
mod helm;
mod helm_observation;
pub use helm_observation::HelmIndex;
mod hex_public;
pub use hex_public::HexPublic;
mod html_cdnjs;
pub use html_cdnjs::HtmlCdnjs;
mod identity;
mod jenkins_plugins;
pub use jenkins_plugins::JenkinsPlugins;
pub mod julia_review;
pub mod maven_review;
mod metadata;
pub(crate) mod node_index;
mod npm_packument;
pub use npm_packument::NpmPackument;
mod nuget_v3_registration;
pub use nuget_v3_registration::NugetV3Registration;
mod orb;
mod packages;
mod pypi_project;
pub use pypi_project::PypiProject;
mod puppet_forge;
pub use puppet_forge::PuppetForge;
pub mod pvp_review;
mod quay_pages;
mod rubygems_literal;
pub use rubygems_literal::RubyGemsLiteral;
mod ruby_version_index;
pub use ruby_version_index::RubyVersionIndex;
pub mod rust_toolchain_review;
pub mod typst_coerced_review;
use crate::unique_json::{Unique, from_object};
pub(crate) use buildpacks::releases as buildpack;
pub(crate) use cocoapods::releases as pod_versions;
pub(crate) use galaxy::role as galaxy_role;
pub(crate) use helm::index as helm_index;
pub(crate) use identity::matches_python_project;
pub(crate) use orb::releases as public_orb;
pub use quay_pages::planning_pages as planning_quay_pages;
use serde_json::Value;
use std::collections::BTreeSet;

/// Return deterministic raw release names. Callers must merge all pages before planning.
/// Errors omit response data, which can contain private package metadata.
pub fn releases(datasource: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse(datasource, None, body, Mode::Inventory)
}

/// Reject mismatched identities in supported response fields. The supervisor
/// must bind the request URL independently because identity may be absent.
pub fn releases_for(datasource: &str, package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse(datasource, Some(package), body, Mode::Inventory)
}

/// Preserve the order needed by the Docker planner. Repeated tags keep
/// their final position because equal-ranked spellings select the last
/// eligible observation. Gradle excludes snapshot/nightly channels and
/// rejects a broken release requiring absent deprecation context. Other
/// sources retain their inventory behavior.
pub fn planning_releases_for(
    datasource: &str,
    package: &str,
    body: &[u8],
) -> Result<Vec<String>, String> {
    parse(datasource, Some(package), body, Mode::Planning)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Inventory,
    Planning,
    PublicNpm,
    CompleteNpm,
    RubyGems,
    Unity,
    Anaconda,
    HexPm,
    Clojars,
    DotnetSdk,
    FlutterLinux,
    PuppetModule,
}

pub(crate) fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 512 || name.chars().any(char::is_control) {
        return Err("invalid release name".into());
    }
    Ok(())
}

fn docker_releases(data: &Value, mode: Mode) -> Result<Vec<String>, String> {
    // Require the explicit Quay pagination flag for object rows in tags.
    // Never infer the response schema separately for each element.
    let more = data.get("has_additional");
    let (rows, named) = match (data.get("tags"), data.get("results"), more) {
        (Some(Value::Null), None, None) => return Ok(Vec::new()),
        (Some(Value::Array(tags)), None, None) => (tags, false),
        (Some(Value::Array(rows)), None, Some(Value::Bool(_)))
        | (None, Some(Value::Array(rows)), None) => (rows, true),
        _ => return Err("invalid Docker tag list".into()),
    };
    docker_rows(rows.iter(), named, mode)
}

/// A qualified distribution endpoint must identify the exact repository.
/// Do not apply the Docker Hub library alias or accept an unbound feed.
pub(crate) fn docker_v2_tags(repository: &str, body: &[u8]) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Page {
        name: String,
        tags: Value,
    }
    let page: Page = from_object(body).map_err(|_| "invalid Docker tag list")?;
    if page.name != repository {
        return Err("inconsistent registry package identity".into());
    }
    match page.tags {
        Value::Null => Ok(Vec::new()),
        Value::Array(rows) => docker_rows(rows.iter(), false, Mode::Planning),
        _ => Err("invalid Docker tag list".into()),
    }
}

/// Hub does not authenticate the image in the tag page itself. Only use
/// this decoder after verifying the Hub authority, namespace and image.
pub(crate) fn docker_hub_tags(body: &[u8]) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Page {
        count: Option<usize>,
        next: Option<String>,
        previous: Option<String>,
        // Rows may contain metadata extensions, but never conflicting
        // names. Decode once and retain the normal JSON numeric grammar.
        results: Vec<Unique<true>>,
    }
    let page: Page = from_object(body).map_err(|_| "invalid Hub tag list")?;
    if page.next.is_some()
        || page.previous.is_some()
        || page.count.is_some_and(|count| count != page.results.len())
    {
        return Err("incomplete Hub tag list".into());
    }
    docker_rows(page.results.iter().map(|row| &row.0), true, Mode::Planning)
}

/// The public Quay operation permits only the first hundred active tags.
/// Never return a partial page or authorize continuation from the response.
pub(crate) fn docker_quay_tags(body: &[u8]) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Page {
        #[serde(default = "first")]
        page: usize,
        has_additional: bool,
        tags: Vec<Unique<true>>,
    }
    fn first() -> usize {
        1
    }
    let page: Page = from_object(body).map_err(|_| "invalid Quay tag list")?;
    if page.page != 1 || page.has_additional || page.tags.len() > 100 {
        return Err("incomplete Quay tag list".into());
    }
    docker_rows(page.tags.iter().map(|row| &row.0), true, Mode::Planning)
}

fn docker_rows<'a>(
    rows: impl DoubleEndedIterator<Item = &'a Value>,
    named: bool,
    mode: Mode,
) -> Result<Vec<String>, String> {
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::new();
    for row in rows.rev() {
        let tag = if named {
            row.get("name").and_then(Value::as_str)
        } else {
            row.as_str()
        }
        .ok_or("invalid Docker tag")?;
        validate_name(tag)?;
        if seen.insert(tag) && mode == Mode::Planning {
            ordered.push(tag.to_owned());
        }
    }
    if mode == Mode::Planning {
        ordered.reverse();
        Ok(ordered)
    } else {
        Ok(seen.into_iter().map(str::to_owned).collect())
    }
}

/// plan-public requires a complete package document and excludes deprecated
/// versions. Manual registry inspection continues to report raw version names.
pub(crate) fn public_npm(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("npm", Some(package), body, Mode::PublicNpm)
}

/// Require a complete packument without filtering inventory releases.
pub(crate) fn complete_npm(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("npm", Some(package), body, Mode::CompleteNpm)
}

pub(crate) fn authenticated_gem_versions(
    package: &str,
    body: &[u8],
) -> Result<Vec<String>, String> {
    parse("rubygems", Some(package), body, Mode::RubyGems)
}

// rubygems.org validates the complete number against Gem::Version::VERSION_PATTERN.
// Keep this linear and avoid converting potentially long numeric components.
fn gem_number(number: &str) -> bool {
    let (release, suffix) = number
        .split_once('-')
        .map_or((number, None), |(v, s)| (v, Some(s)));
    let mut parts = release.split('.');
    parts
        .next()
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        && parts.all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        && suffix.is_none_or(|s| {
            s.split('.').all(|part| {
                !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        })
}

fn gem_row(row: &Value, number: &str, expected: Option<&str>) -> bool {
    gem_number(number)
        && row
            .get("platform")
            .and_then(Value::as_str)
            .is_some_and(|platform| {
                !platform.is_empty()
                    && platform
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            })
        && row.get("prerelease").is_some_and(Value::is_boolean)
        && row.get("name").is_none_or(|v| v.as_str() == expected)
}

pub(crate) fn unity_versions(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("unity3d", Some(package), body, Mode::Unity)
}

/// Only the exact SDK channel in the approved URL selects this decoder.
pub(crate) fn dotnet_sdk(channel: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("dotnet-version", Some(channel), body, Mode::DotnetSdk)
}

/// Only the reviewed Linux catalog can select the public Flutter mode.
pub(crate) fn flutter_linux(body: &[u8]) -> Result<Vec<String>, String> {
    parse("flutter-version", None, body, Mode::FlutterLinux)
}

/// Puppet Forge's module response is distinct from mirror result pages.
pub(crate) fn puppet_module(slug: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("puppet-forge", Some(slug), body, Mode::PuppetModule)
}

/// Select the Clojars artifact API only after verifying its origin and path.
pub(crate) fn clojars(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("clojure", Some(package), body, Mode::Clojars)
}

/// The public Hex endpoint binds both the repository and package identity.
/// Custom mirrors continue to use the generic Hex release format.
pub(crate) fn hexpm(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("hex", Some(package), body, Mode::HexPm)
}

/// The broker supplies the exact owner/name from a reviewed Anaconda URL.
/// Offline Conda mirrors keep their independent, bare package contract.
pub(crate) fn anaconda(full_name: &str, body: &[u8]) -> Result<Vec<String>, String> {
    parse("conda", Some(full_name), body, Mode::Anaconda)
}

fn parse(
    datasource: &str,
    expected: Option<&str>,
    body: &[u8],
    mode: Mode,
) -> Result<Vec<String>, String> {
    if expected.is_some_and(|name| name.trim().is_empty() || name.chars().any(char::is_control)) {
        return Err("invalid package identity".into());
    }
    let complete_npm = matches!(mode, Mode::PublicNpm | Mode::CompleteNpm);
    if body.len() > 16 * 1024 * 1024 {
        return Err("registry response exceeds 16 MiB".into());
    }
    let mut names = BTreeSet::new();
    let mut add = |name: &str| -> Result<(), String> {
        validate_name(name)?;
        names.insert(name.to_owned());
        Ok(())
    };
    if datasource == "helm" && body.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return helm::index(
            body,
            expected.ok_or("Helm index requires an approved chart")?,
        );
    }
    if matches!(datasource, "deb" | "apk" | "rpm") {
        packages::index(datasource, body, expected, add)?;
        return Ok(names.into_iter().collect());
    }
    if datasource == "hexpm-bob" {
        metadata::builds(body, expected, add)?;
        return Ok(names.into_iter().collect());
    }
    if datasource == "glasskube-packages" {
        metadata::glasskube(body, add)?;
        return Ok(names.into_iter().collect());
    }
    if datasource == "julia-general-metadata" {
        let text = std::str::from_utf8(body).map_err(|_| "invalid Julia metadata")?;
        let doc = toml_edit::ImDocument::parse(text).map_err(|_| "invalid Julia version file")?;
        for (version, entry) in doc.as_table().iter() {
            semver::Version::parse(version).map_err(|_| "invalid Julia version")?;
            let tree = entry
                .get("git-tree-sha1")
                .and_then(toml_edit::Item::as_str)
                .ok_or("missing Julia tree identifier")?;
            if tree.len() != 40 || !tree.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid Julia tree identifier".into());
            }
            if let Some(yanked) = entry.get("yanked")
                && yanked.as_bool().ok_or("invalid Julia yanked flag")?
            {
                continue;
            }
            add(version)?;
        }
        return Ok(names.into_iter().collect());
    }
    if matches!(datasource, "git-tags" | "git-refs") {
        for row in std::str::from_utf8(body)
            .map_err(|_| "invalid Git response")?
            .lines()
        {
            let (oid, reference) = row.split_once('\t').ok_or("expected Git ref")?;
            if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid object identifier".into());
            }
            if datasource == "git-refs"
                && let Some(branch) = reference.strip_prefix("refs/heads/")
            {
                add(branch)?;
                continue;
            }
            let tag = reference
                .strip_prefix("refs/tags/")
                .ok_or("expected Git tag")?;
            add(tag.strip_suffix("^{}").unwrap_or(tag))?;
        }
        return Ok(names.into_iter().collect());
    }
    if datasource == "go" {
        for line in std::str::from_utf8(body)
            .map_err(|_| "invalid Go module list")?
            .lines()
        {
            let version = line.strip_prefix('v').ok_or("invalid Go module tag")?;
            semver::Version::parse(version).map_err(|_| "invalid Go module version")?;
            add(line)?;
        }
        return Ok(names.into_iter().collect());
    }
    if matches!(datasource, "maven" | "sbt-package" | "sbt-plugin") {
        let text = std::str::from_utf8(body).map_err(|_| "invalid Maven metadata")?;
        let doc = roxmltree::Document::parse_with_options(
            text,
            roxmltree::ParsingOptions {
                nodes_limit: 250_000,
                ..Default::default()
            },
        )
        .map_err(|_| "invalid Maven XML")?;
        let mut node = doc.root_element();
        if datasource == "sbt-plugin" && node.has_tag_name("ivy-module") {
            let mut info = node.children().filter(|n| n.has_tag_name("info"));
            let entry = info.next().ok_or("missing Ivy release")?;
            if info.next().is_some() {
                return Err("ambiguous Ivy release".into());
            }
            let org = entry
                .attribute("organisation")
                .ok_or("missing Ivy organisation")?;
            let name = entry.attribute("module").ok_or("missing Ivy module")?;
            if expected.is_some_and(|id| id.split_once(':') != Some((org, name))) {
                return Err("inconsistent Ivy identity".into());
            }
            add(entry.attribute("revision").ok_or("missing Ivy revision")?)?;
            return Ok(names.into_iter().collect());
        }
        if !node.has_tag_name("metadata") {
            return Err("expected Maven metadata".into());
        }
        if let Some(name) = expected {
            identity::maven(node, name)?;
        }
        for tag in ["versioning", "versions"] {
            node = node
                .children()
                .find(|n| n.has_tag_name(tag))
                .ok_or("missing Maven versions")?;
        }
        for version in node.children().filter(roxmltree::Node::is_element) {
            if !version.has_tag_name("version") {
                return Err("invalid Maven release entry".into());
            }
            add(version.text().ok_or("missing Maven version")?.trim())?;
        }
        return Ok(names.into_iter().collect());
    }
    // Identity validation and release selection must observe the same
    // unambiguous document, including escaped keys in nested metadata.
    let Unique(data) =
        serde_json::from_slice::<Unique<true>>(body).map_err(|_| "invalid registry JSON")?;
    if let Some(name) = expected {
        match mode {
            Mode::Anaconda => identity::anaconda(name, &data)?,
            Mode::HexPm => identity::hexpm(name, &data)?,
            Mode::Clojars => identity::clojars(name, &data)?,
            Mode::PuppetModule => identity::puppet_module(name, &data)?,
            Mode::DotnetSdk => identity::dotnet_sdk(name, &data)?,
            _ => identity::json(datasource, name, &data)?,
        }
    }
    let list = |field: &str| {
        data.get(field)
            .and_then(Value::as_array)
            .ok_or("missing release list")
    };
    match datasource {
        "aws-machine-image"
        | "azure-bicep-resource"
        | "github-digest"
        | "github-release-attachments"
        | "kubernetes-api" => metadata::decode(datasource, &data, expected, add)?,
        "devbox" | "hermit" | "github-runners" => {
            metadata::decode(datasource, &data, expected, add)?
        }
        "azure-tags" => {
            for row in list("value")? {
                let name = row
                    .get("name")
                    .and_then(Value::as_str)
                    .and_then(|s| s.strip_prefix("refs/tags/"))
                    .ok_or("expected Azure tag")?;
                add(name)?;
            }
        }
        "aws-eks-addon" => {
            let [addon] = list("addons")?.as_slice() else {
                return Err("expected a single EKS addon".into());
            };
            for row in addon
                .get("addonVersions")
                .and_then(Value::as_array)
                .ok_or("missing addon versions")?
            {
                add(row
                    .get("addonVersion")
                    .and_then(Value::as_str)
                    .ok_or("missing addon version")?)?;
            }
        }
        "aws-rds" => {
            let mut engine = None;
            for row in list("DBEngineVersions")? {
                let name = row
                    .get("Engine")
                    .and_then(Value::as_str)
                    .ok_or("missing database engine")?;
                if engine.replace(name).is_some_and(|old| old != name) {
                    return Err("expected one database engine".into());
                }
                add(row
                    .get("EngineVersion")
                    .and_then(Value::as_str)
                    .ok_or("missing engine version")?)?;
            }
        }
        "puppet-forge" | "repology" => {
            let rows = if mode == Mode::PuppetModule {
                list("releases")?
            } else if datasource == "puppet-forge" {
                list("results")?
            } else {
                data.as_array().ok_or("expected Repology package list")?
            };
            for row in rows {
                if datasource == "puppet-forge"
                    && row.get("deleted_at").is_some_and(|v| !v.is_null())
                {
                    continue;
                }
                add(row
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or("missing package version")?)?;
            }
        }
        "rust" | "rust-version" | "python-version" | "ruby-version" => {
            for row in data.as_array().ok_or("expected runtime tags")? {
                let tag = row
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or("missing runtime tag")?;
                let pin = match datasource {
                    "ruby-version" => tag.trim_start_matches('v').replace('_', "."),
                    "python-version" => tag.strip_prefix('v').unwrap_or(tag).to_owned(),
                    _ => tag.to_owned(),
                };
                if let Ok(version) = semver::Version::parse(&pin)
                    && version.pre.is_empty()
                    && version.build.is_empty()
                {
                    add(&pin)?;
                }
            }
        }
        "conan" => {
            // Single-package Conan v1 recipe search. Do not merge channels.
            let mut package = None;
            for row in list("results")? {
                let recipe = row.as_str().ok_or("expected Conan recipe")?;
                let plain = recipe.strip_suffix("@_/_").unwrap_or(recipe);
                let (name, version) = plain.split_once('/').ok_or("invalid Conan recipe")?;
                if name.is_empty()
                    || expected.is_some_and(|e| e != name)
                    || package.replace(name).is_some_and(|p| p != name)
                    || version.contains(['@', '/', '#'])
                {
                    return Err("expected one unqualified Conan package".into());
                }
                add(version)?;
            }
        }
        "galaxy-collection" | "galaxy" | "clojure" | "endoflife-date" => {
            let (rows, field) = match datasource {
                "galaxy-collection" => (list("data")?, "version"),
                "galaxy" => (list("results")?, "name"),
                "clojure" => (list("recent_versions")?, "version"),
                _ => (data.as_array().ok_or("expected release cycles")?, "latest"),
            };
            for item in rows {
                add(item
                    .get(field)
                    .and_then(Value::as_str)
                    .ok_or("missing release field")?)?;
            }
        }
        "homebrew" => {
            add(data
                .pointer("/versions/stable")
                .and_then(Value::as_str)
                .ok_or("missing stable formula version")?)?;
        }
        "flutter-version" => {
            if mode == Mode::FlutterLinux
                && data.get("base_url").and_then(Value::as_str)
                    != Some("https://storage.googleapis.com/flutter_infra_release/releases")
            {
                return Err("invalid Flutter release origin".into());
            }
            for item in list("releases")? {
                let channel = item
                    .get("channel")
                    .and_then(Value::as_str)
                    .ok_or("missing Flutter channel")?;
                let version = item
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or("invalid Flutter version")?;
                if channel == "stable" {
                    if mode == Mode::FlutterLinux
                        && (version.len() > 512
                            || semver::Version::parse(version.strip_prefix('v').unwrap_or(version))
                                .is_err())
                    {
                        return Err("invalid stable Flutter release".into());
                    }
                    add(version)?;
                }
            }
        }
        "dart-version" => add(data
            .get("version")
            .and_then(Value::as_str)
            .ok_or("missing Dart archive version")?)?,
        "gitlab-packages" => {
            let mut package = None;
            for item in data.as_array().ok_or("expected GitLab package list")? {
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or("missing GitLab package name")?;
                if package.replace(name).is_some_and(|old| old != name) {
                    return Err("expected a single GitLab package".into());
                }
                if let Some(status) = item.get("status")
                    && status.as_str().ok_or("invalid GitLab package status")? != "default"
                {
                    continue;
                }
                add(item
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or("missing GitLab version")?)?;
            }
        }
        "elm-package" | "hackage" | "julia" => {
            for (version, info) in data.as_object().ok_or("expected a release map")? {
                if datasource == "hackage" {
                    if version
                        .split('.')
                        .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
                    {
                        return Err("invalid Hackage version".into());
                    }
                } else {
                    semver::Version::parse(version).map_err(|_| "invalid version key")?;
                }
                match datasource {
                    "elm-package" => {
                        info.as_u64().ok_or("missing Elm release timestamp")?;
                    }
                    "hackage" => match info.as_str() {
                        Some("normal") => {}
                        Some("deprecated" | "unpreferred") => continue,
                        _ => return Err("invalid Hackage release status".into()),
                    },
                    _ => {
                        if !info
                            .get("stable")
                            .and_then(Value::as_bool)
                            .ok_or("missing Julia stability")?
                        {
                            continue;
                        }
                    }
                }
                add(version)?;
            }
        }
        "swift-package-registry" => {
            let releases = data
                .get("releases")
                .and_then(Value::as_object)
                .ok_or("missing Swift releases")?;
            for (version, info) in releases {
                let fields = info.as_object().ok_or("invalid Swift release")?;
                if fields.contains_key("problem") {
                    continue;
                }
                fields
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or("missing Swift release URL")?;
                add(version)?;
            }
        }
        "bazel" => {
            let yanked = data
                .get("yanked_versions")
                .map(|v| v.as_object().ok_or("invalid Bazel yanked versions"))
                .transpose()?;
            for item in list("versions")? {
                let version = item.as_str().ok_or("invalid Bazel module version")?;
                if !yanked.is_some_and(|map| map.contains_key(version)) {
                    add(version)?;
                }
            }
        }
        "hex" | "pod" => {
            let versions = list(if datasource == "hex" {
                "releases"
            } else {
                "versions"
            })?;
            for item in versions {
                let version = item
                    .get(if datasource == "hex" {
                        "version"
                    } else {
                        "name"
                    })
                    .and_then(Value::as_str)
                    .ok_or("invalid package version")?;
                if datasource == "hex"
                    && let Some(retirement) = item.get("retirement")
                    && !retirement.is_null()
                {
                    retirement.as_object().ok_or("invalid Hex retirement")?;
                    continue;
                }
                if mode == Mode::HexPm
                    && data
                        .get("retirements")
                        .is_some_and(|map| map.get(version).is_some())
                {
                    continue;
                }
                add(version)?;
            }
        }
        "helm" => {
            // Single-package Artifact Hub details. YAML indexes are handled above.
            for item in list("available_versions")? {
                add(item
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or("invalid chart version")?)?;
            }
        }
        "bitbucket-tags" | "bitbucket-server-tags" => {
            let key = if datasource == "bitbucket-tags" {
                "name"
            } else {
                "displayId"
            };
            for row in list("values")? {
                add(row
                    .get(key)
                    .and_then(Value::as_str)
                    .ok_or("invalid Bitbucket tag")?)?;
            }
        }
        "dart" | "github-releases" | "gitea-releases" | "forgejo-releases" | "gitlab-releases" => {
            let (versions, field, flag) = if datasource == "dart" {
                (list("versions")?, "version", "retracted")
            } else {
                (
                    data.as_array().ok_or("expected a release array")?,
                    "tag_name",
                    "draft",
                )
            };
            for release in versions {
                let version = release
                    .get(field)
                    .and_then(Value::as_str)
                    .ok_or("missing version")?;
                if let Some(hidden) = release.get(flag)
                    && hidden.as_bool().ok_or("invalid release status")?
                {
                    continue;
                }
                add(version)?;
            }
        }
        "dotnet-version" => {
            for release in list("releases")? {
                let sdks = release
                    .get("sdks")
                    .and_then(Value::as_array)
                    .ok_or("missing SDK versions")?;
                for sdk in sdks {
                    add(sdk
                        .get("version")
                        .and_then(Value::as_str)
                        .ok_or("missing SDK version")?)?;
                }
            }
        }
        "nuget" | "cdnjs" | "conda" | "deno" => {
            for version in list("versions")? {
                add(version.as_str().ok_or("invalid package version")?)?;
            }
        }
        "pypi" => {
            let releases = data
                .get("releases")
                .and_then(Value::as_object)
                .ok_or("missing PyPI releases")?;
            for (name, release) in releases {
                let mut available = false;
                for artifact in release.as_array().ok_or("invalid PyPI file list")? {
                    let file = artifact.as_object().ok_or("invalid PyPI file")?;
                    available |= match file.get("yanked") {
                        Some(v) => !v.as_bool().ok_or("invalid PyPI yanked attribute")?,
                        None => true,
                    };
                }
                if available {
                    add(name)?;
                }
            }
        }
        "terraform-provider" | "terraform-module" | "packagist" => {
            let versions = match datasource {
                "terraform-provider" => list("versions")?,
                "terraform-module" => {
                    let [module] = list("modules")?.as_slice() else {
                        return Err("expected one Terraform module".into());
                    };
                    module
                        .get("versions")
                        .and_then(Value::as_array)
                        .ok_or("missing module versions")?
                }
                _ => {
                    let packages = data
                        .get("packages")
                        .and_then(Value::as_object)
                        .ok_or("missing Packagist packages")?;
                    if packages.len() != 1 {
                        return Err("expected one Packagist package".into());
                    }
                    packages
                        .values()
                        .next()
                        .and_then(Value::as_array)
                        .ok_or("missing Packagist versions")?
                }
            };
            for version in versions {
                add(version
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or("missing release version")?)?;
            }
        }
        "jsr" => {
            let versions = data
                .get("versions")
                .and_then(Value::as_object)
                .ok_or("missing JSR versions")?;
            for (name, value) in versions {
                let info = value.as_object().ok_or("invalid JSR version")?;
                if let Some(yanked) = info.get("yanked")
                    && yanked.as_bool().ok_or("invalid JSR yanked flag")?
                {
                    continue;
                }
                add(name)?;
            }
        }
        "npm" | "unity3d" | "unity3d-packages" => {
            let versions = data
                .get("versions")
                .and_then(Value::as_object)
                .ok_or("missing package versions")?;
            if mode == Mode::Unity {
                let times = data
                    .get("time")
                    .and_then(Value::as_object)
                    .ok_or("missing Unity release times")?;
                if !times.values().all(Value::is_string) {
                    return Err("invalid Unity release time".into());
                }
            }
            if complete_npm && data.get("name").and_then(Value::as_str) != expected {
                return Err("missing npm package identity".into());
            }
            for (name, package) in versions {
                if !package.is_object()
                    || package
                        .get("version")
                        .is_some_and(|v| v.as_str() != Some(name))
                {
                    return Err("invalid package version".into());
                }
                if mode == Mode::Unity && package.get("version").is_none() {
                    return Err("missing Unity package version".into());
                }
                if complete_npm
                    && (package.get("name").and_then(Value::as_str) != expected
                        || package.get("version").and_then(Value::as_str) != Some(name))
                {
                    return Err("incomplete npm package version".into());
                }
                if mode == Mode::PublicNpm
                    && let Some(status) = package.get("deprecated")
                    && !status
                        .as_str()
                        .ok_or("invalid npm deprecation status")?
                        .is_empty()
                {
                    continue;
                }
                add(name)?;
            }
        }
        "docker" => return docker_releases(&data, mode),
        "gradle-version" if mode == Mode::Planning => return gradle::planning_names(&data),
        "github-tags" | "gitlab-tags" | "gitea-tags" | "forgejo-tags" | "rubygems" | "crate"
        | "node-version" | "golang-version" | "gradle-version" => {
            let (rows, field) = match datasource {
                "crate" => (data.get("versions").ok_or("missing crate versions")?, "num"),
                "rubygems" => (&data, "number"),
                "node-version" | "golang-version" | "gradle-version" => (&data, "version"),
                _ => (&data, "name"),
            };
            for row in rows.as_array().ok_or("expected a release list")? {
                let name = row
                    .get(field)
                    .and_then(Value::as_str)
                    .ok_or("missing release name")?;
                if mode == Mode::RubyGems && !gem_row(row, name, expected) {
                    return Err("invalid RubyGems version entry".into());
                }
                let yanked = match row.get("yanked") {
                    Some(v) => v.as_bool().ok_or("invalid yanked flag")?,
                    None if datasource == "crate" => return Err("missing crate yanked flag".into()),
                    None => false,
                };
                if !yanked {
                    if datasource == "golang-version" {
                        add(name
                            .strip_prefix("go")
                            .ok_or("invalid Go runtime version")?)?;
                    } else {
                        add(name)?;
                    }
                }
            }
        }
        _ => packages::json(datasource, &data, add)?,
    }
    Ok(names.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_offline_registry_samples() -> Result<(), String> {
        for (kind, input) in [
            ("npm", r#"{"versions":{"1.0.0":{"version":"1.0.0"}}}"#),
            (
                "rubygems",
                r#"[{"number":"1.0.0"},{"number":"2.0.0","yanked":true}]"#,
            ),
            ("github-tags", r#"[{"name":"1.0.0"}]"#),
            ("docker", r#"{"tags":["1.0.0","1.0.0"]}"#),
            (
                "crate",
                r#"{"versions":[{"num":"1.0.0","yanked":false},{"num":"2.0.0","yanked":true}]}"#,
            ),
        ] {
            assert_eq!(releases(kind, input.as_bytes())?, ["1.0.0"]);
            assert!(releases(kind, br#"{"error":"private response"}"#).is_err());
        }
        assert!(releases("docker", br#"{"tags":null}"#)?.is_empty());
        Ok(())
    }

    #[test]
    fn additional_response_formats() -> Result<(), String> {
        for (kind, input) in [
            ("nuget", r#"{"versions":["1.0.0"]}"#),
            (
                "pypi",
                r#"{"releases":{"1.0.0":[{"yanked":true},{"yanked":false}],"2.0.0":[{"yanked":true}],"3.0.0":[]}}"#,
            ),
            (
                "terraform-provider",
                r#"{"versions":[{"version":"1.0.0"}]}"#,
            ),
            (
                "terraform-module",
                r#"{"modules":[{"versions":[{"version":"1.0.0"}]}]}"#,
            ),
            (
                "packagist",
                r#"{"packages":{"org/name":[{"version":"1.0.0"}]}}"#,
            ),
            (
                "maven",
                r#"<metadata><versioning><versions><version>1.0.0</version></versions></versioning></metadata>"#,
            ),
        ] {
            assert_eq!(releases(kind, input.as_bytes())?, ["1.0.0"]);
            assert!(releases(kind, b"{}").is_err());
        }
        assert_eq!(releases("go", b"v1.0.0\nv1.0.0\n")?, ["v1.0.0"]);
        assert!(releases("go", b"v1.0.0\nbad").is_err());
        Ok(())
    }

    #[test]
    fn hosted_registry_page_shapes() -> Result<(), String> {
        for source in ["github-tags", "gitlab-tags", "gitea-tags", "forgejo-tags"] {
            assert_eq!(releases(source, br#"[{"name":"v1.2.3"}]"#)?, ["v1.2.3"]);
            assert!(releases(source, br#"[{"error":"not found"}]"#).is_err());
        }
        for source in [
            "github-releases",
            "gitlab-releases",
            "gitea-releases",
            "forgejo-releases",
        ] {
            assert_eq!(
                releases(
                    source,
                    br#"[{"tag_name":"v1.2.3"},{"tag_name":"v1.3.0","draft":true}]"#
                )?,
                ["v1.2.3"]
            );
        }
        for (source, page) in [
            ("bitbucket-tags", r#"{"values":[{"name":"1.2.3"}]}"#),
            (
                "bitbucket-server-tags",
                r#"{"values":[{"displayId":"1.2.3"}]}"#,
            ),
            ("helm", r#"{"available_versions":[{"version":"1.2.3"}]}"#),
            ("docker", r#"{"results":[{"name":"1.2.3"}]}"#),
        ] {
            assert_eq!(releases(source, page.as_bytes())?, ["1.2.3"]);
            assert!(releases(source, b"{}").is_err());
        }
        Ok(())
    }

    #[test]
    fn malformed_pages_never_return_partial_results() {
        for (kind, input) in [
            ("github-tags", r#"[{"name":"v2.0.1"},{}]"#),
            ("npm", r#"{"versions":{"1.2.3":{"version":"2.0.0"}}}"#),
            ("crate", r#"{"versions":[{"num":"1.0.0"}]}"#),
            ("rubygems", r#"[{"number":"1.0.0","yanked":"false"}]"#),
            ("docker", r#"{"tags":["2.0.0",42]}"#),
            ("unsupported", "[]"),
        ] {
            assert!(releases(kind, input.as_bytes()).is_err());
        }
    }
}
