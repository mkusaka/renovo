//! Single-root Cargo v4 graphs, including target-specific direct declarations.
//! Approval of a non-leaf release requires independently attested resolved edges.
mod inspection;
pub mod lock_only;
pub mod transitive_pair;
mod workspace;
use super::{SOURCE, checksum, field, parse, version};
use crate::lockfile::{graph::rewrite_bounded, review as wire};
use crate::{Group, publish};
pub use inspection::read_report;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::Table;
pub(crate) use workspace::wildcard_inventory;

type Files = BTreeMap<String, String>;
const BAD: &str = "invalid or unsupported Cargo graph";
const MANIFEST: &str = "Cargo.toml";
const MAX_EDGES: usize = 65_536;
const LOCK: &str = "Cargo.lock";
const SECTIONS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Report {
    pub schema: u8,
    pub direct: usize,
    pub target_specific: usize,
    pub optional: usize,
    pub development: usize,
    pub transitive: usize,
    pub edges: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_binding_required: Option<bool>,
}

fn valid(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

struct Graph<'a> {
    report: Report,
    binding_required: bool,
    entries: BTreeMap<String, &'a Table>,
    direct: BTreeMap<String, String>,
    incoming: BTreeSet<&'a str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Package,
    Target,
    Workspace,
}

fn declarations(parent: &Table, scope: Scope, graph: &mut Graph<'_>) -> Option<()> {
    if scope == Scope::Target && parent.iter().any(|(k, _)| !SECTIONS.contains(&k)) {
        return None;
    }
    for section in SECTIONS {
        let Some(entries) = parent.get(section) else {
            continue;
        };
        let entries = entries.as_table()?;
        for (name, spec) in entries.iter() {
            let mut package = name;
            let raw = if let Some(fields) = spec.as_table_like() {
                for (k, v) in fields.iter() {
                    match k {
                        "version" => {}
                        "package" if scope == Scope::Workspace => {
                            package = v.as_str()?;
                            if !valid(package) || entries.contains_key(package) {
                                return None;
                            }
                            graph.binding_required = true;
                        }
                        "optional" | "default-features" => {
                            graph.report.optional += usize::from(v.as_bool()? && k == "optional");
                        }
                        "features" if v.as_array()?.iter().all(|s| s.is_str()) => {}
                        _ => return None,
                    }
                }
                fields.get("version")?.as_str()?
            } else {
                spec.as_str()?
            };
            let current = raw.strip_prefix('=').unwrap_or(raw);
            version(current).ok()?;
            if !valid(name)
                || graph.direct.len() >= 4096
                || graph
                    .direct
                    .insert(package.into(), current.into())
                    .is_some()
            {
                return None;
            }
            graph.report.target_specific += usize::from(scope == Scope::Target);
            graph.report.development += usize::from(section == "dev-dependencies");
        }
    }
    Some(())
}

// Preflight the full list before allocating adjacency entries. Reference
// identity includes the version when multiple records have the same name.
fn children<'a>(
    entry: &'a Table,
    key: &str,
    roots: &workspace::Roots,
    total: &mut usize,
) -> Option<BTreeSet<&'a str>> {
    let mut children = BTreeSet::new();
    if let Some(value) = entry.get("dependencies") {
        let edges = value.as_array()?;
        if edges.len() > MAX_EDGES.checked_sub(*total)? {
            return None;
        }
        for edge in edges {
            let child = edge.as_str()?;
            if child == key || roots.contains_key(child) || !children.insert(child) {
                return None;
            }
        }
        *total += edges.len();
    }
    Some(children)
}

fn single(manifest: &Table, graph: &mut Graph<'_>) -> Option<workspace::Roots> {
    if manifest.iter().any(|(key, _)| {
        !SECTIONS.contains(&key)
            && !matches!(
                key,
                "package"
                    | "target"
                    | "features"
                    | "profile"
                    | "lints"
                    | "lib"
                    | "bin"
                    | "test"
                    | "example"
                    | "bench"
            )
    }) {
        return None;
    }
    let project = manifest.get("package")?.as_table()?;
    let root = field(project, "name").ok()?;
    let number = field(project, "version").ok()?;
    version(number).ok()?;
    if !valid(root) || project.contains_key("workspace") {
        return None;
    }
    declarations(manifest, Scope::Package, graph)?;
    if let Some(targets) = manifest.get("target") {
        for (_, target) in targets.as_table()?.iter() {
            declarations(target.as_table()?, Scope::Target, graph)?;
        }
    }
    Some(BTreeMap::from([(
        root.into(),
        (number.into(), graph.direct.keys().cloned().collect()),
    )]))
}

