//! Dedicated original Pi and ESLint current-locked pin components and local fixture routes.
//! It never weakens generic root pin/workspace guards, interprets synthetic
//! release metadata as package authority, or publishes a real remote branch.
use super::{
    INVALID, complete_tree_artifact, complete_tree_candidate, digest,
    original_historical_range::ApprovedHistoricalLocal,
};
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
const ESLINT_PROJECT: &str = "eslint-plugin-with-tsc-error";
const ESLINT_SOURCE_BASE: &str = "8b38fd0dee9bfccf23cf63b02d4911f1bf218955";
const ESLINT_SOURCE_TREE: &str = "b471052086b802c7adeaeaf07ca51b741f07427f";
const ESLINT_LOCAL_BASE: &str = "70283b74d66f9d9255af58ba76c19005acaed634";
const ESLINT_BRANCH: &str = "renovate/definitelytyped";
const ESLINT_EXPECTED: [(&str, &str, &str); 2] = [
    ("@types/eslint", "^7.2.11", "7.2.11"),
    ("@types/estree", "^0.0.47", "0.0.47"),
];
const ESLINT_CONFIG_SHA: &str = "9a16a24865f516ff47967a64f5f88487c2df97275cc5fc310ac7b7c92aa6776a";
const ESLINT_ORIGINAL_MANIFEST_SHA: &str =
    "0697774c75c657374d276ae2e3dd4b8ee545683e362007e06a91bbb4f9dc3c39";
const ESLINT_ORIGINAL_LOCK_SHA: &str =
    "9bfba30f87e5f143462e93e410acfe07ede705aaeb50aef67e587a6ee63af7ad";
const ESLINT_CANDIDATE_MANIFEST_SHA: &str =
    "697fcc5a5cab5cc047e4c7852790f07a79743a3410fd0859677cad1d2976771a";
const ESLINT_CANDIDATE_LOCK_SHA: &str =
    "96ee28537db07b0609ce6cd33cd8583d63dbefa9ce78205a913d92125b21187b";
const ESLINT_EXAMPLE_MANIFEST_SHA: &str =
    "4937f21763e4d39ba8c59a11ffb58254a81241a6f1d1dba91d04666d244e19e4";
const ESLINT_EXAMPLE_LOCK_SHA: &str =
    "bdd437f2cd1ffd6ebb927bc7f7c246f757f78e585707b799195ea42c828ca9c5";
const ESLINT_GRAPH_PROJECTION_SHA: &str =
    "9b0caa736e7de41a7c846652aaba2d15aeb4d8d6ebc670ec8fb00953f3e51bdb";
const ESLINT_STANDALONE_REFERENCE_SHA: &str =
    "b9a8ca49da50f21c0ebc0fd983cfcff4034bd52629d8eaaada7d91fe6c061e77";
const ESLINT_STANDALONE_TOOL: &str = "yarn-deduplicate@6.0.2";

