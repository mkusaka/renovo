//! One metadata request per supervisor invocation. No worker controls the grant.
//! Accept a private pipe only. Never log, serialize or persist its input.
use super::{CurlTransport, Denied, approved_url, valid_bearer};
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

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Public,
    Bearer,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant<'a> {
    #[serde(borrow)]
    scope: Scope<'a>,
    endpoint: &'a str,
    ttl_seconds: u8,
    mode: Mode,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    #[serde(borrow)]
    job: Scope<'a>,
    #[serde(borrow)]
    grant: Grant<'a>,
    #[serde(borrow)]
    bearer: Option<&'a str>,
}

fn relative(value: &str) -> bool {
    !value.contains(['\\', ':'])
        && !value.chars().any(char::is_control)
        && value.split('/').all(|part| {
            !part.trim().is_empty()
                && !matches!(part, "." | "..")
                && !part.eq_ignore_ascii_case(".git")
        })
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
    ("fleet", "helm"),
    ("flux", "helm"),
    ("fvm", "flutter-version"),
    ("gemspec", "rubygems"),
    ("github-actions", "docker"),
    ("github-actions", "github-tags"),
    ("gitlabci", "docker"),
    ("gitlabci-include", "gitlab-tags"),
    ("glasskube", "glasskube-packages"),
    ("gleam", "hex"),
    ("go-version", "golang-version"),
    ("gomod", "go"),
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

/// The supervisor must authenticate both the caller and the source of the grant.
/// Scope equality does not authenticate untrusted input. A successful response
/// is a single page keyed by datasource and package for the offline planner.
pub fn run(input: impl Read) -> Result<BTreeMap<String, Vec<String>>, Denied> {
    execute(input, |transport, url, bearer| transport.fetch(url, bearer))
}

fn execute(
    mut input: impl Read,
    fetch: impl FnOnce(&CurlTransport, &Url, Option<&str>) -> Result<Vec<String>, Denied>,
) -> Result<BTreeMap<String, Vec<String>>, Denied> {
    let start = Instant::now();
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
    let Request { job, grant, bearer } =
        serde_json::from_slice(&bytes[..len]).map_err(|_| Denied::OutsideJob)?;
    if job != grant.scope
        || !relative(job.repository)
        || (job.workspace != "." && !relative(job.workspace))
        || !supported(job.manager, job.datasource)
        || job.package.trim().is_empty()
        || job.package.chars().any(char::is_control)
        || !(1..=30).contains(&grant.ttl_seconds)
    {
        return Err(Denied::OutsideJob);
    }
    match (&grant.mode, bearer) {
        (Mode::Public, None) => {}
        (Mode::Bearer, Some(value)) if valid_bearer(value) => {}
        _ => return Err(Denied::InvalidCredential),
    }
    let url = approved_url(grant.endpoint)?;
    let key = format!("{}:{}", job.datasource, job.package);
    if bearer.is_some_and(|token| key.contains(token) || url.as_str().contains(token)) {
        return Err(Denied::InvalidCredential);
    }
    let expires = start + Duration::from_secs(grant.ttl_seconds.into());
    if Instant::now() >= expires {
        return Err(Denied::Expired);
    }
    let transport = CurlTransport {
        datasource: job.datasource.to_owned(),
        package: job.package.to_owned(),
        expires,
        result: None,
    };
    let releases = fetch(&transport, &url, bearer)?;
    Ok(BTreeMap::from([(key, releases)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn request() -> Value {
        let scope = json!({"repository":"owner/repo", "workspace":"app", "manager":"npm", "datasource":"npm","package":"demo"});
        json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.example.invalid/demo","mode":"public","ttl_seconds":10}})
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

    fn denied(value: Value) {
        assert!(
            execute(value.to_string().as_bytes(), |_, _, _| panic!(
                "unexpected transport"
            ))
            .is_err()
        );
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
}
