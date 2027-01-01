//! Finite ordinary controller for the exact original common-current branch
//! rosters and already verified local components. No remote, artifact worker,
//! new registry observation, fabricated PR or generic publication authority.
use super::{
    INVALID, complete_tree_artifact, complete_tree_candidate,
    original_branch_presentation as presentation, original_tree_pins,
};
use crate::{Dependency, Group, Update, reconcile::lifecycle};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const ESLINT: &str = "eslint-plugin-with-tsc-error";
const PI: &str = "pi-speed-mode";
const ESLINT_SOURCE: &str = "8b38fd0dee9bfccf23cf63b02d4911f1bf218955";
const ESLINT_TREE: &str = "b471052086b802c7adeaeaf07ca51b741f07427f";
const ESLINT_LOCAL: &str = "70283b74d66f9d9255af58ba76c19005acaed634";
const ESLINT_OBSERVED: &str = "71c6f99d3c88c2db396b699d5e61077c9348e6493d92c626cefcf43a26de4031";
const ESLINT_TRUSTED: &str = "839e4ac87646c076c2c1055d40a28e5969582da0406c8fb1e6806b27f537dd96";
const MIXED_OBSERVED: &str = "104af8431f98bea5f81b891b505d0e7353684c892c5ca89730d31e8111b82409";
const SYNTHETIC_ACTION: &str = "4872ff9c7d0242e5bcaff23042860de7b90a9c5f";
const OBSERVED_ACTION: &str = "50fbc622fc4ef5163becd7fab6573eac35f8462e";
const PI_SOURCE: &str = "c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879";
const PI_TREE: &str = "3cd5ddbb4e79c2ad4f532a863da689af32ea04db3fe5b331b48ce05953b365f4";
const PI_LOCAL: &str = "4a91672b3b07f620b6cc79bcb78150617f0560d9386833b7337480192ea0e9ec";
const PI_OBSERVED: &str = "6c7da4290a7d33b6ad0e0af0ebbdfd2ba26f6f03bbf7183734f748641b7b0b3c";
const PI_TRUSTED: &str = "8f76898a62f73298fe60daa54323c39471a70d98ffff249cdf170e51ee3ebb5b";
const MAINTENANCE: &str = "renovate/lock-file-maintenance";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    candidate_request: complete_tree_candidate::Request,
    components: Vec<Stage>,
    #[serde(default)]
    include_presentation: bool,
    #[serde(default)]
    include_static_pr_body: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stage {
    kind: String,
    request: original_tree_pins::Request,
    review_sha256: String,
    target_tree: String,
    local_commit: String,
}

struct Source {
    base: &'static str,
    tree: &'static str,
    local: &'static str,
    observation: &'static str,
    trusted: &'static str,
    flat: usize,
    branches: &'static [(&'static str, usize)],
}
fn source(project: &str) -> Result<Source, String> {
    Ok(match project {
        ESLINT => Source {
            base: ESLINT_SOURCE,
            tree: ESLINT_TREE,
            local: ESLINT_LOCAL,
            observation: ESLINT_OBSERVED,
            trusted: ESLINT_TRUSTED,
            flat: 13,
            branches: &[
                ("renovate/pin-dependencies", 10),
                ("renovate/definitelytyped", 2),
                (MAINTENANCE, 1),
            ],
        },
        PI => Source {
            base: PI_SOURCE,
            tree: PI_TREE,
            local: PI_LOCAL,
            observation: PI_OBSERVED,
            trusted: PI_TRUSTED,
            flat: 7,
            branches: &[
                ("renovate/github-actions-non-major-updates", 1),
                ("renovate/pin-dependencies", 3),
                (MAINTENANCE, 2),
                ("renovate/jdx-jactionlint-replacement", 1),
            ],
        },
        _ => return Err(INVALID.into()),
    })
}

struct KnownStage {
    branch: &'static str,
    review: &'static str,
    tree: &'static str,
    observation: &'static str,
}
fn known_stage(project: &str, kind: &str) -> Result<KnownStage, String> {
    Ok(match (project, kind) {
        (PI, "pi_pins") => KnownStage {
            branch: "renovate/pin-dependencies",
            review: "326322a5cd239cdc8676b28f0cccab662b1bc2dca89d67e1176886dd90e85bdb",
            tree: "acc9d4f31666234722dfa377646382df53f5eb478fc9a5b250b619e97d1786c7",
            observation: PI_OBSERVED,
        },
        (ESLINT, "eslint_definitelytyped") => KnownStage {
            branch: "renovate/definitelytyped",
            review: "d5a14a6868e2f437dbeb553653a452f32ed78c352aee9594935311294d825858",
            tree: "222c5f5f3962a46bd00abc840a14f315b64dce4e",
            observation: ESLINT_OBSERVED,
        },
        (ESLINT, "eslint_mixed") => KnownStage {
            branch: "renovate/pin-dependencies",
            review: "b40c729ea0d01f3d7feb11dd5eb085d2ac9345c446906888b9ddd7c62fcb1dc2",
            tree: "a25bf1da7e31688024684ee5331b2dfb7d2260ff",
            observation: MIXED_OBSERVED,
        },
        _ => return Err(INVALID.into()),
    })
}

