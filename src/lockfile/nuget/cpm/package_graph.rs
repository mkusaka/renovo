//! Explicit central-version ordinary package graph-preserving transaction.
use super::super::{
    Package, Project,
    graph::{Kind, Records, original_version, render_version, validate},
};
use super::{Archive, Files, PROPS, archive_matches, central, project, stable, valid_hash};
use crate::{Group, providers, unique_json};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid NuGet central package graph transaction";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    pub(super) package: String,
    pub(super) version: String,
    pub(super) content_hash: String,
    pub(super) framework: String,
    #[serde(deserialize_with = "unique_json::unique_map")]
    pub(super) dependencies: BTreeMap<String, String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    pub(super) revision: String,
    #[serde(deserialize_with = "super::super::group")]
    pub(super) group: Group,
    #[serde(deserialize_with = "super::super::files::<17, _>")]
    pub(super) files: Files,
    #[serde(deserialize_with = "super::super::objects")]
    pub(super) trusted: Vec<Receipt>,
    #[serde(deserialize_with = "super::super::objects")]
    pub(super) archives: Vec<Archive>,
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

pub(super) type PackageKey = (String, String);
pub(super) type Metadata = (String, BTreeMap<String, String>);
pub(super) fn parse_request(input: &[u8], name: &str, base: &str) -> Result<Input, &'static str> {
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
    Ok(req)
}
pub(super) struct Reviewed {
    pub(super) union: BTreeSet<String>,
    pub(super) versions: BTreeMap<String, String>,
    pub(super) owners: BTreeMap<String, (Project, Records)>,
    pub(super) expected: BTreeMap<PackageKey, Metadata>,
}
pub(super) fn review_original(req: &Input) -> Result<Reviewed, &'static str> {
    let roster = super::roster::owner_paths(&req.files)?;
    let source = req.files.get(PROPS).ok_or(BAD)?;
    let update = &req.group.updates[0];
    let dep = &update.dep;
    if dep.file != PROPS
        || dep.manager != "nuget"
        || dep.datasource != "nuget"
        || stable(&update.next)? <= stable(&dep.current)?
    {
        return Err(BAD);
    }
    let mut union = BTreeSet::new();
    let mut folded = BTreeMap::new();
    let mut owner_refs = BTreeMap::new();
    for (path, lock) in roster {
        let (framework, refs) = project(req.files.get(&path).ok_or(BAD)?)?;
        if framework != "net10.0" {
            return Err(BAD);
        }
        for package in &refs {
            if folded
                .insert(package.to_ascii_lowercase(), package.clone())
                .is_some_and(|prior| &prior != package)
            {
                return Err(BAD);
            }
            union.insert(package.clone());
        }
        owner_refs.insert(lock, refs);
    }
    let versions = central(source, &union)?;
    if versions.get(&dep.name) != Some(&dep.current) {
        return Err(BAD);
    }
    let selected_key = dep.name.to_ascii_lowercase();
    let mut owners = BTreeMap::<String, (Project, Records)>::new();
    let mut expected = BTreeMap::<PackageKey, Metadata>::new();
    let mut identities = BTreeMap::new();
    for (lock, refs) in owner_refs {
        let packages = refs
            .iter()
            .map(|package| {
                Ok((
                    package.to_ascii_lowercase(),
                    Package {
                        name: package.clone(),
                        version: versions.get(package).ok_or(BAD)?.clone(),
                    },
                ))
            })
            .collect::<Result<_, &'static str>>()?;
        let model = Project {
            framework: "net10.0".into(),
            lock: lock.clone(),
            packages,
        };
        let rows = original_version(&model, req.files.get(&lock).ok_or(BAD)?, 2)?;
        for (key, (package, row)) in &rows {
            let identity = (package.clone(), row.resolved.clone());
            if identities
                .insert(key.clone(), identity.clone())
                .is_some_and(|prior| prior != identity)
            {
                return Err(BAD);
            }
            let metadata = (row.content_hash.clone(), row.dependencies.clone());
            if expected
                .insert(identity, metadata.clone())
                .is_some_and(|prior| prior != metadata)
            {
                return Err(BAD);
            }
        }
        // A selected package present only transitively is outside this
        // observed direct-owner update scope. Do not silently leave it stale.
        if rows.contains_key(&selected_key) && !model.packages.contains_key(&selected_key) {
            return Err(BAD);
        }
        owners.insert(lock, (model, rows));
    }
    Ok(Reviewed {
        union,
        versions,
        owners,
        expected,
    })
}
fn checked(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    checked_inner(input, name, base).map_err(|_| BAD)
}
fn checked_inner(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    let req = parse_request(input, name, base)?;
    let Reviewed {
        union,
        mut versions,
        owners,
        mut expected,
    } = review_original(&req)?;
    let source = req.files.get(PROPS).ok_or(BAD)?;
    let update = &req.group.updates[0];
    let dep = &update.dep;
    let selected_key = dep.name.to_ascii_lowercase();
    let old_key = (dep.name.clone(), dep.current.clone());
    let new_key = (dep.name.clone(), update.next.clone());
    let (old_hash, selected_edges) = expected.get(&old_key).ok_or(BAD)?.clone();
    if selected_edges.is_empty()
        || expected.contains_key(&new_key)
        || req.trusted.len() != expected.len() + 1
        || req.archives.len() != req.trusted.len()
    {
        return Err(BAD);
    }
    let mut archives = BTreeMap::new();
    for archive in &req.archives {
        if archives
            .insert((archive.package.clone(), archive.version.clone()), archive)
            .is_some()
        {
            return Err(BAD);
        }
    }
    let mut replacement = None;
    for receipt in req.trusted {
        let key = (receipt.package, receipt.version);
        let archive = archives.remove(&key).ok_or(BAD)?;
        if receipt.framework != "net10.0"
            || !valid_hash(&receipt.content_hash)
            || !archive_matches(&archive.nupkg_base64, &receipt.content_hash)
        {
            return Err(BAD);
        }
        if key == new_key {
            if replacement.is_some()
                || receipt.content_hash == old_hash
                || receipt.dependencies != selected_edges
            {
                return Err(BAD);
            }
            replacement = Some(receipt.content_hash);
        } else if expected.remove(&key) != Some((receipt.content_hash, receipt.dependencies)) {
            return Err(BAD);
        }
    }
    if !expected.is_empty() || !archives.is_empty() {
        return Err(BAD);
    }
    let hash = replacement.ok_or(BAD)?;
    versions.insert(dep.name.clone(), update.next.clone());
    let edited = providers::edit(source, update).map_err(|_| BAD)?;
    if central(&edited, &union)? != versions {
        return Err(BAD);
    }
    let mut changes = Files::from([(PROPS.to_owned(), edited)]);
    for (lock, (mut model, mut rows)) in owners {
        if let Some(package) = model.packages.get_mut(&selected_key) {
            if package.name != dep.name {
                return Err(BAD);
            }
            package.version = update.next.clone();
            let (_, row) = rows.get_mut(&selected_key).ok_or(BAD)?;
            if row.kind != Kind::Direct {
                return Err(BAD);
            }
            row.requested = Some(format!("[{}, )", update.next));
            row.resolved = update.next.clone();
            row.content_hash = hash.clone();
            validate(&model, &rows)?;
            changes.insert(lock, render_version(&model.framework, &rows, 2)?);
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
        crate::git::create_nuget_cpm_package_graph_branch(base, &proposal)
            .map_err(|_| "NuGet central package graph branch publication failed")?,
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
    crate::git::check_nuget_cpm_package_graph_stage(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package graph reviewed local stage check failed")?;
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
    crate::git::restore_nuget_cpm_package_graph(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package graph restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/package-graph-sdk-10.0.405.reference.json"
    );

    fn fixture() -> serde_json::Value {
        serde_json::from_str(FIXTURE).unwrap()
    }

    fn model(files: &Files, lock: &str) -> Project {
        let owners = super::super::roster::owner_paths(files).unwrap();
        let mut all = BTreeSet::new();
        let mut refs = BTreeSet::new();
        for (path, l) in owners {
            let (_, members) = project(&files[&path]).unwrap();
            all.extend(members.iter().cloned());
            if l == lock {
                refs = members;
            }
        }
        let versions = central(&files[PROPS], &all).unwrap();
        Project {
            framework: "net10.0".into(),
            lock: lock.into(),
            packages: refs
                .into_iter()
                .map(|name| {
                    (
                        name.to_ascii_lowercase(),
                        Package {
                            version: versions[&name].clone(),
                            name,
                        },
                    )
                })
                .collect(),
        }
    }

    fn old() -> Files {
        serde_json::from_value(fixture()["before"].clone()).unwrap()
    }

    #[test]
    fn actual_cpm_package_graph_roundtrips_old_and_new_all_owners() {
        let fixture = fixture();
        for phase in ["before", "after"] {
            let files: Files = serde_json::from_value(fixture[phase].clone()).unwrap();
            for lock in super::super::roster::owner_paths(&files).unwrap().values() {
                let model = model(&files, lock);
                let rows = original_version(&model, &files[lock], 2).unwrap();
                assert_eq!(
                    render_version(&model.framework, &rows, 2).unwrap(),
                    files[lock]
                );
                assert!(original_version(&model, &files[lock], 1).is_err());
            }
        }
    }

    #[test]
    fn actual_cpm_package_graph_rejects_wrong_direct_role() {
        let files = old();
        let lock = "src/worker/packages.lock.json";
        let model = model(&files, lock);
        assert!(
            original_version(
                &model,
                &files[lock].replace("Transitive", "CentralTransitive"),
                2
            )
            .is_err()
        );
    }

    #[test]
    fn actual_cpm_package_graph_rejects_incompatible_dependency_constraint() {
        let files = old();
        let lock = "src/worker/packages.lock.json";
        let model = model(&files, lock);
        assert!(original_version(&model, &files[lock].replace("[2.0.0]", "[4.0.0]"), 2).is_err());
    }

    #[test]
    fn actual_cpm_package_graph_rejects_cycle_or_missing_reachable_record() {
        let files = old();
        let lock = "src/worker/packages.lock.json";
        let model = model(&files, lock);
        let mut rows = original_version(&model, &files[lock], 2).unwrap();
        rows.get_mut("demo.middle")
            .unwrap()
            .1
            .dependencies
            .insert("Demo.Top".into(), "1.0.0".into());
        assert!(validate(&model, &rows).is_err());
        let mut rows = original_version(&model, &files[lock], 2).unwrap();
        rows.remove("demo.deep");
        assert!(validate(&model, &rows).is_err());
    }

    #[test]
    fn actual_cpm_package_graph_rejects_unreachable_retained_record() {
        let files = old();
        let lock = "src/worker/packages.lock.json";
        let model = model(&files, lock);
        let mut rows = original_version(&model, &files[lock], 2).unwrap();
        rows.get_mut("demo.top").unwrap().1.dependencies.clear();
        assert!(validate(&model, &rows).is_err());
    }
}
