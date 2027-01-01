//! Isolated ordinary Pi nodenv update. Only a freshly recomputed proposal
//! for the exact inert tree may change the version file. Runtime, package
//! worker, registry, sibling branches and provider approval stay separate.
use super::{
    INVALID, complete_tree_artifact, complete_tree_candidate, digest, fingerprint, groups,
};
use crate::git;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PATH: &str = ".node-version";
const BRANCH: &str = "renovate/node-24.x";
const OLD: &str = "24.19.0";
const NEW: &str = "24.22.3";
const SOURCE: &str = "c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879";
const TREE: &str = "3cd5ddbb4e79c2ad4f532a863da689af32ea04db3fe5b331b48ce05953b365f4";
const LOCAL: &str = "4a91672b3b07f620b6cc79bcb78150617f0560d9386833b7337480192ea0e9ec";
const TARGET: &str = "3db13f5d58c6a0636af62aa7394b3334e4155dab0e73309c355140c3a2161c15";
const OBSERVED: &str = "7cd7dd6240b6c5ca51bf65f562ab0fa2d4a2f4ca1beff23cff60d3ae15b15252";
const TRUSTED: &str = "8f76898a62f73298fe60daa54323c39471a70d98ffff249cdf170e51ee3ebb5b";
// Provenance of the frozen release labels and UTC days, not assertions of
// current registry coverage or of a runtime check on the user's repository.
const WITNESS: &str = "543eafaefe27c61c45eb955bf1def98c8d63640862dcfcf4b9fb3427cd3dae3f";
const CATALOG: &str = "aaa6a993d97f331d98fab7919298fef21eb0d20176c802c08c35f2d2a0f28212";
const ARCHIVE: &str = "4f2b175a6d53a5c617a80dba2676238a0688cef28c6da4eba35c7d844e66fcfb";

type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    candidate_request: complete_tree_candidate::Request,
    local_base: String,
    source_tree: String,
}

