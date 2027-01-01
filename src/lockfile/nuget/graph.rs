//! Explicit graph-preserving NuGet updates. Never resolve, install, or publish.
//! The supervisor authenticates the complete old graph and independent
//! target-framework dependency metadata for the approved package archives.
pub(super) mod finite;
pub mod topology;

use super::{
    Archive, Files, Group, LOCK_LIMIT, MAX_PROPS, Project, Reviewed, approved_archives,
    archive_matches, files, group, id, objects, project, providers, reviewed, unique_json,
    valid_hash,
};
use semver::Version;
use serde::{Deserialize, Serialize, Serializer, ser::SerializeMap};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid NuGet graph transaction";
const MAX_NODES: usize = 1024;
const MAX_EDGES: usize = 4096;

fn stable(value: &str) -> Result<Version, &'static str> {
    super::stable(value).map_err(|_| BAD)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    file: String,
    package: String,
    version: String,
    content_hash: String,
    framework: String,
    #[serde(deserialize_with = "unique_json::unique_map")]
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "group")]
    group: Group,
    #[serde(deserialize_with = "files::<10, _>")]
    files: Files,
    #[serde(deserialize_with = "objects")]
    trusted: Vec<Receipt>,
    #[serde(deserialize_with = "objects")]
    archives: Vec<Archive>,
}

struct Limit {
    version: Version,
    inclusive: bool,
}

struct Constraint {
    lower: Option<Limit>,
    upper: Option<Limit>,
}

impl Constraint {
    fn parse(raw: &str) -> Result<Self, &'static str> {
        if raw.is_empty() || raw.len() > 64 || raw.trim() != raw || !raw.is_ascii() {
            return Err(BAD);
        }
        if !raw.starts_with(['[', '(']) {
            // NuGet's bare version means the inclusive minimum.
            return Ok(Self {
                lower: Some(Limit {
                    version: stable(raw)?,
                    inclusive: true,
                }),
                upper: None,
            });
        }
        let low_closed = raw.starts_with('[');
        let high_closed = raw.ends_with(']');
        if raw.len() < 3 || !raw.ends_with([']', ')']) {
            return Err(BAD);
        }
        let inner = &raw[1..raw.len() - 1];
        let Some((low, high)) = inner.split_once(',') else {
            if !(low_closed && high_closed) {
                return Err(BAD);
            }
            let version = stable(inner)?;
            return Ok(Self {
                lower: Some(Limit {
                    version: version.clone(),
                    inclusive: true,
                }),
                upper: Some(Limit {
                    version,
                    inclusive: true,
                }),
            });
        };
        let bound = |value: &str, inclusive| {
            let value = value.trim();
            if value.is_empty() {
                if inclusive {
                    return Err(BAD);
                }
                return Ok(None);
            }
            Ok(Some(Limit {
                version: stable(value)?,
                inclusive,
            }))
        };
        let lower = bound(low, low_closed)?;
        let upper = bound(high, high_closed)?;
        if lower.is_none() && upper.is_none()
            || lower.as_ref().zip(upper.as_ref()).is_some_and(|(l, u)| {
                l.version > u.version || l.version == u.version && !(l.inclusive && u.inclusive)
            })
        {
            return Err(BAD);
        }
        Ok(Self { lower, upper })
    }

    fn matches(&self, version: &Version) -> bool {
        self.lower.as_ref().is_none_or(|limit| {
            *version > limit.version || limit.inclusive && *version == limit.version
        }) && self.upper.as_ref().is_none_or(|limit| {
            *version < limit.version || limit.inclusive && *version == limit.version
        })
    }
}

pub(super) fn constraint_matches(raw: &str, version: &str) -> Result<bool, &'static str> {
    Ok(Constraint::parse(raw)?.matches(&stable(version)?))
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) enum Kind {
    Direct,
    Transitive,
}

#[derive(Serialize)]
pub(super) struct Row {
    #[serde(rename = "type")]
    pub(super) kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) requested: Option<String>,
    pub(super) resolved: String,
    #[serde(rename = "contentHash")]
    pub(super) content_hash: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) dependencies: BTreeMap<String, String>,
}

