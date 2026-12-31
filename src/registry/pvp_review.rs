//! Bounded Hackage/PVP widening for one literal Cabal dependency. The
//! selected release, resolved current, and proposed constraint are distinct.
use crate::unique_json::{Unique, unique_map};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

const INVALID: &str = "invalid reviewed Hackage PVP metadata";
const MAX: u64 = (1 << 53) - 1;
const EPOCH: u64 = 946_684_800;
const LAST_NOW: u64 = 253_402_300_799;
const ROOT: &str = "https://hackage.haskell.org/package";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    file: String,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::unique_json::object")]
    metadata: Metadata,
    #[serde(deserialize_with = "crate::unique_json::object")]
    trusted: Trusted,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    base: String,
    package: String,
    endpoint: String,
    status: u16,
    body: String,
    sha256: String,
    observed_at: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    package: String,
    files_sha256: String,
    metadata_sha256: String,
    observed_at: u64,
    now: u64,
    max_response_age_seconds: u64,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    timestamp_required: bool,
    ignore_deprecated: bool,
    range_strategy: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version(Vec<u64>);
impl Version {
    fn parse(raw: &str) -> Option<Self> {
        let parts = raw
            .split('.')
            .map(|p| {
                if p.is_empty()
                    || p.len() > 16
                    || (p.len() > 1 && p.starts_with('0'))
                    || !p.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                p.parse::<u64>().ok().filter(|n| *n <= MAX)
            })
            .collect::<Option<Vec<_>>>()?;
        (2..=8).contains(&parts.len()).then_some(Self(parts))
    }
    fn major_eq(&self, other: &Self) -> bool {
        self.0[..2] == other.0[..2]
    }
    fn kind(&self, other: &Self) -> &'static str {
        if !self.major_eq(other) {
            "major"
        } else if self.0.get(2) != other.0.get(2) {
            "minor"
        } else {
            "patch"
        }
    }
    fn next_major_bound(&self) -> Option<String> {
        let next = self.0[1].checked_add(1).filter(|n| *n <= MAX)?;
        Some(format!("{}.{}", self.0[0], next))
    }
}
struct Bounds {
    lower: String,
    min: Version,
    max: Version,
}
impl Bounds {
    fn parse(raw: &str) -> Option<Self> {
        let compact = raw.replace(' ', "");
        let (left, right) = compact.split_once("&&")?;
        let (lower, upper) = left
            .strip_prefix(">=")
            .zip(right.strip_prefix('<'))
            .or_else(|| right.strip_prefix(">=").zip(left.strip_prefix('<')))?;
        let (min, max) = (Version::parse(lower)?, Version::parse(upper)?);
        (min < max).then_some(Self {
            lower: lower.to_owned(),
            min,
            max,
        })
    }
    fn contains(&self, v: &Version) -> bool {
        self.min <= *v && *v < self.max
    }
    fn widened(&self, v: &Version) -> Option<String> {
        if v < &self.max {
            return None;
        }
        Some(format!(">={} && <{}", self.lower, v.next_major_bound()?))
    }
}
struct Declaration {
    package: String,
    requirement: String,
    bounds: Bounds,
    span: Range<usize>,
}
fn package(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && !name.ends_with('-')
        && name.bytes().any(|b| b.is_ascii_alphabetic())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn declaration(body: &str) -> Result<Declaration, String> {
    let mut library = false;
    let mut result = None;
    let mut offset = 0usize;
    for raw in body.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("--") {
            // The fixed source's field search is not a full Cabal parser. Never
            // silently accept a lookalike comment containing a dependency field.
            if trimmed.to_ascii_lowercase().contains("build-depends") {
                return invalid();
            }
            offset += raw.len();
            continue;
        }
        if line == "library" {
            if library {
                return invalid();
            }
            library = true;
        } else if !library {
            let (key, value) = line.split_once(':').ok_or(INVALID)?;
            if ![
                "cabal-version",
                "name",
                "version",
                "build-type",
                "license",
                "synopsis",
                "author",
                "maintainer",
            ]
            .contains(&key)
                || value.trim().is_empty()
                || value.to_ascii_lowercase().contains("build-depends")
            {
                return invalid();
            }
        } else if let Some(value) = line.strip_prefix("  build-depends: ") {
            if result.is_some() {
                return invalid();
            }
            let (pkg, range) = value.split_once(' ').ok_or(INVALID)?;
            if !package(pkg) || range.trim() != range || range.len() > 512 {
                return invalid();
            }
            let bounds = Bounds::parse(range).ok_or(INVALID)?;
            let start = offset + line.len() - range.len();
            result = Some(Declaration {
                package: pkg.to_owned(),
                requirement: range.to_owned(),
                bounds,
                span: start..start + range.len(),
            });
        } else if ![
            "  default-language: ",
            "  exposed-modules: ",
            "  hs-source-dirs: ",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
            || line.to_ascii_lowercase().contains("build-depends")
        {
            return invalid();
        }
        offset += raw.len();
    }
    result.ok_or_else(|| INVALID.into())
}
fn digest(body: &[u8]) -> String {
    format!("{:x}", Sha256::digest(body))
}
fn invalid<T>() -> Result<T, String> {
    Err(INVALID.into())
}
fn valid_base(raw: &str) -> bool {
    matches!(raw.len(), 40 | 64)
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.bytes().any(|b| b != b'0')
}
fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}
fn cabal(path: &str) -> bool {
    basename(path).to_ascii_lowercase().ends_with(".cabal")
}
fn path_valid(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && path.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.eq_ignore_ascii_case(".git")
                && !p.ends_with(['.', ' '])
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
fn project_marker(path: &str) -> bool {
    let n = basename(path).to_ascii_lowercase();
    matches!(
        n.as_str(),
        "cabal.project"
            | "cabal.project.local"
            | "cabal.project.freeze"
            | "stack.yaml"
            | "stack.yaml.lock"
    ) || n.ends_with(".cabal.freeze")
}

#[derive(Serialize)]
struct Release {
    version: String,
    registry_status: String,
    deprecated: bool,
    changelog: String,
    within_requirement: bool,
    selected_current: bool,
    reviewed_eligible: bool,
}
#[derive(Serialize)]
struct Candidate {
    version: String,
    new_value: String,
    update_type: &'static str,
    manifest: String,
    manifest_sha256: String,
}
#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    file: String,
    package: String,
    current_value: String,
    current_version: Option<String>,
    range_strategy: &'static str,
    files_sha256: String,
    metadata_sha256: String,
    response_fresh: bool,
    effective_minimum_release_age_seconds: u64,
    release_timestamps_available: bool,
    projection_complete: bool,
    outcome: &'static str,
    full_config_supported: bool,
    artifact_complete: bool,
    executable: bool,
    rows: Vec<Release>,
    candidates: Vec<Candidate>,
}

