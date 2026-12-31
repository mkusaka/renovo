//! Independently reviewed hashed requirements with exact ordered wheel tags.
//! No package installation, archive inflation, lock solving or remote authority.
use super::{
    Artifact, Files, Inventory, MAX, Releases, Scope, digest, input, parse_for, review, sha, stable,
};
use crate::{Group, planner};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported hashed requirements artifact set";
pub(super) const MAX_HASHES: usize = 32;

/// Preserve the spelling from the requirements file separately from the
/// canonical package identity used for releases and independent receipts.
pub fn inspect(reader: impl Read) -> Result<Value, &'static str> {
    let req: Inventory = crate::unique_json::read_object(reader, 4 * MAX as u64).ok_or(BAD)?;
    if req.schema != 1 {
        return Err(BAD);
    }
    let (file, source) = input(&req.files).ok_or(BAD)?;
    let pins = parse_for(file, source, Scope::HashSet).ok_or(BAD)?;
    let hashes: usize = pins.iter().map(|pin| pin.hashes.len()).sum();
    let declarations: Vec<_> = pins
        .iter()
        .map(|pin| {
            json!({
                "name": &source[pin.display.clone()], "package": pin.dep.name, "version": pin.dep.current,
                "hashes": pin.hashes.len(),
            })
        })
        .collect();
    let deps: Vec<_> = pins.into_iter().map(|pin| pin.dep).collect();
    let groups = match (req.config, req.releases) {
        (None, None) => None,
        (Some(config), Some(Releases(releases))) => {
            let (groups, warnings) =
                planner::plan_with_diagnostics(&config, &deps, &releases).map_err(|_| BAD)?;
            if !warnings.is_empty() {
                return Err(BAD);
            }
            Some(groups)
        }
        _ => return Err(BAD),
    };
    Ok(
        json!({"schema":1,"source_sha256":sha(source),"declarations":declarations,
               "dependencies":deps,"hashes":hashes,"groups":groups}),
    )
}

// Wheel identity is the exact approved Python-ABI-platform tag triple.
// Compressed dot-separated tag segments are retained as literal identities;
// we do not claim to evaluate their compatibility with the running Python.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Identity<'a> {
    Wheel(&'a str),
    Sdist,
}

fn valid_tag(tag: &str) -> bool {
    tag.split('.').all(|component| {
        !component.is_empty()
            && component.as_bytes()[0].is_ascii_alphanumeric()
            && component.as_bytes()[component.len() - 1].is_ascii_alphanumeric()
            && component
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

fn identity<'a>(filename: &'a str, name: &str, version: &str) -> Option<Identity<'a>> {
    if filename.len() > 256 {
        return None;
    }
    let stem = format!("{}-{version}", name.replace('-', "_"));
    let tail = filename.strip_prefix(&stem)?;
    if tail == ".tar.gz" {
        return Some(Identity::Sdist);
    }
    let tags = tail.strip_prefix('-')?.strip_suffix(".whl")?;
    let mut parts = tags.split('-');
    if !valid_tag(parts.next()?)
        || !valid_tag(parts.next()?)
        || !valid_tag(parts.next()?)
        || parts.next().is_some()
    {
        return None;
    }
    Some(Identity::Wheel(tags))
}

fn artifact<'a>(
    record: &'a Artifact,
    name: &str,
    version: &str,
    budget: &mut usize,
) -> Option<Identity<'a>> {
    *budget = budget.checked_sub(record.data_base64.len())?;
    let id = identity(&record.filename, name, version)?;
    let magic: &[u8] = match id {
        Identity::Wheel(_) => b"PK\x03\x04",
        Identity::Sdist => &[31, 139, 8],
    };
    if record.yanked
        || !digest(&record.sha256)
        || !super::super::graph::archive_sha256(&record.data_base64, magic, &record.sha256)
    {
        return None;
    }
    Some(id)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    package: String,
    #[serde(deserialize_with = "review::objects_up_to::<MAX_HASHES, _, _>")]
    old: Vec<Artifact>,
    #[serde(deserialize_with = "review::objects_up_to::<MAX_HASHES, _, _>")]
    new: Vec<Artifact>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    schema: u8,
    revision: String,
    #[serde(deserialize_with = "review::group")]
    group: Group,
    #[serde(deserialize_with = "review::files::<1, _>")]
    files: Files,
    source_sha256: String,
    replacement_sha256: String,
    #[serde(deserialize_with = "review::objects")]
    trusted: Vec<Approval>,
}

