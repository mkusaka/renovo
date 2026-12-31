//! Projection of direct development ranges onto verified Yarn v1
//! records. The resolved versions, provenance and record bodies never change.
use super::super::graph::rewrite;
pub use super::super::graph::{Consistency, PolicyPreview, Preview};
use super::{descriptor, package, quoted, verify, version};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported Yarn development pin preview";

#[derive(Deserialize)]
struct Manifest<'a> {
    #[serde(rename = "devDependencies", default, borrow)]
    dev: BTreeMap<&'a str, &'a str>,
}

fn project(manifest: &str, lock: &str, excluded: &BTreeSet<String>) -> Option<Preview> {
    let mut expected = verify(manifest, lock).ok()?;
    let Manifest { dev } = serde_json::from_str(manifest).ok()?;
    let mut pending = BTreeMap::new();
    for (name, spec) in dev {
        if version(spec).is_none() {
            version(spec.strip_prefix(['^', '~'])?)?;
            if !excluded.contains(name) {
                pending.insert(name, spec);
            }
        }
    }
    let pins = pending.len();
    // Every dependency edge in a verified v1 graph is reachable. Its
    // selector must survive even if a direct development root is pinned.
    let mut shared = BTreeSet::new();
    for edge in lock.lines().filter_map(|line| line.strip_prefix("    ")) {
        let (name, value) = edge.split_once(' ')?;
        let name = package(name)?;
        if pending.get(name) == Some(&quoted(value)?) {
            shared.insert(name);
        }
    }
    let mut manifests = Vec::with_capacity(pins);
    let mut headers = Vec::with_capacity(pins);
    let mut lines = lock.lines().peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with([' ', '#']) {
            continue;
        }
        let header = line.strip_suffix(':')?;
        let (name, _) = descriptor(header.split(", ").next()?)?;
        let Some(&old) = pending.get(name) else {
            continue;
        };
        let resolved = quoted(lines.peek()?.strip_prefix("  version ")?)?;
        let mut exact = false;
        let mut target = None;
        for item in header.split(", ") {
            let (_, spec) = descriptor(item)?;
            exact |= spec == resolved;
            if old == spec {
                target = Some((item, spec));
            }
        }
        let Some((target, spec)) = target else {
            continue;
        };
        pending.remove(name);
        manifests.push((old, resolved));
        let retain = shared.contains(name);
        if retain && exact {
            continue;
        }
        if !retain && !exact {
            headers.push((spec, resolved.to_owned()));
            continue;
        }
        // Only the target descriptor changes. Existing exact selectors
        // can be reused because verification enforces a single record per
        // (name, version), even when multiple versions of a name exist.
        let mut items: Vec<_> = header
            .split(", ")
            .filter(|item| retain || *item != target)
            .collect();
        let pinned;
        if !exact {
            let quote = if name.starts_with('@') { "\"" } else { "" };
            pinned = format!("{quote}{name}@{resolved}{quote}");
            let index = items
                .iter()
                .position(|item| *item > pinned.as_str())
                .unwrap_or(items.len());
            items.insert(index, &pinned);
        }
        if retain {
            expected.selectors += 1;
        }
        if exact {
            expected.selectors = expected.selectors.checked_sub(1)?;
        }
        headers.push((header, items.join(", ")));
    }
    if !pending.is_empty() {
        return None;
    }
    let manifest = rewrite(manifest, manifests)?;
    let lock = rewrite(
        lock,
        headers
            .iter()
            .map(|(old, new)| (*old, new.as_str()))
            .collect(),
    )?;
    if verify(&manifest, &lock).ok()? != expected {
        return None;
    }
    Some(Preview {
        schema: 1,
        pins,
        manifest,
        lock,
    })
}

/// Uses the same bounded, strict envelope as verify-yarn-graph. The output
/// is a preview only and cannot be submitted as a verified publication.
pub fn preview(input: impl Read) -> Result<Preview, &'static str> {
    let (manifest, lock) = super::super::graph::read(input).ok_or(BAD)?;
    project(&manifest, &lock, &BTreeSet::new()).ok_or(BAD)
}

/// Require an explicit policy which selects all npm development dependencies
/// before running the same read-only graph preview.
pub fn preview_with_policy(input: impl Read) -> Result<PolicyPreview, &'static str> {
    super::super::graph::policy_preview(input, project, false).ok_or(BAD)
}

/// Observe a policy-selected subset. Excluded declarations still participate
/// in validation of the complete supported graph.
pub fn preview_selected(input: impl Read) -> Result<PolicyPreview, &'static str> {
    super::super::graph::policy_preview(input, project, true).ok_or(BAD)
}

/// Check exact candidate bytes against the caller's policy and original files.
/// This cannot establish provenance or authorize a write.
pub fn verify_candidate(input: impl Read, selected: bool) -> Result<Consistency, &'static str> {
    super::super::graph::consistency(input, project, selected).ok_or(BAD)
}

/// Read the original policy and files from the expected local Git HEAD.
pub fn verify_committed(
    input: impl Read,
    base: &str,
    selected: bool,
) -> Result<Consistency, &'static str> {
    super::super::graph::committed(input, project, selected, base, "yarn.lock").ok_or(BAD)
}

/// Create a local review branch only with a supervisor-approved digest.
/// Never accept an approval digest from the process proposing the edit.
pub fn review_branch(
    input: impl Read,
    base: &str,
    expected: &str,
    selected: bool,
) -> Result<crate::git::Published, &'static str> {
    super::super::graph::review_branch(input, project, selected, base, "yarn.lock", expected)
        .ok_or("development pin review branch rejected")
}

/// Exact source-selected current-only branch component. No Git writes,
/// artifact solver or general original policy/publication authority.
// The finite original Yarn source branch caller follows the independent
// Pi gate. Keep this wrapper and its graph tests test-only until it is used
// by that separately reviewed production scope.
#[cfg(test)]
pub(crate) fn reviewed_original_pins(
    manifest: &str,
    lock: &str,
    config: &str,
    selector: &[(String, String, String)],
    exact_candidate_manifest: &str,
) -> Result<crate::lockfile::OriginalPinsProjection, &'static str> {
    super::super::graph::original_pins(
        manifest,
        lock,
        config,
        selector,
        exact_candidate_manifest,
        "yarn.lock",
        project,
    )
    .ok_or(BAD)
}
