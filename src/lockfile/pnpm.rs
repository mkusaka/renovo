//! Reconstruct leaf-only pnpm lockfileVersion 9.0 updates.
//! This is a closed serialization grammar. Unknown YAML is never interpreted.
pub mod pins;
pub(crate) mod workspace;

use super::{batch::Release, shared::Archive};
use crate::{Group, publish};
use semver::{Version, VersionReq};
use std::{collections::BTreeMap, fmt::Write};

type Files = BTreeMap<String, String>;
const MANIFEST_LIMIT: usize = 256 * 1024;
const LOCK_LIMIT: usize = 1024 * 1024;
const MANIFEST: &str = "package.json";
const LOCK: &str = "pnpm-lock.yaml";
const BAD: &str = "unsupported pnpm leaf transaction";
const PREFIX: &str = "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n";
const DEDUPE: &str = "  dedupePeers: true\n";
const RESOLUTION: &str = "    resolution: {integrity: ";
const OPTIONAL: &str = "optionalDependencies";
const SECTIONS: [&str; 3] = ["dependencies", "devDependencies", OPTIONAL];

fn stable(value: &str) -> Result<Version, String> {
    super::exact_version(value)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
        .ok_or_else(|| BAD.into())
}

// Tool declarations are preserved as metadata. A Corepack digest is
// checked for canonical spelling, never removed or used to fetch a tool.
fn tool_version(value: &str) -> Result<Version, String> {
    let pin = value.strip_prefix("pnpm@").ok_or(BAD)?;
    let version = if let Some((version, digest)) = pin.split_once("+sha512.") {
        if digest.len() != 128
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(BAD.into());
        }
        version
    } else {
        pin
    };
    stable(version)
}

// The metadata describes consumer requirements. It cannot introduce
// a peer or alter the role of a project's existing direct installation.
fn peer_metadata(manifest: &serde_json::Value) -> Option<()> {
    let Some(meta) = manifest.get("peerDependenciesMeta") else {
        return Some(());
    };
    let peers = manifest.get("peerDependencies")?.as_object()?;
    for (name, record) in meta.as_object()? {
        let fields = record.as_object()?;
        if !peers.contains_key(name) || fields.len() != 1 || !fields.get("optional")?.is_boolean() {
            return None;
        }
    }
    Some(())
}

// The package grammar excludes quotes and YAML control characters. Scoped
// names always use single quotes. Plain keys must remain unambiguous.
fn key(name: &str) -> bool {
    super::package_name(name)
        && (name.starts_with('@')
            || (name.as_bytes()[0].is_ascii_lowercase()
                && !matches!(
                    name,
                    "true" | "false" | "null" | "y" | "n" | "yes" | "no" | "on" | "off"
                )))
}

fn quote(name: &str) -> &'static str {
    if name.starts_with('@') { "'" } else { "" }
}

type Leaves<'a> = BTreeMap<&'a str, Leaf<'a>>;

#[derive(Clone, Copy)]
struct Leaf<'a> {
    link_target: Option<&'a str>,
    section: &'static str,
    version: &'a str,
    integrity: &'a str,
}

struct Graph<'a> {
    leaves: Leaves<'a>,
    record_order: Vec<&'a str>,
    dedupe: bool,
}

impl<'a> Graph<'a> {
    fn original(manifest: &'a serde_json::Value, lock: &'a str) -> Result<Self, String> {
        let graph = Self::capture(Self::dependencies(manifest, |_, _| None)?, lock)?;
        if graph.render() != lock {
            return Err(BAD.into());
        }
        Ok(graph)
    }

