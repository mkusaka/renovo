//! Distinct read-only exact uv local find-links before/after leaf pair.
//! The observed uv.lock has no wheel artifact hash or size; independently
//! supplied receipts establish only their own compressed byte identities.
use super::{
    MIRROR, document, entries, leaf, name,
    pair_common::{
        Snapshot, Tool, base_lock_edits, edit, exact_snapshot, manifest_version, rewrite, stem,
        tool,
    },
    project, receipts, stable,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Read};

const BAD: &str = "invalid or unsupported reviewed uv local leaf lock pair";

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

fn check(review: &Review) -> Option<Report> {
    if review.schema != 1
        || review.authority != MIRROR
        || !tool(&review.tool)
        || !name(&review.package)
        || !stable(&review.current)
        || !stable(&review.next)
        || semver::Version::parse(&review.current).ok()?
            >= semver::Version::parse(&review.next).ok()?
    {
        return None;
    }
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
    let old = leaf(old_entry, &old_project)?;
    let new = leaf(new_entry, &new_project)?;
    if old.len() != new.len() {
        return None;
    }
    let count = receipts(&old, &review.original.trusted)?
        .checked_add(receipts(&new, &review.candidate.trusted)?)?;
    let mut hashes = BTreeSet::new();
    if !review
        .original
        .trusted
        .iter()
        .chain(&review.candidate.trusted)
        .all(|receipt| hashes.insert(receipt.sha256.as_str()))
    {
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
    let wheel_values = old_entry.get("wheels")?.as_array()?;
    for ((before, after), value) in old.iter().zip(&new).zip(wheel_values) {
        if before.strip_prefix(&old_stem)? != after.strip_prefix(&new_stem)? {
            return None;
        }
        edits.push(edit(
            &review.original.lock,
            value.as_inline_table()?.get("path")?,
            before,
            after,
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
        original_manifest_sha256: review.original.manifest_sha256.clone(),
        original_lock_sha256: review.original.lock_sha256.clone(),
        candidate_manifest_sha256: review.candidate.manifest_sha256.clone(),
        candidate_lock_sha256: review.candidate.lock_sha256.clone(),
        original_wheel_order: old.into_iter().map(str::to_owned).collect(),
        candidate_wheel_order: new.into_iter().map(str::to_owned).collect(),
        supplied_receipts_sha256_verified: count,
        lock_hashes_bound: 0,
        lock_sizes_bound: 0,
        consistent: true,
        tool_receipt_bound: true,
        lock_hash_bound: false,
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
