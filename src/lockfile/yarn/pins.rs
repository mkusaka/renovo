//! Read-only projection of direct development ranges onto verified Yarn v1
//! records. The resolved versions, provenance and record bodies never change.
use super::{descriptor, quoted, verify, version};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Read};

const BAD: &str = "invalid or unsupported Yarn development pin preview";

#[derive(Deserialize)]
struct Manifest<'a> {
    #[serde(rename = "devDependencies", default, borrow)]
    dev: BTreeMap<&'a str, &'a str>,
}

#[derive(Serialize)]
pub struct Preview {
    pub schema: u8,
    pub pins: usize,
    pub manifest: String,
    pub lock: String,
}

/// The old literals must be borrowed directly from the verified input. Bind
/// by byte position so identical values in unrelated fields are untouched.
fn rewrite(source: &str, mut edits: Vec<(&str, &str)>) -> Option<String> {
    edits.sort_unstable_by_key(|(old, _)| old.as_ptr());
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    for (old, new) in edits {
        let start = (old.as_ptr() as usize).checked_sub(source.as_ptr() as usize)?;
        let end = start.checked_add(old.len())?;
        if source.get(start..end)? != old {
            return None;
        }
        output.push_str(source.get(cursor..start)?);
        output.push_str(new);
        cursor = end;
    }
    output.push_str(source.get(cursor..)?);
    Some(output)
}

fn project(manifest: &str, lock: &str) -> Option<Preview> {
    let before = verify(manifest, lock).ok()?;
    let Manifest { dev } = serde_json::from_str(manifest).ok()?;
    let mut pending = BTreeMap::new();
    for (name, spec) in dev {
        if version(spec).is_none() {
            version(spec.strip_prefix(['^', '~'])?)?;
            pending.insert(name, spec);
        }
    }
    let pins = pending.len();
    let mut manifests = Vec::with_capacity(pins);
    let mut headers = Vec::with_capacity(pins);
    let mut lines = lock.lines().peekable();
    while let Some(line) = lines.next() {
        if line.is_empty() || line.starts_with([' ', '#']) {
            continue;
        }
        let resolved = quoted(lines.peek()?.strip_prefix("  version ")?)?;
        for item in line.strip_suffix(':')?.split(", ") {
            let (name, spec) = descriptor(item)?;
            if let Some(&old) = pending.get(name)
                && old == spec
            {
                pending.remove(name);
                manifests.push((old, resolved));
                headers.push((spec, resolved));
            }
        }
    }
    if !pending.is_empty() {
        return None;
    }
    let manifest = rewrite(manifest, manifests)?;
    let lock = rewrite(lock, headers)?;
    // An exact selector already in use would collide. An incoming edge
    // that still needs the old range would lose its target. Reject both.
    if verify(&manifest, &lock).ok()? != before {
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
    project(&manifest, &lock).ok_or(BAD)
}