    fn dependencies(
        manifest: &'a serde_json::Value,
        resolve: impl Fn(&str, &str) -> Option<&'a str>,
    ) -> Result<Leaves<'a>, String> {
        let fields = manifest.as_object().ok_or(BAD)?;
        if fields.keys().any(|k| {
            !matches!(
                k.as_str(),
                "name"
                    | "version"
                    | "private"
                    | "license"
                    | "description"
                    | "packageManager"
                    | "dependencies"
                    | "devDependencies"
                    | OPTIONAL
                    | "peerDependencies"
                    | "peerDependenciesMeta"
            )
        }) || ["name", "version", "license", "description"]
            .iter()
            .any(|k| fields.get(*k).is_some_and(|v| !v.is_string()))
            || fields.get("private").is_some_and(|v| !v.is_boolean())
        {
            return Err(BAD.into());
        }
        peer_metadata(manifest).ok_or(BAD)?;
        if let Some(tool) = fields.get("packageManager") {
            let version = tool_version(tool.as_str().ok_or(BAD)?)?;
            if !(9..=11).contains(&version.major) {
                return Err(BAD.into());
            }
        }
        let mut leaves = BTreeMap::new();
        for section in SECTIONS {
            let Some(deps) = fields.get(section) else {
                continue;
            };
            let deps = deps.as_object().ok_or(BAD)?;
            for (name, raw) in deps {
                let version = raw.as_str().ok_or(BAD)?;
                let link_target = if let Some(range) = version.strip_prefix("workspace:") {
                    Some(resolve(name, range).ok_or(BAD)?)
                } else {
                    stable(version)?;
                    None
                };
                let leaf = Leaf {
                    link_target,
                    section,
                    version,
                    integrity: "",
                };
                if !key(name) || leaves.len() >= 256 || leaves.insert(name.as_str(), leaf).is_some()
                {
                    return Err(BAD.into());
                }
            }
        }
        Self::check_peers(&leaves, manifest)?;
        Ok(leaves)
    }

    // A backed peer has no separate importer row. The retained range
    // must cover the direct pin on both sides of the transaction.
    fn check_peers(leaves: &Leaves<'_>, manifest: &serde_json::Value) -> Result<(), String> {
        let Some(peers) = manifest.get("peerDependencies") else {
            return Ok(());
        };
        let peers = peers
            .as_object()
            .filter(|m| !m.is_empty() && m.len() <= leaves.len())
            .ok_or(BAD)?;
        for (name, range) in peers {
            let leaf = leaves
                .get(name.as_str())
                .filter(|leaf| leaf.section != OPTIONAL && leaf.link_target.is_none())
                .ok_or(BAD)?;
            let range = range.as_str().ok_or(BAD)?;
            if range != "*" {
                // Reuse the provider's ordered, non-overlapping peer grammar.
                // Parse all arms even if the first one covers this pin.
                crate::providers::peer_floor(range).ok_or(BAD)?;
                let pin = stable(leaf.version)?;
                let mut allowed = false;
                for arm in range.split(" || ") {
                    if !arm.starts_with(['^', '~']) {
                        return Err(BAD.into());
                    }
                    allowed |= VersionReq::parse(arm).map_err(|_| BAD)?.matches(&pin);
                }
                if !allowed {
                    return Err(BAD.into());
                }
            }
        }
        Ok(())
    }

    fn capture(mut leaves: Leaves<'a>, lock: &'a str) -> Result<Self, String> {
        // Only digests may vary independently from the original manifest.
        // The full round trip below checks every key, order, blank line,
        // importer pin and empty snapshot, including the final newline.
        let mut digests = lock
            .lines()
            .filter_map(|row| row.strip_prefix(RESOLUTION)?.strip_suffix('}'));
        // Importer rows sort by bare name. Record keys include the '@'
        // separator, so demo-extra@1 sorts before demo@1. There is only
        // one version per name, hence the version cannot break a tie.
        let mut record_order: Vec<_> = leaves.keys().copied().collect();
        record_order.sort_unstable_by(|a, b| a.bytes().chain(*b"@").cmp(b.bytes().chain(*b"@")));
        for &name in &record_order {
            let leaf = leaves.get_mut(name).ok_or(BAD)?;
            let digest = digests.next().ok_or(BAD)?;
            let basename = name.rsplit('/').next().ok_or(BAD)?;
            let resolved = format!(
                "https://registry.npmjs.org/{name}/-/{basename}-{}.tgz",
                leaf.version
            );
            if !super::provenance(&resolved, digest) {
                return Err(BAD.into());
            }
            leaf.integrity = digest;
        }
        let graph = Self {
            leaves,
            record_order,
            dedupe: lock
                .strip_prefix(PREFIX)
                .is_some_and(|s| s.starts_with(DEDUPE)),
        };
        if graph.leaves.is_empty() {
            return Err(BAD.into());
        }
        Ok(graph)
    }

    fn render(&self) -> String {
        let mut out = self.header();
        Self::importer(&mut out, ".", &self.leaves);
        self.records(out)
    }

    fn header(&self) -> String {
        lock_header(self.dedupe)
    }

    fn importer(out: &mut String, dir: &str, leaves: &Leaves<'_>) {
        if leaves.is_empty() {
            writeln!(out, "\n  {dir}: {{}}").unwrap();
            return;
        }
        writeln!(out, "\n  {dir}:").unwrap();
        for section in SECTIONS {
            let mut first = true;
            for (name, leaf) in leaves {
                if leaf.section != section {
                    continue;
                }
                if first {
                    writeln!(out, "    {section}:").unwrap();
                    first = false;
                }
                let version = leaf.version;
                let q = quote(name);
                writeln!(
                    out,
                    "      {q}{name}{q}:\n        specifier: {version}\n        version: {}",
                    leaf.link_target.map_or_else(
                        || version.to_owned(),
                        |target| workspace::link_version(dir, target)
                    )
                )
                .unwrap();
            }
        }
    }

    fn records(&self, out: String) -> String {
        lock_records(
            out,
            self.record_order
                .iter()
                .map(|&name| (name, self.leaves[name])),
        )
    }
}

