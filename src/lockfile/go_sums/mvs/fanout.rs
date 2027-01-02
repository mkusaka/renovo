//! Separate finite two/three independent indirect leaf fanout ordinary Go MVS transaction.
use super::{
    Catalog, Files, Input, Inventory, ModuleKey, Project, Receipt, Sums, inspect, language,
    metadata as single_metadata, module, project_file, providers, review_inventory, stable,
    sum_file, unique_json,
};
use semver::Version;
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "invalid or unsupported Go fanout MVS checksum transaction";

struct Root {
    direct: Project,
    indirect: BTreeMap<String, String>,
}
impl Root {
    fn parse(source: &str) -> Result<Self, &'static str> {
        let (prefix, tail) = source.rsplit_once("\nrequire (\n").ok_or(BAD)?;
        let direct = Project::parse(prefix)?;
        if !(2..=3).contains(&direct.pins.len()) {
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
        if indirect.len() != direct.pins.len() && !(direct.pins.len() == 2 && indirect.len() == 3) {
            return Err(BAD);
        }
        let root = Self { direct, indirect };
        if root.render() != source {
            return Err(BAD);
        }
        Ok(root)
    }
    fn render(&self) -> String {
        let mut text = self.direct.render();
        text.push_str("\nrequire (\n");
        for (module, version) in &self.indirect {
            text.push_str(&format!("\t{module} {version} // indirect\n"));
        }
        text.push_str(")\n");
        text
    }
}
// Preserve the predecessor's exact standalone descriptor grammar. Only this
// sealed mode additionally recognizes a sorted two- or three-row require block.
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
    if !(2..=3).contains(&result.len()) {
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
fn selection(
    root: &Root,
    catalog: &Catalog,
    updated: &str,
    terminal_add: bool,
    retained_explicit_leaf: Option<&str>,
) -> Result<Selection, &'static str> {
    if !(2..=3).contains(&root.direct.pins.len())
        || (root.indirect.len() != root.direct.pins.len()
            && !(terminal_add && root.direct.pins.len() == 2 && root.indirect.len() == 3))
        || !root.direct.pins.contains_key(updated)
        || (retained_explicit_leaf.is_some()
            && (root.direct.pins.len() != 2 || root.indirect.len() != 2))
    {
        return Err(BAD);
    }
    let mut selected = BTreeSet::new();
    let mut minima = BTreeSet::new();
    let mut maxima: BTreeMap<String, (Version, String)> = BTreeMap::new();
    let mut shared = BTreeSet::new();
    for (name, version) in &root.direct.pins {
        let key = (name.clone(), version.clone());
        let r = catalog.get(&key).ok_or(BAD)?;
        selected.insert(key);
        // The updated owner covers every independent leaf; each untouched
        // direct owner shares one distinct leaf. No recursive graph paths.
        if r.dependencies.len()
            != if name == updated {
                root.indirect.len() - usize::from(retained_explicit_leaf.is_some())
            } else {
                1
            }
        {
            return Err(BAD);
        }
        for (path, minimum) in &r.dependencies {
            if !root.indirect.contains_key(path)
                || retained_explicit_leaf == Some(path.as_str())
                || (name != updated && !shared.insert(path.clone()))
            {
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
    // Default Go retains an already explicit terminal requirement after
    // the selected owner stops importing it. This exact old root version
    // and reviewed terminal receipt still participate in its selected set.
    if let Some(path) = retained_explicit_leaf {
        let version = root.indirect.get(path).ok_or(BAD)?;
        let key = (path.to_owned(), version.clone());
        if !catalog.get(&key).ok_or(BAD)?.dependencies.is_empty() || maxima.contains_key(path) {
            return Err(BAD);
        }
        minima.insert(key);
        maxima.insert(path.to_owned(), (stable(path, version)?, version.clone()));
    }
    if maxima.len() != root.indirect.len() || shared.len() != root.direct.pins.len() - 1 {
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
    // The separately observed prior terminal-add result is a canonical
    // unequal two-direct/three-leaf baseline for subsequent maintenance.
    let after_terminal_add = root.direct.pins.len() == 2 && root.indirect.len() == 3;
    if after_terminal_add && old_sum.lines().count() != 12 {
        return Err(BAD);
    }
    // The observed ordinary subsequent baseline may contain one reviewed
    // explicit terminal root with no incoming module requirement, retained
    // by Go's default prior update. Both direct modules must share the
    // remaining leaf, and the original ten checksum rows remain exact.
    let old_direct = root.direct.pins.get(&dep.name).ok_or(BAD)?;
    let old_owner = catalog
        .get(&(dep.name.clone(), old_direct.clone()))
        .ok_or(BAD)?;
    let after_terminal_remove = if root.direct.pins.len() == 2
        && root.indirect.len() == 2
        && old_owner.dependencies.len() == 1
    {
        if old_sum.lines().count() != 10 {
            return Err(BAD);
        }
        let mut explicit = root
            .indirect
            .keys()
            .filter(|path| !old_owner.dependencies.contains_key(*path));
        let leaf = explicit.next().ok_or(BAD)?;
        if explicit.next().is_some() {
            return Err(BAD);
        }
        Some(leaf.clone())
    } else {
        None
    };
    let old = selection(
        &root,
        &catalog,
        &dep.name,
        after_terminal_add,
        after_terminal_remove.as_deref(),
    )?;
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
    let previous_owner = catalog
        .get(&(dep.name.clone(), dep.current.clone()))
        .ok_or(BAD)?;
    // Separately measured topology transition: from the canonical two-leaf
    // root the selected owner may add exactly one new terminal requirement,
    // retaining both existing exact requirements and every existing minimum.
    // This does not admit an unequal old root or arbitrary recursive graph.
    let terminal_add = if root.direct.pins.len() == 2
        && root.indirect.len() == 2
        && receipt.dependencies.len() == 3
    {
        if old_sum.lines().count() != 8
            || previous_owner.dependencies.len() != 2
            || previous_owner
                .dependencies
                .iter()
                .any(|(path, minimum)| receipt.dependencies.get(path) != Some(minimum))
        {
            return Err(BAD);
        }
        let mut extra = receipt
            .dependencies
            .iter()
            .filter(|(path, _)| !root.indirect.contains_key(*path));
        let (path, minimum) = extra.next().ok_or(BAD)?;
        if extra.next().is_some()
            || path == &root.direct.module
            || root.direct.pins.contains_key(path)
            || !catalog
                .get(&(path.clone(), minimum.clone()))
                .ok_or(BAD)?
                .dependencies
                .is_empty()
        {
            return Err(BAD);
        }
        root.indirect.insert(path.clone(), minimum.clone());
        true
    } else {
        false
    };
    // The separately observed default requirement removal leaves the old
    // explicit indirect root and its selected/checksum rows untouched. Only
    // one formerly independent old edge may disappear, and the remaining
    // requirement must retain its exact value. No tidy or root removal.
    let retained_explicit_leaf = if let Some(path) = after_terminal_remove.as_deref() {
        if receipt.dependencies.len() != 1
            || receipt
                .dependencies
                .keys()
                .ne(previous_owner.dependencies.keys())
        {
            return Err(BAD);
        }
        Some(path)
    } else if root.direct.pins.len() == 2
        && root.indirect.len() == 2
        && receipt.dependencies.len() == 1
    {
        if old_sum.lines().count() != 8
            || previous_owner.dependencies.len() != 2
            || receipt
                .dependencies
                .iter()
                .any(|(path, minimum)| previous_owner.dependencies.get(path) != Some(minimum))
        {
            return Err(BAD);
        }
        let mut dropped = previous_owner
            .dependencies
            .keys()
            .filter(|path| !receipt.dependencies.contains_key(*path));
        let path = dropped.next().ok_or(BAD)?;
        if dropped.next().is_some() {
            return Err(BAD);
        }
        Some(path.as_str())
    } else {
        None
    };
    let new = selection(
        &root,
        &catalog,
        &dep.name,
        terminal_add || after_terminal_add,
        retained_explicit_leaf,
    )?;
    let mut raised = 0usize;
    for (module, version) in &old.versions {
        let target = new.versions.get(module).ok_or(BAD)?;
        let before = stable(module, version)?;
        let after = stable(module, target)?;
        if after < before {
            return Err(BAD);
        }
        if after > before {
            // In the measured subsequent topology case, only one of the
            // independently owned leaves rises, not the retained shared one.
            if after_terminal_add
                && root.direct.pins.iter().any(|(name, version)| {
                    name != &dep.name
                        && catalog
                            .get(&(name.clone(), version.clone()))
                            .is_some_and(|row| row.dependencies.contains_key(module))
                })
            {
                return Err(BAD);
            }
            raised += 1;
        } else if retained_explicit_leaf != Some(module.as_str())
            && previous_owner.dependencies.get(module) != receipt.dependencies.get(module)
        {
            // The observed unchanged leaf retains the selected owner's exact
            // original minimum as well as its resolution and digest rows.
            return Err(BAD);
        }
    }
    if raised > root.indirect.len()
        || (terminal_add && raised != 0)
        || (after_terminal_add && raised != 1)
        || (after_terminal_remove.is_some() && raised != 1)
        || (after_terminal_remove.is_none() && retained_explicit_leaf.is_some() && raised != 0)
    {
        return Err(BAD);
    }
    let added = 1 + raised + usize::from(terminal_add); // direct owner plus changed/new leaves
    let selected: BTreeSet<_> = old.selected.union(&new.selected).cloned().collect();
    let minima: BTreeSet<_> = old.minima.union(&new.minima).cloned().collect();
    let all: BTreeSet<_> = selected.union(&minima).cloned().collect();
    if selected.len() != old.selected.len() + added
        || all.len() != catalog.len()
        || (after_terminal_add && all.len() != 7)
        || (after_terminal_remove.is_some() && all.len() != 6)
        || (after_terminal_remove.is_none() && retained_explicit_leaf.is_some() && all.len() != 5)
        || !(selected.len()..=selected.len() + root.direct.pins.len() - 1).contains(&all.len())
    {
        return Err(BAD);
    }
    // A retained owner's lower minimum may have been selected previously.
    // Its independent exact receipt is still required. An unselected minimum
    // must already be present in the original canonical history, not newly
    // inferred or appended by this bounded selected-only transaction.
    for key in minima.difference(&selected) {
        let receipt = catalog.get(key).ok_or(BAD)?;
        if sums.get(&key.0, &key.1, false)? != Some(receipt.zip_sum.as_str())
            || sums.get(&key.0, &key.1, true)? != Some(receipt.mod_sum.as_str())
        {
            return Err(BAD);
        }
    }
    // Only genuinely new selected tuples append rows. Previously observed
    // unrelated historical rows are kept by Sums; no prior checksum is
    // rewritten or removed. The observed selective transition appends two,
    // initial and successive full fanout append three; direct-only appends one.
    for key in new.selected.difference(&old.selected) {
        if sums.get(&key.0, &key.1, false)?.is_some() || sums.get(&key.0, &key.1, true)?.is_some() {
            return Err(BAD);
        }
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
        || sum.lines().count() != old_sum.lines().count() + added * 2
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

    #[test]
    fn actual_successive_fanout_retains_all_old_rows_and_historical_shared_minimum() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-successive-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(64);
        let mut req = request(&data, &base);
        let transaction = data["transaction_receipts"].as_array().unwrap();
        req["trusted"].as_array_mut().unwrap().retain(|receipt| {
            transaction
                .iter()
                .any(|key| key[0] == receipt["module"] && key[1] == receipt["version"])
        });
        req["group"]["updates"][0]["dep"]["current"] = json!("v1.1.0");
        req["group"]["updates"][0]["next"] = json!("v1.2.0");
        assert_eq!(req["trusted"].as_array().unwrap().len(), 8);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"].as_array_mut().unwrap().reverse();
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"]
            .as_array_mut()
            .unwrap()
            .retain(|row| row["module"] != "example.invalid/middle" || row["version"] != "v1.0.0");
        assert!(verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).is_err());
    }

    #[test]
    fn actual_selective_fanout_keeps_the_unchanged_leaf_and_all_checksum_rows() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-selective-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(40);
        let mut req = request(&data, &base);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(req["trusted"].as_array().unwrap().len(), 6);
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
    fn actual_direct_only_fanout_keeps_both_unchanged_leaves_and_checksum_history() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-direct-only-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(64);
        let mut req = request(&data, &base);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(req["trusted"].as_array().unwrap().len(), 5);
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
    fn actual_three_leaf_fanout_keeps_two_retained_direct_owners_and_all_history() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-three-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(40);
        let mut req = request(&data, &base);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(req["trusted"].as_array().unwrap().len(), 10);
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"].as_array_mut().unwrap().reverse();
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["module"] != "example.invalid/alpha");
        assert!(verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).is_err());
    }

    #[test]
    fn actual_terminal_add_fanout_preserves_existing_leaf_versions_and_adds_one_indirect() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-add-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(64);
        let mut req = request(&data, &base);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(req["trusted"].as_array().unwrap().len(), 6);
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"].as_array_mut().unwrap().reverse();
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["module"] != "example.invalid/deep");
        assert!(verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).is_err());
    }

    #[test]
    fn actual_after_terminal_add_subsequent_update_retains_prior_checksums_and_other_leaves() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-add-successive-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(40);
        let mut req = request(&data, &base);
        let keys = data["transaction_receipts"].as_array().unwrap();
        req["trusted"].as_array_mut().unwrap().retain(|receipt| {
            keys.iter()
                .any(|key| key[0] == receipt["module"] && key[1] == receipt["version"])
        });
        req["group"]["updates"][0]["dep"]["current"] = json!("v1.1.0");
        req["group"]["updates"][0]["next"] = json!("v1.2.0");
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(req["trusted"].as_array().unwrap().len(), 7);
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
    fn actual_default_removal_keeps_explicit_old_terminal_root_and_checksum_history() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-remove-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(40);
        let mut req = request(&data, &base);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(req["trusted"].as_array().unwrap().len(), 5);
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"].as_array_mut().unwrap().reverse();
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).unwrap(),
            expected
        );
        req["trusted"]
            .as_array_mut()
            .unwrap()
            .retain(|row| row["module"] != "example.invalid/other");
        assert!(verify(&serde_json::to_vec(&req).unwrap(), "fanout", &base).is_err());
    }

    #[test]
    fn actual_subsequent_default_removal_keeps_disconnected_explicit_leaf_and_raises_shared_leaf() {
        let data: Value = serde_json::from_str(include_str!(
            "../../../../fixtures/go-mvs-fanout-remove-successive-sdk-1.27.5.reference.json"
        ))
        .unwrap();
        let base = "a".repeat(64);
        let mut req = request(&data, &base);
        let keys = data["transaction_receipts"].as_array().unwrap();
        req["trusted"].as_array_mut().unwrap().retain(|receipt| {
            keys.iter()
                .any(|key| key[0] == receipt["module"] && key[1] == receipt["version"])
        });
        req["group"]["updates"][0]["dep"]["current"] = json!("v1.1.0");
        req["group"]["updates"][0]["next"] = json!("v1.2.0");
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        assert_eq!(req["trusted"].as_array().unwrap().len(), 6);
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
}
