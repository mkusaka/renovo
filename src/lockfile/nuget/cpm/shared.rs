//! Exact finite shared central version transaction: two fixed project owners,
//! both independent schema-2 direct locks, one shared literal version update.
//! Separate sealed local scope, never generic stage/publication authority.
use super::{
    Archive, Files, LockRow, PROPS, Receipt, Records, archive_matches, central, old_records,
    project, render, stable, valid_hash,
};
use crate::{Group, providers, unique_json};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid shared NuGet central package transaction";
const OWNERS: [(&str, &str); 2] = [
    ("one/One.csproj", "one/packages.lock.json"),
    ("two/Two.csproj", "two/packages.lock.json"),
];
pub(crate) const ORIGINALS: [&str; 5] = [PROPS, OWNERS[0].0, OWNERS[0].1, OWNERS[1].0, OWNERS[1].1];
pub(crate) const CHANGED: [&str; 3] = [PROPS, OWNERS[0].1, OWNERS[1].1];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "super::super::group")]
    group: Group,
    #[serde(deserialize_with = "super::super::files::<5, _>")]
    files: Files,
    #[serde(deserialize_with = "super::super::objects")]
    trusted: Vec<Receipt>,
    #[serde(deserialize_with = "super::super::objects")]
    archives: Vec<Archive>,
}

