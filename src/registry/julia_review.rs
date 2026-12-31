//! Read-only exact Julia General package metadata and constraint projection.
//! Both response bodies and the original supplied project are independently
//! bound; this does not grant lookup, package-manager or Git authority.
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, unique_map};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ops::Range;
use toml_edit::{ImDocument, Item};

const INVALID: &str = "invalid reviewed Julia General metadata";
const EPOCH: u64 = 946_684_800;
const LAST_NOW: u64 = 253_402_300_799;
const ROOT: &str = "https://juliaregistries.github.io/GeneralMetadata.jl/api";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    file: String,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::unique_json::object")]
    info: Observation,
    #[serde(deserialize_with = "crate::unique_json::object")]
    versions: Observation,
    #[serde(deserialize_with = "crate::unique_json::object")]
    trusted: Trusted,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    base: String,
    package: String,
    endpoint: String,
    status: u16,
    observed_at: u64,
    body: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    package: String,
    files_sha256: String,
    observations_sha256: String,
    now: u64,
    max_response_age_seconds: u64,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    timestamp_required: bool,
    ignore_deprecated: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    NotUpgrade,
    Deprecated,
    StaleObservation,
    MissingTimestamp,
    UnsupportedTimestamp,
    FutureRelease,
    ReleaseTooYoung,
    Eligible,
}

#[derive(Serialize)]
struct Row {
    version: String,
    deprecated: bool,
    published_at: Option<u64>,
    status: Status,
    reviewed_eligible: bool,
}

#[derive(Serialize)]
struct Candidate {
    version: String,
    manifest_requirement: String,
    update_type: &'static str,
    manifest_sha256: String,
    manifest: String,
}

#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    file: String,
    dep_name: String,
    package_name: String,
    current_value: String,
    current_version: String,
    current_release_present: bool,
    current_release_deprecated: bool,
    source_url: Option<String>,
    source_directory: Option<String>,
    files_sha256: String,
    observations_sha256: String,
    info_sha256: String,
    versions_sha256: String,
    response_fresh: bool,
    effective_minimum_release_age_seconds: u64,
    projection_complete: bool,
    full_config_supported: bool,
    artifact_complete: bool,
    executable: bool,
    rows: Vec<Row>,
    candidates: Vec<Candidate>,
}

