//! Direct importer changes only. The rest of the graph is not authorized
//! for publication and transitive resolution is intentionally not inferred.
pub use super::super::graph::{Consistency, PolicyPreview, Preview};
use super::super::{graph, parse, sha512_integrity};
use super::{RESOLUTION, key, stable};
use semver::VersionReq;
use serde::Deserialize;
use std::{collections::BTreeSet, io::Read};

const BAD: &str = "invalid or unsupported pnpm development pin preview";
const HEADER: &str = "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n\n  .:\n";
const FORMATTED: &str = "lockfileVersion: \"9.0\"\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n  .:\n";
const TOOL: &str = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: ";

#[derive(Deserialize)]
struct Manifest<'a> {
    #[serde(rename = "dependencies", default, borrow)]
    prod: std::collections::BTreeMap<&'a str, &'a str>,
    #[serde(rename = "devDependencies", borrow)]
    dev: std::collections::BTreeMap<&'a str, &'a str>,
}

// Renovate reads the last document. Only a separate, exact pnpm tool
// importer may precede it. No bytes from that document are changed.
fn project_document<'a>(lock: &'a str, tool: Option<&str>) -> Option<&'a str> {
    if !lock.ends_with('\n') || lock.contains(['\r', '\t', '\0']) {
        return None;
    }
    let raw = lock.strip_prefix("---\n").unwrap_or(lock);
    let Some((prefix, project)) = raw.split_once("\n---\n") else {
        return Some(raw);
    };
    let pin = tool?.strip_prefix("pnpm@")?;
    stable(pin).ok()?;
    let prefix = prefix
        .strip_prefix(TOOL)?
        .strip_prefix(pin)?
        .strip_prefix("\n        version: ")?
        .strip_prefix(pin)?
        .strip_prefix("\n\npackages:\n\n")?;
    let (packages, snapshots) = prefix.split_once("\n\nsnapshots:\n\n")?;
    for block in [packages, snapshots] {
        if block.is_empty()
            || block
                .lines()
                .any(|line| !line.is_empty() && !line.starts_with("  "))
        {
            return None;
        }
    }
    Some(project)
}

fn unquote(raw: &str) -> Option<&str> {
    match raw.chars().next()? {
        q @ ('\'' | '"') => raw.strip_prefix(q)?.strip_suffix(q),
        _ => Some(raw),
    }
}

// Parse adjacent and nested peer identities with a fixed depth bound. Keep
// the full identity for snapshot lookup, even when the base version is equal.
fn peer(mut input: &str, depth: u8) -> Option<&str> {
    if depth > 8 {
        return None;
    }
    let end = input.find(['(', ')'])?;
    let (name, version) = input.get(..end)?.rsplit_once('@')?;
    if !key(name) {
        return None;
    }
    stable(version).ok()?;
    input = input.get(end..)?;
    while let Some(nested) = input.strip_prefix('(') {
        input = peer(nested, depth + 1)?;
    }
    input.strip_prefix(')')
}

fn base_version(raw: &str) -> Option<&str> {
    let (base, mut rest) = raw.split_at(raw.find('(').unwrap_or(raw.len()));
    stable(base).ok()?;
    while let Some(input) = rest.strip_prefix('(') {
        rest = peer(input, 1)?;
    }
    rest.is_empty().then_some(base)
}

// Only index the two-space record identities. Deeper transitive metadata
// stays opaque. Each direct package needs exactly one integrity record.
fn records(text: &str, mut required: BTreeSet<String>, packages: bool) -> Option<()> {
    let mut seen = BTreeSet::new();
    let mut direct = false;
    let mut integrity = false;
    let mut rows = text.lines().filter(|line| !line.is_empty());
    while let Some(row) = rows.next() {
        if row.starts_with("    ") {
            if direct && packages && row.starts_with("    resolution:") {
                let digest = if row == "    resolution:" {
                    if rows.next()? != "      {" {
                        return None;
                    }
                    let digest = rows
                        .next()?
                        .strip_prefix("        integrity: ")?
                        .strip_suffix(',')?;
                    if rows.next()? != "      }" {
                        return None;
                    }
                    digest
                } else {
                    row.strip_prefix(RESOLUTION)?.strip_suffix('}')?
                };
                if integrity || !sha512_integrity(digest) {
                    return None;
                }
                integrity = true;
            }
            continue;
        }
        if packages && direct && !integrity {
            return None;
        }
        let record = row.strip_prefix("  ")?;
        let name = unquote(record.strip_suffix(':').or_else(|| {
            if packages {
                None
            } else {
                record.strip_suffix(": {}")
            }
        })?)?;
        if !name.contains('@')
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@/._-+()".contains(&b))
            || seen.len() >= 65536
            || !seen.insert(name)
        {
            return None;
        }
        direct = required.remove(name);
        integrity = false;
    }
    (required.is_empty() && (!packages || !direct || integrity)).then_some(())
}

