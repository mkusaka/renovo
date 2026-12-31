//! Source-only draft: exact original historical ESLint ordinary range leaf
//! source candidate → literal → independent archive-bound graph component.
//! Unregistered until the separate current-pin gate has been verified. This
//! is read-only; no local or external branch, runtime or worker authority.
use super::{INVALID, complete_tree_artifact, complete_tree_candidate, digest, groups};
use crate::lockfile::yarn::{self, original_range::ReviewedHistoricalRangeLeaf};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const PROJECT: &str = "eslint-plugin-with-tsc-error";
const SOURCE_BASE: &str = "8b38fd0dee9bfccf23cf63b02d4911f1bf218955";
const SOURCE_TREE: &str = "b471052086b802c7adeaeaf07ca51b741f07427f";
const HISTORICAL_HEAD: &str = "872ff2814c8c1d70db14a2f7c504ff85752485ae";
const BRANCH: &str = "renovate/compare-versions-6.x";
const NAME: &str = "compare-versions";
const OLD: &str = "^3.6.0";
const NEW: &str = "^6.1.0";
const SOURCE_OBSERVATION: &str = "7bf34055202dd8dc6508ecb87a09a75e02253ccb891fbb046e9d92d478d9fd70";
const SOURCE_TRUSTED: &str = "839e4ac87646c076c2c1055d40a28e5969582da0406c8fb1e6806b27f537dd96";
const GRAPH_PROJECTION: &str = "8c86557cc7584f05ad7e439c14809a60aa6043d074296044c266d6c3e6a6ee79";
const EXAMPLES_MANIFEST: &str = "4937f21763e4d39ba8c59a11ffb58254a81241a6f1d1dba91d04666d244e19e4";
const EXAMPLES_LOCK: &str = "bdd437f2cd1ffd6ebb927bc7f7c246f757f78e585707b799195ea42c828ca9c5";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    candidate_request: complete_tree_candidate::Request,
    archive_reference: String,
}
#[derive(Debug, Serialize)]
struct GraphCounts {
    direct: usize,
    wildcard_peers: usize,
    records: usize,
    selectors: usize,
    edges: usize,
    sha512_fields: usize,
    legacy_sha1_fields: usize,
}
#[derive(Debug, Serialize)]
pub struct Receipt {
    schema: u8,
    source_base: &'static str,
    source_tree: &'static str,
    historical_pr: usize,
    historical_head: &'static str,
    source_branch: &'static str,
    package: &'static str,
    old_value: &'static str,
    new_value: &'static str,
    source_observation_sha256: String,
    source_trusted_sha256: String,
    config_sha256: String,
    examples_manifest_sha256: String,
    examples_lock_sha256: String,
    original_manifest_sha256: String,
    original_lock_sha256: String,
    candidate_manifest_sha256: String,
    candidate_lock_sha256: String,
    graph_projection_sha256: String,
    archive_reference_sha256: &'static str,
    old_archive_sha256: &'static str,
    new_archive_sha256: &'static str,
    graph: GraphCounts,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    component_sha256: String,
    archive_sri_verified: bool,
    source_timestamp_latest_synthetic: bool,
    actual_release_timestamp_latest_verified: bool,
    source_post_update_complete: bool,
    runtime_verified: bool,
    whole_artifact_complete: bool,
    executable: bool,
    remote_stage: bool,
}
impl Receipt {
    fn component_digest(&self) -> String {
        let mut hash = Sha256::new();
        for s in [
            "renovo-original-eslint-historical-range-source-graph-v1",
            self.source_base,
            self.source_tree,
            self.historical_head,
            self.source_branch,
            self.package,
            self.old_value,
            self.new_value,
            &self.source_observation_sha256,
            &self.source_trusted_sha256,
            &self.config_sha256,
            &self.examples_manifest_sha256,
            &self.examples_lock_sha256,
            &self.original_manifest_sha256,
            &self.original_lock_sha256,
            &self.candidate_manifest_sha256,
            &self.candidate_lock_sha256,
            &self.graph_projection_sha256,
            self.archive_reference_sha256,
            self.old_archive_sha256,
            self.new_archive_sha256,
            "source-timestamp-latest-synthetic",
            "source-post-update-not-executed",
            "source-merge-false-platform-true-pr",
        ] {
            hash.update((s.len() as u64).to_be_bytes());
            hash.update(s.as_bytes());
        }
        format!("{:x}", hash.finalize())
    }
}

