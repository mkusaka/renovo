//! Deterministic job planning and a transport-independent registry read policy.
//! A Job is a plan, never evidence of a caller's identity or an OS sandbox.

#[cfg(unix)]
pub mod channel;
mod docker;
pub mod github_pages;
mod go_downloads;
mod julia;
pub mod lookup;
#[cfg(unix)]
pub mod paired;
pub mod public;
mod registry_path;
pub mod scoped;
mod typst;

use crate::{Group, Update};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use url::Url;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Job {
    pub manager: String,
    pub workspace: String,
    pub updates: Vec<Update>,
}

/// A report can borrow data from an immutable plan without cloning each update.
#[derive(Serialize)]
pub struct JobView<'a> {
    manager: &'a str,
    updates: JobUpdates<'a>,
    workspace: &'a str,
}

// A singleton does not need heap storage.
enum JobUpdates<'a> {
    One([&'a Update; 1]),
    Many(Vec<&'a Update>),
}

const _: () = assert!(size_of::<JobUpdates<'_>>() <= size_of::<Vec<&Update>>());

impl Serialize for JobUpdates<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let updates: &[&Update] = match self {
            Self::One(updates) => updates,
            Self::Many(updates) => updates,
        };
        updates.serialize(serializer)
    }
}

impl<'a> JobUpdates<'a> {
    fn push(&mut self, update: &'a Update) {
        match self {
            Self::One([first]) => {
                let mut updates = Vec::with_capacity(4);
                updates.extend([*first, update]);
                *self = Self::Many(updates);
            }
            Self::Many(updates) => updates.push(update),
        }
    }

    fn into_owned(self) -> Vec<Update> {
        match self {
            Self::One([update]) => vec![update.clone()],
            Self::Many(updates) => updates.into_iter().cloned().collect(),
        }
    }
}

/// Use the manifest parent until an ecosystem can supply a verified workspace
/// root. Never share writable workspaces between these jobs.
pub fn jobs(group: &Group) -> Result<Vec<Job>, String> {
    Ok(job_views(group)?
        .into_iter()
        .map(|view| Job {
            manager: view.manager.to_owned(),
            workspace: view.workspace.to_owned(),
            updates: view.updates.into_owned(),
        })
        .collect())
}

pub fn job_views(group: &Group) -> Result<Vec<JobView<'_>>, String> {
    let mut partitions = BTreeMap::<(&str, &str), JobUpdates<'_>>::new();
    for update in &group.updates {
        let dep = &update.dep;
        let path = &dep.file;
        if path.contains(['\\', ':'])
            || path.chars().any(char::is_control)
            || path.split('/').any(|p| matches!(p, "" | "." | ".."))
            || dep.manager.is_empty()
            || !dep
                .manager
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("invalid job manifest path or manager".into());
        }
        let parent = path.rsplit_once('/').map_or(".", |(dir, _)| dir);
        partitions
            .entry((&dep.manager, parent))
            .and_modify(|updates| updates.push(update))
            .or_insert(JobUpdates::One([update]));
    }
    Ok(partitions
        .into_iter()
        .map(|((manager, workspace), updates)| JobView {
            manager,
            workspace,
            updates,
        })
        .collect())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Denied {
    InvalidEndpoint,
    InvalidCredential,
    OutsideJob,
    Expired,
    Transport,
    InvalidResponse,
}

// Scope paths follow the Git manifest boundary, including .git aliases.
// The root workspace sentinel is handled separately and is never a repo.
fn scope_path(value: &str) -> bool {
    crate::git::valid_path(value) && value.split('/').all(|part| !part.trim().is_empty())
}

// Query strings remain forbidden for authenticated requests, even if
// an anonymous operation explicitly authorizes one fixed query.
fn query_free_https(approved_endpoint: &str) -> Result<Url, Denied> {
    let endpoint = canonical_https(approved_endpoint)?;
    if endpoint.query().is_some() {
        return Err(Denied::InvalidEndpoint);
    }
    Ok(endpoint)
}

// Shared by the job proxy, the registry gateway and the wire protocol.
// Authorize the parsed operation before invoking any secret resolver.
fn bearer_endpoint(datasource: &str, package: &str, endpoint: &str) -> Result<Url, Denied> {
    let url = query_free_https(endpoint)?;
    metadata_route(datasource, package, &url)?.require_bearer_support()?;
    Ok(url)
}

fn canonical_https(approved_endpoint: &str) -> Result<Url, Denied> {
    let endpoint = Url::parse(approved_endpoint).map_err(|_| Denied::InvalidEndpoint)?;
    if endpoint.scheme() != "https"
        || endpoint.host_str().is_none()
        || !endpoint.username().is_empty()
        || endpoint.password().is_some()
        || endpoint.fragment().is_some()
        || endpoint.path() == "/"
        || endpoint.as_str() != approved_endpoint
    {
        return Err(Denied::InvalidEndpoint);
    }
    Ok(endpoint)
}

const FLUTTER_RELEASES: &str =
    "https://storage.googleapis.com/flutter_infra_release/releases/releases_linux.json";
const GO_DOWNLOADS: &str = "https://go.dev/dl/?mode=json";

