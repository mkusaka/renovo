//! Separate exact ordinary grouped two-parent shared leaf paired transaction.
use super::{
    Files, Group, LOCK, MANIFEST, Receipt, checked_catalog, checksum_like, field, parse,
    render_lock_parents, render_manifest, stable, valid_name, wire,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid or unsupported Cargo grouped pair";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    revision: String,
    #[serde(deserialize_with = "wire::group")]
    group: Group,
    #[serde(deserialize_with = "wire::files::<2, _>")]
    files: Files,
    #[serde(deserialize_with = "wire::objects_up_to::<7, _, _>")]
    trusted: Vec<Receipt>,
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

fn common_child<'a>(parents: &[&'a Receipt]) -> Option<(&'a str, &'a str)> {
    let first = parents.first()?;
    let (name, requirement) = first.deps.first_key_value()?;
    let version = requirement.strip_prefix('=')?;
    if parents
        .iter()
        .any(|parent| parent.deps.len() != 1 || parent.deps.get(name) != Some(requirement))
    {
        return None;
    }
    Some((name, version))
}

fn check(req: Request) -> Option<Proposal> {
    if req.files.len() != 2 || req.group.updates.len() != 2 || req.trusted.len() != 7 {
        return None;
    }
    let raw = req.files.get(MANIFEST)?;
    let lock = req.files.get(LOCK)?;
    if raw.len() > 1024 * 1024 || lock.len() > 1024 * 1024 {
        return None;
    }
    let document = parse(raw).ok()?;
    let package = document.get("package")?.as_table()?;
    let root = field(package, "name").ok()?;
    let root_version = field(package, "version").ok()?;
    if !valid_name(root)
        || stable(root_version).is_none()
        || field(package, "edition").ok()? != "2021"
        || package.len() != 3
        || document.len() != 2
    {
        return None;
    }
    let dependencies = document.get("dependencies")?.as_table()?;
    if dependencies.len() != 3 {
        return None;
    }
    let mut old_direct = BTreeMap::new();
    let mut new_direct = BTreeMap::new();
    let mut selected = BTreeSet::new();
    let mut catalog = checked_catalog(&req.trusted, root)?;
    let mut old_parents = Vec::new();
    let mut new_parents = Vec::new();
    for update in &req.group.updates {
        let dep = &update.dep;
        let name = dep.name.as_str();
        if dep.manager != "cargo"
            || dep.datasource != "crate"
            || dep.file != MANIFEST
            || !valid_name(name)
            || name == root
            || !selected.insert(name)
            || field(dependencies, name).ok()? != dep.current
        {
            return None;
        }
        let old = stable(&dep.current)?;
        let new = stable(&update.next)?;
        if new <= old || new.major != old.major {
            return None;
        }
        old_direct.insert(name, dep.current.as_str());
        new_direct.insert(name, update.next.as_str());
        old_parents.push(catalog.remove(&(name, dep.current.as_str()))?);
        new_parents.push(catalog.remove(&(name, update.next.as_str()))?);
    }
    let (keep_name, keep_item) = dependencies
        .iter()
        .find(|(name, _)| !selected.contains(name))?;
    let keep_raw = keep_item.as_str()?;
    let keep_version = keep_raw.strip_prefix('=')?;
    if !valid_name(keep_name) || keep_name == root || stable(keep_version).is_none() {
        return None;
    }
    old_direct.insert(keep_name, keep_raw);
    new_direct.insert(keep_name, keep_raw);
    if render_manifest(root, root_version, &old_direct)? != *raw {
        return None;
    }
    let keep = catalog.remove(&(keep_name, keep_version))?;
    let (old_child_name, old_version) = common_child(&old_parents)?;
    let (new_child_name, new_version) = common_child(&new_parents)?;
    if old_child_name != new_child_name
        || !valid_name(old_child_name)
        || old_child_name == root
        || old_child_name == keep_name
        || selected.contains(old_child_name)
    {
        return None;
    }
    let old = stable(old_version)?;
    let new = stable(new_version)?;
    if new <= old || new.major != old.major {
        return None;
    }
    let old_child = catalog.remove(&(old_child_name, old_version))?;
    let new_child = catalog.remove(&(new_child_name, new_version))?;
    if !catalog.is_empty()
        || !old_child.deps.is_empty()
        || !new_child.deps.is_empty()
        || !keep.deps.is_empty()
        || render_lock_parents(root, root_version, &old_parents, old_child, keep)? != *lock
    {
        return None;
    }
    let manifest = render_manifest(root, root_version, &new_direct)?;
    let lock = render_lock_parents(root, root_version, &new_parents, new_child, keep)?;
    Some(Proposal {
        originals: req.files,
        changes: BTreeMap::from([(MANIFEST.into(), manifest), (LOCK.into(), lock)]),
    })
}

fn proposal(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    if input.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !checksum_like(base)
        || base.bytes().all(|b| b == b'0')
    {
        return Err(BAD);
    }
    let req: Request = crate::unique_json::from_object(input).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    check(req).ok_or(BAD)
}
pub fn review(input: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    Ok(proposal(input, name, base)?.changes)
}
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<crate::git::Published, &'static str> {
    let proposal = proposal(input, name, base)?;
    crate::git::create_cargo_grouped_branch(base, &proposal)
        .map_err(|_| "Cargo grouped publication failed")
}
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = proposal(input, name, base)?;
    let files = crate::git::check_cargo_grouped_stage(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(
        json!({"files":files,"revision":base,"tree":tree,"commit":commit,"publication_authorized":false}),
    )
}
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = proposal(input, name, base)?;
    crate::git::restore_cargo_grouped(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(json!({"restored":true,"commit":commit}))
}
