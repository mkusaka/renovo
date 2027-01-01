//! Closed canonical CPM project roster: one to eight project owners,
//! exact per-owner schema-2 direct locks and selected shared literal update.
//! Separate sealed local scope, never generic stage/publication authority.
use super::{
    Archive, Files, LockRow, PROPS, Receipt, Records, archive_matches, central, old_records,
    project, render, stable, valid_hash,
};
use crate::{Group, providers, unique_json};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid canonical NuGet central package roster transaction";
const MAX_OWNERS: usize = 8;
const MAX_FILES: usize = 2 * MAX_OWNERS + 1;

pub(crate) fn portable(path: &str) -> bool {
    super::super::relative(path)
        && path.split('/').count() <= 16
        && path.split('/').all(|part| {
            let lower = part.to_ascii_lowercase();
            let stem = lower.split('.').next().unwrap_or_default();
            !matches!(lower.as_str(), "bin" | "obj" | "packages" | ".nuget")
                && !matches!(stem, "con" | "prn" | "aux" | "nul")
                && !["com", "lpt"].iter().any(|prefix| {
                    stem.strip_prefix(*prefix).is_some_and(|last| {
                        last.len() == 1 && matches!(last.as_bytes()[0], b'1'..=b'9')
                    })
                })
        })
}

/// Derive each default owner lock from the exact project directory. No
/// custom names, alternate project types, central-shadowing or same-dir
/// multiple projects can participate in this initial canonical mode.
pub(super) fn owner_paths(files: &Files) -> Result<BTreeMap<String, String>, &'static str> {
    if !files.contains_key(PROPS) || !(3..=MAX_FILES).contains(&files.len()) {
        return Err(BAD);
    }
    let mut keys = BTreeMap::<String, &str>::new();
    for path in files.keys() {
        if !portable(path)
            || path.rsplit_once('/').is_some_and(|(directory, _)| {
                directory.split('/').any(|part| {
                    let name = part.to_ascii_lowercase();
                    [".props", ".targets", ".csproj", ".lock.json"]
                        .iter()
                        .any(|suffix| name.ends_with(*suffix))
                })
            })
        {
            return Err(BAD);
        }
        for end in path
            .match_indices('/')
            .map(|(end, _)| end)
            .chain(std::iter::once(path.len()))
        {
            let prefix = &path[..end];
            if end != path.len() && files.contains_key(prefix) {
                return Err(BAD);
            }
            if keys
                .insert(prefix.to_ascii_lowercase(), prefix)
                .is_some_and(|prior| prior != prefix)
            {
                return Err(BAD);
            }
        }
    }
    let mut expected = BTreeSet::from([PROPS.to_owned()]);
    let mut owners = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    for path in files.keys() {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
        if !name
            .strip_suffix(".csproj")
            .is_some_and(|stem| !stem.is_empty())
        {
            continue;
        }
        if !dirs.insert(dir) || owners.len() >= MAX_OWNERS {
            return Err(BAD);
        }
        let lock = if dir.is_empty() {
            "packages.lock.json".to_owned()
        } else {
            format!("{dir}/packages.lock.json")
        };
        if !files.contains_key(&lock)
            || !expected.insert(path.clone())
            || !expected.insert(lock.clone())
        {
            return Err(BAD);
        }
        owners.insert(path.clone(), lock);
    }
    if owners.is_empty()
        || expected.len() != 2 * owners.len() + 1
        || files.keys().any(|path| !expected.contains(path))
        || files.len() != expected.len()
    {
        return Err(BAD);
    }
    Ok(owners)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "super::super::group")]
    group: Group,
    #[serde(deserialize_with = "super::super::files::<MAX_FILES, _>")]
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
    if req.revision != base || req.group.name != name || req.group.updates.len() != 1 {
        return Err(BAD);
    }
    let roster = owner_paths(&req.files)?;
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
    for (path, lock) in roster {
        let (framework, refs) = project(req.files.get(&path).ok_or(BAD)?).map_err(|_| BAD)?;
        if framework != "net10.0" {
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
    if !owners.values().any(|owner| owner.refs.contains(&dep.name)) {
        return Err(BAD);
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
        let records = old_records(req.files.get(lock).ok_or(BAD)?, &owner.framework, &selected)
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
        if !owner.refs.contains(&dep.name) {
            continue;
        }
        let (_, row) = owner
            .records
            .get_mut(&dep.name.to_ascii_lowercase())
            .ok_or(BAD)?;
        if row.content_hash == hash {
            return Err(BAD);
        }
        *row = LockRow::new(&update.next, hash.clone());
        changes.insert(
            lock,
            render(&owner.framework, &owner.records).map_err(|_| BAD)?,
        );
    }
    if !(2..=MAX_OWNERS + 1).contains(&changes.len())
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
        crate::git::create_nuget_cpm_roster_branch(base, &proposal)
            .map_err(|_| "canonical NuGet central package roster branch publication failed")?,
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
    crate::git::check_nuget_cpm_roster_stage(base, tree, commit, &proposal)
        .map_err(|_| "canonical NuGet central package roster reviewed local stage check failed")?;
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
    crate::git::restore_nuget_cpm_roster(base, tree, commit, &proposal)
        .map_err(|_| "canonical NuGet central package roster restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIXTURE: &str =
        include_str!("../../../../fixtures/nuget-cpm-source/roster-sdk-10.0.405.reference.json");

    #[test]
    fn canonical_owner_paths_cover_actual_root_and_nested_paths() {
        let fixture = serde_json::from_str::<serde_json::Value>(FIXTURE).unwrap();
        let files: Files = serde_json::from_value(fixture["before"].clone()).unwrap();
        let owners = owner_paths(&files).unwrap();
        assert_eq!(owners.len(), 3);
        assert_eq!(owners["RootApp.csproj"], "packages.lock.json");
        assert_eq!(
            owners["src/service/Service.csproj"],
            "src/service/packages.lock.json"
        );
        assert_eq!(
            owners["tools/trace/Trace.csproj"],
            "tools/trace/packages.lock.json"
        );
        let mut missing = files.clone();
        missing.remove("tools/trace/packages.lock.json");
        assert!(owner_paths(&missing).is_err());
        let mut second = files.clone();
        second.insert("Another.csproj".into(), String::new());
        assert!(owner_paths(&second).is_err());
        let mut alias = files.clone();
        alias.insert("SRC/service/Service.csproj".into(), String::new());
        assert!(owner_paths(&alias).is_err());
        let mut extra = files.clone();
        extra.insert("src/service/Directory.Packages.props".into(), String::new());
        assert!(owner_paths(&extra).is_err());
        let make = |count: usize| {
            let mut roster = Files::from([(PROPS.into(), String::new())]);
            for n in 0..count {
                roster.insert(format!("p{n}/Project.csproj"), String::new());
                roster.insert(format!("p{n}/packages.lock.json"), String::new());
            }
            roster
        };
        assert_eq!(owner_paths(&make(1)).unwrap().len(), 1);
        assert_eq!(owner_paths(&make(8)).unwrap().len(), 8);
        assert!(owner_paths(&make(9)).is_err());
    }
}
