//! Direct importer changes only. The rest of the graph is not authorized
//! for publication and transitive resolution is intentionally not inferred.
pub use super::super::graph::{Consistency, PolicyPreview, Preview};
use super::super::{graph, parse, sha512_integrity};
use super::{RESOLUTION, key, stable};
use semver::VersionReq;
use serde::Deserialize;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported pnpm development pin preview";
const FORMATTED: &str = "lockfileVersion: \"9.0\"\n\nsettings:\n  autoInstallPeers: true\n";
const IMPORTERS: &str = "  excludeLinksFromLockfile: false\n\nimporters:";
const TOOL: &str = "lockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: ";

#[derive(Deserialize)]
struct Manifest<'a> {
    #[serde(rename = "dependencies", default, borrow)]
    prod: BTreeMap<&'a str, &'a str>,
    #[serde(rename = "optionalDependencies", default, borrow)]
    optional: BTreeMap<&'a str, &'a str>,
    #[serde(rename = "devDependencies", default, borrow)]
    dev: BTreeMap<&'a str, &'a str>,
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
    // The prefix is preserved, but it still has to describe the declared
    // tool. Resolve its graph separately so project records cannot fill a
    // missing platform dependency. Tool metadata need not include an SRI.
    let mut bindings = Bindings::default();
    bindings.bind("pnpm", pin, PathKind::Required)?;
    snapshot_edges(snapshots, &mut bindings)?;
    let records = record_index(packages)?;
    if records.len() != bindings.packages.len()
        || records.iter().any(|(&name, body)| {
            !bindings.packages.contains(name) || body.is_none_or(str::is_empty)
        })
    {
        return None;
    }
    Some(project)
}

fn unquote(raw: &str) -> Option<&str> {
    match raw.chars().next()? {
        q @ ('\'' | '"') => raw.strip_prefix(q)?.strip_suffix(q),
        _ => Some(raw),
    }
}

// Follow actual dependency paths before checking peer-only identities.
// A peer context does not by itself make an optional package required.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PathKind {
    Required,
    Optional,
    Peer,
}

// Importer and dependency edges need joined identities. Each peer is
// already a contiguous slice of the lock, even for nested contexts.
#[derive(Default)]
struct Bindings<'a> {
    packages: BTreeSet<Cow<'a, str>>,
    // Required paths sort before optional ones. An optional ancestor
    // cannot introduce a required child, so the first visit is final.
    snapshots: BTreeSet<(PathKind, Cow<'a, str>)>,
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
            self.snapshots
                .insert((PathKind::Peer, Cow::Borrowed(context)));
            rest = tail.strip_prefix(')')?;
        }
        Some(rest)
    }

    fn bind(&mut self, name: &str, resolved: &'a str, kind: PathKind) -> Option<&'a str> {
        let (base, rest) = resolved.split_at(resolved.find('(').unwrap_or(resolved.len()));
        stable(base).ok()?;
        if !self.contexts(rest, 1)?.is_empty() {
            return None;
        }
        self.packages.insert(Cow::Owned(format!("{name}@{base}")));
        self.snapshots
            .insert((kind, Cow::Owned(format!("{name}@{resolved}"))));
        Some(base)
    }
}

