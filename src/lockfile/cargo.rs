//! Cargo v4 lockfile admission for one package with direct crates.io leaves.
pub mod graph;
use crate::{Group, Update, providers, publish};
use semver::Version;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{ImDocument, Item, Table};

pub(crate) const SOURCE: &str = "registry+https://github.com/rust-lang/crates.io-index";

use super::CheckedRelease as Release;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    file: String,
    original_manifest: String,
    original_lock: String,
    candidate_lock: String,
    #[serde(borrow)]
    trusted: Vec<Release<'a>>,
}

fn version(s: &str) -> Result<Version, String> {
    Version::parse(s)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
        .ok_or_else(|| "expected stable Cargo version".into())
}

pub(crate) fn checksum(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn field<'a>(table: &'a Table, key: &str) -> Result<&'a str, String> {
    table
        .get(key)
        .and_then(Item::as_str)
        .ok_or_else(|| "missing Cargo field".into())
}

fn parse(text: &str) -> Result<ImDocument<&str>, String> {
    ImDocument::parse(text).map_err(|_| "invalid Cargo TOML".into())
}

pub(super) fn check_lock(
    original_manifest: &str,
    original_lock: &str,
    trusted: &[Release<'_>],
    output: Option<(&str, &str)>,
) -> Result<(), String> {
    let manifest = parse(original_manifest)?;
    let target = output.map(|(edited, _)| parse(edited)).transpose()?;
    let lock = parse(original_lock)?;
    if manifest
        .iter()
        .any(|(key, _)| !matches!(key, "package" | "dependencies"))
        || lock.len() != 2
        || lock.get("version").and_then(Item::as_integer) != Some(4)
    {
        return Err("unsupported Cargo manifest or lockfile".into());
    }
    let package = manifest
        .get("package")
        .and_then(Item::as_table)
        .ok_or("missing package")?;
    let name = field(package, "name")?;
    let root_version = field(package, "version")?;
    let deps = manifest
        .get("dependencies")
        .and_then(Item::as_table)
        .ok_or("missing dependencies")?;
    let updated = target
        .as_ref()
        .unwrap_or(&manifest)
        .get("dependencies")
        .and_then(Item::as_table)
        .ok_or("missing target dependencies")?;
    let packages = lock
        .get("package")
        .and_then(Item::as_array_of_tables)
        .ok_or("missing lock packages")?;
    if package.contains_key("workspace")
        || deps.contains_key(name)
        || packages.len() != deps.len() + 1
    {
        return Err("unsupported Cargo dependency graph".into());
    }
    let grants: BTreeMap<_, _> = trusted.iter().map(|r| (r.package, r)).collect();
    let mut seen = BTreeSet::new();
    let mut changes = Vec::new();
    for entry in packages {
        let id = field(entry, "name")?;
        let current = field(entry, "version")?;
        if !seen.insert(id) {
            return Err("ambiguous Cargo package".into());
        }
        if id == name {
            let edges = entry
                .get("dependencies")
                .and_then(Item::as_array)
                .ok_or("missing root dependencies")?;
            let mut names = BTreeSet::new();
            if entry.len() != 3
                || current != root_version
                || edges.len() != deps.len()
                || !edges.iter().all(|v| {
                    v.as_str()
                        .is_some_and(|key| deps.contains_key(key) && names.insert(key))
                })
            {
                return Err("invalid Cargo root".into());
            }
            continue;
        }
        let old = version(current)?;
        let hash = field(entry, "checksum")?;
        let requirement = field(deps, id)?;
        if entry.len() != 4
            || field(entry, "source")? != SOURCE
            || !checksum(hash)
            || requirement.strip_prefix('=').unwrap_or(requirement) != current
            || id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err("expected direct crates.io leaf".into());
        }
        let Some(release) = grants.get(id) else {
            continue;
        };
        let next = field(updated, id)?;
        if version(release.version)? <= old
            || !checksum(release.checksum)
            || (target.is_some() && next.strip_prefix('=').unwrap_or(next) != release.version)
        {
            return Err("invalid approved Cargo upgrade".into());
        }
        for (key, replacement) in [("version", release.version), ("checksum", release.checksum)] {
            let span = entry[key].span().ok_or("missing Cargo field location")?;
            if original_lock.get(span.clone()) != Some(&format!("\"{}\"", field(entry, key)?)) {
                return Err("noncanonical Cargo field".into());
            }
            changes.push((span.start + 1..span.end - 1, replacement));
        }
    }
    if changes.len() != trusted.len() * 2 {
        return Err("unmatched Cargo grant".into());
    }
    let Some((_, candidate)) = output else {
        return Ok(());
    };
    changes.sort_unstable_by_key(|(span, _)| span.start);
    let mut cursor = 0;
    let mut remaining = candidate;
    for (span, value) in changes {
        remaining = remaining
            .strip_prefix(
                original_lock
                    .get(cursor..span.start)
                    .ok_or("overlapping Cargo lock fields")?,
            )
            .and_then(|text| text.strip_prefix(value))
            .ok_or("unexpected Cargo lockfile change")?;
        cursor = span.end;
    }
    if original_lock.get(cursor..) != Some(remaining) {
        return Err("unexpected Cargo lockfile change".into());
    }
    Ok(())
}

/// Accept only a supervisor request with authenticated crates.io leaf metadata.
/// No information from the candidate lock is used to construct the plan.
pub fn validate_request(input: &[u8]) -> Result<serde_json::Value, String> {
    if input.len() > 32 * 1024 * 1024 {
        return Err("Cargo validation request too large".into());
    }
    let request: Request<'_> =
        serde_json::from_slice(input).map_err(|_| "invalid Cargo validation request")?;
    validate_parts(
        &request.file,
        request.original_manifest,
        &request.original_lock,
        &request.candidate_lock,
        &request.trusted,
    )
}

pub(super) fn validate_parts(
    file: &str,
    original_manifest: String,
    original_lock: &str,
    candidate_lock: &str,
    trusted: &[Release<'_>],
) -> Result<serde_json::Value, String> {
    if file.rsplit('/').next() != Some("Cargo.toml")
        || !(1..=256).contains(&trusted.len())
        || [original_manifest.as_str(), original_lock, candidate_lock]
            .iter()
            .any(|s| s.len() > 8 * 1024 * 1024)
    {
        return Err("invalid Cargo request bounds".into());
    }
    let deps =
        providers::extract(file, &original_manifest).map_err(|_| "invalid Cargo manifest")?;
    let mut updates = Vec::new();
    for release in trusted {
        let mut matches = deps
            .iter()
            .filter(|dep| dep.manager == "cargo" && dep.name == release.package);
        let dep = matches.next().ok_or("unmatched Cargo release")?;
        if matches.next().is_some() {
            return Err("ambiguous Cargo dependency".into());
        }
        updates.push(Update {
            dep: dep.clone(),
            next: release.version.to_owned(),
        });
    }
    let group = Group {
        name: "approved Cargo upgrades".into(),
        updates,
    };
    let files = BTreeMap::from([(file.to_owned(), original_manifest)]);
    let edited =
        publish::reconstruct(&group, &files).map_err(|_| "unsupported Cargo update plan")?;
    check_lock(
        &files[file],
        original_lock,
        trusted,
        Some((
            edited.get(file).ok_or("missing target Cargo manifest")?,
            candidate_lock,
        )),
    )?;
    Ok(serde_json::json!({"schema":1, "verified":true, "updates":group.updates.len()}))
}