fn lock_header(dedupe: bool) -> String {
    let mut out = PREFIX.to_owned();
    if dedupe {
        out.push_str(DEDUPE);
    }
    out.push_str("  excludeLinksFromLockfile: false\n\nimporters:\n");
    out
}

fn lock_records<'a>(
    mut out: String,
    records: impl Iterator<Item = (&'a str, Leaf<'a>)> + Clone,
) -> String {
    out.push_str("\npackages:\n");
    for (name, leaf) in records.clone() {
        let q = quote(name);
        writeln!(
            out,
            "\n  {q}{name}@{}{q}:\n{RESOLUTION}{}}}",
            leaf.version, leaf.integrity
        )
        .unwrap();
    }
    out.push_str("\nsnapshots:\n");
    for (name, leaf) in records {
        let q = quote(name);
        let snapshot = if leaf.section == OPTIONAL {
            "\n    optional: true"
        } else {
            " {}"
        };
        writeln!(out, "\n  {q}{name}@{}{q}:{snapshot}", leaf.version).unwrap();
    }
    out
}

/// Supply a reviewed root pair at one base revision. Each release must
/// independently attest that the new package remains a script-free leaf.
/// Callers publishing a branch must additionally verify repository layout,
/// revision and original bytes. This function never runs pnpm or unpacks data.
pub fn propose(
    group: &Group,
    snapshot: &Files,
    trusted: &[Release],
    archives: &[Archive],
) -> Result<Files, String> {
    let manifest = snapshot.get(MANIFEST).ok_or(BAD)?;
    let lock = snapshot.get(LOCK).ok_or(BAD)?;
    if snapshot.len() != 2
        || manifest.len() > MANIFEST_LIMIT
        || lock.len() > LOCK_LIMIT
        || group.updates.iter().any(|u| u.dep.file != MANIFEST)
    {
        return Err(BAD.into());
    }
    let original = super::parse(manifest)?;
    let mut expected = original.clone();
    let mut graph = Graph::original(&original, lock)?;
    super::shared::verify_archives(group, trusted, archives).map_err(|_| BAD)?;
    for release in trusted {
        let Release::Npm {
            package,
            version,
            integrity,
            ..
        } = release
        else {
            return Err(BAD.into());
        };
        let leaf = graph.leaves.get_mut(package.as_str()).ok_or(BAD)?;
        if stable(version)? <= stable(leaf.version)? || integrity == leaf.integrity {
            return Err(BAD.into());
        }
        expected[leaf.section][package] = version.as_str().into();
        leaf.version = version;
        leaf.integrity = integrity;
    }
    Graph::check_peers(&graph.leaves, &expected)?;
    let mut patch = publish::reconstruct(group, snapshot).map_err(|_| BAD)?;
    let edited = patch.get(MANIFEST).ok_or(BAD)?;
    if edited.len() > MANIFEST_LIMIT || super::parse(edited)? != expected {
        return Err(BAD.into());
    }
    let lock = graph.render();
    if lock.len() > LOCK_LIMIT {
        return Err(BAD.into());
    }
    patch.insert(LOCK.to_owned(), lock);
    Ok(patch)
}