pub(super) type Records = BTreeMap<String, (String, Row)>;

struct Ordered<'a>(&'a Records);

impl Serialize for Ordered<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for kind in [Kind::Direct, Kind::Transitive] {
            for (name, row) in self.0.values().filter(|(_, row)| row.kind == kind) {
                map.serialize_entry(name, row)?;
            }
        }
        map.end()
    }
}

fn render(framework: &str, records: &Records) -> Result<String, &'static str> {
    render_version(framework, records, 1)
}
pub(super) fn render_version(
    framework: &str,
    records: &Records,
    version: u8,
) -> Result<String, &'static str> {
    #[derive(Serialize)]
    struct Lock<'a> {
        version: u8,
        dependencies: BTreeMap<&'a str, Ordered<'a>>,
    }
    let lock = serde_json::to_string_pretty(&Lock {
        version,
        dependencies: BTreeMap::from([(framework, Ordered(records))]),
    })
    .map_err(|_| BAD)?;
    if lock.len() > LOCK_LIMIT {
        return Err(BAD);
    }
    Ok(lock)
}

fn original(project: &Project, source: &str) -> Result<Records, &'static str> {
    original_version(project, source, 1)
}
pub(super) fn original_version(
    project: &Project,
    source: &str,
    version: u8,
) -> Result<Records, &'static str> {
    if source.len() > LOCK_LIMIT {
        return Err(BAD);
    }
    let doc = crate::lockfile::parse(source).map_err(|_| BAD)?;
    let fields = doc.as_object().ok_or(BAD)?;
    let frameworks = doc["dependencies"].as_object().ok_or(BAD)?;
    if fields.len() != 2
        || doc["version"].as_u64() != Some(u64::from(version))
        || frameworks.len() != 1
    {
        return Err(BAD);
    }
    let entries = frameworks
        .get(&project.framework)
        .and_then(Value::as_object)
        .ok_or(BAD)?;
    if !(1..=MAX_NODES).contains(&entries.len()) {
        return Err(BAD);
    }
    let mut records = Records::new();
    let mut edges = 0usize;
    for (name, row) in entries {
        if !id(name) {
            return Err(BAD);
        }
        let fields = row.as_object().ok_or(BAD)?;
        let kind = match row["type"].as_str() {
            Some("Direct") => Kind::Direct,
            Some("Transitive") => Kind::Transitive,
            _ => return Err(BAD),
        };
        let requested = match fields.get("requested") {
            Some(value) if kind == Kind::Direct => Some(value.as_str().ok_or(BAD)?.to_owned()),
            None if kind == Kind::Transitive => None,
            _ => return Err(BAD),
        };
        let resolved = row["resolved"].as_str().ok_or(BAD)?;
        stable(resolved)?;
        let hash = row["contentHash"]
            .as_str()
            .filter(|value| valid_hash(value))
            .ok_or(BAD)?;
        let mut dependencies = BTreeMap::new();
        if let Some(value) = fields.get("dependencies") {
            let deps = value.as_object().filter(|map| !map.is_empty()).ok_or(BAD)?;
            edges = edges.checked_add(deps.len()).ok_or(BAD)?;
            if edges > MAX_EDGES {
                return Err(BAD);
            }
            let mut normalized = BTreeSet::new();
            for (dependency, raw) in deps {
                let constraint = raw.as_str().ok_or(BAD)?;
                if !id(dependency) || !normalized.insert(dependency.to_ascii_lowercase()) {
                    return Err(BAD);
                }
                dependencies.insert(dependency.clone(), constraint.to_owned());
            }
        }
        if fields.len()
            != 3 + usize::from(requested.is_some()) + usize::from(!dependencies.is_empty())
        {
            return Err(BAD);
        }
        if records
            .insert(
                name.to_ascii_lowercase(),
                (
                    name.clone(),
                    Row {
                        kind,
                        requested,
                        resolved: resolved.to_owned(),
                        content_hash: hash.to_owned(),
                        dependencies,
                    },
                ),
            )
            .is_some()
        {
            return Err(BAD);
        }
    }
    if render_version(&project.framework, &records, version)? != source {
        return Err(BAD);
    }
    validate(project, &records)?;
    Ok(records)
}

