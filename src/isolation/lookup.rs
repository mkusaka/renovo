//! One metadata request per supervisor invocation. No worker controls the grant.
//! Accept a private pipe only. Never log, serialize or persist its input.
use super::{CurlTransport, Denied, bearer_endpoint, scoped_bearer};
use crate::unique_json::object;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::time::{Duration, Instant};
use url::Url;
use zeroize::Zeroizing;

const LIMIT: usize = 64 * 1024;

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Scope<'a> {
    repository: &'a str,
    workspace: &'a str,
    manager: &'a str,
    datasource: &'a str,
    package: &'a str,
}

enum Mode {
    Public,
    Bearer,
}

impl<'de> Deserialize<'de> for Mode {
    fn deserialize<D: serde::Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        // Require a string. A derived enum also accepts {"bearer":null}.
        match <&str>::deserialize(reader)? {
            "public" => Ok(Self::Public),
            "bearer" => Ok(Self::Bearer),
            _ => Err(serde::de::Error::custom("invalid route mode")),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant<'a> {
    #[serde(borrow, deserialize_with = "object")]
    scope: Scope<'a>,
    endpoint: &'a str,
    ttl_seconds: u8,
    mode: Mode,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    #[serde(borrow, deserialize_with = "object")]
    job: Scope<'a>,
    #[serde(borrow, deserialize_with = "object")]
    grant: Grant<'a>,
    #[serde(borrow)]
    bearer: Option<&'a str>,
}

// Emit a closed match and the exact same audit list. Duplicate pairs are
// unreachable patterns and fail compilation. Fixture changes cannot grant
// new access without an explicit policy change.
macro_rules! allow_pairs {
    ($(($manager:literal, $source:literal)),+ $(,)?) => {
        /// Built-in metadata routes, independent of any repository configuration.
        pub const PAIRS: &[(&str, &str)] = &[$(($manager, $source)),+];

        #[deny(unreachable_patterns)]
        pub(super) fn supported(manager: &str, source: &str) -> bool {
            matches!((manager, source), $(($manager, $source))|+)
        }
    };
}

// Generated from the provider matrix and documented secondary routes.
// tests/lookup_matrix.rs derives the expected set independently.
allow_pairs! {
    ("ansible", "docker"),
    ("ansible-galaxy", "galaxy"),
    ("ansible-galaxy", "galaxy-collection"),
    ("ant", "maven"),
    ("apm", "github-tags"),
    ("argocd", "helm"),
    ("asdf", "github-releases"),
    ("asdf", "golang-version"),
    ("asdf", "node-version"),
    ("asdf", "npm"),
    ("asdf", "python-version"),
    ("asdf", "ruby-version"),
    ("asdf", "rust"),
    ("azure-pipelines", "docker"),
    ("batect", "docker"),
    ("bazel", "github-tags"),
    ("bazel-module", "bazel"),
    ("bazelisk", "github-releases"),
    ("bazelversion", "github-releases"),
    ("bicep", "docker"),
    ("bitbucket-pipelines", "docker"),
    ("bitrise", "bitrise"),
    ("buildkite", "github-tags"),
    ("buildpacks", "buildpacks-registry"),
    ("buildpacks", "docker"),
    ("bun", "npm"),
    ("bun-version", "npm"),
    ("bundler", "rubygems"),
    ("cake", "nuget"),
    ("cargo", "crate"),
    ("cdnurl", "npm"),
    ("circleci", "docker"),
    ("circleci", "orb"),
    ("cloudbuild", "docker"),
    ("cocoapods", "pod"),
    ("composer", "packagist"),
    ("conan", "conan"),
    ("cpanfile", "cpan"),
    ("crossplane", "docker"),
    ("crow", "docker"),
    ("deno", "jsr"),
    ("deno", "npm"),
    ("deps-edn", "clojure"),
    ("devbox", "devbox"),
    ("devcontainer", "docker"),
    ("docker-compose", "docker"),
    ("dockerfile", "docker"),
    ("dotnet-sdk", "dotnet-version"),
    ("dotnet-tools", "nuget"),
    ("droneci", "docker"),
    ("elm", "elm-package"),
    ("elm", "github-tags"),
    ("fleet", "helm"),
    ("flux", "helm"),
    ("fvm", "flutter-version"),
    ("gemspec", "rubygems"),
    ("github-actions", "docker"),
    ("github-actions", "github-runners"),
    ("github-actions", "github-tags"),
    ("gitlabci", "docker"),
    ("gitlabci-include", "gitlab-tags"),
    ("glasskube", "glasskube-packages"),
    ("gleam", "hex"),
    ("go-version", "golang-version"),
    ("gomod", "go"),
    ("gomod", "golang-version"),
    ("gradle", "maven"),
    ("gradle-wrapper", "gradle-version"),
    ("haskell-cabal", "hackage"),
    ("helm-requirements", "helm"),
    ("helm-values", "docker"),
    ("helmfile", "helm"),
    ("helmsman", "helm"),
    ("helmv3", "helm"),
    ("homeassistant-manifest", "pypi"),
    ("html", "npm"),
    ("jenkins", "jenkins-plugins"),
    ("jsonnet-bundler", "github-tags"),
    ("julia", "julia"),
    ("julia", "julia-general-metadata"),
    ("kotlin-script", "maven"),
    ("kubernetes", "docker"),
    ("kustomize", "docker"),
    ("leiningen", "clojure"),
    ("maven", "maven"),
    ("maven-wrapper", "maven"),
    ("meteor", "npm"),
    ("mint", "github-tags"),
    ("mise", "github-releases"),
    ("mise", "golang-version"),
    ("mise", "node-version"),
    ("mise", "npm"),
    ("mise", "python-version"),
    ("mise", "ruby-version"),
    ("mise", "rust"),
    ("mix", "hex"),
    ("nix", "github-tags"),
    ("nodenv", "node-version"),
    ("npm", "npm"),
    ("nuget", "nuget"),
    ("nvm", "node-version"),
    ("ocb", "go"),
    ("opentofu-version", "github-releases"),
    ("osgi", "maven"),
    ("paket", "nuget"),
    ("pep621", "pypi"),
    ("pep723", "pypi"),
    ("pip-compile", "pypi"),
    ("pip_requirements", "pypi"),
    ("pip_setup", "pypi"),
    ("pipenv", "pypi"),
    ("pixi", "conda"),
    ("poetry", "pypi"),
    ("pre-commit", "github-tags"),
    ("proto", "github-releases"),
    ("proto", "golang-version"),
    ("proto", "node-version"),
    ("proto", "npm"),
    ("proto", "python-version"),
    ("proto", "ruby-version"),
    ("proto", "rust"),
    ("pub", "dart"),
    ("puppet", "puppet-forge"),
    ("pyenv", "python-version"),
    ("quadlet", "docker"),
    ("rebar", "hex"),
    ("renovate-config", "github-tags"),
    ("ruby-version", "ruby-version"),
    ("runtime-version", "python-version"),
    ("rust-toolchain", "rust"),
    ("sbt", "maven"),
    ("sbt-version", "maven"),
    ("scalafmt", "github-releases"),
    ("setup-cfg", "pypi"),
    ("smithy", "maven"),
    ("sveltos", "helm"),
    ("swift", "github-tags"),
    ("tekton", "docker"),
    ("terraform", "terraform-module"),
    ("terraform", "terraform-provider"),
    ("terraform-version", "github-releases"),
    ("terragrunt", "github-tags"),
    ("terragrunt-version", "github-releases"),
    ("tflint-plugin", "github-releases"),
    ("travis", "node-version"),
    ("typst", "typst"),
    ("unity3d", "unity3d"),
    ("velaci", "docker"),
    ("vendir", "docker"),
    ("woodpecker", "docker"),
    ("xcodegen", "github-tags"),
}

/// Check the full request envelope without opening a transport or issuing a
/// credential. A successful check cannot be reused to authorize a later read.
pub fn check(input: impl Read) -> Result<(), Denied> {
    execute(input, |_, _, _| Ok(Vec::new())).map(drop)
}

/// Validate a single proposed route before a credential is provisioned.
/// Neither mode accepts a bearer field here, including an explicit null.
/// This is not a grant and cannot be used to authorize a later operation.
pub fn check_route(input: impl Read) -> Result<(), Denied> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Route<'a> {
        #[serde(borrow, deserialize_with = "object")]
        job: Scope<'a>,
        #[serde(borrow, deserialize_with = "object")]
        grant: Grant<'a>,
    }

    let start = Instant::now();
    let bytes = read_envelope(input)?;
    let Route { job, grant } =
        crate::unique_json::from_object(&bytes).map_err(|_| Denied::OutsideJob)?;
    approved_route(&job, &grant)?;
    deadline(start, &grant).map(drop)
}

