//! Narrow npm v3 root development pins. No resolution, lifecycle script,
//! transitive package record or published artifact can be changed here.
pub use super::super::graph::{Consistency, PolicyPreview, Preview};
use super::super::{graph as preview_graph, native, parse};
use super::{LOCK, graph, stable};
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

fn project(manifest: &str, lock: &str, excluded: &BTreeSet<String>) -> Option<Preview> {
    let mut expected_manifest = parse(manifest).ok()?;
    let mut expected_lock = parse(lock).ok()?;
    let original = graph(&expected_manifest, &expected_lock, true)?;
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
    let lock = native::npm_floors(lock, &specs).ok()?;
    let actual_manifest = parse(&manifest).ok()?;
    let actual_lock = parse(&lock).ok()?;
    for (name, resolved) in specs {
        expected_manifest["devDependencies"][name] = resolved.into();
    }
    expected_lock["packages"][""]["devDependencies"] = expected_manifest["devDependencies"].clone();
    if expected_manifest != actual_manifest
        || expected_lock != actual_lock
        || graph(&actual_manifest, &actual_lock, true)? != original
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
