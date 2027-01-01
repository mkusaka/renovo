//! Separate ordinary non-central finite graph topology transaction.
use super::{
    Input, MAX_PROPS, Reviewed, Value, archive_matches, constraint_matches,
    finite::{Catalog, PackageKey, target_rows},
    id, original, project, providers, render, reviewed, stable, unique_json, valid_hash,
};
use crate::lockfile::nuget::Files;
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid NuGet package topology transaction";
pub(crate) struct Proposal {
    project: String,
    lock: String,
    originals: Files,
    changes: Files,
}
impl Proposal {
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopeMode {
    SingleDefault,
    GroupedDefault,
    SingleStatic,
}
fn checked(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    checked_inner(input, name, base, ScopeMode::SingleDefault).map_err(|_| BAD)
}
fn checked_inner(
    input: &[u8],
    name: &str,
    base: &str,
    mode: ScopeMode,
) -> Result<Proposal, &'static str> {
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
    if req.revision != base
        || req.group.name != name
        || if mode == ScopeMode::SingleStatic {
            !(2..=MAX_PROPS + 2).contains(&req.files.len())
        } else {
            req.files.len() != 2
        }
        || if mode == ScopeMode::GroupedDefault {
            !(2..=8).contains(&req.group.updates.len())
        } else {
            req.group.updates.len() != 1
        }
        || req.trusted.len() != req.archives.len()
    {
        return Err(BAD);
    }
    let Reviewed {
        file,
        manifest,
        nearest,
        project: mut model,
        lock,
    } = reviewed(&req.files)?;
    let default_lock = file
        .rsplit_once('/')
        .map_or("packages.lock.json".to_owned(), |(dir, _)| {
            format!("{dir}/packages.lock.json")
        });
    if model.framework != "net10.0"
        || if mode == ScopeMode::SingleStatic {
            model.lock == default_lock
        } else {
            nearest.is_some() || model.lock != default_lock
        }
    {
        return Err(BAD);
    }
    let inherited = nearest.as_ref().map(|(path, settings)| (*path, settings));
    let old = original(&model, lock)?;
    let expected: Catalog = old
        .values()
        .map(|(name, row)| {
            (
                (name.clone(), row.resolved.clone()),
                (row.content_hash.clone(), row.dependencies.clone()),
            )
        })
        .collect();
    let mut selected_names = BTreeSet::new();
    for update in &req.group.updates {
        let dep = &update.dep;
        let key = dep.name.to_ascii_lowercase();
        if dep.file != *file
            || dep.manager != "nuget"
            || dep.datasource != "nuget"
            || stable(&update.next)? <= stable(&dep.current)?
            || !selected_names.insert(key.clone())
        {
            return Err(BAD);
        }
        let selected = model.packages.get(&key).ok_or(BAD)?;
        if selected.name != dep.name
            || selected.version != dep.current
            || !expected.contains_key(&(dep.name.clone(), dep.current.clone()))
            || expected.contains_key(&(dep.name.clone(), update.next.clone()))
        {
            return Err(BAD);
        }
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
        if receipt.file != *file
            || !id(&key.0)
            || stable(&key.1).is_err()
            || names
                .insert(key.0.to_ascii_lowercase(), key.0.clone())
                .is_some_and(|v| v != key.0)
            || receipt.framework != model.framework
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
            constraint_matches(range, &key.1)?;
        }
        if catalog
            .insert(key, (receipt.content_hash, receipt.dependencies))
            .is_some()
        {
            return Err(BAD);
        }
    }
    if !archives.is_empty()
        || expected
            .iter()
            .any(|(key, value)| catalog.get(key) != Some(value))
    {
        return Err(BAD);
    }
    let mut changed_graph = false;
    let mut edited = manifest.clone();
    for update in &req.group.updates {
        let dep = &update.dep;
        let previous = expected
            .get(&(dep.name.clone(), dep.current.clone()))
            .ok_or(BAD)?;
        let next = catalog
            .get(&(dep.name.clone(), update.next.clone()))
            .ok_or(BAD)?;
        if previous.0 == next.0 {
            return Err(BAD);
        }
        changed_graph |= previous.1 != next.1;
        model
            .packages
            .get_mut(&dep.name.to_ascii_lowercase())
            .ok_or(BAD)?
            .version = update.next.clone();
        edited = providers::edit(&edited, update).map_err(|_| BAD)?;
    }
    if !changed_graph {
        return Err(BAD);
    }
    if project(&edited, file, inherited)? != model {
        return Err(BAD);
    }
    let mut used: BTreeSet<PackageKey> = expected.keys().cloned().collect();
    let target = target_rows(&model, &catalog, &mut used)?;
    if used.len() != catalog.len() {
        return Err(BAD);
    }
    let project = file.clone();
    let lock = model.lock.clone();
    let changes = Files::from([
        (project.clone(), edited),
        (lock.clone(), render(&model.framework, &target)?),
    ]);
    if changes
        .iter()
        .any(|(path, new)| req.files.get(path) == Some(new))
    {
        return Err(BAD);
    }
    Ok(Proposal {
        project,
        lock,
        originals: req.files,
        changes,
    })
}
pub fn verify(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    let proposal = checked(input, name, base)?;
    let result = crate::git::create_nuget_package_topology_branch(base, &proposal)
        .map_err(|_| "NuGet package topology branch publication failed")?;
    serde_json::to_value(result).map_err(|_| BAD)
}
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = checked(input, name, base)?;
    let files = crate::git::check_nuget_package_topology_stage(base, tree, commit, &proposal)
        .map_err(|_| "NuGet package topology reviewed local stage check failed")?;
    if files != 2 {
        return Err(BAD);
    }
    Ok(
        serde_json::json!({"files":2,"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false}),
    )
}
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = checked(input, name, base)?;
    crate::git::restore_nuget_package_topology(base, tree, commit, &proposal)
        .map_err(|_| "NuGet package topology restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

const GROUP_BAD: &str = "invalid NuGet grouped package topology transaction";
pub(crate) struct GroupedProposal(Proposal);
impl GroupedProposal {
    pub(crate) fn project(&self) -> &str {
        self.0.project()
    }
    pub(crate) fn lock(&self) -> &str {
        self.0.lock()
    }
    pub(crate) fn originals(&self) -> &Files {
        self.0.originals()
    }
    pub(crate) fn changes(&self) -> &Files {
        self.0.changes()
    }
}
fn checked_group(input: &[u8], name: &str, base: &str) -> Result<GroupedProposal, &'static str> {
    checked_inner(input, name, base, ScopeMode::GroupedDefault)
        .map(GroupedProposal)
        .map_err(|_| GROUP_BAD)
}
pub fn group_verify(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    serde_json::to_value(checked_group(input, name, base)?.0.changes).map_err(|_| GROUP_BAD)
}
pub fn group_branch(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    let proposal = checked_group(input, name, base)?;
    let result = crate::git::create_nuget_grouped_package_topology_branch(base, &proposal)
        .map_err(|_| "NuGet grouped package topology branch publication failed")?;
    serde_json::to_value(result).map_err(|_| GROUP_BAD)
}
pub fn group_stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = checked_group(input, name, base)?;
    let files =
        crate::git::check_nuget_grouped_package_topology_stage(base, tree, commit, &proposal)
            .map_err(|_| "NuGet grouped package topology reviewed local stage check failed")?;
    if files != 2 {
        return Err(GROUP_BAD);
    }
    Ok(
        serde_json::json!({"files":2,"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false}),
    )
}
pub fn group_restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = checked_group(input, name, base)?;
    crate::git::restore_nuget_grouped_package_topology(base, tree, commit, &proposal)
        .map_err(|_| "NuGet grouped package topology restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

const STATIC_BAD: &str = "invalid NuGet static lock package topology transaction";
pub(crate) struct StaticProposal(Proposal);
impl StaticProposal {
    pub(crate) fn project(&self) -> &str {
        self.0.project()
    }
    pub(crate) fn lock(&self) -> &str {
        self.0.lock()
    }
    pub(crate) fn originals(&self) -> &Files {
        self.0.originals()
    }
    pub(crate) fn changes(&self) -> &Files {
        self.0.changes()
    }
}
fn checked_static(input: &[u8], name: &str, base: &str) -> Result<StaticProposal, &'static str> {
    checked_inner(input, name, base, ScopeMode::SingleStatic)
        .map(StaticProposal)
        .map_err(|_| STATIC_BAD)
}
pub fn static_verify(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    serde_json::to_value(checked_static(input, name, base)?.0.changes).map_err(|_| STATIC_BAD)
}
pub fn static_branch(input: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    let proposal = checked_static(input, name, base)?;
    let result = crate::git::create_nuget_static_package_topology_branch(base, &proposal)
        .map_err(|_| "NuGet static lock package topology branch publication failed")?;
    serde_json::to_value(result).map_err(|_| STATIC_BAD)
}
pub fn static_stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = checked_static(input, name, base)?;
    let files =
        crate::git::check_nuget_static_package_topology_stage(base, tree, commit, &proposal)
            .map_err(|_| "NuGet static lock package topology reviewed local stage check failed")?;
    if files != 2 {
        return Err(STATIC_BAD);
    }
    Ok(
        serde_json::json!({"files":2,"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false}),
    )
}
pub fn static_restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = checked_static(input, name, base)?;
    crate::git::restore_nuget_static_package_topology(base, tree, commit, &proposal)
        .map_err(|_| "NuGet static lock package topology restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lockfile::nuget::Project;
    const FIXTURE: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/non-cpm-package-topology-sdk-10.0.405.reference.json"
    );
    fn fixture() -> Value {
        serde_json::from_str(FIXTURE).unwrap()
    }
    fn source() -> Files {
        serde_json::from_value(fixture()["before"].clone()).unwrap()
    }
    fn model() -> Project {
        let files = source();
        let mut model = reviewed(&files).unwrap().project;
        model.packages.get_mut("demo.top").unwrap().version = "1.1.0".into();
        model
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
    fn ordinary_schema1_topology_matches_actual_source_and_target() {
        let files = source();
        let old = reviewed(&files).unwrap();
        let rows = original(&old.project, old.lock).unwrap();
        assert_eq!(
            render(&old.project.framework, &rows).unwrap(),
            old.lock.as_str()
        );
        let model = model();
        let mut used = BTreeSet::new();
        let target = target_rows(&model, &catalog(), &mut used).unwrap();
        assert_eq!(
            render(&model.framework, &target).unwrap(),
            fixture()["after"]["packages.lock.json"].as_str().unwrap()
        );
        assert!(used.contains(&("Demo.Alternate".into(), "4.0.0".into())));
        assert!(!used.contains(&("Demo.Deep".into(), "3.0.0".into())));
    }
    #[test]
    fn ordinary_schema1_topology_ambiguity_holds() {
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Top".into(), "1.1.0".into()))
            .unwrap()
            .1
            .insert("Demo.Middle".into(), "[2.0.0, )".into());
        assert!(target_rows(&model(), &catalog, &mut BTreeSet::new()).is_err());
    }
    #[test]
    fn ordinary_schema1_topology_missing_candidate_holds() {
        let mut catalog = catalog();
        catalog.remove(&("Demo.Alternate".into(), "4.0.0".into()));
        assert!(target_rows(&model(), &catalog, &mut BTreeSet::new()).is_err());
    }
    #[test]
    fn ordinary_schema1_topology_cycle_holds() {
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Alternate".into(), "4.0.0".into()))
            .unwrap()
            .1
            .insert("Demo.Top".into(), "[1.1.0]".into());
        assert!(target_rows(&model(), &catalog, &mut BTreeSet::new()).is_err());
    }
}

#[cfg(test)]
mod grouped_tests {
    use super::*;
    const GROUP: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/non-cpm-grouped-package-topology-sdk-10.0.405.reference.json"
    );
    fn fixture() -> serde_json::Value {
        serde_json::from_str(GROUP).unwrap()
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
    fn actual_grouped_schema1_old_target_and_tuple_union_exact() {
        let fixture = fixture();
        let catalog = catalog();
        let mut used = BTreeSet::new();
        for side in ["before", "after"] {
            let source: Files = serde_json::from_value(fixture[side].clone()).unwrap();
            let reviewed = reviewed(&source).unwrap();
            let rows = target_rows(&reviewed.project, &catalog, &mut used).unwrap();
            assert_eq!(
                render(&reviewed.project.framework, &rows).unwrap(),
                reviewed.lock.as_str()
            );
        }
        assert_eq!(used.len(), catalog.len());
    }
    #[test]
    fn actual_grouped_schema1_both_direct_versions_match() {
        let source: Files = serde_json::from_value(fixture()["after"].clone()).unwrap();
        let reviewed = reviewed(&source).unwrap();
        let rows = target_rows(&reviewed.project, &catalog(), &mut BTreeSet::new()).unwrap();
        assert_eq!(rows["aa"].1.resolved, "2.1.0");
        assert_eq!(rows["demo.top"].1.resolved, "1.1.0");
        assert!(rows.contains_key("demo.alternate") && !rows.contains_key("demo.deep"));
    }
    #[test]
    fn actual_grouped_schema1_ambiguous_graph_holds() {
        let source: Files = serde_json::from_value(fixture()["after"].clone()).unwrap();
        let reviewed = reviewed(&source).unwrap();
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Top".into(), "1.1.0".into()))
            .unwrap()
            .1
            .insert("Demo.Middle".into(), "[2.0.0, )".into());
        assert!(target_rows(&reviewed.project, &catalog, &mut BTreeSet::new()).is_err());
    }
    #[test]
    fn actual_grouped_schema1_incompatible_direct_dependency_holds() {
        let source: Files = serde_json::from_value(fixture()["after"].clone()).unwrap();
        let reviewed = reviewed(&source).unwrap();
        let mut catalog = catalog();
        catalog
            .get_mut(&("Demo.Top".into(), "1.1.0".into()))
            .unwrap()
            .1
            .insert("aa".into(), "[2.0.0]".into());
        assert!(target_rows(&reviewed.project, &catalog, &mut BTreeSet::new()).is_err());
    }
}

#[cfg(test)]
mod static_tests {
    use super::*;
    const FIXTURE: &str = include_str!(
        "../../../../fixtures/nuget-cpm-source/non-cpm-inherited-custom-topology-sdk-10.0.405.reference.json"
    );
    fn fixture() -> serde_json::Value {
        serde_json::from_str(FIXTURE).unwrap()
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
    fn files(case: &str, phase: &str) -> Files {
        serde_json::from_value(fixture()["cases"][case][phase].clone()).unwrap()
    }
    #[test]
    fn actual_custom_and_inherited_paths_old_target_exact() {
        let fixture = fixture();
        let catalog = catalog();
        for name in ["explicit-custom", "inherited-nearest"] {
            let mut used = BTreeSet::new();
            for phase in ["before", "after"] {
                let source = files(name, phase);
                let reviewed = reviewed(&source).unwrap();
                assert_eq!(
                    reviewed.project.lock,
                    fixture["cases"][name]["lock_path"].as_str().unwrap()
                );
                let rows = target_rows(&reviewed.project, &catalog, &mut used).unwrap();
                assert_eq!(
                    render(&reviewed.project.framework, &rows).unwrap(),
                    reviewed.lock.as_str()
                );
            }
            assert_eq!(used.len(), catalog.len());
        }
    }
    #[test]
    fn actual_inherited_props_exact_nearest_bound() {
        let source = files("inherited-nearest", "before");
        let model = reviewed(&source).unwrap();
        assert!(model.nearest.is_some());
        let mut without = source.clone();
        without.remove("Directory.Build.props");
        assert!(reviewed(&without).is_err());
    }
    #[test]
    fn actual_custom_explicit_unknown_property_holds() {
        let mut source = files("explicit-custom", "before");
        let manifest = source["App.csproj"].replace("locks/App.lock.json", "$(UnknownPath)");
        source.insert("App.csproj".into(), manifest);
        assert!(reviewed(&source).is_err());
    }
    #[test]
    fn actual_inherited_unreviewed_import_holds() {
        let mut source = files("inherited-nearest", "before");
        source.insert(
            "Directory.Build.props".into(),
            "<Project><Import Project=\"unknown.props\"/></Project>".into(),
        );
        assert!(reviewed(&source).is_err());
    }
}