fn audit<'a>(manifest: &Table, lock: &'a Table, files: Option<&Files>) -> Option<Graph<'a>> {
    if lock.len() != 2 || lock.get("version")?.as_integer()? != 4 {
        return None;
    }
    let mut graph = Graph {
        binding_required: false,
        report: Report {
            schema: 1,
            direct: 0,
            target_specific: 0,
            optional: 0,
            development: 0,
            transitive: 0,
            edges: 0,
            workspace_sha256: None,
            workspace_binding_required: None,
        },
        entries: BTreeMap::new(),
        direct: BTreeMap::new(),
        incoming: BTreeSet::new(),
    };
    let roots = if manifest.contains_key("workspace") {
        workspace::members(manifest, files?, &mut graph)?
    } else {
        if files.is_some_and(|files| files.len() != 2) {
            return None;
        }
        single(manifest, &mut graph)?
    };
    let packages = lock.get("package")?.as_array_of_tables()?;
    if !(1..=16384).contains(&packages.len()) {
        return None;
    }
    let mut names = BTreeSet::new();
    let mut multiple = BTreeSet::new();
    for entry in packages {
        let name = field(entry, "name").ok()?;
        if !valid(name) {
            return None;
        }
        if !names.insert(name) {
            multiple.insert(name);
        }
    }
    if roots
        .keys()
        .any(|root| multiple.contains(root.as_str()) || graph.direct.contains_key(root))
    {
        return None;
    }
    // Cargo qualifies references whenever a registry name resolves to
    // multiple versions. A local edge must identify the exact declared
    // version, even if another package also needs a compatible release.
    let mut qualified = BTreeMap::new();
    for (name, pin) in &graph.direct {
        if multiple.contains(name.as_str()) {
            qualified.insert(name.as_str(), format!("{name} {pin}"));
        }
    }
    // A split direct identity requires an authenticated workspace. A
    // single-package manifest cannot supply this evidence and stays read-only.
    graph.binding_required |= !qualified.is_empty();
    let mut adjacency = BTreeMap::new();
    for entry in packages {
        let name = field(entry, "name").ok()?;
        let v = field(entry, "version").ok()?;
        version(v).ok()?;
        let key = if multiple.contains(name) {
            format!("{name} {v}")
        } else {
            name.into()
        };
        let children = children(entry, &key, &roots, &mut graph.report.edges)?;
        let base_fields = entry
            .len()
            .checked_sub(usize::from(entry.contains_key("dependencies")))?;
        if let Some((number, expected)) = roots.get(name) {
            if base_fields != 2
                || v != number
                || children.len() != expected.len()
                || expected.iter().any(|name| {
                    !children.contains(qualified.get(name.as_str()).unwrap_or(name).as_str())
                })
            {
                return None;
            }
        } else {
            if base_fields != 4
                || field(entry, "source").ok()? != SOURCE
                || !checksum(field(entry, "checksum").ok()?)
            {
                return None;
            }
            graph.incoming.extend(children.iter().copied());
        }
        if graph.entries.insert(key, entry).is_some() {
            return None;
        }
        adjacency.insert((name, v), children);
    }
    for (name, pin) in &graph.direct {
        let key = qualified.get(name.as_str()).unwrap_or(name);
        if field(graph.entries.get(key)?, "version").ok()? != pin {
            return None;
        }
    }
    let mut todo = roots.keys().map(String::as_str).collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    while let Some(key) = todo.pop() {
        if seen.insert(key) {
            let entry = graph.entries.get(key)?;
            let id = (field(entry, "name").ok()?, field(entry, "version").ok()?);
            todo.extend(adjacency.get(&id)?.iter().copied());
        }
    }
    if seen.len() != packages.len() {
        return None;
    }
    graph.report.direct = graph.direct.len();
    graph.report.transitive = seen.len().checked_sub(roots.len() + graph.direct.len())?;
    Some(graph)
}