fn propose(req: &Review, file: &str, source: &str) -> Option<String> {
    let pins = parse_for(file, source, Scope::HashSet)?;
    if sha(source) != req.source_sha256
        || !(1..=256).contains(&req.trusted.len())
        || req.trusted.len() != req.group.updates.len()
    {
        return None;
    }
    let mut receipts: BTreeMap<_, _> = req
        .trusted
        .iter()
        .map(|record| (record.package.as_str(), record))
        .collect();
    if receipts.len() != req.trusted.len() {
        return None;
    }
    let mut pending: BTreeMap<_, _> = pins
        .iter()
        .map(|pin| (pin.dep.name.as_str(), pin))
        .collect();
    let mut used: BTreeSet<_> = pins
        .iter()
        .flat_map(|pin| pin.hashes.iter().map(|span| &source[span.clone()]))
        .collect();
    let mut budget = 12 * MAX;
    let mut changes = Vec::new();
    for update in &req.group.updates {
        let dep = &update.dep;
        let name = dep.name.as_str();
        let pin = pending.remove(name)?;
        let approval = receipts.remove(name)?;
        if dep != &pin.dep
            || stable(&dep.current)? >= stable(&update.next)?
            || approval.old.len() != pin.hashes.len()
            || approval.new.len() != pin.hashes.len()
        {
            return None;
        }
        changes.push((pin.literal.clone(), update.next.as_str()));
        let mut identities = BTreeSet::new();
        for ((span, old), new) in pin.hashes.iter().zip(&approval.old).zip(&approval.new) {
            if source.get(span.clone())? != old.sha256 || !used.insert(new.sha256.as_str()) {
                return None;
            }
            let id = artifact(old, name, &dep.current, &mut budget)?;
            if artifact(new, name, &update.next, &mut budget)? != id || !identities.insert(id) {
                return None;
            }
            changes.push((span.clone(), new.sha256.as_str()));
        }
    }
    if !receipts.is_empty() {
        return None;
    }
    changes.sort_unstable_by_key(|(range, _)| range.start);
    let mut output = String::with_capacity(source.len());
    let mut last = 0;
    for (span, replacement) in changes {
        output.push_str(source.get(last..span.start)?);
        output.push_str(replacement);
        last = span.end;
    }
    output.push_str(source.get(last..)?);
    if sha(&output) != req.replacement_sha256 {
        return None;
    }
    let result = parse_for(file, &output, Scope::HashSet)?;
    if result.len() != pins.len()
        || result.iter().zip(&pins).any(|(after, before)| {
            after.dep.name != before.dep.name
                || output[after.display.clone()] != source[before.display.clone()]
                || after.hashes.len() != before.hashes.len()
        })
    {
        return None;
    }
    // All non-target spans were copied verbatim above. Reparse also binds
    // every untouched declaration and hash value to the original inventory.
    for after in &result {
        if let Some(before) = pending.get(after.dep.name.as_str())
            && (after.dep != before.dep
                || after
                    .hashes
                    .iter()
                    .zip(&before.hashes)
                    .any(|(a, b)| output[a.clone()] != source[b.clone()]))
        {
            return None;
        }
    }
    Some(output)
}

/// Sealed exact hash-set proposal. The legacy receipt and arbitrary
/// file maps cannot enter the separately guarded local constructor.
pub(crate) struct HashSetProposal {
    file: String,
    originals: Files,
    changes: Files,
}

impl HashSetProposal {
    pub(crate) fn file(&self) -> &str {
        &self.file
    }
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked(bytes: &[u8], name: &str, base: &str) -> Result<HashSetProposal, &'static str> {
    if bytes.len() > 16 * MAX
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        || base.bytes().all(|byte| byte == b'0')
    {
        return Err(BAD);
    }
    let req: Review = crate::unique_json::from_object(bytes).map_err(|_| BAD)?;
    if req.schema != 1 || req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    let (file, source) = input(&req.files).ok_or(BAD)?;
    let file = file.to_owned();
    let changes = Files::from([(file.clone(), propose(&req, &file, source).ok_or(BAD)?)]);
    Ok(HashSetProposal {
        file,
        originals: req.files,
        changes,
    })
}

/// Verify the exact same approved artifact identities in the same order.
/// The returned file map is only a proposal, never a write operation.
pub fn verify(bytes: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    Ok(checked(bytes, name, base)?.changes)
}

/// Local-only explicit branch; the sealed independent hash-set proposal
/// must additionally satisfy the actual immutable closed input roster.
pub fn branch(bytes: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    const ERROR: &str = "hashed requirements artifact-set branch publication failed";
    let proposal = checked(bytes, name, base)?;
    let published = crate::git::create_pip_hash_set_branch(base, &proposal).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

/// Read-only observation of the exact live local hash-set candidate.
/// Recheck the complete independent hash-set receipt and actual closed
/// tracked scope; grant no legacy or remote publication authority.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    const ERROR: &str = "hashed requirements artifact-set reviewed local stage check failed";
    let proposal = checked(input, name, base)?;
    crate::git::check_pip_hash_set_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(
        json!({"files":1,"tree":tree,"commit":commit,"revision":base,
              "reviewed_only":true,"remote_stage":false}),
    )
}

/// Recover only the exact withdrawn local hash-set candidate after the
/// complete same hash-set receipt and immutable roster are checked anew.
/// Neither the generic nor the legacy recovery path gains new authority.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    const ERROR: &str = "hashed requirements artifact-set restoration failed";
    let proposal = checked(input, name, base)?;
    crate::git::restore_pip_hash_set(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(json!({"restored":true,"commit":commit}))
}
