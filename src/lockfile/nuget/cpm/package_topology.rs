//! Exact finite attested package topology transition. No registry resolver.
use super::super::{
    Project,
    graph::{Kind, Records, Row, constraint_matches, render_version, validate},
};
use super::package_graph::{Metadata, PackageKey, Reviewed, parse_request, review_original};
use super::{Files, PROPS, archive_matches, central, id, stable, valid_hash};
use crate::providers;
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid NuGet central package topology transaction";
type Catalog = BTreeMap<PackageKey, Metadata>;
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

fn resolve_edge(
    model: &Project,
    catalog: &Catalog,
    name: &str,
    range: &str,
) -> Result<PackageKey, &'static str> {
    if let Some(direct) = model.packages.get(&name.to_ascii_lowercase()) {
        if direct.name != name || !constraint_matches(range, &direct.version)? {
            return Err(BAD);
        }
        return Ok((direct.name.clone(), direct.version.clone()));
    }
    let mut result = None;
    for key in catalog.keys().filter(|key| key.0 == name) {
        if constraint_matches(range, &key.1)? && result.replace(key.clone()).is_some() {
            return Err(BAD);
        }
    }
    result.ok_or(BAD)
}
fn target_rows(
    model: &Project,
    catalog: &Catalog,
    used: &mut BTreeSet<PackageKey>,
) -> Result<Records, &'static str> {
    let mut rows = Records::new();
    let mut pending: Vec<_> = model
        .packages
        .values()
        .map(|p| (p.name.clone(), p.version.clone()))
        .collect();
    while let Some(key) = pending.pop() {
        let folded = key.0.to_ascii_lowercase();
        if let Some((name, row)) = rows.get(&folded) {
            if name != &key.0 || row.resolved != key.1 {
                return Err(BAD);
            }
            continue;
        }
        let (hash, edges) = catalog.get(&key).ok_or(BAD)?;
        for (name, range) in edges {
            pending.push(resolve_edge(model, catalog, name, range)?);
        }
        let direct = model.packages.contains_key(&folded);
        let row = Row {
            kind: if direct {
                Kind::Direct
            } else {
                Kind::Transitive
            },
            requested: direct.then(|| format!("[{}, )", key.1)),
            resolved: key.1.clone(),
            content_hash: hash.clone(),
            dependencies: edges.clone(),
        };
        rows.insert(folded, (key.0.clone(), row));
        used.insert(key);
    }
    validate(model, &rows)?;
    Ok(rows)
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
        expected,
    } = review_original(&req)?;
    let update = &req.group.updates[0];
    let dep = &update.dep;
    let source = req.files.get(PROPS).ok_or(BAD)?;
    let selected_key = dep.name.to_ascii_lowercase();
    let old_key = (dep.name.clone(), dep.current.clone());
    let new_key = (dep.name.clone(), update.next.clone());
    let selected_old = expected.get(&old_key).ok_or(BAD)?;
    if expected.contains_key(&new_key) || req.archives.len() != req.trusted.len() {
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
    let mut catalog = Catalog::new();
    let mut names = BTreeMap::new();
    let mut edges_left = 4096usize;
    for receipt in req.trusted {
        let key = (receipt.package, receipt.version);
        let archive = archives.remove(&key).ok_or(BAD)?;
        if !id(&key.0)
            || stable(&key.1).is_err()
            || names
                .insert(key.0.to_ascii_lowercase(), key.0.clone())
                .is_some_and(|v| v != key.0)
            || receipt.framework != "net10.0"
            || !valid_hash(&receipt.content_hash)
            || !archive_matches(&archive.nupkg_base64, &receipt.content_hash)
        {
            return Err(BAD);
        }
        edges_left = edges_left
            .checked_sub(receipt.dependencies.len())
            .ok_or(BAD)?;
        let mut seen = BTreeSet::new();
        for (name, range) in &receipt.dependencies {
            if !id(name) || !seen.insert(name.to_ascii_lowercase()) {
                return Err(BAD);
            }
            // Parse constraints even if later unused; no invalid receipt metadata.
            constraint_matches(range, &key.1)?;
        }
        if catalog
            .insert(key, (receipt.content_hash, receipt.dependencies))
            .is_some()
        {
            return Err(BAD);
        }
    }
    if !archives.is_empty() || expected.iter().any(|(k, v)| catalog.get(k) != Some(v)) {
        return Err(BAD);
    }
    let selected_new = catalog.get(&new_key).ok_or(BAD)?;
    if selected_new.0 == selected_old.0 || selected_new.1 == selected_old.1 {
        return Err(BAD);
    }
    let mut used: BTreeSet<_> = expected.keys().cloned().collect();
    versions.insert(dep.name.clone(), update.next.clone());
    let edited = providers::edit(source, update).map_err(|_| BAD)?;
    if central(&edited, &union)? != versions {
        return Err(BAD);
    }
    let mut changes = Files::from([(PROPS.to_owned(), edited)]);
    let mut target_identities = BTreeMap::new();
    for (lock, (mut model, old_rows)) in owners {
        let rows = if let Some(package) = model.packages.get_mut(&selected_key) {
            if package.name != dep.name {
                return Err(BAD);
            }
            package.version = update.next.clone();
            let rows = target_rows(&model, &catalog, &mut used)?;
            changes.insert(lock.clone(), render_version(&model.framework, &rows, 2)?);
            rows
        } else {
            old_rows
        };
        // Source witness is a single compatible package identity across owners
        // at each snapshot. Broader mixed-version owner semantics remain held.
        for (folded, (name, row)) in rows {
            let identity = (name, row.resolved);
            if target_identities
                .insert(folded, identity.clone())
                .is_some_and(|v| v != identity)
            {
                return Err(BAD);
            }
        }
    }
    if used.len() != catalog.len()
        || !(2..=9).contains(&changes.len())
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
        crate::git::create_nuget_cpm_package_topology_branch(base, &proposal)
            .map_err(|_| "NuGet central package topology branch publication failed")?,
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
    crate::git::check_nuget_cpm_package_topology_stage(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package topology reviewed local stage check failed")?;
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
    crate::git::restore_nuget_cpm_package_topology(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package topology restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lockfile::nuget::Package;
    const FIXTURE: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/package-topology-sdk-10.0.405.reference.json"
    );
    fn catalog() -> Catalog {
        let fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        fixture["archives"]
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
    fn model() -> Project {
        Project {
            framework: "net10.0".into(),
            lock: "src/app/packages.lock.json".into(),
            packages: BTreeMap::from([
                (
                    "demo.top".into(),
                    Package {
                        name: "Demo.Top".into(),
                        version: "1.1.0".into(),
                    },
                ),
                (
                    "aa".into(),
                    Package {
                        name: "aa".into(),
                        version: "2.0.0".into(),
                    },
                ),
            ]),
        }
    }
    #[test]
    fn actual_cpm_topology_finite_graph_matches_sdk_target() {
        let fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let mut used = BTreeSet::new();
        let model = model();
        let rows = target_rows(&model, &catalog(), &mut used).unwrap();
        assert_eq!(
            render_version(&model.framework, &rows, 2).unwrap(),
            fixture["after"][&model.lock].as_str().unwrap()
        );
        assert!(used.contains(&("Demo.Alternate".into(), "4.0.0".into())));
        assert!(!used.contains(&("Demo.Deep".into(), "3.0.0".into())));
    }
    #[test]
    fn actual_cpm_topology_rejects_ambiguous_candidate() {
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Top".into(), "1.1.0".into()))
            .unwrap()
            .1
            .insert("Demo.Middle".into(), "[2.0.0, )".into());
        assert!(target_rows(&model(), &catalog, &mut BTreeSet::new()).is_err());
    }
    #[test]
    fn actual_cpm_topology_rejects_unknown_candidate() {
        let mut catalog = catalog();
        catalog.remove(&("Demo.Alternate".into(), "4.0.0".into()));
        assert!(target_rows(&model(), &catalog, &mut BTreeSet::new()).is_err());
    }
    #[test]
    fn actual_cpm_topology_rejects_incompatible_direct_candidate() {
        let catalog = catalog();
        let mut model = model();
        model.packages.insert(
            "demo.middle".into(),
            Package {
                name: "Demo.Middle".into(),
                version: "2.0.0".into(),
            },
        );
        assert!(target_rows(&model, &catalog, &mut BTreeSet::new()).is_err());
    }
    #[test]
    fn actual_cpm_topology_cycle_cannot_create_candidate() {
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Alternate".into(), "4.0.0".into()))
            .unwrap()
            .1
            .insert("Demo.Top".into(), "[1.1.0]".into());
        assert!(target_rows(&model(), &catalog, &mut BTreeSet::new()).is_err());
    }
}
