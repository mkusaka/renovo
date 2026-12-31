//! Separate read-only exact uv v1/revision-5 direct HTTPS leaf pair.
//! The bounded observed PEP503 index and each before/after wheel hash
//! agree with independently supplied compressed bytes. Caller-supplied
//! authority, index/metadata provenance and actual runtime are not proof.
use super::pair_common::{
    Snapshot, Tool, base_lock_edits, edit, exact_snapshot, manifest_version, rewrite, stem, tool,
};
use super::{
    MAX_FILE, MAX_WHEELS, Project, document, entries, name, one, project, receipts, sha, stable,
    wheel,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};
use toml_edit::{Table, Value};

const BAD: &str = "invalid or unsupported reviewed uv HTTPS leaf lock pair";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    package_url: String,
    html: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    schema: u8,
    authority: String,
    package: String,
    current: String,
    next: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    tool: Tool,
    #[serde(deserialize_with = "crate::unique_json::object")]
    index: Index,
    #[serde(deserialize_with = "crate::unique_json::object")]
    original: Snapshot,
    #[serde(deserialize_with = "crate::unique_json::object")]
    candidate: Snapshot,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Report {
    schema: u8,
    authority: String,
    root: String,
    package: String,
    current: String,
    next: String,
    index_sha256: String,
    index_wheels: usize,
    original_manifest_sha256: String,
    original_lock_sha256: String,
    candidate_manifest_sha256: String,
    candidate_lock_sha256: String,
    original_wheel_order: Vec<String>,
    candidate_wheel_order: Vec<String>,
    supplied_receipts_sha256_verified: usize,
    lock_hashes_bound: usize,
    lock_sizes_bound: usize,
    consistent: bool,
    tool_receipt_bound: bool,
    lock_hash_bound: bool,
    runtime_verified: bool,
    portable: bool,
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

fn host(value: &str) -> bool {
    value.len() <= 253
        && value.contains('.')
        && value.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && part.as_bytes()[0].is_ascii_alphanumeric()
                && part.as_bytes()[part.len() - 1].is_ascii_alphanumeric()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

/// Exact canonical HTTPS simple authority. The observed single adjacent
/// /packages archive path is a separate bounded subset from arbitrary
/// PEP503 links, index strategies, aliases or URL source declarations.
fn origin(authority: &str) -> Option<&str> {
    if authority.len() > 512
        || !authority
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":/.-".contains(&b))
    {
        return None;
    }
    let url = url::Url::parse(authority).ok()?;
    if url.scheme() != "https"
        || url.path() != "/simple"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
        || url.as_str() != authority
        || !matches!(url.host(), Some(url::Host::Domain(domain)) if host(domain))
    {
        return None;
    }
    authority.strip_suffix("/simple")
}

type IndexHashes<'a> = BTreeMap<&'a str, &'a str>;

fn index<'a>(
    evidence: &'a Index,
    authority: &str,
    package: &str,
    origin: &str,
) -> Option<IndexHashes<'a>> {
    if evidence.package_url != format!("{authority}/{package}/")
        || evidence.html.len() > MAX_FILE
        || !evidence.html.ends_with('\n')
        || evidence.sha256 != sha(evidence.html.as_bytes())
        || evidence
            .html
            .bytes()
            .any(|b| b != b'\n' && !(b' '..=b'~').contains(&b))
    {
        return None;
    }
    let mut lines = evidence.html.lines();
    if lines.next()? != "<!DOCTYPE html>" || lines.next()? != "<html><body>" {
        return None;
    }
    let prefix = format!("{origin}/packages/");
    let mut hashes = BTreeMap::new();
    let mut prior = None;
    loop {
        let line = lines.next()?;
        if line == "</body></html>" {
            break;
        }
        if hashes.len() >= MAX_WHEELS * 2 || line.len() > 1024 {
            return None;
        }
        let (href, filename) = line.strip_prefix("<a href=\"")?.split_once("\">")?;
        let filename = filename.strip_suffix("</a>")?;
        let (url, digest) = href.split_once("#sha256=")?;
        if filename.is_empty()
            || filename.len() > 256
            || !filename
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || url.strip_prefix(&prefix)? != filename
            || !hex(digest)
            || prior.is_some_and(|old| old >= filename)
            || hashes.insert(filename, digest).is_some()
        {
            return None;
        }
        prior = Some(filename);
    }
    if lines.next().is_some() || hashes.is_empty() {
        return None;
    }
    Some(hashes)
}

struct LockWheel<'a> {
    filename: &'a str,
    url: &'a str,
    digest: &'a str,
    url_value: &'a Value,
    hash_value: &'a Value,
}