#[derive(Debug, Serialize)]
struct Summary {
    branch: String,
    members: usize,
    literal_complete: bool,
    changed_paths: Vec<String>,
    operational_holds: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Receipt {
    schema: u8,
    source_base: &'static str,
    source_tree: &'static str,
    local_base: &'static str,
    source_branch: &'static str,
    source_observation_sha256: String,
    source_trusted_sha256: String,
    old_value: &'static str,
    new_value: &'static str,
    old_file_sha256: String,
    new_file_sha256: String,
    engine_resolution: String,
    target_tree: &'static str,
    source_witness_sha256: &'static str,
    catalog_sha256: &'static str,
    archive_sha256: &'static str,
    source_roster: Vec<Summary>,
    review_sha256: String,
    local_file_reviewed: bool,
    synthetic_release_catalog: bool,
    exact_release_time_verified: bool,
    actual_registry_verified: bool,
    runtime_verified: bool,
    whole_artifact_complete: bool,
    remote_stage: bool,
}

struct Prepared {
    receipt: Receipt,
    originals: Files,
    changes: Files,
}

// No deserialized or caller-provided file map can construct this proof.
pub(crate) struct Approved(Prepared);

impl Approved {
    pub(crate) fn base(&self) -> &str {
        self.0.receipt.local_base
    }
    pub(crate) fn source_tree(&self) -> &str {
        self.0.receipt.source_tree
    }
    pub(crate) fn target_tree(&self) -> &str {
        self.0.receipt.target_tree
    }
    pub(crate) fn originals(&self) -> &Files {
        &self.0.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.0.changes
    }
}

fn engine_resolution(candidates: &complete_tree_candidate::Report) -> Result<String, String> {
    let mut engines = candidates
        .occurrence_reviews
        .iter()
        .filter(|r| r.manager == "npm" && r.name == "node" && r.file == "package.json");
    let row = engines.next().ok_or(INVALID)?;
    let current = row.source_current.as_deref().ok_or(INVALID)?;
    if engines.next().is_some()
        || current.strip_prefix('v') != Some(NEW)
        || !row.complete
        || row.source_skip_reason.is_some()
        || !row.proposals.is_empty()
    {
        return Err(INVALID.into());
    }
    Ok(current.to_owned())
}

fn roster(report: &complete_tree_artifact::Report) -> Result<Vec<Summary>, String> {
    let branches = &report.candidates.branches;
    if branches.len() != 5 || report.source_literal_artifact_witness.len() != branches.len() {
        return Err(INVALID.into());
    }
    branches
        .iter()
        .zip(&report.source_literal_artifact_witness)
        .map(|(branch, witness)| {
            if branch.name != witness.branch
                || !branch.finite_membership_complete
                || witness.operational_holds.is_empty()
            {
                return Err(INVALID.into());
            }
            Ok(Summary {
                branch: branch.name.clone(),
                members: branch.member_indices.len(),
                literal_complete: witness.source_literal_sequence_complete,
                changed_paths: witness
                    .changed_files
                    .iter()
                    .map(|f| f.path.clone())
                    .collect(),
                operational_holds: witness.operational_holds.clone(),
            })
        })
        .collect()
}

fn checked(request: Request) -> Result<Prepared, String> {
    if request.schema != 1 || request.local_base != LOCAL || request.source_tree != TREE {
        return Err(INVALID.into());
    }
    let (report, mut files) =
        complete_tree_artifact::inspect_with_files(request.candidate_request)?;
    let candidates = &report.candidates;
    if !candidates.finite_complete_tree_source_candidate_complete
        || candidates.extraction.project != "pi-speed-mode"
        || candidates.extraction.commit != SOURCE
        || candidates.extraction.tree != TREE
        || candidates.basis.base != SOURCE
        || candidates.observation_sha256 != OBSERVED
        || candidates.trusted_sha256 != TRUSTED
        || candidates.flattened.len() != 8
    {
        return Err(INVALID.into());
    }
    let source_roster = roster(&report)?;
    let engine_resolution = engine_resolution(candidates)?;
    let branch = candidates
        .branches
        .iter()
        .find(|b| b.name == BRANCH)
        .ok_or(INVALID)?;
    let [index] = branch.member_indices.as_slice() else {
        return Err(INVALID.into());
    };
    let row = candidates.flattened.get(*index).ok_or(INVALID)?;
    if row.manager != "nodenv"
        || row.file != PATH
        || row.name.as_deref() != Some("node")
        || row.datasource.as_deref() != Some("node-version")
        || row.source_url.as_deref() != Some("https://github.com/nodejs/node")
        || row.kind != "minor"
        || row.bucket != Some("non-major")
        || row.current_value.as_deref() != Some(OLD)
        || row.current_version.as_deref() != Some("v24.19.0")
        || row.release.as_deref() != Some(engine_resolution.as_str())
        || row.value.as_deref() != Some(NEW)
        || row.source_branch_name != BRANCH
        || row.pending
        || !row.pending_versions.is_empty()
        || row.lockfile_update
        || row.executable
        || !row.source_automerge
        || row.source_platform_automerge
        || row.source_automerge_type != groups::MergeType::Pr
    {
        return Err(INVALID.into());
    }
    let witness = report
        .source_literal_artifact_witness
        .iter()
        .find(|w| w.branch == BRANCH && w.source_literal_sequence_complete)
        .ok_or(INVALID)?;
    let [edit] = witness.changed_files.as_slice() else {
        return Err(INVALID.into());
    };
    let old = files.remove(PATH).ok_or(INVALID)?;
    if edit.path != PATH
        || old != format!("{OLD}\n")
        || edit.contents != format!("{NEW}\n")
        || edit.before_sha256 != digest(&old)
        || edit.after_sha256 != digest(&edit.contents)
        || witness.operational_holds != ["held_node_runtime_unverified"]
    {
        return Err(INVALID.into());
    }
    let originals = Files::from([(PATH.to_owned(), old)]);
    let changes = Files::from([(PATH.to_owned(), edit.contents.clone())]);
    git::check_original_node_tree(LOCAL, TREE, &originals)?;
    // The digest also binds every source branch and hold. Approving this
    // component never approves sibling changes or execution of Node.
    let review_sha256 = fingerprint(&(
        [
            "renovo-original-pi-nodenv-v1",
            SOURCE,
            TREE,
            LOCAL,
            TARGET,
            BRANCH,
            PATH,
            OLD,
            NEW,
            engine_resolution.as_str(),
            edit.before_sha256.as_str(),
            edit.after_sha256.as_str(),
            OBSERVED,
            TRUSTED,
            WITNESS,
            CATALOG,
            ARCHIVE,
            "runtime-and-remote-unverified",
        ],
        &source_roster,
    ))?;
    let receipt = Receipt {
        schema: 1,
        source_base: SOURCE,
        source_tree: TREE,
        local_base: LOCAL,
        source_branch: BRANCH,
        source_observation_sha256: candidates.observation_sha256.clone(),
        source_trusted_sha256: candidates.trusted_sha256.clone(),
        old_value: OLD,
        new_value: NEW,
        old_file_sha256: edit.before_sha256.clone(),
        new_file_sha256: edit.after_sha256.clone(),
        engine_resolution,
        target_tree: TARGET,
        source_witness_sha256: WITNESS,
        catalog_sha256: CATALOG,
        archive_sha256: ARCHIVE,
        source_roster,
        review_sha256,
        local_file_reviewed: true,
        synthetic_release_catalog: true,
        exact_release_time_verified: false,
        actual_registry_verified: false,
        runtime_verified: false,
        whole_artifact_complete: false,
        remote_stage: false,
    };
    Ok(Prepared {
        receipt,
        originals,
        changes,
    })
}

fn approved(request: Request, expected: &str) -> Result<Approved, String> {
    let prepared = checked(request)?;
    if expected != prepared.receipt.review_sha256 {
        return Err(INVALID.into());
    }
    Ok(Approved(prepared))
}

pub fn verify(request: Request) -> Result<Receipt, String> {
    Ok(checked(request)?.receipt)
}

pub fn branch(request: Request, expected: &str) -> Result<Value, String> {
    let proposal = approved(request, expected)?;
    let local = git::create_original_node_branch(&proposal)?;
    Ok(
        json!({"source_branch":BRANCH,"local":local,"review_sha256":expected,
              "whole_artifact_complete":false,"runtime_verified":false,"remote_stage":false}),
    )
}

pub fn stage_check(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, String> {
    let proposal = approved(request, expected)?;
    git::check_original_node_stage(tree, commit, &proposal)?;
    Ok(
        json!({"source_branch":BRANCH,"files":1,"local_base":LOCAL,"tree":tree,"commit":commit,
              "review_sha256":expected,"reviewed_only":true,"runtime_verified":false,"remote_stage":false}),
    )
}

pub fn move_reviewed(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
    restore: bool,
) -> Result<Value, String> {
    let proposal = approved(request, expected)?;
    git::move_original_node(tree, commit, &proposal, restore)?;
    Ok(
        json!({"source_branch":BRANCH,"tree":tree,"commit":commit,"review_sha256":expected,
              "withdrawn":!restore,"restored":restore,"runtime_verified":false,"remote_stage":false}),
    )
}
