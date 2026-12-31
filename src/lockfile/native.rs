//! Produce a direct npm leaf candidate from trusted records without a worker.
//! The ordinary independent batch validator must still approve this candidate.
use super::batch::Release;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Lock<'a> {
    #[serde(borrow)]
    packages: BTreeMap<String, Node<'a>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node<'a> {
    #[serde(borrow, default)]
    dependencies: BTreeMap<String, &'a str>,
    #[serde(borrow, default)]
    dev_dependencies: BTreeMap<String, &'a str>,
    version: Option<&'a str>,
    integrity: Option<&'a str>,
    resolved: Option<&'a str>,
}

const INVALID: &str = "unsupported npm leaf edit";
type Files = BTreeMap<String, String>;

pub fn npm(snapshot: &Files, trusted: &[Release]) -> Result<Files, &'static str> {
    npm_specs(snapshot, trusted, None)
}

pub(super) fn npm_specs(
    snapshot: &Files,
    trusted: &[Release],
    specs: Option<&BTreeMap<&str, &str>>,
) -> Result<Files, &'static str> {
    npm_edit(snapshot, trusted, specs, false)
}

/// Preserve all declaration spans, including the root lock specifications.
pub(super) fn npm_lock_only(snapshot: &Files, trusted: &[Release]) -> Result<Files, &'static str> {
    npm_edit(snapshot, trusted, None, true)
}

fn npm_edit(
    snapshot: &Files,
    trusted: &[Release],
    specs: Option<&BTreeMap<&str, &str>>,
    records_only: bool,
) -> Result<Files, &'static str> {
    if trusted.is_empty() || trusted.len() > 256 {
        return Err(INVALID);
    }
    crate::workspace::ensure_independent(
        snapshot,
        trusted.iter().filter_map(|r| match r {
            Release::Npm { file, .. } => Some(file.as_str()),
            _ => None,
        }),
    )
    .map_err(|_| INVALID)?;
    let mut partitions = BTreeMap::<String, Vec<_>>::new();
    for record in trusted {
        let Release::Npm {
            file,
            package,
            version,
            resolved,
            integrity,
        } = record
        else {
            return Err(INVALID);
        };
        if !crate::git::valid_path(file)
            || file.rsplit('/').next() != Some("package.json")
            || !super::package_name(package)
            || !super::provenance(resolved, integrity)
            || super::exact_version(version).is_err()
        {
            return Err(INVALID);
        }
        let lock = format!(
            "{}package-lock.json",
            file.strip_suffix("package.json").ok_or(INVALID)?
        );
        partitions
            .entry(lock)
            .or_default()
            .push((package, version, resolved, integrity));
    }
    let mut out = Files::new();
    for (file, records) in partitions {
        let original = snapshot.get(&file).ok_or(INVALID)?;
        // The strict parser rejects duplicate keys before spans are collected.
        super::parse(original).map_err(|_| INVALID)?;
        let lock: Lock = serde_json::from_str(original).map_err(|_| INVALID)?;
        let root = lock.packages.get("").ok_or(INVALID)?;
        let mut edits = Vec::with_capacity(4 * records.len());
        for (name, version, resolved, integrity) in records {
            let node = lock
                .packages
                .get(&format!("node_modules/{name}"))
                .ok_or(INVALID)?;
            let current = match (root.dependencies.get(name), root.dev_dependencies.get(name)) {
                (Some(c), None) | (None, Some(c)) => *c,
                _ => return Err(INVALID),
            };
            if !records_only {
                if specs.is_none() && node.version != Some(current) {
                    return Err(INVALID);
                }
                let next = match specs {
                    None => version.as_str(),
                    Some(ranges) => *ranges.get(name.as_str()).ok_or(INVALID)?,
                };
                edits.push(literal(original, current, next)?);
            }
            for (old, new) in [
                (node.version.ok_or(INVALID)?, version),
                (node.resolved.ok_or(INVALID)?, resolved),
                (node.integrity.ok_or(INVALID)?, integrity),
            ] {
                edits.push(literal(original, old, new)?);
            }
        }
        let next = apply(original, edits)?;
        out.insert(file, next);
    }
    Ok(out)
}

fn literal(original: &str, old: &str, new: &str) -> Result<(usize, usize, String), &'static str> {
    let offset = (old.as_ptr() as usize)
        .checked_sub(original.as_ptr() as usize)
        .ok_or(INVALID)?;
    let start = offset.checked_sub(1).ok_or(INVALID)?;
    let end = offset.checked_add(old.len() + 1).ok_or(INVALID)?;
    if original.get(offset..end - 1) != Some(old) {
        return Err(INVALID);
    }
    Ok((start, end, serde_json::to_string(new).map_err(|_| INVALID)?))
}
fn apply(original: &str, mut edits: Vec<(usize, usize, String)>) -> Result<String, &'static str> {
    edits.sort_unstable_by_key(|e| e.0);
    let mut next = String::with_capacity(original.len());
    let mut cursor = 0;
    for (start, end, value) in edits {
        next.push_str(original.get(cursor..start).ok_or(INVALID)?);
        next.push_str(&value);
        cursor = end;
    }
    next.push_str(original.get(cursor..).ok_or(INVALID)?);
    Ok(next)
}

/// The caller checks strict JSON and the complete graph on both sides.
/// Borrow only root specifications so package records cannot be rewritten.
pub(super) fn npm_floors(
    original: &str,
    specs: &BTreeMap<&str, &str>,
) -> Result<String, &'static str> {
    #[derive(Deserialize)]
    struct Catalog<'a> {
        #[serde(borrow)]
        packages: Roots<'a>,
    }
    #[derive(Deserialize)]
    struct Roots<'a> {
        #[serde(borrow, rename = "")]
        root: Node<'a>,
    }
    let doc: Catalog = serde_json::from_str(original).map_err(|_| INVALID)?;
    let root = doc.packages.root;
    let mut edits = Vec::with_capacity(specs.len());
    for (&name, &spec) in specs {
        let old = match (root.dependencies.get(name), root.dev_dependencies.get(name)) {
            (Some(v), None) | (None, Some(v)) => *v,
            _ => return Err(INVALID),
        };
        edits.push(literal(original, old, spec)?);
    }
    apply(original, edits)
}
