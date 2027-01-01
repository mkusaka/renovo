//! Sealed original ordinary application Group age observations from the
//! complete-tree candidate evaluator. All exact app Groups across the six
//! measured source rosters are represented; other lanes remain explicit.
use super::{complete_tree_candidate, groups};
use crate::planner::operations::candidates::MergeFlags;
use crate::{Dependency, Group, Update};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

const DATA: &str = include_str!("original_app_internal_checks_data.json");
const DATA_SHA: &str = "9c7a7df5579170893edb0f3fec5550d4b221025284e8cdb6105e48c15a4745e2";
const PRIOR_SHA: &str = "b2785bb4dc65a3aee8668e0395d0a213fcb747fb1fdf43a888c29aca042d1131";
const SOURCE_SHA: &str = "271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859";
const RAW_SHA: &str = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9";
const MERGE_DATA: &str = include_str!("original_source_merge_intent_data.json");
const MERGE_DATA_SHA: &str = "f3643751df1b966bcc9f2699b2885788c1810706e8d2b9bae162bf5328387495";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MergePoint {
    source_observation_sha256: String,
    groups: Vec<MergeGroup>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MergeGroup {
    name: String,
    flags: Vec<SourceMergeFlags>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceMergeFlags {
    automerge: bool,
    platform: bool,
    pr: bool,
}

fn merge_points() -> Result<&'static [MergePoint], &'static str> {
    static POINTS: OnceLock<Result<Vec<MergePoint>, &'static str>> = OnceLock::new();
    POINTS
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(MERGE_DATA.as_bytes())) != MERGE_DATA_SHA {
                return Err("invalid fixed source merge flags");
            }
            let points: Vec<MergePoint> =
                serde_json::from_str(MERGE_DATA).map_err(|_| "invalid fixed source merge flags")?;
            if points.len() != 6
                || points.iter().map(|p| p.groups.len()).sum::<usize>() != 38
                || points
                    .iter()
                    .flat_map(|p| &p.groups)
                    .map(|g| g.flags.len())
                    .sum::<usize>()
                    != 57
            {
                return Err("invalid fixed source merge flag roster");
            }
            Ok(points)
        })
        .as_deref()
        .map_err(|e| *e)
}

#[derive(Deserialize)]
struct Table {
    schema: u8,
    raw_fixture_sha256: String,
    source_branch_witness_sha256: String,
    prior_pairs_sha256: String,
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
    scenarios: Vec<Scenario>,
}
#[derive(Deserialize)]
struct Scenario {
    scenario: String,
    observation_sha256: String,
    source_branch_count: usize,
    source_pending_count: usize,
    source_roster_order: Vec<String>,
    groups: Vec<SourceGroup>,
    unrepresented: Vec<Unrepresented>,
}
#[derive(Deserialize)]
struct SourceGroup {
    group: Group,
    pending: bool,
    members: Vec<SourceMember>,
}
#[derive(Deserialize)]
struct SourceMember {
    kind: String,
    dep_type: String,
    release: Option<String>,
    pending: bool,
    pending_versions: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unrepresented {
    source_branch: String,
    source_pending: bool,
    member_count: usize,
    reason: String,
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
                || table.prior_pairs_sha256 != PRIOR_SHA
                || table.scopes.len() != 2
                || table.scopes.iter().any(|s| s.scenarios.len() != 3)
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
    pub(crate) source_scenario: Option<String>,
    pub(crate) source_branch_count: usize,
    pub(crate) source_pending_count: usize,
    pub(crate) source_roster_order: Vec<String>,
    pub(crate) represented_app_groups: usize,
    pub(crate) represented_app_members: usize,
    pub(crate) unrepresented_source_branches: Vec<Unrepresented>,
    pub(crate) unrepresented_pending_branches: Vec<String>,
    pub(crate) actual_registry_verified: bool,
    pub(crate) executable: bool,
    pub(crate) complete_source_dashboard: bool,
}

pub(crate) struct Reviewed {
    pub(crate) summary: Summary,
    groups: BTreeMap<String, (Group, bool, Vec<MergeFlags>)>,
}

impl Reviewed {
    pub(crate) fn represents_source_name(&self, name: &str) -> bool {
        self.groups.contains_key(name)
    }