pub fn inspect(request: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        file,
        files,
        metadata,
        trusted,
    } = request;
    if schema != 1
        || !valid_base(&base)
        || trusted.base != base
        || metadata.base != base
        || file.contains('/')
        || !path_valid(&file)
        || !file.ends_with(".cabal")
        || files.is_empty()
        || files.len() > 512
        || !(EPOCH..=LAST_NOW).contains(&trusted.now)
        || !(EPOCH..=trusted.now).contains(&metadata.observed_at)
        || trusted.observed_at != metadata.observed_at
        || !matches!(trusted.range_strategy.as_str(), "auto" | "widen")
        || metadata.body.len() > 2 * 1024 * 1024
        || metadata.status != 200
    {
        return invalid();
    }
    let mut seen = BTreeMap::new();
    let mut total = 0usize;
    for (path, body) in &files {
        total = total.checked_add(body.len()).ok_or(INVALID)?;
        if total > 4 * 1024 * 1024
            || body.len() > 1024 * 1024
            || !path_valid(path)
            || project_marker(path)
            || (cabal(path) && path != &file)
        {
            return invalid();
        }
        for (prefix, is_file) in path
            .match_indices('/')
            .map(|(i, _)| (&path[..i], false))
            .chain(std::iter::once((path.as_str(), true)))
        {
            if let Some(previous) = seen.insert(prefix.to_ascii_lowercase(), (prefix, is_file))
                && (previous != (prefix, false) || is_file)
            {
                return invalid();
            }
        }
    }
    if digest(&serde_json::to_vec(&files).map_err(|_| INVALID)?) != trusted.files_sha256
        || digest(metadata.body.as_bytes()) != metadata.sha256
        || trusted.metadata_sha256 != metadata.sha256
    {
        return invalid();
    }
    let body = files.get(&file).ok_or(INVALID)?;
    let dep = declaration(body)?;
    if metadata.package != dep.package
        || trusted.package != dep.package
        || metadata.endpoint != format!("{ROOT}/{}.json", dep.package)
    {
        return invalid();
    }
    let Unique(raw) = serde_json::from_str::<Unique<true>>(&metadata.body).map_err(|_| INVALID)?;
    let raw = raw.as_object().filter(|m| m.len() <= 512).ok_or(INVALID)?;
    let mut versions = Vec::new();
    for (label, value) in raw {
        let version = Version::parse(label).ok_or(INVALID)?;
        let status = value
            .as_str()
            .filter(|s| matches!(*s, "normal" | "deprecated" | "unpreferred"))
            .ok_or(INVALID)?;
        versions.push((version, label, status));
    }
    versions.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let current = versions
        .iter()
        .rev()
        .find(|(v, _, status)| *status != "deprecated" && dep.bounds.contains(v))
        .or_else(|| {
            versions
                .iter()
                .rev()
                .find(|(v, _, _)| dep.bounds.contains(v))
        });
    let response_fresh = trusted.now - metadata.observed_at <= trusted.max_response_age_seconds;
    let minimum = if trusted.minimum_release_age_seconds == 0 {
        0
    } else {
        trusted
            .minimum_release_age_seconds
            .checked_add(trusted.minimum_release_age_buffer_seconds)
            .ok_or(INVALID)?
    };
    let no_age_evidence = minimum > 0 && trusted.timestamp_required;
    let complete = response_fresh && !no_age_evidence;
    let outcome = if !response_fresh {
        "stale_observation"
    } else if no_age_evidence {
        "missing_release_timestamps"
    } else if versions.is_empty() {
        "empty_catalog"
    } else if current.is_none() {
        "no_satisfying_current"
    } else {
        "reviewed"
    };
    let mut rows = Vec::with_capacity(versions.len());
    let mut best = [None, None];
    let mut labels = BTreeSet::new();
    for (version, label, status) in &versions {
        if !labels.insert(*label) {
            return invalid();
        }
        let eligible = complete
            && current.is_some_and(|(current, _, curstatus)| {
                version > current
                    && (!trusted.ignore_deprecated
                        || *curstatus == "deprecated"
                        || *status != "deprecated")
                    && !dep.bounds.contains(version)
            });
        if eligible {
            let (resolved, _, _) = current.ok_or(INVALID)?;
            let bucket = usize::from(!resolved.major_eq(version));
            best[bucket] = Some((version, *label));
        }
        rows.push(Release {
            version: (*label).to_owned(),
            registry_status: (*status).to_owned(),
            deprecated: *status == "deprecated",
            changelog: format!("{ROOT}/{}-{label}/changelog", dep.package),
            within_requirement: dep.bounds.contains(version),
            selected_current: current.is_some_and(|(v, _, _)| v == version),
            reviewed_eligible: eligible,
        });
    }
    let mut candidates = Vec::new();
    for (version, label) in best.into_iter().flatten() {
        let value = dep.bounds.widened(version).ok_or(INVALID)?;
        let mut manifest = body.clone();
        manifest.replace_range(dep.span.clone(), &value);
        let (resolved, _, _) = current.ok_or(INVALID)?;
        candidates.push(Candidate {
            version: label.to_owned(),
            new_value: value,
            update_type: version.kind(resolved),
            manifest_sha256: digest(manifest.as_bytes()),
            manifest,
        });
    }
    Ok(Report {
        schema,
        base,
        file,
        package: dep.package,
        current_value: dep.requirement,
        current_version: current.map(|(_, label, _)| (*label).to_owned()),
        range_strategy: "widen",
        files_sha256: trusted.files_sha256,
        metadata_sha256: metadata.sha256,
        response_fresh,
        effective_minimum_release_age_seconds: minimum,
        release_timestamps_available: false,
        projection_complete: complete,
        outcome,
        full_config_supported: false,
        artifact_complete: false,
        executable: false,
        rows,
        candidates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pvp_full_width_length_major_and_patch_are_distinct() {
        let a = Version::parse("1.1.0").unwrap();
        let b = Version::parse("1.10.0").unwrap();
        assert!(a < b);
        assert_eq!(b.kind(&a), "major");
        let a = Version::parse("1.2").unwrap();
        let b = Version::parse("1.2.0").unwrap();
        assert!(a < b);
        assert_eq!(b.kind(&a), "minor");
        let a = Version::parse("1.2.3.4").unwrap();
        let b = Version::parse("1.2.3.5").unwrap();
        assert_eq!(b.kind(&a), "patch");
        let bounds = Bounds::parse("<1.3 && >=1.2.0").unwrap();
        assert_eq!(
            bounds.widened(&Version::parse("2.0.0.0").unwrap()).unwrap(),
            ">=1.2.0 && <2.1"
        );
        assert!(Bounds::parse(">=1.2 && <1.3 || >=2.0 && <2.1").is_none());
        assert!(Version::parse("1.9007199254740992").is_none());
        assert!(
            Version::parse("1.9007199254740991")
                .unwrap()
                .next_major_bound()
                .is_none()
        );
    }
}
