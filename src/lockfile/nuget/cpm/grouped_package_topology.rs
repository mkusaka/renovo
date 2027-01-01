//! Explicit grouped ordinary central package topology transition, no registry resolver.
use super::super::{
    Package, Project,
    graph::{
        finite::{Catalog, PackageKey, target_rows},
        render_version,
    },
};
use super::package_graph::Input;
use super::package_topology::checked_catalog;
use super::{Files, PROPS, central, project, stable};
use crate::{providers, unique_json};
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "invalid NuGet central grouped package topology transaction";
type Owners = BTreeMap<String, BTreeSet<String>>;
struct Scope {
    owners: Owners,
    all: BTreeSet<String>,
}
fn scope(files: &Files) -> Result<Scope, &'static str> {
    let roster = super::roster::owner_paths(files)?;
    let mut owners = Owners::new();
    let mut all = BTreeSet::new();
    let mut identities = BTreeMap::new();
    for (path, lock) in roster {
        let (framework, refs) = project(files.get(&path).ok_or(BAD)?)?;
        if framework != "net10.0" {
            return Err(BAD);
        }
        for name in &refs {
            if identities
                .insert(name.to_ascii_lowercase(), name.clone())
                .is_some_and(|v| v != *name)
            {
                return Err(BAD);
            }
            all.insert(name.clone());
        }
        owners.insert(lock, refs);
    }
    Ok(Scope { owners, all })
}
fn snapshot(
    scope: &Scope,
    versions: &BTreeMap<String, String>,
    catalog: &Catalog,
    used: &mut BTreeSet<PackageKey>,
    selected: &BTreeSet<String>,
) -> Result<Files, &'static str> {
    let mut output = Files::new();
    let mut identities = BTreeMap::new();
    for (lock, roots) in &scope.owners {
        let packages = roots
            .iter()
            .map(|name| {
                Ok((
                    name.to_ascii_lowercase(),
                    Package {
                        name: name.clone(),
                        version: versions.get(name).ok_or(BAD)?.clone(),
                    },
                ))
            })
            .collect::<Result<_, &'static str>>()?;
        let model = Project {
            framework: "net10.0".into(),
            lock: lock.clone(),
            packages,
        };
        let rows = target_rows(&model, catalog, used)?;
        for (key, (name, row)) in &rows {
            if selected.contains(key) && !roots.contains(name) {
                return Err(BAD);
            }
            let id = (name.clone(), row.resolved.clone());
            if identities
                .insert(key.clone(), id.clone())
                .is_some_and(|v| v != id)
            {
                return Err(BAD);
            }
        }
        output.insert(lock.clone(), render_version(&model.framework, &rows, 2)?);
    }
    Ok(output)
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
    if req.revision != base || req.group.name != name || !(2..=8).contains(&req.group.updates.len())
    {
        return Err(BAD);
    }
    let scope = scope(&req.files)?;
    let original = req.files.get(PROPS).ok_or(BAD)?;
    let mut versions = central(original, &scope.all)?;
    let mut selected = BTreeSet::new();
    let catalog = checked_catalog(req.trusted, &req.archives)?;
    let mut changed_graph = false;
    for update in &req.group.updates {
        let dep = &update.dep;
        if dep.file != PROPS
            || dep.manager != "nuget"
            || dep.datasource != "nuget"
            || versions.get(&dep.name) != Some(&dep.current)
            || stable(&update.next)? <= stable(&dep.current)?
            || !selected.insert(dep.name.to_ascii_lowercase())
        {
            return Err(BAD);
        }
        let prior = catalog
            .get(&(dep.name.clone(), dep.current.clone()))
            .ok_or(BAD)?;
        let target = catalog
            .get(&(dep.name.clone(), update.next.clone()))
            .ok_or(BAD)?;
        if prior.0 == target.0 {
            return Err(BAD);
        }
        changed_graph |= prior.1 != target.1;
    }
    if !changed_graph {
        return Err(BAD);
    }
    let mut used = BTreeSet::new();
    let old = snapshot(&scope, &versions, &catalog, &mut used, &selected)?;
    if old
        .iter()
        .any(|(path, raw)| req.files.get(path) != Some(raw))
    {
        return Err(BAD);
    }
    let mut edited = original.clone();
    for update in &req.group.updates {
        versions.insert(update.dep.name.clone(), update.next.clone());
        edited = providers::edit(&edited, update).map_err(|_| BAD)?;
    }
    if central(&edited, &scope.all)? != versions {
        return Err(BAD);
    }
    let target = snapshot(&scope, &versions, &catalog, &mut used, &selected)?;
    if used.len() != catalog.len() {
        return Err(BAD);
    }
    let mut changes = Files::from([(PROPS.to_owned(), edited)]);
    for (lock, refs) in &scope.owners {
        let affected = refs
            .iter()
            .any(|name| selected.contains(&name.to_ascii_lowercase()));
        let raw = target.get(lock).ok_or(BAD)?;
        if affected != (old.get(lock) != Some(raw)) {
            return Err(BAD);
        }
        if affected {
            changes.insert(lock.clone(), raw.clone());
        }
    }
    if !(2..=9).contains(&changes.len())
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
        crate::git::create_nuget_cpm_grouped_package_topology_branch(base, &proposal)
            .map_err(|_| "NuGet central grouped package topology branch publication failed")?,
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
    crate::git::check_nuget_cpm_grouped_package_topology_stage(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central grouped package topology reviewed local stage check failed")?;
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
    crate::git::restore_nuget_cpm_grouped_package_topology(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central grouped package topology restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/grouped-package-topology-sdk-10.0.405.reference.json"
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
    fn selected() -> BTreeSet<String> {
        BTreeSet::from(["demo.top".into(), "aa".into()])
    }
    #[test]
    fn actual_grouped_owners_source_target_all_locks_roundtrip() {
        let mut used = BTreeSet::new();
        let catalog = catalog();
        for phase in ["before", "after"] {
            let files = files(phase);
            let scope = scope(&files).unwrap();
            let versions = central(&files[PROPS], &scope.all).unwrap();
            let locks = snapshot(&scope, &versions, &catalog, &mut used, &selected()).unwrap();
            for lock in scope.owners.keys() {
                assert_eq!(locks[lock], files[lock]);
            }
        }
        assert_eq!(used.len(), catalog.len());
    }
    #[test]
    fn actual_grouped_membership_distinct_and_complete() {
        let scope = scope(&files("before")).unwrap();
        assert_eq!(
            scope.owners["src/app/packages.lock.json"],
            BTreeSet::from(["Demo.Top".into(), "aa".into()])
        );
        assert_eq!(
            scope.owners["src/worker/packages.lock.json"],
            BTreeSet::from(["Demo.Top".into()])
        );
        assert_eq!(
            scope.owners["tools/trace/packages.lock.json"],
            BTreeSet::from(["aa".into()])
        );
    }
    #[test]
    fn actual_grouped_unknown_transitive_or_ambiguity_holds() {
        let files = files("after");
        let scope = scope(&files).unwrap();
        let versions = central(&files[PROPS], &scope.all).unwrap();
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Top".into(), "1.1.0".into()))
            .unwrap()
            .1
            .insert("Demo.Middle".into(), "[2.0.0, )".into());
        assert!(
            snapshot(
                &scope,
                &versions,
                &catalog,
                &mut BTreeSet::new(),
                &selected()
            )
            .is_err()
        );
    }
    #[test]
    fn actual_grouped_selected_transitive_only_holds() {
        let files = files("after");
        let scope = scope(&files).unwrap();
        let versions = central(&files[PROPS], &scope.all).unwrap();
        let mut catalog = catalog();
        // aa is selected in App/Trace directly, but Worker has only Top.
        // Its induced aa dependency is outside the observed direct-owner scope.
        catalog
            .get_mut(&("Demo.Top".into(), "1.1.0".into()))
            .unwrap()
            .1
            .insert("aa".into(), "[2.1.0]".into());
        assert!(
            snapshot(
                &scope,
                &versions,
                &catalog,
                &mut BTreeSet::new(),
                &selected()
            )
            .is_err()
        );
    }
}