pub fn verify(manifest: &str, lock: &str) -> Result<Report, &'static str> {
    if manifest.len() > 1024 * 1024 || lock.len() > 8 * 1024 * 1024 {
        return Err(BAD);
    }
    let manifest = parse(manifest).map_err(|_| BAD)?;
    let lock = parse(lock).map_err(|_| BAD)?;
    Ok(audit(manifest.as_table(), lock.as_table(), None)
        .ok_or(BAD)?
        .report)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub package: String,
    pub version: String,
    pub previous_checksum: String,
    /// Required for wildcards, default-members, inherited options or split direct names.
    #[serde(default)]
    pub workspace_sha256: Option<String>,
    pub checksum: String,
    #[serde(deserialize_with = "resolved_dependencies")]
    pub resolved_dependencies: Vec<String>,
    pub yanked: bool,
    pub crate_base64: String,
}

fn resolved_dependencies<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    wire::rows(d, MAX_EDGES, MAX_EDGES, |edge| (1, edge))
}

fn approvals<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Approval>, D::Error> {
    wire::rows(
        d,
        256,
        MAX_EDGES,
        |wire::Object(row): wire::Object<Approval>| (row.resolved_dependencies.len(), row),
    )
}

impl Approval {
    fn verify(&self, remaining: &mut usize) -> Option<()> {
        *remaining = remaining.checked_sub(self.crate_base64.len())?;
        if self.yanked || !checksum(&self.checksum) || self.previous_checksum == self.checksum {
            return None;
        }
        crate::lockfile::graph::archive_sha256(&self.crate_base64, &[0x1f, 0x8b, 8], &self.checksum)
            .then_some(())
    }
}

/// Bind every original manifest and the shared lock in byte-sorted path
/// order. The supervisor supplies this digest with its resolved edge claims.
pub fn workspace_sha256(files: &BTreeMap<String, String>) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"renovo-cargo-workspace-v1\0");
    for (path, body) in files {
        for bytes in [path.as_bytes(), body.as_bytes()] {
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        }
    }
    format!("{:x}", hash.finalize())
}

// Each audited entry already has a valid array of strings or no edges.
// Compare their exact lock references, including disambiguating versions.
fn references(entry: &Table) -> impl Iterator<Item = &str> {
    entry
        .get("dependencies")
        .and_then(toml_edit::Item::as_array)
        .into_iter()
        .flat_map(|items| items.iter().filter_map(toml_edit::Value::as_str))
}

fn same_edges(before: &Graph<'_>, after: &Graph<'_>) -> bool {
    before.report == after.report
        && before.binding_required == after.binding_required
        && before.entries.len() == after.entries.len()
        && before
            .entries
            .iter()
            .zip(&after.entries)
            .all(|((name, entry), (other, candidate))| {
                name == other && references(entry).eq(references(candidate))
            })
}