// The reachable snapshot graph determines the entire set of package
// identities. A second record or an unrelated package cannot consume one.
fn package_records(text: &str, mut required: BTreeSet<Cow<'_, str>>) -> Option<()> {
    let mut integrity = true;
    let mut rows = text.lines().filter(|line| !line.is_empty());
    while let Some(row) = rows.next() {
        if row.starts_with("    ") {
            if row.starts_with("    resolution:") {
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
        let name = unquote(row.strip_prefix("  ")?.strip_suffix(':')?)?;
        if !integrity || !required.remove(name) {
            return None;
        }
        integrity = false;
    }
    (required.is_empty() && integrity).then_some(())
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

// Index borrowed record bodies, without allocating adjacency lists or
// cloning the YAML. A visited node keeps its key but releases its body.
fn record_index(mut text: &str) -> Option<BTreeMap<&str, Option<&str>>> {
    let mut index = BTreeMap::new();
    while !text.is_empty() {
        let (row, rest) = text.split_once('\n').unwrap_or((text, ""));
        text = rest;
        if row.is_empty() {
            continue;
        }
        let record = row.strip_prefix("  ")?;
        let empty = record.ends_with(": {}");
        let identity = unquote(if empty {
            record.strip_suffix(": {}")?
        } else {
            record.strip_suffix(':')?
        })?;
        while text.starts_with("    ") || text.starts_with('\n') {
            text = text.split_once('\n').map_or("", |(_, tail)| tail);
        }
        let body = rest.get(..rest.len() - text.len())?.trim_matches('\n');
        if empty != body.is_empty()
            || index.len() >= 65_536
            || index.insert(identity, Some(body)).is_some()
        {
            return None;
        }
    }
    Some(index)
}

// Start with importer identities and their explicit peer contexts. Each
// newly discovered edge queues an exact snapshot and any nested peers.
// Cycles and shared nodes consume their record only once. Peer list
// metadata names are not resolved edges.
fn snapshot_edges<'a>(text: &'a str, bindings: &mut Bindings<'a>) -> Option<()> {
    let mut index = record_index(text)?;
    let mut edges = 0;
    while let Some((kind, identity)) = bindings.snapshots.pop_first() {
        let Some(body) = index.get_mut(identity.as_ref())?.take() else {
            continue;
        };
        let mut rows = body.lines().filter(|line| !line.is_empty()).peekable();
        let mut fields = BTreeSet::new();
        let mut dependencies = BTreeSet::new();
        let mut peers = BTreeSet::new();
        while let Some(field) = rows.next() {
            if !fields.insert(field) {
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
                let child = if field == "    optionalDependencies:" {
                    PathKind::Optional
                } else {
                    kind
                };
                bindings.bind(name, version, child)?;
            }
            if edges == start {
                return None;
            }
        }
        if kind != PathKind::Peer
            && fields.contains("    optional: true") != (kind == PathKind::Optional)
        {
            return None;
        }
    }
    index.values().all(Option::is_none).then_some(())
}

fn declarations(manifest: &str) -> Option<(Manifest<'_>, Option<String>)> {
    let raw = parse(manifest).ok()?;
    let fields = raw.as_object()?;
    if [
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
    super::peer_metadata(&raw)?;
    let tool = fields
        .get("packageManager")
        .map(|v| v.as_str().unwrap_or_default());
    if let Some(tool) = tool {
        super::tool_version(tool).ok()?;
    }
    let Manifest {
        dev,
        prod,
        optional,
    } = serde_json::from_str(manifest).ok()?;
    if dev.len() + prod.len() + optional.len() > 256
        || optional
            .keys()
            .any(|name| prod.contains_key(name) || dev.contains_key(name))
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
    Some((
        Manifest {
            dev,
            prod,
            optional,
        },
        tool.map(str::to_owned),
    ))
}

fn project_sections<'a>(lock: &'a str, tool: Option<&str>) -> Option<(&'a str, &'a str, &'a str)> {
    let raw = project_document(lock, || tool)?;
    let (raw, sep) = if let Some(body) = raw.strip_prefix(super::PREFIX) {
        (body, "\n\n")
    } else {
        (raw.strip_prefix(FORMATTED)?, "\n")
    };
    // The exact setting also occurs in native leaf transactions. Do not
    // remove it elsewhere or normalize any original YAML bytes.
    let raw = raw
        .strip_prefix(super::DEDUPE)
        .unwrap_or(raw)
        .strip_prefix(IMPORTERS)?
        .strip_prefix(sep)?;
    let (importers, graph) = raw.split_once("\n\npackages:")?;
    let (packages, snapshots) = graph.strip_prefix(sep)?.split_once("\n\nsnapshots:")?;
    Some((importers, packages, snapshots.strip_prefix(sep)?))
}

fn importer_rows<'a>(
    mut importer: &'a str,
    Manifest {
        dev,
        prod,
        optional,
    }: Manifest<'a>,
    bindings: &mut Bindings<'a>,
    mut workspace_link: impl FnMut(&str, &str, &str) -> bool,
    mut visit: impl FnMut(&str, &'a str, &'a str, &'a str, bool),
) -> Option<()> {
    for (header, mut declarations, edit, kind) in [
        ("    dependencies:", prod, false, PathKind::Required),
        ("    devDependencies:", dev, true, PathKind::Required),
        (
            "    optionalDependencies:",
            optional,
            false,
            PathKind::Optional,
        ),
    ] {
        if declarations.is_empty() {
            continue;
        }
        let rows = importer.strip_prefix(header)?.strip_prefix('\n')?;
        let boundary = rows.match_indices("\n    ").find_map(|(offset, _)| {
            (rows.as_bytes().get(offset + 5) != Some(&b' ')).then_some(offset)
        });
        let section = boundary.map_or(rows, |offset| &rows[..offset]);
        importer = boundary.map_or("", |offset| &rows[offset + 1..]);
        let mut entries = section.lines();
        while let Some(row) = entries.next() {
            let scalar = row.strip_prefix("      ")?.strip_suffix(':')?;
            let name = unquote(scalar)?;
            let old = declarations.remove(name)?;
            let spec = entries.next()?.strip_prefix("        specifier: ")?;
            let resolved = entries.next()?.strip_prefix("        version: ")?;
            if !key(name) || old != spec {
                return None;
            }
            if workspace_link(name, spec, resolved) {
                // YAML reserves an initial @ in plain scalars.
                if scalar.starts_with('@') {
                    return None;
                }
                continue;
            }
            let base = bindings.bind(name, resolved, kind)?;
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
    importer.is_empty().then_some(())
}

// Validate all direct importer rows, including exact peer contexts. No
// registry completeness or package-install permission follows from this walk.
fn walk<'a>(
    manifest: &'a str,
    lock: &'a str,
    visit: impl FnMut(&str, &'a str, &'a str, &'a str, bool),
) -> Option<()> {
    let (manifest, tool) = declarations(manifest)?;
    if manifest.dev.is_empty() {
        return None;
    }
    let (importer, packages, snapshots) = project_sections(lock, tool.as_deref())?;
    let mut bindings = Bindings::default();
    importer_rows(
        importer.strip_prefix("  .:\n")?,
        manifest,
        &mut bindings,
        |_, _, _| false,
        visit,
    )?;
    snapshot_edges(snapshots, &mut bindings)?;
    package_records(packages, bindings.packages)
}

pub(in crate::lockfile) type DirectRangeLabels = BTreeMap<String, (String, String)>;

fn importer_path(scalar: &str) -> Option<&str> {
    let key = unquote(scalar)?;
    if !key
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"._-/@+".contains(&byte))
    {
        return None;
    }
    // Avoid treating a YAML boolean, null, or number as a directory name.
    let plain = key == "."
        || (!key.starts_with('@') && key.contains('/'))
        || (key.starts_with(|ch: char| ch.is_ascii_alphabetic())
            && !["true", "false", "null", "on", "off", "yes", "no"]
                .iter()
                .any(|word| key.eq_ignore_ascii_case(word)));
    (scalar != key || plain).then_some(key)
}

fn exact_workspace_link(from: &str, to: &str, resolved: &str) -> bool {
    if from == to {
        return false;
    }
    resolved
        .strip_prefix("link:")
        .is_some_and(|path| path.split('/').eq(super::workspace::link_parts(from, to)))
}

#[derive(Deserialize)]
struct ManifestName {
    name: Option<String>,
}

fn workspace_names<'a>(
    manifests: &BTreeMap<&'a str, (&str, &str)>,
) -> BTreeMap<String, Option<&'a str>> {
    let mut members = BTreeMap::new();
    for (&directory, &(_, manifest)) in manifests {
        if let Ok(ManifestName { name: Some(name) }) = serde_json::from_str(manifest)
            && key(&name)
        {
            members
                .entry(name)
                .and_modify(|target| *target = None)
                .or_insert(Some(directory));
        }
    }
    members
}

pub(in crate::lockfile) fn workspace_direct_ranges<'a>(
    lock: &'a str,
    manifests: BTreeMap<&'a str, (&'a str, &'a str)>,
) -> Option<BTreeMap<String, DirectRangeLabels>> {
    if manifests.len() > 64
        || lock.len() > 8 * 1024 * 1024
        || manifests
            .values()
            .any(|(_, manifest)| manifest.len() > 1024 * 1024)
    {
        return None;
    }
    let tool = if let Some((_, root)) = manifests.get(".") {
        declarations(root)?.1
    } else {
        None
    };
    let (importers, packages, snapshots) = project_sections(lock, tool.as_deref())?;
    let mut bindings = Bindings::default();
    let mut labels = BTreeMap::new();
    let mut members: Option<BTreeMap<String, Option<&str>>> = None;
    for importer in importers.split("\n\n") {
        let (header, body) = importer.split_once('\n').unwrap_or((importer, ""));
        let header = header.strip_prefix("  ")?;
        let scalar = header
            .strip_suffix(": {}")
            .or_else(|| header.strip_suffix(':'))?;
        let importer_key = importer_path(scalar)?;
        if header.ends_with(": {}") != body.is_empty() {
            return None;
        }
        let &(path, manifest) = manifests.get(importer_key)?;
        let (manifest, _) = declarations(manifest)?;
        let mut ranges = BTreeMap::new();
        importer_rows(
            body,
            manifest,
            &mut bindings,
            |name, spec, resolved| {
                if !matches!(spec, "workspace:*" | "workspace:^" | "workspace:~")
                    || !resolved.starts_with("link:")
                {
                    return false;
                }
                let members = members.get_or_insert_with(|| workspace_names(&manifests));
                members.get(name).is_some_and(|target| {
                    target
                        .is_some_and(|target| exact_workspace_link(importer_key, target, resolved))
                })
            },
            |name, spec, _, base, _| {
                ranges.insert(name.to_owned(), (spec.to_owned(), base.to_owned()));
            },
        )?;
        if labels.insert(path.to_owned(), ranges).is_some() {
            return None;
        }
    }
    if manifests.len() != labels.len() {
        return None;
    }
    snapshot_edges(snapshots, &mut bindings)?;
    package_records(packages, bindings.packages)?;
    Some(labels)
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

/// Exact source-selected current-only branch component. No Git writes,
/// artifact solver or general original policy/publication authority.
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
        "pnpm-lock.yaml",
        project,
    )
    .ok_or(BAD)
}