// Validate all direct importer rows, including exact peer contexts. No
// transitive graph or package-install permission is inferred from this walk.
fn walk<'a>(
    manifest: &'a str,
    lock: &'a str,
    mut visit: impl FnMut(&str, &'a str, &'a str, &'a str, bool),
) -> Option<()> {
    let raw = parse(manifest).ok()?;
    let fields = raw.as_object()?;
    if [
        "optionalDependencies",
        "overrides",
        "pnpm",
        "workspaces",
        "resolutions",
        "bundledDependencies",
        "bundleDependencies",
    ]
    .iter()
    .any(|field| fields.contains_key(*field))
    {
        return None;
    }
    let tool = fields
        .get("packageManager")
        .map(|v| v.as_str().unwrap_or_default());
    if let Some(tool) = tool {
        stable(tool.strip_prefix("pnpm@")?).ok()?;
    }
    let Manifest { mut dev, mut prod } = serde_json::from_str(manifest).ok()?;
    if dev.is_empty()
        || dev.len() + prod.len() > 256
        || prod.keys().any(|name| dev.contains_key(name))
    {
        return None;
    }
    let raw = project_document(lock, tool)?;
    let (raw, sep) = if let Some(body) = raw.strip_prefix(HEADER) {
        (body, "\n\n")
    } else {
        (raw.strip_prefix(FORMATTED)?, "\n")
    };
    let (importer, graph) = raw.split_once("\n\npackages:")?;
    let (packages, snapshots) = graph.strip_prefix(sep)?.split_once("\n\nsnapshots:")?;
    let snapshots = snapshots.strip_prefix(sep)?;
    let (runtime, development) = if prod.is_empty() {
        ("", importer.strip_prefix("    devDependencies:\n")?)
    } else {
        importer
            .strip_prefix("    dependencies:\n")?
            .split_once("\n    devDependencies:\n")?
    };
    let mut wanted = BTreeSet::new();
    let mut contexts = BTreeSet::new();
    for (section, declarations, edit) in
        [(runtime, &mut prod, false), (development, &mut dev, true)]
    {
        let mut entries = section.lines();
        while let Some(row) = entries.next() {
            let name = unquote(row.strip_prefix("      ")?.strip_suffix(':')?)?;
            let old = declarations.remove(name)?;
            let spec = entries.next()?.strip_prefix("        specifier: ")?;
            let resolved = entries.next()?.strip_prefix("        version: ")?;
            let base = base_version(resolved)?;
            if !key(name) || old != spec {
                return None;
            }
            if let Some(floor) = spec.strip_prefix(['^', '~']) {
                stable(floor).ok()?;
                if !VersionReq::parse(spec).ok()?.matches(&stable(base).ok()?) {
                    return None;
                }
                visit(name, old, spec, base, edit);
            } else if spec != base {
                return None;
            }
            wanted.insert(format!("{name}@{base}"));
            contexts.insert(format!("{name}@{resolved}"));
        }
        if !declarations.is_empty() {
            return None;
        }
    }
    records(packages, wanted, true)?;
    records(snapshots, contexts, false)
}

pub(in crate::lockfile) fn direct_ranges(
    manifest: &str,
    lock: &str,
) -> Option<std::collections::BTreeMap<String, (String, String)>> {
    if manifest.len() > 1024 * 1024 || lock.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut labels = std::collections::BTreeMap::new();
    walk(manifest, lock, |name, old, _, base, _| {
        labels.insert(name.to_owned(), (old.to_owned(), base.to_owned()));
    })?;
    Some(labels)
}

fn project(manifest: &str, lock: &str, excluded: &BTreeSet<String>) -> Option<Preview> {
    let mut manifest_edits = Vec::new();
    let mut spec_edits = Vec::new();
    walk(manifest, lock, |name, old, spec, base, edit| {
        if edit && !excluded.contains(name) {
            manifest_edits.push((old, base));
            spec_edits.push((spec, base));
        }
    })?;
    Some(Preview {
        schema: 1,
        pins: manifest_edits.len(),
        manifest: graph::rewrite(manifest, manifest_edits)?,
        lock: graph::rewrite(lock, spec_edits)?,
    })
}

pub fn preview(input: impl Read) -> Result<Preview, &'static str> {
    let (manifest, lock) = graph::read(input).ok_or(BAD)?;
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
    super::super::graph::committed(input, project, selected, base, "pnpm-lock.yaml").ok_or(BAD)
}

/// Create a local review branch only with a supervisor-approved digest.
/// Never accept an approval digest from the process proposing the edit.
pub fn review_branch(
    input: impl Read,
    base: &str,
    expected: &str,
    selected: bool,
) -> Result<crate::git::Published, &'static str> {
    super::super::graph::review_branch(input, project, selected, base, "pnpm-lock.yaml", expected)
        .ok_or("development pin review branch rejected")
}
