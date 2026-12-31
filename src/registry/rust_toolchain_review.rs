//! Exact finite Rust toolchain channel review from a caller-attested canonical
//! official manifests.txt response. No rustup invocation, tool installation,
//! live network, Cargo resolution or publication authority.
use crate::planner::numeric_pin;
use crate::unique_json::unique_map;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, ops::Range};
use toml_edit::ImDocument;

const INVALID: &str = "invalid reviewed Rust toolchain channel metadata";
const ENDPOINT: &str = "https://static.rust-lang.org/manifests.txt";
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
    ignore_unstable: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Stable,
    Beta,
    Nightly,
    Version {
        major: u64,
        minor: u64,
        patch: Option<u64>,
        beta: Option<Option<u64>>,
    },
    DatedNightly([u64; 3]),
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Spec {
    kind: Kind,
    host: Option<String>,
}
#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
enum Rank {
    Version(u64, u64, u64, bool, u64),
    Nightly([u64; 3]),
}
impl Spec {
    fn single(&self) -> bool {
        matches!(
            self.kind,
            Kind::DatedNightly(_)
                | Kind::Version {
                    patch: Some(_),
                    beta: None | Some(Some(_)),
                    ..
                }
        )
    }
    fn stable(&self) -> bool {
        matches!(
            self.kind,
            Kind::Version {
                patch: Some(_),
                beta: None,
                ..
            }
        )
    }
    fn nightly(&self) -> bool {
        matches!(self.kind, Kind::Nightly | Kind::DatedNightly(_))
    }
    fn rank(&self) -> Option<Rank> {
        match self.kind {
            Kind::Version {
                major,
                minor,
                patch,
                beta,
            } => Some(Rank::Version(
                major,
                minor,
                patch.unwrap_or(0),
                beta.is_none(),
                beta.flatten().unwrap_or(0),
            )),
            Kind::DatedNightly(day) => Some(Rank::Nightly(day)),
            _ => None,
        }
    }
    fn components(&self) -> (u64, Option<u64>, Option<u64>) {
        match self.kind {
            Kind::Version {
                major,
                minor,
                patch,
                ..
            } => (major, Some(minor), patch),
            Kind::DatedNightly(day) => (u64::from(day >= [2015, 5, 15]), None, None),
            _ => (1, None, None),
        }
    }
    fn compatible(&self, other: &Self) -> bool {
        self.host == other.host && self.nightly() == other.nightly()
    }
    // The pinned matcher treats even a dated nightly declaration as a nightly
    // matching relation. Exact current presence has separate precedence.
    fn matches(&self, range: &Self) -> bool {
        match (self.kind, range.kind) {
            (Kind::DatedNightly(_), Kind::Nightly | Kind::DatedNightly(_)) => true,
            (
                Kind::Version {
                    patch: Some(_),
                    beta: None,
                    ..
                },
                Kind::Stable,
            ) => true,
            (Kind::Version { beta: Some(_), .. }, Kind::Beta) => true,
            (
                Kind::Version {
                    major,
                    minor,
                    patch,
                    beta,
                },
                Kind::Version {
                    major: a,
                    minor: b,
                    patch: c,
                    beta: d,
                },
            ) => {
                major == a
                    && minor == b
                    && (c.is_none()
                        || (patch == c
                            && match d {
                                None => beta.is_none(),
                                Some(None) => beta.is_some(),
                                Some(Some(n)) => beta == Some(Some(n)),
                            }))
            }
            _ => false,
        }
    }
    fn replace_value(&self, new: &Self, label: &str, current: &str) -> String {
        match (self.kind, new.kind) {
            (Kind::Stable | Kind::Beta | Kind::Nightly, _) => current.to_owned(),
            (Kind::Version { patch: None, .. }, Kind::Version { major, minor, .. }) => {
                format!("{major}.{minor}")
            }
            (
                Kind::Version {
                    beta: Some(None), ..
                },
                Kind::Version {
                    major,
                    minor,
                    patch,
                    ..
                },
            ) => format!("{major}.{minor}.{}-beta", patch.unwrap_or(0)),
            _ => label.to_owned(),
        }
    }
    fn constraint(&self, raw: &str) -> Option<String> {
        (self.host.is_none() && matches!(self.kind, Kind::Version { beta: None, .. }))
            .then(|| raw.to_owned())
    }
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
fn number(raw: &str) -> Option<u64> {
    if raw.is_empty()
        || raw.len() > 16
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    raw.parse::<u64>().ok().filter(|n| *n < 1 << 53)
}
fn day(raw: &str) -> Option<([u64; 3], u64)> {
    if raw.len() != 10 || !raw.is_ascii() || &raw[4..5] != "-" || &raw[7..8] != "-" {
        return None;
    }
    let val = |r: Range<usize>| {
        raw.get(r)
            .filter(|p| p.bytes().all(|b| b.is_ascii_digit()))?
            .parse::<u64>()
            .ok()
    };
    let d = [val(0..4)?, val(5..7)?, val(8..10)?];
    let t = super::gradle::reviewed_utc_epoch([d[0], d[1], d[2], 0, 0, 0])?;
    (t > EPOCH).then_some((d, t))
}
fn host(raw: &str) -> Option<String> {
    if raw.len() > 128
        || !raw.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        || raw.split('-').count() < 3
        || !raw.split('-').all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
    {
        return None;
    }
    Some(raw.to_owned())
}
fn spec(raw: &str) -> Option<Spec> {
    if raw.len() > 160 || !raw.is_ascii() {
        return None;
    }
    for (prefix, kind) in [
        ("stable", Kind::Stable),
        ("beta", Kind::Beta),
        ("nightly", Kind::Nightly),
    ] {
        if raw == prefix {
            return Some(Spec { kind, host: None });
        }
        if let Some(rest) = raw.strip_prefix(prefix).and_then(|r| r.strip_prefix('-')) {
            if kind == Kind::Nightly && rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                let (d, _) = day(rest.get(..10)?)?;
                let h = if rest.len() == 10 {
                    None
                } else {
                    Some(host(rest[10..].strip_prefix('-')?)?)
                };
                return Some(Spec {
                    kind: Kind::DatedNightly(d),
                    host: h,
                });
            }
            return Some(Spec {
                kind,
                host: Some(host(rest)?),
            });
        }
    }
    let (core, rest) = raw
        .split_once('-')
        .map_or((raw, None), |(a, b)| (a, Some(b)));
    let (v, width) = numeric_pin(core)?;
    if !matches!(width, 2 | 3)
        || [v.major, v.minor, v.patch]
            .into_iter()
            .any(|n| n >= 1 << 53)
    {
        return None;
    }
    let mut beta = None;
    let mut h = None;
    if let Some(rest) = rest {
        if rest == "beta" {
            beta = Some(None);
        } else if let Some(tail) = rest.strip_prefix("beta.") {
            let (n, tail) = tail
                .split_once('-')
                .map_or((tail, None), |(a, b)| (a, Some(b)));
            beta = Some(Some(number(n)?));
            if let Some(tail) = tail {
                h = Some(host(tail)?);
            }
        } else if let Some(tail) = rest.strip_prefix("beta-") {
            beta = Some(None);
            h = Some(host(tail)?);
        } else {
            h = Some(host(rest)?);
        }
    }
    if width == 2 && beta.is_some() {
        return None;
    }
    Some(Spec {
        kind: Kind::Version {
            major: v.major,
            minor: v.minor,
            patch: (width == 3).then_some(v.patch),
            beta,
        },
        host: h,
    })
}
struct Decl<'a> {
    raw: &'a str,
    span: Range<usize>,
    spec: Spec,
}
fn declaration<'a>(file: &str, body: &'a str) -> Result<Decl<'a>, String> {
    let parsed = ImDocument::parse(body);
    if let Ok(doc) = parsed {
        let root = doc.as_table();
        if root.len() != 1 {
            return invalid();
        }
        let table = root
            .get("toolchain")
            .and_then(toml_edit::Item::as_table_like)
            .ok_or(INVALID)?;
        if table
            .iter()
            .any(|(key, _)| !["channel", "components", "targets", "profile"].contains(&key))
        {
            return invalid();
        }
        for key in ["components", "targets"] {
            if let Some(item) = table.get(key)
                && !item.as_array().is_some_and(|a| {
                    a.iter().all(|v| {
                        v.as_str().is_some_and(|s| {
                            !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
                        })
                    })
                })
            {
                return invalid();
            }
        }
        if let Some(item) = table.get("profile")
            && !item
                .as_str()
                .is_some_and(|s| matches!(s, "minimal" | "default" | "complete"))
        {
            return invalid();
        }
        let item = table.get("channel").ok_or(INVALID)?;
        let value = item.as_str().ok_or(INVALID)?;
        let outer = item.span().ok_or(INVALID)?;
        if outer.len() != value.len() + 2 || body.get(outer.start + 1..outer.end - 1) != Some(value)
        {
            return invalid();
        }
        let span = outer.start + 1..outer.end - 1;
        let raw = body.get(span.clone()).ok_or(INVALID)?;
        return Ok(Decl {
            raw,
            span,
            spec: spec(raw).ok_or(INVALID)?,
        });
    }
    if file != "rust-toolchain" {
        return invalid();
    }
    let mut rows = body.lines().map(str::trim).filter(|s| !s.is_empty());
    let raw = rows.next().ok_or(INVALID)?;
    if rows.next().is_some() {
        return invalid();
    }
    let start = body.find(raw).ok_or(INVALID)?;
    Ok(Decl {
        raw,
        span: start..start + raw.len(),
        spec: spec(raw).ok_or(INVALID)?,
    })
}
fn portable_path(path: &str) -> bool {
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
    if !matches!(file, "rust-toolchain" | "rust-toolchain.toml")
        || files.is_empty()
        || files.len() > 512
    {
        return invalid();
    }
    let mut folded = BTreeMap::new();
    let mut total = 0usize;
    for (path, body) in files {
        total = total.checked_add(body.len()).ok_or(INVALID)?;
        let basename = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        if total > 4 * 1024 * 1024
            || body.len() > 1024 * 1024
            || !portable_path(path)
            || (basename.starts_with("rust-toolchain") && path != file)
            || path.split('/').any(|p| p.eq_ignore_ascii_case(".rustup"))
        {
            return invalid();
        }
        for (prefix, is_file) in path
            .match_indices('/')
            .map(|(i, _)| (&path[..i], false))
            .chain(std::iter::once((path.as_str(), true)))
        {
            if let Some(last) = folded.insert(prefix.to_ascii_lowercase(), (prefix, is_file))
                && (last != (prefix, false) || is_file)
            {
                return invalid();
            }
        }
    }
    Ok(())
}
#[derive(Clone)]
struct Release {
    label: String,
    spec: Spec,
    time: u64,
}
fn catalog(raw: &str) -> Result<(Vec<Release>, usize, usize), String> {
    let mut entries = Vec::<Release>::new();
    let mut keys = BTreeMap::<String, usize>::new();
    let mut duplicates = 0usize;
    let mut ignored = 0usize;
    let mut count = 0usize;
    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        count += 1;
        if count > 4096 {
            return invalid();
        }
        let tail = line
            .strip_prefix("static.rust-lang.org/dist/")
            .or_else(|| line.strip_prefix("https://static.rust-lang.org/dist/"))
            .ok_or(INVALID)?;
        let (raw_day, manifest) = tail.split_once('/').ok_or(INVALID)?;
        let (_, time) = day(raw_day).ok_or(INVALID)?;
        let version = manifest
            .strip_prefix("channel-rust-")
            .and_then(|s| s.strip_suffix(".toml"))
            .ok_or(INVALID)?;
        if matches!(version, "stable" | "beta") {
            ignored += 1;
            continue;
        }
        let label = if version == "nightly" {
            format!("nightly-{raw_day}")
        } else {
            version.to_owned()
        };
        let parsed = spec(&label)
            .filter(|s| {
                s.single()
                    && s.host.is_none()
                    && (version == "nightly" || matches!(s.kind, Kind::Version { .. }))
            })
            .ok_or(INVALID)?;
        if let Some(i) = keys.get(&label) {
            entries[*i].time = time;
            duplicates += 1;
        } else {
            keys.insert(label.clone(), entries.len());
            entries.push(Release {
                label,
                spec: parsed,
                time,
            });
        }
    }
    if entries.is_empty() {
        return invalid();
    }
    Ok((entries, duplicates, ignored))
}
fn current(d: &Decl<'_>, entries: &[Release], pin_mode: bool) -> Option<(String, Spec)> {
    if d.spec.single()
        && let Some(entry) = entries.iter().find(|r| r.label == d.raw)
    {
        return Some((entry.label.clone(), entry.spec.clone()));
    }
    if let Some(entry) = entries
        .iter()
        .filter(|r| r.spec.matches(&d.spec))
        .max_by_key(|r| r.spec.rank())
    {
        return Some((entry.label.clone(), entry.spec.clone()));
    }
    (!pin_mode && d.spec.single()).then(|| (d.raw.to_owned(), d.spec.clone()))
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    StaleObservation,
    UnresolvedCurrent,
    Incompatible,
    NotUpgrade,
    MajorIncrementLimit,
    UnstableFiltered,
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
    value_is_exact_target: bool,
    manifest: String,
    manifest_sha256: String,
}
fn rank_type(c: &Spec, r: &Spec) -> &'static str {
    let a = c.components();
    let b = r.components();
    if a.0 != b.0 {
        "major"
    } else if a.1 != b.1 {
        "minor"
    } else {
        "patch"
    }
}
fn linked_candidate(
    body: &str,
    d: &Decl<'_>,
    r: &Release,
    kind: &'static str,
    new_value: String,
) -> Candidate {
    let mut manifest = body.to_owned();
    manifest.replace_range(d.span.clone(), &new_value);
    Candidate {
        selected_version: r.label.clone(),
        value_is_exact_target: new_value == r.label,
        new_value,
        update_type: kind,
        published_at: r.time,
        manifest_sha256: digest(manifest.as_bytes()),
        manifest,
    }
}
#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    file: String,
    dep_name: &'static str,
    datasource: &'static str,
    dep_type: &'static str,
    current_value: String,
    lookup_current: Option<String>,
    declared_release_present: bool,
    lookup_current_present: bool,
    constraint: Option<String>,
    precedence: u8,
    range_strategy: &'static str,
    endpoint: &'static str,
    source_url: &'static str,
    cache_key: &'static str,
    files_sha256: String,
    observation_sha256: String,
    response_sha256: String,
    response_fresh: bool,
    effective_minimum_release_age_seconds: u64,
    duplicate_manifest_rows: usize,
    ignored_dated_channels: usize,
    host_specific_hold: bool,
    skip_reason: Option<&'static str>,
    projection_complete: bool,
    full_config_supported: bool,
    artifact_complete: bool,
    executable: bool,
    rows: Vec<Row>,
    candidates: Vec<Candidate>,
}
pub fn inspect(request: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        file,
        files,
        observation: o,
        trusted: t,
    } = request;
    if schema != 1
        || !valid_base(&base)
        || t.base != base
        || t.package != "rust"
        || o.base != base
        || o.package != "rust"
        || o.endpoint != ENDPOINT
        || o.status != 200
        || !(EPOCH..=LAST_NOW).contains(&t.now)
        || o.observed_at < EPOCH
        || o.observed_at > t.now
        || o.body.len() > 2 * 1024 * 1024
        || digest(o.body.as_bytes()) != o.sha256
    {
        return invalid();
    }
    let strategy = match t.range_strategy.as_str() {
        "auto" | "replace" => "replace",
        "pin" => "pin",
        _ => return invalid(),
    };
    scope(&files, &file)?;
    let file_hash = digest(&serde_json::to_vec(&files).map_err(|_| INVALID)?);
    if file_hash != t.files_sha256 {
        return invalid();
    }
    let obs_hash = digest(
        &serde_json::to_vec(&(
            &o.base,
            &o.package,
            &o.endpoint,
            o.status,
            o.observed_at,
            &o.sha256,
        ))
        .map_err(|_| INVALID)?,
    );
    if obs_hash != t.observation_sha256 {
        return invalid();
    }
    let body = files.get(&file).ok_or(INVALID)?;
    let d = declaration(&file, body)?;
    let (entries, duplicates, ignored) = catalog(&o.body)?;
    let resolved = current(&d, &entries, strategy == "pin");
    let declared_present = entries.iter().any(|r| r.label == d.raw);
    let present = resolved
        .as_ref()
        .is_some_and(|(label, _)| entries.iter().any(|r| &r.label == label));
    let fresh = t.now - o.observed_at <= t.max_response_age_seconds;
    let effective = if t.minimum_release_age_seconds == 0 {
        0
    } else {
        t.minimum_release_age_seconds
            .checked_add(t.minimum_release_age_buffer_seconds)
            .ok_or(INVALID)?
    };
    let host_hold = d.spec.host.is_some();
    let mut complete = fresh && resolved.is_some() && !host_hold;
    let mut candidates = Vec::new();
    let mut winners = [None::<&Release>, None::<&Release>];
    let mut rows = Vec::new();
    let mut sorted = entries.iter().collect::<Vec<_>>();
    sorted.sort_by_key(|r| r.spec.rank());
    for r in sorted {
        let status = if !fresh {
            Status::StaleObservation
        } else if let Some((_, c)) = &resolved {
            if !r.spec.compatible(&d.spec) {
                Status::Incompatible
            } else if r.spec.rank() <= c.rank() {
                Status::NotUpgrade
            } else if r.spec.components().0.saturating_sub(c.components().0) > 500 {
                Status::MajorIncrementLimit
            } else if t.ignore_unstable
                && !r.spec.stable()
                && ((present && c.stable()) || r.spec.components() != c.components())
            {
                Status::UnstableFiltered
            } else if r.time > o.observed_at || r.time > t.now {
                complete = false;
                Status::FutureRelease
            } else if t.now - r.time < effective {
                complete = false;
                Status::ReleaseTooYoung
            } else {
                Status::Eligible
            }
        } else {
            Status::UnresolvedCurrent
        };
        if status == Status::Eligible && !host_hold {
            let c = &resolved.as_ref().ok_or(INVALID)?.1;
            let i = usize::from(r.spec.components().0 != c.components().0);
            winners[i] = Some(r);
        }
        rows.push(Row {
            version: r.label.clone(),
            published_at: r.time,
            status,
        });
    }
    if strategy == "pin"
        && !d.spec.single()
        && !host_hold
        && fresh
        && let Some((label, _)) = &resolved
    {
        if let Some(r) = entries.iter().find(|r| &r.label == label) {
            if r.time <= o.observed_at && r.time <= t.now && t.now - r.time >= effective {
                candidates.push(linked_candidate(body, &d, r, "pin", label.clone()));
            } else {
                complete = false;
            }
        } else {
            complete = false;
        }
    }
    if let Some((_, c)) = &resolved {
        for r in winners.into_iter().flatten() {
            let new = d.spec.replace_value(&r.spec, &r.label, d.raw);
            if new != d.raw {
                candidates.push(linked_candidate(body, &d, r, rank_type(c, &r.spec), new));
            }
        }
    }
    Ok(Report {
        schema: 1,
        base,
        file: file.clone(),
        dep_name: "rust",
        datasource: "rust-version",
        dep_type: "toolchain",
        current_value: d.raw.to_owned(),
        lookup_current: resolved.as_ref().map(|(label, _)| label.clone()),
        declared_release_present: declared_present,
        lookup_current_present: present,
        constraint: d.spec.constraint(d.raw),
        precedence: u8::from(file == "rust-toolchain"),
        range_strategy: strategy,
        endpoint: ENDPOINT,
        source_url: "https://github.com/rust-lang/rust",
        cache_key: "https://static.rust-lang.org",
        files_sha256: file_hash,
        observation_sha256: obs_hash,
        response_sha256: o.sha256,
        response_fresh: fresh,
        effective_minimum_release_age_seconds: effective,
        duplicate_manifest_rows: duplicates,
        ignored_dated_channels: ignored,
        host_specific_hold: host_hold,
        skip_reason: if resolved.is_none() {
            Some("invalid-value")
        } else {
            None
        },
        projection_complete: complete,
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
    fn actual_source_channel_rank_matching_and_replacement_are_distinct() {
        let stable = spec("1.83.0").unwrap();
        let beta = spec("1.83.0-beta.2").unwrap();
        let partial = spec("1.83").unwrap();
        let beta_range = spec("1.83.0-beta").unwrap();
        assert!(
            stable.rank() > beta.rank()
                && beta.matches(&partial)
                && beta.matches(&beta_range)
                && !stable.matches(&beta_range)
        );
        assert_eq!(
            beta_range.replace_value(&stable, "1.83.0", "1.83.0-beta"),
            "1.83.0-beta"
        );
        let early = spec("nightly-2015-05-14").unwrap();
        let later = spec("nightly-2015-05-15").unwrap();
        assert!(
            later.rank() > early.rank()
                && later.matches(&early)
                && rank_type(&early, &later) == "major"
        );
        let host = spec("1.83.0-x86_64-unknown-linux-gnu").unwrap();
        assert!(stable.matches(&host) && !stable.compatible(&host));
        assert!(host.constraint("1.83.0-x86_64-unknown-linux-gnu").is_none());
        for bad in [
            "1.083.0",
            "1.83.0-rc.1",
            "nightly-2025-02-30",
            "nightly-2025-2-01",
            "1.83-beta",
            "1.83.0-beta.01",
            "1.83.0+meta",
        ] {
            assert!(spec(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn manifest_index_last_duplicate_and_legacy_exact_span() {
        let rows = "static.rust-lang.org/dist/2024-10-19/channel-rust-1.82.0.toml\nstatic.rust-lang.org/dist/2024-10-18/channel-rust-1.82.0.toml\nstatic.rust-lang.org/dist/2025-11-24/channel-rust-nightly.toml\nstatic.rust-lang.org/dist/2025-11-24/channel-rust-stable.toml\n";
        let (entries, duplicates, ignored) = catalog(rows).unwrap();
        assert_eq!((entries.len(), duplicates, ignored), (2, 1, 1));
        assert_eq!(entries[0].time, day("2024-10-18").unwrap().1);
        assert_eq!(entries[1].label, "nightly-2025-11-24");
        let body = "  1.82.0  \r\n";
        let d = declaration("rust-toolchain", body).unwrap();
        let r = Release {
            label: "1.83.0".into(),
            spec: spec("1.83.0").unwrap(),
            time: 0,
        };
        assert_eq!(
            linked_candidate(body, &d, &r, "minor", r.label.clone()).manifest,
            "  1.83.0  \r\n"
        );
        assert!(catalog("https://wrong.invalid/dist/2024-10-18/channel-rust-1.82.0.toml").is_err());
        assert!(declaration("rust-toolchain.toml", "[toolchain]\npath='./local'\n").is_err());
    }
}
