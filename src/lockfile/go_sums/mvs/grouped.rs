//! Separate finite grouped direct ordinary Go MVS transaction.
use super::{
    Files, Input, ModuleKey, Root, Sums, catalog, inspect, project_file, providers, selection,
    stable, sum_file, unique_json,
};
use std::collections::BTreeSet;
const BAD: &str = "invalid or unsupported Go grouped MVS checksum transaction";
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
        || req.group.updates.len() != 2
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
    // Exactly the observed three direct owners and initial one-leaf graph.
    if root.direct.pins.len() != 3 {
        return Err(BAD);
    }
    let mut sums = Sums::parse(manifest, old_sum)?;
    let catalog = catalog(req.trusted, &root.direct.language)?;
    let (old_indirect, old_selected, old_minima) = selection(&root, &catalog)?;
    if old_indirect != root.indirect_version
        || old_minima.len() != 1
        || old_sum.lines().count() != old_selected.len() * 2
        || root.direct.pins.iter().any(|(name, version)| {
            catalog
                .get(&(name.clone(), version.clone()))
                .is_none_or(|r| r.dependencies.get(&root.indirect) != Some(&old_indirect))
        })
    {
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
    let mut edited_direct = manifest.clone();
    let mut changed = BTreeSet::new();
    let mut raised_minima = BTreeSet::new();
    for update in &req.group.updates {
        let dep = &update.dep;
        if dep.file != *file
            || dep.manager != "gomod"
            || dep.datasource != "go"
            || !changed.insert(dep.name.clone())
        {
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
        let minimum = receipt.dependencies.get(&root.indirect).ok_or(BAD)?;
        if stable(&root.indirect, minimum)? <= stable(&root.indirect, &old_indirect)?
            || !raised_minima.insert(minimum.clone())
            || sums.get(&dep.name, current, false)? == Some(receipt.zip_sum.as_str())
        {
            return Err(BAD);
        }
        current.clone_from(&update.next);
        edited_direct = providers::edit(&edited_direct, update).map_err(|_| BAD)?;
        let parsed = Root::parse(&edited_direct)?;
        if parsed.direct != root.direct
            || parsed.indirect != root.indirect
            || parsed.indirect_version != root.indirect_version
        {
            return Err(BAD);
        }
    }
    let (new_indirect, new_selected, new_minima) = selection(&root, &catalog)?;
    // The observed higher minimum wins, while the other raised minimum is
    // verified as a consumed descriptor but does not enter go.sum history.
    if new_minima.len() != 3
        || !raised_minima.contains(&new_indirect)
        || stable(&root.indirect, &new_indirect)? <= stable(&root.indirect, &old_indirect)?
    {
        return Err(BAD);
    }
    let selected: BTreeSet<_> = old_selected.union(&new_selected).cloned().collect();
    let minima: BTreeSet<_> = old_minima.union(&new_minima).cloned().collect();
    let all: BTreeSet<_> = selected.union(&minima).cloned().collect();
    if selected.len() != 7
        || all.len() != 8
        || all.len() != catalog.len()
        || minima.difference(&selected).count() != 1
        || minima
            .difference(&selected)
            .any(|key| key.0 != root.indirect || !raised_minima.contains(&key.1))
    {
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
    const ERROR: &str = "Go grouped MVS branch publication failed";
    let proposal = checked(input, name, base)?;
    let published = crate::git::create_go_mvs_grouped_branch(base, &proposal).map_err(|_| ERROR)?;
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
    const ERROR: &str = "Go grouped MVS reviewed local stage check failed";
    let proposal = checked(input, name, base)?;
    let files =
        crate::git::check_go_mvs_grouped_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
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
    const ERROR: &str = "Go grouped MVS restoration failed";
    let proposal = checked(input, name, base)?;
    crate::git::restore_go_mvs_grouped(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const FIXTURE: &str =
        include_str!("../../../../fixtures/go-mvs-grouped-sdk-1.27.5.reference.json");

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
        let updates: Vec<_> = data["selected_direct"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| json!({"dep":{"manager":"gomod","datasource":"go", "file":"go.mod", "name":name,"current":"v1.0.0"},"next":"v1.1.0"}))
            .collect();
        json!({"revision":base,"group":{"name":"grouped","updates":updates},
               "files":{"go.mod":data["old"]["mod"],"go.sum":data["old"]["sums"]},"trusted":trusted})
    }

    #[test]
    fn actual_grouped_selected_only_history_and_reversed_group_exact() {
        let data = fixture();
        let base = "a".repeat(40);
        let expected = json!({"go.mod":data["new"]["mod"],"go.sum":data["new"]["sums"]});
        let mut req = request(&data, &base);
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "grouped", &base).unwrap(),
            expected
        );
        req["group"]["updates"].as_array_mut().unwrap().reverse();
        req["trusted"].as_array_mut().unwrap().reverse();
        assert_eq!(
            verify(&serde_json::to_vec(&req).unwrap(), "grouped", &base).unwrap(),
            expected
        );
    }

    #[test]
    fn actual_grouped_partial_selection_and_missing_lower_minimum_are_outside_scope() {
        let data = fixture();
        let base = "b".repeat(64);
        let mut partial = request(&data, &base);
        partial["group"]["updates"].as_array_mut().unwrap().pop();
        assert!(verify(&serde_json::to_vec(&partial).unwrap(), "grouped", &base).is_err());
        let mut missing = request(&data, &base);
        missing["trusted"]
            .as_array_mut()
            .unwrap()
            .retain(|v| v["module"] != "example.invalid/middle" || v["version"] != "v1.1.0");
        assert!(verify(&serde_json::to_vec(&missing).unwrap(), "grouped", &base).is_err());
    }
}