/// Internal Git checks may use only these exact synthetic base/tree pairs.
/// No generic project lock/marker rules are changed.
pub(crate) fn original_pin_lock_path(base: &str, source_tree: &str) -> Option<&'static str> {
    match (base, source_tree) {
        (LOCAL_BASE, SOURCE_TREE) => Some("pnpm-lock.yaml"),
        (ESLINT_LOCAL_BASE, ESLINT_SOURCE_TREE) => Some("yarn.lock"),
        _ => None,
    }
}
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
enum PreparedScope {
    Pi(Prepared),
    Eslint(PreparedEslint),
    EslintMixed(PreparedEslintMixed),
    Historical(Box<ApprovedHistoricalLocal>),
}
pub(crate) struct ReviewedOriginalPins(PreparedScope);
impl ReviewedOriginalPins {
    pub(super) fn from_historical(proof: ApprovedHistoricalLocal) -> Self {
        Self(PreparedScope::Historical(Box::new(proof)))
    }
    pub(crate) fn base(&self) -> &str {
        match &self.0 {
            PreparedScope::Pi(p) => p.receipt.local_base,
            PreparedScope::Eslint(p) => p.receipt.local_base,
            PreparedScope::EslintMixed(p) => p.receipt.local_base,
            PreparedScope::Historical(p) => p.base(),
        }
    }
    pub(crate) fn source_tree(&self) -> &str {
        match &self.0 {
            PreparedScope::Pi(p) => p.receipt.source_tree,
            PreparedScope::Eslint(p) => p.receipt.source_tree,
            PreparedScope::EslintMixed(p) => p.receipt.source_tree,
            PreparedScope::Historical(p) => p.source_tree(),
        }
    }
    pub(crate) fn originals(&self) -> &Files {
        match &self.0 {
            PreparedScope::Pi(p) => &p.originals,
            PreparedScope::Eslint(p) => &p.originals,
            PreparedScope::EslintMixed(p) => &p.originals,
            PreparedScope::Historical(p) => p.originals(),
        }
    }
    pub(crate) fn changes(&self) -> &Files {
        match &self.0 {
            PreparedScope::Pi(p) => &p.changes,
            PreparedScope::Eslint(p) => &p.changes,
            PreparedScope::EslintMixed(p) => &p.changes,
            PreparedScope::Historical(p) => p.changes(),
        }
    }
    pub(crate) fn is_mixed(&self) -> bool {
        matches!(self.0, PreparedScope::EslintMixed(_))
    }
    pub(crate) fn commit_message(&self) -> &'static [u8] {
        match &self.0 {
            PreparedScope::Pi(_) => {
                b"Pin original Pi development dependencies to locked versions\n"
            }
            PreparedScope::Eslint(_) => {
                b"Pin original ESLint definitelyTyped development dependencies to locked versions\n"
            }
            PreparedScope::EslintMixed(_) => {
                b"Pin original ESLint development dependencies and observed checkout digest\n"
            }
            PreparedScope::Historical(_) => {
                b"Update original ESLint compare-versions range to historical verified target\n"
            }
        }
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
    Ok(ReviewedOriginalPins(PreparedScope::Pi(prepared)))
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

/// Distinct original ESLint definitelyTyped finite component. The source
/// matcher excludes the exact unchanged examples project, not the generic
/// branch guard. A standalone highest no-op is an observed companion
/// reference, not an authenticated original post-update worker.
#[derive(Debug, Serialize)]
pub struct EslintReceipt {
    schema: u8,
    source_base: &'static str,
    source_tree: &'static str,
    local_base: &'static str,
    source_branch: &'static str,
    source_observation_sha256: String,
    source_trusted_sha256: String,
    graph_projection_sha256: String,
    config_sha256: String,
    examples_manifest_sha256: String,
    examples_lock_sha256: String,
    original_manifest_sha256: String,
    original_lock_sha256: String,
    candidate_manifest_sha256: String,
    candidate_lock_sha256: String,
    standalone_dedupe_tool: &'static str,
    standalone_dedupe_reference_sha256: &'static str,
    standalone_dedupe_noop_observed: bool,
    post_update_worker_executed: bool,
    examples_preserved_by_exact_tree: bool,
    selected: Vec<(String, String, String)>,
    pins: usize,
    repeat_pins: usize,
    review_sha256: String,
    exact_current_locked_graph_pins: bool,
    actual_registry_verified: bool,
    whole_artifact_complete: bool,
    remote_stage: bool,
}

impl EslintReceipt {
    fn review_digest(&self) -> String {
        let mut hash = Sha256::new();
        let mut field = |value: &str| {
            hash.update((value.len() as u64).to_be_bytes());
            hash.update(value.as_bytes());
        };
        for s in [
            "renovo-original-eslint-definitelytyped-locked-pins-v1",
            self.source_base,
            self.source_tree,
            self.local_base,
            self.source_branch,
            &self.source_observation_sha256,
            &self.source_trusted_sha256,
            &self.graph_projection_sha256,
            &self.config_sha256,
            &self.examples_manifest_sha256,
            &self.examples_lock_sha256,
            &self.original_manifest_sha256,
            &self.original_lock_sha256,
            &self.candidate_manifest_sha256,
            &self.candidate_lock_sha256,
            self.standalone_dedupe_tool,
            self.standalone_dedupe_reference_sha256,
            "standalone-observed-noop-only",
            "original-post-update-not-executed",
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

struct PreparedEslint {
    receipt: EslintReceipt,
    originals: Files,
    changes: Files,
}

fn checked_eslint(request: Request) -> Result<PreparedEslint, String> {
    if request.schema != 1
        || request.local_base != ESLINT_LOCAL_BASE
        || request.source_tree != ESLINT_SOURCE_TREE
    {
        return Err(INVALID.into());
    }
    let (report, files) = complete_tree_artifact::inspect_with_files(request.candidate_request)?;
    let candidates = &report.candidates;
    if candidates.extraction.project != ESLINT_PROJECT
        || candidates.extraction.commit != ESLINT_SOURCE_BASE
        || candidates.extraction.tree != ESLINT_SOURCE_TREE
        || candidates.basis.base != ESLINT_SOURCE_BASE
        || !candidates.finite_complete_tree_source_candidate_complete
        || candidates.flattened.len() != 13
        || candidates.branches.len() != 3
        || candidates
            .flattened
            .iter()
            .any(|p| !matches!(p.kind, "pin" | "pinDigest" | "lockFileMaintenance"))
        || candidates
            .extraction
            .inventory
            .iter()
            .any(|p| p.manager == "npm" && p.file != "package.json")
    {
        return Err(INVALID.into());
    }
    let branch = candidates
        .branches
        .iter()
        .find(|b| b.name == ESLINT_BRANCH && b.finite_membership_complete)
        .ok_or(INVALID)?;
    if branch.member_indices.len() != ESLINT_EXPECTED.len() {
        return Err(INVALID.into());
    }
    let mut selected = Vec::new();
    for (&index, (name, current, target)) in branch.member_indices.iter().zip(ESLINT_EXPECTED) {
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
            || p.source_branch_name != ESLINT_BRANCH
        {
            return Err(INVALID.into());
        }
        selected.push((name.to_owned(), current.to_owned(), target.to_owned()));
    }
    let literal = report
        .source_literal_artifact_witness
        .iter()
        .find(|b| b.branch == ESLINT_BRANCH && b.source_literal_sequence_complete)
        .ok_or(INVALID)?;
    let [manifest_edit] = literal.changed_files.as_slice() else {
        return Err(INVALID.into());
    };
    let manifest = files.get("package.json").ok_or(INVALID)?;
    let lock = files.get("yarn.lock").ok_or(INVALID)?;
    let config = files.get("renovate.json5").ok_or(INVALID)?;
    let example_manifest = files.get("examples/package.json").ok_or(INVALID)?;
    let example_lock = files.get("examples/yarn.lock").ok_or(INVALID)?;
    if manifest_edit.path != "package.json"
        || manifest_edit.before_sha256 != ESLINT_ORIGINAL_MANIFEST_SHA
        || manifest_edit.after_sha256 != ESLINT_CANDIDATE_MANIFEST_SHA
        || digest(&manifest_edit.contents) != ESLINT_CANDIDATE_MANIFEST_SHA
        || digest(manifest) != ESLINT_ORIGINAL_MANIFEST_SHA
        || digest(lock) != ESLINT_ORIGINAL_LOCK_SHA
        || digest(config) != ESLINT_CONFIG_SHA
        || digest(example_manifest) != ESLINT_EXAMPLE_MANIFEST_SHA
        || digest(example_lock) != ESLINT_EXAMPLE_LOCK_SHA
    {
        return Err(INVALID.into());
    }
    let graph = crate::lockfile::yarn::pins::reviewed_original_pins(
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
        || digest(graph.lock()) != ESLINT_CANDIDATE_LOCK_SHA
        || graph.projection_sha256() != ESLINT_GRAPH_PROJECTION_SHA
    {
        return Err(INVALID.into());
    }
    let originals = BTreeMap::from([
        ("package.json".into(), manifest.clone()),
        ("yarn.lock".into(), lock.clone()),
    ]);
    let changes = BTreeMap::from([
        ("package.json".into(), graph.manifest().to_owned()),
        ("yarn.lock".into(), graph.lock().to_owned()),
    ]);
    crate::git::check_original_pin_tree(ESLINT_LOCAL_BASE, ESLINT_SOURCE_TREE, &originals)?;
    let mut receipt = EslintReceipt {
        schema: 1,
        source_base: ESLINT_SOURCE_BASE,
        source_tree: ESLINT_SOURCE_TREE,
        local_base: ESLINT_LOCAL_BASE,
        source_branch: ESLINT_BRANCH,
        source_observation_sha256: candidates.observation_sha256.clone(),
        source_trusted_sha256: candidates.trusted_sha256.clone(),
        graph_projection_sha256: graph.projection_sha256().to_owned(),
        config_sha256: digest(config),
        examples_manifest_sha256: digest(example_manifest),
        examples_lock_sha256: digest(example_lock),
        original_manifest_sha256: digest(manifest),
        original_lock_sha256: digest(lock),
        candidate_manifest_sha256: digest(graph.manifest()),
        candidate_lock_sha256: digest(graph.lock()),
        standalone_dedupe_tool: ESLINT_STANDALONE_TOOL,
        standalone_dedupe_reference_sha256: ESLINT_STANDALONE_REFERENCE_SHA,
        standalone_dedupe_noop_observed: true,
        post_update_worker_executed: false,
        examples_preserved_by_exact_tree: true,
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
    Ok(PreparedEslint {
        receipt,
        originals,
        changes,
    })
}

fn approved_eslint(request: Request, expected: &str) -> Result<ReviewedOriginalPins, String> {
    let prepared = checked_eslint(request)?;
    if expected != prepared.receipt.review_sha256 {
        return Err(INVALID.into());
    }
    Ok(ReviewedOriginalPins(PreparedScope::Eslint(prepared)))
}

pub fn verify_eslint(request: Request) -> Result<EslintReceipt, String> {
    Ok(checked_eslint(request)?.receipt)
}

pub fn branch_eslint(request: Request, expected: &str) -> Result<serde_json::Value, String> {
    let proposal = approved_eslint(request, expected)?;
    let actual = crate::git::create_original_pin_branch(&proposal)?;
    Ok(
        serde_json::json!({"source_branch":ESLINT_BRANCH,"local":actual,"review_sha256":expected,
        "post_update_worker_executed":false,"remote_stage":false,"whole_artifact_complete":false}),
    )
}

pub fn stage_check_eslint(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, String> {
    let proposal = approved_eslint(request, expected)?;
    crate::git::check_original_pin_stage(tree, commit, &proposal)?;
    Ok(
        serde_json::json!({"source_branch":ESLINT_BRANCH,"files":2,"local_base":ESLINT_LOCAL_BASE,
        "tree":tree,"commit":commit,"review_sha256":expected,"reviewed_only":true,
        "post_update_worker_executed":false,"remote_stage":false,"whole_artifact_complete":false}),
    )
}

pub fn move_reviewed_eslint(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
    restore: bool,
) -> Result<serde_json::Value, String> {
    let proposal = approved_eslint(request, expected)?;
    crate::git::move_original_pin(tree, commit, &proposal, restore)?;
    Ok(
        serde_json::json!({"source_branch":ESLINT_BRANCH,"restored":restore,"withdrawn":!restore,
       "commit":commit,"review_sha256":expected,"post_update_worker_executed":false,
       "remote_stage":false,"whole_artifact_complete":false}),
    )
}

const ESLINT_MIXED_BRANCH: &str = "renovate/pin-dependencies";
const ESLINT_MIXED_NPM: [(&str, &str, &str); 9] = [
    ("@typescript-eslint/eslint-plugin", "^4.25.0", "4.25.0"),
    ("@typescript-eslint/parser", "^4.25.0", "4.25.0"),
    ("eslint", "^7.27.0", "7.27.0"),
    ("eslint-config-prettier", "^8.3.0", "8.3.0"),
    ("eslint-plugin-prettier", "^3.4.0", "3.4.0"),
    ("husky", "^6.0.0", "6.0.0"),
    ("lint-staged", "^11.0.0", "11.0.0"),
    ("prettier", "^2.3.0", "2.3.0"),
    ("typescript", "^4.2.4", "4.2.4"),
];
const MIXED_ACTION_POSITION: usize = 2;
const MIXED_WORKFLOW: &str = ".github/workflows/build.yml";
const MIXED_ACTION: &str = "actions/checkout";
const MIXED_ACTION_REF: &str = "v1";
const MIXED_ACTION_COMMIT: &str = "50fbc622fc4ef5163becd7fab6573eac35f8462e";
const MIXED_ACTION_OBSERVATION_SHA: &str =
    "80cfff7c59ab9f9a03d940947631d058b757d77ef3f5ee6b7593772f3241d7a8";
const MIXED_ORIGINAL_WORKFLOW_SHA: &str =
    "6f5922ffb867a6a64af2e87830afeddf225c81dd559e68a8453d78c1e3d89105";
const MIXED_CANDIDATE_WORKFLOW_SHA: &str =
    "c74977821d1628084623e60415bf771bd3cb8b7ec78b1ed6b0d863831f38d640";
const MIXED_CANDIDATE_MANIFEST_SHA: &str =
    "bef14af777ed07f868227ad14ea5d776a9590d8499b248fe9163926e4cf3c131";
const MIXED_CANDIDATE_LOCK_SHA: &str =
    "6674db7cdf7fcc4624a3ac36eaeea7d0130bc56ed2f4d514a3fb31049aca2ee6";
const MIXED_GRAPH_PROJECTION_SHA: &str =
    "4ca87168f30cf19061e733a54ed2d54d663428add4a5f42ad527fbbd3e44e1de";

/// A third, distinct finite component. The Action tag observation is an
/// exact read-only identity witness; it cannot establish archive or
/// runtime authority. The nine pinned dependencies borrow only existing
/// locked identities, as in the separate two-file ESLint component.
#[derive(Debug, Serialize)]
pub struct EslintMixedReceipt {
    schema: u8,
    source_base: &'static str,
    source_tree: &'static str,
    local_base: &'static str,
    source_branch: &'static str,
    source_observation_sha256: String,
    source_trusted_sha256: String,
    graph_projection_sha256: String,
    config_sha256: String,
    examples_manifest_sha256: String,
    examples_lock_sha256: String,
    original_manifest_sha256: String,
    original_lock_sha256: String,
    candidate_manifest_sha256: String,
    candidate_lock_sha256: String,
    workflow_path: &'static str,
    original_workflow_sha256: String,
    candidate_workflow_sha256: String,
    action_position: usize,
    action_name: &'static str,
    action_ref: &'static str,
    action_commit: &'static str,
    action_observation_sha256: &'static str,
    action_commit_readback_observed: bool,
    action_archive_verified: bool,
    action_runtime_verified: bool,
    standalone_dedupe_tool: &'static str,
    standalone_dedupe_reference_sha256: &'static str,
    standalone_dedupe_noop_observed: bool,
    post_update_worker_executed: bool,
    examples_preserved_by_exact_tree: bool,
    selected: Vec<(String, String, String)>,
    pins: usize,
    repeat_pins: usize,
    review_sha256: String,
    exact_current_locked_graph_pins: bool,
    actual_registry_verified: bool,
    whole_artifact_complete: bool,
    remote_stage: bool,
}
impl EslintMixedReceipt {
    fn review_digest(&self) -> String {
        let mut hash = Sha256::new();
        let mut field = |value: &str| {
            hash.update((value.len() as u64).to_be_bytes());
            hash.update(value.as_bytes());
        };
        for s in [
            "renovo-original-eslint-mixed-locked-pins-observed-action-v1",
            self.source_base,
            self.source_tree,
            self.local_base,
            self.source_branch,
            &self.source_observation_sha256,
            &self.source_trusted_sha256,
            &self.graph_projection_sha256,
            &self.config_sha256,
            &self.examples_manifest_sha256,
            &self.examples_lock_sha256,
            &self.original_manifest_sha256,
            &self.original_lock_sha256,
            &self.candidate_manifest_sha256,
            &self.candidate_lock_sha256,
            self.workflow_path,
            &self.original_workflow_sha256,
            &self.candidate_workflow_sha256,
            &self.action_position.to_string(),
            self.action_name,
            self.action_ref,
            self.action_commit,
            self.action_observation_sha256,
            "observed-commit-readback-only",
            "action-archive-runtime-not-verified",
            self.standalone_dedupe_tool,
            self.standalone_dedupe_reference_sha256,
            "standalone-observed-noop-only",
            "original-post-update-not-executed",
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
struct PreparedEslintMixed {
    receipt: EslintMixedReceipt,
    originals: Files,
    changes: Files,
}
fn checked_eslint_mixed(request: Request) -> Result<PreparedEslintMixed, String> {
    if request.schema != 1
        || request.local_base != ESLINT_LOCAL_BASE
        || request.source_tree != ESLINT_SOURCE_TREE
    {
        return Err(INVALID.into());
    }
    let (report, files) = complete_tree_artifact::inspect_with_files(request.candidate_request)?;
    let candidates = &report.candidates;
    if candidates.extraction.project != ESLINT_PROJECT
        || candidates.extraction.commit != ESLINT_SOURCE_BASE
        || candidates.extraction.tree != ESLINT_SOURCE_TREE
        || candidates.basis.base != ESLINT_SOURCE_BASE
        || !candidates.finite_complete_tree_source_candidate_complete
        || candidates.flattened.len() != 13
        || candidates.branches.len() != 3
        || candidates
            .flattened
            .iter()
            .any(|p| !matches!(p.kind, "pin" | "pinDigest" | "lockFileMaintenance"))
        || candidates
            .extraction
            .inventory
            .iter()
            .any(|p| p.manager == "npm" && p.file != "package.json")
    {
        return Err(INVALID.into());
    }
    let branch = candidates
        .branches
        .iter()
        .find(|b| b.name == ESLINT_MIXED_BRANCH && b.finite_membership_complete)
        .ok_or(INVALID)?;
    if branch.member_indices.len() != ESLINT_MIXED_NPM.len() + 1 {
        return Err(INVALID.into());
    }
    let mut selected = Vec::new();
    for (position, &index) in branch.member_indices.iter().enumerate() {
        let p = candidates.flattened.get(index).ok_or(INVALID)?;
        if p.pending
            || p.new_name.is_some()
            || p.executable
            || p.occurrence_ordinal.is_none()
            || p.source_branch_name != ESLINT_MIXED_BRANCH
        {
            return Err(INVALID.into());
        }
        if position == MIXED_ACTION_POSITION {
            if p.manager != "github-actions"
                || p.datasource.as_deref() != Some("github-tags")
                || p.file != MIXED_WORKFLOW
                || p.dep_type.as_deref() != Some("action")
                || p.kind != "pinDigest"
                || p.name.as_deref() != Some(MIXED_ACTION)
                || p.current_value.as_deref() != Some(MIXED_ACTION_REF)
                || p.current_version.as_deref() != Some(MIXED_ACTION_REF)
                || p.value.as_deref() != Some(MIXED_ACTION_REF)
                || p.current_digest.is_some()
                || p.digest.as_deref() != Some(MIXED_ACTION_COMMIT)
                || p.replace_string.as_deref() != Some("actions/checkout@v1")
            {
                return Err(INVALID.into());
            }
            continue;
        }
        let &(name, current, target) = ESLINT_MIXED_NPM.get(selected.len()).ok_or(INVALID)?;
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
        {
            return Err(INVALID.into());
        }
        selected.push((name.to_owned(), current.to_owned(), target.to_owned()));
    }
    if selected.len() != ESLINT_MIXED_NPM.len() {
        return Err(INVALID.into());
    }
    let literal = report
        .source_literal_artifact_witness
        .iter()
        .find(|b| b.branch == ESLINT_MIXED_BRANCH && b.source_literal_sequence_complete)
        .ok_or(INVALID)?;
    let [workflow_edit, manifest_edit] = literal.changed_files.as_slice() else {
        return Err(INVALID.into());
    };
    let manifest = files.get("package.json").ok_or(INVALID)?;
    let lock = files.get("yarn.lock").ok_or(INVALID)?;
    let workflow = files.get(MIXED_WORKFLOW).ok_or(INVALID)?;
    let config = files.get("renovate.json5").ok_or(INVALID)?;
    let example_manifest = files.get("examples/package.json").ok_or(INVALID)?;
    let example_lock = files.get("examples/yarn.lock").ok_or(INVALID)?;
    if manifest_edit.path != "package.json"
        || manifest_edit.before_sha256 != ESLINT_ORIGINAL_MANIFEST_SHA
        || manifest_edit.after_sha256 != MIXED_CANDIDATE_MANIFEST_SHA
        || digest(&manifest_edit.contents) != MIXED_CANDIDATE_MANIFEST_SHA
        || workflow_edit.path != MIXED_WORKFLOW
        || workflow_edit.before_sha256 != MIXED_ORIGINAL_WORKFLOW_SHA
        || workflow_edit.after_sha256 != MIXED_CANDIDATE_WORKFLOW_SHA
        || digest(&workflow_edit.contents) != MIXED_CANDIDATE_WORKFLOW_SHA
        || digest(manifest) != ESLINT_ORIGINAL_MANIFEST_SHA
        || digest(lock) != ESLINT_ORIGINAL_LOCK_SHA
        || digest(workflow) != MIXED_ORIGINAL_WORKFLOW_SHA
        || digest(config) != ESLINT_CONFIG_SHA
        || digest(example_manifest) != ESLINT_EXAMPLE_MANIFEST_SHA
        || digest(example_lock) != ESLINT_EXAMPLE_LOCK_SHA
    {
        return Err(INVALID.into());
    }
    let graph = crate::lockfile::yarn::pins::reviewed_original_pins(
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
        || digest(graph.lock()) != MIXED_CANDIDATE_LOCK_SHA
        || graph.projection_sha256() != MIXED_GRAPH_PROJECTION_SHA
    {
        return Err(INVALID.into());
    }
    let originals = BTreeMap::from([
        ("package.json".into(), manifest.clone()),
        ("yarn.lock".into(), lock.clone()),
        (MIXED_WORKFLOW.into(), workflow.clone()),
    ]);
    let changes = BTreeMap::from([
        ("package.json".into(), graph.manifest().to_owned()),
        ("yarn.lock".into(), graph.lock().to_owned()),
        (MIXED_WORKFLOW.into(), workflow_edit.contents.clone()),
    ]);
    crate::git::check_original_mixed_pin_tree(ESLINT_LOCAL_BASE, ESLINT_SOURCE_TREE, &originals)?;
    let mut receipt = EslintMixedReceipt {
        schema: 1,
        source_base: ESLINT_SOURCE_BASE,
        source_tree: ESLINT_SOURCE_TREE,
        local_base: ESLINT_LOCAL_BASE,
        source_branch: ESLINT_MIXED_BRANCH,
        source_observation_sha256: candidates.observation_sha256.clone(),
        source_trusted_sha256: candidates.trusted_sha256.clone(),
        graph_projection_sha256: graph.projection_sha256().to_owned(),
        config_sha256: digest(config),
        examples_manifest_sha256: digest(example_manifest),
        examples_lock_sha256: digest(example_lock),
        original_manifest_sha256: digest(manifest),
        original_lock_sha256: digest(lock),
        candidate_manifest_sha256: digest(graph.manifest()),
        candidate_lock_sha256: digest(graph.lock()),
        workflow_path: MIXED_WORKFLOW,
        original_workflow_sha256: digest(workflow),
        candidate_workflow_sha256: digest(&workflow_edit.contents),
        action_position: MIXED_ACTION_POSITION,
        action_name: MIXED_ACTION,
        action_ref: MIXED_ACTION_REF,
        action_commit: MIXED_ACTION_COMMIT,
        action_observation_sha256: MIXED_ACTION_OBSERVATION_SHA,
        action_commit_readback_observed: true,
        action_archive_verified: false,
        action_runtime_verified: false,
        standalone_dedupe_tool: ESLINT_STANDALONE_TOOL,
        standalone_dedupe_reference_sha256: ESLINT_STANDALONE_REFERENCE_SHA,
        standalone_dedupe_noop_observed: true,
        post_update_worker_executed: false,
        examples_preserved_by_exact_tree: true,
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
    Ok(PreparedEslintMixed {
        receipt,
        originals,
        changes,
    })
}
fn approved_eslint_mixed(request: Request, expected: &str) -> Result<ReviewedOriginalPins, String> {
    let prepared = checked_eslint_mixed(request)?;
    if expected != prepared.receipt.review_sha256 {
        return Err(INVALID.into());
    }
    Ok(ReviewedOriginalPins(PreparedScope::EslintMixed(prepared)))
}
pub fn verify_eslint_mixed(request: Request) -> Result<EslintMixedReceipt, String> {
    Ok(checked_eslint_mixed(request)?.receipt)
}
pub fn branch_eslint_mixed(request: Request, expected: &str) -> Result<serde_json::Value, String> {
    let proposal = approved_eslint_mixed(request, expected)?;
    let actual = crate::git::create_original_pin_branch(&proposal)?;
    Ok(
        serde_json::json!({"source_branch":ESLINT_MIXED_BRANCH,"local":actual,
        "review_sha256":expected,"post_update_worker_executed":false,
        "action_runtime_verified":false,"remote_stage":false,"whole_artifact_complete":false}),
    )
}
pub fn stage_check_eslint_mixed(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, String> {
    let proposal = approved_eslint_mixed(request, expected)?;
    crate::git::check_original_pin_stage(tree, commit, &proposal)?;
    Ok(
        serde_json::json!({"source_branch":ESLINT_MIXED_BRANCH,"files":3,"local_base":ESLINT_LOCAL_BASE,
        "tree":tree,"commit":commit,"review_sha256":expected,"reviewed_only":true,
        "post_update_worker_executed":false,"action_runtime_verified":false,
        "remote_stage":false,"whole_artifact_complete":false}),
    )
}
pub fn move_reviewed_eslint_mixed(
    request: Request,
    expected: &str,
    tree: &str,
    commit: &str,
    restore: bool,
) -> Result<serde_json::Value, String> {
    let proposal = approved_eslint_mixed(request, expected)?;
    crate::git::move_original_pin(tree, commit, &proposal, restore)?;
    Ok(
        serde_json::json!({"source_branch":ESLINT_MIXED_BRANCH,"restored":restore,"withdrawn":!restore,
        "commit":commit,"review_sha256":expected,"post_update_worker_executed":false,
        "action_runtime_verified":false,"remote_stage":false,"whole_artifact_complete":false}),
    )
}

/// The whole-tree readonly reconciler can consume the same checked receipt
/// and live local candidate without separately reinterpreting a serialized
/// receipt. Existing individual typed verify/branch/stage APIs are unchanged.
pub(super) fn reviewed_live_stage_receipt(
    request: Request,
    kind: &str,
    expected: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, String> {
    let (receipt, proposal) = match kind {
        "pi_pins" => {
            let p = checked(request)?;
            if expected != p.receipt.review_sha256 {
                return Err(INVALID.into());
            }
            (
                serde_json::to_value(&p.receipt).map_err(|_| INVALID)?,
                ReviewedOriginalPins(PreparedScope::Pi(p)),
            )
        }
        "eslint_definitelytyped" => {
            let p = checked_eslint(request)?;
            if expected != p.receipt.review_sha256 {
                return Err(INVALID.into());
            }
            (
                serde_json::to_value(&p.receipt).map_err(|_| INVALID)?,
                ReviewedOriginalPins(PreparedScope::Eslint(p)),
            )
        }
        "eslint_mixed" => {
            let p = checked_eslint_mixed(request)?;
            if expected != p.receipt.review_sha256 {
                return Err(INVALID.into());
            }
            (
                serde_json::to_value(&p.receipt).map_err(|_| INVALID)?,
                ReviewedOriginalPins(PreparedScope::EslintMixed(p)),
            )
        }
        _ => return Err(INVALID.into()),
    };
    crate::git::check_original_pin_stage(tree, commit, &proposal)?;
    Ok(receipt)
}
