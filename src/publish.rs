//! Pure validation of replacement contents for existing regular manifests.
//! Trusted callers must supply an immutable snapshot and a plan for its revision.
//! Filesystem metadata and SCM compare-and-swap belong to the eventual publisher.
use crate::{Group, providers};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;

/// A checked manifest-only patch. Does not confer permission to publish.
pub struct VerifiedPatch {
    revision: String,
    files: Files,
}

impl VerifiedPatch {
    pub fn revision(&self) -> &str {
        &self.revision
    }

    pub fn files(&self) -> &Files {
        &self.files
    }
}

/// Derive the entire expected diff using the trusted provider code. Do not use
/// worker output as the input to any subsequent manifest edits.
pub fn reconstruct(group: &Group, files: &Files) -> Result<Files, String> {
    reconstruct_with(group, files, &crate::custom::CustomManagers::default())
}

pub fn reconstruct_with(
    group: &Group,
    files: &Files,
    custom: &crate::custom::CustomManagers,
) -> Result<Files, String> {
    providers::go_companion::check(group, files)?;
    // Leave the established one-manifest check first. Its matcher
    // already verifies that every update belongs to that same file.
    if let [first, _, ..] = group.updates.as_slice() {
        let file = &first.dep.file;
        check_path(file)?;
        if !providers::bun_scope(file, files)
            && let Some(original) = files.get(file)
            && let Some(output) = providers::npm_batch::reconstruct(file, original, &group.updates)?
        {
            return Ok(Files::from([(file.clone(), output)]));
        }
    }
    replay::<true>(group, files, custom, |_, _, _| Ok(()))
}

// The ordinary path edits declarations, not solver/checksum artifacts.
// Checked artifact-specific branch constructors create their own patch
// after verifying the whole inputs, releases and demonstrated output.
fn ordinary_solver_artifact(file: &str) -> bool {
    const LOCKS: &[&str] = &[
        "package-lock.json",
        "npm-shrinkwrap.json",
        "pnpm-lock.yaml",
        "yarn.lock",
        "bun.lock",
        "bun.lockb",
        "Cargo.lock",
        "Gemfile.lock",
        "gems.locked",
        "Pipfile.lock",
        "poetry.lock",
        "uv.lock",
        "composer.lock",
    ];
    let name = file
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(['.', ' ']);
    LOCKS.iter().any(|lock| name.eq_ignore_ascii_case(lock))
        || providers::solver_companions::artifact(file)
}

fn check_path(file: &str) -> Result<(), String> {
    if file.contains(['\\', ':'])
        || file.chars().any(char::is_control)
        || file.split('/').any(|part| {
            matches!(part, "" | "." | "..")
                || part
                    .trim_end_matches(['.', ' '])
                    .eq_ignore_ascii_case(".git")
        })
    {
        return Err("invalid manifest path".into());
    }
    if providers::unity_editor::manifest(file) {
        return Err(providers::unity_editor::HOLD.into());
    }
    if ordinary_solver_artifact(file) {
        return Err("lock artifact requires paired verification".into());
    }
    Ok(())
}

fn transform(
    files: &Files,
    custom: &crate::custom::CustomManagers,
    current: &str,
    update: &crate::Update,
    mut observe: impl FnMut(&str, &crate::Update, &str) -> Result<(), String>,
) -> Result<String, String> {
    if update.dep.file == crate::lockfile::gradle::XML {
        return Err("Gradle verification metadata requires paired evidence".into());
    }
    let dep = &update.dep;
    let changed = if matches!(
        dep.manager.as_str(),
        crate::custom::MANAGER | crate::custom::JSON_MANAGER
    ) {
        // Custom managers may inspect these files but must not change a
        // requirement while silently retaining unrelated old hash rows.
        if crate::lockfile::pip::protected(&dep.file, current)
            || dep.file.bytes().any(|b| b.is_ascii_uppercase())
                && crate::lockfile::pip::protected(&dep.file.to_ascii_lowercase(), current)
        {
            return Err("hashed requirements require paired verification".into());
        }
        custom.edit(current, update)?
    } else {
        let native = providers::edit_scoped(
            current,
            update,
            providers::bun_scope(&dep.file, files),
            true,
        )?;
        observe(current, update, &native)?;
        native
    };
    if changed == current {
        return Err("empty manifest edit".into());
    }
    Ok(changed)
}

/// The plain patch and branch CLI has no independent Cargo/Bundler lock
/// review. Internal reconstructors remain pure transformations so explicit
/// paired lock paths can produce and then verify their manifest proposals.
pub fn check_unpaired_solver_companions(group: &Group, files: &Files) -> Result<(), String> {
    providers::reviewed_companions::ordinary(group, files)
}

