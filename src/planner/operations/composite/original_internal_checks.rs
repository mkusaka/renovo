//! Sealed original ordinary application Group age observations from the
//! complete-tree candidate evaluator. All exact app Groups across the six
//! measured source rosters are represented; other lanes remain explicit.
use super::{
    complete_tree_artifact, complete_tree_candidate, groups, original_mixed_app_node,
    original_mixed_pin_lifecycle, original_package_manager_lifecycle, original_pure_actions,
    original_regex_ordinary, original_remaining_ordinary,
};
use crate::planner::operations::candidates::MergeFlags;
use crate::{Dependency, Group, Update};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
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

const NODE_DATA: &str = include_str!("original_singleton_nodenv_data.json");
const NODE_DATA_SHA: &str = "561dbadc974a8b06faaf4d486af20cb9e54a753082372dc7b6f038a8f3f0e1ec";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NodePoint {
    source_observation_sha256: String,
    name: String,
    current: String,
    current_version: String,
    kind: String,
    release: String,
    target: String,
    branch_limit: usize,
}

fn node_points() -> Result<&'static [NodePoint], &'static str> {
    static POINTS: OnceLock<Result<Vec<NodePoint>, &'static str>> = OnceLock::new();
    POINTS
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(NODE_DATA.as_bytes())) != NODE_DATA_SHA {
                return Err("invalid fixed singleton nodenv source");
            }
            let points: Vec<NodePoint> = serde_json::from_str(NODE_DATA)
                .map_err(|_| "invalid fixed singleton nodenv source")?;
            if points.len() != 3 {
                return Err("invalid fixed singleton nodenv roster");
            }
            Ok(points)
        })
        .as_deref()
        .map_err(|e| *e)
}

/// Same-candidate source maintenance facts, never a dependency Group or
/// an actual maintenance artifact/worker result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct MaintenanceSummary {
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    facts: Option<MaintenanceFacts>,
    represented_as_ordinary_group: bool,
    maintenance_worker_verified: bool,
    local_artifact_equivalent: bool,
    executable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct MaintenanceFacts {
    source_observation_sha256: String,
    source_branch: String,
    source_member_files: Vec<String>,
    source_pending: bool,
    lock_owner: String,
    lock_owner_count: usize,
    source_policy_review: Value,
}

