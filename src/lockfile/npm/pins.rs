//! Narrow npm v3 root development pins. No resolution, lifecycle script,
//! transitive package record or published artifact can be changed here.
pub use super::super::graph::{Consistency, PolicyPreview, Preview};
use super::super::{graph as preview_graph, native, parse};
use super::{GraphMode, LOCK, graph, stable};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported npm development pin preview";

#[derive(Deserialize)]
struct Manifest<'a> {
    #[serde(rename = "devDependencies", borrow)]
    dev: BTreeMap<&'a str, &'a str>,
}

// Compare unchanged intervals against the original bytes, independently
// of the native editor. Borrow only the direct root declarations. The
// strict graph pass has already rejected duplicate keys and ambiguous names.
fn exact_lock(source: &str, candidate: &str, specs: &BTreeMap<&str, &str>) -> Option<()> {
    #[derive(Deserialize)]
    struct Lock<'a> {
        #[serde(borrow)]
        packages: Packages<'a>,
    }
    #[derive(Deserialize)]
    struct Packages<'a> {
        #[serde(borrow, rename = "")]
        root: Manifest<'a>,
    }
    let doc: Lock = serde_json::from_str(source).ok()?;
    let mut intervals = Vec::with_capacity(specs.len());
    for (name, resolved) in specs {
        let old = *doc.packages.root.dev.get(name)?;
        let offset = (old.as_ptr() as usize).checked_sub(source.as_ptr() as usize)?;
        intervals.push((offset, old, *resolved));
    }
    intervals.sort_unstable_by_key(|item| item.0);
    let mut remaining = candidate;
    let mut cursor = 0;
    for (offset, old, resolved) in intervals {
        remaining = remaining
            .strip_prefix(source.get(cursor..offset)?)?
            .strip_prefix(resolved)?;
        cursor = offset.checked_add(old.len())?;
        if source.get(offset..cursor)? != old {
            return None;
        }
    }
    (remaining == source.get(cursor..)?).then_some(())
}

fn project(manifest: &str, lock: &str, excluded: &BTreeSet<String>) -> Option<Preview> {
    let mut expected_manifest = parse(manifest).ok()?;
    let expected_lock = parse(lock).ok()?;
    let original = graph(&expected_manifest, &expected_lock, GraphMode::DevPins)?;
    let Manifest { dev } = serde_json::from_str(manifest).ok()?;
    if !(1..=256).contains(&dev.len()) {
        return None;
    }
    let mut edits = Vec::new();
    let mut specs = BTreeMap::new();
    for (name, spec) in dev {
        let resolved =
            expected_lock["packages"][format!("node_modules/{name}")]["version"].as_str()?;
        stable(resolved)?;
        if spec == resolved {
            continue;
        }
        stable(spec.strip_prefix(['^', '~'])?)?;
        // The graph validator checks the complete requirement, including
        // the version of any declaration excluded by local policy.
        if !excluded.contains(name) {
            edits.push((spec, resolved));
            specs.insert(name, resolved);
        }
    }
    let pins = edits.len();
    let manifest = preview_graph::rewrite(manifest, edits)?;
    let candidate = native::npm_floors(lock, &specs).ok()?;
    exact_lock(lock, &candidate, &specs)?;
    for (name, resolved) in specs {
        expected_manifest["devDependencies"][name] = resolved.into();
    }
    // No candidate bytes outside the selected root literals can differ.
    // Release the old graph before strict parsing and auditing the new one.
    drop(expected_lock);
    let lock = candidate;
    let actual_manifest = parse(&manifest).ok()?;
    let actual_lock = parse(&lock).ok()?;
    if expected_manifest != actual_manifest
        || graph(&actual_manifest, &actual_lock, GraphMode::DevPins)? != original
    {
        return None;
    }
    Some(Preview {
        schema: 1,
        pins,
        manifest,
        lock,
    })
}

pub fn preview(input: impl Read) -> Result<Preview, &'static str> {
    let (manifest, lock) = preview_graph::read(input).ok_or(BAD)?;
    project(&manifest, &lock, &BTreeSet::new()).ok_or(BAD)
}

pub fn preview_with_policy(input: impl Read) -> Result<PolicyPreview, &'static str> {
    preview_graph::policy_preview(input, project, false).ok_or(BAD)
}

pub fn preview_selected(input: impl Read) -> Result<PolicyPreview, &'static str> {
    preview_graph::policy_preview(input, project, true).ok_or(BAD)
}

pub fn verify_candidate(input: impl Read, selected: bool) -> Result<Consistency, &'static str> {
    preview_graph::consistency(input, project, selected).ok_or(BAD)
}

pub fn verify_committed(
    input: impl Read,
    base: &str,
    selected: bool,
) -> Result<Consistency, &'static str> {
    preview_graph::committed(input, project, selected, base, LOCK).ok_or(BAD)
}

/// Create a local review branch only with a supervisor-approved digest.
/// Never accept an approval digest from the process proposing the edit.
pub fn review_branch(
    input: impl Read,
    base: &str,
    expected: &str,
    selected: bool,
) -> Result<crate::git::Published, &'static str> {
    preview_graph::review_branch(input, project, selected, base, LOCK, expected)
        .ok_or("development pin review branch rejected")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_lock_allows_only_verified_intervals_in_source_order() {
        let source = r#"{"packages":{"node_modules/tool":{"version":"^1.0.0"},"":{"devDependencies":{"z":"^1.0.0","x":"^1.0.0","a":"~1.1.0"}}}}"#;
        let specs = BTreeMap::from([("a", "1.1.10"), ("z", "1.2.3")]);
        let result = source
            .replace(r#""z":"^1.0.0""#, r#""z":"1.2.3""#)
            .replace("~1.1.0", "1.1.10");
        assert_eq!(exact_lock(source, &result, &specs), Some(()));
        for bad in [
            result.replace("^1.0.0", "1.2.3"),
            result.replace("1.1.10", "1.1.11"),
            format!("{result} "),
            source.to_owned(),
        ] {
            assert_eq!(exact_lock(source, &bad, &specs), None);
        }
        assert_eq!(exact_lock(source, source, &BTreeMap::new()), Some(()));
        assert_eq!(
            exact_lock(source, source, &BTreeMap::from([("nope", "1.2.3")])),
            None
        );
    }
}
