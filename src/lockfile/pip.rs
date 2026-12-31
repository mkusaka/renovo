//! Offline, paired replacement of Python requirements and complete hash rows.
//! No interpreter, package manager, artifact download or unpacking.
pub mod hash_set;

use super::review;
use crate::{Dependency, Group, planner};
use semver::Version;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    io::Read,
    ops::Range,
};

type Files = BTreeMap<String, String>;
const BAD: &str = "invalid hashed requirements review";
const MAX: usize = 1024 * 1024;

pub(crate) fn protected_path(file: &str) -> bool {
    let Some(name) = file.rsplit('/').next() else {
        return false;
    };
    name.contains("requirements")
        || name.starts_with("constraints")
        || file.split('/').any(|s| s == "requirements")
}

pub(crate) fn protected(file: &str, source: &str) -> bool {
    protected_path(file) && (source.contains("--hash") || source.contains("--require-hashes"))
}

fn sha(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
fn stable(raw: &str) -> Option<Version> {
    Version::parse(raw)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}

struct Pin {
    dep: Dependency,
    display: Range<usize>,
    literal: Range<usize>,
    hashes: Vec<Range<usize>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Legacy,
    HashSet,
}

// PEP 503 canonical identity for the separately opted-in hash-set mode.
// The original strict verifier continues to require the exact canonical spelling.
fn canonical_name(raw: &str) -> Option<Cow<'_, str>> {
    if raw.len() > 128
        || !raw.as_bytes().first()?.is_ascii_alphanumeric()
        || !raw.as_bytes().last()?.is_ascii_alphanumeric()
    {
        return None;
    }
    // Borrow the already-canonical common case, keeping legacy behavior
    // and avoiding an extra allocation for the duplicate-key check.
    if raw.split('-').all(|component| {
        !component.is_empty()
            && component
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    }) {
        return Some(Cow::Borrowed(raw));
    }
    let mut name = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() {
            name.push(byte.to_ascii_lowercase() as char);
        } else if b"-_.".contains(&byte) {
            if !name.ends_with('-') {
                name.push('-');
            }
        } else {
            return None;
        }
    }
    Some(Cow::Owned(name))
}

fn parse(file: &str, source: &str) -> Option<Vec<Pin>> {
    parse_for(file, source, Scope::Legacy)
}

fn parse_for(file: &str, source: &str, scope: Scope) -> Option<Vec<Pin>> {
    let basename = file.rsplit('/').next()?;
    if !crate::git::valid_path(file)
        || file.len() > 256
        || !basename.starts_with("requirements")
        || !basename.ends_with(".txt")
        || !file
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._/".contains(&c))
        || source.len() > MAX
        || source.contains(['\r', '\0'])
        || !source.ends_with('\n')
    {
        return None;
    }
    let mut pins = Vec::new();
    let mut names = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut lines = source.lines();
    let mut offset = 0;
    let mut required = false;
    while let Some(line) = lines.next() {
        let start = offset;
        offset += line.len() + 1;
        if line.is_empty() || line.trim_start().starts_with('#') {
            if line.ends_with('\\') || line.contains("renovate:") {
                return None;
            }
            continue;
        }
        if line == "--require-hashes" && pins.is_empty() && !required {
            required = true;
            continue;
        }
        let header = line.strip_suffix(" \\")?;
        let (name, current) = header.split_once("==")?;
        stable(current)?;
        // One canonical PEP 503 name. Aliases differing in case, separator
        // runs or underscores are not separate approval identities.
        let canonical = canonical_name(name)?;
        if pins.len() >= 4096 || (scope == Scope::Legacy && canonical.as_ref() != name) {
            return None;
        }
        let package = canonical.as_ref().to_owned();
        if !names.insert(canonical) {
            return None;
        }
        let hash_limit = match scope {
            Scope::Legacy => 2,
            Scope::HashSet => hash_set::MAX_HASHES,
        };
        let mut hashes = Vec::new();
        loop {
            let line = lines.next()?;
            let raw = line.strip_prefix("    --hash=sha256:")?;
            let value = raw.strip_suffix(" \\").unwrap_or(raw);
            if hashes.len() >= hash_limit || !digest(value) || !seen.insert(value) {
                return None;
            }
            let pos = offset + line.len() - raw.len();
            hashes.push(pos..pos + 64);
            offset += line.len() + 1;
            if value == raw {
                break;
            }
        }
        let dep = Dependency {
            manager: "pip_requirements".into(),
            datasource: "pypi".into(),
            name: package,
            current: current.into(),
            file: file.into(),
        };
        pins.push(Pin {
            dep,
            display: start..start + name.len(),
            literal: start + name.len() + 2..start + header.len(),
            hashes,
        });
    }
    (!pins.is_empty()).then_some(pins)
}

fn input(files: &Files) -> Option<(&str, &str)> {
    let (file, text) = files.first_key_value()?;
    (files.len() == 1).then_some((file, text))
}

// The same four-MiB wire budget covers both a single project and a shared
// release catalog. Decode straight into the planner's sorted index without
// materializing a second tree or silently replacing a decoded source key.
struct Releases(BTreeMap<String, Vec<String>>);

