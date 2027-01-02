//! Separate finite two-indirect-chain ordinary Go MVS transaction.
use super::{
    Catalog, Files, Input, ModuleKey, Project, Sums, catalog, inspect, module, project_file,
    providers, stable, sum_file, unique_json,
};
use semver::Version;
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "invalid or unsupported Go multilevel MVS checksum transaction";
pub(super) struct Root {
    pub(super) direct: Project,
    pub(super) indirect: BTreeMap<String, String>,
}
impl Root {
    pub(super) fn parse(source: &str) -> Result<Self, &'static str> {
        let (prefix, tail) = source.rsplit_once("\nrequire (\n").ok_or(BAD)?;
        let direct = Project::parse(prefix)?;
        if direct.pins.len() < 2 {
            return Err(BAD);
        }
        let tail = tail.strip_suffix(")\n").ok_or(BAD)?;
        let mut indirect = BTreeMap::new();
        for line in tail.lines() {
            let raw = line
                .strip_prefix('\t')
                .and_then(|v| v.strip_suffix(" // indirect"))
                .ok_or(BAD)?;
            let (path, version) = raw.split_once(' ').ok_or(BAD)?;
            if !module(path)
                || path == direct.module
                || direct.pins.contains_key(path)
                || indirect
                    .insert(path.to_owned(), version.to_owned())
                    .is_some()
            {
                return Err(BAD);
            }
            stable(path, version)?;
        }
        if indirect.len() != 2 {
            return Err(BAD);
        }
        let root = Self { direct, indirect };
        if root.render() != source {
            return Err(BAD);
        }
        Ok(root)
    }
    pub(super) fn render(&self) -> String {
        let mut text = self.direct.render();
        text.push_str("\nrequire (\n");
        for (module, version) in &self.indirect {
            text.push_str(&format!("\t{module} {version} // indirect\n"));
        }
        text.push_str(")\n");
        text
    }
}
struct Selection {
    versions: BTreeMap<String, String>,
    selected: BTreeSet<ModuleKey>,
    minima: BTreeSet<ModuleKey>,
}
fn selection(root: &Root, catalog: &Catalog) -> Result<Selection, &'static str> {
    let mut selected = BTreeSet::new();
    let mut first_minima = BTreeSet::new();
    let mut first: Option<String> = None;
    let mut first_max: Option<(Version, String)> = None;
    for (name, version) in &root.direct.pins {
        let key = (name.clone(), version.clone());
        let receipt = catalog.get(&key).ok_or(BAD)?;
        selected.insert(key);
        for (dep, minimum) in &receipt.dependencies {
            if !root.indirect.contains_key(dep) || first.as_ref().is_some_and(|path| path != dep) {
                return Err(BAD);
            }
            first = Some(dep.clone());
            let key = (dep.clone(), minimum.clone());
            if !catalog.contains_key(&key) {
                return Err(BAD);
            }
            first_minima.insert(key);
            let precedence = stable(dep, minimum)?;
            if first_max.as_ref().is_none_or(|(v, _)| precedence > *v) {
                first_max = Some((precedence, minimum.clone()));
            }
        }
    }
    let first = first.ok_or(BAD)?;
    let (_, first_version) = first_max.ok_or(BAD)?;
    let first_key = (first.clone(), first_version.clone());
    let first_receipt = catalog.get(&first_key).ok_or(BAD)?;
    let (second, second_version) = first_receipt.dependencies.first_key_value().ok_or(BAD)?;
    if first_receipt.dependencies.len() != 1
        || second == &first
        || !root.indirect.contains_key(second)
    {
        return Err(BAD);
    }
    let second_max = stable(second, second_version)?;
    let mut minima = first_minima.clone();
    for key in first_minima {
        let receipt = catalog.get(&key).ok_or(BAD)?;
        let lower = receipt.dependencies.get(second).ok_or(BAD)?;
        // Lower first-level versions may remain in the graph under Go
        // pruning. If any could select a higher second version than the
        // observed selected-first bound, this separate simple chain holds.
        if receipt.dependencies.len() != 1 || stable(second, lower)? > second_max {
            return Err(BAD);
        }
        let leaf_key = (second.clone(), lower.clone());
        if !catalog.get(&leaf_key).ok_or(BAD)?.dependencies.is_empty() {
            return Err(BAD);
        }
        minima.insert(leaf_key);
    }
    let second_key = (second.clone(), second_version.clone());
    selected.insert(first_key);
    selected.insert(second_key);
    let versions = BTreeMap::from([
        (first, first_version),
        (second.clone(), second_version.clone()),
    ]);
    Ok(Selection {
        versions,
        selected,
        minima,
    })
}
pub(crate) struct Proposal {
    manifest: String,
    lock: String,
    originals: Files,
    changes: Files,
}
impl Proposal {
    pub(crate) fn manifest(&self) -> &str {
        &self.manifest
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
    if req.revision != base
        || req.group.name != name
        || req.files.len() != 2
        || req.group.updates.len() != 1
    {
        return Err(BAD);
    }
    let (file, manifest) = req
        .files
        .iter()
        .find(|(path, _)| project_file(path))
        .ok_or(BAD)?;
    let lock_file = sum_file(file)?;
    let old_sum = req.files.get(&lock_file).ok_or(BAD)?;
    let mut root = Root::parse(manifest)?;
    let mut sums = Sums::parse(manifest, old_sum)?;
    let catalog = catalog(req.trusted, &root.direct.language)?;
    let old = selection(&root, &catalog)?;
    if old.versions != root.indirect {
        return Err(BAD);
    }
    for key in &old.selected {
        let r = catalog.get(key).ok_or(BAD)?;
        if sums.get(&key.0, &key.1, false)? != Some(r.zip_sum.as_str())
            || sums.get(&key.0, &key.1, true)? != Some(r.mod_sum.as_str())
        {
            return Err(BAD);
        }
    }
    let update = &req.group.updates[0];
    let dep = &update.dep;
    if dep.file != *file || dep.manager != "gomod" || dep.datasource != "go" {
        return Err(BAD);
    }
    let current = root.direct.pins.get_mut(&dep.name).ok_or(BAD)?;
    let old_pin = stable(&dep.name, current)?;
    let new_pin = stable(&dep.name, &update.next)?;
    if current.as_str() != dep.current.as_str()
        || new_pin <= old_pin
        || (new_pin.major != old_pin.major && !(new_pin.major == 1 && old_pin.major == 0))
    {
        return Err(BAD);
    }
    let receipt = catalog
        .get(&(dep.name.clone(), update.next.clone()))
        .ok_or(BAD)?;
    if sums.get(&dep.name, current, false)? == Some(receipt.zip_sum.as_str()) {
        return Err(BAD);
    }
    current.clone_from(&update.next);
    let edited = providers::edit(manifest, update).map_err(|_| BAD)?;
    let parsed = Root::parse(&edited)?;
    if parsed.direct != root.direct || parsed.indirect != root.indirect {
        return Err(BAD);
    }
    let new = selection(&root, &catalog)?;
    for (module, version) in &old.versions {
        if stable(module, new.versions.get(module).ok_or(BAD)?)? <= stable(module, version)? {
            return Err(BAD);
        }
    }
    let all: BTreeSet<_> = old.selected.union(&new.selected).cloned().collect();
    if all.len() != catalog.len() || !old.minima.is_subset(&all) || !new.minima.is_subset(&all) {
        return Err(BAD);
    }
    root.indirect = new.versions;
    let edited = root.render();
    for key in &new.selected {
        let receipt = catalog.get(key).ok_or(BAD)?;
        sums.insert(&key.0, &key.1, false, &receipt.zip_sum)?;
        sums.insert(&key.0, &key.1, true, &receipt.mod_sum)?;
    }
    let sum = sums.render()?;
    if !inspect(&edited, &sum).map_err(|_| BAD)?.complete || sum == *old_sum || edited == *manifest
    {
        return Err(BAD);
    }
    let manifest = file.clone();
    Ok(Proposal {
        manifest: manifest.clone(),
        lock: lock_file.clone(),
        originals: req.files,
        changes: Files::from([(manifest, edited), (lock_file, sum)]),
    })
}

pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}