impl MaintenanceSummary {
    fn new(facts: Option<MaintenanceFacts>) -> Self {
        Self {
            status: if facts.is_some() {
                "reviewed_source_maintenance_facts"
            } else {
                "source_maintenance_scope_unavailable"
            },
            facts,
            represented_as_ordinary_group: false,
            maintenance_worker_verified: false,
            local_artifact_equivalent: false,
            executable: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct HeldLiteralSummary {
    status: &'static str,
    source_observation_sha256: String,
    facts: Vec<complete_tree_artifact::HeldLiteralFacts>,
    represented_as_ordinary_groups: bool,
    worker_verified: bool,
    local_artifact_equivalent: bool,
    executable: bool,
}

impl HeldLiteralSummary {
    fn new(
        source: &complete_tree_candidate::Report,
        facts: Option<Vec<complete_tree_artifact::HeldLiteralFacts>>,
    ) -> Self {
        Self {
            status: match facts.as_ref() {
                Some(facts) if facts.is_empty() => "no_fixed_held_literal_facts",
                Some(_) => "reviewed_source_held_literal_facts",
                None => "source_held_literal_scope_unavailable",
            },
            source_observation_sha256: source.observation_sha256.clone(),
            facts: facts.unwrap_or_default(),
            represented_as_ordinary_groups: false,
            worker_verified: false,
            local_artifact_equivalent: false,
            executable: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct NodeSummary {
    represented_groups: usize,
    represented_members: usize,
    local_artifact_equivalent: bool,
    actual_runtime_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ActionsSummary {
    represented_groups: usize,
    represented_occurrences: usize,
    local_artifact_equivalent: bool,
    actual_workflow_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct MixedPinSummary {
    represented_groups: usize,
    represented_members: usize,
    local_artifact_equivalent: bool,
    actual_workflow_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PackageManagerSummary {
    represented_groups: usize,
    represented_members: usize,
    local_artifact_equivalent: bool,
    actual_runtime_verified: bool,
    tool_lock_graph_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct RegexOrdinarySummary {
    represented_groups: usize,
    represented_members: usize,
    local_artifact_equivalent: bool,
    actual_tool_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct MixedAppNodeSummary {
    represented_groups: usize,
    represented_members: usize,
    local_artifact_equivalent: bool,
    actual_runtime_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct RemainingOrdinarySummary {
    represented_groups: usize,
    represented_members: usize,
    local_artifact_equivalent: bool,
    actual_runtime_verified: bool,
    actual_workflow_verified: bool,
}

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_nodenv: Option<NodeSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_pure_actions: Option<ActionsSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_mixed_pin: Option<MixedPinSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_package_manager: Option<PackageManagerSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_regex_ordinary: Option<RegexOrdinarySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_mixed_app_node: Option<MixedAppNodeSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_remaining_ordinary: Option<RemainingOrdinarySummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_maintenance: Option<MaintenanceSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_held_literal_facts: Option<HeldLiteralSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_presentation: Option<super::original_combined_presentation::Summary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) source_pr_pure_sections:
        Option<super::original_combined_presentation::pure_sections::Summary>,
    pub(crate) unrepresented_source_branches: Vec<Unrepresented>,
    pub(crate) unrepresented_pending_branches: Vec<String>,
    pub(crate) actual_registry_verified: bool,
    pub(crate) executable: bool,
    pub(crate) complete_source_dashboard: bool,
}

pub(crate) struct Reviewed {
    pub(crate) summary: Summary,
    groups: BTreeMap<String, (Group, bool, Vec<MergeFlags>)>,
    nodenv_limits: BTreeMap<String, usize>,
    action_limits: BTreeMap<String, usize>,
    mixed_limits: BTreeMap<String, usize>,
    package_manager_limits: BTreeMap<String, usize>,
    regex_ordinary_limits: BTreeMap<String, usize>,
    mixed_app_node_limits: BTreeMap<String, usize>,
    remaining_ordinary_limits: BTreeMap<String, usize>,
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

    pub(crate) fn extension_branch_limit(&self, group: &Group) -> Option<usize> {
        self.pending_for(group)?;
        self.nodenv_limits
            .get(&group.name)
            .or_else(|| self.action_limits.get(&group.name))
            .or_else(|| self.mixed_limits.get(&group.name))
            .or_else(|| self.package_manager_limits.get(&group.name))
            .or_else(|| self.regex_ordinary_limits.get(&group.name))
            .or_else(|| self.mixed_app_node_limits.get(&group.name))
            .or_else(|| self.remaining_ordinary_limits.get(&group.name))
            .copied()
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
        if self.nodenv_limits.contains_key(&group.name)
            || self.action_limits.contains_key(&group.name)
            || self.mixed_limits.contains_key(&group.name)
            || self.package_manager_limits.contains_key(&group.name)
            || self.regex_ordinary_limits.contains_key(&group.name)
            || self.mixed_app_node_limits.contains_key(&group.name)
            || self.remaining_ordinary_limits.contains_key(&group.name)
        {
            return Ok(Some(flags)); // already matched the fixed independent member flags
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
                source_nodenv: None,
                source_pure_actions: None,
                source_mixed_pin: None,
                source_package_manager: None,
                source_regex_ordinary: None,
                source_mixed_app_node: None,
                source_remaining_ordinary: None,
                source_maintenance: None,
                source_held_literal_facts: None,
                source_presentation: None,
                source_pr_pure_sections: None,
                unrepresented_source_branches: vec![],
                unrepresented_pending_branches: vec![],
                actual_registry_verified: false,
                executable: false,
                complete_source_dashboard: false,
            },
            groups: BTreeMap::new(),
            nodenv_limits: BTreeMap::new(),
            action_limits: BTreeMap::new(),
            mixed_limits: BTreeMap::new(),
            package_manager_limits: BTreeMap::new(),
            regex_ordinary_limits: BTreeMap::new(),
            mixed_app_node_limits: BTreeMap::new(),
            remaining_ordinary_limits: BTreeMap::new(),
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

#[derive(Clone, Copy)]
pub(crate) struct Extensions {
    pub(crate) singleton_nodenv: bool,
    pub(crate) pure_actions: bool,
    pub(crate) mixed_pin: bool,
    pub(crate) package_manager: bool,
    pub(crate) regex_ordinary: bool,
    pub(crate) mixed_app_node: bool,
    pub(crate) remaining_ordinary: bool,
    pub(crate) maintenance_facts: bool,
    pub(crate) held_literal_facts: bool,
    pub(crate) presentation: bool,
    pub(crate) pure_pr_sections: bool,
}

fn maintenance_summary(
    source: &complete_tree_candidate::Report,
    project: &str,
    policy: Value,
) -> Result<MaintenanceFacts, &'static str> {
    const MAINTENANCE: &str = "renovate/lock-file-maintenance";
    let mut matches = source
        .branches
        .iter()
        .filter(|branch| branch.name == MAINTENANCE);
    let branch = matches
        .next()
        .ok_or("source_maintenance_scope_unavailable")?;
    if matches.next().is_some()
        || !branch.finite_membership_complete
        || branch.source_pending()
        || policy["basis"] != json!(source.basis)
        || policy["finite_maintenance_policy_complete"] != true
        || policy["source_proposal"] != true
        || policy["artifact_complete"] != false
        || policy["executable"] != false
        || policy["proposal"]["branch_name"] != MAINTENANCE
        || policy["proposal"]["lock_path"] != source.basis.lock_path
    {
        return Err("source_maintenance_scope_unavailable");
    }
    let members = branch
        .member_indices
        .iter()
        .map(|index| {
            source
                .flattened
                .get(*index)
                .ok_or("source_maintenance_scope_unavailable")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let expected = match project {
        "eslint-plugin-with-tsc-error" => vec!["package.json"],
        "pi-speed-mode" => vec!["pnpm-workspace.yaml", "package.json"],
        _ => return Err("source_maintenance_scope_unavailable"),
    };
    if members.iter().map(|row| row.file.as_str()).ne(expected)
        || members.iter().any(|row| {
            row.kind != "lockFileMaintenance"
                || row.manager != "npm"
                || row.source_branch_name != MAINTENANCE
                || row.name.is_some()
                || row.datasource.is_some()
                || row.current_value.is_some()
                || row.value.is_some()
                || row.release.is_some()
                || row.pending
                || row.executable
                || policy["proposal"]["source_automerge"] != row.source_automerge
                || policy["proposal"]["source_platform_automerge"] != row.source_platform_automerge
                || policy["proposal"]["source_automerge_type"] != json!(row.source_automerge_type)
        })
    {
        return Err("source_maintenance_scope_unavailable");
    }
    Ok(MaintenanceFacts {
        source_observation_sha256: source.observation_sha256.clone(),
        source_branch: MAINTENANCE.into(),
        source_member_files: members.iter().map(|row| row.file.clone()).collect(),
        source_pending: false,
        lock_owner: source.basis.lock_path.clone(),
        lock_owner_count: 1,
        source_policy_review: policy,
    })
}

fn held_literal_summary(
    report: &complete_tree_candidate::Report,
    scope: &Scope,
    scenario: &Scenario,
    files: &BTreeMap<String, String>,
) -> Option<Vec<complete_tree_artifact::HeldLiteralFacts>> {
    let expected: &[(&str, &str)] = match (scope.project.as_str(), scenario.scenario.as_str()) {
        ("eslint-plugin-with-tsc-error", _) => &[],
        ("pi-speed-mode", "common_currents") => &[
            (
                "renovate/github-actions-non-major-updates",
                "non_npm_worker",
            ),
            ("renovate/jdx-jactionlint-replacement", "replacement_worker"),
        ],
        ("pi-speed-mode", "all_ready" | "mixed_age") => {
            &[("renovate/jdx-jactionlint-replacement", "replacement_worker")]
        }
        _ => return None,
    };
    let mut result = Vec::with_capacity(expected.len());
    for &(name, reason) in expected {
        let row = scenario
            .unrepresented
            .iter()
            .find(|row| row.source_branch == name)?;
        if row.reason != reason || row.member_count != 1 || row.source_pending {
            return None;
        }
        let branch = report.branches.iter().find(|branch| branch.name == name)?;
        if branch.source_pending() {
            return None;
        }
        result
            .push(complete_tree_artifact::held_original_literal_facts(branch, report, files).ok()?);
    }
    Some(result)
}

fn check(
    request: complete_tree_candidate::Request,
    local_base: &str,
    config_sha256: &str,
    expected_observation_sha256: &str,
    extensions: Extensions,
) -> Result<Reviewed, &'static str> {
    // One ordinary candidate computation for the whole lifecycle snapshot,
    // not one repeated parse/lookup per branch or group.
    let maintenance_policy = if extensions.maintenance_facts {
        request
            .whole_lifecycle_context()
            .ok()
            .and_then(|(_, policy)| serde_json::to_value(policy).ok())
    } else {
        None
    };
    let (report, held_files) = if extensions.held_literal_facts {
        let (report, files) = complete_tree_candidate::inspect_with_files(request)
            .map_err(|_| "source_candidate_unverified")?;
        (report, Some(files))
    } else {
        (
            complete_tree_candidate::inspect(request).map_err(|_| "source_candidate_unverified")?,
            None,
        )
    };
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
    let mut nodenv_limits = BTreeMap::new();
    let mut action_limits = BTreeMap::new();
    let mut mixed_limits = BTreeMap::new();
    let mut package_manager_limits = BTreeMap::new();
    let mut regex_ordinary_limits = BTreeMap::new();
    let mut mixed_app_node_limits = BTreeMap::new();
    let mut remaining_ordinary_limits = BTreeMap::new();
    let mut remaining_ordinary_members = 0;
    let remaining_ordinary_points = if extensions.remaining_ordinary {
        original_remaining_ordinary::points()?
    } else {
        &[]
    };
    let mut mixed_app_node_members = 0;
    let mixed_app_node_points = if extensions.mixed_app_node {
        original_mixed_app_node::points()?
    } else {
        &[]
    };
    let regex_points = if extensions.regex_ordinary {
        original_regex_ordinary::points()?
    } else {
        &[]
    };
    let package_manager_points = if extensions.package_manager {
        original_package_manager_lifecycle::points()?
    } else {
        &[]
    };
    let mut mixed_members = 0;
    let mixed_points = if extensions.mixed_pin {
        original_mixed_pin_lifecycle::points()?
    } else {
        &[]
    };
    let mut action_members = 0;
    let action_points = if extensions.pure_actions {
        original_pure_actions::points()?
    } else {
        &[]
    };
    let node_points = if extensions.singleton_nodenv {
        node_points()?
    } else {
        &[]
    };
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
            if let Some(node) = node_points.iter().find(|n| {
                n.source_observation_sha256 == report.observation_sha256 && n.name == branch.name
            }) {
                let [p] = rows.as_slice() else {
                    return Err("singleton nodenv group unverified");
                };
                if reason != "runtime_tool_graph"
                    || branch.source_pending()
                    || p.manager != "nodenv"
                    || p.file != ".node-version"
                    || p.datasource.as_deref() != Some("node-version")
                    || p.name.as_deref() != Some("node")
                    || p.dep_type.is_some()
                    || p.current_value.as_deref() != Some(node.current.as_str())
                    || p.current_version.as_deref() != Some(node.current_version.as_str())
                    || p.release.as_deref() != Some(node.release.as_str())
                    || p.value.as_deref() != Some(node.target.as_str())
                    || p.kind != node.kind
                    || p.pending
                    || !p.pending_versions.is_empty()
                    || p.lockfile_update
                    || p.digest.is_some()
                    || p.current_digest.is_some()
                    || p.new_name.is_some()
                    || p.new_package_name.is_some()
                    || p.source_group_name.is_some()
                    || p.source_group_slug.is_some()
                    || p.source_minimum_group_size != 1
                    || !p.source_automerge
                    || p.source_platform_automerge
                    || p.source_automerge_type != groups::MergeType::Pr
                {
                    return Err("singleton nodenv group unverified");
                }
                let group = Group {
                    name: branch.name.clone(),
                    updates: vec![Update {
                        dep: Dependency {
                            current: node.current.clone(),
                            datasource: "node-version".to_owned(),
                            file: ".node-version".to_owned(),
                            manager: "nodenv".to_owned(),
                            name: "node".to_owned(),
                        },
                        next: node.target.clone(),
                    }],
                };
                if groups
                    .insert(
                        group.name.clone(),
                        (
                            group,
                            false,
                            vec![MergeFlags {
                                automerge: true,
                                platform: false,
                                pr: true,
                            }],
                        ),
                    )
                    .is_some()
                    || nodenv_limits
                        .insert(branch.name.clone(), node.branch_limit)
                        .is_some()
                {
                    return Err("singleton nodenv group unverified");
                }
            }
            if let Some(action) = action_points.iter().find(|n| {
                n.source_observation_sha256 == report.observation_sha256 && n.name == branch.name
            }) {
                if reason != "non_npm_worker" {
                    return Err("pure Actions source branch unverified");
                }
                let (group, flags) = action.receipt(&rows, branch.source_pending())?;
                action_members += group.updates.len();
                if groups
                    .insert(group.name.clone(), (group, action.pending, flags))
                    .is_some()
                    || action_limits
                        .insert(branch.name.clone(), action.branch_limit)
                        .is_some()
                {
                    return Err("pure Actions source branch unverified");
                }
            }
            if let Some(mixed) = mixed_points.iter().find(|n| {
                n.source_observation_sha256 == report.observation_sha256 && n.name == branch.name
            }) {
                if reason != "cross_lane" {
                    return Err("mixed source pin branch unverified");
                }
                let (group, flags) = mixed.receipt(&rows, branch.source_pending())?;
                mixed_members += group.updates.len();
                if groups
                    .insert(group.name.clone(), (group, false, flags))
                    .is_some()
                    || mixed_limits
                        .insert(branch.name.clone(), mixed.branch_limit)
                        .is_some()
                {
                    return Err("mixed source pin branch unverified");
                }
            }
            if let Some(pm) = package_manager_points.iter().find(|n| {
                n.source_observation_sha256 == report.observation_sha256 && n.name == branch.name
            }) {
                if reason != "runtime_tool_graph" {
                    return Err("packageManager source branch unverified");
                }
                let (group, flags) = pm.receipt(&rows, branch.source_pending())?;
                if groups
                    .insert(group.name.clone(), (group, pm.pending, flags))
                    .is_some()
                    || package_manager_limits
                        .insert(branch.name.clone(), pm.branch_limit)
                        .is_some()
                {
                    return Err("packageManager source branch unverified");
                }
            }
            if let Some(regex) = regex_points.iter().find(|n| {
                n.source_observation_sha256 == report.observation_sha256 && n.name == branch.name
            }) {
                if reason != "non_npm_worker" {
                    return Err("regex ordinary source branch unverified");
                }
                let (group, flags) = regex.receipt(&rows, branch.source_pending())?;
                if groups
                    .insert(group.name.clone(), (group, regex.pending, flags))
                    .is_some()
                    || regex_ordinary_limits
                        .insert(branch.name.clone(), regex.branch_limit)
                        .is_some()
                {
                    return Err("regex ordinary source branch unverified");
                }
            }
            if let Some(mixed) = mixed_app_node_points.iter().find(|n| {
                n.source_observation_sha256 == report.observation_sha256 && n.name == branch.name
            }) {
                if reason != "runtime_tool_graph" {
                    return Err("mixed application/Node source branch unverified");
                }
                let (group, flags) = mixed.receipt(&rows, branch.source_pending())?;
                mixed_app_node_members += group.updates.len();
                if groups
                    .insert(group.name.clone(), (group, false, flags))
                    .is_some()
                    || mixed_app_node_limits
                        .insert(branch.name.clone(), mixed.branch_limit)
                        .is_some()
                {
                    return Err("mixed application/Node source branch unverified");
                }
            }
            if let Some(remaining) = remaining_ordinary_points.iter().find(|n| {
                n.source_observation_sha256 == report.observation_sha256 && n.name == branch.name
            }) {
                if reason != remaining.boundary {
                    return Err("remaining ordinary source branch unverified");
                }
                let (group, flags) = remaining.receipt(&rows, branch.source_pending())?;
                remaining_ordinary_members += group.updates.len();
                if groups
                    .insert(group.name.clone(), (group, remaining.pending, flags))
                    .is_some()
                    || remaining_ordinary_limits
                        .insert(branch.name.clone(), remaining.branch_limit)
                        .is_some()
                {
                    return Err("remaining ordinary source branch unverified");
                }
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
    let expected_nodes = node_points
        .iter()
        .filter(|n| n.source_observation_sha256 == report.observation_sha256)
        .count();
    let expected_actions = action_points
        .iter()
        .filter(|n| n.source_observation_sha256 == report.observation_sha256)
        .count();
    let expected_mixed = mixed_points
        .iter()
        .filter(|n| n.source_observation_sha256 == report.observation_sha256)
        .count();
    let expected_pm = package_manager_points
        .iter()
        .filter(|n| n.source_observation_sha256 == report.observation_sha256)
        .count();
    let expected_regex = regex_points
        .iter()
        .filter(|n| n.source_observation_sha256 == report.observation_sha256)
        .count();
    let expected_mixed_app_node = mixed_app_node_points
        .iter()
        .filter(|n| n.source_observation_sha256 == report.observation_sha256)
        .count();
    let expected_remaining = remaining_ordinary_points
        .iter()
        .filter(|n| n.source_observation_sha256 == report.observation_sha256)
        .count();
    if nodenv_limits.len() != expected_nodes
        || action_limits.len() != expected_actions
        || mixed_limits.len() != expected_mixed
        || package_manager_limits.len() != expected_pm
        || regex_ordinary_limits.len() != expected_regex
        || mixed_app_node_limits.len() != expected_mixed_app_node
        || remaining_ordinary_limits.len() != expected_remaining
        || groups.len()
            != scenario.groups.len()
                + expected_nodes
                + expected_actions
                + expected_mixed
                + expected_pm
                + expected_regex
                + expected_mixed_app_node
                + expected_remaining
    {
        return Err("source_candidate_group_unverified");
    }
    let source_maintenance = extensions.maintenance_facts.then(|| {
        MaintenanceSummary::new(
            maintenance_policy
                .and_then(|policy| maintenance_summary(&report, &scope.project, policy).ok()),
        )
    });
    let source_held_literal_facts = extensions.held_literal_facts.then(|| {
        HeldLiteralSummary::new(
            &report,
            held_files
                .as_ref()
                .and_then(|files| held_literal_summary(&report, scope, scenario, files)),
        )
    });
    let source_presentation = extensions.presentation.then(|| {
        super::original_combined_presentation::summarize(&report, |name| groups.contains_key(name))
    });
    let source_pr_pure_sections = extensions.pure_pr_sections.then(|| {
        super::original_combined_presentation::pure_sections::summarize(&report, |name| {
            groups.contains_key(name)
        })
    });
    Ok(Reviewed {
        summary: Summary {
            status: "reviewed_finite_ordinary",
            source_observation_sha256: Some(report.observation_sha256),
            source_scenario: Some(scenario.scenario.clone()),
            source_branch_count: scenario.source_branch_count,
            source_pending_count: source_pending.len(),
            source_roster_order: scenario.source_roster_order.clone(),
            represented_app_groups: scenario.groups.len(),
            represented_app_members: represented_members,
            source_nodenv: extensions.singleton_nodenv.then_some(NodeSummary {
                represented_groups: expected_nodes,
                represented_members: expected_nodes,
                local_artifact_equivalent: false,
                actual_runtime_verified: false,
            }),
            source_pure_actions: extensions.pure_actions.then_some(ActionsSummary {
                represented_groups: expected_actions,
                represented_occurrences: action_members,
                local_artifact_equivalent: false,
                actual_workflow_verified: false,
            }),
            source_mixed_pin: extensions.mixed_pin.then_some(MixedPinSummary {
                represented_groups: expected_mixed,
                represented_members: mixed_members,
                local_artifact_equivalent: false,
                actual_workflow_verified: false,
            }),
            source_package_manager: extensions.package_manager.then_some(PackageManagerSummary {
                represented_groups: expected_pm,
                represented_members: expected_pm,
                local_artifact_equivalent: false,
                actual_runtime_verified: false,
                tool_lock_graph_verified: false,
            }),
            source_regex_ordinary: extensions.regex_ordinary.then_some(RegexOrdinarySummary {
                represented_groups: expected_regex,
                represented_members: expected_regex,
                local_artifact_equivalent: false,
                actual_tool_verified: false,
            }),
            source_mixed_app_node: extensions.mixed_app_node.then_some(MixedAppNodeSummary {
                represented_groups: expected_mixed_app_node,
                represented_members: mixed_app_node_members,
                local_artifact_equivalent: false,
                actual_runtime_verified: false,
            }),
            source_remaining_ordinary: extensions.remaining_ordinary.then_some(
                RemainingOrdinarySummary {
                    represented_groups: expected_remaining,
                    represented_members: remaining_ordinary_members,
                    local_artifact_equivalent: false,
                    actual_runtime_verified: false,
                    actual_workflow_verified: false,
                },
            ),
            source_maintenance,
            source_held_literal_facts,
            source_presentation,
            source_pr_pure_sections,
            unrepresented_source_branches: scenario
                .unrepresented
                .iter()
                .filter(|b| {
                    !nodenv_limits.contains_key(&b.source_branch)
                        && !action_limits.contains_key(&b.source_branch)
                        && !mixed_limits.contains_key(&b.source_branch)
                        && !package_manager_limits.contains_key(&b.source_branch)
                        && !regex_ordinary_limits.contains_key(&b.source_branch)
                        && !mixed_app_node_limits.contains_key(&b.source_branch)
                        && !remaining_ordinary_limits.contains_key(&b.source_branch)
                })
                .cloned()
                .collect(),
            unrepresented_pending_branches: scenario
                .unrepresented
                .iter()
                .filter(|b| {
                    b.source_pending
                        && !nodenv_limits.contains_key(&b.source_branch)
                        && !action_limits.contains_key(&b.source_branch)
                        && !mixed_limits.contains_key(&b.source_branch)
                        && !package_manager_limits.contains_key(&b.source_branch)
                        && !regex_ordinary_limits.contains_key(&b.source_branch)
                        && !mixed_app_node_limits.contains_key(&b.source_branch)
                        && !remaining_ordinary_limits.contains_key(&b.source_branch)
                })
                .map(|b| b.source_branch.clone())
                .collect(),
            actual_registry_verified: false,
            executable: false,
            complete_source_dashboard: false,
        },
        groups,
        nodenv_limits,
        action_limits,
        mixed_limits,
        package_manager_limits,
        regex_ordinary_limits,
        mixed_app_node_limits,
        remaining_ordinary_limits,
    })
}

pub(crate) fn review(
    request: complete_tree_candidate::Request,
    local_base: &str,
    config_sha256: &str,
    expected_observation_sha256: &str,
    extensions: Extensions,
) -> Reviewed {
    check(
        request,
        local_base,
        config_sha256,
        expected_observation_sha256,
        extensions,
    )
    .unwrap_or_else(Reviewed::unavailable)
}
