//! Independently reviewed exact Helm v3 before/after dependency pair.
//! Read-only evidence bound to one explicit HTTPS repository/index and
//! every ordered old/new chart receipt. The index and archive bytes are
//! independently hashed; their claimed source, metadata, actual solver
//! invocation and authenticity are supervisor attestations, not proof.
use super::{
    Dependency, Lock, MAX, MAX_ROWS, chart, digest, lines, lock, name, repository, sha, stable,
    time,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported reviewed Helm Chart.lock pair";
const MAX_ARCHIVE: usize = 1024 * 1024;
const MAX_INDEX_ROWS: usize = MAX_ROWS * 2;
const MAX_TOTAL_BASE64: usize = 12 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    version: String,
    archive_sha256: String,
    binary_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    repository: String,
    text: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    chart: String,
    lock: String,
    chart_sha256: String,
    lock_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    package: String,
    current: String,
    next: String,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Receipt {
    chart_name: String,
    version: String,
    repository: String,
    archive_url: String,
    filename: String,
    sha256: String,
    size: usize,
    metadata_leaf_attested: bool,
    tgz_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    package: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    old: Receipt,
    #[serde(deserialize_with = "crate::unique_json::object")]
    new: Receipt,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    schema: u8,
    authority: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    tool: Tool,
    #[serde(deserialize_with = "crate::unique_json::object")]
    index: Index,
    #[serde(deserialize_with = "crate::unique_json::object")]
    original: Snapshot,
    #[serde(deserialize_with = "crate::unique_json::object")]
    candidate: Snapshot,
    #[serde(deserialize_with = "crate::lockfile::review::objects_up_to::<MAX_ROWS, _, _>")]
    updates: Vec<Update>,
    #[serde(deserialize_with = "crate::lockfile::review::objects_up_to::<MAX_ROWS, _, _>")]
    trusted: Vec<Pair>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Report {
    schema: u8,
    authority: String,
    index_sha256: String,
    original_chart_sha256: String,
    original_lock_sha256: String,
    candidate_chart_sha256: String,
    candidate_lock_sha256: String,
    original_dependency_digest: String,
    candidate_dependency_digest: String,
    dependencies: usize,
    updates: usize,
    index_releases: usize,
    supplied_archive_receipts_sha256_verified: usize,
    consistent: bool,
    tool_receipt_bound: bool,
    runtime_verified: bool,
    source_verified: bool,
    archive_metadata_verified: bool,
    artifact_verified: bool,
    publication_authorized: bool,
}

fn hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn filename(name: &str, version: &str) -> String {
    format!("{name}-{version}.tgz")
}
fn archive_url(authority: &str, name: &str, version: &str) -> String {
    format!(
        "{}/{}",
        authority.trim_end_matches('/'),
        filename(name, version)
    )
}

#[derive(Debug)]
struct IndexRelease<'a> {
    url: &'a str,
    sha256: &'a str,
}

type Releases<'a> = BTreeMap<(&'a str, &'a str), IndexRelease<'a>>;

/// Exact bounded canonical synthetic Helm index shape. No optional or
/// ambiguous alternate URL, authority or package identity. The complete
/// independently supplied index is hashed and restricted to the reviewed
/// old/new release roster; we do not fetch or authenticate that source.
fn index<'a>(evidence: &'a Index, authority: &str) -> Option<Releases<'a>> {
    if evidence.repository != authority || evidence.sha256 != sha(&evidence.text) {
        return None;
    }
    let lines = lines(&evidence.text)?;
    if lines.get(..2)? != ["apiVersion: v1", "entries:"] {
        return None;
    }
    let mut at = 2;
    let mut releases = BTreeMap::new();
    let mut prior_chart = None;
    while let Some(chart) = lines.get(at).and_then(|value| value.strip_prefix("  ")) {
        let chart = chart.strip_suffix(':')?;
        if !name(chart) || prior_chart.is_some_and(|prior| prior >= chart) {
            return None;
        }
        prior_chart = Some(chart);
        at += 1;
        let mut prior_version = None;
        while lines.get(at) == Some(&"  - apiVersion: v2") {
            if releases.len() >= MAX_INDEX_ROWS {
                return None;
            }
            if lines.get(at + 1)?.strip_prefix("    name: ")? != chart {
                return None;
            }
            let version = lines.get(at + 2)?.strip_prefix("    version: ")?;
            if !stable(version) {
                return None;
            }
            let parsed = semver::Version::parse(version).ok()?;
            if prior_version.as_ref().is_some_and(|prior| prior <= &parsed) {
                return None;
            }
            prior_version = Some(parsed);
            if lines.get(at + 3) != Some(&"    urls:") {
                return None;
            }
            let url = lines.get(at + 4)?.strip_prefix("    - ")?;
            let checksum = lines.get(at + 5)?.strip_prefix("    digest: ")?;
            let created = lines.get(at + 6)?.strip_prefix("    created: ")?;
            if url != archive_url(authority, chart, version) || !hex(checksum) {
                return None;
            }
            time(created)?;
            if releases
                .insert(
                    (chart, version),
                    IndexRelease {
                        url,
                        sha256: checksum,
                    },
                )
                .is_some()
            {
                return None;
            }
            at += 7;
        }
        prior_version.as_ref()?;
    }
    let generated = lines.get(at)?.strip_prefix("generated: ")?;
    time(generated)?;
    if at + 1 != lines.len() || releases.is_empty() {
        return None;
    }
    Some(releases)
}

