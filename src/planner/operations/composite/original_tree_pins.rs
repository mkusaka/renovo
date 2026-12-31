//! Dedicated original Pi current-locked pin receipt and local fixture route.
//! It never weakens generic root pin/workspace guards, interprets synthetic
//! release metadata as package authority, or publishes a real remote branch.
use super::{INVALID, complete_tree_artifact, complete_tree_candidate, digest};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const PROJECT: &str = "pi-speed-mode";
const SOURCE_BASE: &str = "c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879";
const SOURCE_TREE: &str = "3cd5ddbb4e79c2ad4f532a863da689af32ea04db3fe5b331b48ce05953b365f4";
// The inert Git object fixture reconstructs the original complete tree with
// this deliberately different local parent (never the user's actual source
// commit). A caller cannot retarget this finite route to another repository.
const LOCAL_BASE: &str = "4a91672b3b07f620b6cc79bcb78150617f0560d9386833b7337480192ea0e9ec";
const BRANCH: &str = "renovate/pin-dependencies";
const EXPECTED: [(&str, &str, &str); 3] = [
    ("@earendil-works/pi-coding-agent", "^1.8.0", "1.11.0"),
    ("@types/node", "^26.6.11", "26.6.12"),
    ("typescript", "^7.0.2", "7.1.2"),
];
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
pub struct Receipt {
    schema: u8,
    source_base: &'static str,
    source_tree: &'static str,
    local_base: &'static str,
    source_branch: &'static str,
    source_observation_sha256: String,
    source_trusted_sha256: String,
    graph_projection_sha256: String,
    config_sha256: String,
    workspace_marker_sha256: String,
    original_manifest_sha256: String,
    original_lock_sha256: String,
    candidate_manifest_sha256: String,
    candidate_lock_sha256: String,
    selected: Vec<(String, String, String)>,
    pins: usize,
    repeat_pins: usize,
    review_sha256: String,
    exact_current_locked_graph_pins: bool,
    actual_registry_verified: bool,
    whole_artifact_complete: bool,
    remote_stage: bool,
}
impl Receipt {
    fn review_digest(&self) -> String {
        let mut hash = Sha256::new();
        let mut field = |value: &str| {
            hash.update((value.len() as u64).to_be_bytes());
            hash.update(value.as_bytes());
        };
        for s in [
            "renovo-original-pi-locked-pins-v1",
            self.source_base,
            self.source_tree,
            self.local_base,
            self.source_branch,
            &self.source_observation_sha256,
            &self.source_trusted_sha256,
            &self.graph_projection_sha256,
            &self.config_sha256,
            &self.workspace_marker_sha256,
            &self.original_manifest_sha256,
            &self.original_lock_sha256,
            &self.candidate_manifest_sha256,
            &self.candidate_lock_sha256,
        ] {
            field(s);
        }
        for (name, old, target) in &self.selected {
            field(name);
            field(old);
            field(target);
        }
        format!("{:x}", hash.finalize())
    }
}

