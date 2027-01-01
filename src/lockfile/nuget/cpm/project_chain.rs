//! Closed canonical CPM acyclic linear project chain. Independently observed
//! role-grouped schema-2 Project/CentralTransitive rows and direct precedence.
//! Branching/fanout, multiple disconnected chains and general MSBuild hold.
use super::{
    Archive, Files, PROPS, Receipt, archive_matches, central, document, id, plain_children, scalar,
    stable, tag, valid_hash,
};
use crate::{Group, providers, unique_json};
use roxmltree::Node;
use serde::{Deserialize, Serialize, Serializer, ser::SerializeMap};
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid NuGet central package project chain transaction";
const MAX_FILES: usize = 17;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "super::super::group")]
    group: Group,
    #[serde(deserialize_with = "super::super::files::<MAX_FILES, _>")]
    files: Files,
    #[serde(deserialize_with = "super::super::objects")]
    trusted: Vec<Receipt>,
    #[serde(deserialize_with = "super::super::objects")]
    archives: Vec<Archive>,
}

struct Project {
    packages: BTreeSet<String>,
    include: Option<String>,
}

fn clean(node: Node<'_, '_>, name: &str) -> bool {
    tag(node, name) && node.attributes().len() == 0 && plain_children(node)
}

fn project(source: &str) -> Result<Project, &'static str> {
    let doc = document(source).map_err(|_| BAD)?;
    let root = doc.root_element();
    if !tag(root, "Project")
        || root.attributes().len() != 1
        || root.attribute("Sdk") != Some("Microsoft.NET.Sdk")
        || !plain_children(root)
    {
        return Err(BAD);
    }
    let mut framework = false;
    let mut lock = false;
    let mut packages = BTreeSet::new();
    let mut folded = BTreeSet::new();
    let mut include = None;
    for child in root.children().filter(Node::is_element) {
        if clean(child, "PropertyGroup") {
            for property in child.children().filter(Node::is_element) {
                let value = scalar(property).map_err(|_| BAD)?;
                if tag(property, "TargetFramework") && value == "net10.0" && !framework {
                    framework = true;
                } else if tag(property, "RestorePackagesWithLockFile") && value == "true" && !lock {
                    lock = true;
                } else {
                    return Err(BAD);
                }
            }
        } else if clean(child, "ItemGroup") {
            for item in child.children().filter(Node::is_element) {
                let attr = item.attribute_node("Include").ok_or(BAD)?;
                let value = attr.value();
                if attr.namespace().is_some()
                    || item.attributes().len() != 1
                    || item.first_child().is_some()
                    || &source[attr.range_value()] != value
                {
                    return Err(BAD);
                }
                if tag(item, "PackageReference") {
                    if !id(value)
                        || !folded.insert(value.to_ascii_lowercase())
                        || !packages.insert(value.to_owned())
                        || packages.len() > 16
                    {
                        return Err(BAD);
                    }
                } else if tag(item, "ProjectReference") {
                    if value.is_empty()
                        || value.len() > 512
                        || include.replace(value.to_owned()).is_some()
                    {
                        return Err(BAD);
                    }
                } else {
                    return Err(BAD);
                }
            }
        } else {
            return Err(BAD);
        }
    }
    if !framework || !lock || packages.is_empty() {
        return Err(BAD);
    }
    Ok(Project { packages, include })
}

fn relative_reference(from: &str, target: &str) -> String {
    let directory = from.rsplit_once('/').map_or("", |(dir, _)| dir);
    let source: Vec<_> = directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let destination: Vec<_> = target.split('/').collect();
    let parent_len = destination.len().saturating_sub(1);
    let common = source
        .iter()
        .zip(destination.iter().take(parent_len))
        .take_while(|(a, b)| a == b)
        .count();
    std::iter::repeat_n("..", source.len() - common)
        .chain(destination.iter().skip(common).copied())
        .collect::<Vec<_>>()
        .join("/")
}