/// Recompute all source candidate/literal evidence internally, select only
/// the exact single historical branch, then independently verify its
/// complete original Yarn graph, actual source target literal and frozen
/// two-archive receipt. A serialized candidate or arbitrary path/change
/// list is never input to the graph. No local Git operation is performed.
fn checked(request: Request) -> Result<(Receipt, ReviewedHistoricalRangeLeaf), String> {
    if request.schema != 1 {
        return Err(INVALID.into());
    }
    let (literal, files) = complete_tree_artifact::inspect_with_files(request.candidate_request)?;
    let candidates = &literal.candidates;
    if candidates.extraction.project != PROJECT
        || candidates.extraction.commit != SOURCE_BASE
        || candidates.extraction.tree != SOURCE_TREE
        || candidates.basis.base != SOURCE_BASE
        || !candidates.finite_complete_tree_source_candidate_complete
        || candidates.observation_sha256 != SOURCE_OBSERVATION
        || candidates.trusted_sha256 != SOURCE_TRUSTED
        || candidates.flattened.len() != 14
        || candidates.branches.len() != 4
        || candidates
            .extraction
            .inventory
            .iter()
            .any(|r| r.manager == "npm" && r.file != "package.json")
    {
        return Err(INVALID.into());
    }
    let branch = candidates
        .branches
        .iter()
        .find(|b| b.name == BRANCH && b.finite_membership_complete)
        .ok_or(INVALID)?;
    let [index] = branch.member_indices.as_slice() else {
        return Err(INVALID.into());
    };
    let member = candidates.flattened.get(*index).ok_or(INVALID)?;
    if member.manager != "npm"
        || member.datasource.as_deref() != Some("npm")
        || member.file != "package.json"
        || member.dep_type.as_deref() != Some("dependencies")
        || member.name.as_deref() != Some(NAME)
        || member.kind != "major"
        || member.bucket != Some("major")
        || member.current_value.as_deref() != Some(OLD)
        || member.current_version.as_deref() != Some("3.6.0")
        || member.release.as_deref() != Some("6.1.0")
        || member.value.as_deref() != Some(NEW)
        || member.digest.is_some()
        || member.new_name.is_some()
        || member.pending
        || member.lockfile_update
        || member.executable
        || member.source_is_bump
        || member.source_branch_name != BRANCH
        || member.source_group_name.is_some()
        || member.source_group_slug.is_some()
        || member.source_automerge
        || !member.source_platform_automerge
        || member.source_automerge_type != groups::MergeType::Pr
    {
        return Err(INVALID.into());
    }
    let witness = literal
        .source_literal_artifact_witness
        .iter()
        .find(|b| b.branch == BRANCH && b.source_literal_sequence_complete)
        .ok_or(INVALID)?;
    let [edit] = witness.changed_files.as_slice() else {
        return Err(INVALID.into());
    };
    let config = files.get("renovate.json5").ok_or(INVALID)?;
    let manifest = files.get("package.json").ok_or(INVALID)?;
    let lock = files.get("yarn.lock").ok_or(INVALID)?;
    let examples_manifest = files.get("examples/package.json").ok_or(INVALID)?;
    let examples_lock = files.get("examples/yarn.lock").ok_or(INVALID)?;
    if edit.path != "package.json"
        || edit.before_sha256 != digest(manifest)
        || edit.after_sha256 != digest(&edit.contents)
        || digest(examples_manifest) != EXAMPLES_MANIFEST
        || digest(examples_lock) != EXAMPLES_LOCK
    {
        return Err(INVALID.into());
    }
    let graph = yarn::original_range::review_compare_versions(
        manifest,
        lock,
        config,
        &edit.contents,
        &request.archive_reference,
    )?;
    if graph.projection_sha256() != GRAPH_PROJECTION || graph.manifest() != edit.contents {
        return Err(INVALID.into());
    }
    let counts = graph.graph();
    let graph_counts = GraphCounts {
        direct: counts.direct,
        wildcard_peers: counts.wildcard_peers,
        records: counts.records,
        selectors: counts.selectors,
        edges: counts.edges,
        sha512_fields: counts.sha512_fields,
        legacy_sha1_fields: counts.legacy_sha1_fields,
    };
    let mut receipt = Receipt {
        schema: 1,
        source_base: SOURCE_BASE,
        source_tree: SOURCE_TREE,
        historical_pr: 35,
        historical_head: HISTORICAL_HEAD,
        source_branch: BRANCH,
        package: NAME,
        old_value: OLD,
        new_value: NEW,
        source_observation_sha256: candidates.observation_sha256.clone(),
        source_trusted_sha256: candidates.trusted_sha256.clone(),
        config_sha256: digest(config),
        examples_manifest_sha256: digest(examples_manifest),
        examples_lock_sha256: digest(examples_lock),
        original_manifest_sha256: digest(manifest),
        original_lock_sha256: digest(lock),
        candidate_manifest_sha256: digest(graph.manifest()),
        candidate_lock_sha256: digest(graph.lock()),
        graph_projection_sha256: graph.projection_sha256().to_owned(),
        archive_reference_sha256: graph.archive_reference_sha256(),
        old_archive_sha256: graph.old_archive_sha256(),
        new_archive_sha256: graph.new_archive_sha256(),
        graph: graph_counts,
        source_automerge: member.source_automerge,
        source_platform_automerge: member.source_platform_automerge,
        source_automerge_type: member.source_automerge_type,
        component_sha256: String::new(),
        archive_sri_verified: true,
        source_timestamp_latest_synthetic: true,
        actual_release_timestamp_latest_verified: false,
        source_post_update_complete: false,
        runtime_verified: false,
        whole_artifact_complete: false,
        executable: false,
        remote_stage: false,
    };
    receipt.component_sha256 = receipt.component_digest();
    Ok((receipt, graph))
}
/// Read-only typed source/graph component. The actual source's unversioned
/// post-update worker and installs are still not executed; no approval.
pub fn verify(request: Request) -> Result<Receipt, String> {
    Ok(checked(request)?.0)
}
