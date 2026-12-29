//! Rebuild only exact standalone root pins, preserving unrelated lock records.
//! The supervisor attests to script and dependency metadata for both archives.
use super::{audit, descriptor, package, parse, provenance, version};
use crate::{Group, lockfile::shared::verify_archive, publish};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;
const BAD: &str = "unsupported Yarn Classic leaf transaction";
const MANIFEST: &str = "package.json";
const LOCK: &str = "yarn.lock";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub package: String,
    pub old: Evidence,
    pub new: Evidence,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub version: String,
    pub resolved: String,
    pub integrity: String,
    pub script_free_leaf: bool,
    pub tgz_base64: String,
}

impl Evidence {
    fn validate(&self, package: &str, expected: &str, remaining: &mut usize) -> Result<(), String> {
        *remaining = remaining.checked_sub(self.tgz_base64.len()).ok_or(BAD)?;
        if !self.script_free_leaf
            || self.version != expected
            || provenance(package, expected, &self.resolved, &self.integrity) != Some(true)
        {
            return Err(BAD.into());
        }
        verify_archive(&self.tgz_base64, &self.integrity).map_err(|_| BAD.into())
    }

    fn block(&self, name: &str) -> String {
        let Self {
            version,
            resolved,
            integrity,
            ..
        } = self;
        let q = if name.starts_with('@') { "\"" } else { "" };
        format!(
            "{q}{name}@{version}{q}:\n  version \"{version}\"\n  resolved \"{resolved}\"\n  integrity {integrity}\n"
        )
    }
}

// The complete graph was already parsed and all descriptors were reachable.
// Match canonical whole records to keep exact LF boundaries and preserve every
// unrelated byte. An incoming edge, including a second selector, blocks edits.
fn replace(mut source: &str, targets: &BTreeMap<&str, &Pair>) -> Option<String> {
    let mut edited = String::with_capacity(source.len());
    let mut seen = BTreeSet::new();
    while !source.is_empty() {
        let (line, rest) = source.split_once('\n')?;
        if let Some(edge) = line.strip_prefix("    ") {
            if targets.contains_key(package(edge.split_once(' ')?.0)?) {
                return None;
            }
        } else if !line.starts_with([' ', '#']) && !line.is_empty() {
            let (name, _) = descriptor(line.strip_suffix(':')?.split(", ").next()?)?;
            if let Some(pair) = targets.get(name) {
                source = source.strip_prefix(&pair.old.block(name))?;
                if !seen.insert(name) || !(source.is_empty() || source.starts_with('\n')) {
                    return None;
                }
                edited.push_str(&pair.new.block(name));
                continue;
            }
        }
        edited.push_str(line);
        edited.push('\n');
        source = rest;
    }
    (seen.len() == targets.len()).then_some(edited)
}

/// The input is a trusted snapshot and independent, name-bound archive evidence.
/// No registry request, package execution or filesystem write is performed.
pub fn propose(group: &Group, snapshot: &Files, trusted: &[Pair]) -> Result<Files, String> {
    let manifest = snapshot.get(MANIFEST).ok_or(BAD)?;
    let lock = snapshot.get(LOCK).ok_or(BAD)?;
    if snapshot.len() != 2
        || manifest.len() > 256 * 1024
        || lock.len() > 1024 * 1024
        || lock.contains('\r')
        || !(1..=256).contains(&trusted.len())
        || trusted.len() != group.updates.len()
    {
        return Err(BAD.into());
    }
    let mut expected = parse(manifest)?;
    if expected.get("peerDependencies").is_some() || expected.get("scripts").is_some() {
        return Err(BAD.into());
    }
    let before = audit(&expected, lock).ok_or(BAD)?;
    let mut targets = BTreeMap::new();
    for pair in trusted {
        if targets.insert(pair.package.as_str(), pair).is_some() {
            return Err(BAD.into());
        }
    }
    let mut remaining = 12 * 1024 * 1024;
    let mut planned = BTreeSet::new();
    for update in &group.updates {
        let dep = &update.dep;
        let name = dep.name.as_str();
        let pair = targets.get(name).ok_or(BAD)?;
        if dep.file != MANIFEST
            || dep.manager != "npm"
            || dep.datasource != "npm"
            || !planned.insert(name)
            || version(&dep.current).ok_or(BAD)? >= version(&update.next).ok_or(BAD)?
            || pair.old.integrity == pair.new.integrity
        {
            return Err(BAD.into());
        }
        let section = ["dependencies", "devDependencies"]
            .into_iter()
            .find(|s| expected[*s][name] == dep.current)
            .ok_or(BAD)?;
        pair.old.validate(name, &dep.current, &mut remaining)?;
        pair.new.validate(name, &update.next, &mut remaining)?;
        expected[section][name] = update.next.as_str().into();
    }
    let edited = replace(lock, &targets).ok_or(BAD)?;
    let mut patch = publish::reconstruct(group, snapshot).map_err(|_| BAD)?;
    let changed = patch.get(MANIFEST).ok_or(BAD)?;
    if changed.len() > 256 * 1024
        || edited.len() > 1024 * 1024
        || parse(changed)? != expected
        || audit(&expected, &edited) != Some(before)
    {
        return Err(BAD.into());
    }
    patch.insert(LOCK.into(), edited);
    Ok(patch)
}