fn snapshot(value: &Snapshot) -> Option<(Vec<Dependency<'_>>, Lock<'_>)> {
    if value.chart_sha256 != sha(&value.chart) || value.lock_sha256 != sha(&value.lock) {
        return None;
    }
    let requested = chart(&value.chart, true)?;
    let locked = lock(&value.lock, true)?;
    if requested != locked.rows || digest(&requested, &locked.rows)? != locked.digest {
        return None;
    }
    Some((requested, locked))
}

fn tool(value: &Tool) -> bool {
    value.version == "3.19.0"
        && value.archive_sha256
            == "a7f81ce08007091b86d8bd696eb4d86b8d0f2e1b9f6c714be62f82f96a594496"
        && value.binary_sha256 == "e4722a77de9df824214aaf19d43687c49f7cbcf3b107905acea002173777d486"
}

fn receipt(
    approval: &Receipt,
    dependency: &Dependency<'_>,
    release: &IndexRelease<'_>,
    budget: &mut usize,
) -> Option<()> {
    if approval.chart_name != dependency.name
        || approval.version != dependency.version
        || approval.repository != dependency.repository
        || approval.archive_url != release.url
        || approval.filename != filename(dependency.name, dependency.version)
        || approval.sha256 != release.sha256
        || !approval.metadata_leaf_attested
        || !(4..=MAX_ARCHIVE).contains(&approval.size)
        || approval.tgz_base64.len() > MAX_ARCHIVE.div_ceil(3) * 4
    {
        return None;
    }
    *budget = budget.checked_sub(approval.tgz_base64.len())?;
    let bytes = STANDARD.decode(&approval.tgz_base64).ok()?;
    if bytes.len() != approval.size
        || !bytes.starts_with(&[0x1f, 0x8b, 0x08])
        || format!("{:x}", Sha256::digest(&bytes)) != approval.sha256
    {
        return None;
    }
    Some(())
}

