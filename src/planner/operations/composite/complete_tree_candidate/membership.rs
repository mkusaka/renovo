//! Ordered original complete-tree source branch membership. Exact observed
//! mixed lanes and equal distinct occurrences are not arbitrary authority.
use super::super::groups;
use super::Proposal;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub(in crate::planner::operations::composite) struct Branch {
    pub(in crate::planner::operations::composite) name: String,
    group: Option<String>,
    slug: Option<String>,
    auto: bool,
    platform: bool,
    mode: groups::MergeType,
    minimum_group_size: usize,
    pending: bool,
    pub(in crate::planner::operations::composite) member_indices: Vec<usize>,
    node_runtime_constraint: Option<String>,
    pub(in crate::planner::operations::composite) finite_membership_complete: bool,
    merge_authorized: bool,
    executable: bool,
}
impl Branch {
    pub(in crate::planner::operations::composite) fn source_pending(&self) -> bool {
        self.pending
    }

    pub(in crate::planner::operations::composite) fn display_group_name(&self) -> Option<&str> {
        self.group.as_deref()
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Drop {
    branch: String,
    reason: &'static str,
    winner_index: Option<usize>,
    discard_index: usize,
}
fn equivalent(a: &Proposal, b: &Proposal) -> bool {
    a.manager == b.manager
        && a.dep_type == b.dep_type
        && a.datasource == b.datasource
        && a.kind == b.kind
        && a.release == b.release
        && a.current_version == b.current_version
        && a.current_digest == b.current_digest
        && a.value == b.value
        && a.digest == b.digest
        && a.new_name == b.new_name
        && a.pending == b.pending
        && a.pending_versions == b.pending_versions
        && a.source_group_name == b.source_group_name
        && a.source_group_slug == b.source_group_slug
}
fn same_group(a: &Proposal, b: &Proposal) -> bool {
    a.source_group_name.is_some()
        && a.source_group_name == b.source_group_name
        && a.source_group_slug.is_some()
        && a.source_group_slug == b.source_group_slug
}
fn known_first_wins(a: &Proposal, b: &Proposal) -> bool {
    a.manager == b.manager
        && a.dep_type == b.dep_type
        && a.datasource == b.datasource
        && a.occurrence_ordinal.is_some()
        && a.occurrence_ordinal == b.occurrence_ordinal
        && same_group(a, b)
        && a.value.as_deref().is_some_and(|v| !v.is_empty())
        && a.value != b.value
        && ((a.manager == "npm"
            && a.dep_type.as_deref() == Some("devDependencies")
            && a.kind == "pin"
            && matches!(b.kind, "patch" | "minor"))
            || (a.manager == "github-actions"
                && matches!(a.kind, "patch" | "minor")
                && matches!(b.kind, "digest" | "pinDigest")))
}
fn known_equal_occurrences(a: &Proposal, b: &Proposal) -> bool {
    equivalent(a, b)
        && a.manager == "github-actions"
        && a.datasource.as_deref() == Some("github-tags")
        && a.name.as_deref() == Some("actions/checkout")
        && a.file == ".github/workflows/workflow-lint.yml"
        && a.file == b.file
        && a.occurrence_ordinal.is_some()
        && b.occurrence_ordinal.is_some()
        && a.occurrence_ordinal != b.occurrence_ordinal
        && a.native_literal_offset.is_some()
        && b.native_literal_offset.is_some()
        && a.native_literal_offset != b.native_literal_offset
}
fn node_member(p: &Proposal) -> bool {
    p.name.as_deref() == Some("node")
        && (p.manager == "nodenv" || p.manager == "npm" && p.dep_type.as_deref() == Some("engines"))
}
fn same_named_target(rows: &[Proposal], kept: &[usize]) -> bool {
    let first = &rows[kept[0]];
    first.manager == "github-actions"
        && first.name.is_some()
        && first.datasource.as_deref() == Some("github-tags")
        && kept.iter().all(|&i| {
            let p = &rows[i];
            equivalent(first, p) && p.source_group_name.is_none() && p.source_group_slug.is_none()
        })
}
fn mixed_scope_allowed(name: &str, rows: &[Proposal], kept: &[usize]) -> bool {
    let managers = kept
        .iter()
        .map(|&i| rows[i].manager)
        .collect::<BTreeSet<_>>();
    if managers.len() > 1 {
        return match name {
            "renovate/pin-dependencies" => kept.iter().all(|&i| {
                let p = &rows[i];
                (p.manager == "npm"
                    && p.kind == "pin"
                    && p.dep_type.as_deref() == Some("devDependencies"))
                    || (p.manager == "github-actions"
                        && p.name.as_deref() == Some("actions/checkout")
                        && p.kind == "pinDigest"
                        && p.file == ".github/workflows/build.yml")
            }),
            "renovate/all-minor-patch" => kept.iter().all(|&i| {
                let p = &rows[i];
                matches!(p.kind, "patch" | "minor")
                    && (p.manager == "npm" || p.manager == "nodenv" && p.file == ".node-version")
            }),
            _ => false,
        };
    }
    let datasources = kept
        .iter()
        .map(|&i| rows[i].datasource.as_deref())
        .collect::<BTreeSet<_>>();
    if datasources.len() > 1 {
        if managers.contains("github-actions") {
            return name == "renovate/github-actions-non-major-updates"
                && kept.iter().all(|&i| {
                    let p = &rows[i];
                    p.datasource.as_deref() == Some("github-tags")
                        || p.datasource.as_deref() == Some("docker")
                            && p.name.as_deref() == Some("ghcr.io/zizmorcore/zizmor")
                            && p.file == ".github/workflows/workflow-lint.yml"
                            && p.dep_type.as_deref() == Some("uses-with")
                });
        }
        // Root npm candidate groups with distinct source datasources are
        // not generalized. Only separately reviewed mixed lane cases enter.
        return false;
    }
    true
}
fn maintenance_group(name: &str, rows: &[Proposal], kept: &[usize]) -> bool {
    name == "renovate/lock-file-maintenance"
        && kept.len() <= 2
        && kept.iter().all(|&i| {
            let p = &rows[i];
            p.manager == "npm"
                && p.kind == "lockFileMaintenance"
                && p.name.is_none()
                && p.value.is_none()
                && p.occurrence_ordinal.is_none()
                && matches!(p.file.as_str(), "package.json" | "pnpm-workspace.yaml")
        })
        && kept
            .iter()
            .map(|&i| rows[i].file.as_str())
            .collect::<BTreeSet<_>>()
            .len()
            == kept.len()
}

pub(super) fn evaluate(rows: &[Proposal]) -> (Vec<Branch>, Vec<Drop>, bool) {
    let mut positions = BTreeMap::new();
    let mut groups = Vec::<(String, Vec<usize>)>::new();
    for (i, p) in rows.iter().enumerate() {
        let name = p.source_branch_name.clone();
        let pos = *positions.entry(name.clone()).or_insert_with(|| {
            groups.push((name, vec![]));
            groups.len() - 1
        });
        groups[pos].1.push(i);
    }
    let mut branches = vec![];
    let mut drops = vec![];
    let mut complete = true;
    for (name, indices) in groups {
        let mut finite = !name.is_empty() && mixed_scope_allowed(&name, rows, &indices);
        let mut seen = BTreeMap::new();
        let mut occurrence_keys = BTreeSet::new();
        let mut kept = vec![];
        for i in indices {
            let p = &rows[i];
            let source_occurrence = (
                p.manager,
                p.file.as_str(),
                p.occurrence_ordinal,
                p.kind,
                p.release.as_deref(),
                p.value.as_deref(),
                p.digest.as_deref(),
            );
            if !occurrence_keys.insert(source_occurrence) {
                finite = false;
                drops.push(Drop {
                    branch: name.clone(),
                    reason: "held_duplicate_occurrence_proposal",
                    winner_index: None,
                    discard_index: i,
                });
                continue;
            }
            let identity = (
                p.file.as_str(),
                p.name.as_deref(),
                p.current_value.as_deref(),
            );
            if let Some(&winner) = seen.get(&identity) {
                let prior = &rows[winner];
                if known_first_wins(prior, p) {
                    drops.push(Drop {
                        branch: name.clone(),
                        reason: "first_declaration_value_collision",
                        winner_index: Some(winner),
                        discard_index: i,
                    });
                    continue;
                }
                if !known_equal_occurrences(prior, p) {
                    finite = false;
                    drops.push(Drop {
                        branch: name.clone(),
                        reason: "held_unsupported_identity_collision",
                        winner_index: Some(winner),
                        discard_index: i,
                    });
                    continue;
                }
            }
            seen.insert(identity, i);
            kept.push(i);
        }
        let pending = kept.iter().all(|&i| rows[i].pending);
        kept.retain(|&i| {
            let retain = pending || !rows[i].pending;
            if !retain {
                drops.push(Drop {
                    branch: name.clone(),
                    reason: "pending_member_in_ready_branch",
                    winner_index: None,
                    discard_index: i,
                });
            }
            retain
        });
        kept.reverse();
        kept.sort_by(|&a, &b| rows[a].name.cmp(&rows[b].name));
        let Some(&first_index) = kept.first() else {
            complete = false;
            continue;
        };
        let first = &rows[first_index];
        finite &= kept.iter().all(|&i| rows[i].replace_position.is_none());
        finite &= mixed_scope_allowed(&name, rows, &kept);
        if kept.len() > 1 {
            finite &= maintenance_group(&name, rows, &kept)
                || same_named_target(rows, &kept)
                || (first.source_group_name.is_some()
                    && first.source_group_slug.is_some()
                    && kept.iter().all(|&i| same_group(first, &rows[i])));
        }
        let display_group = kept
            .iter()
            .map(|&i| rows[i].name.as_deref())
            .collect::<BTreeSet<_>>()
            .len()
            > 1
            || kept
                .iter()
                .map(|&i| rows[i].release.as_deref())
                .collect::<BTreeSet<_>>()
                .len()
                > 1;
        let node_values = kept
            .iter()
            .filter_map(|&i| node_member(&rows[i]).then_some(rows[i].value.as_deref()))
            .collect::<BTreeSet<_>>();
        finite &= node_values.len() <= 1 && !node_values.contains(&None);
        let node_runtime_constraint = if finite {
            node_values.into_iter().next().flatten().map(str::to_owned)
        } else {
            None
        };
        let auto = kept.iter().all(|&i| rows[i].source_automerge);
        complete &= finite;
        branches.push(Branch {
            name,
            group: display_group
                .then(|| first.source_group_name.clone())
                .flatten(),
            slug: first.source_group_slug.clone(),
            auto,
            platform: first.source_platform_automerge,
            mode: first.source_automerge_type,
            minimum_group_size: first.source_minimum_group_size,
            pending,
            member_indices: kept,
            node_runtime_constraint,
            finite_membership_complete: finite,
            merge_authorized: false,
            executable: false,
        });
    }
    (branches, drops, complete)
}