fn project_stem(path: &str) -> Result<&str, &'static str> {
    let name = path
        .rsplit('/')
        .next()
        .and_then(|part| part.strip_suffix(".csproj"))
        .ok_or(BAD)?;
    if !id(name) {
        return Err(BAD);
    }
    Ok(name)
}
fn project_name(path: &str) -> Result<String, &'static str> {
    Ok(project_stem(path)?.to_ascii_lowercase())
}

struct Graph {
    owners: BTreeMap<String, String>,
    projects: BTreeMap<String, Project>,
    edges: BTreeMap<String, String>,
    packages: BTreeSet<String>,
}

fn graph(files: &Files) -> Result<Graph, &'static str> {
    graph_with(files, false)
}

fn shared_target_graph(files: &Files) -> Result<Graph, &'static str> {
    graph_with(files, true)
}

// Shared grammar and graph inventory, separate topology gates. The old
// linear wrapper explicitly retains its one-incoming connected-chain rule.
fn graph_with(files: &Files, allow_shared_targets: bool) -> Result<Graph, &'static str> {
    let owners = super::roster::owner_paths(files).map_err(|_| BAD)?;
    let mut projects = BTreeMap::new();
    let mut package_ids = BTreeMap::new();
    let mut names = BTreeSet::new();
    for path in owners.keys() {
        let parsed = project(files.get(path).ok_or(BAD)?)?;
        if !names.insert(project_name(path)?) {
            return Err(BAD);
        }
        for package in &parsed.packages {
            if package_ids
                .insert(package.to_ascii_lowercase(), package.clone())
                .is_some_and(|prior| &prior != package)
            {
                return Err(BAD);
            }
        }
        projects.insert(path.clone(), parsed);
    }
    if package_ids.keys().any(|key| names.contains(key)) {
        return Err(BAD);
    }
    let mut edges = BTreeMap::new();
    let mut targets = BTreeSet::new();
    for (path, project) in &projects {
        if let Some(include) = &project.include {
            let target = owners
                .keys()
                .find(|candidate| {
                    *candidate != path && relative_reference(path, candidate) == *include
                })
                .ok_or(BAD)?;
            // One outgoing literal per project (parser), one incoming use
            // per referenced owner, and one connected chain. Branching and
            // fanout are intentionally outside this independently observed mode.
            if !targets.insert(target.clone()) && !allow_shared_targets {
                return Err(BAD);
            }
            edges.insert(path.clone(), target.clone());
        }
    }
    if edges.is_empty() {
        return Err(BAD);
    }
    let graph = Graph {
        owners,
        projects,
        edges,
        packages: package_ids.into_values().collect(),
    };
    if allow_shared_targets {
        // A finite functional acyclic graph is connected iff all edge
        // sources reach the same terminal referenced project. Independent
        // no-edge owner nodes remain as unchanged or direct-only controls.
        let mut terminal = None;
        for path in graph.edges.keys() {
            let reachable = reachable(&graph, path)?;
            let last = *reachable.last().ok_or(BAD)?;
            if terminal.replace(last).is_some_and(|prior| prior != last) {
                return Err(BAD);
            }
        }
    } else {
        let roots = graph
            .edges
            .keys()
            .filter(|path| !targets.contains(*path))
            .collect::<Vec<_>>();
        if roots.len() != 1 || reachable(&graph, roots[0])?.len() != graph.edges.len() {
            return Err(BAD);
        }
    }
    Ok(graph)
}

fn reachable<'a>(graph: &'a Graph, path: &str) -> Result<Vec<&'a str>, &'static str> {
    let mut result = Vec::new();
    let mut visited = BTreeSet::from([path]);
    let mut current = path;
    while let Some(next) = graph.edges.get(current) {
        if !visited.insert(next.as_str()) || visited.len() > graph.owners.len() {
            return Err(BAD);
        }
        result.push(next.as_str());
        current = next;
    }
    Ok(result)
}