fn leaf<'a>(
    entry: &'a Table,
    project: &Project<'_>,
    authority: &str,
    origin: &str,
) -> Option<Vec<LockWheel<'a>>> {
    if entry.len() != 4
        || entry.get("name")?.as_str()? != project.dependency
        || entry.get("version")?.as_str()? != project.version
        || !one(
            entry.get("source")?.as_inline_table()?,
            "registry",
            authority,
        )
    {
        return None;
    }
    let wheels = entry.get("wheels")?.as_array()?;
    if !(1..=MAX_WHEELS).contains(&wheels.len()) {
        return None;
    }
    let stem = stem(project.dependency, project.version);
    let prefix = format!("{origin}/packages/");
    let mut prior = None;
    let mut order = Vec::with_capacity(wheels.len());
    for wheel_record in wheels {
        let row = wheel_record.as_inline_table()?;
        if row.len() != 2 {
            return None;
        }
        let url_value = row.get("url")?;
        let hash_value = row.get("hash")?;
        let url = url_value.as_str()?;
        let filename = url.strip_prefix(&prefix)?;
        let digest = hash_value.as_str()?.strip_prefix("sha256:")?;
        if !wheel(filename, &stem) || !hex(digest) || prior.is_some_and(|old| old >= filename) {
            return None;
        }
        prior = Some(filename);
        order.push(LockWheel {
            filename,
            url,
            digest,
            url_value,
            hash_value,
        });
    }
    Some(order)
}

/// Every parsed wheel has exactly one complete independently supplied
/// receipt and one index row. The old/new caller-provided wheel digests
/// are distinct across both release versions, and the byte receipt is
/// independently recomputed before these bindings are consumed.
fn bind<'a>(
    snapshot: &'a Snapshot,
    wheels: &[LockWheel<'a>],
    index: &mut IndexHashes<'a>,
    all_hashes: &mut BTreeSet<&'a str>,
) -> Option<usize> {
    let filenames: Vec<_> = wheels.iter().map(|wheel| wheel.filename).collect();
    let count = receipts(&filenames, &snapshot.trusted)?;
    let mut supplied: BTreeMap<_, _> = snapshot
        .trusted
        .iter()
        .map(|receipt| (receipt.filename.as_str(), receipt.sha256.as_str()))
        .collect();
    if supplied.len() != count {
        return None;
    }
    for wheel in wheels {
        if supplied.remove(wheel.filename)? != wheel.digest
            || index.remove(wheel.filename)? != wheel.digest
            || !all_hashes.insert(wheel.digest)
        {
            return None;
        }
    }
    supplied.is_empty().then_some(count)
}