#[derive(Debug, Serialize)]
struct LocalEvidence {
    kind: String,
    review_sha256: String,
    source_observation_sha256: String,
    exact_baseline_observation: bool,
    target_tree: String,
    local_commit: String,
    receipt: Value,
}

#[derive(Debug, Serialize)]
struct BranchRow {
    source_branch: String,
    source_members: Vec<complete_tree_candidate::Proposal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    presentation: Option<presentation::Observation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    static_pr_body: Option<presentation::StaticBody>,
    source_literal_sequence_complete: bool,
    local_component: Option<LocalEvidence>,
    controller_action: &'static str,
    holds: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    project: String,
    source_base: &'static str,
    source_tree: &'static str,
    local_base: &'static str,
    baseline_observation_sha256: &'static str,
    baseline_trusted_sha256: &'static str,
    source_flattened_count: usize,
    source_roster: Vec<BranchRow>,
    actual_fixture_refs: BTreeMap<String, String>,
    represented_lifecycle: lifecycle::Report,
    maintenance: super::maintenance_branch::Report,
    maintenance_source_package_files: Vec<String>,
    maintenance_lock_owner: String,
    maintenance_lock_owner_count: usize,
    quota_usage_scope: &'static str,
    full_source_artifact_complete: bool,
    common_live_source_plan: bool,
    actual_registry_verified: bool,
    remote_stage: bool,
}

type StageMap = BTreeMap<&'static str, LocalEvidence>;
type RefMap = BTreeMap<String, String>;

fn staged(project: &str, fixed: &Source, inputs: Vec<Stage>) -> Result<(StageMap, RefMap), String> {
    if inputs.len() != if project == PI { 1 } else { 2 } {
        return Err(INVALID.into());
    }
    let mut components = BTreeMap::new();
    let mut refs = BTreeMap::from([("refs/heads/main".to_owned(), fixed.local.to_owned())]);
    for stage in inputs {
        let known = known_stage(project, &stage.kind)?;
        if stage.review_sha256 != known.review
            || stage.target_tree != known.tree
            || stage.local_commit.len() != fixed.local.len()
            || !stage
                .local_commit
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            || components.contains_key(known.branch)
        {
            return Err(INVALID.into());
        }
        let receipt = original_tree_pins::reviewed_live_stage_receipt(
            stage.request,
            &stage.kind,
            known.review,
            &stage.target_tree,
            &stage.local_commit,
        )?;
        if receipt["source_base"] != fixed.base
            || receipt["source_tree"] != fixed.tree
            || receipt["local_base"] != fixed.local
            || receipt["source_branch"] != known.branch
            || receipt["source_observation_sha256"] != known.observation
            || receipt["source_trusted_sha256"] != fixed.trusted
            || receipt["review_sha256"] != known.review
            || receipt["whole_artifact_complete"] != false
            || receipt["remote_stage"] != false
        {
            return Err(INVALID.into());
        }
        let branch_ref = format!("refs/heads/renovo/{}/{}", fixed.local, known.tree);
        if refs
            .insert(branch_ref, stage.local_commit.clone())
            .is_some()
        {
            return Err(INVALID.into());
        }
        components.insert(
            known.branch,
            LocalEvidence {
                kind: stage.kind,
                review_sha256: stage.review_sha256,
                source_observation_sha256: known.observation.to_owned(),
                exact_baseline_observation: known.observation == fixed.observation,
                target_tree: stage.target_tree,
                local_commit: stage.local_commit,
                receipt,
            },
        );
    }
    let observed = crate::git::checked_original_fixture_refs(fixed.local, fixed.tree, &refs)?;
    Ok((components, observed))
}