/// The independently authenticated supervisor attests the new resolved
/// dependency list for this exact configuration, including all target tables.
pub fn propose(group: &Group, files: &Files, trusted: &[Approval]) -> Result<Files, String> {
    let manifest = files.get(MANIFEST).ok_or(BAD)?;
    let source = files.get(LOCK).ok_or(BAD)?;
    if !(2..=66).contains(&files.len())
        || manifest.len() > 1024 * 1024
        || source.len() > 8 * 1024 * 1024
        || !(1..=256).contains(&trusted.len())
        || trusted.len() != group.updates.len()
    {
        return Err(BAD.into());
    }
    let manifest = parse(manifest)?;
    let lock = parse(source)?;
    let graph = audit(manifest.as_table(), lock.as_table(), Some(files)).ok_or(BAD)?;
    if graph.binding_required || trusted.iter().any(|row| row.workspace_sha256.is_some()) {
        if !manifest.contains_key("workspace") {
            return Err(BAD.into());
        }
        let expected = workspace_sha256(files);
        if trusted
            .iter()
            .any(|row| row.workspace_sha256.as_ref() != Some(&expected))
        {
            return Err(BAD.into());
        }
    }
    let mut pending: BTreeMap<_, _> = trusted.iter().map(|a| (a.package.as_str(), a)).collect();
    let mut changes = Vec::new();
    let mut remaining = 12 * 1024 * 1024;
    for update in &group.updates {
        let d = &update.dep;
        let name = d.name.as_str();
        let receipt = pending.remove(name).ok_or(BAD)?;
        let old = graph.direct.get(name).ok_or(BAD)?;
        // Only unique names have unqualified entries. Changing a split
        // target would require rewriting qualified incoming references.
        // Neither the name-only approval nor this span editor covers them.
        let entry = graph.entries.get(name).ok_or(BAD)?;
        let expected_edges = receipt.resolved_dependencies.iter().map(String::as_str);
        if d.manager != "cargo"
            || d.datasource != "crate"
            || d.file != MANIFEST
            || d.current.strip_prefix('=').unwrap_or(&d.current) != old
            || update.next.strip_prefix('=').unwrap_or(&update.next) != receipt.version
            || version(&receipt.version)? <= version(old)?
            || graph.incoming.contains(name)
            || field(entry, "checksum")? != receipt.previous_checksum
            || references(entry).ne(expected_edges)
        {
            return Err(BAD.into());
        }
        receipt.verify(&mut remaining).ok_or(BAD)?;
        for (key, new) in [
            ("version", &receipt.version),
            ("checksum", &receipt.checksum),
        ] {
            let span = entry[key].span().ok_or(BAD)?;
            if source.get(span.clone()) != Some(&format!("\"{}\"", field(entry, key)?)) {
                return Err(BAD.into());
            }
            let old = source.get(span.start + 1..span.end - 1).ok_or(BAD)?;
            changes.push((old, new.as_str()));
        }
    }
    let mut patch = publish::reconstruct(group, files).map_err(|_| BAD)?;
    let edited = rewrite_bounded(source, changes, 8 * 1024 * 1024).ok_or(BAD)?;
    let next = patch.get(MANIFEST).ok_or(BAD)?;
    if next.len() > 1024 * 1024
        || !same_edges(
            &graph,
            &audit(
                parse(next)?.as_table(),
                parse(&edited)?.as_table(),
                Some(files),
            )
            .ok_or(BAD)?,
        )
    {
        return Err(BAD.into());
    }
    patch.insert(LOCK.into(), edited);
    Ok(patch)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    revision: String,
    #[serde(deserialize_with = "wire::group")]
    group: Group,
    #[serde(deserialize_with = "wire::files::<66, _>")]
    files: Files,
    #[serde(deserialize_with = "approvals")]
    trusted: Vec<Approval>,
}

pub fn review(input: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    checked(input, name, base).map(|(_, patch)| patch)
}

/// Return immutable inputs as well as the derived replacements so the
/// publisher can compare every member, including those with no edits.
pub(crate) fn checked(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<(Files, Files), &'static str> {
    if input.len() > 16 * 1024 * 1024
        || !matches!(base.len(), 40 | 64)
        || !checksum_like(base)
        || name.trim().is_empty()
    {
        return Err(BAD);
    }
    let req: Request = crate::unique_json::from_object(input).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    let patch = propose(&req.group, &req.files, &req.trusted).map_err(|_| BAD)?;
    Ok((req.files, patch))
}

fn checksum_like(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && value.bytes().any(|b| b != b'0')
}

#[cfg(test)]
mod tests {
    use super::{MAX_EDGES, children, parse, workspace::Roots};

    #[test]
    fn receipt_lists_share_one_edge_budget_before_graph_checks() {
        fn accepted(first: usize, second: usize) -> bool {
            let rows = |count: usize| {
                std::iter::repeat_n(r#""x""#, count)
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let row = |n| {
                format!(
                    r#"{{"package":"demo","version":"1.0.0","previous_checksum":"","checksum":"","resolved_dependencies":[{}],"yanked":false,"crate_base64":""}}"#,
                    rows(n)
                )
            };
            // Only exercise the wire limit. The graph rejects repeated edges.
            let records = format!("[{},{}]", row(first), row(second));
            super::approvals(&mut serde_json::Deserializer::from_str(&records)).is_ok()
        }
        assert!(accepted(MAX_EDGES, 0));
        assert!(accepted(MAX_EDGES / 2, MAX_EDGES / 2));
        assert!(!accepted(MAX_EDGES / 2, MAX_EDGES / 2 + 1));
        assert!(!accepted(MAX_EDGES + 1, 0));
    }

    #[test]
    fn edge_budget_is_cumulative_and_refuses_partial_admission() {
        let doc = parse(r#"dependencies = ["first", "second"]"#).unwrap();
        let entry = doc.as_table();
        let roots = Roots::new();
        let mut total = MAX_EDGES - 2;
        let edges = children(entry, "root", &roots, &mut total).unwrap();
        assert_eq!(edges.len(), 2);
        assert_eq!(total, MAX_EDGES);
        let mut used = MAX_EDGES - 1;
        assert!(children(entry, "root", &roots, &mut used).is_none());
        assert_eq!(used, MAX_EDGES - 1);
    }
}