/// Dry runs need the paths and evidence that every edit succeeds. The
/// planner sorts by path first, so only one replacement needs to stay live.
/// Unsorted caller-supplied groups must use reconstruct_with instead.
pub fn check_plan<'a>(
    group: &'a Group,
    files: &Files,
    custom: &crate::custom::CustomManagers,
) -> Result<Vec<&'a str>, String> {
    if group.updates.is_empty() {
        return Err("empty update group".into());
    }
    providers::mise::check(group, files)?;
    providers::terraform::check(group, files)?;
    providers::nuget::check(group, files)?;
    crate::lockfile::gradle::guard::direct(group)?;
    let mut paths = Vec::new();
    for chunk in group.updates.chunk_by(|a, b| a.dep.file == b.dep.file) {
        let path = chunk[0].dep.file.as_str();
        check_path(path)?;
        if paths.last().is_some_and(|previous| *previous >= path) {
            return Err("unordered planner group".into());
        }
        let original = files.get(path).ok_or("missing manifest")?;
        if chunk.len() > 1
            && !providers::bun_scope(path, files)
            && providers::npm_batch::check(path, original, chunk)?
        {
            paths.push(path);
            continue;
        }
        let mut seen = BTreeSet::new();
        let mut replacement: Option<String> = None;
        for update in chunk {
            if chunk.len() > 1 && !seen.insert((&update.dep.manager, &update.dep.name)) {
                return Err("duplicate planned dependency".into());
            }
            let current = replacement.as_deref().unwrap_or(original);
            replacement = Some(transform(files, custom, current, update, |_, _, _| Ok(()))?);
        }
        paths.push(path);
    }
    Ok(paths)
}

/// Check each non-custom transformation before it feeds the next one.
/// An observer can veto a native transformation but cannot substitute its own.
pub(crate) fn reconstruct_observed(
    group: &Group,
    files: &Files,
    custom: &crate::custom::CustomManagers,
    observe: impl FnMut(&str, &crate::Update, &str) -> Result<(), String>,
) -> Result<Files, String> {
    replay::<false>(group, files, custom, observe)
}

const MIN_MANIFEST_BATCH: usize = 3;

fn replay<const BATCH: bool>(
    group: &Group,
    files: &Files,
    custom: &crate::custom::CustomManagers,
    observe: impl FnMut(&str, &crate::Update, &str) -> Result<(), String>,
) -> Result<Files, String> {
    // Use the non-empty check itself to route short groups directly to
    // the same sequential implementation as observers. No separate
    // cutoff, ordering or per-run test is needed inside that path.
    if (1..2 * MIN_MANIFEST_BATCH).contains(&group.updates.len()) {
        return replay_nonempty::<false>(group, files, custom, observe);
    }
    if group.updates.is_empty() {
        return Err("empty update group".into());
    }
    replay_nonempty::<BATCH>(group, files, custom, observe)
}

fn replay_nonempty<'g, const BATCH: bool>(
    group: &'g Group,
    files: &Files,
    custom: &crate::custom::CustomManagers,
    mut observe: impl FnMut(&str, &crate::Update, &str) -> Result<(), String>,
) -> Result<Files, String> {
    providers::mise::check(group, files)?;
    providers::terraform::check(group, files)?;
    providers::nuget::check(group, files)?;
    providers::go_companion::check(group, files)?;
    crate::lockfile::gradle::guard::ordinary(group, files)?;
    providers::solver_companions::check(group, files)?;
    providers::bazel_registry_guard::check(group, files)?;
    providers::elm::check(group, files)?;
    let mut staged = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut sequential = |staged: &mut Files, updates: &'g [crate::Update]| -> Result<(), String> {
        for update in updates {
            let dep = &update.dep;
            let file = &dep.file;
            check_path(file)?;
            if !seen.insert((file, &dep.manager, &dep.name)) {
                return Err("duplicate planned dependency".into());
            }
            let original = files.get(file).ok_or("missing manifest")?;
            let current = staged.get(file).unwrap_or(original);
            let changed = transform(files, custom, current, update, &mut observe)?;
            staged.insert(file.clone(), changed);
        }
        Ok(())
    };
    // A pair saves just one scan at the cost of a per-file index.
    // This is a conservative cutoff, not a measured crossover.
    // Never reorder caller input or batch intermediate edits.
    if !BATCH || !group.updates.is_sorted_by(|a, b| a.dep.file <= b.dep.file) {
        sequential(&mut staged, &group.updates)?;
    } else {
        // Every path occurs in a single complete run. Only use a batch
        // on full success: replay the original edits for all other runs,
        // retaining the first sequential diagnostic.
        for chunk in group.updates.chunk_by(|a, b| a.dep.file == b.dep.file) {
            if chunk.len() >= MIN_MANIFEST_BATCH {
                let file = &chunk[0].dep.file;
                check_path(file)?;
                let original = files.get(file).ok_or("missing manifest")?;
                if !providers::bun_scope(file, files)
                    && let Ok(Some(output)) =
                        providers::npm_batch::reconstruct(file, original, chunk)
                {
                    staged.insert(file.clone(), output);
                    continue;
                }
            }
            sequential(&mut staged, chunk)?;
        }
    }
    providers::elm::check_candidate(&staged)?;
    Ok(staged)
}

