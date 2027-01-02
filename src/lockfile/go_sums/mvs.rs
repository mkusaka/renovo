//! Bounded ordinary direct-root MVS propagation through one explicit indirect leaf.
use super::leaf::{
    Inventory, Project, Sums, language, project_file, review_inventory, stable, sum_file,
};
pub mod fanout;
pub mod grouped;
pub mod multilevel;

use super::{inspect, module};
use crate::{
    Group,
    lockfile::review::{files, group, objects},
    providers, unique_json,
};
use semver::Version;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "invalid or unsupported Go MVS checksum transaction";
type Files = BTreeMap<String, String>;
type ModuleKey = (String, String);
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    module: String,
    version: String,
    zip_sum: String,
    mod_sum: String,
    #[serde(deserialize_with = "unique_json::unique_map")]
    dependencies: BTreeMap<String, String>,
    // Complete module source/import/platform scope is attested by supervisor.
    // Go module metadata and hash1 content are independently checked here.
    source_complete: bool,
    #[serde(deserialize_with = "unique_json::unique_map")]
    files_base64: Files,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "group")]
    group: Group,
    #[serde(deserialize_with = "files::<2,_>")]
    files: Files,
    #[serde(deserialize_with = "objects")]
    trusted: Vec<Receipt>,
}
struct Root {
    direct: Project,
    indirect: String,
    indirect_version: String,
}
impl Root {
    fn parse(source: &str) -> Result<Self, &'static str> {
        let (prefix, suffix) = source.rsplit_once("\nrequire ").ok_or(BAD)?;
        let direct = Project::parse(prefix)?;
        if direct.pins.len() < 2 {
            return Err(BAD);
        }
        let tail = suffix.strip_suffix(" // indirect\n").ok_or(BAD)?;
        let (path, version) = tail.split_once(' ').ok_or(BAD)?;
        if !module(path) || path == direct.module || direct.pins.contains_key(path) {
            return Err(BAD);
        }
        stable(path, version)?;
        let root = Self {
            direct,
            indirect: path.into(),
            indirect_version: version.into(),
        };
        if root.render() != source {
            return Err(BAD);
        }
        Ok(root)
    }
    fn render(&self) -> String {
        format!(
            "{}\nrequire {} {} // indirect\n",
            self.direct.render(),
            self.indirect,
            self.indirect_version
        )
    }
}
// Exact inert module descriptor grammar: normal language floor and either
// no requires or one exact stable direct requirement. No replaces/excludes.
fn metadata(
    source: &[u8],
    name: &str,
    maximum: &Version,
) -> Result<BTreeMap<String, String>, &'static str> {
    let source = std::str::from_utf8(source).map_err(|_| BAD)?;
    let prefix = format!("module {name}\n\ngo ");
    let (floor, rest) = source
        .strip_prefix(&prefix)
        .ok_or(BAD)?
        .split_once('\n')
        .ok_or(BAD)?;
    let (version, parts) = language(floor)?;
    if parts != 3 || &version > maximum {
        return Err(BAD);
    }
    if rest.is_empty() {
        return Ok(BTreeMap::new());
    }
    let raw = rest
        .strip_prefix("\nrequire ")
        .and_then(|v| v.strip_suffix('\n'))
        .ok_or(BAD)?;
    let (path, pin) = raw.split_once(' ').ok_or(BAD)?;
    if !module(path) || path == name {
        return Err(BAD);
    }
    stable(path, pin)?;
    Ok(BTreeMap::from([(path.to_owned(), pin.to_owned())]))
}
type Catalog = BTreeMap<ModuleKey, Receipt>;
fn catalog(entries: Vec<Receipt>, maximum: &Version) -> Result<Catalog, &'static str> {
    let mut result = Catalog::new();
    let mut budget = 12 * 1024 * 1024usize;
    let mut names = BTreeMap::new();
    for receipt in entries {
        if !receipt.source_complete
            || names
                .insert(receipt.module.to_ascii_lowercase(), receipt.module.clone())
                .is_some_and(|name| name != receipt.module)
        {
            return Err(BAD);
        }
        let raw = review_inventory(
            Inventory {
                module: &receipt.module,
                version: &receipt.version,
                zip_sum: &receipt.zip_sum,
                mod_sum: &receipt.mod_sum,
                files: &receipt.files_base64,
            },
            &mut budget,
        )?;
        if metadata(&raw, &receipt.module, maximum)? != receipt.dependencies {
            return Err(BAD);
        }
        let key = (receipt.module.clone(), receipt.version.clone());
        if result.insert(key, receipt).is_some() {
            return Err(BAD);
        }
    }
    Ok(result)
}
// Finite measured case: the root direct modules have a common single
// indirect leaf. Select the maximal exact declared minimum amongst direct
// dependencies; no registry lookup, no arbitrary graph/Go invocation.
fn selection(
    root: &Root,
    catalog: &Catalog,
) -> Result<(String, BTreeSet<ModuleKey>, BTreeSet<ModuleKey>), &'static str> {
    let mut current: BTreeSet<ModuleKey> = BTreeSet::new();
    let mut minima: BTreeSet<ModuleKey> = BTreeSet::new();
    let mut maximum: Option<(Version, String)> = None;
    for (path, version) in &root.direct.pins {
        let key = (path.clone(), version.clone());
        let receipt = catalog.get(&key).ok_or(BAD)?;
        current.insert(key);
        for (dep, minimum) in &receipt.dependencies {
            if dep != &root.indirect {
                return Err(BAD);
            }
            let key = (dep.clone(), minimum.clone());
            let leaf = catalog.get(&key).ok_or(BAD)?;
            if !leaf.dependencies.is_empty() {
                return Err(BAD);
            }
            minima.insert(key);
            let precedence = stable(dep, minimum)?;
            if maximum.as_ref().is_none_or(|(v, _)| precedence > *v) {
                maximum = Some((precedence, minimum.clone()));
            }
        }
    }
    let (_, version) = maximum.ok_or(BAD)?;
    current.insert((root.indirect.clone(), version.clone()));
    Ok((version, current, minima))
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
    let (old_indirect, old_selected, old_minima) = selection(&root, &catalog)?;
    if old_indirect != root.indirect_version {
        return Err(BAD);
    }
    for key in &old_selected {
        let receipt = catalog.get(key).ok_or(BAD)?;
        if sums.get(&key.0, &key.1, false)? != Some(receipt.zip_sum.as_str())
            || sums.get(&key.0, &key.1, true)? != Some(receipt.mod_sum.as_str())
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
    let old = stable(&dep.name, current)?;
    let new = stable(&dep.name, &update.next)?;
    if current.as_str() != dep.current.as_str()
        || new <= old
        || (new.major != old.major && !(new.major == 1 && old.major == 0))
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
    let edited_direct = providers::edit(manifest, update).map_err(|_| BAD)?;
    let parsed = Root::parse(&edited_direct)?;
    if parsed.direct != root.direct
        || parsed.indirect != root.indirect
        || parsed.indirect_version != root.indirect_version
    {
        return Err(BAD);
    }
    let (new_indirect, new_selected, new_minima) = selection(&root, &catalog)?;
    if stable(&root.indirect, &new_indirect)? <= stable(&root.indirect, &old_indirect)? {
        return Err(BAD);
    }
    let all: BTreeSet<_> = old_selected.union(&new_selected).cloned().collect();
    if all.len() != catalog.len() || !old_minima.is_subset(&all) || !new_minima.is_subset(&all) {
        return Err(BAD);
    }
    root.indirect_version = new_indirect;
    let edited = root.render();
    for key in &new_selected {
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
    const ERROR: &str = "Go MVS branch publication failed";
    let proposal = checked(input, name, base)?;
    let published = crate::git::create_go_mvs_branch(base, &proposal).map_err(|_| ERROR)?;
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
    const ERROR: &str = "Go MVS reviewed local stage check failed";
    let proposal = checked(input, name, base)?;
    let files = crate::git::check_go_mvs_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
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
    const ERROR: &str = "Go MVS restoration failed";
    let proposal = checked(input, name, base)?;
    crate::git::restore_go_mvs(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str =
        include_str!("../../../fixtures/go-mvs-ordinary-sdk-1.27.5.reference.json");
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
    fn actual_mvs_old_new_selected_minimum_and_history_match() {
        let fixture = fixture();
        let old = Root::parse(fixture["old"]["mod"].as_str().unwrap()).unwrap();
        let new = Root::parse(fixture["new"]["mod"].as_str().unwrap()).unwrap();
        let catalog = catalog_fixture(&old.direct.language);
        let (old_version, old_selected, old_minima) = selection(&old, &catalog).unwrap();
        let (new_version, new_selected, new_minima) = selection(&new, &catalog).unwrap();
        assert_eq!(old_version, old.indirect_version);
        assert_eq!(new_version, new.indirect_version);
        assert_eq!(old_version, "v1.0.0");
        assert_eq!(new_version, "v1.1.0");
        let all: BTreeSet<_> = old_selected.union(&new_selected).cloned().collect();
        assert_eq!(all.len(), catalog.len());
        assert!(old_minima.is_subset(&all) && new_minima.is_subset(&all));
        let mut sums = Sums::parse(
            fixture["old"]["mod"].as_str().unwrap(),
            fixture["old"]["sums"].as_str().unwrap(),
        )
        .unwrap();
        for key in &new_selected {
            let receipt = &catalog[key];
            sums.insert(&key.0, &key.1, false, &receipt.zip_sum)
                .unwrap();
            sums.insert(&key.0, &key.1, true, &receipt.mod_sum).unwrap();
        }
        assert_eq!(
            sums.render().unwrap(),
            fixture["new"]["sums"].as_str().unwrap()
        );
    }
    #[test]
    fn actual_mvs_root_direct_indirect_role_exact() {
        let fixture = fixture();
        let raw = fixture["old"]["mod"].as_str().unwrap();
        assert!(Root::parse(&raw.replace(" // indirect", "")).is_err());
        assert!(Root::parse(&format!("{raw}\nreplace example.invalid/top => ../other\n")).is_err());
    }
    #[test]
    fn actual_mvs_missing_indirect_minimum_holds() {
        let fixture = fixture();
        let new = Root::parse(fixture["new"]["mod"].as_str().unwrap()).unwrap();
        let mut catalog = catalog_fixture(&new.direct.language);
        catalog.remove(&("example.invalid/middle".into(), "v1.0.0".into()));
        assert!(selection(&new, &catalog).is_err());
    }
    #[test]
    fn actual_mvs_transitive_nonleaf_or_wrong_path_holds() {
        let fixture = fixture();
        let new = Root::parse(fixture["new"]["mod"].as_str().unwrap()).unwrap();
        let mut catalog = catalog_fixture(&new.direct.language);
        catalog
            .get_mut(&("example.invalid/middle".into(), "v1.1.0".into()))
            .unwrap()
            .dependencies
            .insert("example.invalid/other".into(), "v1.0.0".into());
        assert!(selection(&new, &catalog).is_err());
    }
    #[test]
    fn actual_mvs_metadata_parser_holds_unknown_go_mod() {
        let ceiling = Version::parse("1.24.0").unwrap();
        assert!(metadata(b"module example.invalid/top\n\ngo 1.24.0\n\nreplace example.invalid/middle => ../other\n","example.invalid/top",&ceiling).is_err());
        assert!(
            metadata(
                b"module example.invalid/top\n\ngo 1.25.0\n",
                "example.invalid/top",
                &ceiling
            )
            .is_err()
        );
    }
}
