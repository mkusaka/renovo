//! Aggregate proposed changes by lock owner without authorizing shared execution.
use super::{Graph, Workspace, at, directory, discover};
use crate::Group;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    SharedResolutionDisabled,
    MissingBaseLock,
    IncompleteMembership,
    ConflictingLocks,
}

/// One lock owner. Each group remains a separate proposed transaction.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SharedLock {
    pub affected_groups: BTreeMap<String, Vec<String>>,
    pub conflicts: Vec<String>,
    pub blockers: Vec<Blocker>,
}

type Files = BTreeMap<String, String>;

fn conflicts(files: &Files, w: &Workspace) -> Vec<String> {
    let mut conflicts = BTreeSet::new();
    for source in std::iter::once(&w.manifest).chain(&w.members) {
        let dir = directory(source);
        let names: &[&str] = if w.manager == "npm" {
            &[
                "package-lock.json",
                "npm-shrinkwrap.json",
                "pnpm-lock.yaml",
                "pnpm-workspace.yaml",
                "pnpm-workspace.yml",
                "yarn.lock",
                "bun.lock",
                "bun.lockb",
            ]
        } else {
            &["Cargo.lock"]
        };
        for name in names {
            let path = at(dir, name);
            if path != w.lockfile && files.contains_key(&path) {
                conflicts.insert(path);
            }
        }
    }
    conflicts.into_iter().collect()
}

fn owners(graph: &Graph) -> BTreeMap<&str, usize> {
    graph
        .workspaces
        .iter()
        .enumerate()
        .flat_map(|(index, w)| {
            std::iter::once(&w.manifest)
                .chain(&w.members)
                .map(move |path| (path.as_str(), index))
        })
        .collect()
}

/// Compute a deterministic manifest list per proposed group and shared lock.
/// Neither the listing nor the presence of a base lock enables regeneration.
pub fn discover_for_plan(files: &Files, groups: &[Group]) -> Result<Graph, String> {
    let mut graph = discover(files)?;
    if graph.workspaces.is_empty() {
        return Ok(graph);
    }
    let owners = owners(&graph);
    let mut changes = BTreeMap::<usize, BTreeMap<&str, BTreeSet<&str>>>::new();
    let mut names = BTreeSet::new();
    for group in groups {
        if group.name.trim().is_empty() || !names.insert(group.name.as_str()) {
            return Err("ambiguous workspace group".into());
        }
        for update in &group.updates {
            let path = update.dep.file.as_str();
            if let Some(index) = owners.get(path) {
                changes
                    .entry(*index)
                    .or_default()
                    .entry(&group.name)
                    .or_default()
                    .insert(path);
            }
        }
    }
    for (index, groups) in changes {
        let owner = &mut graph.workspaces[index];
        let conflicts = conflicts(files, owner);
        let mut blockers = vec![Blocker::SharedResolutionDisabled];
        if !files.contains_key(&owner.lockfile) {
            blockers.push(Blocker::MissingBaseLock);
        }
        if !graph.warnings.is_empty() {
            blockers.push(Blocker::IncompleteMembership);
        }
        if !conflicts.is_empty() {
            blockers.push(Blocker::ConflictingLocks);
        }
        let affected_groups = groups
            .into_iter()
            .map(|(g, paths)| (g.to_owned(), paths.into_iter().map(str::to_owned).collect()))
            .collect();
        owner.shared_lock = Some(SharedLock {
            affected_groups,
            conflicts,
            blockers,
        });
    }
    Ok(graph)
}

/// Reject known shared, ambiguous or incomplete workspace membership before
/// single-manifest generation or validation. The caller must include every
/// ancestor manifest. An omitted root cannot be detected from a child alone.
pub fn ensure_independent<'a>(
    files: &Files,
    mut paths: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    let graph = discover(files)?;
    let owners = owners(&graph);
    // Git leaf verification rejects pnpm workspace files. Apply the same
    // restriction to in-memory jobs, including nested packages, without
    // parsing YAML or guessing which workspace patterns a resolver uses.
    let roots: BTreeSet<_> = files
        .keys()
        .filter(|file| {
            matches!(
                file.rsplit('/').next(),
                Some("pnpm-workspace.yaml" | "pnpm-workspace.yml")
            )
        })
        .map(|file| directory(file))
        .collect();
    let shared = |path: &str| {
        if owners.contains_key(path) {
            return true;
        }
        if roots.is_empty() || path.rsplit('/').next() != Some("package.json") {
            return false;
        }
        roots.contains(".")
            || path
                .match_indices('/')
                .any(|(i, _)| roots.contains(&path[..i]))
    };
    if !graph.warnings.is_empty() || paths.any(shared) {
        return Err("shared or incomplete workspace locks are unsupported".into());
    }
    Ok(())
}
