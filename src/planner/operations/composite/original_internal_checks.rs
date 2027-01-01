//! Sealed original ordinary app Group age observations from the existing
//! complete-tree candidate evaluator. A caller cannot supply pending flags.
use super::complete_tree_candidate;
use crate::{Dependency, Group, Update};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const DATA: &str = include_str!("original_internal_checks_data.json");
const DATA_SHA: &str = "b2785bb4dc65a3aee8668e0395d0a213fcb747fb1fdf43a888c29aca042d1131";
const SOURCE_SHA: &str = "271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859";
const RAW_SHA: &str = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9";

#[derive(Deserialize)]
struct Table {
    schema: u8,
    raw_fixture_sha256: String,
    source_branch_witness_sha256: String,
    scopes: Vec<Scope>,
}
#[derive(Deserialize)]
struct Scope {
    project: String,
    source_base: String,
    source_tree: String,
    local_base: String,
    config_sha256: String,
    trusted_sha256: String,
    all_ready_observation_sha256: String,
    mixed_age_observation_sha256: String,
    source_branch_count: usize,
    mixed_source_pending_count: usize,
    unrepresented_pending_branches: Vec<String>,
    pairs: Vec<Pair>,
}
#[derive(Deserialize)]
struct Pair {
    group: Group,
    all_ready_pending: bool,
    mixed_age_pending: bool,
}

fn table() -> Result<&'static [Scope], &'static str> {
    static TABLE: OnceLock<Result<Vec<Scope>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(DATA.as_bytes())) != DATA_SHA {
                return Err("invalid fixed internal checks source scope");
            }
            let table: Table = serde_json::from_str(DATA)
                .map_err(|_| "invalid fixed internal checks source scope")?;
            if table.schema != 1
                || table.raw_fixture_sha256 != RAW_SHA
                || table.source_branch_witness_sha256 != SOURCE_SHA
                || table.scopes.len() != 2
            {
                return Err("invalid fixed internal checks source scope");
            }
            Ok(table.scopes)
        })
        .as_ref()
        .map(Vec::as_slice)
        .map_err(|e| *e)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub(crate) status: &'static str,
    pub(crate) source_observation_sha256: Option<String>,
    pub(crate) source_branch_count: usize,
    pub(crate) source_pending_count: usize,
    pub(crate) represented_app_groups: usize,
    pub(crate) unrepresented_pending_branches: Vec<String>,
    pub(crate) actual_registry_verified: bool,
    pub(crate) executable: bool,
    pub(crate) complete_source_dashboard: bool,
}

pub(crate) struct Reviewed {
    pub(crate) summary: Summary,
    pairs: BTreeMap<String, (Group, bool)>,
}

impl Reviewed {
    pub(crate) fn pending_for(&self, group: &Group) -> Option<bool> {
        let (expected, pending) = self.pairs.get(&group.name)?;
        // Current runtime source scope is singleton ordinary npm app Group;
        // no reconstructed runtime/other-manager group or partial match.
        (expected == group).then_some(*pending)
    }

    pub(crate) fn unavailable(status: &'static str) -> Self {
        Self {
            summary: Summary {
                status,
                source_observation_sha256: None,
                source_branch_count: 0,
                source_pending_count: 0,
                represented_app_groups: 0,
                unrepresented_pending_branches: vec![],
                actual_registry_verified: false,
                executable: false,
                complete_source_dashboard: false,
            },
            pairs: BTreeMap::new(),
        }
    }
}