/// Compare exact bytes for every replacement. Reject stale, missing, extra,
/// partially updated or reformatted content. Retain only trusted reconstruction.
pub fn validate(
    group: &Group,
    files: &Files,
    proposed: &Files,
    expected_revision: &str,
    observed_revision: &str,
) -> Result<VerifiedPatch, String> {
    validate_with(
        group,
        files,
        proposed,
        expected_revision,
        observed_revision,
        &crate::custom::CustomManagers::default(),
    )
}

pub fn validate_with(
    group: &Group,
    files: &Files,
    proposed: &Files,
    expected_revision: &str,
    observed_revision: &str,
    custom: &crate::custom::CustomManagers,
) -> Result<VerifiedPatch, String> {
    if !matches!(expected_revision.len(), 40 | 64)
        || !expected_revision.bytes().all(|b| b.is_ascii_hexdigit())
        || expected_revision.bytes().all(|b| b == b'0')
        || observed_revision != expected_revision
    {
        return Err("invalid or stale revision".into());
    }
    let expected = reconstruct_with(group, files, custom)?;
    if expected != *proposed {
        return Err("patch does not match the complete group".into());
    }
    crate::workspace::NpmTargets::new(expected.keys().map(String::as_str)).check(files)?;
    Ok(VerifiedPatch {
        revision: expected_revision.to_owned(),
        files: expected,
    })
}

/// Validate the exact owned batch before transferring its buffers to the patch.
/// No caller can replace the candidates between verification and publication.
pub fn validate_owned_locks(
    group: &Group,
    snapshot: &Files,
    candidates: Files,
    trusted: &[crate::lockfile::batch::Release],
    mut manifests: VerifiedPatch,
    observed_revision: &str,
    payloads: Option<&[crate::lockfile::batch::Payload]>,
) -> Result<VerifiedPatch, String> {
    use crate::lockfile::batch;
    if let Some(bytes) = payloads {
        batch::validate_archived(
            group,
            snapshot,
            &candidates,
            trusted,
            &manifests,
            observed_revision,
            bytes,
        )?;
    } else {
        batch::validate(
            group,
            snapshot,
            &candidates,
            trusted,
            &manifests,
            observed_revision,
        )?;
    }
    for (path, lock) in candidates {
        if manifests.files.insert(path, lock).is_some() {
            return Err("artifact overlaps manifest".into());
        }
    }
    Ok(manifests)
}