fn represented_group(
    name: &str,
    members: &[complete_tree_candidate::Proposal],
    evidence: &LocalEvidence,
) -> Result<(Group, Value), String> {
    let mut updates = Vec::new();
    let mut flags = Vec::new();
    let mut selected = Vec::new();
    let mut action = false;
    for (i, row) in members.iter().enumerate() {
        if row.pending || row.source_branch_name != name {
            return Err(INVALID.into());
        }
        let current = row.current_value.as_ref().ok_or(INVALID)?;
        let package = row.name.as_ref().ok_or(INVALID)?;
        let datasource = row.datasource.as_ref().ok_or(INVALID)?;
        let target = if row.manager == "npm"
            && row.kind == "pin"
            && row.dep_type.as_deref() == Some("devDependencies")
            && datasource == "npm"
            && row.digest.is_none()
        {
            let value = row.value.as_ref().ok_or(INVALID)?;
            selected.push(json!([package, current, value]));
            value.clone()
        } else if evidence.kind == "eslint_mixed"
            && !action
            && row.manager == "github-actions"
            && row.kind == "pinDigest"
            && package == "actions/checkout"
            && datasource == "github-tags"
            && current == "v1"
            && row.value.as_deref() == Some("v1")
            && row.digest.as_deref() == Some(SYNTHETIC_ACTION)
            && evidence.receipt["action_position"] == i
            && evidence.receipt["action_ref"] == "v1"
            && evidence.receipt["action_commit"] == OBSERVED_ACTION
            && evidence.receipt["action_commit_readback_observed"] == true
        {
            // The baseline source digest is synthetic. Keep it unchanged in
            // the source roster; the separately verified exact local receipt
            // supplies the actual literal digest for this represented group.
            action = true;
            OBSERVED_ACTION.to_owned()
        } else {
            return Err(INVALID.into());
        };
        let dep = Dependency {
            current: current.clone(),
            datasource: datasource.clone(),
            file: row.file.clone(),
            manager: row.manager.into(),
            name: package.clone(),
        };
        flags.push(json!({
            "file": dep.file, "manager": dep.manager, "datasource": dep.datasource,
            "name": dep.name, "current": dep.current, "next": target,
            "automerge": row.source_automerge, "platform_automerge": row.source_platform_automerge,
            "automerge_type": row.source_automerge_type,
        }));
        updates.push(Update { dep, next: target });
    }
    if evidence.receipt["selected"] != json!(selected)
        || action != (evidence.kind == "eslint_mixed")
    {
        return Err(INVALID.into());
    }
    Ok((
        Group {
            name: name.into(),
            updates,
        },
        json!(flags),
    ))
}