enum MetadataRoute<'a> {
    Generic,
    GithubNpm,
    NpmRegistry,
    Unity,
    RubyGems,
    Distribution(&'a str),
    Hub,
    Quay,
    GoDownloads,
    FlutterReleases,
    PuppetModule,
    GalaxyRole,
    Buildpack,
    Glasskube,
    Devbox,
    CircleOrb,
    PodOverview,
    JuliaVersions,
    TypstPreview,
    HexPackage,
    ClojarsArtifact,
    DotnetSdk(&'a str),
    HelmIndex,
    Anaconda(&'a str),
}

impl MetadataRoute<'_> {
    // New operations are anonymous until explicitly reviewed here.
    fn require_bearer_support(&self) -> Result<(), Denied> {
        match self {
            Self::Generic
            | Self::RubyGems
            | Self::NpmRegistry
            | Self::GithubNpm
            | Self::Distribution(_)
            | Self::Hub
            | Self::HexPackage
            | Self::ClojarsArtifact
            | Self::Anaconda(_) => Ok(()),
            _ => Err(Denied::InvalidEndpoint),
        }
    }
}

fn repository_part(part: &str) -> bool {
    !part.is_empty()
        && !matches!(part, "." | "..")
        && part.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}

// Docker Hub exposes a separate API. It does not return a repository
// identity in each page, so bind both path components before any read.
fn hub_tags(package: &str, path: &str) -> bool {
    let image = package.strip_prefix("docker.io/").unwrap_or(package);
    let (namespace, name) = image.split_once('/').unwrap_or(("library", image));
    if namespace == "localhost"
        || namespace.contains('.')
        || !repository_part(namespace)
        || !repository_part(name)
    {
        return false;
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    let mut parts = path.split('/');
    match parts.next() {
        Some("repositories") => parts.eq([namespace, name, "tags"]),
        Some("namespaces") => parts.eq([namespace, "repositories", name, "tags"]),
        _ => false,
    }
}

// One named first-page operation. Private grants always pass query_free_https,
// which rejects every query string before reaching the registry matcher.
fn quay_tags(package: &str, endpoint: &Url) -> bool {
    let Some((namespace, image)) = package
        .strip_prefix("quay.io/")
        .and_then(|repo| repo.split_once('/'))
    else {
        return false;
    };
    endpoint.host_str() == Some("quay.io")
        && endpoint.port().is_none()
        && endpoint.query() == Some("limit=100&page=1&onlyActiveTags=true")
        && repository_part(namespace)
        && repository_part(image)
        && endpoint.path().split('/').eq([
            "",
            "api",
            "v1",
            "repository",
            namespace,
            image,
            "tag",
            "",
        ])
}

// Puppetfile names are owner-module. Keep the two components distinct
// and exclude the redundant current_release object as the upstream reader does.
fn puppet_module(package: &str, endpoint: &Url) -> bool {
    let valid = |value: &str| {
        !value.is_empty()
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    endpoint.host_str() == Some("forgeapi.puppet.com")
        && endpoint.port().is_none()
        && endpoint.query() == Some("exclude_fields=current_release")
        && endpoint.path().strip_prefix("/v3/modules/") == Some(package)
        && package
            .split_once('-')
            .is_some_and(|(owner, name)| valid(owner) && valid(name))
}

fn query_component(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

fn circle_orb(package: &str, endpoint: &Url) -> bool {
    let Some((owner, name)) = package.split_once('/') else {
        return false;
    };
    endpoint.host_str() == Some("circleci.com")
        && endpoint.port().is_none()
        && endpoint.path() == "/api/v3/orb/packages"
        && query_component(owner)
        && query_component(name)
        && endpoint
            .query()
            .and_then(|q| q.strip_prefix("filter%5Bname%5D="))
            .and_then(|q| q.split_once("%2F"))
            == Some((owner, name))
}

fn galaxy_role(package: &str, endpoint: &Url) -> bool {
    let Some((owner, role)) = package.split_once('.') else {
        return false;
    };
    endpoint.host_str() == Some("galaxy.ansible.com")
        && endpoint.port().is_none()
        && endpoint.path() == "/api/v1/roles/"
        && query_component(owner)
        && query_component(role)
        && endpoint
            .query()
            .and_then(|q| q.strip_prefix("owner__username="))
            .and_then(|q| q.split_once("&name="))
            == Some((owner, role))
}

// Reserve known package registry hosts before selecting a response
// parser. Only exact Distribution routes may shorten an image identity.
fn metadata_route<'a>(
    datasource: &str,
    package: &'a str,
    endpoint: &'a Url,
) -> Result<MetadataRoute<'a>, Denied> {
    use url::Position;
    // GCS is shared. Reserve the Flutter bucket, not unrelated private
    // mirrors. Refuse ambiguous bucket spellings before selecting a parser.
    let host = endpoint.host_str().ok_or(Denied::InvalidEndpoint)?;
    let origin = host.trim_end_matches('.');
    if origin == "flutter_infra_release.storage.googleapis.com" {
        return Err(Denied::InvalidEndpoint);
    }
    if origin == "storage.googleapis.com" {
        let bucket = endpoint.path().split('/').nth(1).unwrap_or_default();
        if bucket.is_empty() || bucket.contains('%') {
            return Err(Denied::InvalidEndpoint);
        }
        if datasource == "flutter-version" || bucket == "flutter_infra_release" {
            return if datasource == "flutter-version"
                && package == "flutter"
                && endpoint.as_str() == FLUTTER_RELEASES
            {
                Ok(MetadataRoute::FlutterReleases)
            } else {
                Err(Denied::InvalidEndpoint)
            };
        }
    }
    if origin == "circleci.com" {
        return if datasource == "orb" && circle_orb(package, endpoint) {
            Ok(MetadataRoute::CircleOrb)
        } else {
            Err(Denied::InvalidEndpoint)
        };
    }
    if origin == "www.nixsearch.com" {
        // The Devbox extractor accepts only literal letters, digits, dots,
        // hyphens and underscores. None require query escaping.
        return if datasource == "devbox"
            && host == origin
            && endpoint.port().is_none()
            && registry_path::component(package)
            && endpoint.path() == "/v2/pkg"
            && endpoint.query().and_then(|q| q.strip_prefix("name=")) == Some(package)
        {
            Ok(MetadataRoute::Devbox)
        } else {
            Err(Denied::InvalidEndpoint)
        };
    }
    if origin == "galaxy.ansible.com" {
        return if datasource == "galaxy" && galaxy_role(package, endpoint) {
            Ok(MetadataRoute::GalaxyRole)
        } else {
            Err(Denied::InvalidEndpoint)
        };
    }
    if origin == "forgeapi.puppet.com" {
        return if datasource == "puppet-forge" && puppet_module(package, endpoint) {
            Ok(MetadataRoute::PuppetModule)
        } else {
            Err(Denied::InvalidEndpoint)
        };
    }
    if origin == "go.dev" {
        return if datasource == "golang-version"
            && package == "go"
            && endpoint.as_str() == GO_DOWNLOADS
        {
            Ok(MetadataRoute::GoDownloads)
        } else {
            Err(Denied::InvalidEndpoint)
        };
    }
    if endpoint.query().is_some() {
        return if datasource == "docker" && quay_tags(package, endpoint) {
            Ok(MetadataRoute::Quay)
        } else {
            Err(Denied::InvalidEndpoint)
        };
    }
    if !registry_path::matches(datasource, package, host, endpoint.port(), endpoint.path()) {
        return Err(Denied::InvalidEndpoint);
    }
    if matches!(
        host,
        registry_path::JULIA_DOWNLOADS | registry_path::JULIAUP_DOWNLOADS
    ) {
        return Ok(MetadataRoute::JuliaVersions);
    }
    if matches!(host, registry_path::GEMS | registry_path::GEMS_API) {
        return Ok(MetadataRoute::RubyGems);
    }
    if host == registry_path::UNITY {
        return Ok(MetadataRoute::Unity);
    }
    if host == registry_path::NPM {
        return Ok(MetadataRoute::NpmRegistry);
    }
    if host == registry_path::GITHUB_NPM {
        return Ok(MetadataRoute::GithubNpm);
    }
    if host == registry_path::TRUNK {
        return Ok(MetadataRoute::PodOverview);
    }
    if host == registry_path::BUILDPACKS {
        return Ok(MetadataRoute::Buildpack);
    }
    if host == registry_path::GLASSKUBE {
        return Ok(MetadataRoute::Glasskube);
    }
    if host == registry_path::ANACONDA {
        let full_name = endpoint
            .path()
            .strip_prefix("/package/")
            .ok_or(Denied::InvalidEndpoint)?;
        return Ok(MetadataRoute::Anaconda(full_name));
    }
    if host == registry_path::DOTNET {
        return registry_path::dotnet_channel(endpoint.path())
            .map(MetadataRoute::DotnetSdk)
            .ok_or(Denied::InvalidEndpoint);
    }
    if host == registry_path::CLOJARS {
        return Ok(MetadataRoute::ClojarsArtifact);
    }
    if host == registry_path::HEX_PM {
        return Ok(MetadataRoute::HexPackage);
    }
    if host == registry_path::HELM_ARCHIVE {
        return Ok(MetadataRoute::HelmIndex);
    }
    if host == typst::HOST {
        return Ok(MetadataRoute::TypstPreview);
    }
    if datasource != "docker" {
        return Ok(MetadataRoute::Generic);
    }
    let Some(path) = endpoint.path().strip_prefix("/v2/") else {
        return Ok(MetadataRoute::Generic);
    };
    if host == "hub.docker.com" {
        return if hub_tags(package, path) {
            Ok(MetadataRoute::Hub)
        } else {
            Err(Denied::InvalidEndpoint)
        };
    }
    if (path.starts_with("repositories/") || path.starts_with("namespaces/"))
        && path.trim_end_matches('/').ends_with("/tags")
    {
        return Err(Denied::InvalidEndpoint);
    }
    let qualified = package
        .split_once('/')
        .filter(|(registry, _)| *registry == "localhost" || registry.contains(['.', ':']));
    let Some((registry, repository)) = qualified else {
        // These Distribution origins also serve unqualified names.
        // The URL still names one exact wire repository. Keep this name
        // for the response check, including an approved library prefix.
        if matches!(
            host,
            "quay.io" | "registry-1.docker.io" | registry_path::GHCR
        ) {
            let repo = path
                .strip_suffix("/tags/list")
                .ok_or(Denied::InvalidEndpoint)?;
            let library = host == "registry-1.docker.io"
                && !package.contains('/')
                && repo.strip_prefix("library/") == Some(package);
            if !repo.split('/').all(repository_part) || (repo != package && !library) {
                return Err(Denied::InvalidEndpoint);
            }
            return Ok(MetadataRoute::Distribution(repo));
        }
        return Ok(MetadataRoute::Generic);
    };
    if registry != &endpoint[Position::BeforeHost..Position::AfterPort]
        || path.strip_suffix("/tags/list") != Some(repository)
        || !repository.split('/').all(repository_part)
    {
        return Err(Denied::InvalidEndpoint);
    }
    Ok(MetadataRoute::Distribution(repository))
}

fn valid_bearer(token: &str) -> bool {
    if token.len() > 4096 {
        return false;
    }
    let payload = token.trim_end_matches('=');
    !payload.is_empty()
        && payload
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~+/".contains(&c))
}

fn scoped_bearer(token: &str, fields: &[&str]) -> bool {
    valid_bearer(token) && !fields.iter().any(|value| value.contains(token))
}

/// Trusted transport only. Its implementation must verify TLS and never follow
/// redirects or reflect authorization headers. No transport is selected by jobs.
pub trait RegistryTransport {
    fn get(&mut self, endpoint: &Url, bearer: &str) -> u16;
}

fn permits_read(job: &Job, manager: &str, package: &str, datasource: &str) -> bool {
    job.manager == manager
        && !package.trim().is_empty()
        && !package.chars().any(char::is_control)
        && lookup::supported(manager, datasource)
        && job.updates.iter().all(|u| {
            u.dep.manager == manager
                && crate::git::valid_path(&u.dep.file)
                && u.dep.file.rsplit_once('/').map_or(".", |(dir, _)| dir) == job.workspace
        })
        && job
            .updates
            .iter()
            .any(|u| u.dep.name == package && u.dep.datasource == datasource)
}

/// Kept exclusively on the trusted side. The job-specific proxy instance is
/// selected by the supervisor, never by an ID supplied inside an HTTP request.
pub struct ReadProxy<T> {
    endpoint: Url,
    expires: Instant,
    token: Option<Zeroizing<String>>,
    transport: T,
}

impl<T: RegistryTransport> ReadProxy<T> {
    /// The entire grant, including the exact package URL, must come from
    /// administrator policy. A repository cannot select its own upstream.
    pub fn issue(
        job: &Job,
        manager: &str,
        package: &str,
        approved_endpoint: &str,
        expires: Instant,
        token: Zeroizing<String>,
        transport: T,
    ) -> Result<Self, Denied> {
        // This low-level API has no datasource argument. If a manager
        // has multiple sources for this name, require an explicit grant.
        let mut sources = job
            .updates
            .iter()
            .filter(|u| u.dep.name == package)
            .map(|u| u.dep.datasource.as_str());
        let source = sources.next().ok_or(Denied::OutsideJob)?;
        if sources.any(|other| other != source) || !permits_read(job, manager, package, source) {
            return Err(Denied::OutsideJob);
        }
        let endpoint = bearer_endpoint(source, package, approved_endpoint)?;
        let workspace = job.workspace.as_str();
        let fields = [manager, source, package, approved_endpoint, workspace];
        if !scoped_bearer(&token, &fields) {
            return Err(Denied::InvalidCredential);
        }
        Ok(Self {
            endpoint,
            expires,
            token: Some(token),
            transport,
        })
    }

    /// Only exact GET requests are representable. Never forward client headers.
    pub fn get(&mut self, requested_endpoint: &str) -> Result<u16, Denied> {
        if requested_endpoint != self.endpoint.as_str() {
            return Err(Denied::OutsideJob);
        }
        self.forward()
    }

    fn forward(&mut self) -> Result<u16, Denied> {
        // Erase the lease even on expiry, an HTTP challenge or a failed read.
        let token = self.token.take().ok_or(Denied::OutsideJob)?;
        if Instant::now() >= self.expires {
            return Err(Denied::Expired);
        }
        Ok(self.transport.get(&self.endpoint, token.as_str()))
    }

    /// Drop the lease and erase the broker's local token buffer.
    pub fn revoke(self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dependency;
    use std::time::Duration;

    const TARGET: &str = "https://registry.example.invalid/library";

    fn update(manager: &str, file: &str) -> Update {
        Update {
            dep: Dependency {
                manager: manager.into(),
                datasource: manager.into(),
                file: file.into(),
                name: "library".into(),
                current: "1.0.0".into(),
            },
            next: "1.1.0".into(),
        }
    }

    fn group() -> Group {
        Group {
            name: "shared".into(),
            updates: vec![
                update("npm", "web/package.json"),
                update("bundler", "web/Gemfile"),
                update("npm", "package.json"),
            ],
        }
    }

    #[derive(Serialize)]
    struct ReferenceView<'a> {
        manager: &'a str,
        updates: Vec<&'a Update>,
        workspace: &'a str,
    }

    #[test]
    fn grouping_preserves_boundaries() {
        let parts = jobs(&group()).unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].manager, "bundler");
        assert_eq!(parts[1].workspace, ".");
        assert_eq!(parts[2].workspace, "web");
        assert!(parts.iter().all(|j| j.updates.len() == 1));
    }

    #[test]
    fn invalid_paths_abort_the_group() {
        for path in ["/etc", "a/../b", "a//b", "a/./b", "a\\b", "a\0b", "C:/file"] {
            let mut g = group();
            g.updates.push(update("npm", path));
            assert!(jobs(&g).is_err());
        }
    }

    #[test]
    fn job_views_preserve_singleton_arrays_and_interleaved_update_order() {
        let mut group = group();
        group.updates[1].dep.datasource = "rubygems".into();
        let mut second = update("npm", "web/package.json");
        second.dep.name = "other-library".into();
        second.next = "1.2.0".into();
        group.updates.push(second);
        let expected = [
            ReferenceView {
                manager: "bundler",
                updates: vec![&group.updates[1]],
                workspace: "web",
            },
            ReferenceView {
                manager: "npm",
                updates: vec![&group.updates[2]],
                workspace: ".",
            },
            ReferenceView {
                manager: "npm",
                updates: vec![&group.updates[0], &group.updates[3]],
                workspace: "web",
            },
        ];
        let views = job_views(&group).unwrap();
        assert!(matches!(views[0].updates, JobUpdates::One(_)));
        assert!(matches!(views[2].updates, JobUpdates::Many(_)));
        assert_eq!(
            serde_json::to_vec(&views).unwrap(),
            serde_json::to_vec(&expected).unwrap()
        );
        assert_eq!(
            jobs(&group).unwrap()[2].updates,
            vec![group.updates[0].clone(), group.updates[3].clone()]
        );
    }

    #[test]
    fn job_views_reduce_sparse_capacity_without_growing_dense_capacity() {
        const UPDATE_COUNT: usize = 4096;
        let pointer_bytes = size_of::<&Update>();
        for dense in [false, true] {
            let group = Group {
                name: "all".into(),
                updates: (0..UPDATE_COUNT)
                    .map(|index| {
                        if dense {
                            let mut row = update("npm", "package.json");
                            row.dep.name = format!("dep-{index}");
                            row
                        } else {
                            let mut row = update("npm", &format!("projects/{index}/package.json"));
                            row.dep.name = "widget".into();
                            row
                        }
                    })
                    .collect(),
            };
            // Reconstruct the old Vec-backed view using its original push
            // order so the comparison uses this compiler's Vec growth.
            let mut partitions = BTreeMap::<(&str, &str), Vec<&Update>>::new();
            for row in &group.updates {
                let path = row.dep.file.as_str();
                let parent = path.rsplit_once('/').map_or(".", |(dir, _)| dir);
                partitions
                    .entry((&row.dep.manager, parent))
                    .or_default()
                    .push(row);
            }
            let reference: Vec<_> = partitions
                .into_iter()
                .map(|((manager, workspace), updates)| ReferenceView {
                    manager,
                    updates,
                    workspace,
                })
                .collect();
            let views = job_views(&group).unwrap();
            assert_eq!(views.len(), if dense { 1 } else { UPDATE_COUNT });
            assert_eq!(
                serde_json::to_vec(&views).unwrap(),
                serde_json::to_vec(&reference).unwrap()
            );
            let old_slots: usize = reference.iter().map(|view| view.updates.capacity()).sum();
            let new_slots: usize = views
                .iter()
                .map(|view| match &view.updates {
                    JobUpdates::One(_) => 0,
                    JobUpdates::Many(updates) => updates.capacity(),
                })
                .sum();
            let old_bytes =
                reference.capacity() * size_of::<ReferenceView<'_>>() + old_slots * pointer_bytes;
            let new_bytes = views.capacity() * size_of::<JobView<'_>>() + new_slots * pointer_bytes;
            if dense {
                assert!(new_slots >= UPDATE_COUNT);
                assert!(new_bytes <= old_bytes);
            } else {
                assert_eq!(new_slots, 0);
                assert!(new_bytes + UPDATE_COUNT * pointer_bytes <= old_bytes);
            }
        }
    }

    #[derive(Default)]
    struct Mock(usize);

    impl RegistryTransport for Mock {
        fn get(&mut self, endpoint: &Url, bearer: &str) -> u16 {
            assert_eq!(endpoint.as_str(), TARGET);
            assert_eq!(bearer, "fixture");
            self.0 += 1;
            200
        }
    }

    fn issue(job: &Job, endpoint: &str, expires: Instant) -> Result<ReadProxy<Mock>, Denied> {
        ReadProxy::issue(
            job,
            "npm",
            "library",
            endpoint,
            expires,
            Zeroizing::new("fixture".into()),
            Mock::default(),
        )
    }

    #[test]
    fn credentials_only_reach_exact_approved_reads() {
        let parts = jobs(&group()).unwrap();
        let later = Instant::now() + Duration::from_secs(60);
        assert!(matches!(
            issue(&parts[0], TARGET, later),
            Err(Denied::OutsideJob)
        ));
        let mut proxy = issue(&parts[1], TARGET, later).unwrap();
        for denied in ["/other", "?extra", "/../library", "#fragment"] {
            assert_eq!(
                proxy.get(&format!("{TARGET}{denied}")),
                Err(Denied::OutsideJob)
            );
        }
        assert_eq!(
            proxy.get("https://other.example.invalid/library"),
            Err(Denied::OutsideJob)
        );
        assert_eq!(proxy.transport.0, 0);
        assert_eq!(proxy.get(TARGET), Ok(200));
        assert_eq!(proxy.get(TARGET), Err(Denied::OutsideJob));
        assert!(proxy.token.is_none());
        assert_eq!(proxy.transport.0, 1);
        proxy.revoke();
    }

    #[test]
    fn a_docker_challenge_consumes_the_direct_proxy_lease() {
        const PACKAGE: &str = "images.example.invalid/team/base";
        const ENDPOINT: &str = "https://images.example.invalid/v2/team/base/tags/list";
        struct Challenge(u8);
        impl RegistryTransport for Challenge {
            fn get(&mut self, endpoint: &Url, bearer: &str) -> u16 {
                assert_eq!(endpoint.as_str(), ENDPOINT);
                assert!(bearer == "fixture");
                self.0 += 1;
                401
            }
        }
        let mut image = update("github-actions", "web/workflow.yml");
        image.dep.name = PACKAGE.into();
        image.dep.datasource = "docker".into();
        let mut job = Job {
            manager: "github-actions".into(),
            workspace: "web".into(),
            updates: vec![image.clone()],
        };
        let direct = |job: &Job, url: &str| {
            ReadProxy::issue(
                job,
                "github-actions",
                PACKAGE,
                url,
                Instant::now() + Duration::from_secs(30),
                Zeroizing::new("fixture".into()),
                Challenge(0),
            )
        };
        let other = "https://other.example.invalid/v2/team/base/tags/list";
        assert!(matches!(direct(&job, other), Err(Denied::InvalidEndpoint)));
        let mut proxy = direct(&job, ENDPOINT).unwrap();
        assert_eq!(proxy.get(other), Err(Denied::OutsideJob));
        assert_eq!(proxy.get(ENDPOINT), Ok(401));
        assert!(proxy.token.is_none());
        assert_eq!(proxy.get(ENDPOINT), Err(Denied::OutsideJob));
        assert_eq!(proxy.transport.0, 1);

        image.dep.datasource = "github-tags".into();
        job.updates.push(image);
        assert!(matches!(direct(&job, ENDPOINT), Err(Denied::OutsideJob)));
        let grant = RegistryGrant {
            manager: "github-actions",
            datasource: "docker",
            package: PACKAGE,
            endpoint: ENDPOINT,
            ..super::gateway_tests::grant()
        };
        let token = Zeroizing::new("fixture".into());
        assert!(RegistryGateway::issue("owner/repo", &job, grant, token).is_ok());
    }

    #[test]
    fn direct_proxy_checks_every_member_and_the_manager_source_pair() {
        let mut job = jobs(&group()).unwrap().remove(1);
        let later = Instant::now() + Duration::from_secs(30);
        let rejected = |job: &Job| matches!(issue(job, TARGET, later), Err(Denied::OutsideJob));
        job.updates[0].dep.datasource = "docker".into();
        assert!(rejected(&job));
        job.updates[0].dep.datasource = "npm".into();
        for other in [
            update("bundler", "Gemfile"),
            update("npm", "other/package.json"),
            update("npm", ".git"),
        ] {
            job.updates.push(other);
            assert!(rejected(&job));
            job.updates.pop();
        }
    }

    #[test]
    fn expired_and_invalid_grants_do_not_forward() {
        let job = &jobs(&group()).unwrap()[1];
        for target in [
            "http://example.invalid/path",
            "https://user@example.invalid/path",
            "https://example.invalid/",
        ] {
            assert!(matches!(
                issue(job, target, Instant::now()),
                Err(Denied::InvalidEndpoint)
            ));
        }
        let mut expired = issue(job, TARGET, Instant::now()).unwrap();
        assert_eq!(expired.get(TARGET), Err(Denied::Expired));
        assert!(expired.token.is_none());
        assert_eq!(expired.transport.0, 0);
    }
}