pub(super) fn validate(project: &Project, records: &Records) -> Result<(), &'static str> {
    if !(1..=MAX_NODES).contains(&records.len()) {
        return Err(BAD);
    }
    let mut roots = Vec::new();
    let mut versions = BTreeMap::new();
    let mut adjacency = BTreeMap::<&str, Vec<&str>>::new();
    let mut incoming = BTreeMap::<&str, usize>::new();
    for (key, (name, row)) in records {
        if let Some(package) = project.packages.get(key) {
            if row.kind != Kind::Direct
                || name != &package.name
                || row.resolved != package.version
                || !row
                    .requested
                    .as_ref()
                    .is_some_and(|range| range == &format!("[{}, )", package.version))
            {
                return Err(BAD);
            }
            roots.push(key.as_str());
        } else if row.kind != Kind::Transitive || row.requested.is_some() {
            return Err(BAD);
        }
        versions.insert(key.as_str(), stable(&row.resolved)?);
        adjacency.insert(key.as_str(), Vec::new());
        incoming.insert(key.as_str(), 0);
    }
    if roots.len() != project.packages.len() {
        return Err(BAD);
    }
    let mut edges = 0usize;
    for (key, (_, row)) in records {
        for (name, raw) in &row.dependencies {
            edges = edges.checked_add(1).ok_or(BAD)?;
            if edges > MAX_EDGES {
                return Err(BAD);
            }
            let target = records
                .get_key_value(&name.to_ascii_lowercase())
                .ok_or(BAD)?
                .0
                .as_str();
            if !Constraint::parse(raw)?.matches(versions.get(target).ok_or(BAD)?) {
                return Err(BAD);
            }
            adjacency.get_mut(key.as_str()).ok_or(BAD)?.push(target);
            let count = incoming.get_mut(target).ok_or(BAD)?;
            *count = count.checked_add(1).ok_or(BAD)?;
        }
    }
    let mut reachable = BTreeSet::new();
    while let Some(key) = roots.pop() {
        if reachable.insert(key) {
            roots.extend(adjacency.get(key).ok_or(BAD)?.iter().copied());
        }
    }
    if reachable.len() != records.len() {
        return Err(BAD);
    }
    // Topological removal rejects cycles even when every node is reachable.
    let mut ready: Vec<_> = incoming
        .iter()
        .filter_map(|(&key, &count)| (count == 0).then_some(key))
        .collect();
    let mut removed = 0usize;
    while let Some(key) = ready.pop() {
        removed += 1;
        for &target in adjacency.get(key).ok_or(BAD)? {
            let count = incoming.get_mut(target).ok_or(BAD)?;
            *count = count.checked_sub(1).ok_or(BAD)?;
            if *count == 0 {
                ready.push(target);
            }
        }
    }
    if removed != records.len() {
        return Err(BAD);
    }
    Ok(())
}

/// The independently verified graph receipt also seals the complete
/// original roster and exact reconstructed pair. A leaf assertion or
/// arbitrary caller-supplied replacement map cannot construct it.
pub(crate) struct GraphProposal {
    project: String,
    lock: String,
    originals: Files,
    changes: Files,
}