struct Owner {
    framework: String,
    refs: BTreeSet<String>,
    records: Records,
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

fn checked(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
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
        || req.group.updates.len() != 1
        || req
            .files
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != BTreeSet::from(ORIGINALS)
    {
        return Err(BAD);
    }
    let source = req.files.get(PROPS).ok_or(BAD)?;
    let update = &req.group.updates[0];
    let dep = &update.dep;
    if dep.file != PROPS
        || dep.manager != "nuget"
        || dep.datasource != "nuget"
        || stable(&update.next).map_err(|_| BAD)? <= stable(&dep.current).map_err(|_| BAD)?
    {
        return Err(BAD);
    }
    let mut union = BTreeSet::new();
    let mut folded = BTreeMap::new();
    let mut owners = BTreeMap::new();
    for (path, lock) in OWNERS {
        let (framework, refs) = project(req.files.get(path).ok_or(BAD)?).map_err(|_| BAD)?;
        if framework != "net10.0" || !refs.contains(&dep.name) {
            return Err(BAD);
        }
        for package in &refs {
            let key = package.to_ascii_lowercase();
            if folded
                .insert(key, package.clone())
                .is_some_and(|prior| &prior != package)
            {
                return Err(BAD);
            }
            union.insert(package.clone());
        }
        owners.insert(
            lock,
            Owner {
                framework,
                refs,
                records: Records::new(),
            },
        );
    }
    let mut versions = central(source, &union).map_err(|_| BAD)?;
    if versions.get(&dep.name) != Some(&dep.current) {
        return Err(BAD);
    }
    // Complete exact union receipt, independently validated rows of each
    // owner. A shared old package must have identical archive bytes in
    // every owner's prior lock, rather than last-writer-wins aggregation.
    let mut expected = BTreeMap::<(String, String), Option<String>>::new();
    for (lock, owner) in &mut owners {
        let selected: BTreeMap<_, _> = owner
            .refs
            .iter()
            .map(|package| {
                versions
                    .get(package)
                    .map(|v| (package.clone(), v.clone()))
                    .ok_or(BAD)
            })
            .collect::<Result<_, _>>()?;
        let records = old_records(
            req.files.get(*lock).ok_or(BAD)?,
            &owner.framework,
            &selected,
        )
        .map_err(|_| BAD)?;
        for (package, version) in selected {
            let (_, row) = records.get(&package.to_ascii_lowercase()).ok_or(BAD)?;
            let hash = Some(row.content_hash.clone());
            if expected
                .insert((package, version), hash.clone())
                .is_some_and(|old| old != hash)
            {
                return Err(BAD);
            }
        }
        owner.records = records;
    }
    if expected
        .insert((dep.name.clone(), update.next.clone()), None)
        .is_some()
        || req.trusted.len() != expected.len()
        || req.archives.len() != expected.len()
    {
        return Err(BAD);
    }
    let mut archives = BTreeMap::new();
    for archive in &req.archives {
        if archives
            .insert((&archive.package, &archive.version), archive)
            .is_some()
        {
            return Err(BAD);
        }
    }
    let mut replacement_hash = None;
    for receipt in &req.trusted {
        let prior = expected
            .remove(&(receipt.package.clone(), receipt.version.clone()))
            .ok_or(BAD)?;
        let archive = archives
            .remove(&(&receipt.package, &receipt.version))
            .ok_or(BAD)?;
        if !receipt.leaf
            || !valid_hash(&receipt.content_hash)
            || prior
                .as_ref()
                .is_some_and(|old| old != &receipt.content_hash)
            || !archive_matches(&archive.nupkg_base64, &receipt.content_hash)
        {
            return Err(BAD);
        }
        if prior.is_none() {
            replacement_hash = Some(receipt.content_hash.clone());
        }
    }
    if !expected.is_empty() || !archives.is_empty() {
        return Err(BAD);
    }
    let hash = replacement_hash.ok_or(BAD)?;
    versions.insert(dep.name.clone(), update.next.clone());
    let edited = providers::edit(source, update).map_err(|_| BAD)?;
    if central(&edited, &union).map_err(|_| BAD)? != versions {
        return Err(BAD);
    }
    let mut changes = Files::from([(PROPS.to_owned(), edited)]);
    for (lock, mut owner) in owners {
        let (_, row) = owner
            .records
            .get_mut(&dep.name.to_ascii_lowercase())
            .ok_or(BAD)?;
        if row.content_hash == hash {
            return Err(BAD);
        }
        *row = LockRow::new(&update.next, hash.clone());
        changes.insert(
            lock.to_owned(),
            render(&owner.framework, &owner.records).map_err(|_| BAD)?,
        );
    }
    if changes.len() != 3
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
        crate::git::create_nuget_cpm_shared_branch(base, &proposal)
            .map_err(|_| "shared NuGet central package branch publication failed")?,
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
    crate::git::check_nuget_cpm_shared_stage(base, tree, commit, &proposal)
        .map_err(|_| "shared NuGet central package reviewed local stage check failed")?;
    Ok(
        serde_json::json!({"files":3,"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false}),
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
    crate::git::restore_nuget_cpm_shared(base, tree, commit, &proposal)
        .map_err(|_| "shared NuGet central package restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str =
        include_str!("../../../../fixtures/nuget-cpm-source/shared-sdk-10.0.405.reference.json");

    #[test]
    fn independent_two_owner_schema_preserves_distinct_rosters() {
        let fixture = serde_json::from_str::<serde_json::Value>(FIXTURE).unwrap();
        for label in ["before", "after"] {
            let files = &fixture[label];
            let source = files[PROPS].as_str().unwrap();
            let mut union = BTreeSet::new();
            let mut owners = BTreeMap::new();
            for (path, lock) in OWNERS {
                let (framework, refs) = project(files[path].as_str().unwrap()).unwrap();
                union.extend(refs.clone());
                owners.insert(lock, (framework, refs));
            }
            let versions = central(source, &union).unwrap();
            let mut counts = Vec::new();
            for (lock, (framework, refs)) in owners {
                let selected = refs
                    .into_iter()
                    .map(|package| (package.clone(), versions[&package].clone()))
                    .collect();
                let lock_source = files[lock].as_str().unwrap();
                let records = old_records(lock_source, &framework, &selected).unwrap();
                assert_eq!(render(&framework, &records).unwrap(), lock_source);
                counts.push(records.len());
            }
            assert_eq!(counts, [2, 1]);
        }
    }
}
