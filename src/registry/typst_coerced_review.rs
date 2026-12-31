//! Exact finite Typst source metadata review. The source-coerced projection
//! is explicitly narrower than the full coerced SemVer or Typst runtime.
use crate::unique_json::{object, unique_map};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

const INVALID: &str = "invalid reviewed Typst package metadata";
const REGISTRY: &str = "https://packages.typst.org/preview/index.json";
const MAX: u64 = (1 << 53) - 1;
const EPOCH: u64 = 946_684_800_000;
const LAST: u64 = 253_402_300_799_999;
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
    complete: bool,
    status: u16,
    observed_at_millis: u64,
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
    now_millis: u64,
    max_response_age_millis: u64,
    minimum_release_age_millis: u64,
    minimum_release_age_buffer_millis: u64,
    ignore_unstable: bool,
    range_strategy: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRow {
    name: String,
    version: String,
    repository: String,
    #[serde(rename = "updatedAt")]
    updated_at: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank(u64, u64, u64);
struct Parsed {
    rank: Rank,
    stable: bool,
}
#[derive(Serialize)]
struct Row {
    raw_label: String,
    canonical_rank: [u64; 3],
    stable: bool,
    published_at_millis: u64,
    source_url: String,
    #[serde(skip)]
    rank: Rank,
}
fn invalid<T>() -> Result<T, String> {
    Err(INVALID.into())
}
fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn base(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && s.bytes().any(|b| b != b'0')
}
fn name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.as_bytes()[s.len() - 1].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn number(s: &str) -> Option<u64> {
    if s.is_empty()
        || s.len() > 16
        || (s.len() > 1 && s.starts_with('0'))
        || !s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    s.parse().ok().filter(|n: &u64| *n <= MAX)
}
fn full(s: &str) -> Option<Parsed> {
    if !s.is_ascii() || s.len() > 96 {
        return None;
    }
    let part = s.strip_prefix('v').unwrap_or(s);
    let v = Version::parse(part).ok()?;
    if v.major == 0
        || v.to_string() != part
        || !v.build.is_empty()
        || [v.major, v.minor, v.patch].iter().any(|x| *x > MAX)
        || v.pre
            .as_str()
            .split('.')
            .any(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && number(p).is_none())
    {
        return None;
    }
    Some(Parsed {
        rank: Rank(v.major, v.minor, v.patch),
        stable: v.pre.is_empty(),
    })
}
struct Current {
    rank: Rank,
    width: usize,
    stable: bool,
}
impl Current {
    fn parse(s: &str) -> Option<Self> {
        if let Some(p) = full(s) {
            return Some(Self {
                rank: p.rank,
                width: 3,
                stable: p.stable,
            });
        }
        let mut fields = s.strip_prefix('v').unwrap_or(s).split('.');
        let major = number(fields.next()?)?;
        let minor = match fields.next() {
            Some(x) => Some(number(x)?),
            None => None,
        };
        if major == 0 || fields.next().is_some() {
            return None;
        }
        Some(Self {
            rank: Rank(major, minor.unwrap_or(0), 0),
            width: if minor.is_some() { 2 } else { 1 },
            stable: true,
        })
    }
    fn matches(&self, r: Rank) -> bool {
        self.rank.0 == r.0
            && (self.width == 1 || self.rank.1 == r.1)
            && (self.width != 3 || self.rank.2 == r.2)
    }
}
fn source_url(s: &str) -> bool {
    let Ok(url) = url::Url::parse(s) else {
        return false;
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.as_str() == s
        && s.len() <= 512
        && url.host_str().is_some_and(|h| {
            h.contains('.')
                && h.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-".contains(&b))
        })
        && url.path_segments().is_some_and(|mut ps| {
            ps.all(|p| {
                !p.is_empty()
                    && !matches!(p, "." | "..")
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            })
        })
}
struct Declaration<'a> {
    package: &'a str,
    raw: &'a str,
    span: Range<usize>,
    current: Current,
}
fn declaration(s: &str) -> Result<Declaration<'_>, String> {
    // A closed literal first-line import and optional bounded inert string
    // declarations; no general Typst parser, import or code execution.
    if s.len() > 1024 * 1024 || !s.is_ascii() || !s.ends_with('\n') || s.contains('\r') {
        return invalid();
    }
    let mut lines = s.split_terminator('\n');
    let prefix = "#import \"@preview/";
    let raw = lines
        .next()
        .and_then(|x| x.strip_prefix(prefix))
        .and_then(|x| x.strip_suffix("\": *"))
        .ok_or(INVALID)?;
    let (pkg, version) = raw.split_once(':').ok_or(INVALID)?;
    if !name(pkg) {
        return invalid();
    }
    let mut lets = BTreeSet::new();
    for line in lines {
        let (key, value) = line
            .strip_prefix("#let ")
            .and_then(|x| x.split_once(" = \""))
            .ok_or(INVALID)?;
        let value = value.strip_suffix('"').ok_or(INVALID)?;
        if !name(key)
            || value.len() > 128
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" _-".contains(&b))
            || !lets.insert(key)
            || lets.len() > 32
        {
            return invalid();
        }
    }
    let current = Current::parse(version).ok_or(INVALID)?;
    let start = prefix.len() + pkg.len() + 1;
    if s.get(start..start + version.len()) != Some(version) {
        return invalid();
    }
    Ok(Declaration {
        package: pkg,
        raw: version,
        span: start..start + version.len(),
        current,
    })
}
struct Catalog {
    rows: Vec<Row>,
    source: String,
    unrelated: usize,
    malformed_unrelated: usize,
}
fn catalog(body: &str, pkg: &str, now: u64) -> Result<Catalog, String> {
    if body.len() > 8 * 1024 * 1024 {
        return invalid();
    }
    let raw: crate::unique_json::Unique<true> = serde_json::from_str(body).map_err(|_| INVALID)?;
    let all = raw.0.as_array().ok_or(INVALID)?;
    if all.is_empty() || all.len() > 65536 {
        return invalid();
    }
    let mut rows = Vec::new();
    let mut source: Option<String> = None;
    let mut ranks = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut unrelated = 0;
    let mut malformed = 0;
    for item in all {
        let row_name = item
            .as_object()
            .and_then(|o| o.get("name"))
            .and_then(serde_json::Value::as_str)
            .filter(|n| name(n))
            .ok_or(INVALID)?;
        let r = serde_json::from_value::<RawRow>(item.clone());
        if row_name != pkg {
            unrelated += 1;
            // The actual source drops malformed unrelated rows. Never
            // use these to infer requested package absence.
            if r.as_ref().is_err()
                || r.is_ok_and(|r| {
                    r.version.is_empty()
                        || !source_url(&r.repository)
                        || r.updated_at <= EPOCH
                        || r.updated_at > now
                })
            {
                malformed += 1
            }
            continue;
        }
        let r = r.map_err(|_| INVALID)?;
        if r.name != pkg
            || !source_url(&r.repository)
            || r.updated_at <= EPOCH
            || r.updated_at > now
            || !names.insert(r.version.clone())
            || rows.len() >= 4096
        {
            return invalid();
        }
        let parsed = full(&r.version).ok_or(INVALID)?;
        // Source coercion collapses suffixes/tags to one numeric rank.
        // Do not infer a winner for an ambiguous same-rank supplied catalog.
        if !ranks.insert(parsed.rank) {
            return invalid();
        }
        if source.as_ref().is_some_and(|s| *s != r.repository) {
            return invalid();
        }
        source = Some(r.repository.clone());
        rows.push(Row {
            raw_label: r.version,
            canonical_rank: [parsed.rank.0, parsed.rank.1, parsed.rank.2],
            stable: parsed.stable,
            published_at_millis: r.updated_at,
            source_url: r.repository,
            rank: parsed.rank,
        });
    }
    Ok(Catalog {
        rows,
        source: source.ok_or(INVALID)?,
        unrelated,
        malformed_unrelated: malformed,
    })
}
#[derive(Serialize)]
struct Proposal {
    selected_version: String,
    new_value: String,
    update_type: &'static str,
    published_at_millis: u64,
    age_eligible: bool,
    manifest_preview: Option<String>,
    manifest_preview_sha256: Option<String>,
}
#[derive(Serialize)]
pub struct Report {
    datasource: &'static str,
    versioning: &'static str,
    registry: &'static str,
    package: String,
    dep_name: String,
    source_url: String,
    current_value: String,
    lookup_current: Option<String>,
    range_strategy: &'static str,
    files_sha256: String,
    observation_sha256: String,
    response_fresh: bool,
    scope_complete: bool,
    rows: Vec<Row>,
    unrelated_rows: usize,
    malformed_unrelated_rows: usize,
    proposals: Vec<Proposal>,
    actual_registry_verified: bool,
    artifact_complete: bool,
    typst_runtime_verified: bool,
    executable: bool,
}
fn proposals(
    d: &Declaration<'_>,
    text: &str,
    cat: &Catalog,
    now: u64,
    age: u64,
    ignore_unstable: bool,
) -> Result<(String, Vec<Proposal>, bool), String> {
    let mut sorted: Vec<_> = cat.rows.iter().collect();
    sorted.sort_by_key(|r| r.rank);
    // Canonical exact current may resolve to its observed v-prefixed
    // spelling; partial source current selects the highest in its rank
    // prefix. No observed match retains the supplied raw value.
    let old = sorted
        .iter()
        .rev()
        .find(|r| d.current.matches(r.rank) && (d.current.width == 3 || r.stable))
        .copied();
    let (label, current, current_stable) = old
        .map_or((d.raw, d.current.rank, d.current.stable), |r| {
            (r.raw_label.as_str(), r.rank, r.stable)
        });
    if (d.current.width == 3 && d.current.stable != current_stable)
        || !current_stable && sorted.iter().any(|r| r.rank > current && !r.stable)
    {
        return Ok((label.into(), Vec::new(), false));
    }
    let mut buckets: [Option<&Row>; 2] = [None, None];
    for r in sorted {
        if r.rank <= current
            || r.rank.0.saturating_sub(current.0) > 500
            || (!r.stable && ignore_unstable)
        {
            continue;
        }
        buckets[usize::from(r.rank.0 != current.0)] = Some(r);
    }
    let mut complete = true;
    let mut result = Vec::new();
    for r in buckets.into_iter().flatten() {
        let kind = if r.rank.0 != current.0 {
            "major"
        } else if r.rank.1 != current.1 {
            "minor"
        } else {
            "patch"
        };
        let value = if label == format!("v{}", d.raw) {
            r.raw_label
                .strip_prefix('v')
                .unwrap_or(&r.raw_label)
                .to_owned()
        } else {
            r.raw_label.clone()
        };
        let ready = now - r.published_at_millis >= age;
        complete &= ready;
        let preview = ready.then(|| {
            let mut p = text.to_owned();
            p.replace_range(d.span.clone(), &value);
            p
        });
        if let Some(p) = &preview {
            let a = declaration(p)?;
            if a.package != d.package || a.raw != value {
                return invalid();
            }
        }
        result.push(Proposal {
            selected_version: r.raw_label.clone(),
            new_value: value,
            update_type: kind,
            published_at_millis: r.published_at_millis,
            age_eligible: ready,
            manifest_preview_sha256: preview.as_ref().map(|p| sha(p.as_bytes())),
            manifest_preview: preview,
        });
    }
    Ok((label.into(), result, complete))
}
pub fn inspect(q: Request) -> Result<Report, String> {
    let o = &q.observation;
    let t = &q.trusted;
    if q.schema != 1
        || !base(&q.base)
        || o.base != q.base
        || t.base != q.base
        || q.file != "main.typ"
        || q.files.len() > 2
        || !q.files.contains_key(&q.file)
        || q.files
            .iter()
            .any(|(p, b)| !matches!(p.as_str(), "main.typ" | "README.md") || b.len() > 1024 * 1024)
        || o.registry != REGISTRY
        || !o.complete
        || o.status != 200
        || o.observed_at_millis <= EPOCH
        || o.observed_at_millis > t.now_millis
        || t.now_millis > LAST
        || t.max_response_age_millis > LAST
        || !matches!(t.range_strategy.as_str(), "auto" | "replace")
    {
        return invalid();
    }
    let text = q.files.get(&q.file).ok_or(INVALID)?;
    let d = declaration(text)?;
    let pkg = format!("preview/{}", d.package);
    if o.package != pkg || t.package != pkg {
        return invalid();
    }
    let files_sha = sha(&serde_json::to_vec(&q.files).map_err(|_| INVALID)?);
    let obs_sha = sha(&serde_json::to_vec(&(
        &o.base,
        &o.package,
        &o.registry,
        o.complete,
        o.status,
        o.observed_at_millis,
        &o.sha256,
    ))
    .map_err(|_| INVALID)?);
    if files_sha != t.files_sha256
        || obs_sha != t.observation_sha256
        || sha(o.body.as_bytes()) != o.sha256
    {
        return invalid();
    }
    let age = t
        .minimum_release_age_millis
        .checked_add(t.minimum_release_age_buffer_millis)
        .filter(|x| *x <= LAST)
        .ok_or(INVALID)?;
    let cat = catalog(&o.body, d.package, t.now_millis)?;
    let fresh = t.now_millis - o.observed_at_millis <= t.max_response_age_millis;
    let (current, proposals, complete) = if fresh {
        let (label, p, c) = proposals(&d, text, &cat, t.now_millis, age, t.ignore_unstable)?;
        (Some(label), p, c)
    } else {
        (None, Vec::new(), false)
    };
    Ok(Report {
        datasource: "typst",
        versioning: "semver-coerced",
        registry: REGISTRY,
        package: pkg,
        dep_name: d.package.into(),
        source_url: cat.source,
        current_value: d.raw.into(),
        lookup_current: current,
        range_strategy: "replace",
        files_sha256: files_sha,
        observation_sha256: obs_sha,
        response_fresh: fresh,
        scope_complete: complete,
        rows: cat.rows,
        unrelated_rows: cat.unrelated,
        malformed_unrelated_rows: cat.malformed_unrelated,
        proposals,
        actual_registry_verified: false,
        artifact_complete: false,
        typst_runtime_verified: false,
        executable: false,
    })
}
