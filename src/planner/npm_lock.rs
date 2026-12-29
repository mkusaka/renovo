//! Read-only inspection of a direct npm range with a verified v3 lock graph.
//! This query has no group, manifest replacement or publication authority.
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    manifest: String,
    lock: String,
    package: String,
    releases: Vec<String>,
}

#[derive(Serialize)]
pub struct Report {
    pub schema: u8,
    pub locked: String,
    pub candidate: Option<String>,
    pub lock_only: bool,
}

fn stable(raw: &str) -> Option<Version> {
    let version = Version::parse(raw).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}

/// The catalog is scoped to one stable requirement. Reject missing baselines
/// and competing out-of-range releases instead of implying a policy decision.
pub fn inspect(request: Request) -> Result<Report, &'static str> {
    checked(request).ok_or("invalid or unsupported npm lock inspection")
}

fn checked(request: Request) -> Option<Report> {
    if request.schema != 1 || !(1..=16384).contains(&request.releases.len()) {
        return None;
    }
    let (spec, locked) =
        crate::lockfile::npm::direct_lock(&request.manifest, &request.lock, &request.package)?;
    stable(spec.strip_prefix(['^', '~'])?)?;
    let range = VersionReq::parse(&spec).ok()?;
    let mut latest = None;
    let mut found = false;
    for release in request.releases {
        let version = stable(&release)?;
        if !range.matches(&version) || latest.as_ref().is_some_and(|last| last >= &version) {
            return None;
        }
        found |= version == locked;
        latest = Some(version);
    }
    if !found {
        return None;
    }
    let candidate = latest.filter(|v| v > &locked).map(|v| v.to_string());
    Some(Report {
        schema: 1,
        locked: locked.to_string(),
        lock_only: candidate.is_some(),
        candidate,
    })
}
