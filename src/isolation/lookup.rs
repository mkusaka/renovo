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

fn supported(manager: &str, source: &str) -> bool {
    matches!(
        (manager, source),
        ("npm", "npm")
            | ("cargo", "crate")
            | ("bundler", "rubygems")
            | ("dockerfile" | "docker-compose", "docker")
            | ("nuget" | "dotnet-tools", "nuget")
            | ("maven" | "gradle", "maven")
            | ("gomod", "go")
            | ("composer", "packagist")
            | ("github-actions" | "pre-commit", "github-tags")
            | ("pub", "dart")
            | ("terraform", "terraform-provider" | "terraform-module")
            | ("pip_requirements" | "pep621", "pypi")
            | ("dotnet-sdk", "dotnet-version")
            | ("nvm" | "nodenv", "node-version")
            | ("gradle-wrapper", "gradle-version")
    )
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
