//! Direct importer preview only. The rest of the graph is not authorized
//! for publication and transitive resolution is intentionally not inferred.
pub use super::super::graph::Preview;
use super::super::{graph, parse, sha512_integrity};
use super::{RESOLUTION, key, stable};
use semver::VersionReq;
use serde::Deserialize;
use std::{collections::BTreeSet, io::Read};

const BAD: &str = "invalid or unsupported pnpm development pin preview";
const HEADER: &str = "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n\n  .:\n    devDependencies:\n";
const TOOL: &str = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: ";

#[derive(Deserialize)]
struct Manifest<'a> {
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
    if raw.starts_with('\'') {
        raw.strip_prefix('\'')?.strip_suffix('\'')
    } else {
        Some(raw)
    }
}

fn base_version(raw: &str) -> Option<&str> {
    let mut parts = raw.split('(');
    let base = parts.next()?;
    stable(base).ok()?;
    for peer in parts {
        let (name, version) = peer.strip_suffix(')')?.rsplit_once('@')?;
        if !key(name) {
            return None;
        }
        stable(version).ok()?;
    }
    Some(base)
}

// Only index the two-space record identities. Deeper transitive metadata
// stays opaque. Each direct package needs exactly one integrity record.
fn records(text: &str, mut required: BTreeSet<String>, packages: bool) -> Option<()> {
    let mut seen = BTreeSet::new();
    let mut direct = false;
    let mut integrity = false;
    for row in text.lines().filter(|line| !line.is_empty()) {
        if row.starts_with("    ") {
            if direct && packages && row.starts_with("    resolution:") {
                let digest = row.strip_prefix(RESOLUTION)?.strip_suffix('}')?;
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

fn project(manifest: &str, lock: &str) -> Option<Preview> {
    let raw = parse(manifest).ok()?;
    let fields = raw.as_object()?;
    if [
        "dependencies",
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
    let Manifest { mut dev } = serde_json::from_str(manifest).ok()?;
    if dev.is_empty() || dev.len() > 256 {
        return None;
    }
    let raw = project_document(lock, tool)?.strip_prefix(HEADER)?;
    let (importer, graph) = raw.split_once("\n\npackages:\n\n")?;
    let (packages, snapshots) = graph.split_once("\n\nsnapshots:\n\n")?;
    let mut entries = importer.lines();
    let mut manifest_edits = Vec::new();
    let mut spec_edits = Vec::new();
    let mut wanted = BTreeSet::new();
    let mut contexts = BTreeSet::new();
    while let Some(row) = entries.next() {
        let name = unquote(row.strip_prefix("      ")?.strip_suffix(':')?)?;
        let old = dev.remove(name)?;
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
            manifest_edits.push((old, base));
            spec_edits.push((spec, base));
        } else if spec != base {
            return None;
        }
        wanted.insert(format!("{name}@{base}"));
        contexts.insert(format!("{name}@{resolved}"));
    }
    if !dev.is_empty() {
        return None;
    }
    records(packages, wanted, true)?;
    records(snapshots, contexts, false)?;
    Some(Preview {
        schema: 1,
        pins: manifest_edits.len(),
        manifest: graph::rewrite(manifest, manifest_edits)?,
        lock: graph::rewrite(lock, spec_edits)?,
    })
}

pub fn preview(input: impl Read) -> Result<Preview, &'static str> {
    let (manifest, lock) = graph::read(input).ok_or(BAD)?;
    project(&manifest, &lock).ok_or(BAD)
}