/// Trusted, exact scope for one metadata response. Never deserialize grants
/// from repository content. The admin binds the package to the complete URL.
pub struct RegistryGrant<'a> {
    pub repository: &'a str,
    pub workspace: &'a str,
    pub manager: &'a str,
    pub datasource: &'a str,
    pub package: &'a str,
    pub endpoint: &'a str,
    pub expires: Instant,
}

impl RegistryGrant<'_> {
    fn permits_bearer(&self, token: &str) -> bool {
        scoped_bearer(
            token,
            &[
                self.repository,
                self.workspace,
                self.manager,
                self.datasource,
                self.package,
                self.endpoint,
            ],
        )
    }
}

/// One gateway per trusted job channel and per package. The caller supplies
/// neither destination nor headers at read time. Raw bodies stay in the broker.
pub struct RegistryGateway {
    proxy: ReadProxy<CurlTransport>,
}

impl RegistryGateway {
    pub fn issue(
        repository: &str,
        job: &Job,
        grant: RegistryGrant<'_>,
        token: Zeroizing<String>,
    ) -> Result<Self, Denied> {
        Self::issue_with(repository, job, grant, |_| Ok(token))
    }

    fn authorize(repository: &str, job: &Job, grant: &RegistryGrant<'_>) -> Result<Url, Denied> {
        if !scope_path(repository)
            || repository != grant.repository
            || job.workspace != grant.workspace
            || !permits_read(job, grant.manager, grant.package, grant.datasource)
        {
            return Err(Denied::OutsideJob);
        }
        if grant.expires <= Instant::now() {
            return Err(Denied::Expired);
        }
        bearer_endpoint(grant.datasource, grant.package, grant.endpoint)
    }