impl GraphProposal {
    pub(crate) fn project(&self) -> &str {
        &self.project
    }
    pub(crate) fn lock(&self) -> &str {
        &self.lock
    }
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked_graph(input: &[u8], name: &str, base: &str) -> Result<GraphProposal, &'static str> {
    if input.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || base.bytes().all(|b| b == b'0')
    {
        return Err(BAD);
    }
    let request: Input = unique_json::from_object(input).map_err(|_| BAD)?;
    if request.revision != base
        || request.group.name != name
        || !(2..=MAX_PROPS + 2).contains(&request.files.len())
        || request.group.updates.is_empty()
        || request.group.updates.len() != request.trusted.len()
        || request.group.updates.len() != request.archives.len()
    {
        return Err(BAD);
    }
    let Reviewed {
        file,
        manifest,
        nearest,
        project: mut expected,
        lock,
    } = reviewed(&request.files).map_err(|_| BAD)?;
    let inherited = nearest.as_ref().map(|(path, settings)| (*path, settings));
    let mut records = original(&expected, lock)?;
    let mut trusted = BTreeMap::new();
    let mut remaining_edges = MAX_EDGES;
    for receipt in &request.trusted {
        remaining_edges = remaining_edges
            .checked_sub(receipt.dependencies.len())
            .ok_or(BAD)?;
        if receipt.file != *file
            || !id(&receipt.package)
            || receipt.framework != expected.framework
            || trusted.insert(receipt.package.as_str(), receipt).is_some()
        {
            return Err(BAD);
        }
    }
    let mut archives = approved_archives(&request.archives).map_err(|_| BAD)?;
    let mut updated = BTreeSet::new();
    let mut edited = None;
    for update in &request.group.updates {
        let dep = &update.dep;
        let key = dep.name.to_ascii_lowercase();
        if dep.file != *file
            || dep.manager != "nuget"
            || dep.datasource != "nuget"
            || !updated.insert(key.clone())
        {
            return Err(BAD);
        }
        let package = expected.packages.get_mut(&key).ok_or(BAD)?;
        let receipt = trusted.remove(dep.name.as_str()).ok_or(BAD)?;
        let archive = archives.remove(dep.name.as_str()).ok_or(BAD)?;
        let (_, row) = records.get_mut(&key).ok_or(BAD)?;
        if dep.name != package.name
            || dep.current != package.version
            || row.kind != Kind::Direct
            || row.dependencies != receipt.dependencies
            || receipt.version != update.next
            || archive.version != update.next
            || stable(&update.next)? <= stable(&dep.current)?
            || row.content_hash == receipt.content_hash
            || !archive_matches(&archive.nupkg_base64, &receipt.content_hash)
        {
            return Err(BAD);
        }
        edited = Some(
            providers::edit(edited.as_deref().unwrap_or(manifest.as_str()), update)
                .map_err(|_| BAD)?,
        );
        package.version = update.next.clone();
        row.requested = Some(format!("[{}, )", update.next));
        row.resolved = update.next.clone();
        row.content_hash = receipt.content_hash.clone();
    }
    let edited = edited.ok_or(BAD)?;
    if !trusted.is_empty()
        || !archives.is_empty()
        || project(&edited, file, inherited).map_err(|_| BAD)? != expected
    {
        return Err(BAD);
    }
    validate(&expected, &records)?;
    let project = file.clone();
    let lock = expected.lock.clone();
    let changes = Files::from([
        (project.clone(), edited),
        (lock.clone(), render(&expected.framework, &records)?),
    ]);
    Ok(GraphProposal {
        project,
        lock,
        originals: request.files,
        changes,
    })
}

/// Verify only graph-preserving direct updates. Independently attested
/// dependency maps must be identical to the old record; existing incoming
/// constraints must still match the new version. Graph changes remain held.
pub fn verify(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    serde_json::to_value(checked_graph(input, name, base)?.changes).map_err(|_| BAD)
}

/// Create only an explicit local branch from the sealed graph-preserving
/// proposal and exact closed committed project. Generic stage/restore
/// authority and graph-changing updates remain held.
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    const ERROR: &str = "NuGet graph branch publication failed";
    let proposal = checked_graph(input, name, base)?;
    let published = crate::git::create_nuget_graph_branch(base, &proposal).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

