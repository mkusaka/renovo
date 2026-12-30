//! Direct importer changes only. The rest of the graph is not authorized
//! for publication and transitive resolution is intentionally not inferred.
pub use super::super::graph::{Consistency, PolicyPreview, Preview};
use super::super::{graph, parse, sha512_integrity};
use super::{RESOLUTION, key, stable};
use semver::VersionReq;
use serde::Deserialize;
use std::{borrow::Cow, collections::BTreeSet, io::Read};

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
pub(crate) fn project_document<'a, 'm>(
    lock: &'a str,
    tool: impl FnOnce() -> Option<&'m str>,
) -> Option<&'a str> {
    if !lock.ends_with('\n') || lock.contains(['\r', '\t', '\0']) {
        return None;
    }
    let raw = lock.strip_prefix("---\n").unwrap_or(lock);
    let Some((prefix, project)) = raw.split_once("\n---\n") else {
        return Some(raw);
    };
    let pin = tool()?.strip_prefix("pnpm@")?;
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

// Only direct importer identities need joining. Each peer identity is
// already a contiguous slice of the lock, even for nested contexts.
#[derive(Default)]
struct Bindings<'a> {
    packages: BTreeSet<Cow<'a, str>>,
    snapshots: BTreeSet<Cow<'a, str>>,
    peers: usize,
}

impl<'a> Bindings<'a> {
    fn contexts(&mut self, mut rest: &'a str, depth: u8) -> Option<&'a str> {
        let mut siblings = BTreeSet::new();
        while let Some(input) = rest.strip_prefix('(') {
            if depth > 8 || self.peers >= 4096 {
                return None;
            }
            self.peers += 1;
            let end = input.find(['(', ')'])?;
            let package = input.get(..end)?;
            let (name, version) = package.rsplit_once('@')?;
            if !key(name) || !siblings.insert(name) {
                return None;
            }
            stable(version).ok()?;
            self.packages.insert(Cow::Borrowed(package));
            let tail = self.contexts(input.get(end..)?, depth + 1)?;
            let context = input.get(..input.len() - tail.len())?;
            self.snapshots.insert(Cow::Borrowed(context));
            rest = tail.strip_prefix(')')?;
        }
        Some(rest)
    }

    fn bind(&mut self, name: &str, resolved: &'a str) -> Option<&'a str> {
        let (base, rest) = resolved.split_at(resolved.find('(').unwrap_or(resolved.len()));
        stable(base).ok()?;
        if !self.contexts(rest, 1)?.is_empty() {
            return None;
        }
        self.packages.insert(Cow::Owned(format!("{name}@{base}")));
        self.snapshots
            .insert(Cow::Owned(format!("{name}@{resolved}")));
        Some(base)
    }
}

// Index the two-space record identities. Package metadata other than
// integrity is not interpreted.
fn records(text: &str, mut required: BTreeSet<Cow<'_, str>>, packages: bool) -> Option<()> {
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

// A lock alias uses the destination identity as its value. Only split
// before the first peer context so @ in a nested peer is never an alias.
fn target<'a>(key_name: &'a str, value: &'a str) -> Option<(&'a str, &'a str)> {
    let head = value.split('(').next()?;
    if let Some((name, _)) = head.rsplit_once('@') {
        return key(name).then_some((name, value.get(name.len() + 1..)?));
    }
    Some((key_name, value))
}

// Check all edge destinations as a set, rather than traversing from each
// importer. This handles cycles and shared subgraphs without recursion.
// Peer list metadata names are not resolved edges.
fn snapshot_edges<'a>(text: &'a str, bindings: &mut Bindings<'a>) -> Option<()> {
    let mut rows = text.lines().filter(|line| !line.is_empty()).peekable();
    let mut edges = 0;
    while let Some(row) = rows.next() {
        let record = row.strip_prefix("  ")?;
        let empty = record.ends_with(": {}");
        let identity = unquote(if empty {
            record.strip_suffix(": {}")?
        } else {
            record.strip_suffix(':')?
        })?;
        let (name, version) = target("", identity)?;
        if name.is_empty() {
            return None;
        }
        bindings.bind(name, version)?;
        let mut fields = BTreeSet::new();
        let mut dependencies = BTreeSet::new();
        let mut peers = BTreeSet::new();
        while let Some(field) = rows.next_if(|line| line.starts_with("    ")) {
            if empty || !fields.insert(field) {
                return None;
            }
            if field == "    optional: true" {
                continue;
            }
            let list = match field {
                "    dependencies:" | "    optionalDependencies:" => false,
                "    transitivePeerDependencies:" => true,
                _ => return None,
            };
            let start = edges;
            while let Some(edge) = rows.next_if(|line| line.starts_with("      ")) {
                edges += 1;
                if edges > 65_536 {
                    return None;
                }
                if list {
                    let peer = unquote(edge.strip_prefix("      - ")?)?;
                    if !key(peer) || !peers.insert(peer) {
                        return None;
                    }
                    continue;
                }
                let (name, value) = edge.strip_prefix("      ")?.split_once(": ")?;
                let name = unquote(name)?;
                if !key(name) || !dependencies.insert(name) {
                    return None;
                }
                let (name, version) = target(name, unquote(value)?)?;
                bindings.bind(name, version)?;
            }
            if edges == start {
                return None;
            }
        }
        if !empty && fields.is_empty() {
            return None;
        }
    }
    Some(())
}

// Validate all direct importer rows, including exact peer contexts. No
// registry completeness or package-install permission follows from this walk.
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
    // With autoInstallPeers enabled, an unmatched peer can introduce a
    // resolution outside this direct importer. A repeated peer name uses
    // the regular dependency's locked entry. Never rewrite its peer range.
    if let Some(peers) = fields.get("peerDependencies") {
        let peers = peers.as_object()?;
        if peers.len() > dev.len() + prod.len()
            || peers.iter().any(|(name, spec)| {
                spec.as_str().is_none_or(str::is_empty)
                    || !(dev.contains_key(name.as_str()) || prod.contains_key(name.as_str()))
            })
        {
            return None;
        }
    }
    let raw = project_document(lock, || tool)?;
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
    let mut bindings = Bindings::default();
    for (section, declarations, edit) in
        [(runtime, &mut prod, false), (development, &mut dev, true)]
    {
        let mut entries = section.lines();
        while let Some(row) = entries.next() {
            let name = unquote(row.strip_prefix("      ")?.strip_suffix(':')?)?;
            let old = declarations.remove(name)?;
            let spec = entries.next()?.strip_prefix("        specifier: ")?;
            let resolved = entries.next()?.strip_prefix("        version: ")?;
            if !key(name) || old != spec {
                return None;
            }
            let base = bindings.bind(name, resolved)?;
            if let Some(floor) = spec.strip_prefix(['^', '~']) {
                stable(floor).ok()?;
                if !VersionReq::parse(spec).ok()?.matches(&stable(base).ok()?) {
                    return None;
                }
                visit(name, old, spec, base, edit);
            } else if spec != base {
                return None;
            }
        }
        if !declarations.is_empty() {
            return None;
        }
    }
    snapshot_edges(snapshots, &mut bindings)?;
    records(packages, bindings.packages, true)?;
    records(snapshots, bindings.snapshots, false)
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