    pub(crate) fn pending_for(&self, group: &Group) -> Option<bool> {
        let (expected, pending, _) = self.groups.get(&group.name)?;
        // Preserve exact ordered source membership and target values; a
        // previous scenario's pruned/changed Group is not the present one.
        (expected == group).then_some(*pending)
    }

    /// Exact member flags only; unrepresented or stale Group identities
    /// are not interpreted as either opt-in or opt-out.
    pub(crate) fn merge_flags_for(
        &self,
        group: &Group,
    ) -> Result<Option<&[MergeFlags]>, &'static str> {
        let Some((expected, _, flags)) = self.groups.get(&group.name) else {
            return Ok(None);
        };
        if expected != group {
            return Ok(None);
        }
        let seal = self
            .summary
            .source_observation_sha256
            .as_ref()
            .ok_or("missing source merge observation")?;
        let point = merge_points()?
            .iter()
            .find(|p| &p.source_observation_sha256 == seal)
            .ok_or("source merge observation unrepresented")?;
        let source = point
            .groups
            .iter()
            .find(|g| g.name == group.name)
            .ok_or("source merge group unrepresented")?;
        if source.flags.len() != group.updates.len()
            || flags.len() != source.flags.len()
            || flags.iter().zip(&source.flags).any(|(actual, expected)| {
                actual.automerge != expected.automerge
                    || actual.platform != expected.platform
                    || actual.pr != expected.pr
            })
        {
            return Err("source merge flags differ from fixed member observations");
        }
        Ok(Some(flags))
    }

    pub(crate) fn unavailable(status: &'static str) -> Self {
        Self {
            summary: Summary {
                status,
                source_observation_sha256: None,
                source_scenario: None,
                source_branch_count: 0,
                source_pending_count: 0,
                source_roster_order: vec![],
                represented_app_groups: 0,
                represented_app_members: 0,
                unrepresented_source_branches: vec![],
                unrepresented_pending_branches: vec![],
                actual_registry_verified: false,
                executable: false,
                complete_source_dashboard: false,
            },
            groups: BTreeMap::new(),
        }
    }
}

fn boundary(rows: &[&complete_tree_candidate::Proposal]) -> Option<&'static str> {
    if rows.is_empty() {
        return Some("unsupported_ordinary_shape");
    }
    if rows.iter().any(|p| p.kind == "lockFileMaintenance") {
        return Some("maintenance_worker");
    }
    if rows.iter().any(|p| {
        p.manager == "nodenv" || matches!(p.dep_type.as_deref(), Some("packageManager" | "engines"))
    }) {
        return Some("runtime_tool_graph");
    }
    if rows
        .iter()
        .any(|p| p.kind == "replacement" || p.new_name.is_some() || p.new_package_name.is_some())
    {
        return Some("replacement_worker");
    }
    if rows
        .iter()
        .map(|p| p.manager)
        .collect::<BTreeSet<_>>()
        .len()
        > 1
    {
        return Some("cross_lane");
    }
    if rows
        .iter()
        .any(|p| p.manager != "npm" || p.datasource.as_deref() != Some("npm"))
    {
        return Some("non_npm_worker");
    }
    if rows.iter().any(|p| {
        p.lockfile_update
            || p.current_value == p.value
            || p.current_value.as_deref().is_none_or(str::is_empty)
            || p.value.as_deref().is_none_or(str::is_empty)
    }) {
        return Some("lock_only_or_unchanged_literal");
    }
    if rows.iter().any(|p| {
        !matches!(
            p.dep_type.as_deref(),
            Some("dependencies" | "devDependencies")
        ) || !matches!(p.kind, "pin" | "major" | "minor" | "patch")
            || p.digest.is_some()
            || p.name.as_deref().is_none_or(str::is_empty)
    }) {
        return Some("unsupported_ordinary_shape");
    }
    let keys: BTreeSet<_> = rows
        .iter()
        .map(|p| (p.file.as_str(), p.name.as_deref()))
        .collect();
    if keys.len() != rows.len() {
        return Some("unsupported_ordinary_shape");
    }
    None
}

