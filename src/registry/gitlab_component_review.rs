//! Exact finite GitLab component partial-version observation. This is a
//! closed literal YAML projection, not a GitLab, YAML, or CI executor.
use crate::unique_json::{object, unique_map};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

const INVALID: &str = "invalid reviewed GitLab component metadata";
const MAX: u64 = (1 << 53) - 1;
const LAST_NOW: u64 = 253_402_300_799;
const EPOCH: u64 = 946_684_800;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    file: String,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, String>,
    #[serde(deserialize_with = "object")]
    observation: Observation,
    #[serde(deserialize_with = "object")]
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
    complete: bool,
    body: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    package: String,
    registry: String,
    files_sha256: String,
    observation_sha256: String,
    now: u64,
    max_response_age_seconds: u64,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    range_strategy: String,
    ignore_unstable: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTag {
    name: String,
    #[serde(deserialize_with = "object")]
    commit: RawCommit,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCommit {
    id: String,
    created_at: String,
}
#[derive(Serialize)]
struct Tag {
    raw_label: String,
    digest: String,
    published_at: u64,
    #[serde(skip)]
    version: Option<Version>,
    canonical_version: Option<String>,
}
fn invalid<T>() -> Result<T, String> {
    Err(INVALID.into())
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn hex(raw: &str, len: usize) -> bool {
    raw.len() == len
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.bytes().any(|b| b != b'0')
}
fn base(raw: &str) -> bool {
    hex(raw, 40) || hex(raw, 64)
}
fn num(raw: &str) -> Option<u64> {
    if raw.is_empty()
        || raw.len() > 16
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    raw.parse().ok().filter(|v: &u64| *v <= MAX)
}
fn full(raw: &str) -> Option<Version> {
    if raw.len() > 96 || !raw.is_ascii() {
        return None;
    }
    let part = raw.strip_prefix('v').unwrap_or(raw);
    let v = Version::parse(part).ok()?;
    if v.major == 0
        || [v.major, v.minor, v.patch].iter().any(|x| *x > MAX)
        || !v.build.is_empty()
        || v.to_string() != part
    {
        return None;
    }
    // Compare the source's numeric identifier domain only when canonical
    // and exactly representable; don't guess about oversized JS numbers.
    if v.pre
        .as_str()
        .split('.')
        .any(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && num(p).is_none())
    {
        return None;
    }
    Some(v)
}
#[derive(Clone)]
enum Current {
    Partial {
        major: u64,
        minor: Option<u64>,
        prefixed: bool,
    },
    Exact(Version),
    Latest,
}
impl Current {
    fn parse(raw: &str) -> Option<Self> {
        if raw == "~latest" {
            return Some(Self::Latest);
        }
        if let Some(v) = full(raw) {
            return Some(Self::Exact(v));
        }
        let prefixed = raw.starts_with('v');
        let mut p = raw.strip_prefix('v').unwrap_or(raw).split('.');
        let major = num(p.next()?)?;
        let minor = match p.next() {
            Some(x) => Some(num(x)?),
            None => None,
        };
        if major == 0 || p.next().is_some() {
            return None;
        }
        Some(Self::Partial {
            major,
            minor,
            prefixed,
        })
    }
    fn matches(&self, v: &Version) -> bool {
        match self {
            Self::Latest => true,
            Self::Exact(cur) => v == cur,
            Self::Partial { major, minor, .. } => {
                v.pre.is_empty() && v.major == *major && minor.is_none_or(|m| v.minor == m)
            }
        }
    }
    fn replacement(&self, label: &str, v: &Version, original: &str) -> String {
        match self {
            Self::Latest => original.into(),
            Self::Exact(_) => label.into(),
            Self::Partial {
                minor, prefixed, ..
            } => {
                let prefix = if *prefixed { "v" } else { "" };
                match minor {
                    Some(_) => format!("{prefix}{}.{}", v.major, v.minor),
                    None => format!("{prefix}{}", v.major),
                }
            }
        }
    }
}
fn host(raw: &str) -> bool {
    raw.len() <= 253
        && raw.contains('.')
        && raw.split('.').all(|p| {
            !p.is_empty()
                && p.len() <= 63
                && p.as_bytes()[0].is_ascii_lowercase()
                && p.as_bytes()[p.len() - 1].is_ascii_alphanumeric()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}
fn segment(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 128
        && raw.as_bytes()[0].is_ascii_alphanumeric()
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !raw.ends_with('.')
        && !raw.eq_ignore_ascii_case(".git")
}
struct Declaration<'a> {
    registry: String,
    package: String,
    component: &'a str,
    raw: &'a str,
    span: Range<usize>,
    current: Current,
}
fn declaration(text: &str) -> Result<Declaration<'_>, String> {
    // Only a complete root include with one component; no YAML aliases,
    // variables, flow keys, comments, nested includes or arbitrary jobs.
    if text.len() > 1024 * 1024 || !text.is_ascii() || text.contains('\r') || !text.ends_with('\n')
    {
        return invalid();
    }
    let mut lines = text.split_terminator('\n');
    if lines.next() != Some("include:") {
        return invalid();
    }
    let prefix = "  - component: ";
    let literal = lines
        .next()
        .and_then(|x| x.strip_prefix(prefix))
        .ok_or(INVALID)?;
    let (literal, quote_offset) = if let Some(rest) = literal.strip_prefix('\'') {
        (rest.strip_suffix('\'').ok_or(INVALID)?, 1)
    } else if let Some(rest) = literal.strip_prefix('"') {
        (rest.strip_suffix('"').ok_or(INVALID)?, 1)
    } else {
        (literal, 0)
    };
    if let Some(line) = lines.next() {
        if line != "    inputs:" {
            return invalid();
        }
        let mut seen = BTreeSet::new();
        for line in lines {
            let (key, value) = line
                .strip_prefix("      ")
                .and_then(|p| p.split_once(": "))
                .ok_or(INVALID)?;
            if !segment(key) || !segment(value) || !seen.insert(key) || seen.len() > 32 {
                return invalid();
            }
        }
        if seen.is_empty() {
            return invalid();
        }
    }
    let (loc, raw) = literal.split_once('@').ok_or(INVALID)?;
    let current = Current::parse(raw).ok_or(INVALID)?;
    let (hostpart, rest) = loc.split_once('/').ok_or(INVALID)?;
    let (project, component) = rest.rsplit_once('/').ok_or(INVALID)?;
    if !host(hostpart)
        || !segment(component)
        || !project.contains('/')
        || project.len() > 384
        || !project.split('/').all(segment)
    {
        return invalid();
    }
    let offset = "include:\n".len() + prefix.len() + quote_offset + loc.len() + 1;
    if text.get(offset..offset + raw.len()) != Some(raw) {
        return invalid();
    }
    Ok(Declaration {
        registry: format!("https://{hostpart}"),
        package: project.into(),
        component,
        raw,
        span: offset..offset + raw.len(),
        current,
    })
}
fn files_scope(files: &BTreeMap<String, String>, file: &str) -> bool {
    file == ".gitlab-ci.yml"
        && files.contains_key(file)
        && files.len() <= 2
        && files.iter().all(|(p, b)| {
            matches!(p.as_str(), ".gitlab-ci.yml" | "README.md") && b.len() <= 1024 * 1024
        })
}
fn time(raw: &str) -> Option<u64> {
    if raw.len() != 20 || !raw.is_ascii() {
        return None;
    }
    let b = raw.as_bytes();
    if b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let fields = [
        &raw[..4],
        &raw[5..7],
        &raw[8..10],
        &raw[11..13],
        &raw[14..16],
        &raw[17..19],
    ]
    .map(|v| {
        v.bytes()
            .all(|n| n.is_ascii_digit())
            .then(|| v.parse::<u64>().ok())
            .flatten()
    });
    let result = super::gradle::reviewed_utc_epoch([
        fields[0]?, fields[1]?, fields[2]?, fields[3]?, fields[4]?, fields[5]?,
    ])?;
    (result > EPOCH && result <= LAST_NOW).then_some(result)
}
fn tags(body: &str, now: u64) -> Result<Vec<Tag>, String> {
    if body.len() > 4 * 1024 * 1024 {
        return invalid();
    }
    // Structs reject duplicate/unknown records, objects required explicitly
    // below by an additional shape check (derived structs accept arrays).
    let value: crate::unique_json::Unique<true> =
        serde_json::from_str(body).map_err(|_| INVALID)?;
    let rows = value.0.as_array().ok_or(INVALID)?;
    if rows.is_empty() || rows.len() > 4096 {
        return invalid();
    }
    let mut seen = BTreeSet::new();
    let mut ranks = BTreeSet::new();
    let mut result = Vec::new();
    for row in rows {
        if !row.is_object() {
            return invalid();
        }
        let t: RawTag = serde_json::from_value(row.clone()).map_err(|_| INVALID)?;
        if !seen.insert(t.name.clone()) || !hex(&t.commit.id, 40) {
            return invalid();
        }
        let timestamp = time(&t.commit.created_at)
            .filter(|x| *x <= now)
            .ok_or(INVALID)?;
        let version = full(&t.name);
        if let Some(v) = &version {
            if !ranks.insert(v.clone()) {
                return invalid();
            }
        } else if !t
            .name
            .strip_prefix("release-")
            .is_some_and(|x| full(x).is_some_and(|v| v.pre.is_empty()))
        {
            // Preserve only the independently measured opaque source tag
            // family; unknown source normalization never silently drops it.
            return invalid();
        }
        let canonical_version = version.as_ref().map(ToString::to_string);
        result.push(Tag {
            raw_label: t.name,
            digest: t.commit.id,
            published_at: timestamp,
            version,
            canonical_version,
        });
    }
    Ok(result)
}
#[derive(Serialize)]
struct Proposal {
    selected_version: String,
    new_value: String,
    update_type: &'static str,
    selected_digest: String,
    published_at: u64,
    age_eligible: bool,
    manifest_preview: Option<String>,
    manifest_preview_sha256: Option<String>,
}
#[derive(Serialize)]
pub struct Report {
    registry: String,
    package: String,
    component: String,
    datasource: &'static str,
    versioning: &'static str,
    dep_type: &'static str,
    endpoint: String,
    cache_key: String,
    source_url: String,
    current_value: String,
    lookup_current: Option<String>,
    skip_reason: Option<&'static str>,
    range_strategy: &'static str,
    files_sha256: String,
    observation_sha256: String,
    response_fresh: bool,
    tags: Vec<Tag>,
    proposals: Vec<Proposal>,
    scope_complete: bool,
    actual_registry_verified: bool,
    artifact_complete: bool,
    component_runtime_verified: bool,
    executable: bool,
}
type Selection = (Option<String>, Option<&'static str>, Vec<Proposal>, bool);
type Candidate<'a> = (&'a Version, &'a Tag, String, &'static str);

fn inspect_proposals(
    decl: &Declaration<'_>,
    text: &str,
    tags: &[Tag],
    strategy: &str,
    now: u64,
    age: u64,
    ignore_unstable: bool,
) -> Result<Selection, String> {
    let mut sorted: Vec<(&Version, &Tag)> = tags
        .iter()
        .filter_map(|t| t.version.as_ref().map(|v| (v, t)))
        .collect();
    sorted.sort_by_key(|(v, _)| *v);
    let (label, current) = match &decl.current {
        Current::Exact(v) => {
            if sorted
                .iter()
                .any(|(candidate, tag)| *candidate == v && tag.raw_label != decl.raw)
            {
                return Ok((
                    Some(decl.raw.to_owned()),
                    Some("ambiguous-raw-current"),
                    Vec::new(),
                    false,
                ));
            }
            (decl.raw.to_owned(), v.clone())
        }
        _ => match sorted.iter().rev().find(|(v, _)| decl.current.matches(v)) {
            Some((v, t)) => (t.raw_label.clone(), (*v).clone()),
            None => return Ok((None, Some("invalid-value"), Vec::new(), true)),
        },
    };
    // Unstable behavior is deliberately bounded rather than assumed.
    if (!ignore_unstable && !matches!(decl.current, Current::Latest))
        || (!current.pre.is_empty()
            && sorted
                .iter()
                .any(|(v, _)| *v > &current && !v.pre.is_empty()))
        || (matches!(decl.current, Current::Latest) && ignore_unstable && !current.pre.is_empty())
    {
        return Ok((
            Some(label),
            Some("unsupported-unstable-scope"),
            Vec::new(),
            false,
        ));
    }
    let mut candidates: Vec<Candidate<'_>> = Vec::new();
    if strategy == "pin" && !matches!(decl.current, Current::Exact(_)) {
        let (_, t) = sorted
            .iter()
            .find(|(v, t)| *v == &current && t.raw_label == label)
            .ok_or(INVALID)?;
        candidates.push((&current, t, label.clone(), "pin"));
    }
    let mut bucket: [Option<Candidate<'_>>; 2] = [None, None];
    for (v, t) in sorted {
        if v <= &current
            || v.major.saturating_sub(current.major) > 500
            || (!v.pre.is_empty() && ignore_unstable)
        {
            continue;
        }
        let value = decl.current.replacement(&t.raw_label, v, decl.raw);
        if value == decl.raw {
            continue;
        }
        let kind = if v.major != current.major {
            "major"
        } else if v.minor != current.minor {
            "minor"
        } else {
            "patch"
        };
        bucket[usize::from(kind == "major")] = Some((v, t, value, kind));
    }
    candidates.extend(bucket.into_iter().flatten());
    let mut complete = true;
    let mut proposals = Vec::new();
    for (_, t, value, kind) in candidates {
        let ready = now.checked_sub(t.published_at).is_some_and(|x| x >= age);
        complete &= ready;
        let preview = ready.then(|| {
            let mut p = text.to_owned();
            p.replace_range(decl.span.clone(), &value);
            p
        });
        if let Some(p) = &preview {
            let actual = declaration(p)?;
            if actual.registry != decl.registry
                || actual.package != decl.package
                || actual.component != decl.component
                || actual.raw != value
            {
                return invalid();
            }
        }
        proposals.push(Proposal {
            selected_version: t.raw_label.clone(),
            new_value: value,
            update_type: kind,
            selected_digest: t.digest.clone(),
            published_at: t.published_at,
            age_eligible: ready,
            manifest_preview_sha256: preview.as_ref().map(|p| sha(p.as_bytes())),
            manifest_preview: preview,
        });
    }
    Ok((Some(label), None, proposals, complete))
}
pub fn inspect(q: Request) -> Result<Report, String> {
    let o = &q.observation;
    let t = &q.trusted;
    if q.schema != 1
        || !base(&q.base)
        || o.base != q.base
        || t.base != q.base
        || !files_scope(&q.files, &q.file)
        || o.status != 200
        || !o.complete
        || o.observed_at <= EPOCH
        || o.observed_at > t.now
        || t.now > LAST_NOW
        || t.max_response_age_seconds > LAST_NOW
    {
        return invalid();
    }
    let text = q.files.get(&q.file).ok_or(INVALID)?;
    let d = declaration(text)?;
    let endpoint = format!(
        "{}/api/v4/projects/{}/repository/tags?per_page=100",
        d.registry,
        d.package.replace('/', "%2F")
    );
    if o.package != d.package
        || t.package != d.package
        || o.registry != d.registry
        || t.registry != d.registry
        || o.endpoint != endpoint
    {
        return invalid();
    }
    let files_sha = sha(&serde_json::to_vec(&q.files).map_err(|_| INVALID)?);
    let observed_sha = sha(&serde_json::to_vec(&(
        &o.base,
        &o.package,
        &o.registry,
        &o.endpoint,
        o.status,
        o.observed_at,
        o.complete,
        &o.sha256,
    ))
    .map_err(|_| INVALID)?);
    if files_sha != t.files_sha256
        || observed_sha != t.observation_sha256
        || sha(o.body.as_bytes()) != o.sha256
    {
        return invalid();
    }
    let strategy = match t.range_strategy.as_str() {
        "pin" => "pin",
        "auto" | "replace" => "replace",
        _ => return invalid(),
    };
    let age = t
        .minimum_release_age_seconds
        .checked_add(t.minimum_release_age_buffer_seconds)
        .filter(|x| *x <= LAST_NOW)
        .ok_or(INVALID)?;
    let tags = tags(&o.body, t.now)?;
    let fresh = t.now - o.observed_at <= t.max_response_age_seconds;
    let (current, skip, proposals, complete) = if fresh {
        inspect_proposals(&d, text, &tags, strategy, t.now, age, t.ignore_unstable)?
    } else {
        (None, Some("stale-observation"), Vec::new(), false)
    };
    Ok(Report {
        registry: d.registry.clone(),
        package: d.package.clone(),
        component: d.component.into(),
        datasource: "gitlab-tags",
        versioning: "semver-partial",
        dep_type: "repository",
        endpoint,
        cache_key: format!("{}:{}:tags:", d.registry, d.package),
        source_url: format!("{}/{}", d.registry, d.package),
        current_value: d.raw.into(),
        lookup_current: current,
        skip_reason: skip,
        range_strategy: strategy,
        files_sha256: files_sha,
        observation_sha256: observed_sha,
        response_fresh: fresh,
        tags,
        proposals,
        scope_complete: complete,
        actual_registry_verified: false,
        artifact_complete: false,
        component_runtime_verified: false,
        executable: false,
    })
}