/// Recover only the exact local immutable graph-preserving candidate.
/// Recheck the complete graph receipt and closed base layout before the
/// existing local ref CAS; grant no generic restoration/remote authority.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    const ERROR: &str = "NuGet graph restoration failed";
    let proposal = checked_graph(input, name, base)?;
    crate::git::restore_nuget_graph(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

/// Read-only observation of the graph-preserving receipt's exact live
/// local candidate, not authorization for generic external staging.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    const ERROR: &str = "NuGet graph reviewed local stage check failed";
    let proposal = checked_graph(input, name, base)?;
    let files =
        crate::git::check_nuget_graph_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    if files != 2 {
        return Err(ERROR);
    }
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,
        "reviewed_only":true,"remote_stage":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: Kind) -> Row {
        Row {
            kind,
            requested: (kind == Kind::Direct).then(|| "[1.0.0, )".to_owned()),
            resolved: "1.0.0".to_owned(),
            content_hash: String::new(),
            dependencies: BTreeMap::new(),
        }
    }

    #[test]
    fn topology_bounds_are_exact() {
        let project = Project {
            framework: "net10.0".to_owned(),
            lock: "packages.lock.json".to_owned(),
            packages: BTreeMap::from([(
                "root".to_owned(),
                super::super::Package {
                    name: "root".to_owned(),
                    version: "1.0.0".to_owned(),
                },
            )]),
        };
        let mut records =
            Records::from([("root".to_owned(), ("root".to_owned(), row(Kind::Direct)))]);
        let mut names = Vec::new();
        for index in 1..MAX_NODES {
            let name = format!("node{index:04}");
            records.insert(name.clone(), (name.clone(), row(Kind::Transitive)));
            names.push(name.clone());
            records
                .get_mut("root")
                .unwrap()
                .1
                .dependencies
                .insert(name, "[1.0.0]".to_owned());
        }
        let mut edges = MAX_NODES - 1;
        let mut overflow = None;
        'outer: for (index, source) in names.iter().enumerate() {
            for target in &names[index + 1..] {
                if edges == MAX_EDGES {
                    overflow = Some((source, target));
                    break 'outer;
                }
                records
                    .get_mut(source)
                    .unwrap()
                    .1
                    .dependencies
                    .insert(target.clone(), "[1.0.0]".to_owned());
                edges += 1;
            }
        }
        assert_eq!(edges, MAX_EDGES);
        assert!(validate(&project, &records).is_ok());
        let (source, target) = overflow.unwrap();
        records
            .get_mut(source)
            .unwrap()
            .1
            .dependencies
            .insert(target.clone(), "[1.0.0]".to_owned());
        assert!(validate(&project, &records).is_err());
        records
            .get_mut(source)
            .unwrap()
            .1
            .dependencies
            .remove(target);
        records.insert(
            "overflow".to_owned(),
            ("overflow".to_owned(), row(Kind::Transitive)),
        );
        assert!(validate(&project, &records).is_err());
    }

    #[test]
    fn bounded_stable_constraints_are_not_guesses() {
        for (range, version, expected) in [
            ("[2.0.0]", "2.0.0", true),
            ("[2.0.0]", "2.0.1", false),
            ("2.0.0", "2.1.0", true),
            ("[2.0.0, )", "1.9.9", false),
            ("[2.0.0, 3.0.0)", "2.0.0", true),
            ("[2.0.0, 3.0.0)", "3.0.0", false),
            ("(1.0.0, 2.0.0]", "2.0.0", true),
            ("(1.0.0, 2.0.0]", "1.0.0", false),
            ("(, 3.0.0]", "1.0.0", true),
        ] {
            assert_eq!(
                Constraint::parse(range)
                    .unwrap()
                    .matches(&stable(version).unwrap()),
                expected
            );
        }
        for invalid in [
            "*",
            "2.*",
            "(2.0.0)",
            "[2.0.0, 1.0.0]",
            "(2.0.0, 2.0.0]",
            "[2.0.0,]",
            "(, )",
            "2.0.0-alpha",
            "[2147483648.0.0]",
        ] {
            assert!(Constraint::parse(invalid).is_err(), "{invalid}");
        }
    }
}