/// Bind validated artifacts to the precise manifest patch used during verification.
/// The publisher must compare both kinds of original blob with the same base.
pub fn with_locks(
    locks: &crate::lockfile::batch::VerifiedLocks<'_>,
) -> Result<VerifiedPatch, String> {
    let patch = locks.manifests();
    let mut files = patch.files.clone();
    for (path, lock) in locks.files() {
        if files.insert(path.clone(), lock.clone()).is_some() {
            return Err("artifact overlaps manifest".into());
        }
    }
    Ok(VerifiedPatch {
        revision: patch.revision.clone(),
        files,
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormulaGroup {
    name: String,
    #[serde(deserialize_with = "crate::lockfile::review::single_update")]
    updates: [crate::Update; 1],
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormulaInput<'a> {
    revision: &'a str,
    #[serde(deserialize_with = "crate::unique_json::object")]
    group: FormulaGroup,
    source: String,
    manifest_sha256: &'a str,
    #[serde(borrow, deserialize_with = "crate::unique_json::object")]
    approval: crate::lockfile::homebrew::Approval<'a>,
    archive_base64: &'a str,
}

const MAX_ARCHIVE: usize = crate::lockfile::homebrew::platforms::MAX_ARCHIVE;
pub const PLATFORM_INPUT_LIMIT: usize = 44 * 1024 * 1024;
const INVALID_FORMULA: &str = "invalid Homebrew transaction";

fn valid_formula_target(name: &str, base: &str) -> bool {
    matches!(base.len(), 40 | 64)
        && base
            .bytes()
            .all(|v| v.is_ascii_digit() || matches!(v, b'a'..=b'f'))
        && !base.bytes().all(|v| v == b'0')
        && !name.trim().is_empty()
}

fn formula_source_matches(source: &str, sha: &str) -> bool {
    use sha2::{Digest, Sha256};
    source.len() <= 16 * 1024 && format!("{:x}", Sha256::digest(source.as_bytes())) == sha
}

fn formula_archive(encoded: &str) -> Result<zeroize::Zeroizing<Vec<u8>>, &'static str> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if encoded.len() > MAX_ARCHIVE.div_ceil(3) * 4 {
        return Err(INVALID_FORMULA);
    }
    let raw = zeroize::Zeroizing::new(STANDARD.decode(encoded).map_err(|_| INVALID_FORMULA)?);
    if raw.len() > MAX_ARCHIVE {
        return Err(INVALID_FORMULA);
    }
    Ok(raw)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PlatformInput<'a> {
    revision: &'a str,
    #[serde(deserialize_with = "crate::unique_json::object")]
    group: FormulaGroup,
    source: String,
    manifest_sha256: &'a str,
    #[serde(borrow, deserialize_with = "crate::lockfile::review::fixed")]
    approvals: [crate::lockfile::homebrew::Approval<'a>; 4],
    #[serde(borrow)]
    archive_base64: [&'a str; 4],
}

/// Check the four platform archives together before creating a local ref.
/// Only a trusted controller may supply this envelope.
pub fn homebrew_platforms(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    if input.len() > PLATFORM_INPUT_LIMIT || !valid_formula_target(name, base) {
        return Err(INVALID_FORMULA);
    }
    let req: PlatformInput<'_> =
        crate::unique_json::from_object(input).map_err(|_| INVALID_FORMULA)?;
    if req.group.name != name
        || req.revision != base
        || !formula_source_matches(&req.source, req.manifest_sha256)
    {
        return Err(INVALID_FORMULA);
    }
    let update = &req.group.updates[0];
    let replacement = {
        let [a, b, c, d] = req.archive_base64;
        let archives = [
            formula_archive(a)?,
            formula_archive(b)?,
            formula_archive(c)?,
            formula_archive(d)?,
        ];
        crate::lockfile::homebrew::platforms::edit(
            &req.source,
            update,
            &req.approvals,
            archives.each_ref().map(|archive| archive.as_slice()),
        )
        .map_err(|_| INVALID_FORMULA)?
    };
    let path = &update.dep.file;
    let patch = VerifiedPatch {
        revision: base.to_owned(),
        files: Files::from([(path.clone(), replacement)]),
    };
    if !write_branch {
        return serde_json::to_value(patch.files).map_err(|_| INVALID_FORMULA);
    }
    let originals = Files::from([(path.clone(), req.source)]);
    let created =
        crate::git::create_branch(&patch, &originals).map_err(|_| "Homebrew publication failed")?;
    serde_json::to_value(created).map_err(|_| INVALID_FORMULA)
}

fn check_homebrew(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<(VerifiedPatch, Files), &'static str> {
    const INVALID: &str = INVALID_FORMULA;
    if input.len() > 16 * 1024 * 1024 || !valid_formula_target(name, base) {
        return Err(INVALID);
    }
    let request: FormulaInput<'_> = crate::unique_json::from_object(input).map_err(|_| INVALID)?;
    if request.group.name != name
        || request.revision != base
        || !formula_source_matches(&request.source, request.manifest_sha256)
    {
        return Err(INVALID);
    }
    let archive = formula_archive(request.archive_base64)?;
    let replacement = crate::lockfile::homebrew::edit(
        &request.source,
        &request.group.updates[0],
        &request.approval,
        &archive,
    )
    .map_err(|_| INVALID)?;
    let path = request.approval.file.to_owned();
    let patch = VerifiedPatch {
        revision: base.into(),
        files: Files::from([(path.clone(), replacement)]),
    };
    Ok((patch, Files::from([(path, request.source)])))
}

/// Reconstruct a single reviewed Formula change from a trusted private
/// envelope. No Git access. The caller must independently approve the
/// revision, manifest digest, URLs and archive digest.
pub fn homebrew_proposal(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<VerifiedPatch, &'static str> {
    check_homebrew(input, name, base).map(|(patch, _)| patch)
}

/// Bind the complete proposal to the actual committed blob and current HEAD.
/// Creates a local branch only. The working tree and index remain untouched.
pub fn branch_homebrew(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<crate::git::Published, &'static str> {
    let (patch, originals) = check_homebrew(input, name, base)?;
    crate::git::create_branch(&patch, &originals).map_err(|_| "Homebrew publication failed")
}

mod workspace_input;

/// A separate opt-in transaction for a reviewed, complete npm workspace.
/// The supervisor must bind the requested group and revision to the input.
pub fn workspace(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    const INVALID: &str = "invalid workspace transaction";
    if input.len() > 16 * 1024 * 1024 || name.trim().is_empty() {
        return Err(INVALID);
    }
    let request: workspace_input::Input =
        crate::unique_json::from_object(input).map_err(|_| INVALID)?;
    let members = request.members;
    if members.is_empty()
        || request.group.name != name
        || request.revision != base
        || request.files.len() != members.len() + 2
        || request.candidates.len() != 1
        || !request.candidates.contains_key("package-lock.json")
    {
        return Err(INVALID);
    }
    let manifests = reconstruct(&request.group, &request.files).map_err(|_| INVALID)?;
    let mut patch = validate(
        &request.group,
        &request.files,
        &manifests,
        &request.revision,
        base,
    )
    .map_err(|_| INVALID)?;
    let review = crate::lockfile::shared::Review {
        root: "package.json",
        members: &members,
        snapshot: &request.files,
        revision: base,
    };
    crate::lockfile::shared::validate(
        &review,
        &request.group,
        &request.candidates,
        &request.trusted,
        &patch,
    )
    .map_err(|_| INVALID)?;
    crate::lockfile::shared::verify_archives(&request.group, &request.trusted, &request.archives)
        .map_err(|_| INVALID)?;
    if !write_branch {
        return Ok(
            serde_json::json!({"verified":true,"members":members.len(),"updates":request.group.updates.len()}),
        );
    }
    for (path, body) in request.candidates {
        if patch.files.insert(path, body).is_some() {
            return Err(INVALID);
        }
    }
    let published = crate::git::create_workspace_branch(&patch, &request.files, &members)
        .map_err(|_| "workspace publication failed")?;
    serde_json::to_value(published).map_err(|_| INVALID)
}

fn pnpm_request(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<workspace_input::PnpmInput, &'static str> {
    const INVALID: &str = "invalid pnpm transaction";
    if input.len() > 16 * 1024 * 1024
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
        || base.bytes().all(|c| c == b'0')
        || name.trim().is_empty()
    {
        return Err(INVALID);
    }
    let request: workspace_input::PnpmInput =
        crate::unique_json::from_object(input).map_err(|_| INVALID)?;
    if request.revision != base || request.group.name != name {
        return Err(INVALID);
    }
    Ok(request)
}

/// A distinct sealed shared-pnpm proposal with all original member,
/// marker and lock bytes. The private whole-workspace verifier must
/// construct this authority; a generic VerifiedPatch cannot substitute.
pub(crate) struct PnpmWorkspaceProposal {
    patch: VerifiedPatch,
    originals: Files,
}

impl PnpmWorkspaceProposal {
    pub(crate) fn patch(&self) -> &VerifiedPatch {
        &self.patch
    }
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        self.patch.files()
    }
}

fn checked_pnpm_workspace(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<PnpmWorkspaceProposal, &'static str> {
    const INVALID: &str = "invalid pnpm workspace transaction";
    let request = pnpm_request(input, name, base).map_err(|_| INVALID)?;
    let files = crate::lockfile::pnpm::workspace::propose(
        &request.group,
        &request.files,
        &request.trusted,
        &request.archives,
    )
    .map_err(|_| INVALID)?;
    Ok(PnpmWorkspaceProposal {
        patch: VerifiedPatch {
            revision: request.revision,
            files,
        },
        originals: request.files,
    })
}

/// A reviewed marker is the literal member roster. Like verify-pnpm this
/// produces a proposal only. It cannot create or stage a branch.
pub fn pnpm_workspace(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked_pnpm_workspace(input, name, base)?.changes())
        .map_err(|_| "invalid pnpm workspace transaction")
}

/// Create a local branch only after verifying the complete proposal and
/// authenticating all original files and absence of competing tracked
/// inputs at the same base. This does not grant remote staging rights.
pub fn branch_pnpm_workspace(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = checked_pnpm_workspace(input, name, base)?;
    let published = crate::git::create_pnpm_workspace_branch(&proposal)
        .map_err(|_| "pnpm workspace publication failed")?;
    serde_json::to_value(published).map_err(|_| "invalid pnpm workspace transaction")
}

/// Read-only inspection of an exact live shared-pnpm candidate. The
/// complete original roster and independently reviewed cohort/lock
/// proposal are rechecked; this does not authorize ordinary remote stage.
pub fn stage_check_pnpm_workspace(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "pnpm workspace reviewed local stage check failed";
    let proposal = checked_pnpm_workspace(input, name, base)?;
    let files =
        crate::git::check_pnpm_workspace_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,
                         "reviewed_only":true,"remote_stage":false}),
    )
}