impl<'de> Deserialize<'de> for Releases {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Catalog;
        impl<'de> serde::de::Visitor<'de> for Catalog {
            type Value = Releases;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a release index with distinct source keys")
            }

            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                mut map: M,
            ) -> Result<Releases, M::Error> {
                let mut index = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    let std::collections::btree_map::Entry::Vacant(entry) = index.entry(key) else {
                        return Err(serde::de::Error::custom("duplicate release source"));
                    };
                    entry.insert(map.next_value()?);
                }
                Ok(Releases(index))
            }
        }
        d.deserialize_map(Catalog)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    schema: u8,
    #[serde(deserialize_with = "review::files::<1, _>")]
    files: Files,
    config: Option<String>,
    releases: Option<Releases>,
}

/// Planning is optional. A supplied release index must cover the entire
/// enabled input. A plan grants no right to edit a version independently.
pub fn inspect(reader: impl Read) -> Result<Value, &'static str> {
    let req: Inventory = crate::unique_json::read_object(reader, 4 * MAX as u64).ok_or(BAD)?;
    if req.schema != 1 {
        return Err(BAD);
    }
    let (file, source) = input(&req.files).ok_or(BAD)?;
    let pins = parse(file, source).ok_or(BAD)?;
    let hashes: usize = pins.iter().map(|p| p.hashes.len()).sum();
    let deps: Vec<_> = pins.into_iter().map(|p| p.dep).collect();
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
        json!({"schema":1,"source_sha256":sha(source),"dependencies":deps,"hashes":hashes,"groups":groups}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    filename: String,
    sha256: String,
    yanked: bool,
    data_base64: String,
}

impl Artifact {
    fn check(&self, package: &str, version: &str, budget: &mut usize) -> Option<bool> {
        *budget = budget.checked_sub(self.data_base64.len())?;
        let base = package.replace('-', "_");
        let (wheel, magic): (bool, &[u8]) =
            if self.filename == format!("{base}-{version}-py3-none-any.whl") {
                (true, b"PK\x03\x04")
            } else if self.filename == format!("{base}-{version}.tar.gz") {
                (false, &[31, 139, 8])
            } else {
                return None;
            };
        if self.yanked
            || !digest(&self.sha256)
            || !super::graph::archive_sha256(&self.data_base64, magic, &self.sha256)
        {
            return None;
        }
        Some(wheel)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    package: String,
    #[serde(deserialize_with = "review::objects_up_to::<2, _, _>")]
    old: Vec<Artifact>,
    #[serde(deserialize_with = "review::objects_up_to::<2, _, _>")]
    new: Vec<Artifact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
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

fn replace(req: &Review, file: &str, source: &str) -> Option<String> {
    let pins = parse(file, source)?;
    if req.source_sha256 != sha(source)
        || !(1..=256).contains(&req.trusted.len())
        || req.trusted.len() != req.group.updates.len()
    {
        return None;
    }
    let mut receipts: BTreeMap<_, _> = req
        .trusted
        .iter()
        .map(|a| (a.package.as_str(), a))
        .collect();
    let mut pending: BTreeMap<_, _> = pins.iter().map(|p| (p.dep.name.as_str(), p)).collect();
    let mut changes = Vec::new();
    let mut budget = 12 * MAX;
    let mut used: BTreeSet<&str> = pins
        .iter()
        .flat_map(|pin| pin.hashes.iter().map(|r| &source[r.clone()]))
        .collect();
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
        let mut kinds = BTreeSet::new();
        for ((span, old), new) in pin.hashes.iter().zip(&approval.old).zip(&approval.new) {
            if source[span.clone()] != old.sha256 || !used.insert(new.sha256.as_str()) {
                return None;
            }
            let wheel = old.check(name, &dep.current, &mut budget)?;
            if !kinds.insert(wheel) || new.check(name, &update.next, &mut budget)? != wheel {
                return None;
            }
            changes.push((span.clone(), new.sha256.as_str()));
        }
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
    (sha(&output) == req.replacement_sha256 && parse(file, &output)?.len() == pins.len())
        .then_some(output)
}

/// Sealed exact legacy single-file review. Neither a raw candidate map
/// nor the newer hash-set receipt can exercise this authority.
pub(crate) struct LegacyProposal {
    originals: Files,
    changes: Files,
}

impl LegacyProposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked_proposal(bytes: &[u8], name: &str, base: &str) -> Result<LegacyProposal, &'static str> {
    if bytes.len() > 16 * MAX
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || base.bytes().all(|b| b == b'0')
    {
        return Err(BAD);
    }
    let req: Review = crate::unique_json::from_object(bytes).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    let (file, source) = input(&req.files).ok_or(BAD)?;
    let proposed = Files::from([(file.to_owned(), replace(&req, file, source).ok_or(BAD)?)]);
    Ok(LegacyProposal {
        originals: req.files,
        changes: proposed,
    })
}

pub(crate) fn checked(
    bytes: &[u8],
    name: &str,
    base: &str,
) -> Result<(Files, Files), &'static str> {
    let proposal = checked_proposal(bytes, name, base)?;
    Ok((proposal.originals, proposal.changes))
}

/// This read-only local stage observation rechecks the complete strict
/// legacy artifact receipt and exact committed single-file candidate.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    const ERROR: &str = "hashed requirements reviewed local stage check failed";
    let proposal = checked_proposal(input, name, base)?;
    crate::git::check_pip_legacy_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(
        json!({"files":1,"tree":tree,"commit":commit,"revision":base,
              "reviewed_only":true,"remote_stage":false}),
    )
}

/// Recover the exact local legacy candidate only after the same complete
/// independent strict receipt is verified anew. No remote stage granted.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    const ERROR: &str = "hashed requirements restoration failed";
    let proposal = checked_proposal(input, name, base)?;
    crate::git::restore_pip_legacy(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(json!({"restored":true,"commit":commit}))
}
