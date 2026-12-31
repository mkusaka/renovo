//! Aggregate proposed changes by lock owner without authorizing shared execution.
use super::{Graph, Workspace, at, directory, discover};
use crate::{Group, lockfile::yarn::workspace as yarn};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    SharedResolutionDisabled,
    MissingBaseLock,
    UnverifiedPnpmImporters,
    UnverifiedYarnWorkspace,
    UnsupportedYarnBerry,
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

pub(super) const NPM_LOCKS: &[&str] = &[
    "npm-shrinkwrap.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];

pub(super) const PNPM_MARKERS: [&str; 2] = ["pnpm-workspace.yaml", "pnpm-workspace.yml"];

// A single Yarn or Bun lock identifies a workspace artifact without
// changing how each manifest's provider or execution manager is selected.
// npm reads shrinkwrap ahead of package-lock. Other formats remain
// conflicting inputs and shared execution stays disabled.
pub(super) fn node_lock(files: &Files, root: &str) -> (&'static str, &'static str) {
    let mut observed = NPM_LOCKS
        .iter()
        .copied()
        .filter(|name| files.contains_key(&at(root, name)));
    match (observed.next(), observed.next()) {
        (Some("npm-shrinkwrap.json"), _) => ("npm", "npm-shrinkwrap.json"),
        (Some("yarn.lock"), None) => ("yarn", "yarn.lock"),
        (Some("bun.lock"), None) => ("bun", "bun.lock"),
        (Some("bun.lockb"), None) => ("bun", "bun.lockb"),
        _ => ("npm", "package-lock.json"),
    }
}

fn is_pnpm_marker(name: &str) -> bool {
    PNPM_MARKERS
        .iter()
        .any(|marker| name.eq_ignore_ascii_case(marker))
}

fn pnpm_roots(files: &Files) -> BTreeSet<&str> {
    files
        .keys()
        .filter(|file| {
            let name = file.rsplit('/').next().unwrap_or_default();
            is_pnpm_marker(name)
        })
        .map(|file| directory(file))
        .collect()
}

// Nearest observed marker, including case variants. An unsupported marker
// must prevent a fallback to a sibling standalone lock.
pub(crate) struct PnpmAgeInputs<'a> {
    markers: BTreeMap<&'a str, Vec<&'a str>>,
    node_locks: BTreeMap<&'a str, Vec<&'a str>>,
    manifest_aliases: BTreeSet<&'a str>,
}

impl<'a> PnpmAgeInputs<'a> {
    pub(crate) fn new(files: &'a Files) -> Self {
        let mut inputs = Self {
            markers: BTreeMap::new(),
            node_locks: BTreeMap::new(),
            manifest_aliases: BTreeSet::new(),
        };
        for path in files.keys() {
            let name = path.rsplit('/').next().unwrap_or_default();
            if is_pnpm_marker(name) {
                inputs
                    .markers
                    .entry(directory(path))
                    .or_default()
                    .push(path);
            } else if lock_manager(name) == Some("npm") {
                inputs
                    .node_locks
                    .entry(directory(path))
                    .or_default()
                    .push(path);
            } else if name != "package.json" && name.eq_ignore_ascii_case("package.json") {
                inputs.manifest_aliases.insert(directory(path));
            }
        }
        inputs
    }

    pub(crate) fn root(&self, manifest: &str) -> Option<&'a str> {
        ancestors(manifest)
            .filter_map(|dir| self.markers.get_key_value(dir).map(|(&key, _)| key))
            .last()
    }

    pub(crate) fn verified(&self, owner: &Workspace) -> bool {
        let mut conflicts = BTreeSet::new();
        if marker_conflicts(owner, &self.markers, &mut conflicts, &mut 4_000_000).is_err()
            || !conflicts.is_empty()
        {
            return false;
        }
        std::iter::once(&owner.manifest)
            .chain(&owner.members)
            .all(|path| {
                ancestors(path).all(|dir| {
                    self.node_locks
                        .get(dir)
                        .is_none_or(|locks| locks.as_slice() == [owner.lockfile.as_str()])
                })
            })
    }

    pub(crate) fn nested_standalone_inputs(&self, manifest: &str, lockfile: &str) -> bool {
        let directory = directory(manifest);
        self.root(manifest).is_none()
            && self
                .node_locks
                .get(directory)
                .is_some_and(|locks| locks.as_slice() == [lockfile])
            && ancestors(manifest).all(|dir| {
                !self.manifest_aliases.contains(dir)
                    && (dir == directory || !self.node_locks.contains_key(dir))
            })
    }
}

fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    std::iter::once(".").chain(path.match_indices('/').map(move |(i, _)| &path[..i]))
}

#[derive(Default)]
struct Pending<'a> {
    groups: BTreeMap<&'a str, BTreeSet<&'a str>>,
    conflicts: BTreeSet<String>,
}

fn marker_dirs(workspace: &Workspace, present: impl Fn(&str) -> bool) -> BTreeSet<&str> {
    let mut matches = BTreeSet::new();
    if present(".") {
        matches.insert(".");
    }
    // Siblings in the sorted inventory share every ancestor above their
    // first common directory. Stop there without caching all path prefixes.
    let mut previous = "";
    for source in std::iter::once(&workspace.manifest).chain(&workspace.members) {
        let mut path = source.as_str();
        while let Some((dir, _)) = path.rsplit_once('/') {
            if previous
                .strip_prefix(dir)
                .is_some_and(|tail| tail.starts_with('/'))
            {
                break;
            }
            if present(dir) {
                matches.insert(dir);
            }
            path = dir;
        }
        previous = source;
    }
    matches
}

fn marker_conflicts(
    w: &Workspace,
    pnpm: &BTreeMap<&str, Vec<&str>>,
    conflicts: &mut BTreeSet<String>,
    remaining: &mut usize,
) -> Result<(), String> {
    if w.manager == "cargo" || pnpm.is_empty() {
        return Ok(());
    }
    // Keep original paths for diagnostics. Only the canonical spelling
    // can own a pnpm workspace, regardless of the host filesystem.
    for dir in marker_dirs(w, |dir| pnpm.contains_key(dir)) {
        for &marker in &pnpm[dir] {
            let name = marker.rsplit('/').next().unwrap_or_default();
            if w.manager == "pnpm" && dir == w.root && name == "pnpm-workspace.yaml" {
                continue;
            }
            // Unlike the two canonical names, case variants can multiply
            // across many owners. Charge before copying each variant.
            if !PNPM_MARKERS.contains(&name) {
                *remaining = remaining
                    .checked_sub(marker.len() + 1)
                    .ok_or("workspace marker budget exceeded")?;
            }
            conflicts.insert(marker.to_owned());
        }
    }
    Ok(())
}

fn lock_manager(name: &str) -> Option<&'static str> {
    match name {
        name if name.eq_ignore_ascii_case("Cargo.lock") => Some("cargo"),
        name if super::node_lock_name(name).is_some() => Some("npm"),
        _ => None,
    }
}

// Index a manager and directory once. A direct edit of a workspace
// lock (including a competing format) affects the same owner as its
// manifest, even when the update came from a custom manager.
fn scope(path: &str) -> Option<(&str, &'static str)> {
    let name = path.rsplit('/').next()?;
    let manager = match name {
        "Cargo.toml" => "cargo",
        "package.json" => "npm",
        name if is_pnpm_marker(name) => "npm",
        _ => lock_manager(name)?,
    };
    Some((directory(path), manager))
}

fn owners(graph: &Graph) -> BTreeMap<(&str, &'static str), usize> {
    graph
        .workspaces
        .iter()
        .enumerate()
        .flat_map(|(index, w)| {
            let manager = match w.manager {
                "cargo" => "cargo",
                _ => "npm",
            };
            std::iter::once(&w.manifest)
                .chain(&w.members)
                .map(move |path| ((directory(path), manager), index))
        })
        .collect()
}

