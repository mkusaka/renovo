//! Separate exact ordinary grouped two-parent shared leaf paired transaction.
use super::{
    Files, Group, LOCK, MANIFEST, Receipt, checked_catalog, checksum_like, field, parse,
    render_lock_parents, render_manifest, stable, valid_name, wire,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid or unsupported Cargo grouped pair";
const BAD_OVERLAP: &str = "invalid or unsupported Cargo overlap pair";
#[derive(Clone, Copy)]
enum Scope {
    Exact,
    Overlap,
}
impl Scope {
    fn error(self) -> &'static str {
        match self {
            Self::Exact => BAD,
            Self::Overlap => BAD_OVERLAP,
        }
    }
}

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

/// Distinct sealed typed route for the observed caret-overlap graph.
pub(crate) struct OverlapProposal(Proposal);
impl OverlapProposal {
    pub(crate) fn originals(&self) -> &Files {
        self.0.originals()
    }
    pub(crate) fn changes(&self) -> &Files {
        self.0.changes()
    }
}

struct Overlap<'a> {
    child: &'a str,
    selected: &'a str,
    caret_owner: &'a str,
    bare: &'a str,
}
fn caret_overlap<'a>(parents: &[&'a Receipt]) -> Option<Overlap<'a>> {
    let mut explicit = None;
    let mut bare = None;
    for parent in parents {
        let (name, raw) = parent.deps.first_key_value()?;
        if parent.deps.len() != 1 {
            return None;
        }
        if let Some(lower) = raw.strip_prefix('^') {
            if stable(lower).is_none()
                || explicit
                    .replace((parent.name.as_str(), name.as_str(), lower, raw.as_str()))
                    .is_some()
            {
                return None;
            }
        } else {
            if stable(raw).is_none() || bare.replace((name.as_str(), raw.as_str())).is_some() {
                return None;
            }
        }
    }
    let (caret_owner, child, selected, explicit_req) = explicit?;
    let (bare_child, bare) = bare?;
    let version = stable(selected)?;
    // Exactly the observed finite range intersection: the explicit
    // owner supplies the selected lower bound, the retained bare
    // requirement admits it. No alternative catalog choices inferred.
    if child != bare_child
        || version < stable(bare)?
        || !semver::VersionReq::parse(explicit_req)
            .ok()?
            .matches(&version)
        || !semver::VersionReq::parse(bare).ok()?.matches(&version)
    {
        return None;
    }
    Some(Overlap {
        child,
        selected,
        caret_owner,
        bare,
    })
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

fn check(req: Request, scope: Scope) -> Option<Proposal> {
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
    let ((old_child_name, old_version), (new_child_name, new_version)) = match scope {
        Scope::Exact => (common_child(&old_parents)?, common_child(&new_parents)?),
        Scope::Overlap => {
            let old = caret_overlap(&old_parents)?;
            let new = caret_overlap(&new_parents)?;
            if old.caret_owner != new.caret_owner
                || old.bare != new.bare
                || old.selected != old.bare
            {
                return None;
            }
            ((old.child, old.selected), (new.child, new.selected))
        }
    };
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

fn scoped_proposal(
    input: &[u8],
    name: &str,
    base: &str,
    scope: Scope,
) -> Result<Proposal, &'static str> {
    let bad = scope.error();
    if input.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !checksum_like(base)
        || base.bytes().all(|b| b == b'0')
    {
        return Err(bad);
    }
    let req: Request = crate::unique_json::from_object(input).map_err(|_| bad)?;
    if req.revision != base || req.group.name != name {
        return Err(bad);
    }
    check(req, scope).ok_or(bad)
}
fn proposal(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    scoped_proposal(input, name, base, Scope::Exact)
}
fn overlap_proposal(input: &[u8], name: &str, base: &str) -> Result<OverlapProposal, &'static str> {
    scoped_proposal(input, name, base, Scope::Overlap).map(OverlapProposal)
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

pub fn review_overlap(input: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    Ok(overlap_proposal(input, name, base)?.0.changes)
}
pub fn branch_overlap(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<crate::git::Published, &'static str> {
    let proposal = overlap_proposal(input, name, base)?;
    crate::git::create_cargo_overlap_branch(base, &proposal)
        .map_err(|_| "Cargo overlap publication failed")
}
pub fn stage_check_overlap(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = overlap_proposal(input, name, base)?;
    let files = crate::git::check_cargo_overlap_stage(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(
        json!({"files":files,"revision":base,"tree":tree,"commit":commit,"publication_authorized":false}),
    )
}
pub fn restore_overlap(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = overlap_proposal(input, name, base)?;
    crate::git::restore_cargo_overlap(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(json!({"restored":true,"commit":commit}))
}