struct Prepared {
    receipt: Receipt,
    originals: Files,
    changes: Files,
}
/// Only the typed exact graph + literal receipt and independently supplied
/// expected review digest can construct this local Git write proof.
pub(crate) struct ReviewedOriginalPins(Prepared);
impl ReviewedOriginalPins {
    pub(crate) fn base(&self) -> &str {
        self.0.receipt.local_base
    }
    pub(crate) fn source_tree(&self) -> &str {
        self.0.receipt.source_tree
    }
    pub(crate) fn originals(&self) -> &Files {
        &self.0.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.0.changes
    }
}
fn checked(request: Request) -> Result<Prepared, String> {
    if request.schema != 1 || request.local_base != LOCAL_BASE || request.source_tree != SOURCE_TREE
    {
        return Err(INVALID.into());
    }
    let (report, files) = complete_tree_artifact::inspect_with_files(request.candidate_request)?;
    let candidates = &report.candidates;
    if candidates.extraction.project != PROJECT
        || candidates.extraction.commit != SOURCE_BASE
        || candidates.extraction.tree != SOURCE_TREE
        || candidates.basis.base != SOURCE_BASE
        || !candidates.finite_complete_tree_source_candidate_complete
        || candidates.flattened.len() != 7
        || candidates.branches.len() != 4
        || candidates.flattened.iter().any(|p| {
            !matches!(
                p.kind,
                "pin" | "pinDigest" | "replacement" | "lockFileMaintenance"
            )
        })
    {
        return Err(INVALID.into());
    }
    let branch = candidates
        .branches
        .iter()
        .find(|b| b.name == BRANCH && b.finite_membership_complete)
        .ok_or(INVALID)?;
    if branch.member_indices.len() != EXPECTED.len() {
        return Err(INVALID.into());
    }
    let mut selected = Vec::new();
    for (&index, (name, current, target)) in branch.member_indices.iter().zip(EXPECTED) {
        let p = candidates.flattened.get(index).ok_or(INVALID)?;
        if p.manager != "npm"
            || p.datasource.as_deref() != Some("npm")
            || p.file != "package.json"
            || p.dep_type.as_deref() != Some("devDependencies")
            || p.kind != "pin"
            || p.name.as_deref() != Some(name)
            || p.current_value.as_deref() != Some(current)
            || p.current_version.as_deref() != Some(target)
            || p.value.as_deref() != Some(target)
            || p.digest.is_some()
            || p.pending
            || p.new_name.is_some()
            || p.executable
            || p.occurrence_ordinal.is_none()
            || p.source_branch_name != BRANCH
        {
            return Err(INVALID.into());
        }
        selected.push((name.to_owned(), current.to_owned(), target.to_owned()));
    }
    let literal = report
        .source_literal_artifact_witness
        .iter()
        .find(|b| b.branch == BRANCH && b.source_literal_sequence_complete)
        .ok_or(INVALID)?;
    let [manifest_edit] = literal.changed_files.as_slice() else {
        return Err(INVALID.into());
    };
    if manifest_edit.path != "package.json"
        || digest(&manifest_edit.contents) != manifest_edit.after_sha256
    {
        return Err(INVALID.into());
    }
    let manifest = files.get("package.json").ok_or(INVALID)?;
    let lock = files.get("pnpm-lock.yaml").ok_or(INVALID)?;
    let config = files.get("renovate.json5").ok_or(INVALID)?;
    let marker = files.get("pnpm-workspace.yaml").ok_or(INVALID)?;
    if digest(manifest) != manifest_edit.before_sha256 {
        return Err(INVALID.into());
    }
    // This pure E-side projector independently verifies all original lock
    // graph identities, selected installed versions and literal byte equality,
    // leaving the pre-existing tool document and marker unchanged.
    let graph = crate::lockfile::pnpm::pins::reviewed_original_pins(
        manifest,
        lock,
        config,
        &selected,
        &manifest_edit.contents,
    )
    .map_err(|_| INVALID)?;
    if graph.pins() != selected.len()
        || graph.repeat_pins() != 0
        || graph.manifest() != manifest_edit.contents
        || graph.lock() == lock
    {
        return Err(INVALID.into());
    }
    let originals = BTreeMap::from([
        ("package.json".into(), manifest.clone()),
        ("pnpm-lock.yaml".into(), lock.clone()),
    ]);
    let changes = BTreeMap::from([
        ("package.json".into(), graph.manifest().to_owned()),
        ("pnpm-lock.yaml".into(), graph.lock().to_owned()),
    ]);
    crate::git::check_original_pin_tree(LOCAL_BASE, SOURCE_TREE, &originals)?;
    let mut receipt = Receipt {
        schema: 1,
        source_base: SOURCE_BASE,
        source_tree: SOURCE_TREE,
        local_base: LOCAL_BASE,
        source_branch: BRANCH,
        source_observation_sha256: candidates.observation_sha256.clone(),
        source_trusted_sha256: candidates.trusted_sha256.clone(),
        graph_projection_sha256: graph.projection_sha256().to_owned(),
        config_sha256: digest(config),
        workspace_marker_sha256: digest(marker),
        original_manifest_sha256: digest(manifest),
        original_lock_sha256: digest(lock),
        candidate_manifest_sha256: digest(graph.manifest()),
        candidate_lock_sha256: digest(graph.lock()),
        selected,
        pins: graph.pins(),
        repeat_pins: graph.repeat_pins(),
        review_sha256: String::new(),
        exact_current_locked_graph_pins: true,
        actual_registry_verified: false,
        whole_artifact_complete: false,
        remote_stage: false,
    };
    receipt.review_sha256 = receipt.review_digest();
    Ok(Prepared {
        receipt,
        originals,
        changes,
    })
}
fn approved(request: Request, expected: &str) -> Result<ReviewedOriginalPins, String> {
    let prepared = checked(request)?;
    if expected != prepared.receipt.review_sha256 {
        return Err(INVALID.into());
    }
    Ok(ReviewedOriginalPins(prepared))
}
pub fn verify(request: Request) -> Result<Receipt, String> {
    Ok(checked(request)?.receipt)
}
pub fn branch(request: Request, expected: &str) -> Result<serde_json::Value, String> {
    let proposal = approved(request, expected)?;
    let actual = crate::git::create_original_pin_branch(&proposal)?;
    Ok(
        serde_json::json!({"source_branch":BRANCH,"local":actual,"review_sha256":expected,"remote_stage":false,"whole_artifact_complete":false}),
    )
}
pub fn stage_check(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, String> {
    let proposal = approved(request, expected)?;
    crate::git::check_original_pin_stage(tree, commit, &proposal)?;
    Ok(
        serde_json::json!({"source_branch":BRANCH,"files":2,"local_base":LOCAL_BASE,"tree":tree,"commit":commit,"review_sha256":expected,"reviewed_only":true,"remote_stage":false}),
    )
}
pub fn move_reviewed(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
    restore: bool,
) -> Result<serde_json::Value, String> {
    let proposal = approved(request, expected)?;
    crate::git::move_original_pin(tree, commit, &proposal, restore)?;
    Ok(
        serde_json::json!({"source_branch":BRANCH,"restored":restore,"withdrawn":!restore,"commit":commit,"review_sha256":expected,"remote_stage":false}),
    )
}