/// Independently compare the exact source/candidate bytes; no arbitrary
/// reformatting, changed metadata, reordered or missing rows. Generated
/// timestamp is deliberately not guessed, but its supplied canonical value
/// is checked. Any selected version upgrade must rewrite exactly its
/// original borrowed literal span in both files and the lock digest.
fn check(review: &Review) -> Option<Report> {
    if review.schema != 1 || !tool(&review.tool) || !repository(&review.authority, true) {
        return None;
    }
    let mut releases = index(&review.index, &review.authority)?;
    let index_releases = releases.len();
    let (original, before) = snapshot(&review.original)?;
    let (candidate, after) = snapshot(&review.candidate)?;
    if original.len() != candidate.len()
        || review.trusted.len() != original.len()
        || review.updates.is_empty()
        || before.digest == after.digest
    {
        return None;
    }
    let mut updates: BTreeMap<_, _> = review
        .updates
        .iter()
        .map(|update| (update.package.as_str(), update))
        .collect();
    let mut trusted: BTreeMap<_, _> = review
        .trusted
        .iter()
        .map(|pair| (pair.package.as_str(), pair))
        .collect();
    if updates.len() != review.updates.len() || trusted.len() != review.trusted.len() {
        return None;
    }
    let mut chart_edits = Vec::new();
    let mut lock_edits = Vec::new();
    let mut budget = MAX_TOTAL_BASE64;
    let mut all_hashes = BTreeSet::new();
    for (position, (old, new)) in original.iter().zip(&candidate).enumerate() {
        if old.name != new.name
            || old.repository != review.authority
            || new.repository != review.authority
        {
            return None;
        }
        let pair = trusted.remove(old.name)?;
        let old_release = releases.remove(&(old.name, old.version))?;
        let changed = old.version != new.version;
        let new_release = if changed {
            releases.remove(&(new.name, new.version))?
        } else {
            IndexRelease {
                url: old_release.url,
                sha256: old_release.sha256,
            }
        };
        receipt(&pair.old, old, &old_release, &mut budget)?;
        receipt(&pair.new, new, &new_release, &mut budget)?;
        if !all_hashes.insert(old_release.sha256) {
            return None;
        }
        if changed {
            let update = updates.remove(old.name)?;
            if update.current != old.version
                || update.next != new.version
                || semver::Version::parse(old.version).ok()?
                    >= semver::Version::parse(new.version).ok()?
                || !all_hashes.insert(new_release.sha256)
            {
                return None;
            }
            chart_edits.push((old.version, new.version));
            lock_edits.push((
                before.rows.get(position)?.version,
                after.rows.get(position)?.version,
            ));
        } else if pair.old != pair.new {
            return None;
        }
    }
    if !updates.is_empty() || !trusted.is_empty() || !releases.is_empty() {
        return None;
    }
    lock_edits.push((before.digest, after.digest));
    if before.generated != after.generated {
        lock_edits.push((before.generated, after.generated));
    }
    if crate::lockfile::graph::rewrite_bounded(&review.original.chart, chart_edits, MAX)?
        != review.candidate.chart
        || crate::lockfile::graph::rewrite_bounded(&review.original.lock, lock_edits, MAX)?
            != review.candidate.lock
    {
        return None;
    }
    Some(Report {
        schema: 1,
        authority: review.authority.clone(),
        index_sha256: review.index.sha256.clone(),
        original_chart_sha256: review.original.chart_sha256.clone(),
        original_lock_sha256: review.original.lock_sha256.clone(),
        candidate_chart_sha256: review.candidate.chart_sha256.clone(),
        candidate_lock_sha256: review.candidate.lock_sha256.clone(),
        original_dependency_digest: before.digest.into(),
        candidate_dependency_digest: after.digest.into(),
        dependencies: original.len(),
        updates: review.updates.len(),
        index_releases,
        supplied_archive_receipts_sha256_verified: review.trusted.len().checked_mul(2)?,
        consistent: true,
        tool_receipt_bound: true,
        runtime_verified: false,
        source_verified: false,
        archive_metadata_verified: false,
        artifact_verified: false,
        publication_authorized: false,
    })
}

pub fn review(input: impl Read) -> Result<Report, &'static str> {
    let input: Review = crate::unique_json::read_object(input, 16 * 1024 * 1024).ok_or(BAD)?;
    check(&input).ok_or(BAD)
}