fn check(
    request: complete_tree_candidate::Request,
    local_base: &str,
    config_sha256: &str,
    expected_observation_sha256: &str,
) -> Result<Reviewed, &'static str> {
    // One ordinary candidate computation for the whole lifecycle snapshot.
    let report =
        complete_tree_candidate::inspect(request).map_err(|_| "source_candidate_unverified")?;
    if !report.finite_complete_tree_source_candidate_complete
        || report.observation_sha256 != expected_observation_sha256
    {
        return Err("source_candidate_unverified");
    }
    let scope = table()?
        .iter()
        .find(|scope| {
            scope.project == report.extraction.project
                && scope.source_base == report.extraction.commit
                && scope.source_tree == report.extraction.tree
                && scope.source_base == report.basis.base
                && scope.local_base == local_base
                && scope.config_sha256 == report.basis.config_sha256
                && scope.config_sha256 == config_sha256
                && scope.trusted_sha256 == report.trusted_sha256
        })
        .ok_or("source_candidate_scope_unavailable")?;
    let mixed = if report.observation_sha256 == scope.mixed_age_observation_sha256 {
        true
    } else if report.observation_sha256 == scope.all_ready_observation_sha256 {
        false
    } else {
        return Err("source_candidate_scope_unavailable");
    };
    if report.branches.len() != scope.source_branch_count {
        return Err("source_candidate_roster_unverified");
    }
    let source_pending: BTreeSet<_> = report
        .branches
        .iter()
        .filter(|b| b.source_pending())
        .map(|b| b.name.as_str())
        .collect();
    let mut expected_pending = BTreeSet::new();
    if mixed {
        expected_pending.extend(
            scope
                .pairs
                .iter()
                .filter(|p| p.mixed_age_pending)
                .map(|p| p.group.name.as_str()),
        );
        expected_pending.extend(
            scope
                .unrepresented_pending_branches
                .iter()
                .map(String::as_str),
        );
    }
    if source_pending != expected_pending
        || (mixed && source_pending.len() != scope.mixed_source_pending_count)
    {
        return Err("source_candidate_pending_roster_unverified");
    }
    let mut pairs = BTreeMap::new();
    for pair in &scope.pairs {
        let mut candidates = report.branches.iter().filter(|b| b.name == pair.group.name);
        let branch = candidates
            .next()
            .ok_or("source_candidate_group_unverified")?;
        if candidates.next().is_some() || !branch.finite_membership_complete {
            return Err("source_candidate_group_unverified");
        }
        let [member_index] = branch.member_indices.as_slice() else {
            return Err("source_candidate_group_unverified");
        };
        let p = report
            .flattened
            .get(*member_index)
            .ok_or("source_candidate_group_unverified")?;
        let pending = if mixed {
            pair.mixed_age_pending
        } else {
            pair.all_ready_pending
        };
        if p.manager != "npm"
            || p.datasource.as_deref() != Some("npm")
            || !matches!(
                p.dep_type.as_deref(),
                Some("dependencies" | "devDependencies")
            )
            || !matches!(p.kind, "major" | "minor" | "patch")
            || p.digest.is_some()
            || p.pending != pending
            || branch.source_pending() != pending
        {
            return Err("source_candidate_group_unverified");
        }
        let group = Group {
            name: branch.name.clone(),
            updates: vec![Update {
                dep: Dependency {
                    current: p
                        .current_value
                        .clone()
                        .ok_or("source_candidate_group_unverified")?,
                    datasource: "npm".to_owned(),
                    file: p.file.clone(),
                    manager: "npm".to_owned(),
                    name: p.name.clone().ok_or("source_candidate_group_unverified")?,
                },
                next: p.value.clone().ok_or("source_candidate_group_unverified")?,
            }],
        };
        if group != pair.group || pairs.insert(group.name.clone(), (group, pending)).is_some() {
            return Err("source_candidate_group_unverified");
        }
    }
    Ok(Reviewed {
        summary: Summary {
            status: "reviewed_finite_ordinary",
            source_observation_sha256: Some(report.observation_sha256),
            source_branch_count: scope.source_branch_count,
            source_pending_count: source_pending.len(),
            represented_app_groups: pairs.len(),
            unrepresented_pending_branches: if mixed {
                scope.unrepresented_pending_branches.clone()
            } else {
                vec![]
            },
            actual_registry_verified: false,
            executable: false,
            complete_source_dashboard: false,
        },
        pairs,
    })
}

pub(crate) fn review(
    request: complete_tree_candidate::Request,
    local_base: &str,
    config_sha256: &str,
    expected_observation_sha256: &str,
) -> Reviewed {
    check(
        request,
        local_base,
        config_sha256,
        expected_observation_sha256,
    )
    .unwrap_or_else(Reviewed::unavailable)
}