/// The supervisor must authenticate both the caller and the source of the grant.
/// Scope equality does not authenticate untrusted input. A successful response
/// is a single page keyed by datasource and package for the offline planner.
pub fn run(input: impl Read) -> Result<BTreeMap<String, Vec<String>>, Denied> {
    execute(input, |transport, url, bearer| transport.fetch(url, bearer))
}

/// The broker starts the lease before reading any part of a supervisor
/// frame. A slow writer must not renew the maximum lease with each byte.
#[cfg(unix)]
fn read_grant(
    mut owner: &std::os::unix::net::UnixStream,
    mut bytes: &mut [u8],
    deadline: Instant,
) -> Result<(), Denied> {
    use std::io::ErrorKind;
    while !bytes.is_empty() {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(Denied::Expired)?;
        owner
            .set_read_timeout(Some(left))
            .map_err(|_| Denied::Transport)?;
        match owner.read(bytes) {
            Ok(0) => return Err(Denied::OutsideJob),
            Ok(n) => bytes = &mut bytes[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                return Err(Denied::Expired);
            }
            Err(_) => return Err(Denied::Transport),
        }
    }
    Ok(())
}

/// Serve either a standalone EOF-terminated JSON grant or an internal
/// length-prefixed grant. Only an unnamed full-duplex socket may carry
/// the latter. A framed grant keeps stdin open as a supervisor lease.
#[cfg(unix)]
pub fn serve_cli_channel(
    input: impl Read + std::os::fd::AsFd,
    peer: std::os::unix::net::UnixStream,
    public: bool,
) -> Result<(), Denied> {
    use std::os::unix::{fs::FileTypeExt, net::UnixStream};
    #[cfg(target_os = "linux")]
    if !public {
        super::paired::require_private_process()?;
    }
    let standalone = |source: &mut dyn Read, socket| {
        if public {
            serve_public_channel(source, socket)
        } else {
            serve_channel(source, socket)
        }
    };
    validate_peer(&peer)?;
    let source = std::fs::File::from(
        input
            .as_fd()
            .try_clone_to_owned()
            .map_err(|_| Denied::Transport)?,
    );
    if !source
        .metadata()
        .map_err(|_| Denied::Transport)?
        .file_type()
        .is_socket()
    {
        let mut input = input;
        return standalone(&mut input, peer);
    }
    let owner = UnixStream::from(std::os::fd::OwnedFd::from(source));
    if validate_peer(&owner).is_err() {
        if !public {
            return Err(Denied::OutsideJob);
        }
        let mut input = input;
        return standalone(&mut input, peer);
    }
    // Use the socket directly. Buffered stdin could prefetch extra bytes
    // and conceal trailing data from the liveness check.
    let start = Instant::now();
    let deadline = start + Duration::from_secs(30);
    let mut marker = [0; 1];
    read_grant(&owner, &mut marker, deadline)?;
    if marker[0] != 0 {
        // Never downgrade a private lease to an EOF-terminated request.
        if !public {
            return Err(Denied::OutsideJob);
        }
        return standalone(&mut marker.as_slice().chain(owner), peer);
    }
    let mut length = [0; 4];
    read_grant(&owner, &mut length, deadline)?;
    let length = u32::from_be_bytes(length) as usize;
    if !(1..=LIMIT).contains(&length) {
        return Err(Denied::OutsideJob);
    }
    let mut bytes = Zeroizing::new(vec![0u8; length]);
    read_grant(&owner, &mut bytes, deadline)?;
    owner.set_nonblocking(true).map_err(|_| Denied::Transport)?;
    with_grant(&bytes, start, |transport, url, bearer| {
        super::channel::serve(peer, transport.expires, || {
            if public && bearer.is_some() {
                return Err(Denied::InvalidCredential);
            }
            let body = super::paired::download(
                transport.command(url)?,
                bearer,
                &owner,
                transport.expires,
            )?;
            let versions = if public && transport.datasource == "npm" {
                npm_plan_response(&transport.package, &body)?
            } else {
                transport.response(url, &body, bearer)?
            };
            super::paired::connected(&owner, transport.expires)?;
            Ok(versions)
        })
    })
}

/// The supervisor attaches a dedicated unnamed Unix socket to this
/// process. Only this process receives the private grant on a separate pipe.
#[cfg(unix)]
pub fn serve_channel(input: impl Read, peer: std::os::unix::net::UnixStream) -> Result<(), Denied> {
    serve_with(input, peer, |transport, url, bearer| {
        transport.fetch(url, bearer)
    })
}

/// A separate command prevents a public plan from using raw inspection semantics.
#[cfg(unix)]
pub fn serve_public_channel(
    input: impl Read,
    peer: std::os::unix::net::UnixStream,
) -> Result<(), Denied> {
    serve_with(input, peer, public_fetch)
}

#[cfg(unix)]
fn serve_with(
    input: impl Read,
    peer: std::os::unix::net::UnixStream,
    fetch: impl FnOnce(&CurlTransport, &Url, Option<&str>) -> Result<Vec<String>, Denied>,
) -> Result<(), Denied> {
    validate_peer(&peer)?;
    execute(input, |transport, url, bearer| {
        super::channel::serve(peer, transport.expires, || fetch(transport, url, bearer))?;
        Ok(Vec::new())
    })
    .map(drop)
}

#[cfg(unix)]
fn validate_peer(peer: &std::os::unix::net::UnixStream) -> Result<(), Denied> {
    if !peer.local_addr().is_ok_and(|a| a.is_unnamed())
        || !peer.peer_addr().is_ok_and(|a| a.is_unnamed())
    {
        return Err(Denied::OutsideJob);
    }
    Ok(())
}

/// Restrict the automatic plan path to a credential-free read. The private
/// supervisor lookup API keeps its raw release inspection semantics.
pub(super) fn public_plan(input: impl Read) -> Result<BTreeMap<String, Vec<String>>, Denied> {
    execute(input, public_fetch)
}

fn public_fetch(
    transport: &CurlTransport,
    url: &Url,
    bearer: Option<&str>,
) -> Result<Vec<String>, Denied> {
    if bearer.is_some() {
        return Err(Denied::InvalidCredential);
    }
    if transport.datasource != "npm" {
        return transport.fetch(url, None);
    }
    let data = transport.download(transport.command(url)?, None)?;
    npm_plan_response(&transport.package, &data)
}

fn npm_plan_response(package: &str, data: &[u8]) -> Result<Vec<String>, Denied> {
    let body = data.strip_suffix(b"200").ok_or(Denied::InvalidResponse)?;
    crate::registry::public_npm(package, body).map_err(|_| Denied::InvalidResponse)
}

fn read_envelope(mut input: impl Read) -> Result<Zeroizing<Vec<u8>>, Denied> {
    // Preallocate the complete bound to avoid leaving old buffers after growth.
    let mut bytes = Zeroizing::new(vec![0_u8; LIMIT + 1]);
    let mut len = 0;
    loop {
        match input.read(&mut bytes[len..]) {
            Ok(0) => break,
            Ok(n) => len += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Denied::Transport),
        }
        if len > LIMIT {
            return Err(Denied::OutsideJob);
        }
    }
    bytes.truncate(len);
    Ok(bytes)
}

fn execute(
    input: impl Read,
    fetch: impl FnOnce(&CurlTransport, &Url, Option<&str>) -> Result<Vec<String>, Denied>,
) -> Result<BTreeMap<String, Vec<String>>, Denied> {
    let start = Instant::now();
    let bytes = read_envelope(input)?;
    with_grant(&bytes, start, |transport, url, bearer| {
        let releases = fetch(transport, url, bearer)?;
        let key = format!("{}:{}", transport.datasource, transport.package);
        Ok(BTreeMap::from([(key, releases)]))
    })
}

