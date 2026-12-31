//! Exact standalone Cargo bare default-caret lock-only receipt. The
//! existing graph pair verifier independently regenerates its virtual
//! target pin, while the actual original manifest bytes remain unchanged.
use super::{Approval, LOCK, MANIFEST, approvals, checksum_like, parse, propose, version, wire};
use crate::Group;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;
const BAD: &str = "invalid or unsupported Cargo default-caret lock-only pair";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldArchive {
    package: String,
    version: String,
    checksum: String,
    crate_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    revision: String,
    #[serde(deserialize_with = "wire::group")]
    group: Group,
    #[serde(deserialize_with = "wire::files::<2, _>")]
    files: Files,
    #[serde(deserialize_with = "approvals")]
    trusted: Vec<Approval>,
    #[serde(deserialize_with = "wire::objects")]
    old_archives: Vec<OldArchive>,
}

/// Both original files and both resulting files are sealed. Only the
/// lock changes; the unchanged original manifest is bound on recovery.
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

fn bare(value: &str) -> Option<semver::Version> {
    let parsed = version(value).ok()?;
    (parsed.to_string() == value).then_some(parsed)
}

fn check(req: Request) -> Option<Proposal> {
    if req.files.len() != 2
        || req.group.updates.is_empty()
        || req.group.updates.len() != req.trusted.len()
        || req.trusted.len() != req.old_archives.len()
        || req
            .trusted
            .iter()
            .any(|receipt| receipt.workspace_sha256.is_some())
    {
        return None;
    }
    let raw = req.files.get(MANIFEST)?;
    if raw.len() > 1024 * 1024 {
        return None;
    }
    let manifest = parse(raw).ok()?;
    // The actual observed standalone root has only a normal dependency
    // table of literal stable declarations, no workspace, alias, source,
    // target/feature/toolchain override or arbitrary build metadata.
    if manifest.len() != 2 {
        return None;
    }
    let root = manifest.get("package")?.as_table()?;
    if root.len() != 3
        || root.get("edition")?.as_str()? != "2021"
        || bare(root.get("version")?.as_str()?).is_none()
    {
        return None;
    }
    let dependencies = manifest.get("dependencies")?.as_table()?;
    if dependencies.iter().any(|(_, item)| {
        item.as_str()
            .and_then(|raw| bare(raw.strip_prefix('=').unwrap_or(raw)))
            .is_none()
    }) {
        return None;
    }
    let mut current: BTreeMap<_, _> = req
        .old_archives
        .iter()
        .map(|row| (row.package.as_str(), row))
        .collect();
    let mut targets: BTreeMap<_, _> = req
        .trusted
        .iter()
        .map(|row| (row.package.as_str(), row))
        .collect();
    if current.len() != req.old_archives.len() || targets.len() != req.trusted.len() {
        return None;
    }
    let mut remaining = 12 * 1024 * 1024usize;
    for update in &req.group.updates {
        let dep = &update.dep;
        let old = current.remove(dep.name.as_str())?;
        let new = targets.remove(dep.name.as_str())?;
        // Match the actual original scalar TOML declaration, not merely
        // the supervisor's normalized current version. '=' cannot move.
        if dependencies.get(&dep.name)?.as_str()? != dep.current
            || dep.file != MANIFEST
            || dep.manager != "cargo"
            || dep.datasource != "crate"
            || old.version != dep.current
            || new.version != update.next
            || old.checksum != new.previous_checksum
            || old.checksum == new.checksum
        {
            return None;
        }
        let from = bare(&dep.current)?;
        let to = bare(&update.next)?;
        if to <= from || !semver::VersionReq::parse(&dep.current).ok()?.matches(&to) {
            return None;
        }
        remaining = remaining.checked_sub(old.crate_base64.len())?;
        if !crate::lockfile::graph::archive_sha256(
            &old.crate_base64,
            &[0x1f, 0x8b, 8],
            &old.checksum,
        ) {
            return None;
        }
    }
    if !current.is_empty() || !targets.is_empty() {
        return None;
    }
    // Existing independently verified direct graph resolution proves all
    // selected lock version/checksum edits and unchanged edges. The
    // temporary target pin is only a verification projection, valid
    // against the independently checked original bare caret ranges.
    let mut changes = propose(&req.group, &req.files, &req.trusted).ok()?;
    if changes.len() != 2
        || changes
            .get(LOCK)
            .is_none_or(|lock| req.files.get(LOCK) == Some(lock))
    {
        return None;
    }
    changes.insert(MANIFEST.into(), raw.clone());
    Some(Proposal {
        originals: req.files,
        changes,
    })
}

fn proposal(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    if input.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !checksum_like(base)
    {
        return Err(BAD);
    }
    let req: Request = crate::unique_json::from_object(input).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    check(req).ok_or(BAD)
}

pub fn review(input: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    let mut result = proposal(input, name, base)?.changes;
    result.remove(MANIFEST);
    Ok(result)
}

pub fn branch(input: &[u8], name: &str, base: &str) -> Result<crate::git::Published, &'static str> {
    let proposal = proposal(input, name, base)?;
    crate::git::create_cargo_lock_only_branch(base, &proposal)
        .map_err(|_| "Cargo lock-only publication failed")
}

pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = proposal(input, name, base)?;
    let files = crate::git::check_cargo_lock_only_stage(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(
        json!({"files":files,"revision":base,"tree":tree,"commit":commit,"publication_authorized":false}),
    )
}

pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = proposal(input, name, base)?;
    crate::git::restore_cargo_lock_only(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(json!({"restored":true,"commit":commit}))
}