fn check(review: &Review) -> Option<Report> {
    if review.schema != 1
        || !tool(&review.tool)
        || !name(&review.package)
        || !stable(&review.current)
        || !stable(&review.next)
        || semver::Version::parse(&review.current).ok()?
            >= semver::Version::parse(&review.next).ok()?
    {
        return None;
    }
    let origin = origin(&review.authority)?;
    let mut index = index(&review.index, &review.authority, &review.package, origin)?;
    let index_wheels = index.len();
    exact_snapshot(&review.original)?;
    exact_snapshot(&review.candidate)?;
    let old_manifest = document(&review.original.manifest)?;
    let new_manifest = document(&review.candidate.manifest)?;
    let old_project = project(&old_manifest)?;
    let new_project = project(&new_manifest)?;
    if old_project.root != new_project.root
        || old_project.root_version != new_project.root_version
        || old_project.dependency != review.package
        || new_project.dependency != review.package
        || old_project.version != review.current
        || new_project.version != review.next
    {
        return None;
    }
    let old_lock = document(&review.original.lock)?;
    let new_lock = document(&review.candidate.lock)?;
    let (old_root, old_entry) = entries(&old_lock, &old_project)?;
    let (_, new_entry) = entries(&new_lock, &new_project)?;
    let old = leaf(old_entry, &old_project, &review.authority, origin)?;
    let new = leaf(new_entry, &new_project, &review.authority, origin)?;
    if old.len() != new.len() {
        return None;
    }
    let mut hashes = BTreeSet::new();
    let count = bind(&review.original, &old, &mut index, &mut hashes)?.checked_add(bind(
        &review.candidate,
        &new,
        &mut index,
        &mut hashes,
    )?)?;
    if !index.is_empty() {
        return None;
    }
    manifest_version(
        &review.original.manifest,
        &review.candidate.manifest,
        &old_manifest,
        &review.package,
        &review.current,
        &review.next,
    )?;
    let old_stem = stem(&review.package, &review.current);
    let new_stem = stem(&review.package, &review.next);
    let mut edits = base_lock_edits(
        &review.original.lock,
        old_root,
        old_entry,
        &review.current,
        &review.next,
    )?;
    for (old, new) in old.iter().zip(&new) {
        if old.filename.strip_prefix(&old_stem)? != new.filename.strip_prefix(&new_stem)? {
            return None;
        }
        edits.push(edit(
            &review.original.lock,
            old.url_value,
            old.url,
            new.url,
        )?);
        edits.push(edit(
            &review.original.lock,
            old.hash_value,
            &format!("sha256:{}", old.digest),
            &format!("sha256:{}", new.digest),
        )?);
    }
    rewrite(&review.original.lock, &review.candidate.lock, edits)?;
    Some(Report {
        schema: 1,
        authority: review.authority.clone(),
        root: old_project.root.into(),
        package: review.package.clone(),
        current: review.current.clone(),
        next: review.next.clone(),
        index_sha256: review.index.sha256.clone(),
        index_wheels,
        original_manifest_sha256: review.original.manifest_sha256.clone(),
        original_lock_sha256: review.original.lock_sha256.clone(),
        candidate_manifest_sha256: review.candidate.manifest_sha256.clone(),
        candidate_lock_sha256: review.candidate.lock_sha256.clone(),
        original_wheel_order: old.iter().map(|wheel| wheel.filename.to_owned()).collect(),
        candidate_wheel_order: new.iter().map(|wheel| wheel.filename.to_owned()).collect(),
        supplied_receipts_sha256_verified: count,
        lock_hashes_bound: count,
        lock_sizes_bound: 0,
        consistent: true,
        tool_receipt_bound: true,
        lock_hash_bound: true,
        runtime_verified: false,
        portable: false,
        source_verified: false,
        archive_metadata_verified: false,
        artifact_verified: false,
        publication_authorized: false,
    })
}

pub fn review(input: impl Read) -> Result<Report, &'static str> {
    let request: Review = crate::unique_json::read_object(input, 8 * 1024 * 1024).ok_or(BAD)?;
    check(&request).ok_or(BAD)
}

/// The existing review accepts several exact read-only authority shapes.
/// Only the independently observed closed private TLS witness is admitted
/// to this separate typed local branch path. No network authorization.
const LOCAL_AUTHORITY: &str = "https://wheels.example.invalid:18443/simple";
type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalRequest {
    revision: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    review: Review,
}

pub(crate) struct Proposal {
    originals: Files,
    changes: Files,
}

impl Proposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn local_proposal(input: &[u8], base: &str) -> Result<Proposal, &'static str> {
    if input.len() > 8 * 1024 * 1024
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        || !base.bytes().any(|byte| byte != b'0')
    {
        return Err(BAD);
    }
    let request: LocalRequest = crate::unique_json::from_object(input).map_err(|_| BAD)?;
    if request.revision != base || request.review.authority != LOCAL_AUTHORITY {
        return Err(BAD);
    }
    let report = check(&request.review).ok_or(BAD)?;
    if !report.lock_hash_bound
        || !report.consistent
        || !report.tool_receipt_bound
        || report.lock_hashes_bound == 0
        || report.lock_hashes_bound != report.supplied_receipts_sha256_verified
    {
        return Err(BAD);
    }
    let Review {
        original,
        candidate,
        ..
    } = request.review;
    Ok(Proposal {
        originals: Files::from([
            ("pyproject.toml".into(), original.manifest),
            ("uv.lock".into(), original.lock),
        ]),
        changes: Files::from([
            ("pyproject.toml".into(), candidate.manifest),
            ("uv.lock".into(), candidate.lock),
        ]),
    })
}

pub fn verify_local(input: &[u8], base: &str) -> Result<Files, &'static str> {
    Ok(local_proposal(input, base)?.changes)
}

pub fn branch_local(input: &[u8], base: &str) -> Result<crate::git::Published, &'static str> {
    let proposal = local_proposal(input, base)?;
    crate::git::create_uv_https_branch(base, &proposal)
        .map_err(|_| "uv HTTPS local publication failed")
}

pub fn stage_local(
    input: &[u8],
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = local_proposal(input, base)?;
    let files = crate::git::check_uv_https_stage(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(
        serde_json::json!({"files":files,"revision":base,"tree":tree,"commit":commit,"publication_authorized":false}),
    )
}

pub fn restore_local(
    input: &[u8],
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = local_proposal(input, base)?;
    crate::git::restore_uv_https(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}