/// Recover only the exact withdrawn shared-pnpm candidate after the
/// complete same receipt and immutable original workspace are rechecked.
pub fn restore_pnpm_workspace(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "pnpm workspace restoration failed";
    let proposal = checked_pnpm_workspace(input, name, base)?;
    crate::git::restore_pnpm_workspace(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

/// The supervisor provides the reviewed plan and evidence. No candidate
/// replacement bytes are accepted from the worker.
pub fn pnpm(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    const INVALID: &str = "invalid pnpm transaction";
    let request = pnpm_request(input, name, base)?;
    let files = crate::lockfile::pnpm::propose(
        &request.group,
        &request.files,
        &request.trusted,
        &request.archives,
    )
    .map_err(|_| INVALID)?;
    if !write_branch {
        return serde_json::to_value(files).map_err(|_| INVALID);
    }
    crate::git::check_pnpm(base).map_err(|_| INVALID)?;
    let patch = VerifiedPatch {
        revision: request.revision,
        files,
    };
    let published =
        crate::git::create_branch(&patch, &request.files).map_err(|_| "pnpm publication failed")?;
    serde_json::to_value(published).map_err(|_| INVALID)
}

/// The supervisor provides the reviewed plan and evidence. No candidate
/// replacement bytes are accepted from the worker.
pub fn yarn(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    paired_leaf(input, name, base, write_branch, LeafKind::Yarn)
}

pub fn bun(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    paired_leaf(input, name, base, write_branch, LeafKind::Bun)
}

enum LeafKind {
    Yarn,
    Bun,
}

fn paired_leaf(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
    kind: LeafKind,
) -> Result<serde_json::Value, &'static str> {
    const INVALID: &str = "invalid leaf transaction";
    if input.len() > 16 * 1024 * 1024
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
        || base.bytes().all(|c| c == b'0')
        || name.trim().is_empty()
    {
        return Err(INVALID);
    }
    let request: workspace_input::LeafInput =
        crate::unique_json::from_object(input).map_err(|_| INVALID)?;
    if request.revision != base || request.group.name != name {
        return Err(INVALID);
    }
    let files = match kind {
        LeafKind::Yarn => {
            crate::lockfile::yarn::leaf::propose(&request.group, &request.files, &request.trusted)
        }
        LeafKind::Bun => {
            crate::lockfile::bun::leaf::propose(&request.group, &request.files, &request.trusted)
        }
    }
    .map_err(|_| INVALID)?;
    if !write_branch {
        return serde_json::to_value(files).map_err(|_| INVALID);
    }
    match kind {
        LeafKind::Yarn => crate::git::check_yarn(base),
        LeafKind::Bun => crate::git::check_bun(base),
    }
    .map_err(|_| INVALID)?;
    let patch = VerifiedPatch {
        revision: request.revision,
        files,
    };
    let published =
        crate::git::create_branch(&patch, &request.files).map_err(|_| "leaf publication failed")?;
    serde_json::to_value(published).map_err(|_| INVALID)
}

/// Publish only the source-bound graph proposal after checking all input blobs.
pub fn branch_cargo_update(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Cargo graph publication failed";
    let (originals, files) = crate::lockfile::cargo::graph::checked(input, name, base)?;
    crate::git::check_cargo_graph(base, &originals).map_err(|_| ERROR)?;
    let patch = VerifiedPatch {
        revision: base.into(),
        files,
    };
    let published = crate::git::create_branch(&patch, &originals).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

pub fn npm_update(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "npm graph publication failed";
    let (originals, files) = crate::lockfile::npm::checked(input, name, base)?;
    if !write_branch {
        return serde_json::to_value(files).map_err(|_| ERROR);
    }
    crate::git::check_workspace(base, &originals, &BTreeSet::new()).map_err(|_| ERROR)?;
    let patch = VerifiedPatch {
        revision: base.into(),
        files,
    };
    let published = crate::git::create_branch(&patch, &originals).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

pub fn gradle(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Gradle verification publication failed";
    let (originals, files) = crate::lockfile::gradle::checked(input, name, base)?;
    if !write_branch {
        return serde_json::to_value(files).map_err(|_| ERROR);
    }
    let patch = VerifiedPatch {
        revision: base.into(),
        files,
    };
    let published = crate::git::create_branch(&patch, &originals).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

pub fn pip_hashes(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "hashed requirements publication failed";
    let (originals, files) = crate::lockfile::pip::checked(input, name, base)?;
    if !write_branch {
        return serde_json::to_value(files).map_err(|_| ERROR);
    }
    let patch = VerifiedPatch {
        revision: base.into(),
        files,
    };
    let published = crate::git::create_branch(&patch, &originals).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Update;

    fn fixture() -> Result<(Group, Files), String> {
        let path = "web/package.json";
        let source = r#"{"dependencies":{"one":"1.0.0","two":"1.1.0"}}"#;
        let updates = providers::extract(path, source)?
            .into_iter()
            .map(|dep| Update {
                dep,
                next: "1.2.0".into(),
            })
            .collect();
        Ok((
            Group {
                name: "web".into(),
                updates,
            },
            Files::from([(path.into(), source.into())]),
        ))
    }

    #[test]
    fn observed_npm_updates_retain_intermediate_states_and_vetoes() -> Result<(), String> {
        let (mut group, files) = fixture()?;
        group.updates.reverse();
        let path = "web/package.json";
        let expected = reconstruct(&group, &files)?;
        let mut prior = files[path].clone();
        let mut count = 0;
        let result = reconstruct_observed(
            &group,
            &files,
            &crate::custom::CustomManagers::default(),
            |before, update, after| {
                assert_eq!(before, prior);
                assert_eq!(update, &group.updates[count]);
                count += 1;
                prior = after.to_owned();
                if count == 2 {
                    assert_eq!(after, expected[path]);
                    return Err("veto".into());
                }
                assert_ne!(after, expected[path]);
                Ok(())
            },
        );
        assert_eq!(count, 2);
        assert_eq!(result, Err("veto".into()));
        Ok(())
    }

    fn workspace_fixture() -> Result<(Group, Files), String> {
        let body = "{\r\n  \"name\": \"café\", \"dependencies\": {\"z\":\"~1.2.3\", \"local\":\"npm:@org/lib@^1.2.3\"},\r\n  \"devDependencies\":{\"a\":\"1.2.3\"}\r\n}\r\n";
        let mut files = Files::new();
        let mut updates = Vec::new();
        for path in ["a/package.json", "b/package.json", "c/package.json"] {
            let mut deps = providers::extract(path, body)?;
            deps.reverse(); // update order is independent of byte offsets
            updates.extend(deps.into_iter().map(|dep| Update {
                next: dep.current.replace("1.2.3", "1.20.333"),
                dep,
            }));
            files.insert(path.into(), body.to_owned());
        }
        Ok((
            Group {
                name: "weekly".into(),
                updates,
            },
            files,
        ))
    }

    #[test]
    fn sorted_npm_replay_batches_each_manifest_without_skipping_observers() -> Result<(), String> {
        let (mut group, files) = workspace_fixture()?;
        let custom = crate::custom::CustomManagers::default();
        assert_eq!(group.updates.len(), 9);
        // Leave one singleton alongside two complete manifest batches.
        group.updates.truncate(7);
        let mut sequential = Vec::new();
        let result = replay::<true>(&group, &files, &custom, |_, update, _| {
            sequential.push(update.dep.file.clone());
            Ok(())
        })?;
        assert_eq!(sequential, ["c/package.json"]);
        assert_eq!(
            result["a/package.json"],
            files["a/package.json"].replace("1.2.3", "1.20.333")
        );
        assert_eq!(result["a/package.json"], result["b/package.json"]);
        assert_eq!(result["c/package.json"].matches("1.20.333").count(), 1);
        assert_eq!(reconstruct(&group, &files)?, result);

        let mut count = 0;
        let replayed = reconstruct_observed(&group, &files, &custom, |_, update, _| {
            assert_eq!(update, &group.updates[count]);
            count += 1;
            Ok(())
        })?;
        assert_eq!(count, 7);
        assert_eq!(replayed, result);
        let veto = reconstruct_observed(&group, &files, &custom, |_, update, _| {
            if update.dep.file == "b/package.json" {
                return Err("veto".into());
            }
            Ok(())
        });
        assert_eq!(veto, Err("veto".into()));
        Ok(())
    }

    #[test]
    fn small_npm_groups_and_short_runs_keep_the_original_loop() -> Result<(), String> {
        let (group, files) = workspace_fixture()?;
        let custom = crate::custom::CustomManagers::default();
        let subset = |indices: &[usize]| {
            indices
                .iter()
                .map(|&i| group.updates[i].clone())
                .collect::<Vec<_>>()
        };
        let empty = Group {
            name: group.name.clone(),
            updates: Vec::new(),
        };
        let error = Err("empty update group".to_owned());
        assert_eq!(reconstruct(&empty, &files), error);
        assert_eq!(
            reconstruct_observed(&empty, &files, &custom, |_, _, _| Ok(())),
            error
        );
        // Each original path has three declarations. Specify positions
        // in that source group, then the positions needing ordered replay.
        let cases: &[(&[usize], &[usize])] = &[
            (&[0], &[0]),
            (&[0, 3], &[0, 3]),
            (&[0, 3, 6], &[0, 3, 6]),
            (&[0, 3, 4, 6], &[0, 3, 4, 6]),             // 1 + 2 + 1
            (&[0, 1, 2, 3, 4], &[0, 1, 2, 3, 4]),       // 3 + 2
            (&[0, 1, 3, 4, 6, 7], &[0, 1, 3, 4, 6, 7]), // 2 + 2 + 2
            (&[0, 1, 3, 4, 5, 6], &[0, 1, 6]),          // 2 + 3 + 1
            (&[0, 1, 2, 3, 4, 5], &[]),                 // 3 + 3
        ];
        for &(all, replayed) in cases {
            let selected = Group {
                name: group.name.clone(),
                updates: subset(all),
            };
            let mut seen = Vec::new();
            let result = replay::<true>(&selected, &files, &custom, |_, update, _| {
                seen.push(update.clone());
                Ok(())
            })?;
            assert_eq!(seen, subset(replayed));
            assert_eq!(result, reconstruct(&selected, &files)?);
            assert_eq!(
                result,
                reconstruct_observed(&selected, &files, &custom, |_, _, _| Ok(()))?
            );
        }
        Ok(())
    }

    #[test]
    fn interleaved_npm_files_keep_order_and_repeated_visits() -> Result<(), String> {
        let (mut group, files) = workspace_fixture()?;
        let expected = reconstruct(&group, &files)?;
        group.updates.swap(1, 4);
        let custom = crate::custom::CustomManagers::default();
        let mut count = 0;
        let actual = replay::<true>(&group, &files, &custom, |_, update, _| {
            assert_eq!(update, &group.updates[count]);
            count += 1;
            Ok(())
        })?;
        assert_eq!(count, 9);
        assert_eq!(actual, expected);
        group.updates.push(group.updates[0].clone());
        assert_eq!(
            reconstruct(&group, &files),
            Err("duplicate planned dependency".into())
        );
        Ok(())
    }

    #[test]
    fn multi_manifest_errors_retain_sequential_diagnosis() -> Result<(), String> {
        let (mut group, files) = workspace_fixture()?;
        let custom = crate::custom::CustomManagers::default();
        // A stale second file must not yield even a successful first file.
        group.updates[3].dep.current = "1.2.2".into();
        // The batch index sees the duplicate first, but the regular editor
        // encounters the stale request before visiting the duplicate.
        group.updates[4] = group.updates[3].clone();
        let expected = reconstruct_observed(&group, &files, &custom, |_, _, _| Ok(()));
        assert_eq!(expected, Err("stale or unsupported dependency".into()));
        assert_eq!(reconstruct(&group, &files), expected);
        Ok(())
    }

    #[test]
    fn accepts_complete_group_only() -> Result<(), String> {
        let (group, files) = fixture()?;
        let rev = "a".repeat(40);
        let mut proposed = Files::from([(
            "web/package.json".into(),
            r#"{"dependencies":{"one":"1.2.0","two":"1.2.0"}}"#.into(),
        )]);
        let verified = validate(&group, &files, &proposed, &rev, &rev)?;
        assert_eq!(verified.files(), &proposed);
        assert_eq!(verified.revision(), rev);
        assert!(validate(&group, &files, &proposed, &rev, &"b".repeat(40)).is_err());
        assert!(validate(&group, &files, &proposed, "", "").is_err());
        proposed.insert("extra".into(), String::new());
        assert!(validate(&group, &files, &proposed, &rev, &rev).is_err());
        proposed.remove("extra");
        proposed.insert(
            "web/package.json".into(),
            files["web/package.json"].replace("1.0.0", "1.2.0"),
        );
        assert!(validate(&group, &files, &proposed, &rev, &rev).is_err());
        Ok(())
    }

    #[test]
    fn rejects_ambiguous_and_unsafe_plans() -> Result<(), String> {
        let (mut group, files) = fixture()?;
        group.updates.push(group.updates[0].clone());
        assert!(reconstruct(&group, &files).is_err());
        group.updates.truncate(1);
        for path in [
            ".git/package.json",
            "../package.json",
            "a/.GIT/package.json",
        ] {
            group.updates[0].dep.file = path.into();
            let snapshot = Files::from([(path.into(), files["web/package.json"].clone())]);
            assert!(reconstruct(&group, &snapshot).is_err());
        }
        Ok(())
    }
}