    /// Resolve one credential on the broker side after checking the full
    /// scope. Secret resolution is part of the existing lease, not a renewal.
    pub fn issue_with(
        repository: &str,
        job: &Job,
        grant: RegistryGrant<'_>,
        resolve: impl FnOnce(&RegistryGrant<'_>) -> Result<Zeroizing<String>, Denied>,
    ) -> Result<Self, Denied> {
        let endpoint = Self::authorize(repository, job, &grant)?;
        let token = resolve(&grant)?;
        if grant.expires <= Instant::now() {
            return Err(Denied::Expired);
        }
        if !grant.permits_bearer(&token) {
            return Err(Denied::InvalidCredential);
        }
        let transport = CurlTransport {
            #[cfg(test)]
            test_ca: None,
            datasource: grant.datasource.to_owned(),
            package: grant.package.to_owned(),
            expires: grant.expires,
            result: None,
        };
        let proxy = ReadProxy {
            endpoint,
            expires: grant.expires,
            token: Some(token),
            transport,
        };
        Ok(Self { proxy })
    }

    /// A lease permits one attempt. Even failure consumes the grant.
    pub fn releases(mut self) -> Result<Vec<String>, Denied> {
        self.proxy.forward()?;
        self.proxy
            .transport
            .result
            .take()
            .ok_or(Denied::Transport)?
    }
}

struct CurlTransport {
    #[cfg(test)]
    test_ca: Option<std::path::PathBuf>,
    datasource: String,
    package: String,
    expires: Instant,
    result: Option<Result<Vec<String>, Denied>>,
}

const RESPONSE_LIMIT: usize = 16 * 1024 * 1024;

// Subprocess responses include curl's three-byte status. Appending it to
// a full 16 MiB body must not trigger another geometric doubling.
struct ResponseBuffer {
    bytes: Zeroizing<Vec<u8>>,
    limit: usize,
}

impl ResponseBuffer {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Zeroizing::new(Vec::new()),
            limit,
        }
    }

    fn window(&self, size: usize) -> usize {
        size.min(self.limit - self.bytes.len() + 1)
    }

    fn receive(mut input: impl Read, limit: usize) -> std::io::Result<Zeroizing<Vec<u8>>> {
        let mut body = Self::new(limit);
        let mut scratch = Zeroizing::new([0; 16 * 1024]);
        loop {
            let end = body.window(scratch.len());
            match input.read(&mut scratch[..end]) {
                Ok(0) => return Ok(body.bytes),
                Ok(n) => body.write_all(&scratch[..n])?,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
    }
}

impl Write for ResponseBuffer {
    fn write(&mut self, chunk: &[u8]) -> std::io::Result<usize> {
        let len = self.bytes.len();
        if chunk.len() > self.limit - len {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let capacity = self.bytes.capacity();
        let required = len + chunk.len();
        if required > capacity {
            let growth = (capacity * 2).max(8).max(required);
            // Avoid reallocating the entire body just for the status.
            let target = if growth >= self.limit.saturating_sub(3) {
                self.limit
            } else {
                growth
            };
            self.bytes
                .try_reserve_exact(target - len)
                .map_err(|_| std::io::ErrorKind::OutOfMemory)?;
        }
        self.bytes.extend_from_slice(chunk);
        Ok(chunk.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn curl_command(endpoint: &Url, timeout: Duration) -> Command {
    // The credential travels over a private pipe. Disable curlrc, ambient
    // proxies, expansion, redirect protocols and user-defined request headers.
    let mut command = Command::new("/usr/bin/curl");
    command
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .args([
            "--disable",
            "--silent",
            "--globoff",
            "--proto",
            "=https",
            // Redirects are never followed. Keep an explicit nonempty protocol
            // set for curl versions rejecting an empty redirect protocol list.
            "--proto-redir",
            "=https",
            "--max-redirs",
            "0",
            "--tlsv1.2",
            "--noproxy",
            "*",
            "--connect-timeout",
            "5",
            "--max-time",
            &format!("{:.3}", timeout.as_secs_f64()),
            "--max-filesize",
            &RESPONSE_LIMIT.to_string(),
            "--header",
            "@-",
            "--write-out",
            "%{response_code}",
            "--url",
            endpoint.as_str(),
        ]);
    command
}

fn parse_metadata(
    endpoint: &Url,
    datasource: &str,
    package: &str,
    data: &[u8],
    token: &str,
) -> Result<Vec<String>, Denied> {
    let body = data.strip_suffix(b"200").ok_or(Denied::InvalidResponse)?;
    if body.len() > RESPONSE_LIMIT {
        return Err(Denied::InvalidResponse);
    }
    let route = metadata_route(datasource, package, endpoint)?;
    if !token.is_empty() {
        route.require_bearer_support()?;
    }
    let names = match route {
        // Keep anonymous registry inspection compatible with sparse legacy
        // inventory. Credentialed reads require the registry-specific fields.
        MetadataRoute::NpmRegistry | MetadataRoute::RubyGems if token.is_empty() => {
            crate::registry::planning_releases_for(datasource, package, body)
        }
        MetadataRoute::Unity => crate::registry::unity_versions(package, body),
        MetadataRoute::RubyGems => crate::registry::authenticated_gem_versions(package, body),
        MetadataRoute::GithubNpm | MetadataRoute::NpmRegistry => {
            crate::registry::complete_npm(package, body)
        }
        MetadataRoute::ClojarsArtifact => crate::registry::clojars(package, body),
        MetadataRoute::HexPackage => crate::registry::hexpm(package, body),
        MetadataRoute::Anaconda(full_name) => crate::registry::anaconda(full_name, body),
        MetadataRoute::Distribution(name) => crate::registry::docker_v2_tags(name, body),
        MetadataRoute::Hub => crate::registry::docker_hub_tags(body),
        MetadataRoute::Quay => crate::registry::docker_quay_tags(body),
        MetadataRoute::TypstPreview => return typst::releases(package, body),
        MetadataRoute::HelmIndex => crate::registry::helm_index(body, package),
        MetadataRoute::DotnetSdk(channel) => crate::registry::dotnet_sdk(channel, body),
        MetadataRoute::GoDownloads => go_downloads::releases(body),
        MetadataRoute::FlutterReleases => crate::registry::flutter_linux(body),
        MetadataRoute::PuppetModule => crate::registry::puppet_module(package, body),
        MetadataRoute::GalaxyRole => crate::registry::galaxy_role(package, body),
        MetadataRoute::Buildpack => crate::registry::buildpack(package, body),
        MetadataRoute::Generic | MetadataRoute::Glasskube | MetadataRoute::Devbox => {
            crate::registry::planning_releases_for(datasource, package, body)
        }
        MetadataRoute::CircleOrb => crate::registry::public_orb(package, body),
        MetadataRoute::PodOverview => crate::registry::pod_versions(body),
        MetadataRoute::JuliaVersions => julia::releases(body),
    }
    .map_err(|_| Denied::InvalidResponse)?;
    if !token.is_empty() && names.iter().any(|name| name.contains(token)) {
        return Err(Denied::InvalidResponse);
    }
    Ok(names)
}

impl CurlTransport {
    fn gitlab_tags(&self, endpoint: &Url) -> bool {
        self.datasource == "gitlab-tags" && endpoint.host_str() == Some("gitlab.com")
    }

    // A repository list can look like a complete JSON document
    // even when only the first page is present. Never follow a response
    // link under the authority of this single, operator-approved GET.
    fn requires_headers(&self, endpoint: &Url) -> bool {
        self.datasource == "docker"
            || endpoint.host_str() == Some("api.github.com")
            || self.gitlab_tags(endpoint)
    }

    fn command(&self, endpoint: &Url) -> Result<Command, Denied> {
        let remaining = self.expires.saturating_duration_since(Instant::now());
        if remaining < Duration::from_millis(1) {
            return Err(Denied::Expired);
        }
        let mut command = curl_command(endpoint, remaining.min(Duration::from_secs(30)));
        if self.requires_headers(endpoint) {
            command.arg("--include");
        }
        #[cfg(test)]
        if let Some(ca) = &self.test_ca {
            command.arg("--cacert").arg(ca);
        }
        Ok(command)
    }

    fn fetch(&self, endpoint: &Url, bearer: Option<&str>) -> Result<Vec<String>, Denied> {
        self.transfer(endpoint, self.command(endpoint)?, bearer)
    }

    fn download(
        &self,
        command: Command,
        bearer: Option<&str>,
    ) -> Result<Zeroizing<Vec<u8>>, Denied> {
        let data = receive(command, bearer)?;
        if Instant::now() >= self.expires {
            return Err(Denied::Expired);
        }
        Ok(data)
    }

    fn transfer(
        &self,
        endpoint: &Url,
        command: Command,
        bearer: Option<&str>,
    ) -> Result<Vec<String>, Denied> {
        let data = self.download(command, bearer)?;
        self.response(endpoint, &data, bearer)
    }

    fn response(
        &self,
        endpoint: &Url,
        data: &[u8],
        bearer: Option<&str>,
    ) -> Result<Vec<String>, Denied> {
        let (page, total) = if self.gitlab_tags(endpoint) {
            let (page, count) = docker::gitlab_tags(data, endpoint.as_str())?;
            (page, Some(count))
        } else if self.requires_headers(endpoint) {
            (docker::single_page(data)?, None)
        } else {
            (data, None)
        };
        let names = parse_metadata(
            endpoint,
            &self.datasource,
            &self.package,
            page,
            bearer.unwrap_or_default(),
        )?;
        if total.is_some_and(|n| n != names.len()) {
            return Err(Denied::InvalidResponse);
        }
        Ok(names)
    }
}

fn receive(mut command: Command, bearer: Option<&str>) -> Result<Zeroizing<Vec<u8>>, Denied> {
    let mut child = command.spawn().map_err(|_| Denied::Transport)?;
    let transfer = (|| {
        let mut input = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("stdin"))?;
        if let Some(value) = bearer {
            input.write_all(b"Authorization: Bearer ")?;
            input.write_all(value.as_bytes())?;
            input.write_all(b"\n")?;
        }
        drop(input);
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("stdout"))?;
        ResponseBuffer::receive(stdout, RESPONSE_LIMIT + 3)
    })();
    if transfer.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| Denied::Transport)?;
    #[cfg(test)]
    if !status.success() {
        eprintln!("metadata client exit code {:?}", status.code());
    }
    if !status.success() {
        return Err(Denied::Transport);
    }
    transfer.map_err(|_| Denied::Transport)
}

/// Only the read-only SCM inspector can derive these requests from an approval.
pub(crate) fn gitlab_get(url: &Url, bearer: &str) -> Result<Zeroizing<Vec<u8>>, Denied> {
    if !url
        .as_str()
        .starts_with("https://gitlab.com/api/v4/projects/")
        || url.fragment().is_some()
    {
        return Err(Denied::OutsideJob);
    }
    scm_get(url, bearer)
}

pub(crate) fn github_get(url: &Url, bearer: &str) -> Result<Zeroizing<Vec<u8>>, Denied> {
    if !url.as_str().starts_with("https://api.github.com/repos/") || url.fragment().is_some() {
        return Err(Denied::OutsideJob);
    }
    scm_get(url, bearer)
}

fn scm_get(url: &Url, bearer: &str) -> Result<Zeroizing<Vec<u8>>, Denied> {
    if !valid_bearer(bearer) {
        return Err(Denied::InvalidCredential);
    }
    let command = curl_command(url, Duration::from_secs(20));
    let mut body = receive(command, Some(bearer))?;
    if !body.ends_with(b"200") {
        return Err(Denied::InvalidResponse);
    }
    let n = body.len() - 3;
    body.truncate(n);
    Ok(body)
}

pub(crate) fn public_release(url: &Url) -> Result<Zeroizing<Vec<u8>>, Denied> {
    let mut command = curl_command(url, Duration::from_secs(20));
    command.args(["--user-agent", "renovo (https://github.com/mkusaka/renovo)"]);
    let mut body = receive(command, None)?;
    if !body.ends_with(b"200") {
        return Err(Denied::InvalidResponse);
    }
    let n = body.len() - 3;
    body.truncate(n);
    Ok(body)
}

impl RegistryTransport for CurlTransport {
    fn get(&mut self, endpoint: &Url, bearer: &str) -> u16 {
        let result = self.fetch(endpoint, Some(bearer));
        let status = if result.is_ok() { 200 } else { 0 };
        self.result = Some(result);
        status
    }
}

#[cfg(test)]
mod gateway_tests {
    use super::*;
    use crate::Dependency;

    #[test]
    fn status_suffix_and_json_escaping_obey_the_response_budget() {
        use std::io::{self, ErrorKind};

        let limit = RESPONSE_LIMIT + 3;
        let exact = io::repeat(b'a')
            .take(RESPONSE_LIMIT as u64)
            .chain(b"200".as_slice());
        let body = ResponseBuffer::receive(exact, limit).unwrap();
        assert!(body.ends_with(b"200"));
        assert_eq!(body.len(), limit);
        assert_eq!(body.capacity(), limit);
        drop(body);

        let mut suffix = ResponseBuffer::new(35);
        suffix.write_all(&[0; 32]).unwrap();
        assert_eq!(suffix.bytes.capacity(), 35);
        suffix.write_all(b"200").unwrap();
        assert!(suffix.write_all(b"x").is_err());

        let mut excess = io::repeat(0).take(100);
        let error = ResponseBuffer::receive(&mut excess, 67).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        assert_eq!(excess.limit(), 32);

        let mut frame = ResponseBuffer::new(16);
        assert!(serde_json::to_writer(&mut frame, &["\n".repeat(8)]).is_err());
        assert!(frame.bytes.capacity() <= 16);
    }

    pub(super) fn job() -> Job {
        Job {
            manager: "npm".into(),
            workspace: "web".into(),
            updates: vec![Update {
                dep: Dependency {
                    manager: "npm".into(),
                    datasource: "npm".into(),
                    name: "demo".into(),
                    current: "1.0.0".into(),
                    file: "web/package.json".into(),
                },
                next: "1.2.0".into(),
            }],
        }
    }

    pub(super) fn grant() -> RegistryGrant<'static> {
        RegistryGrant {
            repository: "owner/repo",
            workspace: "web",
            manager: "npm",
            datasource: "npm",
            package: "demo",
            endpoint: "https://registry.example.invalid/demo",
            expires: Instant::now() + Duration::from_secs(30),
        }
    }

    #[test]
    fn grants_are_bound_to_the_full_job_scope() {
        let issue =
            |g| RegistryGateway::issue("owner/repo", &job(), g, Zeroizing::new("fixture".into()));
        assert!(issue(grant()).is_ok());
        for g in [
            RegistryGrant {
                repository: "other/repo",
                ..grant()
            },
            RegistryGrant {
                workspace: "backend",
                ..grant()
            },
            RegistryGrant {
                manager: "bundler",
                ..grant()
            },
            RegistryGrant {
                datasource: "docker",
                ..grant()
            },
            RegistryGrant {
                package: "another",
                ..grant()
            },
        ] {
            assert!(matches!(issue(g), Err(Denied::OutsideJob)));
        }
        let bad = Zeroizing::new("invalid\nheader".into());
        assert!(matches!(
            RegistryGateway::issue("owner/repo", &job(), grant(), bad),
            Err(Denied::InvalidCredential)
        ));
    }

    #[test]
    fn matching_malformed_repositories_never_reach_secret_resolution() {
        for repository in [
            ".",
            "/repo",
            "owner//repo",
            "owner/ /repo",
            "owner/../repo",
            "owner/.Git",
            "owner/.GIT... ",
            "owner/repo\n",
            "owner:repo",
        ] {
            let route = RegistryGrant {
                repository,
                ..grant()
            };
            assert!(matches!(
                RegistryGateway::issue_with(repository, &job(), route, |_| panic!(
                    "invalid scope reached the credential resolver"
                )),
                Err(Denied::OutsideJob)
            ));
        }
        for repository in ["repo", "org/group/repo", "owner/.github", "owner/two words"] {
            let route = RegistryGrant {
                repository,
                ..grant()
            };
            assert!(RegistryGateway::authorize(repository, &job(), &route).is_ok());
        }
    }

    #[test]
    fn bearer_padding_and_visible_route_fields_are_checked_before_transport() {
        for token in ["abc", "abc=", "a._~+/9-=="] {
            assert!(valid_bearer(token));
        }
        for token in ["", "=", "==", "=abc", "a=b", "a b", "a\nb", "a:b"] {
            assert!(!valid_bearer(token));
        }
        for token in ["owner", "web", "npm", "demo", "registry", "a=b"] {
            let value = Zeroizing::new(token.to_owned());
            assert!(matches!(
                RegistryGateway::issue("owner/repo", &job(), grant(), value),
                Err(Denied::InvalidCredential)
            ));
        }
    }

    #[test]
    fn matching_job_and_grant_cannot_authorize_an_unlisted_route() {
        let mut job = job();
        job.updates[0].dep.datasource = "docker".into();
        let grant = RegistryGrant {
            datasource: "docker",
            ..grant()
        };
        assert!(matches!(
            RegistryGateway::issue("owner/repo", &job, grant, Zeroizing::new("fixture".into())),
            Err(Denied::OutsideJob)
        ));
    }

    #[test]
    fn mismatched_response_package_is_rejected() {
        assert_eq!(
            parse_metadata(
                &query_free_https(grant().endpoint).unwrap(),
                "npm",
                "demo",
                br#"{"name":"other","versions":{"1.2.3":{}}}200"#,
                ""
            ),
            Err(Denied::InvalidResponse)
        );
    }

    #[test]
    fn request_is_https_only_and_uses_private_input() {
        let url = Url::parse(grant().endpoint).unwrap();
        let cmd = curl_command(&url, Duration::from_secs(1));
        let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(args[0], "--disable");
        for pair in [
            ["--header", "@-"],
            ["--max-redirs", "0"],
            ["--proto", "=https"],
        ] {
            assert!(args.windows(2).any(|w| w == pair));
        }
        assert!(!args.contains(&"--location"));
        assert!(!args.contains(&"--insecure"));
    }

    #[test]
    fn github_npm_keeps_inventory_and_rejects_unbound_versions() {
        let package = "@example/demo";
        let url = query_free_https("https://npm.pkg.github.com/@example%2fdemo").unwrap();
        let good = r#"{"name":"@example/demo","versions":{"1.2.3":{"name":"@example/demo","version":"1.2.3","deprecated":"old"}}}"#;
        for token in ["", "fixture"] {
            let read = |body: &str| {
                parse_metadata(&url, "npm", package, format!("{body}200").as_bytes(), token)
            };
            assert_eq!(read(good).unwrap(), ["1.2.3"]);
            for invalid in [
                r#"{"versions":{"1.2.3":{"name":"@example/demo","version":"1.2.3"}}}"#,
                r#"{"name":"@example/demo","versions":{"1.2.3":{"version":"1.2.3"}}}"#,
                r#"{"name":"@example/demo","versions":{"1.2.3":{"name":"@example/demo"}}}"#,
                r#"{"name":"@example/demo","versions":{"1.2.3":{"name":"@other/demo","version":"1.2.3"}}}"#,
                r#"{"name":"@example/demo","versions":{"1.2.3":{"name":"@example/demo","version":"1.2.4"}}}"#,
            ] {
                assert_eq!(read(invalid), Err(Denied::InvalidResponse));
            }
        }
        assert!(
            crate::registry::public_npm(package, good.as_bytes())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn credentialed_npm_requires_the_exact_packument_and_every_version_identity() {
        let registry = query_free_https("https://registry.npmjs.org/@org%2fdemo").unwrap();
        let mirror = query_free_https("https://mirror.invalid/demo").unwrap();
        let read = |url, body: &str, token| {
            parse_metadata(
                url,
                "npm",
                "@org/demo",
                format!("{body}200").as_bytes(),
                token,
            )
        };
        let sparse = r#"{"name":"@org/demo","versions":{"1.0.0":{}}}"#;
        assert_eq!(read(&registry, sparse, "").unwrap(), ["1.0.0"]);
        assert_eq!(read(&mirror, sparse, "fixture").unwrap(), ["1.0.0"]);
        let complete = r#"{"name":"@org/demo","versions":{"1.0.0":{"name":"@org/demo","version":"1.0.0","deprecated":"old"}}}"#;
        assert_eq!(read(&registry, complete, "fixture").unwrap(), ["1.0.0"]);
        for bad in [
            sparse,
            r#"{"versions":{"1.0.0":{"name":"@org/demo","version":"1.0.0"}}}"#,
            r#"{"name":"@org/demo","versions":{"1.0.0":{"name":"@org/demo"}}}"#,
            r#"{"name":"@org/demo","versions":{"1.0.0":{"name":"@org/demo","version":"1.0.1"}}}"#,
            r#"{"name":"@org/demo","versions":{"1.0.0":{"name":"@org/demo","version":"1.0.0"},"2.0.0":{"name":"@org/other","version":"2.0.0"}}}"#,
        ] {
            assert_eq!(
                read(&registry, bad, "fixture"),
                Err(Denied::InvalidResponse)
            );
        }
    }

    #[test]
    fn credentialed_rubygems_checks_numbers_and_platform_rows_without_inventing_a_name() {
        let read = |url: &url::Url, body: &str, token: &str| {
            parse_metadata(
                url,
                "rubygems",
                "rake",
                format!("{body}200").as_bytes(),
                token,
            )
        };
        let sparse = r#"[{"number":"1.0.0"}]"#;
        let mirror = query_free_https("https://mirror.invalid/rake").unwrap();
        assert_eq!(read(&mirror, sparse, "fixture").unwrap(), ["1.0.0"]);
        for host in ["rubygems.org", "api.rubygems.org"] {
            let url =
                query_free_https(&format!("https://{host}/api/v1/versions/rake.json")).unwrap();
            assert_eq!(read(&url, sparse, "").unwrap(), ["1.0.0"]);
            let good = r#"[
                {"number":"1.0.0","platform":"ruby","prerelease":false},
                {"number":"1.0.0","platform":"x86_64-linux","prerelease":false},
                {"number":"1.0.rc1","platform":"java","prerelease":true},
                {"number":"2-alpha-1.2","platform":"ruby","prerelease":true}
            ]"#;
            assert_eq!(
                read(&url, good, "fixture").unwrap(),
                ["1.0.0", "1.0.rc1", "2-alpha-1.2"]
            );
            for bad in [
                sparse.to_owned(),
                good.replace("x86_64-linux", "other/linux"),
                good.replace("false", "null"),
                good.replace("1.0.rc1", "1..rc1"),
                good.replace("1.0.rc1", "v1.0"),
                good.replace("1.0.rc1", "1.0-beta."),
                good.replace("1.0.rc1", "1.0-"),
                good.replace(
                    r#""number":"1.0.rc1""#,
                    r#""number":"1.0.rc1","name":"other""#,
                ),
            ] {
                assert_eq!(read(&url, &bad, "fixture"), Err(Denied::InvalidResponse));
            }
        }
    }

    #[test]
    fn unity_package_reads_match_the_public_release_schema() {
        const PACKAGE: &str = "com.unity.xr.openxr";
        let url = query_free_https("https://packages.unity.com/com.unity.xr.openxr").unwrap();
        let read = |page: &str, token| {
            parse_metadata(
                &url,
                "unity3d",
                PACKAGE,
                format!("{page}200").as_bytes(),
                token,
            )
        };
        let good = r#"{"versions":{"1.14.2":{"version":"1.14.2"}},"time":{"1.14.2":"2025-03-27T10:54:45.412Z"}}"#;
        assert_eq!(read(good, "").unwrap(), ["1.14.2"]);
        assert_eq!(read(good, "fixture"), Err(Denied::InvalidEndpoint));
        assert!(read(r#"{"versions":{},"time":{}}"#, "").unwrap().is_empty());
        for page in [
            r#"{"versions":{"1.0.0":{"version":"1.0.0"}}}"#,
            r#"{"versions":{"1.0.0":{}},"time":{}}"#,
            r#"{"versions":{"1.0.0":{"version":"2.0.0"}},"time":{}}"#,
            r#"{"name":"com.other.demo","versions":{},"time":{}}"#,
            r#"{"versions":{"1.0.0":{"name":"com.other.demo","version":"1.0.0"}},"time":{}}"#,
            r#"{"versions":{},"time":{"1.2.3":false}}"#,
        ] {
            assert_eq!(read(page, ""), Err(Denied::InvalidResponse));
        }
        for key in [
            "com.other.demo",
            "com.Unity.xr.openxr",
            "demo",
            "org..demo",
            "com.unity/xr",
        ] {
            assert!(metadata_route("unity3d", key, &url).is_err());
        }
    }

    #[test]
    fn gitlab_tag_headers_are_not_package_feed_or_scm_approvals() {
        let endpoint = "https://gitlab.com/api/v4/projects/Org%2FTool/repository/tags";
        let url = query_free_https(endpoint).unwrap();
        let mut transport = CurlTransport {
            test_ca: None,
            datasource: "gitlab-tags".to_owned(),
            package: "Org/Tool".to_owned(),
            expires: Instant::now() + Duration::from_secs(30),
            result: None,
        };
        assert!(
            transport
                .command(&url)
                .unwrap()
                .get_args()
                .any(|arg| arg == "--include")
        );
        for token in [None, Some("fixture")] {
            let reply = |headers: &str| {
                let frame = format!("HTTP/2 200\r\n{headers}\r\n\r\n[{{\"name\":\"v1.2.3\"}}]200");
                transport.response(&url, frame.as_bytes(), token)
            };
            let self_links = format!(
                "X-Total: 1\r\nX-Next-Page: \r\nX-Prev-Page:\r\nLink: <{endpoint}?page=1&per_page=20>; rel=\"first\", <{endpoint}?per_page=20&page=1>; rel=\"last\""
            );
            assert_eq!(reply(&self_links).unwrap(), ["v1.2.3"]);
            assert_eq!(reply("x-total: 1").unwrap(), ["v1.2.3"]);
            for invalid in [
                "X-Page: 1",
                "X-Total: 2",
                "X-Total: 1\r\nX-Total-Pages: 2",
                "X-Total: 1\r\nX-Next-Page: 2",
                "X-Total: 1\r\nX-Prev-Page: 1",
                "X-Total: 1\r\nX-Page: 2",
                "X-Total: 1\r\nX-Per-Page: 0",
                "X-Total: 1\r\nx-total: 1",
                &self_links.replace("page=1", "page=2"),
                &self_links.replace("Org%2FTool", "Other%2FTool"),
                &self_links.replace("\"last\"", "\"next\""),
            ] {
                assert_eq!(reply(invalid), Err(Denied::InvalidResponse));
            }
        }
        for datasource in ["npm", "maven"] {
            transport.datasource = datasource.to_owned();
            assert!(!transport.requires_headers(&url));
        }
    }

    #[test]
    fn github_metadata_requires_a_complete_approved_response() {
        for (source, operation, field) in [
            ("github-tags", "tags", "name"),
            ("github-releases", "releases", "tag_name"),
        ] {
            let transport = CurlTransport {
                test_ca: None,
                datasource: source.to_owned(),
                package: "owner/tool".to_owned(),
                expires: Instant::now() + Duration::from_secs(30),
                result: None,
            };
            let endpoint = format!("https://api.github.com/repos/owner/tool/{operation}");
            let url = query_free_https(&endpoint).unwrap();
            let mirror = query_free_https("https://mirror.invalid/tool").unwrap();
            let includes = |url| {
                transport
                    .command(url)
                    .unwrap()
                    .get_args()
                    .filter(|arg| *arg == "--include")
                    .count()
            };
            assert_eq!(includes(&url), 1);
            assert_eq!(includes(&mirror), 0);
            let data = format!(r#"[{{"{field}":"v1.2.3"}}]200"#);
            for token in [None, Some("fixture")] {
                let complete =
                    format!("HTTP/2 200\r\nContent-Type: application/json\r\n\r\n{data}");
                assert_eq!(
                    transport
                        .response(&url, complete.as_bytes(), token)
                        .unwrap(),
                    ["v1.2.3"]
                );
                assert_eq!(
                    transport.response(&mirror, data.as_bytes(), token).unwrap(),
                    ["v1.2.3"]
                );
                assert_eq!(
                    transport.response(&url, data.as_bytes(), token),
                    Err(Denied::InvalidResponse)
                );
                for header in [
                    "Link: <https://api.github.com/repos/owner/tool/tags?page=2>; rel=next",
                    "lInK: <https://other.invalid/releases>; rel=last",
                    "Content-Range: bytes 0-1/20",
                    "WWW-Authenticate: Bearer",
                ] {
                    let reply = format!("HTTP/1.1 200 OK\r\n{header}\r\n\r\n{data}");
                    assert_eq!(
                        transport.response(&url, reply.as_bytes(), token),
                        Err(Denied::InvalidResponse)
                    );
                }
            }
        }
    }

    #[test]
    fn docker_broker_preserves_tie_order_after_binding_the_package() {
        let url = query_free_https(grant().endpoint).unwrap();
        let page = br#"{"name":"library/demo","tags":["1.3","v1.3","1.3"]}200"#;
        let names = parse_metadata(&url, "docker", "demo", page, "fixture").unwrap();
        assert_eq!(names, ["v1.3", "1.3"]);
        for (package, token) in [("other", "fixture"), ("demo", "v1.3")] {
            assert_eq!(
                parse_metadata(&url, "docker", package, page, token),
                Err(Denied::InvalidResponse)
            );
        }
    }

    #[test]
    fn quay_page_is_complete_public_and_ordered() {
        let endpoint =
            "https://quay.io/api/v1/repository/team/base/tag/?limit=100&page=1&onlyActiveTags=true";
        assert_eq!(query_free_https(endpoint), Err(Denied::InvalidEndpoint));
        let url = canonical_https(endpoint).unwrap();
        let parse =
            |body: &[u8], token| parse_metadata(&url, "docker", "quay.io/team/base", body, token);
        let valid = br#"{"page":1,"has_additional":false,"tags":[{"name":"1.3"},{"name":"v1.3","weight":0.5},{"name":"1.3"}]}200"#;
        assert_eq!(parse(valid, "").unwrap(), ["v1.3", "1.3"]);
        assert_eq!(parse(valid, "fixture"), Err(Denied::InvalidEndpoint));
        assert!(
            parse(br#"{"tags":[],"has_additional":false}200"#, "")
                .unwrap()
                .is_empty()
        );
        for raw in [
            r#"{"tags":[{"name":"1.3"}],"has_additional":true}200"#,
            r#"{"tags":[],"page":2,"has_additional":false}200"#,
            r#"{"tags":[],"page":null,"has_additional":false}200"#,
            r#"{"tags":[],"next":"other","has_additional":false}200"#,
            r#"{"tags":["1.3"],"has_additional":false}200"#,
            r#"{"tags":[{"name":"1.3","n\u0061me":"1.4"}],"has_additional":false}200"#,
            r#"{"tags":[]}200"#,
            r#"[1,false,[]]200"#,
        ] {
            assert_eq!(parse(raw.as_bytes(), ""), Err(Denied::InvalidResponse));
        }
        for count in [100, 101] {
            let rows = vec![serde_json::json!({"name":"1.3"}); count];
            let page = serde_json::json!({"tags":rows,"has_additional":false});
            assert_eq!(
                parse(format!("{page}200").as_bytes(), "").is_ok(),
                count == 100
            );
        }
    }

    #[test]
    fn known_registry_mismatches_never_resolve_a_bearer() {
        for (manager, datasource, endpoint) in [
            ("cargo", "crate", "https://crates.io/api/v1/crates/other"),
            ("dockerfile", "docker", "https://registry.npmjs.org/demo"),
            (
                "npm",
                "npm",
                "https://hub.docker.com/v2/repositories/library/demo/tags",
            ),
            (
                "bundler",
                "rubygems",
                "https://quay.io/v2/team/demo/tags/list",
            ),
            (
                "cargo",
                "crate",
                "https://registry-1.docker.io/v2/library/demo/tags/list",
            ),
            ("npm", "npm", "https://registry.npmjs.org/another"),
            (
                "npm",
                "npm",
                "https://rubygems.org/api/v1/versions/demo.json",
            ),
            (
                "bundler",
                "rubygems",
                "https://rubygems.org/api/v1/versions/other.json",
            ),
            ("bundler", "rubygems", "https://registry.npmjs.org/demo"),
        ] {
            let mut job = job();
            job.manager = manager.into();
            let dep = &mut job.updates[0].dep;
            dep.manager = manager.into();
            dep.datasource = datasource.into();
            dep.file = match manager {
                "bundler" => "web/Gemfile",
                "cargo" => "web/Cargo.toml",
                "dockerfile" => "web/Dockerfile",
                _ => "web/package.json",
            }
            .into();
            let wrong = RegistryGrant {
                manager,
                datasource,
                endpoint,
                ..grant()
            };
            let denied = RegistryGateway::issue_with("owner/repo", &job, wrong, |_| {
                panic!("mismatched metadata route reached the credential store")
            });
            assert!(matches!(denied, Err(Denied::InvalidEndpoint)));
        }
    }

    #[test]
    fn qualified_docker_routes_are_checked_before_resolving_credentials() {
        let package = "images.example.invalid:5443/team/base";
        for manager in ["dockerfile", "github-actions", "docker-compose"] {
            let mut job = job();
            job.manager = manager.into();
            let dep = &mut job.updates[0].dep;
            dep.manager = manager.into();
            dep.datasource = "docker".into();
            dep.name = package.into();
            dep.file = "web/Dockerfile".into();
            let route = |endpoint| RegistryGrant {
                manager,
                datasource: "docker",
                package,
                endpoint,
                ..grant()
            };
            let exact = "https://images.example.invalid:5443/v2/team/base/tags/list";
            RegistryGateway::issue_with("owner/repo", &job, route(exact), |_| {
                Ok(Zeroizing::new("fixture".into()))
            })
            .unwrap();
            for endpoint in [
                "https://other.example.invalid:5443/v2/team/base/tags/list",
                "https://images.example.invalid/v2/team/base/tags/list",
                "https://images.example.invalid:5444/v2/team/base/tags/list",
                "https://images.example.invalid:5443/v2/other/base/tags/list",
                "https://images.example.invalid:5443/v2/team%2Fbase/tags/list",
                "https://images.example.invalid:5443/v2/team/base/manifests/latest",
            ] {
                let wrong = route(endpoint);
                let denied = RegistryGateway::issue_with("owner/repo", &job, wrong, |_| {
                    panic!("mismatched image route reached the credential store")
                });
                assert!(matches!(denied, Err(Denied::InvalidEndpoint)));
            }
        }
    }

    #[test]
    fn ghcr_binds_only_the_approved_repository_tag_list() {
        let image = "ghcr.io/devcontainers/features/node";
        let valid = "https://ghcr.io/v2/devcontainers/features/node/tags/list";
        for name in [image, "devcontainers/features/node"] {
            assert!(bearer_endpoint("docker", name, valid).is_ok());
            assert!(bearer_endpoint("npm", name, valid).is_err());
            for endpoint in [
                "https://ghcr.io/token",
                "https://ghcr.io/v2/",
                "https://ghcr.io/v2/devcontainers/features/node/manifests/latest",
                "https://ghcr.io/v2/org/features/node/tags/list",
                "https://ghcr.io/v2/devcontainers/features%2Fnode/tags/list",
                "https://ghcr.io/v2/devcontainers/features/node/tags/list?n=1",
                "https://ghcr.io:5443/v2/devcontainers/features/node/tags/list",
                "https://ghcr.io./v2/devcontainers/features/node/tags/list",
                "https://GHCR.IO/v2/devcontainers/features/node/tags/list",
                "https://ghcr.io:443/v2/devcontainers/features/node/tags/list",
            ] {
                assert!(bearer_endpoint("docker", name, endpoint).is_err());
            }
        }
        for name in [
            "node",
            "other.invalid/devcontainers/features/node",
            "ghcr.io/node",
        ] {
            assert!(bearer_endpoint("docker", name, valid).is_err());
        }
        for repo in ["node", "Upstream/node", "team//node", "team/../node"] {
            let endpoint = format!("https://ghcr.io/v2/{repo}/tags/list");
            assert!(bearer_endpoint("docker", repo, &endpoint).is_err());
        }
    }

    #[test]
    fn unqualified_distribution_reads_require_the_wire_repository() {
        for (host, package, repository) in [
            ("quay.io", "team/base", "team/base"),
            ("ghcr.io", "team/base", "team/base"),
            ("ghcr.io", "ghcr.io/team/pkg/base", "team/pkg/base"),
            ("registry-1.docker.io", "team/base", "team/base"),
            ("registry-1.docker.io", "base", "library/base"),
            ("registry-1.docker.io", "base", "base"),
        ] {
            let endpoint = format!("https://{host}/v2/{repository}/tags/list");
            let url = query_free_https(&endpoint).unwrap();
            let transport = CurlTransport {
                test_ca: None,
                datasource: "docker".to_owned(),
                package: package.to_owned(),
                expires: Instant::now() + Duration::from_secs(30),
                result: None,
            };
            for token in [None, Some("fixture")] {
                let reply = |body: &str| {
                    let bytes = format!("HTTP/2 200\r\n\r\n{body}200");
                    transport.response(&url, bytes.as_bytes(), token)
                };
                let good = format!(r#"{{"name":"{repository}","tags":["v1","v2"]}}"#);
                assert_eq!(reply(&good).unwrap(), ["v1", "v2"]);
                let wrong = if repository == "base" {
                    "library/base"
                } else {
                    "base"
                };
                for invalid in [
                    r#"{"tags":["v1"]}"#,
                    r#"{"results":[{"name":"v1"}]}"#,
                    r#"{"name":"team/base","tags":[{"name":"v1"}]}"#,
                    &good.replace(repository, wrong),
                    &good.replace("\"tags\"", "\"results\""),
                ] {
                    assert_eq!(reply(invalid), Err(Denied::InvalidResponse));
                }
            }
        }
    }

    #[test]
    fn qualified_distribution_responses_require_the_exact_repository() {
        let package = "images.example.invalid/base";
        let url = query_free_https("https://images.example.invalid/v2/base/tags/list").unwrap();
        let parse = |body: &[u8]| parse_metadata(&url, "docker", package, body, "fixture");
        assert_eq!(
            parse(br#"{"name":"base","tags":["1.3","v1.3","1.3"]}200"#).unwrap(),
            ["v1.3", "1.3"]
        );
        let empty = parse(br#"{"name":"base","tags":null}200"#).unwrap();
        assert!(empty.is_empty());
        for body in [
            r#"["base",["1.0"]]200"#,
            r#"{"name":"library/base","tags":["1.0"]}200"#,
            r#"{"name":"other","name":"base","tags":["1.0"]}200"#,
            r#"{"tags":["1.0"]}200"#,
            r#"{"name":"base","tags":["fixture"]}200"#,
            r#"{"name":"base","tags":["1.0"],"results":[]}200"#,
            r#"{"name":"base","tags":["1.0"]}401"#,
        ] {
            assert_eq!(parse(body.as_bytes()), Err(Denied::InvalidResponse));
        }
        let custom = query_free_https("https://mirror.example.invalid/feed").unwrap();
        let bare = br#"{"name":"base","tags":["1.0"]}200"#;
        assert_eq!(
            parse_metadata(&custom, "docker", package, bare, "fixture"),
            Err(Denied::InvalidResponse)
        );
    }

    #[test]
    fn hub_tags_require_matching_origin_namespace_and_a_complete_page() {
        let hub = "https://hub.docker.com/v2/repositories/library/base/tags/";
        let url = query_free_https(hub).unwrap();
        let page = br#"{"count":2,"next":null,"previous":null,
            "results":[{"name":"1.3","images":[]},{"name":"v1.3"}]}200"#;
        for package in [
            "base",
            "library/base",
            "docker.io/base",
            "docker.io/library/base",
        ] {
            let tags = parse_metadata(&url, "docker", package, page, "fixture").unwrap();
            assert_eq!(tags, ["1.3", "v1.3"]);
        }
        for package in [
            "team/base",
            "library/other",
            "images.example.invalid/library/base",
        ] {
            assert_eq!(
                parse_metadata(&url, "docker", package, page, "fixture"),
                Err(Denied::InvalidEndpoint)
            );
        }
        for endpoint in [
            "https://hub.docker.com.invalid/v2/repositories/library/base/tags",
            "https://hub.docker.com:5443/v2/repositories/library/base/tags",
            "https://hub.docker.com/v2/repositories/library/base/tags/latest",
            "https://hub.docker.com/v2/namespaces/team/repositories/base/tags",
        ] {
            let wrong = query_free_https(endpoint).unwrap();
            assert_eq!(
                parse_metadata(&wrong, "docker", "base", page, "fixture"),
                Err(Denied::InvalidEndpoint)
            );
        }
        for body in [
            r#"{"name":"base","tags":["1.3"]}200"#,
            r#"[1,null,null,[{"name":"1.3"}]]200"#,
            r#"{"results":[["1.3"]]}200"#,
            r#"{"results":[{"name":"wrong","n\u0061me":"1.3"}]}200"#,
            r#"{"count":2,"results":[{"name":"1.3"}]}200"#,
            r#"{"results":[],"next":"another-page"}200"#,
            r#"{"results":[],"previous":"another-page"}200"#,
            r#"{"results":[{"name":"fixture"}]}200"#,
        ] {
            assert_eq!(
                parse_metadata(&url, "docker", "base", body.as_bytes(), "fixture"),
                Err(Denied::InvalidResponse)
            );
        }
        let endpoint = "https://registry-1.docker.io/v2/library/base/tags/list";
        let dist = query_free_https(endpoint).unwrap();
        let response = br#"{"name":"library/base","tags":["1.3"]}200"#;
        assert_eq!(
            parse_metadata(&dist, "docker", "base", response, "fixture").unwrap(),
            ["1.3"]
        );
    }

    #[test]
    fn mixed_hub_and_private_images_cannot_trade_grant_origins() {
        let public = "docker.io/team/base";
        let private = "images.example.invalid/team/base";
        let hub = "https://hub.docker.com/v2/namespaces/team/repositories/base/tags";
        let registry = "https://images.example.invalid/v2/team/base/tags/list";
        let mut job = job();
        job.manager = "dockerfile".into();
        job.updates.push(job.updates[0].clone());
        for (update, package) in job.updates.iter_mut().zip([public, private]) {
            update.dep.manager = "dockerfile".into();
            update.dep.datasource = "docker".into();
            update.dep.file = "web/Dockerfile".into();
            update.dep.name = package.into();
        }
        let binding = |package, endpoint| scoped::Binding {
            grant: RegistryGrant {
                manager: "dockerfile",
                datasource: "docker",
                package,
                endpoint,
                ..grant()
            },
            handle: package,
        };
        let valid = vec![binding(public, hub), binding(private, registry)];
        assert!(scoped::preflight("owner/repo", &job, valid).is_ok());
        for invalid in [
            vec![binding(public, hub), binding(private, hub)],
            vec![binding(public, registry), binding(private, registry)],
        ] {
            assert!(matches!(
                scoped::preflight("owner/repo", &job, invalid),
                Err(Denied::InvalidEndpoint)
            ));
        }
    }

    #[test]
    fn response_status_and_reflection_are_checked() {
        let page = br#"{"tags":["1.2.3"]}200"#;
        let url = query_free_https(grant().endpoint).unwrap();
        assert_eq!(
            parse_metadata(&url, "docker", "demo", page, "fixture").unwrap(),
            ["1.2.3"]
        );
        for body in [
            r#"{"tags":["1.2.3"]}302"#,
            r#"{"tags":["fixture"]}200"#,
            "invalid200",
        ] {
            assert_eq!(
                parse_metadata(&url, "docker", "demo", body.as_bytes(), "fixture"),
                Err(Denied::InvalidResponse)
            );
        }
    }
}

#[cfg(test)]
mod tls_tests {
    #[cfg(target_os = "linux")]
    mod dispatch_probe;
    use super::*;
    use std::io::BufRead;

    struct Server {
        dir: tempfile::TempDir,
        port: u16,
        process: std::process::Child,
    }
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }

    fn local_registry() -> Server {
        let dir = tempfile::tempdir().unwrap();
        let generated = Command::new("/usr/bin/openssl")
            .env_clear()
            .current_dir(dir.path())
            .args([
                "req",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:prime256v1",
                "-x509",
                "-nodes",
                "-keyout",
                "key.pem",
                "-out",
                "cert.pem",
                "-days",
                "1",
                "-subj",
                "/CN=localhost",
                "-addext",
                "subjectAltName=IP:127.0.0.1",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(generated.success());
        let server = r#"
import http.server, ssl, signal
signal.alarm(15)
class Registry(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        expected = None if self.path == '/public' else ['Bearer fixture']
        if self.path.startswith('/scoped/'):
            expected = ['Bearer synthetic-' + self.path.split('/')[-1]]
        if self.path == '/scoped/shared':
            expected = ['Bearer synthetic-' + next(self.server.managers)]
        if self.headers.get_all('Authorization') != expected:
            self.send_error(403)
            return
        if self.path == '/redirect':
            self.send_response(302)
            self.send_header('Location', '/metadata')
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        if self.path == '/held':
            import pathlib, time
            pathlib.Path('admitted').touch()
            while not pathlib.Path('resume').exists():
                time.sleep(0.01)
        if self.path == '/cancelled':
            self.server.unexpected = True
        if getattr(self.server, 'unexpected', False):
            self.send_error(403)
            return
        body = b'{"name":"demo","versions":{"1.2.3":{}},"ignored":"fixture"}'
        if self.path == '/scoped/shared':
            body = b'{"name":"demo","versions":{"1.2.3":{}},"ignored":"synthetic-npm synthetic-bun"}'
        if self.path == '/scoped/job-npm':
            body = b'{"name":"demo","versions":{"1.1.0":{}},"ignored":"synthetic-job-npm"}'
        if self.path == '/scoped/job-cargo':
            body = b'{"crate":{"id":"demo"},"versions":[{"crate":"demo","num":"1.1.0","yanked":false}],"ignored":"synthetic-job-cargo"}'
        if self.path.startswith('/scoped/job-rake-'):
            import json
            body = json.dumps([{"number":self.path[len('/scoped/job-rake-'):],"ignored":"synthetic-job-rake"}]).encode()
        if self.path == '/scoped/team-npm':
            body = b'{"name":"demo","versions":{"1.2.3":{}},"ignored":"synthetic-team-npm"}'
        if self.path == '/scoped/team-bundler':
            body = b'[{"number":"2.0.0","ignored":"synthetic-team-bundler"}]'
        if self.path == '/scoped/dockerfile':
            body = b'{"name":"demo","tags":["1.2.3"],"ignored":"synthetic-dockerfile"}'
        if self.path == '/scoped/bundler':
            body = b'[{"number":"1.2.3","ignored":"synthetic-bundler"}]'
        self.send_response(200)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *args):
        pass
with http.server.HTTPServer(('127.0.0.1', 0), Registry) as httpd:
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain('cert.pem', 'key.pem')
    httpd.socket = context.wrap_socket(httpd.socket, server_side=True)
    httpd.managers = iter(('npm', 'bun'))
    print(httpd.server_port, flush=True)
    for _ in range(3):
        httpd.handle_request()
"#;
        let mut process = Command::new("/usr/bin/python3")
            .env_clear()
            .current_dir(dir.path())
            .args(["-I", "-c", server])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut port = String::new();
        std::io::BufReader::new(process.stdout.take().unwrap())
            .read_line(&mut port)
            .unwrap();
        let port: u16 = port.trim().parse().unwrap();
        Server { dir, port, process }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires loopback networking, system curl, openssl and python3"]
    fn loopback_metadata_auth_and_redirect_denial_pinned_supervisor() {
        use crate::sandbox::Cancellation;
        use scoped::local::{PrivateFiles, Source};
        use serde_json::json;
        use sha2::{Digest, Sha256};
        use std::{
            fs::{self, File, OpenOptions},
            os::unix::fs::{OpenOptionsExt, PermissionsExt},
            time::{SystemTime, UNIX_EPOCH},
        };

        let server = local_registry();
        let root = tempfile::tempdir().unwrap();
        let directory = |name: &str| {
            let path = root.path().join(name);
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            path
        };
        let state = directory("state");
        let secrets = directory("tokens");
        let write = |path: std::path::PathBuf, bytes: &[u8]| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
                .unwrap()
                .write_all(bytes)
                .unwrap();
        };
        write(secrets.join("left"), b"synthetic-team-npm");
        write(secrets.join("right"), b"synthetic-team-bundler");
        let mut store = PrivateFiles::open(&secrets).unwrap();
        let mut group = Group {
            name: "demo".into(),
            updates: gateway_tests::job().updates,
        };
        let mut ruby = group.updates[0].clone();
        ruby.dep.manager = "bundler".into();
        ruby.dep.datasource = "rubygems".into();
        ruby.dep.file = "web/Gemfile".into();
        group.updates.push(ruby);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let rev = "a".repeat(40);
        let mut policy = json!({
            "schema":1,"issued_at":now,"expires_at":now+60,"repository":"owner/repo","revision":rev,
            "routes":[
                {"workspace":"web","manager":"npm","datasource":"npm","package":"demo",
                 "endpoint":format!("https://127.0.0.1:{}/scoped/team-npm",server.port),
                 "handle":"left"},
                {"workspace":"web","manager":"bundler","datasource":"rubygems","package":"demo",
                 "endpoint":format!("https://127.0.0.1:{}/scoped/team-bundler",server.port),
                 "handle":"right"}
            ]
        });
        let bytes = serde_json::to_vec(&policy).unwrap();
        let pin = Sha256::digest(&bytes).into();
        let path = root.path().join("policy");
        write(path.clone(), &bytes);

        // A substituted mapping must never reach the secret store or consume the pin.
        policy["routes"][0]["handle"] = json!("right");
        policy["routes"][1]["handle"] = json!("left");
        let other = root.path().join("swapped");
        write(other.clone(), &serde_json::to_vec(&policy).unwrap());
        assert!(Source::load(File::open(other).unwrap(), pin, &state).is_err());
        let mut source = Source::load(File::open(path).unwrap(), pin, &state).unwrap();
        source.test_ca = Some(server.dir.path().join("cert.pem"));
        let result = source.collect(
            "owner/repo",
            &rev,
            &group,
            &mut store,
            &Cancellation::default(),
        );
        let output = serde_json::to_value(result.unwrap()).unwrap();
        assert!(
            output
                == json!([
                    {"manager":"bundler","workspace":"web","packages":[{"datasource":"rubygems","package":"demo","versions":["2.0.0"]}]},
                    {"manager":"npm","workspace":"web","packages":[{"datasource":"npm","package":"demo","versions":["1.2.3"]}]}
                ]),
            "unexpected supervisor metadata"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires loopback networking, system curl, openssl and python3"]
    fn loopback_metadata_auth_and_redirect_denial_in_flight_revocation_and_ttl() {
        use std::{net::Shutdown, os::unix::net::UnixStream, thread};

        for revoke in [true, false] {
            let server = local_registry();
            let endpoint = format!("https://127.0.0.1:{}/held", server.port);
            let expires = Instant::now() + Duration::from_secs(if revoke { 10 } else { 5 });
            let grant = RegistryGrant {
                endpoint: &endpoint,
                expires,
                ..gateway_tests::grant()
            };
            let mut gateway = RegistryGateway::issue(
                "owner/repo",
                &gateway_tests::job(),
                grant,
                Zeroizing::new("fixture".into()),
            )
            .unwrap();
            gateway.proxy.transport.test_ca = Some(server.dir.path().join("cert.pem"));
            let (broker, worker, lease) = channel::bind(gateway).unwrap();
            // Inspect raw bytes so a truncated JSON response also fails.
            let mut reader = UnixStream::from(worker.into_fd());
            reader
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            reader.write_all(b"RENOVO/1 RELEASES\n").unwrap();
            reader.shutdown(Shutdown::Write).unwrap();
            let task = thread::spawn(move || broker.serve());
            let admitted = server.dir.path().join("admitted");
            while !admitted.exists() {
                assert!(
                    !task.is_finished() && Instant::now() < expires,
                    "registry did not accept the request"
                );
                thread::sleep(Duration::from_millis(10));
            }
            assert!(!task.is_finished(), "expected an in-flight request");
            if revoke {
                lease.revoke().unwrap();
            } else {
                thread::sleep(expires.saturating_duration_since(Instant::now()));
            }
            std::fs::write(server.dir.path().join("resume"), b"").unwrap();
            assert!(task.join().unwrap().is_err());
            let mut byte = [0];
            assert_eq!(reader.read(&mut byte).unwrap(), 0);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires loopback networking, system curl, openssl and python3"]
    fn loopback_metadata_auth_and_redirect_denial_child_channel() {
        let server = local_registry();
        for (path, cancel) in [("cancelled", true), ("private", false)] {
            let endpoint = format!("https://127.0.0.1:{}/{path}", server.port);
            let grant = RegistryGrant {
                endpoint: &endpoint,
                ..gateway_tests::grant()
            };
            let mut gateway = RegistryGateway::issue(
                "owner/repo",
                &gateway_tests::job(),
                grant,
                Zeroizing::new("fixture".into()),
            )
            .unwrap();
            gateway.proxy.transport.test_ca = Some(server.dir.path().join("cert.pem"));
            channel::exercise_child(gateway, cancel);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires loopback networking, system curl, openssl and python3"]
    fn loopback_metadata_auth_and_redirect_denial_lazy_scope() {
        use scoped::{Binding, preflight};

        let server = local_registry();
        let mut reads = Vec::new();
        for (manager, datasource, file) in [
            ("npm", "npm", "web/package.json"),
            ("dockerfile", "docker", "web/Dockerfile"),
            ("bundler", "rubygems", "web/Gemfile"),
        ] {
            // Give each job the same repository, workspace and two names.
            // Only one of the handles will be needed by this worker.
            let mut job = gateway_tests::job();
            job.manager = manager.into();
            let dep = &mut job.updates[0].dep;
            dep.manager = manager.into();
            dep.datasource = datasource.into();
            dep.file = file.into();
            let mut other = job.updates[0].clone();
            other.dep.name = "unused".into();
            job.updates.push(other);
            let endpoint = format!("https://127.0.0.1:{}/scoped/{manager}", server.port);
            let unused = format!("https://127.0.0.1:{}/cancelled", server.port);
            let bindings = vec![
                Binding {
                    grant: RegistryGrant {
                        manager,
                        datasource,
                        package: "unused",
                        endpoint: &unused,
                        ..gateway_tests::grant()
                    },
                    handle: "unused",
                },
                Binding {
                    grant: RegistryGrant {
                        manager,
                        datasource,
                        endpoint: &endpoint,
                        ..gateway_tests::grant()
                    },
                    handle: manager,
                },
            ];
            let mut approved = preflight("owner/repo", &job, bindings).unwrap();
            let ca = server.dir.path().join("cert.pem");
            let selected = approved.pop().unwrap();
            channel::exercise_scoped(
                approved.pop().unwrap(),
                ca.clone(),
                |_, _| panic!("cancelled route resolved a credential"),
                true,
            );
            channel::exercise_scoped(
                selected,
                ca,
                |handle, grant| {
                    assert_eq!(grant.manager, manager);
                    assert_eq!(handle, manager);
                    reads.push(handle);
                    Ok(Zeroizing::new(format!("synthetic-{handle}")))
                },
                false,
            );
        }
        assert_eq!(reads, ["npm", "dockerfile", "bundler"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "requires loopback networking, system curl, openssl and python3"]
    fn loopback_metadata_auth_and_redirect_denial_shared_registry_files() {
        use scoped::local::{PrivateFiles, SecretStore};
        use serde_json::json;
        use std::fs;
        use std::net::Shutdown;
        use std::os::unix::{fs::PermissionsExt, net::UnixStream};

        let server = local_registry();
        let endpoint = format!("https://127.0.0.1:{}/scoped/shared", server.port);
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        for manager in ["npm", "bun"] {
            let header = json!({
                "schema":1, "handle":manager, "manager":manager, "datasource":"npm",
                "repository":"owner/repo", "workspace":"web", "package":"demo",
                "endpoint":endpoint
            });
            let file = root.path().join(manager);
            fs::write(&file, format!("{header}\nsynthetic-{manager}")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let mut store = PrivateFiles::open_scoped(root.path()).unwrap();
        // The two grants differ only in manager. Both handles name real
        // files and the registry expects the two tokens in request order.
        for (manager, sibling) in [("npm", "bun"), ("bun", "npm")] {
            let mut job = gateway_tests::job();
            job.manager = manager.into();
            job.updates[0].dep.manager = manager.into();
            let route = |handle| {
                let binding = scoped::Binding {
                    grant: RegistryGrant {
                        manager,
                        endpoint: &endpoint,
                        ..gateway_tests::grant()
                    },
                    handle,
                };
                scoped::preflight("owner/repo", &job, vec![binding])
                    .unwrap()
                    .pop()
                    .unwrap()
            };
            let (broker, worker, _lease) = channel::bind_scoped(route(sibling)).unwrap();
            let mut socket = UnixStream::from(worker.into_fd());
            socket.write_all(b"RENOVO/1 RELEASES\n").unwrap();
            socket.shutdown(Shutdown::Write).unwrap();
            let mut attempted = false;
            let result = broker.serve_scoped(|handle, grant| {
                attempted = true;
                let token = store.resolve_for(handle, grant);
                assert!(token.is_err());
                token
            });
            assert!(attempted);
            assert_eq!(result, Err(Denied::OutsideJob));
            assert_eq!(socket.read(&mut [0]).unwrap(), 0);

            if manager == "bun" {
                // The first request has already succeeded. Rotate only the
                // bearer bytes, keeping every Bun header field valid.
                let active = root.path().join(manager);
                let original = fs::read_to_string(&active).unwrap();
                let rotate = |contents: &str| {
                    let next = root.path().join("next");
                    fs::write(&next, contents).unwrap();
                    fs::set_permissions(&next, fs::Permissions::from_mode(0o600)).unwrap();
                    fs::rename(next, &active).unwrap();
                };
                rotate(&original.replace("synthetic-bun", "synthetic-npm"));
                let (broker, worker, _lease) = channel::bind_scoped(route(manager)).unwrap();
                let mut socket = UnixStream::from(worker.into_fd());
                socket.write_all(b"RENOVO/1 RELEASES\n").unwrap();
                socket.shutdown(Shutdown::Write).unwrap();
                let result = broker.serve_scoped(|handle, grant| {
                    let token = store.resolve_for(handle, grant);
                    assert!(matches!(token, Err(Denied::InvalidCredential)));
                    token
                });
                assert_eq!(result, Err(Denied::InvalidCredential));
                assert_eq!(socket.read(&mut [0]).unwrap(), 0);
                rotate(&original);
            }

            // The child sees only the projected versions. Neither the
            // credential nor ignored fields may cross the socket.
            channel::exercise_scoped(
                route(manager),
                server.dir.path().join("cert.pem"),
                |handle, grant| store.resolve_for(handle, grant),
                false,
            );
        }
    }

    #[test]
    #[ignore = "requires loopback networking, system curl, openssl and python3"]
    fn loopback_metadata_auth_and_redirect_denial() {
        let server = local_registry();
        let port = server.port;
        let transport = CurlTransport {
            test_ca: None,
            datasource: "npm".to_owned(),
            package: "demo".to_owned(),
            expires: Instant::now() + Duration::from_secs(15),
            result: None,
        };
        let fetch = |path| {
            let url = Url::parse(&format!("https://127.0.0.1:{port}/{path}")).unwrap();
            let mut cmd = curl_command(&url, Duration::from_secs(4));
            cmd.arg("--cacert").arg(server.dir.path().join("cert.pem"));
            transport.transfer(&url, cmd, (path != "public").then_some("fixture"))
        };
        let metadata = fetch("metadata");
        let public = fetch("public");
        let redirect = fetch("redirect");
        assert_eq!(metadata.unwrap(), ["1.2.3"]);
        assert_eq!(public.unwrap(), ["1.2.3"]);
        assert_eq!(redirect, Err(Denied::InvalidResponse));
    }
}