fn check(
    request: complete_tree_candidate::Request,
    local_base: &str,
    config_sha256: &str,
    expected_observation_sha256: &str,
) -> Result<Reviewed, &'static str> {
    // One ordinary candidate computation for the whole lifecycle snapshot,
    // not one repeated parse/lookup per branch or group.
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
    let scenario = scope
        .scenarios
        .iter()
        .find(|s| s.observation_sha256 == report.observation_sha256)
        .ok_or("source_candidate_scope_unavailable")?;
    if report.branches.len() != scenario.source_branch_count
        || report
            .branches
            .iter()
            .map(|b| b.name.as_str())
            .ne(scenario.source_roster_order.iter().map(String::as_str))
        || scenario.groups.len() + scenario.unrepresented.len() != report.branches.len()
    {
        return Err("source_candidate_roster_unverified");
    }
    let source_pending: BTreeSet<_> = report
        .branches
        .iter()
        .filter(|b| b.source_pending())
        .map(|b| b.name.as_str())
        .collect();
    let expected_pending: BTreeSet<_> = scenario
        .groups
        .iter()
        .filter(|g| g.pending)
        .map(|g| g.group.name.as_str())
        .chain(
            scenario
                .unrepresented
                .iter()
                .filter(|b| b.source_pending)
                .map(|b| b.source_branch.as_str()),
        )
        .collect();
    if source_pending != expected_pending || source_pending.len() != scenario.source_pending_count {
        return Err("source_candidate_pending_roster_unverified");
    }
    let mut groups = BTreeMap::new();
    let mut represented_members = 0;
    for branch in &report.branches {
        if !branch.finite_membership_complete {
            return Err("source_candidate_group_unverified");
        }
        let rows = branch
            .member_indices
            .iter()
            .map(|i| {
                report
                    .flattened
                    .get(*i)
                    .ok_or("source_candidate_group_unverified")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(reason) = boundary(&rows) {
            let expected = scenario
                .unrepresented
                .iter()
                .find(|held| held.source_branch == branch.name)
                .ok_or("source_candidate_unrepresented_unverified")?;
            if expected.reason != reason
                || expected.source_pending != branch.source_pending()
                || expected.member_count != rows.len()
            {
                return Err("source_candidate_unrepresented_unverified");
            }
            continue;
        }
        let expected = scenario
            .groups
            .iter()
            .find(|g| g.group.name == branch.name)
            .ok_or("source_candidate_group_unverified")?;
        if expected.pending != branch.source_pending() || expected.members.len() != rows.len() {
            return Err("source_candidate_group_unverified");
        }
        let updates = rows
            .iter()
            .zip(&expected.members)
            .map(|(p, m)| {
                if p.kind != m.kind
                    || p.dep_type.as_deref() != Some(m.dep_type.as_str())
                    || p.release != m.release
                    || p.pending != m.pending
                    || p.pending_versions != m.pending_versions
                {
                    return Err("source_candidate_group_unverified");
                }
                Ok(Update {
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
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let group = Group {
            name: branch.name.clone(),
            updates,
        };
        represented_members += group.updates.len();
        let flags = rows
            .iter()
            .map(|p| MergeFlags {
                automerge: p.source_automerge,
                platform: p.source_platform_automerge,
                pr: p.source_automerge_type == groups::MergeType::Pr,
            })
            .collect();
        if group != expected.group
            || groups
                .insert(group.name.clone(), (group, branch.source_pending(), flags))
                .is_some()
        {
            return Err("source_candidate_group_unverified");
        }
    }
    if groups.len() != scenario.groups.len() {
        return Err("source_candidate_group_unverified");
    }
    Ok(Reviewed {
        summary: Summary {
            status: "reviewed_finite_ordinary",
            source_observation_sha256: Some(report.observation_sha256),
            source_scenario: Some(scenario.scenario.clone()),
            source_branch_count: scenario.source_branch_count,
            source_pending_count: source_pending.len(),
            source_roster_order: scenario.source_roster_order.clone(),
            represented_app_groups: groups.len(),
            represented_app_members: represented_members,
            unrepresented_source_branches: scenario.unrepresented.clone(),
            unrepresented_pending_branches: scenario
                .unrepresented
                .iter()
                .filter(|b| b.source_pending)
                .map(|b| b.source_branch.clone())
                .collect(),
            actual_registry_verified: false,
            executable: false,
            complete_source_dashboard: false,
        },
        groups,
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
