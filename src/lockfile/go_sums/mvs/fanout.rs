//! Separate finite two independent indirect leaf fanout ordinary Go MVS transaction.
use super::multilevel::Root;
use super::{
    Catalog, Files, Input, Inventory, ModuleKey, Receipt, Sums, inspect, language,
    metadata as single_metadata, module, project_file, providers, review_inventory, stable,
    sum_file, unique_json,
};
use semver::Version;
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "invalid or unsupported Go fanout MVS checksum transaction";

// Preserve the predecessor's exact standalone descriptor grammar. Only this
// sealed mode additionally recognizes a sorted two-row require block.
fn metadata(
    source: &[u8],
    name: &str,
    maximum: &Version,
) -> Result<BTreeMap<String, String>, &'static str> {
    if let Ok(single) = single_metadata(source, name, maximum) {
        return Ok(single);
    }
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
    let block = rest
        .strip_prefix("\nrequire (\n")
        .and_then(|v| v.strip_suffix(")\n"))
        .ok_or(BAD)?;
    let mut result = BTreeMap::new();
    for line in block.lines() {
        let (path, pin) = line
            .strip_prefix('\t')
            .ok_or(BAD)?
            .split_once(' ')
            .ok_or(BAD)?;
        if !module(path) || path == name || result.insert(path.to_owned(), pin.to_owned()).is_some()
        {
            return Err(BAD);
        }
        stable(path, pin)?;
    }
    if result.len() != 2 {
        return Err(BAD);
    }
    let rendered = result
        .iter()
        .map(|(path, pin)| format!("\t{path} {pin}\n"))
        .collect::<String>();
    if rendered != block {
        return Err(BAD);
    }
    Ok(result)
}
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
struct Selection {
    versions: BTreeMap<String, String>,
    selected: BTreeSet<ModuleKey>,
    minima: BTreeSet<ModuleKey>,
}
fn selection(root: &Root, catalog: &Catalog, updated: &str) -> Result<Selection, &'static str> {
    if root.direct.pins.len() != 2 || !root.direct.pins.contains_key(updated) {
        return Err(BAD);
    }
    let mut selected = BTreeSet::new();
    let mut minima = BTreeSet::new();
    let mut maxima: BTreeMap<String, (Version, String)> = BTreeMap::new();
    for (name, version) in &root.direct.pins {
        let key = (name.clone(), version.clone());
        let r = catalog.get(&key).ok_or(BAD)?;
        selected.insert(key);
        // One updated owner has both leaf dependencies, the untouched owner
        // shares exactly one of them. No serial chain or extra graph paths.
        if r.dependencies.len() != if name == updated { 2 } else { 1 } {
            return Err(BAD);
        }
        for (path, minimum) in &r.dependencies {
            if !root.indirect.contains_key(path) {
                return Err(BAD);
            }
            let key = (path.clone(), minimum.clone());
            if !catalog.get(&key).ok_or(BAD)?.dependencies.is_empty() {
                return Err(BAD);
            }
            minima.insert(key);
            let precedence = stable(path, minimum)?;
            if maxima.get(path).is_none_or(|(v, _)| precedence > *v) {
                maxima.insert(path.clone(), (precedence, minimum.clone()));
            }
        }
    }
    if maxima.len() != 2 {
        return Err(BAD);
    }
    let versions: BTreeMap<_, _> = maxima
        .into_iter()
        .map(|(path, (_, minimum))| (path, minimum))
        .collect();
    for (path, version) in &versions {
        selected.insert((path.clone(), version.clone()));
    }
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
    let update = &req.group.updates[0];
    let dep = &update.dep;
    let old = selection(&root, &catalog, &dep.name)?;
    if old.versions != root.indirect || old_sum.lines().count() != old.selected.len() * 2 {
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
    let new = selection(&root, &catalog, &dep.name)?;
    for (module, version) in &old.versions {
        if stable(module, new.versions.get(module).ok_or(BAD)?)? <= stable(module, version)? {
            return Err(BAD);
        }
    }
    let all: BTreeSet<_> = old.selected.union(&new.selected).cloned().collect();
    if all.len() != 7
        || all.len() != catalog.len()
        || !old.minima.is_subset(&all)
        || !new.minima.is_subset(&all)
    {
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
    if !inspect(&edited, &sum).map_err(|_| BAD)?.complete
        || sum.lines().count() != 14
        || sum == *old_sum
        || edited == *manifest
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
    const ERROR: &str = "Go fanout MVS branch publication failed";
    let proposal = checked(input, name, base)?;
    let published = crate::git::create_go_mvs_fanout_branch(base, &proposal).map_err(|_| ERROR)?;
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
    const ERROR: &str = "Go fanout MVS reviewed local stage check failed";
    let proposal = checked(input, name, base)?;
    let files =
        crate::git::check_go_mvs_fanout_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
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
    const ERROR: &str = "Go fanout MVS restoration failed";
    let proposal = checked(input, name, base)?;
    crate::git::restore_go_mvs_fanout(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const FIXTURE: &str =
        include_str!("../../../../fixtures/go-mvs-fanout-sdk-1.27.5.reference.json");
    fn fixture() -> Value {
        serde_json::from_str(FIXTURE).unwrap()
    }
    fn request(data: &Value, base: &str) -> Value {
        let trusted: Vec<_> = data["receipts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|receipt| {
                let mut row = receipt.clone();
                let object = row.as_object_mut().unwrap();
                object.remove("archive_size");
                object.remove("archive_sha256");
                object.insert("source_complete".into(), json!(true));
                row
            })
            .collect();
        json!({"revision":base,"group":{"name":"fanout","updates":[{"dep":{"manager":"gomod","datasource":"go","file":"go.mod","name":"example.invalid/top","current":"v1.0.0"},"next":"v1.1.0"}]},
               "files":{"go.mod":data["old"]["mod"],"go.sum":data["old"]["sums"]},"trusted":trusted})
    }
    #[test]
    fn actual_fanout_both_indirect_leaves_and_reversed_receipt_order_exact() {
        let data = fixture();
        let base = "a".repeat(40);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        let mut req = request(&data, &base);
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"].as_array_mut().unwrap().reverse();
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
    }
    #[test]
    fn actual_fanout_independent_leaf_and_shared_minimum_both_required() {
        let data = fixture();
        let base = "b".repeat(64);
        for (module, version) in [
            ("example.invalid/middle", "v1.0.0"),
            ("example.invalid/other", "v1.1.0"),
        ] {
            let mut req = request(&data, &base);
            req["trusted"]
                .as_array_mut()
                .unwrap()
                .retain(|row| row["module"] != module || row["version"] != version);
            assert!(verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).is_err());
        }
    }
}
