//! Finite original go.mod language-floor and separate toolchain review.
//! Caller-attested metadata only; no Go execution, solver, lock or write authority.
use crate::planner::numeric_pin;
use crate::unique_json::unique_map;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
const INVALID: &str = "invalid reviewed Go directive metadata";
const REGISTRY: &str = "https://raw.githubusercontent.com/golang/website";
const ENDPOINT: &str =
    "https://raw.githubusercontent.com/golang/website/HEAD/internal/history/release.go";
const EPOCH: u64 = 946_684_800;
const LAST_NOW: u64 = 253_402_300_799;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    file: String,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::unique_json::object")]
    observation: Observation,
    #[serde(deserialize_with = "crate::unique_json::object")]
    trusted: Trusted,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    base: String,
    package: String,
    registry: String,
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
    observation_sha256: String,
    now: u64,
    max_response_age_seconds: u64,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    range_strategy: String,
}
fn invalid<T>() -> Result<T, String> {
    Err(INVALID.into())
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn valid_base(raw: &str) -> bool {
    matches!(raw.len(), 40 | 64)
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.bytes().any(|b| b != b'0')
}
fn canonical(raw: &str, width: std::ops::RangeInclusive<usize>) -> Option<(Version, usize)> {
    let (v, n) = numeric_pin(raw)?;
    (width.contains(&n)
        && [v.major, v.minor, v.patch]
            .into_iter()
            .all(|n| n < (1 << 53)))
    .then_some((v, n))
}
fn number(raw: &str) -> Option<u64> {
    if raw.is_empty()
        || raw.len() > 16
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    raw.parse::<u64>().ok().filter(|n| *n < (1 << 53))
}
fn triple(raw: &str, field: &str) -> Option<[u64; 3]> {
    let inner = raw.strip_prefix(field)?.strip_suffix("},")?;
    let mut fields = inner.split(", ");
    let value = [
        number(fields.next()?)?,
        number(fields.next()?)?,
        number(fields.next()?)?,
    ];
    fields.next().is_none().then_some(value)
}
#[derive(Clone)]
struct Release {
    version: Version,
    time: u64,
}
fn releases(body: &str) -> Result<(Vec<Release>, usize), String> {
    // A closed finite record grammar, not the entire Go website implementation.
    // Never run or evaluate the supplied Go source. Unknown row fields hold.
    let mut lines = body.lines();
    if lines.next() != Some("package history") {
        return invalid();
    }
    let mut header = lines.next().ok_or(INVALID)?;
    while header.is_empty() {
        header = lines.next().ok_or(INVALID)?;
    }
    if header != "var Releases = []*Release{" {
        return invalid();
    }
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut future = 0usize;
    loop {
        let line = lines.next().ok_or(INVALID)?;
        if line == "}" {
            break;
        }
        if line != "\t{" || entries.len() + future >= 4096 {
            return invalid();
        }
        let version =
            triple(lines.next().ok_or(INVALID)?, "\t\tVersion: Version{").ok_or(INVALID)?;
        let version = Version::new(version[0], version[1], version[2]);
        if !seen.insert(version.clone()) {
            return invalid();
        }
        let mut next = lines.next().ok_or(INVALID)?;
        let date = if next.starts_with("\t\tDate: Date{") {
            let d = triple(next, "\t\tDate: Date{").ok_or(INVALID)?;
            next = lines.next().ok_or(INVALID)?;
            Some(
                super::gradle::reviewed_utc_epoch([d[0], d[1], d[2], 0, 0, 0])
                    .filter(|t| *t > EPOCH)
                    .ok_or(INVALID)?,
            )
        } else {
            None
        };
        if next == "\t\tFuture: true," {
            future += 1;
            next = lines.next().ok_or(INVALID)?;
        } else {
            entries.push(Release {
                version,
                time: date.ok_or(INVALID)?,
            });
        }
        if next != "\t}," {
            return invalid();
        }
    }
    if lines.any(|s| !s.trim().is_empty()) || entries.is_empty() {
        return invalid();
    }
    entries.sort_by(|a, b| a.version.cmp(&b.version));
    Ok((entries, future))
}
fn portable(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && path.split('/').all(|p| {
            !p.is_empty()
                && !matches!(p, "." | "..")
                && !p.eq_ignore_ascii_case(".git")
                && !p.ends_with(['.', ' '])
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
fn scope(files: &BTreeMap<String, String>, file: &str) -> Result<(), String> {
    if file != "go.mod" || files.is_empty() || files.len() > 512 {
        return invalid();
    }
    let mut folded = BTreeMap::new();
    let mut total = 0usize;
    for (path, body) in files {
        total = total.checked_add(body.len()).ok_or(INVALID)?;
        let base = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        if total > 4 * 1024 * 1024
            || body.len() > 1024 * 1024
            || !portable(path)
            || (matches!(base.as_str(), "go.mod" | "go.sum") && path != base.as_str())
            || matches!(
                base.as_str(),
                "go.work" | "go.work.sum" | ".go-version" | ".goenv"
            )
            || path.split('/').any(|p| p.eq_ignore_ascii_case("vendor"))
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
    Ok(())
}
fn module(raw: &str) -> bool {
    raw.len() <= 256
        && raw.contains('/')
        && raw.split('/').all(|p| {
            !p.is_empty()
                && !matches!(p, "." | "..")
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
struct Decl<'a> {
    raw: &'a str,
    span: Range<usize>,
    version: Version,
    width: usize,
}
fn decl<'a>(raw: &'a str, span: Range<usize>, floor: bool) -> Result<Decl<'a>, String> {
    let (version, width) = canonical(raw, if floor { 2..=3 } else { 3..=3 }).ok_or(INVALID)?;
    if version.major != 1 {
        return invalid();
    }
    Ok(Decl {
        raw,
        span,
        version,
        width,
    })
}
struct Manifest<'a> {
    floor: Decl<'a>,
    toolchain: Option<Decl<'a>>,
}
fn manifest(body: &str) -> Result<Manifest<'_>, String> {
    let mut floor = None;
    let mut toolchain = None;
    let mut module_seen = false;
    let mut offset = 0usize;
    let mut requires = BTreeSet::new();
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim();
        let start = offset + line.len() - line.trim_start().len();
        offset += line.len();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        if let Some(value) = trimmed.strip_prefix("module ") {
            if module_seen || !module(value) {
                return invalid();
            }
            module_seen = true;
            continue;
        }
        if let Some(raw) = trimmed.strip_prefix("go ") {
            if floor.is_some() {
                return invalid();
            }
            floor = Some(decl(raw, start + 3..start + 3 + raw.len(), true)?);
            continue;
        }
        if let Some(raw) = trimmed.strip_prefix("toolchain go") {
            if toolchain.is_some() {
                return invalid();
            }
            toolchain = Some(decl(raw, start + 12..start + 12 + raw.len(), false)?);
            continue;
        }
        if let Some(value) = trimmed.strip_prefix("require ") {
            let value = value.strip_suffix(" // indirect").unwrap_or(value);
            let (pkg, ver) = value.split_once(' ').ok_or(INVALID)?;
            if !module(pkg)
                || !requires.insert(pkg)
                || canonical(ver.strip_prefix('v').ok_or(INVALID)?, 3..=3).is_none()
            {
                return invalid();
            }
            continue;
        }
        return invalid();
    }
    let floor = floor.ok_or(INVALID)?;
    if !module_seen
        || toolchain
            .as_ref()
            .is_some_and(|d| d.version < floor.version)
    {
        return invalid();
    }
    Ok(Manifest { floor, toolchain })
}
fn floor_matches(version: &Version, floor: &Version) -> bool {
    version.major == floor.major && version >= floor
}
fn current(d: &Decl<'_>, entries: &[Release], floor: bool, strategy: &str) -> Option<Version> {
    if d.width == 3 && entries.iter().any(|r| r.version == d.version) {
        return Some(d.version.clone());
    }
    let matched = |r: &&Release| {
        if floor {
            floor_matches(&r.version, &d.version)
        } else {
            r.version == d.version
        }
    };
    // Sorted exact finite catalog. One matching release wins both strategies.
    let mut allowed = entries.iter().filter(matched);
    let first = allowed.next();
    let chosen = if strategy == "bump" {
        first
    } else {
        allowed.next_back().or(first)
    };
    chosen
        .map(|r| r.version.clone())
        .or_else(|| (strategy == "replace" && d.width == 3).then(|| d.version.clone()))
}
fn kind(current: &Version, next: &Version) -> &'static str {
    if current.major != next.major {
        "major"
    } else if current.minor != next.minor {
        "minor"
    } else {
        "patch"
    }
}
fn new_value(d: &Decl<'_>, next: &Version, floor: bool, strategy: &str) -> String {
    if !floor {
        return next.to_string();
    }
    if strategy == "replace" && floor_matches(next, &d.version) {
        return d.raw.to_owned();
    }
    if strategy == "bump" && (next.major, next.minor) < (1, 20) {
        format!("{}.{}", next.major, next.minor)
    } else {
        next.to_string()
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    StaleObservation,
    UnresolvedCurrent,
    NotUpgrade,
    MajorIncrementLimit,
    FutureRelease,
    ReleaseTooYoung,
    Eligible,
}
#[derive(Serialize)]
struct Row {
    version: String,
    published_at: u64,
    status: Status,
}
#[derive(Serialize)]
struct Candidate {
    selected_version: String,
    new_value: String,
    update_type: &'static str,
    published_at: u64,
    source_scope: &'static str,
    manifest_preview: Option<String>,
    manifest_preview_sha256: Option<String>,
    non_target_bytes_preserved: bool,
}
#[derive(Serialize)]
struct Lane {
    dep_name: &'static str,
    datasource: &'static str,
    dep_type: &'static str,
    versioning: &'static str,
    current_value: String,
    lookup_current: Option<String>,
    lookup_current_present: bool,
    scope_complete: bool,
    skip_reason: Option<&'static str>,
    rows: Vec<Row>,
    proposals: Vec<Candidate>,
}
struct Policy {
    fresh: bool,
    observed_at: u64,
    now: u64,
    effective: u64,
}
fn lane(
    body: &str,
    d: &Decl<'_>,
    other: Option<&Decl<'_>>,
    floor: bool,
    entries: &[Release],
    strategy: &str,
    p: &Policy,
) -> Lane {
    let current = current(d, entries, floor, strategy);
    let mut complete = p.fresh && current.is_some();
    let mut winners = [None::<&Release>; 2];
    let mut rows = Vec::with_capacity(entries.len());
    for r in entries {
        let status = if !p.fresh {
            Status::StaleObservation
        } else if let Some(c) = &current {
            if r.version <= *c {
                Status::NotUpgrade
            } else if r.version.major.saturating_sub(c.major) > 500 {
                Status::MajorIncrementLimit
            } else if r.time > p.observed_at || r.time > p.now {
                complete = false;
                Status::FutureRelease
            } else if p.now - r.time < p.effective {
                complete = false;
                Status::ReleaseTooYoung
            } else {
                Status::Eligible
            }
        } else {
            Status::UnresolvedCurrent
        };
        if status == Status::Eligible
            && let Some(c) = &current
        {
            winners[usize::from(c.major != r.version.major)] = Some(r);
        }
        rows.push(Row {
            version: r.version.to_string(),
            published_at: r.time,
            status,
        });
    }
    let mut proposals = Vec::new();
    if let Some(c) = &current {
        for r in winners.into_iter().flatten() {
            let value = new_value(d, &r.version, floor, strategy);
            if value == d.raw {
                continue;
            }
            let hold = if r.version.major != 1 {
                Some("source_major_rewrite_held")
            } else if floor
                && other.is_some_and(|toolchain| {
                    canonical(&value, 2..=3).is_none_or(|(v, _)| v > toolchain.version)
                })
            {
                Some("separate_toolchain_below_proposed_floor")
            } else {
                None
            };
            let preview = if hold.is_none() {
                let mut text = body.to_owned();
                text.replace_range(d.span.clone(), &value);
                Some(text)
            } else {
                complete = false;
                None
            };
            proposals.push(Candidate {
                selected_version: r.version.to_string(),
                new_value: value,
                update_type: kind(c, &r.version),
                published_at: r.time,
                source_scope: hold.unwrap_or("exact_span_read_only"),
                manifest_preview_sha256: preview.as_ref().map(|s| digest(s.as_bytes())),
                non_target_bytes_preserved: preview.is_some(),
                manifest_preview: preview,
            });
        }
    }
    Lane {
        dep_name: "go",
        datasource: "golang-version",
        dep_type: if floor { "golang" } else { "toolchain" },
        versioning: if floor { "go-mod-directive" } else { "semver" },
        current_value: d.raw.to_owned(),
        lookup_current: current.as_ref().map(ToString::to_string),
        lookup_current_present: current
            .as_ref()
            .is_some_and(|c| entries.iter().any(|r| &r.version == c)),
        scope_complete: complete,
        skip_reason: current.is_none().then_some("invalid-value"),
        rows,
        proposals,
    }
}
#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    file: String,
    endpoint: &'static str,
    source_url: &'static str,
    cache_key: &'static str,
    files_sha256: String,
    observation_sha256: String,
    response_sha256: String,
    response_fresh: bool,
    effective_minimum_release_age_seconds: u64,
    filtered_future_records: usize,
    range_strategy: &'static str,
    floor_constraint: String,
    toolchain_constraint: Option<String>,
    source_crlf_normalization_boundary: bool,
    current_go_sum_present: bool,
    scope_complete: bool,
    full_config_supported: bool,
    artifact_complete: bool,
    actual_runtime_verified: bool,
    executable: bool,
    lanes: Vec<Lane>,
}
pub fn inspect(r: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        file,
        files,
        observation: o,
        trusted: t,
    } = r;
    if schema != 1
        || !valid_base(&base)
        || o.base != base
        || t.base != base
        || o.package != "go"
        || t.package != "go"
        || o.registry != REGISTRY
        || o.endpoint != ENDPOINT
        || o.status != 200
        || o.body.len() > 2 * 1024 * 1024
        || !(EPOCH..=LAST_NOW).contains(&t.now)
        || o.observed_at < EPOCH
        || o.observed_at > t.now
        || digest(o.body.as_bytes()) != o.sha256
    {
        return invalid();
    }
    let strategy = match t.range_strategy.as_str() {
        "auto" | "replace" => "replace",
        "bump" => "bump",
        _ => return invalid(),
    };
    scope(&files, &file)?;
    let files_hash = digest(&serde_json::to_vec(&files).map_err(|_| INVALID)?);
    let observation_hash = digest(
        &serde_json::to_vec(&(
            &o.base,
            &o.package,
            &o.registry,
            &o.endpoint,
            o.status,
            o.observed_at,
            &o.sha256,
        ))
        .map_err(|_| INVALID)?,
    );
    if files_hash != t.files_sha256 || observation_hash != t.observation_sha256 {
        return invalid();
    }
    let body = files.get(&file).ok_or(INVALID)?;
    let m = manifest(body)?;
    let (entries, future) = releases(&o.body)?;
    let effective = if t.minimum_release_age_seconds == 0 {
        0
    } else {
        t.minimum_release_age_seconds
            .checked_add(t.minimum_release_age_buffer_seconds)
            .ok_or(INVALID)?
    };
    let p = Policy {
        fresh: t.now - o.observed_at <= t.max_response_age_seconds,
        observed_at: o.observed_at,
        now: t.now,
        effective,
    };
    let mut lanes = vec![lane(
        body,
        &m.floor,
        m.toolchain.as_ref(),
        true,
        &entries,
        strategy,
        &p,
    )];
    if let Some(toolchain) = &m.toolchain {
        lanes.push(lane(body, toolchain, None, false, &entries, strategy, &p));
    }
    Ok(Report {
        schema: 1,
        base,
        file,
        endpoint: ENDPOINT,
        source_url: "https://github.com/golang/go",
        cache_key: REGISTRY,
        files_sha256: files_hash,
        observation_sha256: observation_hash,
        response_sha256: o.sha256,
        response_fresh: p.fresh,
        effective_minimum_release_age_seconds: effective,
        filtered_future_records: future,
        range_strategy: strategy,
        floor_constraint: format!("<={}.{}.x", m.floor.version.major, m.floor.version.minor),
        toolchain_constraint: m.toolchain.map(|d| d.raw.to_owned()),
        source_crlf_normalization_boundary: body.contains("\r\n"),
        current_go_sum_present: files.contains_key("go.sum"),
        scope_complete: lanes.iter().all(|l| l.scope_complete),
        full_config_supported: false,
        artifact_complete: false,
        actual_runtime_verified: false,
        executable: false,
        lanes,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn floor_literal_differs_from_rank_and_toolchain() {
        let d = decl("1.16", 0..4, true).unwrap();
        let target = Version::new(1, 19, 5);
        assert!(floor_matches(&target, &d.version));
        assert_eq!(new_value(&d, &target, true, "bump"), "1.19");
        assert_eq!(new_value(&d, &target, true, "replace"), "1.16");
        assert_eq!(
            new_value(&d, &Version::new(1, 20, 0), true, "bump"),
            "1.20.0"
        );
        assert!(manifest("module example.invalid/root\ngo 1.20\ngo 1.21\n").is_err());
        let body = "module example.invalid/root\r\ngo 1.20\r\ntoolchain go1.21.2\r\n";
        let m = manifest(body).unwrap();
        assert_eq!(&body[m.floor.span], "1.20");
        let d = m.toolchain.unwrap();
        assert_eq!(&body[d.span], "1.21.2");
    }
}
