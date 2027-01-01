//! Exact one-edge ProjectReference and ordinary transitive package topology.
use super::super::{
    Package, Project,
    graph::{
        Kind,
        finite::{Catalog, PackageKey, target_rows},
    },
};
use super::package_graph::parse_request;
use super::package_topology::checked_catalog;
use super::project_graph::{Graph, graph, packages_for, project_name};
use super::{Files, PROPS, central, stable};
use crate::providers;
use serde::{Serialize, Serializer, ser::SerializeMap};
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "invalid NuGet central project package topology transaction";

#[derive(Serialize)]
struct WireRow {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    requested: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved: Option<String>,
    #[serde(rename = "contentHash", skip_serializing_if = "Option::is_none")]
    hash: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    dependencies: BTreeMap<String, String>,
}
type Rows = BTreeMap<(u8, String), (String, WireRow)>;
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
    let out = serde_json::to_string_pretty(&Lock {
        version: 2,
        dependencies: BTreeMap::from([("net10.0", Ordered(rows))]),
    })
    .map_err(|_| BAD)?;
    if out.len() > super::LOCK_LIMIT {
        return Err(BAD);
    }
    Ok(out)
}
fn model_for(
    graph: &Graph,
    path: &str,
    versions: &BTreeMap<String, String>,
    lock: &str,
) -> Result<(Project, BTreeMap<String, &'static str>), &'static str> {
    let mut roots = BTreeMap::new();
    let mut packages = BTreeMap::new();
    for (name, role) in packages_for(graph, path)? {
        let key = name.to_ascii_lowercase();
        if roots.insert(key.clone(), role).is_some()
            || packages
                .insert(
                    key,
                    Package {
                        name: name.to_owned(),
                        version: versions.get(name).ok_or(BAD)?.clone(),
                    },
                )
                .is_some()
        {
            return Err(BAD);
        }
    }
    Ok((
        Project {
            framework: "net10.0".into(),
            lock: lock.into(),
            packages,
        },
        roots,
    ))
}
fn snapshot(
    graph: &Graph,
    versions: &BTreeMap<String, String>,
    catalog: &Catalog,
    used: &mut BTreeSet<PackageKey>,
    selected: &str,
) -> Result<Files, &'static str> {
    let mut result = Files::new();
    let mut identities = BTreeMap::new();
    let names = graph
        .owners
        .keys()
        .map(|p| project_name(p))
        .collect::<Result<BTreeSet<_>, _>>()?;
    for (path, lock) in &graph.owners {
        let (model, roots) = model_for(graph, path, versions, lock)?;
        let records = target_rows(&model, catalog, used)?;
        let mut rows = Rows::new();
        for (folded, (name, row)) in records {
            if names.contains(&folded) || (folded == selected && !roots.contains_key(&folded)) {
                return Err(BAD);
            }
            let identity = (name.clone(), row.resolved.clone());
            if identities
                .insert(folded.clone(), identity.clone())
                .is_some_and(|v| v != identity)
            {
                return Err(BAD);
            }
            let (rank, kind) = match (row.kind, roots.get(&folded).copied()) {
                (Kind::Direct, Some("Direct")) => (0, "Direct"),
                (Kind::Direct, Some("CentralTransitive")) => (3, "CentralTransitive"),
                (Kind::Transitive, None) => (1, "Transitive"),
                _ => return Err(BAD),
            };
            rows.insert(
                (rank, folded),
                (
                    name,
                    WireRow {
                        kind,
                        requested: row.requested,
                        resolved: Some(row.resolved),
                        hash: Some(row.content_hash),
                        dependencies: row.dependencies,
                    },
                ),
            );
        }
        if path == &graph.edge.0 {
            let name = project_name(&graph.edge.1)?;
            let dependencies = packages_for(graph, &graph.edge.1)?
                .into_iter()
                .map(|(package, role)| {
                    if role != "Direct" {
                        return Err(BAD);
                    }
                    Ok((
                        package.to_owned(),
                        format!("[{}, )", versions.get(package).ok_or(BAD)?),
                    ))
                })
                .collect::<Result<_, &'static str>>()?;
            rows.insert(
                (2, name.clone()),
                (
                    name,
                    WireRow {
                        kind: "Project",
                        requested: None,
                        resolved: None,
                        hash: None,
                        dependencies,
                    },
                ),
            );
        }
        result.insert(lock.clone(), render(&rows)?);
    }
    Ok(result)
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
    checked_inner(input, name, base).map_err(|_| BAD)
}
fn checked_inner(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    let req = parse_request(input, name, base)?;
    let graph = graph(&req.files)?;
    let source = req.files.get(PROPS).ok_or(BAD)?;
    let mut versions = central(source, &graph.packages)?;
    let update = &req.group.updates[0];
    let dep = &update.dep;
    if dep.file != PROPS
        || dep.manager != "nuget"
        || dep.datasource != "nuget"
        || versions.get(&dep.name) != Some(&dep.current)
        || stable(&update.next)? <= stable(&dep.current)?
    {
        return Err(BAD);
    }
    // The observed scope propagates the changed central package from its
    // sole referenced project into the consumer. Other alternate ownership
    // patterns remain separate ordinary modes.
    if !packages_for(&graph, &graph.edge.1)?
        .iter()
        .any(|(p, role)| *p == dep.name && *role == "Direct")
    {
        return Err(BAD);
    }
    let catalog = checked_catalog(req.trusted, &req.archives)?;
    let old = catalog
        .get(&(dep.name.clone(), dep.current.clone()))
        .ok_or(BAD)?;
    let new = catalog
        .get(&(dep.name.clone(), update.next.clone()))
        .ok_or(BAD)?;
    if old.0 == new.0 || old.1 == new.1 {
        return Err(BAD);
    }
    let mut used = BTreeSet::new();
    let selected = dep.name.to_ascii_lowercase();
    let original_locks = snapshot(&graph, &versions, &catalog, &mut used, &selected)?;
    if original_locks
        .iter()
        .any(|(path, raw)| req.files.get(path) != Some(raw))
    {
        return Err(BAD);
    }
    versions.insert(dep.name.clone(), update.next.clone());
    let edited = providers::edit(source, update).map_err(|_| BAD)?;
    if central(&edited, &graph.packages)? != versions {
        return Err(BAD);
    }
    let target = snapshot(&graph, &versions, &catalog, &mut used, &selected)?;
    if used.len() != catalog.len() {
        return Err(BAD);
    }
    let mut changes = Files::from([(PROPS.to_owned(), edited)]);
    for (path, lock) in &graph.owners {
        let raw = target.get(lock).ok_or(BAD)?;
        let affected = packages_for(&graph, path)?
            .iter()
            .any(|(p, _)| *p == dep.name);
        if affected != (original_locks.get(lock) != Some(raw)) {
            return Err(BAD);
        }
        if affected {
            changes.insert(lock.clone(), raw.clone());
        }
    }
    if !(3..=9).contains(&changes.len())
        || changes
            .iter()
            .any(|(path, new)| req.files.get(path) == Some(new))
    {
        return Err(BAD);
    }
    Ok(Proposal {
        originals: req.files,
        changes,
    })
}

pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    serde_json::to_value(
        crate::git::create_nuget_cpm_project_package_topology_branch(base, &proposal)
            .map_err(|_| "NuGet central project package topology branch publication failed")?,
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
    crate::git::check_nuget_cpm_project_package_topology_stage(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central project package topology reviewed local stage check failed")?;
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
    crate::git::restore_nuget_cpm_project_package_topology(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central project package topology restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/project-package-topology-sdk-10.0.405.reference.json"
    );
    fn fixture() -> serde_json::Value {
        serde_json::from_str(FIXTURE).unwrap()
    }
    fn files(phase: &str) -> Files {
        serde_json::from_value(fixture()[phase].clone()).unwrap()
    }
    fn catalog() -> Catalog {
        fixture()["archives"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    (
                        row["package"].as_str().unwrap().into(),
                        row["version"].as_str().unwrap().into(),
                    ),
                    (
                        row["content_hash"].as_str().unwrap().into(),
                        serde_json::from_value(row["dependencies"].clone()).unwrap(),
                    ),
                )
            })
            .collect()
    }
    #[test]
    fn actual_combined_old_and_target_role_order_match_all_locks() {
        let mut used = BTreeSet::new();
        let catalog = catalog();
        for phase in ["before", "after"] {
            let files = files(phase);
            let graph = graph(&files).unwrap();
            let versions = central(&files[PROPS], &graph.packages).unwrap();
            let locks = snapshot(&graph, &versions, &catalog, &mut used, "demo.top").unwrap();
            for lock in graph.owners.values() {
                assert_eq!(locks[lock], files[lock]);
            }
        }
        assert_eq!(used.len(), catalog.len());
    }
    #[test]
    fn actual_combined_wrong_reference_owner_holds() {
        let mut files = files("before");
        let path = "src/app/App.csproj";
        let source = files[path].replace("../core/Core.csproj", "../trace/Trace.csproj");
        files.insert(path.into(), source);
        assert!(graph(&files).is_err());
    }
    #[test]
    fn actual_combined_ambiguous_package_candidate_holds() {
        let files = files("after");
        let graph = graph(&files).unwrap();
        let versions = central(&files[PROPS], &graph.packages).unwrap();
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Top".into(), "1.1.0".into()))
            .unwrap()
            .1
            .insert("Demo.Middle".into(), "[2.0.0, )".into());
        assert!(
            snapshot(
                &graph,
                &versions,
                &catalog,
                &mut BTreeSet::new(),
                "demo.top"
            )
            .is_err()
        );
    }
    #[test]
    fn actual_combined_transitive_project_name_collision_holds() {
        let files = files("after");
        let graph = graph(&files).unwrap();
        let versions = central(&files[PROPS], &graph.packages).unwrap();
        let mut catalog = catalog();
        let metadata = catalog[&("Demo.Alternate".into(), "4.0.0".into())].clone();
        catalog.insert(("core".into(), "4.0.0".into()), metadata);
        let middle = &mut catalog
            .get_mut(&("Demo.Middle".into(), "2.1.0".into()))
            .unwrap()
            .1;
        middle.clear();
        middle.insert("core".into(), "[4.0.0]".into());
        assert!(
            snapshot(
                &graph,
                &versions,
                &catalog,
                &mut BTreeSet::new(),
                "demo.top"
            )
            .is_err()
        );
    }
}