pub fn inspect(request: Request) -> Result<Report, String> {
    if request.schema != 1 {
        return Err(INVALID.into());
    }
    let (config, maintenance) = request.candidate_request.whole_lifecycle_context()?;
    let literal = complete_tree_artifact::inspect(request.candidate_request)?;
    let candidates = literal.candidates;
    let project = candidates.extraction.project.clone();
    let fixed = source(&project)?;
    if !candidates.finite_complete_tree_source_candidate_complete
        || candidates.extraction.commit != fixed.base
        || candidates.extraction.tree != fixed.tree
        || candidates.basis.base != fixed.base
        || candidates.observation_sha256 != fixed.observation
        || candidates.trusted_sha256 != fixed.trusted
        || candidates.flattened.len() != fixed.flat
        || candidates.branches.len() != fixed.branches.len()
        || literal.source_literal_artifact_witness.len() != fixed.branches.len()
    {
        return Err(INVALID.into());
    }
    let maintenance_view = serde_json::to_value(&maintenance).map_err(|_| INVALID)?;
    if maintenance_view["basis"] != json!(candidates.basis)
        || maintenance_view["finite_maintenance_policy_complete"] != true
        || maintenance_view["source_proposal"] != true
        || maintenance_view["artifact_complete"] != false
        || maintenance_view["proposal"]["lock_path"] != candidates.basis.lock_path
    {
        return Err(INVALID.into());
    }
    let (mut stages, refs) = staged(&project, &fixed, request.components)?;
    let profile = (request.include_presentation || request.include_static_pr_body)
        .then(|| presentation::Profile::capture(&config));
    let mut branches = Vec::new();
    let mut desired = Vec::new();
    let mut flags = Vec::new();
    let mut order = Vec::new();
    let mut maintenance_files = Vec::new();
    for ((branch, witness), (expected_name, count)) in candidates
        .branches
        .iter()
        .zip(&literal.source_literal_artifact_witness)
        .zip(fixed.branches)
    {
        if branch.name != *expected_name
            || witness.branch != *expected_name
            || !branch.finite_membership_complete
            || branch.member_indices.len() != *count
        {
            return Err(INVALID.into());
        }
        let members = branch
            .member_indices
            .iter()
            .map(|i| candidates.flattened.get(*i).cloned().ok_or(INVALID))
            .collect::<Result<Vec<_>, _>>()?;
        let component = stages.remove(branch.name.as_str());
        let mut holds = vec!["whole_original_artifact_incomplete"];
        if let Some(evidence) = &component {
            let (group, members_flags) = represented_group(&branch.name, &members, evidence)?;
            order.push(branch.name.clone());
            flags.push(json!({"base":fixed.local,"group":branch.name,"members":members_flags}));
            desired.push(group);
            holds.push("local_component_only");
        } else {
            match branch.name.as_str() {
                MAINTENANCE => {
                    for member in &members {
                        if member.kind != "lockFileMaintenance"
                            || member.name.is_some()
                            || member.datasource.is_some()
                            || member.value.is_some()
                        {
                            return Err(INVALID.into());
                        }
                        maintenance_files.push(member.file.clone());
                    }
                    holds.push("maintenance_worker_unverified");
                }
                "renovate/github-actions-non-major-updates" if project == PI => {
                    if witness.source_literal_sequence_complete {
                        return Err(INVALID.into());
                    }
                    holds.push("source_literal_failure");
                    holds.push("actual_digest_artifact_unverified");
                }
                "renovate/jdx-jactionlint-replacement" if project == PI => {
                    holds.push("replacement_worker_unverified");
                }
                _ => return Err(INVALID.into()),
            }
        }
        let presentation = profile
            .as_ref()
            .map(|p| p.observe(&branch.name, &members, &candidates.extraction.inventory));
        let static_pr_body = if request.include_static_pr_body {
            presentation.as_ref().map(|p| p.static_body(&members))
        } else {
            None
        };
        branches.push(BranchRow {
            source_branch: branch.name.clone(),
            presentation: presentation.filter(|_| request.include_presentation),
            static_pr_body,
            source_members: members,
            source_literal_sequence_complete: witness.source_literal_sequence_complete,
            local_component: component,
            controller_action: "hold_incomplete",
            holds,
        });
    }
    if !stages.is_empty()
        || maintenance_files
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            != if project == PI {
                vec!["pnpm-workspace.yaml", "package.json"]
            } else {
                vec!["package.json"]
            }
    {
        return Err(INVALID.into());
    }
    // An actual local candidate is not an open provider PR. Invoke the pure
    // controller on represented groups only, with the actual incomplete
    // scope and no fabricated remote identity or authorization.
    let snapshot = json!({
        "base": fixed.local, "complete": false, "desired": desired, "open": [],
        "policy": {"dependencyDashboard":true,"automerge":false,"prConcurrentLimit":0,"prHourlyLimit":0},
        "repository_lifecycle_policy":{"base":fixed.local,"config":config,"config_sha256":candidates.basis.config_sha256},
        "group_merge_intents": flags, "pr_creation_order": order, "created_last_hour": null,
    });
    let represented_lifecycle =
        lifecycle::evaluate(&serde_json::to_vec(&snapshot).map_err(|_| INVALID)?)?;
    let mut expected_groups = order;
    expected_groups.sort_unstable();
    if represented_lifecycle.dashboard_update.is_some()
        || represented_lifecycle.expected_base != fixed.local
        || represented_lifecycle
            .decisions
            .iter()
            .map(|decision| &decision.group)
            .ne(expected_groups.iter())
        || represented_lifecycle.decisions.iter().any(|d| {
            d.action != lifecycle::Intent::HoldIncomplete
                || d.number.is_some()
                || d.expected_head.is_some()
        })
    {
        return Err(INVALID.into());
    }
    Ok(Report {
        schema: 1,
        project,
        source_base: fixed.base,
        source_tree: fixed.tree,
        local_base: fixed.local,
        baseline_observation_sha256: fixed.observation,
        baseline_trusted_sha256: fixed.trusted,
        source_flattened_count: candidates.flattened.len(),
        source_roster: branches,
        actual_fixture_refs: refs,
        represented_lifecycle,
        maintenance,
        maintenance_source_package_files: maintenance_files,
        maintenance_lock_owner: candidates.basis.lock_path,
        maintenance_lock_owner_count: 1,
        quota_usage_scope: "synthetic_review_observation_not_live_prs",
        full_source_artifact_complete: false,
        common_live_source_plan: false,
        actual_registry_verified: false,
        remote_stage: false,
    })
}