#[derive(Serialize)]
struct Row {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    requested: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved: Option<String>,
    #[serde(rename = "contentHash", skip_serializing_if = "Option::is_none")]
    hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dependencies: Option<BTreeMap<String, String>>,
}
impl Row {
    fn package(kind: &'static str, version: &str, hash: &str) -> Self {
        Self {
            kind,
            requested: Some(format!("[{version}, )")),
            resolved: Some(version.to_owned()),
            hash: Some(hash.to_owned()),
            dependencies: None,
        }
    }
    fn project(dependencies: BTreeMap<String, String>) -> Self {
        Self {
            kind: "Project",
            requested: None,
            resolved: None,
            hash: None,
            dependencies: Some(dependencies),
        }
    }
}

type Rows = BTreeMap<(u8, String), (String, Row)>;
struct Ordered<'a>(&'a Rows);
impl Serialize for Ordered<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, row) in self.0.values() {
            map.serialize_entry(name, row)?;
        }
        map.end()
    }
}
fn render(rows: &Rows) -> Result<String, &'static str> {
    #[derive(Serialize)]
    struct Lock<'a> {
        version: u8,
        dependencies: BTreeMap<&'a str, Ordered<'a>>,
    }
    let text = serde_json::to_string_pretty(&Lock {
        version: 2,
        dependencies: BTreeMap::from([("net10.0", Ordered(rows))]),
    })
    .map_err(|_| BAD)?;
    if text.len() > super::LOCK_LIMIT {
        return Err(BAD);
    }
    Ok(text)
}

fn packages_for<'a>(
    graph: &'a Graph,
    path: &str,
) -> Result<Vec<(&'a str, &'static str)>, &'static str> {
    let owner = graph.projects.get(path).ok_or(BAD)?;
    let mut packages: BTreeMap<&str, &str> = owner
        .packages
        .iter()
        .map(|p| (p.as_str(), "Direct"))
        .collect();
    for target in reachable(graph, path)? {
        let project = graph.projects.get(target).ok_or(BAD)?;
        for package in &project.packages {
            // A direct reference wins over reachable central inheritance;
            // the old complete source lock must prove the observed role.
            packages
                .entry(package.as_str())
                .or_insert("CentralTransitive");
        }
    }
    Ok(packages.into_iter().collect())
}

fn rows(
    graph: &Graph,
    path: &str,
    versions: &BTreeMap<String, String>,
    hashes: &BTreeMap<String, String>,
) -> Result<Rows, &'static str> {
    let mut rows = Rows::new();
    for (name, kind) in packages_for(graph, path)? {
        let version = versions.get(name).ok_or(BAD)?;
        let hash = hashes.get(name).ok_or(BAD)?;
        let role = if kind == "Direct" { 0 } else { 2 };
        rows.insert(
            (role, name.to_ascii_lowercase()),
            (name.to_owned(), Row::package(kind, version, hash)),
        );
    }
    for target in reachable(graph, path)? {
        let name = project_name(target)?;
        let referenced = graph.projects.get(target).ok_or(BAD)?;
        let mut dependencies = referenced
            .packages
            .iter()
            .map(|package| {
                versions
                    .get(package)
                    .map(|version| (package.clone(), format!("[{version}, )")))
                    .ok_or(BAD)
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        if let Some(child) = graph.edges.get(target) {
            // Project row ID lowercases the stem, but dependencies retain the
            // child's exact original stem case and default project version
            // range emitted by the observed net10.0 CPM fixture.
            if dependencies
                .insert(project_stem(child)?.to_owned(), "[1.0.0, )".to_owned())
                .is_some()
            {
                return Err(BAD);
            }
        }
        if rows
            .insert((1, name.clone()), (name, Row::project(dependencies)))
            .is_some()
        {
            return Err(BAD);
        }
    }
    Ok(rows)
}

pub(crate) struct Proposal {
    originals: Files,
    changes: Files,
}
impl Proposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    let (originals, changes) = checked_maps(input, name, base, graph)?;
    Ok(Proposal { originals, changes })
}