fn approved_route(job: &Scope<'_>, grant: &Grant<'_>) -> Result<Url, Denied> {
    if job != &grant.scope
        || !super::scope_path(job.repository)
        || (job.workspace != "." && !super::scope_path(job.workspace))
        || !supported(job.manager, job.datasource)
        || (job.manager == "elm"
            && job.datasource == "github-tags"
            && job.package != "elm/compiler")
        || job.package.trim().is_empty()
        || job.package.chars().any(char::is_control)
        || !(1..=30).contains(&grant.ttl_seconds)
    {
        return Err(Denied::OutsideJob);
    }
    match grant.mode {
        Mode::Public => {
            let url = super::canonical_https(grant.endpoint)?;
            super::metadata_route(job.datasource, job.package, &url)?;
            Ok(url)
        }
        Mode::Bearer => bearer_endpoint(job.datasource, job.package, grant.endpoint),
    }
}

fn deadline(start: Instant, grant: &Grant<'_>) -> Result<Instant, Denied> {
    let expires = start + Duration::from_secs(grant.ttl_seconds.into());
    if Instant::now() >= expires {
        return Err(Denied::Expired);
    }
    Ok(expires)
}

fn with_grant<T>(
    bytes: &[u8],
    start: Instant,
    fetch: impl FnOnce(&CurlTransport, &Url, Option<&str>) -> Result<T, Denied>,
) -> Result<T, Denied> {
    let Request { job, grant, bearer } =
        crate::unique_json::from_object(bytes).map_err(|_| Denied::OutsideJob)?;
    let url = approved_route(&job, &grant)?;
    match (&grant.mode, bearer) {
        (Mode::Public, None) | (Mode::Bearer, Some(_)) => {}
        _ => return Err(Denied::InvalidCredential),
    }
    if bearer.is_some_and(|token| {
        !scoped_bearer(
            token,
            &[
                job.repository,
                job.workspace,
                job.manager,
                job.datasource,
                job.package,
                url.as_str(),
            ],
        )
    }) {
        return Err(Denied::InvalidCredential);
    }
    let expires = deadline(start, &grant)?;
    let transport = CurlTransport {
        #[cfg(test)]
        test_ca: None,
        datasource: job.datasource.to_owned(),
        package: job.package.to_owned(),
        expires,
        result: None,
    };
    fetch(&transport, &url, bearer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn request() -> Value {
        let scope = json!({"repository":"owner/repo", "workspace":"app", "manager":"npm", "datasource":"npm","package":"demo"});
        json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.example.invalid/demo","mode":"public","ttl_seconds":10}})
    }

    // Compare wire admission against both library entry points. The
    // synthetic resolver never returns a credential or starts a transfer.
    fn check_bearer_boundary(grant: &Grant<'_>, expected: bool) {
        use crate::isolation::{Job, ReadProxy, RegistryGateway, RegistryGrant, RegistryTransport};

        struct Offline;
        impl RegistryTransport for Offline {
            fn get(&mut self, _: &Url, _: &str) -> u16 {
                panic!("preflight must never perform a read");
            }
        }

        let scope = &grant.scope;
        let job = Job {
            manager: scope.manager.into(),
            workspace: scope.workspace.into(),
            updates: vec![crate::Update {
                dep: crate::Dependency {
                    current: "1.0.0".into(),
                    datasource: scope.datasource.into(),
                    file: "manifest".into(),
                    manager: scope.manager.into(),
                    name: scope.package.into(),
                },
                next: "1.2.0".into(),
            }],
        };
        let expires = Instant::now() + Duration::from_secs(30);
        let route = RegistryGrant {
            repository: scope.repository,
            workspace: scope.workspace,
            manager: scope.manager,
            datasource: scope.datasource,
            package: scope.package,
            endpoint: grant.endpoint,
            expires,
        };
        let mut calls = 0;
        let result = RegistryGateway::issue_with(scope.repository, &job, route, |approved| {
            assert_eq!(approved.repository, scope.repository);
            assert_eq!(approved.endpoint, grant.endpoint);
            calls += 1;
            Err(Denied::InvalidCredential)
        });
        assert_eq!(calls, usize::from(expected));
        let proxy = ReadProxy::issue(
            &job,
            scope.manager,
            scope.package,
            grant.endpoint,
            expires,
            Zeroizing::new("fixture-only".into()),
            Offline,
        );
        if expected {
            assert!(matches!(result, Err(Denied::InvalidCredential)));
            assert!(proxy.is_ok());
        } else {
            assert!(matches!(result, Err(Denied::InvalidEndpoint)));
            assert!(matches!(proxy, Err(Denied::InvalidEndpoint)));
        }
    }

    #[test]
    fn every_metadata_pair_respects_known_registry_ownership() {
        for (host, path, source, package) in [
            ("registry.npmjs.org", "/demo", "npm", "demo"),
            (
                "packages.unity.com",
                "/com.unity.xr.openxr",
                "unity3d",
                "com.unity.xr.openxr",
            ),
            ("npm.pkg.github.com", "/@org%2fdemo", "npm", "@org/demo"),
            ("packages.typst.org", "/preview/index.json", "typst", "demo"),
            ("go.dev", "/dl/?mode=json", "golang-version", "go"),
            (
                "julialang-s3.julialang.org",
                "/bin/versions.json",
                "julia",
                "julia",
            ),
            (
                "julialang2.s3.amazonaws.com",
                "/bin/versions.json",
                "julia",
                "julia",
            ),
            (
                "trunk.cocoapods.org",
                "/api/v1/pods/Widget",
                "pod",
                "Widget",
            ),
            (
                "circleci.com",
                "/api/v3/orb/packages?filter%5Bname%5D=example%2Forb",
                "orb",
                "example/orb",
            ),
            (
                "www.nixsearch.com",
                "/v2/pkg?name=nodejs",
                "devbox",
                "nodejs",
            ),
            (
                "registry.buildpacks.io",
                "/api/v1/buildpacks/example/pack",
                "buildpacks-registry",
                "example/pack",
            ),
            (
                "packages.dl.glasskube.dev",
                "/packages/widget/versions.yaml",
                "glasskube-packages",
                "widget",
            ),
            (
                "galaxy.ansible.com",
                "/api/v1/roles/?owner__username=org&name=role",
                "galaxy",
                "org.role",
            ),
            (
                "forgeapi.puppet.com",
                "/v3/modules/org-widget?exclude_fields=current_release",
                "puppet-forge",
                "org-widget",
            ),
            (
                "storage.googleapis.com",
                "/flutter_infra_release/releases/releases_linux.json",
                "flutter-version",
                "flutter",
            ),
            (
                "dotnetcli.blob.core.windows.net",
                "/dotnet/release-metadata/6.0/releases.json",
                "dotnet-version",
                "dotnet-sdk",
            ),
            ("charts.helm.sh", "/incubator/index.yaml", "helm", "jaeger"),
            (
                "package.elm-lang.org",
                "/packages/elm/demo/releases.json",
                "elm-package",
                "elm/demo",
            ),
            (
                "hackage.haskell.org",
                "/package/demo.json",
                "hackage",
                "demo",
            ),
            (
                "api.anaconda.org",
                "/package/conda-forge/demo",
                "conda",
                "demo",
            ),
            ("hex.pm", "/api/packages/demo", "hex", "demo"),
            ("clojars.org", "/api/artifacts/demo", "clojure", "demo"),
            (
                "clojars.org",
                "/api/artifacts/org.demo/lib",
                "clojure",
                "org.demo/lib",
            ),
            (
                "repo.clojars.org",
                "/org/demo/lib/maven-metadata.xml",
                "maven",
                "org.demo:lib",
            ),
            (
                "api.github.com",
                "/repos/python/cpython/tags",
                "python-version",
                "python",
            ),
            (
                "api.github.com",
                "/repos/ruby/ruby/tags",
                "ruby-version",
                "ruby",
            ),
            (
                "api.github.com",
                "/repos/rust-lang/rust/tags",
                "rust",
                "rust",
            ),
            (
                "services.gradle.org",
                "/versions/all",
                "gradle-version",
                "gradle",
            ),
            (
                "bcr.bazel.build",
                "/modules/demo/metadata.json",
                "bazel",
                "demo",
            ),
            ("jsr.io", "/@org/demo/meta.json", "jsr", "@org/demo"),
            ("pub.dev", "/api/packages/demo", "dart", "demo"),
            ("nodejs.org", "/dist/index.json", "node-version", "node"),
            (
                "nodejs.org",
                "/download/release/index.json",
                "node-version",
                "node",
            ),
            (
                "rubygems.org",
                "/api/v1/versions/demo.json",
                "rubygems",
                "demo",
            ),
            (
                "api.rubygems.org",
                "/api/v1/versions/demo.json",
                "rubygems",
                "demo",
            ),
            ("crates.io", "/api/v1/crates/demo", "crate", "demo"),
            ("pypi.org", "/pypi/demo/json", "pypi", "demo"),
            (
                "api.nuget.org",
                "/v3-flatcontainer/demo/index.json",
                "nuget",
                "demo",
            ),
            (
                "gitlab.com",
                "/api/v4/projects/Org%2FSub%2FRepo/repository/tags",
                "gitlab-tags",
                "Org/Sub/Repo",
            ),
            (
                "gitlab.com",
                "/api/v4/projects/1/packages/npm/@org%2Fdemo",
                "npm",
                "@org/demo",
            ),
            (
                "gitlab.com",
                "/api/v4/groups/2/-/packages/maven/org/demo/tool/maven-metadata.xml",
                "maven",
                "org.demo:tool",
            ),
            (
                "api.github.com",
                "/repos/org/tool/tags",
                "github-tags",
                "org/tool",
            ),
            (
                "api.github.com",
                "/repos/org/tool/releases",
                "github-releases",
                "org/tool",
            ),
            (
                "repo.maven.apache.org",
                "/maven2/org/example/demo/maven-metadata.xml",
                "maven",
                "org.example:demo",
            ),
            (
                "maven.pkg.github.com",
                "/publisher/Tools/org/example/demo/maven-metadata.xml",
                "maven",
                "org.example:demo",
            ),
            (
                "repo1.maven.org",
                "/maven2/org/example/demo/maven-metadata.xml",
                "maven",
                "org.example:demo",
            ),
            (
                "registry.terraform.io",
                "/v1/providers/hashicorp/random/versions",
                "terraform-provider",
                "hashicorp/random",
            ),
            (
                "registry.terraform.io",
                "/v1/modules/example/network/aws/versions",
                "terraform-module",
                "example/network/aws",
            ),
            (
                "proxy.golang.org",
                "/example.org/!demo/@v/list",
                "go",
                "example.org/Demo",
            ),
            (
                "repo.packagist.org",
                "/p2/example/demo.json",
                "packagist",
                "example/demo",
            ),
            (
                "hub.docker.com",
                "/v2/repositories/library/demo/tags",
                "docker",
                "demo",
            ),
            ("quay.io", "/v2/demo/tags/list", "docker", "demo"),
            (
                "ghcr.io",
                "/v2/org/demo/tags/list",
                "docker",
                "ghcr.io/org/demo",
            ),
            (
                "registry-1.docker.io",
                "/v2/library/demo/tags/list",
                "docker",
                "demo",
            ),
        ] {
            let endpoint = format!("https://{host}{path}");
            let url = Url::parse(&endpoint).unwrap();
            for &(manager, datasource) in PAIRS {
                for mode in [Mode::Public, Mode::Bearer] {
                    let grant = Grant {
                        scope: Scope {
                            repository: "owner/repo",
                            workspace: ".",
                            manager,
                            datasource,
                            package,
                        },
                        endpoint: &endpoint,
                        ttl_seconds: 10,
                        mode,
                    };
                    let approved = approved_route(&grant.scope, &grant);
                    if manager == "elm" && datasource == "github-tags" && package != "elm/compiler"
                    {
                        assert_eq!(approved, Err(Denied::OutsideJob));
                        continue;
                    }
                    let expected = datasource == source
                        && (!matches!(
                            source,
                            "typst"
                                | "helm"
                                | "golang-version"
                                | "dotnet-version"
                                | "flutter-version"
                                | "puppet-forge"
                                | "galaxy"
                                | "buildpacks-registry"
                                | "glasskube-packages"
                                | "devbox"
                                | "orb"
                                | "pod"
                                | "julia"
                                | "unity3d"
                        ) || matches!(grant.mode, Mode::Public));
                    if matches!(grant.mode, Mode::Bearer) {
                        check_bearer_boundary(&grant, expected);
                    }
                    if expected {
                        assert_eq!(approved.as_ref(), Ok(&url));
                    } else {
                        assert_eq!(approved, Err(Denied::InvalidEndpoint));
                    }
                }
            }
        }
    }

    #[test]
    fn ruby_and_unity_reject_endpoint_substitution_before_resolution() {
        for (manager, datasource, name, valid) in [
            (
                "gemspec",
                "rubygems",
                "rake",
                "https://api.rubygems.org/api/v1/versions/rake.json",
            ),
            (
                "bundler",
                "rubygems",
                "rake",
                "https://rubygems.org/api/v1/versions/rake.json",
            ),
            (
                "unity3d",
                "unity3d",
                "com.unity.xr.openxr",
                "https://packages.unity.com/com.unity.xr.openxr",
            ),
        ] {
            // Keep the job and grant identities fixed while changing only
            // the URL. Both bearer consumers must reject before resolution.
            let original = Url::parse(valid).unwrap();
            let host = original.host_str().unwrap();
            for (index, endpoint) in [
                valid.to_owned(),
                valid.replace(name, "other.package"),
                valid.replace(name, "other%2Fpackage"),
                valid.replace(name, &format!("{name}%2fother")),
                format!("{valid}/"),
                format!("{valid}?limit=1"),
                format!("{valid}#untrusted"),
                valid.replace(host, &format!("{host}:444")),
                valid.replace(host, &format!("{host}.")),
                valid.replace("https:", "http:"),
                valid.replace(name, &name.to_ascii_uppercase()),
                valid.replace(name, "latest"),
                valid.replace(name, &format!("{name}/latest")),
                valid.replace(name, &format!("%{:02X}{}", name.as_bytes()[0], &name[1..])),
            ]
            .iter()
            .enumerate()
            {
                for mode in [Mode::Public, Mode::Bearer] {
                    let bearer = matches!(mode, Mode::Bearer);
                    let grant = Grant {
                        scope: Scope {
                            repository: "owner/repo",
                            workspace: ".",
                            manager,
                            datasource,
                            package: name,
                        },
                        endpoint,
                        ttl_seconds: 10,
                        mode,
                    };
                    let expect = index == 0 && !(datasource == "unity3d" && bearer);
                    let approved = approved_route(&grant.scope, &grant);
                    if expect {
                        assert_eq!(approved.as_ref().map(Url::as_str), Ok(valid));
                    } else {
                        assert_eq!(approved, Err(Denied::InvalidEndpoint), "case {index}");
                    }
                    if bearer {
                        check_bearer_boundary(&grant, expect);
                    }
                }
            }
        }
    }

    #[test]
    fn recognized_docker_hosts_do_not_fall_back_to_custom_feeds() {
        let route = |package: &str, endpoint: &str| {
            let url = Url::parse(endpoint).unwrap();
            super::super::metadata_route("docker", package, &url).is_ok()
        };
        for package in ["quay.io/team/demo", "team/demo"] {
            assert!(route(package, "https://quay.io/v2/team/demo/tags/list"));
            for path in [
                "https://quay.io/v2/team/other/tags/list",
                "https://quay.io/v2/team/demo/manifests/latest",
                "https://quay.io:5443/v2/team/demo/tags/list",
                "https://quay.io./v2/team/demo/tags/list",
                "https://quay.io/feed",
                "https://hub.docker.com/feed",
            ] {
                assert!(!route(package, path));
            }
        }
        assert!(route(
            "demo",
            "https://registry-1.docker.io/v2/library/demo/tags/list"
        ));
        assert!(!route(
            "demo",
            "https://registry-1.docker.io/v2/library/other/tags/list"
        ));
        assert!(!route("demo", "https://quay.io/v2/library/demo/tags/list"));
        assert!(route("demo", "https://mirror.example.invalid/feed"));
    }

    #[test]
    fn route_preflight_binds_known_metadata_paths_in_both_modes() {
        for (manager, datasource, package, endpoint) in [
            (
                "elm",
                "elm-package",
                "elm/demo",
                "https://package.elm-lang.org/packages/elm/demo/releases.json",
            ),
            (
                "haskell-cabal",
                "hackage",
                "demo",
                "https://hackage.haskell.org/package/demo.json",
            ),
            (
                "pixi",
                "conda",
                "demo",
                "https://api.anaconda.org/package/conda-forge/demo",
            ),
            ("mix", "hex", "demo", "https://hex.pm/api/packages/demo"),
            (
                "deps-edn",
                "clojure",
                "org.demo/lib",
                "https://clojars.org/api/artifacts/org.demo/lib",
            ),
            (
                "leiningen",
                "clojure",
                "demo",
                "https://clojars.org/api/artifacts/demo",
            ),
            (
                "sbt",
                "maven",
                "org.demo:lib",
                "https://repo.clojars.org/org/demo/lib/maven-metadata.xml",
            ),
            (
                "cargo",
                "crate",
                "demo",
                "https://crates.io/api/v1/crates/demo",
            ),
            (
                "deno",
                "jsr",
                "@org/demo",
                "https://jsr.io/@org/demo/meta.json",
            ),
            ("pub", "dart", "demo", "https://pub.dev/api/packages/demo"),
            (
                "gitlabci-include",
                "gitlab-tags",
                "Org/Group/demo",
                "https://gitlab.com/api/v4/projects/Org%2fGroup%2Fdemo/repository/tags",
            ),
            (
                "github-actions",
                "github-tags",
                "org/demo",
                "https://api.github.com/repos/org/demo/tags",
            ),
            (
                "terraform-version",
                "github-releases",
                "org/demo",
                "https://api.github.com/repos/org/demo/releases",
            ),
            (
                "gradle",
                "maven",
                "org.example:demo",
                "https://repo.maven.apache.org/maven2/org/example/demo/maven-metadata.xml",
            ),
            (
                "maven",
                "maven",
                "org.example:demo",
                "https://repo1.maven.org/maven2/org/example/demo/maven-metadata.xml",
            ),
            (
                "terraform",
                "terraform-provider",
                "example/demo",
                "https://registry.terraform.io/v1/providers/example/demo/versions",
            ),
            (
                "terraform",
                "terraform-module",
                "example/demo/aws",
                "https://registry.terraform.io/v1/modules/example/demo/aws/versions",
            ),
            (
                "gomod",
                "go",
                "example.org/Demo",
                "https://proxy.golang.org/example.org/!demo/@v/list",
            ),
            (
                "ocb",
                "go",
                "example.org/demo",
                "https://proxy.golang.org/example.org/demo/@v/list",
            ),
            (
                "composer",
                "packagist",
                "example/demo",
                "https://repo.packagist.org/p2/example/demo~dev.json",
            ),
            (
                "nuget",
                "nuget",
                "Demo.Json",
                "https://api.nuget.org/v3-flatcontainer/demo.json/index.json",
            ),
            (
                "pep621",
                "pypi",
                "My__Demo",
                "https://pypi.org/pypi/my-demo/json",
            ),
            (
                "npm",
                "npm",
                "@example/demo",
                "https://registry.npmjs.org/@example%2fdemo",
            ),
            (
                "bun",
                "npm",
                "@example/demo",
                "https://registry.npmjs.org/@example/demo",
            ),
            (
                "bundler",
                "rubygems",
                "demo",
                "https://rubygems.org/api/v1/versions/demo.json",
            ),
        ] {
            let scope = json!({"repository":"owner/repo","workspace":"app","manager":manager,
                "datasource":datasource,"package":package});
            for mode in ["public", "bearer"] {
                let mut route = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
                    "mode":mode,"ttl_seconds":10}});
                assert_eq!(check_route(route.to_string().as_bytes()), Ok(()));
                route["grant"]["endpoint"] = endpoint.replace("demo", "other").into();
                assert_eq!(
                    check_route(route.to_string().as_bytes()),
                    Err(Denied::InvalidEndpoint)
                );
            }
        }
    }

    #[test]
    fn frame_receipt_consumes_the_declared_lease() {
        let message = request().to_string();
        let start = Instant::now() - Duration::from_secs(11);
        assert_eq!(
            with_grant::<()>(message.as_bytes(), start, |_, _, _| panic!(
                "expired grant reached transport"
            )),
            Err(Denied::Expired)
        );
    }

    #[cfg(unix)]
    #[test]
    fn incomplete_frame_cannot_hold_the_broker_open() {
        use std::{io::Write, os::unix::net::UnixStream};
        let (owner, mut sender) = UnixStream::pair().unwrap();
        let mut length = [0; 4];
        sender.write_all(&[0, 0]).unwrap();
        assert_eq!(
            read_grant(
                &owner,
                &mut length,
                Instant::now() + Duration::from_millis(40)
            ),
            Err(Denied::Expired)
        );
        drop(sender);
        assert_eq!(
            read_grant(&owner, &mut length, Instant::now() + Duration::from_secs(1)),
            Err(Denied::OutsideJob)
        );
    }

    #[test]
    fn one_scoped_read_returns_only_normalized_names() {
        for private in [false, true] {
            let mut message = request();
            if private {
                message["grant"]["mode"] = "bearer".into();
                message["bearer"] = "fixture".into();
            }
            let result = execute(message.to_string().as_bytes(), |transport, url, token| {
                assert_eq!(url.as_str(), "https://registry.example.invalid/demo");
                assert_eq!(token, private.then_some("fixture"));
                assert_eq!(transport.datasource, "npm");
                Ok(vec!["1.0.0".into()])
            })
            .unwrap();
            assert_eq!(
                result,
                BTreeMap::from([("npm:demo".into(), vec!["1.0.0".into()])])
            );
        }
    }

    #[test]
    fn sdk_channel_approvals_cannot_mix_releases_across_channels() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"dotnet-sdk",
            "datasource":"dotnet-version","package":"dotnet-sdk"});
        let endpoint =
            "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata/6.0/releases.json";
        let mut input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}});
        let message = input.to_string();
        let page = json!({"channel-version":"6.0","latest-sdk":"6.0.401",
            "releases":[{"release-version":"6.0.9","sdks":[{"version":"6.0.401"},{"version":"6.0.304"}],
                "runtime":{"version":"6.0.9"}}]});
        let read = |value: &Value| {
            let body = format!("{value}200");
            execute(message.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(
            read(&page).unwrap()["dotnet-version:dotnet-sdk"],
            ["6.0.304", "6.0.401"]
        );
        for (field, bad) in [
            ("/channel-version", "7.0"),
            ("/latest-sdk", "6.1.100"),
            ("/releases/0/release-version", "6.0.0/invalid"),
            ("/releases/0/sdks/1/version", "6.01.100"),
            ("/releases/0/sdks/1/version", "7.0.100"),
        ] {
            let mut wrong = page.clone();
            *wrong.pointer_mut(field).unwrap() = json!(bad);
            assert_eq!(read(&wrong), Err(Denied::InvalidResponse));
        }
        assert_eq!(
            read(&json!({"releases-index":[]})),
            Err(Denied::InvalidResponse)
        );
        input["grant"]["mode"] = "bearer".into();
        input["bearer"] = "fixture".into();
        denied(input);
    }

    #[test]
    fn julia_runtime_grants_discard_file_manifests_and_nonstable_keys() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"julia",
            "datasource":"julia","package":"julia"});
        let body = br#"{"1.4.5":{"stable":true,"files":[{"version":"8.0.0","url":"ignored"}]},
            "1.5.0-rc1":{"stable":false},"1.3.4":{"stable":true}}200"#;
        for host in ["julialang-s3.julialang.org", "julialang2.s3.amazonaws.com"] {
            let endpoint = format!("https://{host}/bin/versions.json");
            let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
                "mode":"public","ttl_seconds":10}})
            .to_string();
            let names = execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(url.as_str(), endpoint);
                assert_eq!(
                    transport.response(url, body, Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body, token)
            })
            .unwrap();
            assert_eq!(names["julia:julia"], ["1.3.4", "1.4.5"]);
        }
    }

    #[test]
    fn pod_overview_returns_only_version_names_and_discards_owners() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"cocoapods",
            "datasource":"pod","package":"Widget"});
        let endpoint = "https://trunk.cocoapods.org/api/v1/pods/Widget";
        let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}})
        .to_string();
        let page = json!({"versions":[{"name":"1.2.3","created_at":"2024-01-01"},{"name":"1.2"}],
            "owners":[{"name":"9.9.9","email":"fixture@example.invalid"}]});
        let read = |value: &Value| {
            let body = format!("{value}200");
            execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(url.as_str(), endpoint);
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(
            read(&page).unwrap(),
            std::collections::BTreeMap::from([(
                "pod:Widget".to_owned(),
                vec!["1.2".to_owned(), "1.2.3".to_owned()]
            )])
        );
        for bad in [
            json!({"name":"1.2"}),
            json!({"name":"1.2/other"}),
            json!(["1.2.3"]),
        ] {
            let mut invalid = page.clone();
            invalid["versions"][0] = bad;
            assert_eq!(read(&invalid), Err(Denied::InvalidResponse));
        }
        let mut invalid = page;
        invalid["next"] = json!("page-2");
        assert_eq!(read(&invalid), Err(Denied::InvalidResponse));
    }

    #[test]
    fn orb_public_search_rejects_partial_private_or_ambiguous_records() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"circleci",
            "datasource":"orb","package":"example/orb"});
        let endpoint = "https://circleci.com/api/v3/orb/packages?filter%5Bname%5D=example%2Forb";
        let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}})
        .to_string();
        let page = json!({"data":[{"attributes":{"is_private":false},"references":{
            "orb_versions":[{"attributes":{"version":"4.2.0"}},{"attributes":{"version":"3.0.0"}}]}}]});
        let read = |value: &Value| {
            let body = format!("{value}200");
            execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(url.as_str(), endpoint);
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(read(&page).unwrap()["orb:example/orb"], ["3.0.0", "4.2.0"]);
        for (pointer, wrong) in [
            ("/data", json!([])),
            ("/data", json!([page["data"][0], page["data"][0]])),
            ("/data/0/attributes", json!({})),
            (
                "/data/0/attributes",
                json!({"name":"other/orb","is_private":false}),
            ),
            ("/data/0/attributes/is_private", json!(true)),
            ("/data/0/references/orb_versions", json!([])),
            (
                "/data/0/references/orb_versions/0/attributes/version",
                json!("3.0.0"),
            ),
        ] {
            let mut mixed = page.clone();
            *mixed.pointer_mut(pointer).unwrap() = wrong;
            assert_eq!(read(&mixed), Err(Denied::InvalidResponse));
        }
        for pointer in ["", "/data/0", "/data/0/references"] {
            let mut partial = page.clone();
            partial.pointer_mut(pointer).unwrap()["links"] = json!({"next":"page-2"});
            assert_eq!(read(&partial), Err(Denied::InvalidResponse));
        }
    }

    #[test]
    fn devbox_public_search_preserves_the_exact_query_and_response_name() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"devbox",
            "datasource":"devbox","package":"python3Packages.build_tool-1"});
        let endpoint = "https://www.nixsearch.com/v2/pkg?name=python3Packages.build_tool-1";
        let mut input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}});
        let message = input.to_string();
        let read = |name: &str| {
            let page = json!({"name":name,"releases":[{"version":"2.0.0"},{"version":"1.0.0"}]});
            let body = format!("{page}200");
            execute(message.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(url.as_str(), endpoint);
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(
            read("python3Packages.build_tool-1").unwrap()["devbox:python3Packages.build_tool-1"],
            ["1.0.0", "2.0.0"]
        );
        assert_eq!(
            read("python3packages.build_tool-1"),
            Err(Denied::InvalidResponse)
        );
        for name in [
            "nodejs&name=other",
            "nodejs%2Fother",
            "nodejs/other",
            "nodejs+other",
        ] {
            input["job"]["package"] = json!(name);
            input["grant"]["scope"]["package"] = json!(name);
            input["grant"]["endpoint"] =
                json!(format!("https://www.nixsearch.com/v2/pkg?name={name}"));
            assert_eq!(
                check_route(input.to_string().as_bytes()),
                Err(Denied::InvalidEndpoint)
            );
        }
    }

    #[test]
    fn public_buildpack_requires_the_exact_latest_release_and_package() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"buildpacks",
            "datasource":"buildpacks-registry","package":"example/pack"});
        let endpoint = "https://registry.buildpacks.io/api/v1/buildpacks/example/pack";
        let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}})
        .to_string();
        let page = json!({"latest":{"namespace":"example","name":"pack","version":"2.0.0",
            "id":"opaque-release-identifier"},"versions":[{"version":"2.0.0"},{"version":"1.0.0"}]});
        let read = |value: &Value| {
            let body = format!("{value}200");
            execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(
            read(&page).unwrap()["buildpacks-registry:example/pack"],
            ["1.0.0", "2.0.0"]
        );
        for (pointer, wrong) in [
            ("/latest/namespace", json!("other")),
            ("/latest/name", json!("other")),
            ("/latest/version", json!("3.0.0")),
            ("/versions/1/version", json!("2.0.0")),
            ("/versions/1", json!(["1.0.0"])),
        ] {
            let mut mixed = page.clone();
            *mixed.pointer_mut(pointer).unwrap() = wrong;
            assert_eq!(read(&mixed), Err(Denied::InvalidResponse));
        }
        let mut mixed = page;
        mixed["id"] = json!("other/pack");
        assert_eq!(read(&mixed), Err(Denied::InvalidResponse));
    }

    #[test]
    fn glasskube_versions_never_return_an_unlisted_latest_release() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"glasskube",
            "datasource":"glasskube-packages","package":"widget"});
        let endpoint = "https://packages.dl.glasskube.dev/packages/widget/versions.yaml";
        let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}})
        .to_string();
        let read = |latest: &str| {
            let body = format!("latestVersion: {latest}\nversions:\n  - version: v1.0.0+1\n200");
            execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(
            read("v1.0.0+1").unwrap()["glasskube-packages:widget"],
            ["v1.0.0+1"]
        );
        assert_eq!(read("v1.0.0+2"), Err(Denied::InvalidResponse));
    }

    #[test]
    fn galaxy_role_selects_only_one_exact_case_owner_on_a_complete_page() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"ansible-galaxy",
            "datasource":"galaxy","package":"org.role"});
        let endpoint = "https://galaxy.ansible.com/api/v1/roles/?owner__username=org&name=role";
        let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}})
        .to_string();
        let row = |owner: &str, version: &str| {
            json!({"name":"role","username":owner,
            "github_user":owner,"summary_fields":{"namespace":{"name":owner},
            "versions":[{"name":version}]}})
        };
        let page = json!({"count":2, "next":null, "previous":null,
            "results":[row("Org", "3.0.0"),row("org", "1.2.3")]});
        let read = |value: &Value| {
            let body = format!("{value}200");
            execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(read(&page).unwrap()["galaxy:org.role"], ["1.2.3"]);
        for (pointer, wrong) in [
            ("/count", json!(3)),
            ("/next", json!("page-2")),
            ("/previous", json!("page-1")),
            ("/results/0", row("org", "2.0.0")),
            ("/results/1", row("ORG", "1.0.0")),
            ("/results/1/name", json!("other")),
            ("/results/1/github_user", json!("Org")),
            ("/results/1/summary_fields/namespace/name", json!("other")),
            ("/results/1/summary_fields/versions", json!([])),
            ("/results/1/summary_fields/versions/0", json!(["1.2.3"])),
        ] {
            let mut mixed = page.clone();
            *mixed.pointer_mut(pointer).unwrap() = wrong;
            assert_eq!(read(&mixed), Err(Denied::InvalidResponse));
        }
    }

    #[test]
    fn puppet_module_rejects_mixed_slugs_before_filtering_deleted_versions() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"puppet",
            "datasource":"puppet-forge","package":"org-widget"});
        let endpoint =
            "https://forgeapi.puppet.com/v3/modules/org-widget?exclude_fields=current_release";
        let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}})
        .to_string();
        let page = json!({"slug":"org-widget","name":"widget","owner":{"slug":"org"},
            "releases":[{"slug":"org-widget-2.0.0","version":"2.0.0","deleted_at":null},
                {"slug":"org-widget-2.0.1","version":"2.0.1","deleted_at":"2024-01-01"}]});
        let read = |value: &Value| {
            let body = format!("{value}200");
            execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(read(&page).unwrap()["puppet-forge:org-widget"], ["2.0.0"]);
        for (pointer, wrong) in [
            ("/owner/slug", "other"),
            ("/slug", "other-widget"),
            ("/name", "other"),
            ("/releases/0/version", "2.1.0"),
            ("/releases/1/slug", "other-widget-2.0.1"),
        ] {
            let mut mixed = page.clone();
            *mixed.pointer_mut(pointer).unwrap() = json!(wrong);
            assert_eq!(read(&mixed), Err(Denied::InvalidResponse));
        }
        let mut mixed = page;
        mixed["results"] = json!([{"version":"3.0.0"}]);
        assert_eq!(read(&mixed), Err(Denied::InvalidResponse));
    }

    #[test]
    fn flutter_linux_catalog_is_public_and_keeps_stable_rows_only() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"fvm",
            "datasource":"flutter-version","package":"flutter"});
        let endpoint =
            "https://storage.googleapis.com/flutter_infra_release/releases/releases_linux.json";
        let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}})
        .to_string();
        let mut page = json!({"base_url":"https://storage.googleapis.com/flutter_infra_release/releases",
            "releases":[{"version":"v1.2.3","channel":"stable"},
                {"version":"3.27.1","channel":"stable"},
                {"version":"4.0.0","channel":"beta"}]});
        let read = |value: &Value| {
            let body = format!("{value}200");
            execute(input.as_bytes(), |transport, url, token| {
                assert!(token.is_none());
                assert_eq!(
                    transport.response(url, body.as_bytes(), Some("fixture")),
                    Err(Denied::InvalidEndpoint)
                );
                transport.response(url, body.as_bytes(), token)
            })
        };
        assert_eq!(
            read(&page).unwrap()["flutter-version:flutter"],
            ["3.27.1", "v1.2.3"]
        );
        page["releases"][1]["version"] = json!("other/file");
        assert_eq!(read(&page), Err(Denied::InvalidResponse));
        page["releases"][1]["version"] = json!("3.27.1");
        page["base_url"] = json!("https://storage.googleapis.com/other/releases");
        assert_eq!(read(&page), Err(Denied::InvalidResponse));
        page.as_object_mut().unwrap().remove("base_url");
        assert_eq!(read(&page), Err(Denied::InvalidResponse));
    }

    #[test]
    fn clojars_artifact_responses_keep_the_exact_group_and_jar() {
        for (manager, key, group) in [
            ("deps-edn", "org.sample/widget", "org.sample"),
            ("leiningen", "widget", "widget"),
        ] {
            let scope = json!({"repository":"owner/repo","workspace":".","manager":manager,
                "datasource":"clojure","package":key});
            let endpoint = format!("https://clojars.org/api/artifacts/{key}");
            let page = json!({"group_name":group,"jar_name":"widget",
                "dependencies":[{"group_name":"other","jar_name":"child","version":"7.0.0"}],
                "recent_versions":[{"downloads":1,"version":"1.2.3"}]});
            for mode in ["public", "bearer"] {
                let mut input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
                    "mode":mode,"ttl_seconds":10}});
                if mode == "bearer" {
                    input["bearer"] = "fixture".into();
                }
                let message = input.to_string();
                let read = |value: &Value| {
                    let body = format!("{value}200");
                    execute(message.as_bytes(), |transport, url, token| {
                        assert_eq!(token.is_some(), mode == "bearer");
                        transport.response(url, body.as_bytes(), token)
                    })
                };
                assert_eq!(read(&page).unwrap()[&format!("clojure:{key}")], ["1.2.3"]);
                for field in ["group_name", "jar_name"] {
                    let mut wrong = page.clone();
                    wrong[field] = json!("other");
                    assert_eq!(read(&wrong), Err(Denied::InvalidResponse));
                    wrong.as_object_mut().unwrap().remove(field);
                    assert_eq!(read(&wrong), Err(Denied::InvalidResponse));
                    let mut wrong = page.clone();
                    wrong["recent_versions"][0][field] = json!("other");
                    assert_eq!(read(&wrong), Err(Denied::InvalidResponse));
                }
            }
        }
    }

    #[test]
    fn hex_metadata_binds_repositories_and_excludes_package_and_row_retirements() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"mix",
            "datasource":"hex","package":"widget"});
        let endpoint = "https://hex.pm/api/packages/widget";
        let page = json!({"name":"widget","repository":"hexpm","url":endpoint,
            "releases":[
                {"version":"1.2.3","url":"https://hex.pm/api/packages/widget/releases/1.2.3"},
                {"version":"1.2.4"},{"version":"1.2.5","retirement":{"reason":"other"}}
            ], "retirements":{"1.2.4":{"reason":"invalid","message":null}}});
        for mode in ["public", "bearer"] {
            let mut input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
                "mode":mode,"ttl_seconds":10}});
            if mode == "bearer" {
                input["bearer"] = "fixture".into();
            }
            let message = input.to_string();
            let read = |value: &Value| {
                let body = format!("{value}200");
                execute(message.as_bytes(), |transport, url, token| {
                    assert_eq!(token.is_some(), mode == "bearer");
                    transport.response(url, body.as_bytes(), token)
                })
            };
            assert_eq!(read(&page).unwrap()["hex:widget"], ["1.2.3"]);
            for (field, value) in [
                ("/name", json!("other")),
                ("/repository", json!("internal")),
                (
                    "/url",
                    json!("https://hex.pm/api/repos/internal/packages/widget"),
                ),
                (
                    "/releases/0/url",
                    json!("https://hex.pm/api/packages/other/releases/1.2.3"),
                ),
                ("/releases/0/version", json!("2.0.0")),
                ("/releases/1/version", json!("../artifact")),
                ("/retirements", json!([])),
                ("/retirements/1.2.4", json!(false)),
            ] {
                let mut wrong = page.clone();
                *wrong.pointer_mut(field).unwrap() = value;
                assert_eq!(read(&wrong), Err(Denied::InvalidResponse));
            }
            assert_eq!(
                read(&json!({"name":"widget","releases":[{"version":"1.2.3"}]})),
                Err(Denied::InvalidResponse)
            );
        }
    }

    #[test]
    fn helm_archive_grants_only_the_selected_chart_from_a_public_yaml_index() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"helmv3",
            "datasource":"helm","package":"demo"});
        let endpoint = "https://charts.helm.sh/incubator/index.yaml";
        let mut input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}});
        let body = b"apiVersion: v1\nentries:\n  other:\n  - name: other\n    urls:\n    - other.tgz\n    version: 8.0.0\n  demo:\n  - name: demo\n    urls:\n    - demo.tgz\n    version: 1.2.3\n200";
        let result = execute(input.to_string().as_bytes(), |transport, url, token| {
            assert!(token.is_none());
            let json = br#"{"name":"demo","available_versions":[{"version":"9.0.0"}]}200"#;
            assert_eq!(
                transport.response(url, json, token),
                Err(Denied::InvalidResponse)
            );
            assert_eq!(
                transport.response(url, body, Some("fixture")),
                Err(Denied::InvalidEndpoint)
            );
            transport.response(url, body, token)
        })
        .unwrap();
        assert_eq!(result["helm:demo"], ["1.2.3"]);
        for wrong in [
            "https://charts.helm.sh/stable/index.yaml",
            "https://charts.helm.sh/incubator/packages/demo-1.2.3.tgz",
            "https://charts.helm.sh/incubator/index.yaml?name=demo",
            "https://charts.helm.sh:8443/incubator/index.yaml",
            "https://charts.helm.sh./incubator/index.yaml",
        ] {
            input["grant"]["endpoint"] = wrong.into();
            denied(input.clone());
        }
        input["grant"]["endpoint"] = endpoint.into();
        input["grant"]["mode"] = "bearer".into();
        input["bearer"] = "fixture".into();
        denied(input);
    }

    #[test]
    fn anaconda_metadata_requires_the_approved_owner_and_package_in_both_modes() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"pixi",
            "datasource":"conda","package":"demo"});
        let endpoint = "https://api.anaconda.org/package/conda-forge/demo";
        let page = json!({"full_name":"conda-forge/demo","name":"demo","owner":{"login":"conda-forge"},
            "package_types":["conda"],"versions":["1.2.3"],
            "files":[{"attrs":{"name":"demo"},"distribution_type":"conda","type":"conda"}]});
        for mode in ["public", "bearer"] {
            let mut input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
                "mode":mode,"ttl_seconds":10}});
            if mode == "bearer" {
                input["bearer"] = "fixture".into();
            }
            let message = input.to_string();
            let read = |value: &Value| {
                let body = format!("{value}200");
                execute(message.as_bytes(), |transport, url, token| {
                    assert_eq!(token.is_some(), mode == "bearer");
                    transport.response(url, body.as_bytes(), token)
                })
            };
            assert_eq!(read(&page).unwrap()["conda:demo"], ["1.2.3"]);
            for (field, value) in [
                ("/owner/login", json!("other")),
                ("/full_name", json!("other/demo")),
                ("/name", json!("other")),
                ("/package_types", json!(["conda", "pypi"])),
                ("/files/0/attrs/name", json!("other")),
                ("/files/0/type", json!("pypi")),
                ("/files/0/distribution_type", json!("pypi")),
                ("/versions", json!([false])),
            ] {
                let mut wrong = page.clone();
                *wrong.pointer_mut(field).unwrap() = value;
                assert_eq!(read(&wrong), Err(Denied::InvalidResponse));
            }
            assert_eq!(
                read(&json!({"name":"demo","versions":["1.2.3"]})),
                Err(Denied::InvalidResponse)
            );
            input["grant"]["endpoint"] =
                "https://api.anaconda.org/package/conda-forge/other".into();
            denied(input);
        }
    }

    #[test]
    fn typst_public_index_filters_the_approved_key_and_never_accepts_bearer() {
        let scope = json!({"repository":"owner/repo","workspace":".","manager":"typst",
            "datasource":"typst","package":"demo"});
        let endpoint = "https://packages.typst.org/preview/index.json";
        let mut input = json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,
            "mode":"public","ttl_seconds":10}});
        let result = execute(input.to_string().as_bytes(), |transport, url, token| {
            assert!(token.is_none());
            let body =
                br#"[{"name":"other","version":"9.0.0"},{"name":"demo","version":"1.0.0"}]200"#;
            assert_eq!(
                transport.response(url, body, Some("fixture")),
                Err(Denied::InvalidEndpoint)
            );
            transport.response(url, body, token)
        })
        .unwrap();
        assert_eq!(result["typst:demo"], ["1.0.0"]);
        for wrong in [
            "https://packages.typst.org/preview/demo-1.0.0.tar.gz",
            "https://packages.typst.org/private/index.json",
            "https://packages.typst.org/preview/index.json?page=1",
            "https://packages.typst.org:8443/preview/index.json",
            "https://packages.typst.org./preview/index.json",
        ] {
            input["grant"]["endpoint"] = wrong.into();
            denied(input.clone());
        }
        input["grant"]["endpoint"] = endpoint.into();
        input["grant"]["mode"] = "bearer".into();
        input["bearer"] = "fixture".into();
        denied(input);
    }

    #[test]
    fn private_docker_lookup_binds_the_wire_name_without_changing_the_plan_key() {
        let package = "images.example.invalid/team/base";
        let scope = json!({"repository":"owner/repo", "workspace":"app", "manager":"dockerfile",
            "datasource":"docker", "package":package});
        let endpoint = "https://images.example.invalid/v2/team/base/tags/list";
        let mut input = json!({"job":scope, "grant":{"scope":scope, "endpoint":endpoint,
            "mode":"bearer", "ttl_seconds":10}, "bearer":"fixture"});
        let result = execute(input.to_string().as_bytes(), |transport, url, token| {
            assert_eq!(token, Some("fixture"));
            let command = transport.command(url)?;
            assert!(command.get_args().any(|arg| arg == "--include"));
            let page = br#"{"name":"team/base","tags":["1.0"]}200"#;
            let linked = b"HTTP/2 200\r\nLink: </tags?last=x>\r\n\r\n";
            let partial = [linked.as_slice(), page].concat();
            assert_eq!(
                transport.response(url, &partial, token),
                Err(Denied::InvalidResponse)
            );
            let complete = [b"HTTP/2 200\r\n\r\n".as_slice(), page].concat();
            transport.response(url, &complete, token)
        })
        .unwrap();
        assert_eq!(result[&format!("docker:{package}")], ["1.0"]);
        input["grant"]["endpoint"] = "https://images.example.invalid/v2/base/tags/list".into();
        denied(input);
    }

    #[test]
    fn private_hub_lookup_never_reuses_a_distribution_response() {
        let scope = json!({"repository":"owner/repo", "workspace":"app", "manager":"dockerfile",
            "datasource":"docker", "package":"docker.io/team/base"});
        let endpoint = "https://hub.docker.com/v2/namespaces/team/repositories/base/tags";
        let mut input = json!({"job":scope, "grant":{"scope":scope, "endpoint":endpoint,
            "mode":"bearer", "ttl_seconds":10}, "bearer":"fixture"});
        let message = input.to_string();
        let lookup = |body: &[u8]| {
            execute(message.as_bytes(), |transport, url, token| {
                assert_eq!(token, Some("fixture"));
                let reply = [b"HTTP/2 200\r\n\r\n".as_slice(), body].concat();
                transport.response(url, &reply, token)
            })
        };
        let names = lookup(br#"{"results":[{"name":"1.2"}]}200"#).unwrap();
        assert_eq!(names["docker:docker.io/team/base"], ["1.2"]);
        let wrong = br#"{"name":"team/base","tags":["1.2"]}200"#;
        assert_eq!(lookup(wrong), Err(Denied::InvalidResponse));
        let wrong = "https://hub.docker.com/v2/repositories/other/base/tags";
        input["grant"]["endpoint"] = wrong.into();
        denied(input);
    }

    fn denied(value: Value) {
        assert!(
            execute(value.to_string().as_bytes(), |_, _, _| panic!(
                "unexpected transport"
            ))
            .is_err()
        );
    }

    #[test]
    fn matching_scope_paths_follow_the_git_metadata_boundary() {
        for field in ["repository", "workspace"] {
            for path in ["owner/.git.", "owner/.GiT ", "owner/.GIT... ", ".git./repo"] {
                let mut input = request();
                input["job"][field] = path.into();
                input["grant"]["scope"][field] = path.into();
                assert_eq!(
                    check_route(input.to_string().as_bytes()),
                    Err(Denied::OutsideJob)
                );
                denied(input);
            }
            for path in ["owner/.github", "owner/.gitmodules", "owner/two words"] {
                let mut input = request();
                input["job"][field] = path.into();
                input["grant"]["scope"][field] = path.into();
                assert_eq!(check_route(input.to_string().as_bytes()), Ok(()));
            }
        }
    }

    #[test]
    fn mismatches_and_expanded_scope_never_invoke_transport() {
        for field in [
            "repository",
            "workspace",
            "manager",
            "datasource",
            "package",
        ] {
            let mut input = request();
            input["job"][field] = "other".into();
            denied(input);
        }
        let mut input = request();
        input["grant"]["scope"]["datasource"] = "docker".into();
        input["job"]["datasource"] = "docker".into();
        denied(input);
        let mut input = request();
        input["job"]["endpoint"] = "https://example.invalid/other".into();
        denied(input);
        let mut input = request();
        input["bearer"] = "fixture".into();
        denied(input);
        let mut input = request();
        input["grant"]["mode"] = "bearer".into();
        denied(input);
        let mut input = request();
        input["grant"]["ttl_seconds"] = 0.into();
        denied(input);
        assert!(run(vec![b' '; LIMIT + 1].as_slice()).is_err());
    }

    #[test]
    fn bearer_cannot_appear_in_a_visible_route() {
        for token in ["owner", "app", "demo", "registry", "npm", "a=b"] {
            let mut input = request();
            input["grant"]["mode"] = "bearer".into();
            input["bearer"] = token.into();
            denied(input);
        }
    }

    #[test]
    fn automatic_public_plans_drop_deprecated_npm_versions_only() {
        let raw = include_bytes!("../../fixtures/registry-projections/deprecated.json");
        let response = [raw.as_slice(), b"200"].concat();
        assert_eq!(npm_plan_response("example-retired", &response), Ok(vec![]));
        assert_eq!(
            npm_plan_response("other", &response),
            Err(Denied::InvalidResponse)
        );
        let live = include_bytes!("../../fixtures/registry-projections/npm.json");
        let mut data: Value = serde_json::from_slice(live).unwrap();
        data["versions"]["3.0.1"]["deprecated"] = json!("redacted");
        data["versions"]["3.0.0"]["deprecated"] = json!("");
        let body = data.to_string();
        let checked =
            |status: &str| npm_plan_response("example-js", format!("{body}{status}").as_bytes());
        assert_eq!(
            checked("200"),
            Ok(vec!["2.0.0".to_owned(), "3.0.0".to_owned()])
        );
        assert_eq!(checked("404"), Err(Denied::InvalidResponse));
        assert_eq!(
            crate::registry::releases_for("npm", "example-js", body.as_bytes()).unwrap(),
            ["2.0.0", "3.0.0", "3.0.1"]
        );
        for (field, bad) in [
            ("deprecated", json!(false)),
            ("deprecated", Value::Null),
            ("version", json!("3.0.2")),
            ("name", json!("other")),
        ] {
            let mut malformed = data.clone();
            malformed["versions"]["3.0.1"][field] = bad;
            assert_eq!(
                npm_plan_response("example-js", format!("{malformed}200").as_bytes()),
                Err(Denied::InvalidResponse)
            );
        }
        let mut private = request();
        private["grant"]["mode"] = json!("bearer");
        private["bearer"] = json!("fixture");
        assert_eq!(
            public_plan(private.to_string().as_bytes()),
            Err(Denied::InvalidCredential)
        );
    }
}
