//! Rebuild only exact standalone root pins, preserving unrelated lock records.
//! The supervisor attests to script and dependency metadata for both archives.
use super::{audit, descriptor, package, parse, provenance};
pub use crate::lockfile::leaf::{Evidence, Pair};
use crate::{Group, publish};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;
const BAD: &str = "unsupported Yarn Classic leaf transaction";
const MANIFEST: &str = "package.json";
const LOCK: &str = "yarn.lock";

impl Evidence {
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
    {
        return Err(BAD.into());
    }
    let mut expected = parse(manifest)?;
    if expected.get("peerDependencies").is_some() || expected.get("scripts").is_some() {
        return Err(BAD.into());
    }
    let before = audit(&expected, lock).ok_or(BAD)?;
    let targets =
        crate::lockfile::leaf::approvals("npm", group, trusted, &mut expected, |n, v, r, i| {
            provenance(n, v, r, i) == Some(true)
        })?;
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