// This internal constructor yields only maps, not the old chain's sealed
// type. The new mode independently wraps its prevalidated shared-target
// graph maps in its own private-field proposal; it cannot enter old Git API.
pub(super) fn checked_shared_target(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<(Files, Files), &'static str> {
    checked_maps(input, name, base, shared_target_graph)
}

fn checked_maps(
    input: &[u8],
    name: &str,
    base: &str,
    admit: fn(&Files) -> Result<Graph, &'static str>,
) -> Result<(Files, Files), &'static str> {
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
    let req: Input = unique_json::from_object(input).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name || req.group.updates.len() != 1 {
        return Err(BAD);
    }
    let graph = admit(&req.files)?;
    let source = req.files.get(PROPS).ok_or(BAD)?;
    let mut versions = central(source, &graph.packages).map_err(|_| BAD)?;
    let update = &req.group.updates[0];
    let dep = &update.dep;
    if dep.file != PROPS
        || dep.manager != "nuget"
        || dep.datasource != "nuget"
        || versions.get(&dep.name) != Some(&dep.current)
        || stable(&update.next).map_err(|_| BAD)? <= stable(&dep.current).map_err(|_| BAD)?
    {
        return Err(BAD);
    }
    let mut hashes = BTreeMap::new();
    for (path, lock) in &graph.owners {
        let source = req.files.get(lock).ok_or(BAD)?;
        if source.len() > super::LOCK_LIMIT {
            return Err(BAD);
        }
        let parsed = super::super::super::parse(source).map_err(|_| BAD)?;
        let observed = parsed
            .get("dependencies")
            .and_then(|d| d.get("net10.0"))
            .and_then(serde_json::Value::as_object)
            .ok_or(BAD)?;
        for (package, _) in packages_for(&graph, path)? {
            let hash = observed
                .get(package)
                .and_then(|row| row.get("contentHash"))
                .and_then(serde_json::Value::as_str)
                .filter(|hash| valid_hash(hash))
                .ok_or(BAD)?;
            if hashes
                .insert(package.to_owned(), hash.to_owned())
                .is_some_and(|old| old != hash)
            {
                return Err(BAD);
            }
        }
    }
    for (path, lock) in &graph.owners {
        if render(&rows(&graph, path, &versions, &hashes)?)? != *req.files.get(lock).ok_or(BAD)? {
            return Err(BAD);
        }
    }
    let mut evidence: BTreeMap<_, _> = versions
        .iter()
        .map(|(package, version)| {
            hashes
                .get(package)
                .map(|hash| ((package.clone(), version.clone()), Some(hash.clone())))
                .ok_or(BAD)
        })
        .collect::<Result<_, _>>()?;
    if evidence
        .insert((dep.name.clone(), update.next.clone()), None)
        .is_some()
        || req.trusted.len() != evidence.len()
        || req.archives.len() != evidence.len()
    {
        return Err(BAD);
    }
    let mut archives = BTreeMap::new();
    for archive in &req.archives {
        if archives
            .insert((&archive.package, &archive.version), archive)
            .is_some()
        {
            return Err(BAD);
        }
    }
    let mut replacement = None;
    for receipt in &req.trusted {
        let prior = evidence
            .remove(&(receipt.package.clone(), receipt.version.clone()))
            .ok_or(BAD)?;
        let archive = archives
            .remove(&(&receipt.package, &receipt.version))
            .ok_or(BAD)?;
        if !receipt.leaf
            || !valid_hash(&receipt.content_hash)
            || prior
                .as_ref()
                .is_some_and(|old| old != &receipt.content_hash)
            || !archive_matches(&archive.nupkg_base64, &receipt.content_hash)
        {
            return Err(BAD);
        }
        if prior.is_none() {
            replacement = Some(receipt.content_hash.clone());
        }
    }
    if !evidence.is_empty() || !archives.is_empty() {
        return Err(BAD);
    }
    let hash = replacement.ok_or(BAD)?;
    if hashes.insert(dep.name.clone(), hash.clone()) == Some(hash) {
        return Err(BAD);
    }
    versions.insert(dep.name.clone(), update.next.clone());
    let edited = providers::edit(source, update).map_err(|_| BAD)?;
    if central(&edited, &graph.packages).map_err(|_| BAD)? != versions {
        return Err(BAD);
    }
    let mut changes = Files::from([(PROPS.to_owned(), edited)]);
    for (path, lock) in &graph.owners {
        let after = render(&rows(&graph, path, &versions, &hashes)?)?;
        let before = req.files.get(lock).ok_or(BAD)?;
        let affected = packages_for(&graph, path)?
            .iter()
            .any(|(package, _)| *package == dep.name);
        if affected && &after != before {
            changes.insert(lock.clone(), after);
        } else if affected || &after != before {
            return Err(BAD);
        }
    }
    if !(2..=9).contains(&changes.len()) {
        return Err(BAD);
    }
    Ok((req.files, changes))
}

pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    serde_json::to_value(
        crate::git::create_nuget_cpm_project_chain_branch(base, &proposal)
            .map_err(|_| "NuGet central package project chain branch publication failed")?,
    )
    .map_err(|_| BAD)
}
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    crate::git::check_nuget_cpm_project_chain_stage(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package project chain reviewed local stage check failed")?;
    Ok(
        serde_json::json!({"files":proposal.changes().len(),"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false}),
    )
}
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    crate::git::restore_nuget_cpm_project_chain(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package project chain restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHAIN: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/project-chain-sdk-10.0.405.reference.json"
    );
    const EDGE: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/project-graph-sdk-10.0.405.reference.json"
    );

    #[test]
    fn actual_chain_and_one_edge_role_order_matches_independent_locks() {
        for fixture in [CHAIN, EDGE] {
            let fixture = serde_json::from_str::<serde_json::Value>(fixture).unwrap();
            for label in ["before", "after"] {
                let files: Files = serde_json::from_value(fixture[label].clone()).unwrap();
                let graph = graph(&files).unwrap();
                let versions = central(&files[PROPS], &graph.packages).unwrap();
                let mut hashes = BTreeMap::new();
                for (path, lock) in &graph.owners {
                    let parsed = serde_json::from_str::<serde_json::Value>(&files[lock]).unwrap();
                    for (package, _) in packages_for(&graph, path).unwrap() {
                        hashes.insert(
                            package.to_owned(),
                            parsed["dependencies"]["net10.0"][package]["contentHash"]
                                .as_str()
                                .unwrap()
                                .to_owned(),
                        );
                    }
                }
                for (path, lock) in &graph.owners {
                    assert_eq!(
                        render(&rows(&graph, path, &versions, &hashes).unwrap()).unwrap(),
                        files[lock]
                    );
                }
                assert!(
                    !packages_for(&graph, "tools/trace/Trace.csproj")
                        .unwrap()
                        .iter()
                        .any(|(p, _)| *p == "Demo.Leaf")
                );
                if graph.edges.len() == 2 {
                    let packages = packages_for(&graph, "src/app/App.csproj").unwrap();
                    assert!(packages.contains(&("Demo.Leaf", "Direct")));
                    assert!(packages.contains(&("aa", "CentralTransitive")));
                    assert_eq!(reachable(&graph, "src/app/App.csproj").unwrap().len(), 2);
                }
            }
        }
    }

    #[test]
    fn unobserved_branch_fanout_and_cycles_hold() {
        let fixture = serde_json::from_str::<serde_json::Value>(CHAIN).unwrap();
        let files: Files = serde_json::from_value(fixture["before"].clone()).unwrap();
        let mut branch = files.clone();
        let owner = "src/app/App.csproj";
        branch.insert(
            owner.to_owned(),
            files[owner].replace(
                "</ItemGroup>",
                "<ProjectReference Include=\"../core/Core.csproj\" /></ItemGroup>",
            ),
        );
        assert!(graph(&branch).is_err());
        let mut fanout = files.clone();
        let trace = "tools/trace/Trace.csproj";
        fanout.insert(
            trace.to_owned(),
            files[trace].replace(
                "</ItemGroup>",
                "<ProjectReference Include=\"../../src/core/Core.csproj\" /></ItemGroup>",
            ),
        );
        assert!(graph(&fanout).is_err());
        let mut cycle = files.clone();
        let core = "src/core/Core.csproj";
        cycle.insert(
            core.to_owned(),
            files[core].replace(
                "</ItemGroup>",
                "<ProjectReference Include=\"../app/App.csproj\" /></ItemGroup>",
            ),
        );
        assert!(graph(&cycle).is_err());
    }

    #[test]
    fn actual_shared_target_role_order_and_old_linear_boundary() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../fixtures/nuget-cpm-source/project-fanout-sdk-10.0.405.reference.json"
        ))
        .unwrap();
        for label in ["before", "after"] {
            let files: Files = serde_json::from_value(fixture[label].clone()).unwrap();
            assert!(graph(&files).is_err());
            let shared = shared_target_graph(&files).unwrap();
            assert_eq!(shared.edges.len(), 2);
            assert_eq!(
                reachable(&shared, "src/left/Left.csproj").unwrap(),
                ["src/core/Core.csproj"]
            );
            assert_eq!(
                reachable(&shared, "src/right/Right.csproj").unwrap(),
                ["src/core/Core.csproj"]
            );
            let versions = central(&files[PROPS], &shared.packages).unwrap();
            let mut hashes = BTreeMap::new();
            for (path, lock) in &shared.owners {
                let parsed: serde_json::Value = serde_json::from_str(&files[lock]).unwrap();
                for (package, _) in packages_for(&shared, path).unwrap() {
                    hashes.insert(
                        package.to_owned(),
                        parsed["dependencies"]["net10.0"][package]["contentHash"]
                            .as_str()
                            .unwrap()
                            .to_owned(),
                    );
                }
            }
            for (path, lock) in &shared.owners {
                assert_eq!(
                    render(&rows(&shared, path, &versions, &hashes).unwrap()).unwrap(),
                    files[lock]
                );
            }
            assert!(
                packages_for(&shared, "src/left/Left.csproj")
                    .unwrap()
                    .contains(&("Demo.Leaf", "CentralTransitive"))
            );
            assert!(
                packages_for(&shared, "src/right/Right.csproj")
                    .unwrap()
                    .contains(&("Demo.Leaf", "Direct"))
            );
            let mut outgoing = files.clone();
            let left = "src/left/Left.csproj";
            outgoing.insert(
                left.into(),
                files[left].replace(
                    "</ItemGroup>",
                    "<ProjectReference Include=\"../right/Right.csproj\" /></ItemGroup>",
                ),
            );
            assert!(shared_target_graph(&outgoing).is_err());
            let mut cycle = files.clone();
            let core = "src/core/Core.csproj";
            cycle.insert(
                core.into(),
                files[core].replace(
                    "</ItemGroup>",
                    "<ProjectReference Include=\"../left/Left.csproj\" /></ItemGroup>",
                ),
            );
            assert!(shared_target_graph(&cycle).is_err());
            let mut disconnected = files.clone();
            let trace = "tools/trace/Trace.csproj";
            disconnected.insert(
                trace.into(),
                files[trace].replace(
                    "</ItemGroup>",
                    "<ProjectReference Include=\"../other/Other.csproj\" /></ItemGroup>",
                ),
            );
            disconnected.insert("tools/other/Other.csproj".into(), files[trace].clone());
            disconnected.insert("tools/other/packages.lock.json".into(), String::new());
            assert!(shared_target_graph(&disconnected).is_err());
        }
    }
}
