//! Compare the importer names only. Package resolution and shared lock writes
//! remain outside the diagnostic planner.
use super::super::{Workspace, directory};
use crate::lockfile::pnpm::pins::project_document;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Tool<'a> {
    #[serde(rename = "packageManager")]
    version: &'a str,
}

pub(in crate::workspace) fn matches(
    owner: &Workspace,
    files: &BTreeMap<String, String>,
    lock: &str,
) -> bool {
    if lock.len() > 8 * 1024 * 1024 {
        return false;
    }
    // A single-document lock never needs a second manifest read. A
    // separate tool document must match the root package manager exactly.
    let tool = || {
        let manifest = files.get(&owner.manifest)?;
        let manager: Tool<'_> = serde_json::from_str(manifest).ok()?;
        Some(manager.version)
    };
    let Some(project) = project_document(lock, tool) else {
        return false;
    };
    let mut expected = BTreeSet::new();
    if owner.manifest.rsplit('/').next() == Some("package.json") {
        expected.insert(".");
    }
    for member in &owner.members {
        let path = directory(member);
        let relative = if owner.root == "." {
            path
        } else {
            let Some(relative) = path
                .strip_prefix(&owner.root)
                .and_then(|s| s.strip_prefix('/'))
            else {
                return false;
            };
            relative
        };
        expected.insert(relative);
    }
    inventory(project, expected).is_some()
}

// A key with an empty map is a complete importer. A key with a block
// must have a body. Only the two-space keys affect membership.
fn inventory(project: &str, mut expected: BTreeSet<&str>) -> Option<()> {
    let mut lines = project.lines().filter(|line| !line.is_empty()).peekable();
    if !matches!(
        lines.next()?,
        "lockfileVersion: '9.0'" | "lockfileVersion: \"9.0\""
    ) {
        return None;
    }
    let mut seen = BTreeSet::new();
    while let Some(section) = lines.next() {
        if !matches!(
            section,
            "settings:" | "catalogs:" | "importers:" | "packages:" | "snapshots:"
        ) || !seen.insert(section)
        {
            return None;
        }
        while let Some(row) = lines.next_if(|line| line.starts_with("  ")) {
            if section != "importers:" {
                continue;
            }
            let entry = &row[2..];
            let (key, block) = if let Some(key) = entry.strip_suffix(": {}") {
                (key, false)
            } else {
                (entry.strip_suffix(':')?, true)
            };
            let path = match key.chars().next()? {
                q @ ('\'' | '"') => key.strip_prefix(q)?.strip_suffix(q)?,
                _ => key,
            };
            if !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-/@+".contains(&b))
                || !expected.remove(path)
            {
                return None;
            }
            if block {
                lines.next_if(|line| line.starts_with("    "))?;
                while lines.next_if(|line| line.starts_with("    ")).is_some() {}
            }
        }
    }
    (seen.contains("importers:") && expected.is_empty()).then_some(())
}