fn invalid<T>() -> Result<T, String> {
    Err(INVALID.into())
}
fn digest(raw: &[u8]) -> String {
    format!("{:x}", Sha256::digest(raw))
}
fn valid_base(raw: &str) -> bool {
    matches!(raw.len(), 40 | 64)
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.bytes().any(|b| b != b'0')
}
fn uuid(raw: &str) -> bool {
    raw.len() == 36
        && raw.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn name(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 128
        && raw.as_bytes()[0].is_ascii_alphabetic()
        && raw.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
fn pin(raw: &str) -> Option<Version> {
    let (version, width) = numeric_pin(raw)?;
    (width == 3
        && [version.major, version.minor, version.patch]
            .into_iter()
            .all(|n| n < 1 << 53))
    .then_some(version)
}
fn portable_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.eq_ignore_ascii_case(".git")
                && !part.ends_with(['.', ' '])
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
fn project_file(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|n| {
        ["Project.toml", "JuliaProject.toml"]
            .iter()
            .any(|p| n.eq_ignore_ascii_case(p))
    })
}
fn manifest_file(path: &str) -> bool {
    let n = path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ["manifest.toml", "juliamanifest.toml"].contains(&n.as_str())
        || ((n.starts_with("manifest-v") || n.starts_with("juliamanifest-v"))
            && n.ends_with(".toml"))
}
struct Decl {
    name: String,
    uuid: String,
    requirement: String,
    prefix: &'static str,
    version: Version,
    span: Range<usize>,
}
fn declaration(body: &str) -> Result<Decl, String> {
    let doc = ImDocument::parse(body).map_err(|_| INVALID)?;
    let root = doc.as_table();
    // Restrict to one registered direct exact package and an optional Julia
    // runtime compatibility declaration. Other graph/registry sources are held.
    if root
        .iter()
        .any(|(k, _)| !["name", "uuid", "version", "authors", "deps", "compat"].contains(&k))
    {
        return invalid();
    }
    let deps = root
        .get("deps")
        .and_then(Item::as_table_like)
        .ok_or(INVALID)?;
    let compat = root
        .get("compat")
        .and_then(Item::as_table_like)
        .ok_or(INVALID)?;
    if deps.len() != 1 || !matches!(compat.len(), 1 | 2) {
        return invalid();
    }
    let (key, id) = deps.iter().next().ok_or(INVALID)?;
    let id = id.as_str().filter(|v| uuid(v)).ok_or(INVALID)?;
    if !name(key)
        || key == "julia"
        || [
            "Base64",
            "CRC32c",
            "Dates",
            "Distributed",
            "FileWatching",
            "Future",
            "InteractiveUtils",
            "Libdl",
            "LibGit2",
            "LinearAlgebra",
            "Logging",
            "Markdown",
            "Mmap",
            "Pkg",
            "Printf",
            "Profile",
            "Random",
            "REPL",
            "Serialization",
            "SharedArrays",
            "Sockets",
            "SparseArrays",
            "SuiteSparse",
            "Test",
            "Unicode",
            "UUIDs",
        ]
        .contains(&key)
    {
        return invalid();
    }
    if compat
        .iter()
        .any(|(k, v)| (k != key && k != "julia") || v.as_str().is_none())
    {
        return invalid();
    }
    let value = compat.get(key).ok_or(INVALID)?;
    let raw = value.as_str().ok_or(INVALID)?;
    let (prefix, version) = raw
        .strip_prefix("= ")
        .map(|v| ("= ", v))
        .or_else(|| raw.strip_prefix('=').map(|v| ("=", v)))
        .ok_or(INVALID)?;
    let version = pin(version).ok_or(INVALID)?;
    let span = value.span().ok_or(INVALID)?;
    if span.len() != raw.len() + 2 || body.get(span.start + 1..span.end - 1) != Some(raw) {
        return invalid();
    }
    Ok(Decl {
        name: key.to_owned(),
        uuid: id.to_owned(),
        requirement: raw.to_owned(),
        prefix,
        version,
        span: span.start + 1..span.end - 1,
    })
}
fn bound(
    obs: &Observation,
    base: &str,
    package: &str,
    endpoint: &str,
    now: u64,
    limit: usize,
) -> bool {
    obs.base == base
        && obs.package == package
        && obs.endpoint == endpoint
        && obs.status == 200
        && (EPOCH..=now).contains(&obs.observed_at)
        && obs.body.len() <= limit
        && digest(obs.body.as_bytes()) == obs.sha256
}
fn source(value: &Value, field: &str) -> Result<Option<String>, String> {
    let Some(v) = value.get(field) else {
        return Ok(None);
    };
    let s = v
        .as_str()
        .filter(|s| s.len() <= 1024 && !s.chars().any(char::is_control))
        .ok_or(INVALID)?;
    if s.is_empty() {
        return Ok(None);
    }
    if field == "repo" {
        let u = url::Url::parse(s).map_err(|_| INVALID)?;
        if u.scheme() != "https"
            || u.host_str().is_none()
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
        {
            return invalid();
        }
    } else if !portable_path(s) {
        return invalid();
    }
    Ok(Some(s.to_owned()))
}
fn timestamp(raw: &str) -> Option<u64> {
    let raw = raw
        .strip_suffix(".000Z")
        .or_else(|| raw.strip_suffix('Z'))?;
    if raw.len() != 19
        || !raw.is_ascii()
        || &raw[4..5] != "-"
        || &raw[7..8] != "-"
        || &raw[10..11] != "T"
        || &raw[13..14] != ":"
        || &raw[16..17] != ":"
    {
        return None;
    }
    let number = |a: usize, b: usize| -> Option<u64> {
        let part = raw.get(a..b)?;
        part.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        part.parse().ok()
    };
    super::gradle::reviewed_utc_epoch([
        number(0, 4)?,
        number(5, 7)?,
        number(8, 10)?,
        number(11, 13)?,
        number(14, 16)?,
        number(17, 19)?,
    ])
}

pub fn inspect(request: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        file,
        files,
        info,
        versions,
        trusted,
    } = request;
    if schema != 1
        || !valid_base(&base)
        || trusted.base != base
        || !matches!(file.as_str(), "Project.toml" | "JuliaProject.toml")
        || files.is_empty()
        || files.len() > 512
        || !(EPOCH..=LAST_NOW).contains(&trusted.now)
    {
        return invalid();
    }
    let mut folded = BTreeMap::new();
    let mut total = 0usize;
    for (path, body) in &files {
        total = total.checked_add(body.len()).ok_or(INVALID)?;
        if total > 4 * 1024 * 1024
            || body.len() > 1024 * 1024
            || !portable_path(path)
            || manifest_file(path)
            || (project_file(path) && path != &file)
        {
            return invalid();
        }
        for (prefix, is_file) in path
            .match_indices('/')
            .map(|(i, _)| (&path[..i], false))
            .chain(std::iter::once((path.as_str(), true)))
        {
            if let Some(previous) = folded.insert(prefix.to_ascii_lowercase(), (prefix, is_file))
                && (previous != (prefix, false) || is_file)
            {
                return invalid();
            }
        }
    }
    if digest(&serde_json::to_vec(&files).map_err(|_| INVALID)?) != trusted.files_sha256 {
        return invalid();
    }
    let body = files.get(&file).ok_or(INVALID)?;
    let dep = declaration(body)?;
    let package = format!("{}={}", dep.name, dep.uuid);
    let endpoint = format!("{ROOT}/{}", dep.name);
    if trusted.package != package
        || !bound(
            &info,
            &base,
            &package,
            &format!("{endpoint}/info.json"),
            trusted.now,
            128 * 1024,
        )
        || !bound(
            &versions,
            &base,
            &package,
            &format!("{endpoint}/versions.json"),
            trusted.now,
            2 * 1024 * 1024,
        )
    {
        return invalid();
    }
    let receipt = [
        (
            &info.package,
            &info.endpoint,
            info.status,
            info.observed_at,
            &info.sha256,
        ),
        (
            &versions.package,
            &versions.endpoint,
            versions.status,
            versions.observed_at,
            &versions.sha256,
        ),
    ];
    if digest(&serde_json::to_vec(&receipt).map_err(|_| INVALID)?) != trusted.observations_sha256 {
        return invalid();
    }
    let Unique(info_json) =
        serde_json::from_str::<Unique<true>>(&info.body).map_err(|_| INVALID)?;
    let actual_uuid = info_json
        .get("uuid")
        .and_then(Value::as_str)
        .filter(|v| uuid(v))
        .ok_or(INVALID)?;
    if !actual_uuid.eq_ignore_ascii_case(&dep.uuid) {
        return invalid();
    }
    let source_url = source(&info_json, "repo")?;
    let source_directory = source(&info_json, "subdir")?;
    let Unique(metadata) =
        serde_json::from_str::<Unique<true>>(&versions.body).map_err(|_| INVALID)?;
    let metadata = metadata
        .as_object()
        .filter(|o| !o.is_empty() && o.len() <= 512)
        .ok_or(INVALID)?;
    let mut entries = Vec::new();
    for (label, data) in metadata {
        let version = pin(label).ok_or(INVALID)?;
        let fields = data.as_object().ok_or(INVALID)?;
        let deprecated = fields
            .get("yanked")
            .map(|v| v.as_str().map(|s| !s.is_empty()).ok_or(INVALID))
            .transpose()?
            .unwrap_or(false);
        let registered = fields
            .get("registered")
            .map(|v| v.as_str().ok_or(INVALID))
            .transpose()?;
        entries.push((version, label, deprecated, registered));
    }
    entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let current = entries.iter().find(|(v, _, _, _)| v == &dep.version);
    let current_release_present = current.is_some();
    let current_release_deprecated = current.is_some_and(|(_, _, deprecated, _)| *deprecated);
    let response_fresh = [info.observed_at, versions.observed_at]
        .into_iter()
        .all(|t| trusted.now - t <= trusted.max_response_age_seconds);
    let effective = if trusted.minimum_release_age_seconds == 0 {
        0
    } else {
        trusted
            .minimum_release_age_seconds
            .checked_add(trusted.minimum_release_age_buffer_seconds)
            .ok_or(INVALID)?
    };
    let mut complete = response_fresh;
    let mut rows = Vec::with_capacity(entries.len());
    let mut winners = [None, None];
    for (version, label, deprecated, registered) in entries {
        let time = registered
            .and_then(timestamp)
            .filter(|t| *t > EPOCH && u128::from(*t) < u128::from(trusted.now) + 86400);
        let (status, known) = if !response_fresh {
            (Status::StaleObservation, false)
        } else if registered.is_some() && time.is_none() {
            (Status::UnsupportedTimestamp, false)
        } else if time.is_some_and(|t| t > versions.observed_at || t > trusted.now) {
            (Status::FutureRelease, false)
        } else if version <= dep.version {
            (Status::NotUpgrade, true)
        } else if trusted.ignore_deprecated
            && current_release_present
            && !current_release_deprecated
            && deprecated
        {
            (Status::Deprecated, true)
        } else if time.is_some_and(|t| trusted.now - t < effective) {
            (Status::ReleaseTooYoung, true)
        } else if effective > 0 && trusted.timestamp_required && time.is_none() {
            (Status::MissingTimestamp, false)
        } else {
            (Status::Eligible, true)
        };
        complete &= known;
        if status == Status::Eligible {
            let bucket = usize::from(version.major != dep.version.major);
            winners[bucket] = Some(version.clone());
        }
        rows.push(Row {
            version: label.to_owned(),
            deprecated,
            published_at: time,
            status,
            reviewed_eligible: false,
        });
    }
    let mut candidates = Vec::new();
    if complete {
        for row in &mut rows {
            row.reviewed_eligible = row.status == Status::Eligible;
        }
        for version in winners.into_iter().flatten() {
            let manifest_requirement = format!("{}{version}", dep.prefix);
            let mut manifest = body.clone();
            manifest.replace_range(dep.span.clone(), &manifest_requirement);
            let update_type = if version.major != dep.version.major {
                "major"
            } else if version.minor != dep.version.minor {
                "minor"
            } else {
                "patch"
            };
            candidates.push(Candidate {
                version: version.to_string(),
                manifest_requirement,
                update_type,
                manifest_sha256: digest(manifest.as_bytes()),
                manifest,
            });
        }
    }
    Ok(Report {
        schema,
        base,
        file,
        dep_name: dep.name,
        package_name: package,
        current_value: dep.requirement,
        current_version: dep.version.to_string(),
        current_release_present,
        current_release_deprecated,
        source_url,
        source_directory,
        files_sha256: trusted.files_sha256,
        observations_sha256: trusted.observations_sha256,
        info_sha256: info.sha256,
        versions_sha256: versions.sha256,
        response_fresh,
        effective_minimum_release_age_seconds: effective,
        projection_complete: complete,
        full_config_supported: false,
        artifact_complete: false,
        executable: false,
        rows,
        candidates,
    })
}