/// The same sealed receipt is necessary but not sufficient for a local
/// branch. The committed layout is checked, and no generic staging or
/// recovery authority is granted.
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Go multilevel MVS branch publication failed";
    let proposal = checked(input, name, base)?;
    let published =
        crate::git::create_go_mvs_multilevel_branch(base, &proposal).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

/// Read-only inspection of a live local candidate against the complete
/// MVS receipt. Even a valid result grants no generic staging authority.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Go multilevel MVS reviewed local stage check failed";
    let proposal = checked(input, name, base)?;
    let files = crate::git::check_go_mvs_multilevel_stage(base, tree, commit, &proposal)
        .map_err(|_| ERROR)?;
    if files != 2 {
        return Err(ERROR);
    }
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,
        "reviewed_only":true,"remote_stage":false}),
    )
}

/// Recheck the original sealed receipt and exact recovered candidate before
/// restoring only its local content-addressed branch. The generic recovery
/// policy and remote stage authority remain unchanged.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Go multilevel MVS restoration failed";
    let proposal = checked(input, name, base)?;
    crate::git::restore_go_mvs_multilevel(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::super::Receipt;
    use super::*;
    const FIXTURE: &str =
        include_str!("../../../../fixtures/go-mvs-multilevel-sdk-1.27.5.reference.json");
    fn fixture() -> serde_json::Value {
        serde_json::from_str(FIXTURE).unwrap()
    }
    fn catalog_fixture(maximum: &Version) -> Catalog {
        let data = fixture();
        let entries = data["receipts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let mut row = row.clone();
                let map = row.as_object_mut().unwrap();
                map.remove("archive_sha256");
                map.remove("archive_size");
                map.insert("source_complete".into(), serde_json::Value::Bool(true));
                serde_json::from_value::<Receipt>(row).unwrap()
            })
            .collect();
        catalog(entries, maximum).unwrap()
    }
    #[test]
    fn actual_multilevel_old_new_versions_and_history_exact() {
        let fixture = fixture();
        let old = Root::parse(fixture["old"]["mod"].as_str().unwrap()).unwrap();
        let new = Root::parse(fixture["new"]["mod"].as_str().unwrap()).unwrap();
        let catalogue = catalog_fixture(&old.direct.language);
        let past = selection(&old, &catalogue).unwrap();
        let target = selection(&new, &catalogue).unwrap();
        assert_eq!(past.versions, old.indirect);
        assert_eq!(target.versions, new.indirect);
        let all: BTreeSet<_> = past.selected.union(&target.selected).cloned().collect();
        assert_eq!(all.len(), catalogue.len());
        assert!(past.minima.is_subset(&all) && target.minima.is_subset(&all));
        let mut sums = Sums::parse(
            fixture["old"]["mod"].as_str().unwrap(),
            fixture["old"]["sums"].as_str().unwrap(),
        )
        .unwrap();
        for key in &target.selected {
            let r = &catalogue[key];
            sums.insert(&key.0, &key.1, false, &r.zip_sum).unwrap();
            sums.insert(&key.0, &key.1, true, &r.mod_sum).unwrap();
        }
        assert_eq!(
            sums.render().unwrap(),
            fixture["new"]["sums"].as_str().unwrap()
        );
    }
    #[test]
    fn actual_multilevel_root_role_and_order_hold() {
        let data = fixture();
        let raw = data["old"]["mod"].as_str().unwrap();
        assert!(Root::parse(&raw.replace(" // indirect", "")).is_err());
        let reordered=raw.replace("\texample.invalid/deep v1.0.0 // indirect\n\texample.invalid/middle v1.0.0 // indirect",
                                  "\texample.invalid/middle v1.0.0 // indirect\n\texample.invalid/deep v1.0.0 // indirect");
        assert!(Root::parse(&reordered).is_err());
    }
    #[test]
    fn actual_multilevel_competing_lower_first_graph_holds() {
        let data = fixture();
        let root = Root::parse(data["new"]["mod"].as_str().unwrap()).unwrap();
        let mut catalogue = catalog_fixture(&root.direct.language);
        catalogue
            .get_mut(&("example.invalid/middle".into(), "v1.0.0".into()))
            .unwrap()
            .dependencies
            .insert("example.invalid/deep".into(), "v1.2.0".into());
        assert!(selection(&root, &catalogue).is_err());
    }
    #[test]
    fn actual_multilevel_unknown_or_missing_lower_leaf_holds() {
        let data = fixture();
        let root = Root::parse(data["new"]["mod"].as_str().unwrap()).unwrap();
        let mut catalogue = catalog_fixture(&root.direct.language);
        catalogue.remove(&("example.invalid/deep".into(), "v1.0.0".into()));
        assert!(selection(&root, &catalogue).is_err());
    }
    #[test]
    fn actual_multilevel_cycle_or_extra_chain_holds() {
        let data = fixture();
        let root = Root::parse(data["new"]["mod"].as_str().unwrap()).unwrap();
        let mut catalogue = catalog_fixture(&root.direct.language);
        catalogue
            .get_mut(&("example.invalid/deep".into(), "v1.1.0".into()))
            .unwrap()
            .dependencies
            .insert("example.invalid/middle".into(), "v1.1.0".into());
        assert!(selection(&root, &catalogue).is_err());
    }
}