/// Compute a deterministic input list per proposed group and shared lock.
/// Neither the listing nor the presence of a base lock enables regeneration.
pub fn discover_for_plan(files: &Files, groups: &[Group]) -> Result<Graph, String> {
    attach(discover(files)?, files, groups)
}

pub(crate) fn attach(mut graph: Graph, files: &Files, groups: &[Group]) -> Result<Graph, String> {
    if graph.workspaces.is_empty() || groups.is_empty() {
        return Ok(graph);
    }
    let owners = owners(&graph);
    let mut changes = BTreeMap::<usize, Pending<'_>>::new();
    let mut markers = BTreeMap::<&str, BTreeSet<(&str, &str)>>::new();
    let mut names = BTreeSet::new();
    for group in groups {
        if group.name.trim().is_empty() || !names.insert(group.name.as_str()) {
            return Err("ambiguous workspace group".into());
        }
        for update in &group.updates {
            let path = update.dep.file.as_str();
            let name = path.rsplit('/').next().unwrap_or_default();
            if is_pnpm_marker(name) {
                markers
                    .entry(directory(path))
                    .or_default()
                    .insert((&group.name, path));
            } else if let Some(index) = scope(path).and_then(|key| owners.get(&key)) {
                changes
                    .entry(*index)
                    .or_default()
                    .groups
                    .entry(&group.name)
                    .or_default()
                    .insert(path);
            }
        }
    }
    // Catalog edits can affect several owners or sit between one owner
    // and its member. Charge each distinct propagated group/path pair.
    let mut remaining = 4_000_000usize;
    if !markers.is_empty() {
        for (index, workspace) in graph.workspaces.iter().enumerate() {
            if workspace.manager == "cargo" {
                continue;
            }
            for dir in marker_dirs(workspace, |key| markers.contains_key(key)) {
                for &(group, path) in &markers[dir] {
                    remaining = remaining
                        .checked_sub(group.len() + path.len() + 1)
                        .ok_or("workspace marker budget exceeded")?;
                    changes
                        .entry(index)
                        .or_default()
                        .groups
                        .entry(group)
                        .or_default()
                        .insert(path);
                }
            }
        }
    }
    if changes.is_empty() {
        return Ok(graph);
    }
    // Visit actual lock inputs once instead of allocating a speculative
    // path for each supported format in every member directory.
    let mut pnpm = BTreeMap::<&str, Vec<&str>>::new();
    for path in files.keys() {
        let name = path.rsplit('/').next().unwrap_or_default();
        if is_pnpm_marker(name) {
            pnpm.entry(directory(path)).or_default().push(path);
        } else if let Some(manager) = lock_manager(name)
            && let Some(&index) = owners.get(&(directory(path), manager))
            && *path != graph.workspaces[index].lockfile
            && let Some(pending) = changes.get_mut(&index)
        {
            pending.conflicts.insert(path.clone());
        }
    }
    for (index, pending) in changes {
        let owner = &mut graph.workspaces[index];
        let mut conflicts = pending.conflicts;
        marker_conflicts(owner, &pnpm, &mut conflicts, &mut remaining)?;
        let mut blockers = vec![Blocker::SharedResolutionDisabled];
        match files.get(&owner.lockfile) {
            None => blockers.push(Blocker::MissingBaseLock),
            Some(lock) if owner.manager == "yarn" => {
                if yarn::berry(lock) {
                    blockers.push(Blocker::UnsupportedYarnBerry);
                } else if yarn::matches(owner, files, lock).is_none() {
                    blockers.push(Blocker::UnverifiedYarnWorkspace);
                }
            }
            Some(lock)
                if owner.manager == "pnpm"
                    && !super::pnpm::importers::matches(owner, files, lock) =>
            {
                blockers.push(Blocker::UnverifiedPnpmImporters)
            }
            _ => {}
        }
        if !graph.warnings.is_empty() {
            blockers.push(Blocker::IncompleteMembership);
        }
        if !conflicts.is_empty() {
            blockers.push(Blocker::ConflictingLocks);
        }
        let affected_groups = pending
            .groups
            .into_iter()
            .map(|(g, paths)| (g.to_owned(), paths.into_iter().map(str::to_owned).collect()))
            .collect();
        owner.shared_lock = Some(SharedLock {
            affected_groups,
            conflicts: conflicts.into_iter().collect(),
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
    paths: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    let graph = discover(files)?;
    let owners = owners(&graph);
    // Git leaf verification rejects pnpm workspace files. Apply the same
    // restriction to in-memory jobs, including nested packages, without
    // parsing YAML or guessing which workspace patterns a resolver uses.
    let roots = pnpm_roots(files);
    let shared = |path: &str| {
        let Some(key) = scope(path) else {
            return false;
        };
        if owners.contains_key(&key) {
            return true;
        }
        key.1 == "npm" && !roots.is_empty() && ancestors(path).any(|dir| roots.contains(dir))
    };
    let mut targets = super::NpmTargets::default();
    for path in paths {
        if shared(path) {
            return Err("shared or incomplete workspace locks are unsupported".into());
        }
        targets.add(path);
    }
    if !graph.warnings.is_empty() {
        return Err("shared or incomplete workspace locks are unsupported".into());
    }
    targets.for_npm().check(files)
}

#[cfg(test)]
mod tests {
    use super::{Workspace, ancestors, marker_conflicts, marker_dirs};
    use std::{
        cell::Cell,
        collections::{BTreeMap, BTreeSet},
    };

    #[test]
    fn case_variants_are_charged_once_per_owner_before_copying() {
        let owner = Workspace {
            manager: "pnpm",
            manifest: "pnpm-workspace.yaml".into(),
            root: ".".into(),
            lockfile: "pnpm-lock.yaml".into(),
            members: vec!["a/package.json".into(), "b/package.json".into()],
            shared_lock: None,
        };
        let variant = "PNPM-workspace.yaml";
        let markers = BTreeMap::from([(".", vec!["pnpm-workspace.yaml", variant])]);
        let mut remaining = variant.len() + 1;
        let mut conflicts = BTreeSet::new();
        marker_conflicts(&owner, &markers, &mut conflicts, &mut remaining).unwrap();
        assert_eq!(conflicts, BTreeSet::from([variant.to_owned()]));
        assert_eq!(remaining, 0);
        conflicts.clear();
        assert!(marker_conflicts(&owner, &markers, &mut conflicts, &mut remaining).is_err());
        assert!(conflicts.is_empty());
    }

    #[test]
    fn marker_search_reuses_shared_ancestors_and_checks_component_boundaries() {
        let root = "d/".repeat(160);
        let mut owner = Workspace {
            manager: "pnpm",
            manifest: format!("{root}pnpm-workspace.yaml"),
            root: root.trim_end_matches('/').into(),
            lockfile: format!("{root}pnpm-lock.yaml"),
            members: (0..1000)
                .map(|i| format!("{root}apps/{i:04}/package.json"))
                .collect(),
            shared_lock: None,
        };
        let count = Cell::new(0);
        let markers = marker_dirs(&owner, |dir| {
            count.set(count.get() + 1);
            dir == "." || dir == owner.root.as_str()
        });
        assert_eq!(count.get(), 1162);
        assert_eq!(markers, BTreeSet::from([".", owner.root.as_str()]));

        // A sibling with a common byte prefix may not share the directory.
        owner.members = [
            "app/u-extra/package.json",
            "app/u/a/package.json",
            "app/u/package.json",
            "app/u/sub/package.json",
            "app/ui/package.json",
            "app/na\u{ef}ve/package.json",
        ]
        .map(str::to_owned)
        .into();
        let expected: BTreeSet<_> = std::iter::once(&owner.manifest)
            .chain(&owner.members)
            .flat_map(|path| ancestors(path))
            .collect();
        assert_eq!(marker_dirs(&owner, |_| true), expected);
    }
}
