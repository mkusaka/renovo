//! Local publisher for a trusted Git repository. Never check out proposed content.
mod go_companion;
mod go_leaf;
mod gradle_companion;
mod nuget;
mod nuget_leaf;
mod pip_hash_set;
mod pip_hashes;
mod pnpm_workspace;
mod reviewed_stage;
mod solver_companions;
mod terraform;
mod terraform_mirror;
mod yarn_dedupe;
use crate::planner::operations::composite::original_pi_node24::Approved as OriginalNodeProposal;
use crate::planner::operations::composite::original_tree_pins::{
    ReviewedOriginalPins, original_pin_lock_path,
};
use crate::publish::VerifiedPatch;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Serialize)]
pub struct Published {
    pub branch: String,
    pub commit: String,
    pub created: bool,
}

fn command(index: &Path, args: &[&str]) -> Result<std::process::Child, String> {
    Command::new("git")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").ok_or("missing PATH")?)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_INDEX_FILE", index)
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", "Renovo")
        .env("GIT_COMMITTER_NAME", "Renovo")
        .env("GIT_AUTHOR_EMAIL", "renovo@example.invalid")
        .env("GIT_COMMITTER_EMAIL", "renovo@example.invalid")
        .args([
            "--no-replace-objects",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "git unavailable".into())
}

fn git(index: &Path, args: &[&str], data: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = command(index, args)?;
    let written = child
        .stdin
        .take()
        .ok_or("git input unavailable")?
        .write_all(data);
    let out = child.wait_with_output().map_err(|_| "git interrupted")?;
    if !out.status.success() || written.is_err() {
        return Err("git operation rejected".into());
    }
    Ok(out.stdout)
}

fn oid(index: &Path, args: &[&str], data: &[u8]) -> Result<String, String> {
    let bytes = git(index, args, data)?;
    let id = bytes.trim_ascii();
    if !matches!(id.len(), 40 | 64) || !id.iter().all(u8::is_ascii_hexdigit) {
        return Err("invalid Git object id".into());
    }
    Ok(String::from_utf8_lossy(id).into_owned())
}

/// Derive a content-addressed, create-only local branch from verified changes.
/// A private index preserves all unrelated staged and unstaged changes.
pub fn create_branch(
    patch: &VerifiedPatch,
    files: &BTreeMap<String, String>,
) -> Result<Published, String> {
    check_npm_companions(patch)?;
    create_checked_branch(patch, files)
}

pub(crate) fn create_workspace_branch(
    patch: &VerifiedPatch,
    files: &BTreeMap<String, String>,
    members: &std::collections::BTreeSet<String>,
) -> Result<Published, String> {
    check_workspace(patch.revision(), files, members)?;
    check_companion_locks(
        patch.revision(),
        patch.files().keys().chain(members).map(String::as_str),
        true,
        false,
    )?;
    create_checked_branch(patch, files)
}

/// An explicit shared pnpm transaction is already verified as a complete
/// proposal. Recheck its entire immutable input inventory before allowing
/// the local branch; the ordinary generic and remote staging paths still
/// reject the shared marker.
pub(crate) fn create_pnpm_workspace_branch(
    proposal: &crate::publish::PnpmWorkspaceProposal,
) -> Result<Published, String> {
    pnpm_workspace::check(proposal.patch().revision(), proposal.originals())?;
    create_checked_branch(proposal.patch(), proposal.originals())
}

/// Read-only exact two-file original source-tree boundary. The sealed finite
/// receipt has a distinct inert local parent and independently reconstructed
/// complete tree; the top tree identifies every untouched blob and mode.
/// This is not the generic direct-pin project guard.
pub(crate) fn check_original_pin_tree(
    base: &str,
    source_tree: &str,
    originals: &BTreeMap<String, String>,
) -> Result<(), String> {
    let error = "original pin fixture tree mismatch";
    // Both known source/local fixture pairs are finite policy constants,
    // never a generic caller-provided lock owner or object width.
    let lock = original_pin_lock_path(base, source_tree).ok_or(error)?;
    if originals.len() != 2
        || !originals.contains_key("package.json")
        || !originals.contains_key(lock)
    {
        return Err(error.into());
    }
    check_original_tree_bytes(base, source_tree, originals)
}

/// Separate original mixed root+observed workflow input. Only the fixed
/// ESLint SHA1 source/local fixture and exact three original paths qualify.
/// Neither generic staging nor existing two-file proof selection is widened.
pub(crate) fn check_original_mixed_pin_tree(
    base: &str,
    source_tree: &str,
    originals: &BTreeMap<String, String>,
) -> Result<(), String> {
    if original_pin_lock_path(base, source_tree) != Some("yarn.lock")
        || base.len() != 40
        || originals.len() != 3
        || !originals.contains_key("package.json")
        || !originals.contains_key("yarn.lock")
        || !originals.contains_key(".github/workflows/build.yml")
    {
        return Err("original mixed pin fixture tree mismatch".into());
    }
    check_original_tree_bytes(base, source_tree, originals)
}

/// Read the entire inert original fixture ref roster after the individual
/// sealed stages have independently checked their exact candidate commits.
/// This is a finite readonly fixture check, not a generic repository guard.
pub(crate) fn checked_original_fixture_refs(
    base: &str,
    source_tree: &str,
    expected: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let bad = "original local fixture ref roster mismatch";
    if original_pin_lock_path(base, source_tree).is_none() || !matches!(expected.len(), 2 | 3) {
        return Err(bad.into());
    }
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    if oid(index, &["rev-parse", "--verify", "HEAD"], b"")? != base
        || oid(index, &["rev-parse", "--verify", "HEAD^{tree}"], b"")? != source_tree
        || git(index, &["symbolic-ref", "HEAD"], b"")?.trim_ascii() != b"refs/heads/main"
    {
        return Err(bad.into());
    }
    // At most three refs are expected. Reading a fourth is sufficient to
    // distinguish an extra ref without enumerating an unrelated repository.
    let raw = git(
        index,
        &[
            "for-each-ref",
            "--count=4",
            "--format=%(refname) %(objectname)",
        ],
        b"",
    )?;
    let mut actual = BTreeMap::new();
    for row in std::str::from_utf8(&raw).map_err(|_| bad)?.lines() {
        let (name, commit) = row.split_once(' ').ok_or(bad)?;
        if actual.insert(name.to_owned(), commit.to_owned()).is_some() {
            return Err(bad.into());
        }
    }
    if &actual != expected || actual.get("refs/heads/main").map(String::as_str) != Some(base) {
        return Err(bad.into());
    }
    Ok(actual)
}

fn check_original_tree_bytes(
    base: &str,
    source_tree: &str,
    originals: &BTreeMap<String, String>,
) -> Result<(), String> {
    let error = "original pin fixture tree mismatch";
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    if oid(index, &["rev-parse", "--verify", "HEAD"], b"")? != base
        || oid(index, &["rev-parse", "--verify", "HEAD^{tree}"], b"")? != source_tree
    {
        return Err(error.into());
    }
    let selected = originals.keys().cloned().collect::<Vec<_>>();
    if &read_blobs(index, base, &selected, 8 * 1024 * 1024)? != originals
        || oid(index, &["rev-parse", "--verify", "HEAD"], b"")? != base
    {
        return Err(error.into());
    }
    Ok(())
}

fn check_original_pin_scope(proposal: &ReviewedOriginalPins) -> Result<(), String> {
    if proposal.is_mixed() {
        check_original_mixed_pin_tree(
            proposal.base(),
            proposal.source_tree(),
            proposal.originals(),
        )?;
        if proposal.changes().len() != 3
            || proposal.originals().keys().ne(proposal.changes().keys())
            || proposal
                .changes()
                .iter()
                .any(|(path, contents)| proposal.originals().get(path) == Some(contents))
        {
            return Err("original mixed changed path mismatch".into());
        }
        Ok(())
    } else {
        check_original_pin_tree(
            proposal.base(),
            proposal.source_tree(),
            proposal.originals(),
        )
    }
}

/// Only a sealed received and approved original graph/literal receipt can
/// enter the private-index creator; no ordinary/shared guard is broadened.
pub(crate) fn create_original_pin_branch(
    proposal: &ReviewedOriginalPins,
) -> Result<Published, String> {
    check_original_pin_scope(proposal)?;
    create_tree_branch(
        proposal.base(),
        proposal.changes(),
        proposal.originals(),
        proposal.commit_message(),
    )
}

pub(crate) fn check_original_pin_stage(
    tree: &str,
    commit: &str,
    proposal: &ReviewedOriginalPins,
) -> Result<(), String> {
    if proposal.is_mixed() {
        return reviewed_stage::check_original_mixed_stage(proposal.base(), tree, commit, proposal);
    }
    let count = reviewed_stage::check(
        proposal.base(),
        tree,
        commit,
        reviewed_stage::Pair::OriginalPins(proposal),
    )?;
    (count == 2)
        .then_some(())
        .ok_or_else(|| "original pin changed path mismatch".into())
}

/// Exact one-file nodenv review on the inert Pi parent. This is separate
/// from all manifest/lock pairs and does not change generic recovery.
pub(crate) fn check_original_node_tree(
    base: &str,
    source_tree: &str,
    originals: &BTreeMap<String, String>,
) -> Result<(), String> {
    if original_pin_lock_path(base, source_tree) != Some("pnpm-lock.yaml")
        || originals.len() != 1
        || !originals.contains_key(".node-version")
    {
        return Err("original node fixture tree mismatch".into());
    }
    check_original_tree_bytes(base, source_tree, originals)
}

pub(crate) fn create_original_node_branch(
    proposal: &OriginalNodeProposal,
) -> Result<Published, String> {
    check_original_node_tree(
        proposal.base(),
        proposal.source_tree(),
        proposal.originals(),
    )?;
    if proposal.changes().len() != 1
        || proposal.changes().keys().ne(proposal.originals().keys())
        || proposal.changes() == proposal.originals()
    {
        return Err("original node changed path mismatch".into());
    }
    create_tree_branch(
        proposal.base(),
        proposal.changes(),
        proposal.originals(),
        b"Update original Pi Node version file to the reviewed LTS release\n",
    )
}

pub(crate) fn check_original_node_stage(
    tree: &str,
    commit: &str,
    proposal: &OriginalNodeProposal,
) -> Result<(), String> {
    if tree != proposal.target_tree() {
        return Err("original node target tree mismatch".into());
    }
    reviewed_stage::check_original_node_stage(tree, commit, proposal)
}

pub(crate) fn move_original_node(
    tree: &str,
    commit: &str,
    proposal: &OriginalNodeProposal,
    restore: bool,
) -> Result<(), String> {
    if tree != proposal.target_tree() {
        return Err("original node target tree mismatch".into());
    }
    let action = if restore {
        CandidateMove::ReviewedOriginalNodeRestore(proposal)
    } else {
        CandidateMove::ReviewedOriginalNodeWithdraw(proposal)
    };
    move_candidate_checked(proposal.base(), tree, commit, action)
}

/// Separate local-only branch for an authenticated single-project NuGet
/// leaf transaction. Ordinary manifest and direct lock guards stay intact;
/// only the sealed proposal can enter this checked tree constructor.
pub(crate) fn create_nuget_leaf_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::LeafProposal,
) -> Result<Published, String> {
    nuget_leaf::check(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet leaf dependencies\n",
    )
}

pub(crate) fn create_nuget_cpm_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(base, tree, commit, reviewed_stage::Pair::NugetCpm(proposal))
}

pub(crate) fn create_nuget_cpm_shared_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::shared::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_shared(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified shared NuGet central package dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_shared_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::shared::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_shared_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_roster_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::roster::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_roster(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package roster dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_roster_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::roster::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_roster_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_package_graph_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::package_graph::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_package_graph(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package graph dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_package_graph_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_graph::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_package_graph_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_package_topology_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::package_topology::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_package_topology(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package topology dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_topology::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_package_topology_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_grouped_package_topology_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::grouped_package_topology::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_grouped_package_topology(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central grouped package topology dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_grouped_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::grouped_package_topology::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_grouped_package_topology_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_project_package_topology_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_package_topology::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_project_package_topology(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central project package topology dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_project_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_package_topology::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_project_package_topology_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_project_graph_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_graph::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_project_graph(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package project graph dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_project_graph_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_graph::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_project_graph_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_project_chain_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_chain::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_project_chain(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package project chain dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_project_chain_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_chain::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_project_chain_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_project_fanout_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_fanout::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_project_fanout(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package shared target graph dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_project_fanout_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_fanout::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_project_fanout_stage(base, tree, commit, proposal)
}

pub(crate) fn create_nuget_cpm_repository_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::repository::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_cpm_repository(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet central package repository dependencies\n",
    )
}

pub(crate) fn check_nuget_cpm_repository_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::repository::Proposal,
) -> Result<(), String> {
    reviewed_stage::check_cpm_repository_stage(base, tree, commit, proposal)
}

/// Separate local-only graph-preserving NuGet proposal. The same closed
/// project layout is necessary, but this authority must independently
/// verify the graph receipt rather than reuse the leaf assertion.
pub(crate) fn create_nuget_graph_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::graph::GraphProposal,
) -> Result<Published, String> {
    nuget_leaf::check_graph(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified graph-preserving NuGet dependencies\n",
    )
}

pub(crate) fn create_nuget_package_topology_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::graph::topology::Proposal,
) -> Result<Published, String> {
    nuget_leaf::check_package_topology(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet package topology dependencies\n",
    )
}

pub(crate) fn create_nuget_grouped_package_topology_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::graph::topology::GroupedProposal,
) -> Result<Published, String> {
    nuget_leaf::check_grouped_package_topology(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet grouped package topology dependencies\n",
    )
}

pub(crate) fn create_nuget_static_package_topology_branch(
    base: &str,
    proposal: &crate::lockfile::nuget::graph::topology::StaticProposal,
) -> Result<Published, String> {
    nuget_leaf::check_static_package_topology(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified NuGet static lock package topology dependencies\n",
    )
}

/// Separate local-only branch for an independently reviewed standalone Go
/// module. The generic artifact guards are not weakened or bypassable by
/// a raw file map; the sealed checksum proposal and immutable roster agree.
pub(crate) fn create_go_leaf_branch(
    base: &str,
    proposal: &crate::lockfile::go_sums::leaf::GoLeafProposal,
) -> Result<Published, String> {
    go_leaf::check(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified Go leaf dependencies\n",
    )
}

pub(crate) fn create_go_mvs_branch(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::Proposal,
) -> Result<Published, String> {
    go_leaf::check_mvs(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified Go MVS dependencies\n",
    )
}

pub(crate) fn create_go_mvs_multilevel_branch(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::multilevel::Proposal,
) -> Result<Published, String> {
    go_leaf::check_mvs_multilevel(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified Go multilevel MVS dependencies\n",
    )
}

pub(crate) fn create_go_mvs_grouped_branch(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::grouped::Proposal,
) -> Result<Published, String> {
    go_leaf::check_mvs_grouped(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified Go grouped MVS dependencies\n",
    )
}

pub(crate) fn create_go_mvs_fanout_branch(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::fanout::Proposal,
) -> Result<Published, String> {
    go_leaf::check_mvs_fanout(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified Go fanout MVS dependencies\n",
    )
}

/// Read-only candidate inspection. Generic GitHub staging still uses the
/// ordinary guarded approved_entries path, never these typed observations.
pub(crate) fn check_nuget_leaf_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::LeafProposal,
) -> Result<usize, String> {
    reviewed_stage::check(base, tree, commit, reviewed_stage::Pair::Nuget(proposal))
}

pub(crate) fn check_nuget_graph_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::GraphProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::NugetGraph(proposal),
    )
}

pub(crate) fn check_nuget_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::NugetPackageTopology(proposal),
    )
}

pub(crate) fn check_nuget_grouped_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::GroupedProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::NugetGroupedPackageTopology(proposal),
    )
}

pub(crate) fn check_nuget_static_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::StaticProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::NugetStaticPackageTopology(proposal),
    )
}

pub(crate) fn check_go_leaf_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::leaf::GoLeafProposal,
) -> Result<usize, String> {
    reviewed_stage::check(base, tree, commit, reviewed_stage::Pair::Go(proposal))
}

pub(crate) fn check_go_mvs_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(base, tree, commit, reviewed_stage::Pair::GoMvs(proposal))
}

pub(crate) fn check_go_mvs_multilevel_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::multilevel::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::GoMvsMultilevel(proposal),
    )
}

pub(crate) fn check_go_mvs_grouped_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::grouped::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::GoMvsGrouped(proposal),
    )
}

pub(crate) fn check_go_mvs_fanout_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::fanout::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::GoMvsFanout(proposal),
    )
}

/// Separate local-only checked provider mirror branch. Ordinary artifact
/// guards remain unchanged; only the sealed receipt and exact committed
/// root may reach the private create-only tree publisher.
pub(crate) fn create_terraform_mirror_branch(
    base: &str,
    proposal: &crate::lockfile::terraform::MirrorProposal,
) -> Result<Published, String> {
    terraform_mirror::check(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified Terraform mirror providers\n",
    )
}

pub(crate) fn check_pip_legacy_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::pip::LegacyProposal,
) -> Result<(), String> {
    reviewed_stage::check_pip_stage(base, tree, commit, proposal)
}

/// Explicit local-only same-identity hash-set candidate. The existing
/// legacy branch contract remains separate, while the broader hash-set
/// receipts require a closed actual committed requirements roster.
pub(crate) fn create_pip_hash_set_branch(
    base: &str,
    proposal: &crate::lockfile::pip::hash_set::HashSetProposal,
) -> Result<Published, String> {
    pip_hash_set::check(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update verified requirements artifact hashes\n",
    )
}

pub(crate) fn check_terraform_mirror_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::terraform::MirrorProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::TerraformMirror(proposal),
    )
}

pub(crate) fn check_pnpm_workspace_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::publish::PnpmWorkspaceProposal,
) -> Result<usize, String> {
    reviewed_stage::check_pnpm_workspace_stage(base, tree, commit, proposal)
}

pub(crate) fn check_pip_hash_set_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::pip::hash_set::HashSetProposal,
) -> Result<(), String> {
    reviewed_stage::check_pip_hash_set_stage(base, tree, commit, proposal)
}

pub(crate) fn check_gradle_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::gradle::GradleProposal,
) -> Result<usize, String> {
    reviewed_stage::check(base, tree, commit, reviewed_stage::Pair::Gradle(proposal))
}

/// A reviewed highest-existing-version Yarn proposal changes only its
/// exact root lock. Its unchanged manifest is also part of the sealed
/// snapshot and the private tree construction.
pub(crate) fn create_yarn_dedupe_branch(
    base: &str,
    proposal: &crate::lockfile::yarn::dedupe::DedupeProposal,
) -> Result<Published, String> {
    yarn_dedupe::check(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Dedupe independently reviewed Yarn Classic selectors\n",
    )
}

pub(crate) fn check_yarn_dedupe_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::yarn::dedupe::DedupeProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::YarnDedupe(proposal),
    )
}

fn check_npm_lock_only(
    base: &str,
    proposal: &crate::lockfile::npm::LockOnlyProposal,
) -> Result<(), String> {
    yarn_dedupe::check_pair(
        base,
        proposal.originals(),
        proposal.changes(),
        "package-lock.json",
        "unsupported reviewed npm lock-only branch layout",
    )
}

pub(crate) fn create_npm_lock_only_branch(
    base: &str,
    proposal: &crate::lockfile::npm::LockOnlyProposal,
) -> Result<Published, String> {
    check_npm_lock_only(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed npm lock resolutions\n",
    )
}

pub(crate) fn check_npm_lock_only_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::npm::LockOnlyProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::NpmLockOnly(proposal),
    )
}

pub(crate) fn check_helm_https_local(
    base: &str,
    proposal: &crate::lockfile::helm::pair::LocalProposal,
) -> Result<(), String> {
    const BAD: &str = "unsupported reviewed Helm local branch layout";
    let originals = proposal.originals();
    let changes = proposal.changes();
    if originals.len() != 2
        || changes.len() != 2
        || ["Chart.yaml", "Chart.lock"].iter().any(|path| {
            !originals.contains_key(*path)
                || changes
                    .get(*path)
                    .is_none_or(|new| originals.get(*path) == Some(new))
        })
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = capture(&paths)?;
    if observed != base || &captured != originals {
        return Err(BAD.into());
    }
    let mut seen = std::collections::BTreeSet::new();
    check_tree(base, |path, _, mode| {
        mode == "100644"
            && matches!(path, "Chart.yaml" | "Chart.lock")
            && seen.insert(path.to_owned())
    })?;
    if seen.len() != 2 {
        return Err(BAD.into());
    }
    Ok(())
}
pub(crate) fn create_helm_https_branch(
    base: &str,
    proposal: &crate::lockfile::helm::pair::LocalProposal,
) -> Result<Published, String> {
    check_helm_https_local(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Helm private HTTPS chart pair\n",
    )
}
pub(crate) fn check_helm_https_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::helm::pair::LocalProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::HelmHttps(proposal),
    )
}

fn check_uv_https(
    base: &str,
    proposal: &crate::lockfile::uv::https_pair::Proposal,
) -> Result<(), String> {
    yarn_dedupe::check_uv_https(base, proposal.originals(), proposal.changes())
}

pub(crate) fn create_uv_https_branch(
    base: &str,
    proposal: &crate::lockfile::uv::https_pair::Proposal,
) -> Result<Published, String> {
    check_uv_https(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed uv private HTTPS leaf\n",
    )
}

pub(crate) fn check_uv_https_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::uv::https_pair::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(base, tree, commit, reviewed_stage::Pair::UvHttps(proposal))
}

fn check_bun_mirror(
    base: &str,
    proposal: &crate::lockfile::bun::mirror::Proposal,
) -> Result<(), String> {
    yarn_dedupe::check_bun_mirror(base, proposal.originals(), proposal.changes())
}

pub(crate) fn create_bun_mirror_branch(
    base: &str,
    proposal: &crate::lockfile::bun::mirror::Proposal,
) -> Result<Published, String> {
    check_bun_mirror(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Bun mirror leaves\n",
    )
}

pub(crate) fn check_bun_mirror_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::bun::mirror::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::BunMirror(proposal),
    )
}

fn cargo_pair_reserved(name: &str) -> bool {
    matches!(
        name,
        "cargo.toml"
            | "cargo.lock"
            | ".cargo"
            | "rust-toolchain"
            | "rust-toolchain.toml"
            | "vendor"
            | "target"
            | "build.rs"
            | ".gitmodules"
            | ".cargo-checksum.json"
    ) || name.ends_with(".crate")
}

fn check_cargo_lock_only(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::lock_only::Proposal,
) -> Result<(), String> {
    yarn_dedupe::check_pair_for(
        base,
        proposal.originals(),
        proposal.changes(),
        "Cargo.toml",
        "Cargo.lock",
        cargo_pair_reserved,
        "unsupported reviewed Cargo lock-only branch layout",
    )
}
fn check_cargo_transitive(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::Proposal,
) -> Result<(), String> {
    yarn_dedupe::check_changed_pair_for(
        base,
        proposal.originals(),
        proposal.changes(),
        "Cargo.toml",
        "Cargo.lock",
        cargo_pair_reserved,
        "unsupported reviewed Cargo transitive branch layout",
    )
}
pub(crate) fn create_cargo_transitive_branch(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::Proposal,
) -> Result<Published, String> {
    check_cargo_transitive(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Cargo transitive pair\n",
    )
}
pub(crate) fn check_cargo_transitive_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::CargoTransitive(proposal),
    )
}

fn check_cargo_topology(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::TopologyProposal,
) -> Result<(), String> {
    yarn_dedupe::check_changed_pair_for(
        base,
        proposal.originals(),
        proposal.changes(),
        "Cargo.toml",
        "Cargo.lock",
        cargo_pair_reserved,
        "unsupported reviewed Cargo topology branch layout",
    )
}
pub(crate) fn create_cargo_topology_branch(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::TopologyProposal,
) -> Result<Published, String> {
    check_cargo_topology(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Cargo topology pair\n",
    )
}
pub(crate) fn check_cargo_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::TopologyProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::CargoTopology(proposal),
    )
}

fn check_cargo_grouped(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::Proposal,
) -> Result<(), String> {
    yarn_dedupe::check_changed_pair_for(
        base,
        proposal.originals(),
        proposal.changes(),
        "Cargo.toml",
        "Cargo.lock",
        cargo_pair_reserved,
        "unsupported reviewed Cargo grouped branch layout",
    )
}
pub(crate) fn create_cargo_grouped_branch(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::Proposal,
) -> Result<Published, String> {
    check_cargo_grouped(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Cargo grouped pair\n",
    )
}
pub(crate) fn check_cargo_grouped_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::CargoGrouped(proposal),
    )
}

fn check_cargo_overlap(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::OverlapProposal,
) -> Result<(), String> {
    yarn_dedupe::check_changed_pair_for(
        base,
        proposal.originals(),
        proposal.changes(),
        "Cargo.toml",
        "Cargo.lock",
        cargo_pair_reserved,
        "unsupported reviewed Cargo overlap branch layout",
    )
}
pub(crate) fn create_cargo_overlap_branch(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::OverlapProposal,
) -> Result<Published, String> {
    check_cargo_overlap(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Cargo overlap pair\n",
    )
}
pub(crate) fn check_cargo_overlap_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::OverlapProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::CargoOverlap(proposal),
    )
}

fn check_cargo_split(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::SplitProposal,
) -> Result<(), String> {
    yarn_dedupe::check_changed_pair_for(
        base,
        proposal.originals(),
        proposal.changes(),
        "Cargo.toml",
        "Cargo.lock",
        cargo_pair_reserved,
        "unsupported reviewed Cargo split branch layout",
    )
}
pub(crate) fn create_cargo_split_branch(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::SplitProposal,
) -> Result<Published, String> {
    check_cargo_split(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Cargo split pair\n",
    )
}
pub(crate) fn check_cargo_split_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::SplitProposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::CargoSplit(proposal),
    )
}

pub(crate) fn create_cargo_lock_only_branch(
    base: &str,
    proposal: &crate::lockfile::cargo::graph::lock_only::Proposal,
) -> Result<Published, String> {
    check_cargo_lock_only(base, proposal)?;
    create_tree_branch(
        base,
        proposal.changes(),
        proposal.originals(),
        b"Update independently reviewed Cargo lock resolutions\n",
    )
}
pub(crate) fn check_cargo_lock_only_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::lock_only::Proposal,
) -> Result<usize, String> {
    reviewed_stage::check(
        base,
        tree,
        commit,
        reviewed_stage::Pair::CargoLockOnly(proposal),
    )
}

fn create_checked_branch(
    patch: &VerifiedPatch,
    files: &BTreeMap<String, String>,
) -> Result<Published, String> {
    let changes = patch.files();
    nuget::check(patch.revision(), changes)?;
    go_companion::check(patch.revision(), changes)?;
    terraform::check(patch.revision(), changes)?;
    gradle_companion::check_local(patch.revision(), changes)?;
    solver_companions::check(patch.revision(), changes.keys().map(String::as_str))?;
    crate::providers::elm::check_candidate(changes)?;
    create_tree_branch(
        patch.revision(),
        patch.files(),
        files,
        b"Update dependency manifests\n",
    )
}

pub(crate) fn create_migration_branch(
    base: &str,
    checked: &crate::planner::migrate::CheckedMigration,
    originals: &BTreeMap<String, String>,
) -> Result<Published, String> {
    create_tree_branch(
        base,
        checked.files(),
        originals,
        b"Migrate Renovate configuration\n",
    )
}

pub(crate) fn create_pin_branch(pins: &crate::lockfile::ReviewedPins) -> Result<Published, String> {
    create_tree_branch(
        pins.base(),
        pins.candidates(),
        pins.originals(),
        b"Pin development dependencies to locked versions\n",
    )
}

fn create_tree_branch(
    base: &str,
    replacements: &BTreeMap<String, String>,
    files: &BTreeMap<String, String>,
    message: &[u8],
) -> Result<Published, String> {
    let dir = tempfile::tempdir().map_err(|_| "cannot allocate private index")?;
    let index = &dir.path().join("index");
    if oid(index, &["rev-parse", "--verify", "HEAD"], b"")? != base {
        return Err("HEAD changed since planning".into());
    }
    git(index, &["read-tree", base], b"")?;
    let mut entries = Vec::new();
    for (path, contents) in replacements {
        let old = files.get(path).ok_or("missing original file")?;
        let blob = oid(index, &["hash-object", "--stdin"], old.as_bytes())?;
        let record = git(
            index,
            &["--literal-pathspecs", "ls-tree", "-z", base, "--", path],
            b"",
        )?;
        let mode = if record.starts_with(b"100755 ") {
            "100755"
        } else {
            "100644"
        };
        if record != format!("{mode} blob {blob}\t{path}\0").as_bytes() {
            return Err("snapshot differs from base or file is not regular".into());
        }
        let new = oid(
            index,
            &["hash-object", "-w", "--stdin"],
            contents.as_bytes(),
        )?;
        entries.extend_from_slice(format!("{mode} {new}\t{path}\0").as_bytes());
    }
    finish(index, base, &entries, message)
}

// A candidate is either absent or a single direct ref with no opposite
// ref. Git omits dangling symbolic refs from for-each-ref and can overwrite
// them even on a create-only update with --no-deref.
fn candidate_tip(index: &Path, reference: &str, opposite: &str) -> Result<Option<String>, String> {
    for name in [reference, opposite] {
        let result = command(index, &["symbolic-ref", "--quiet", "--no-recurse", name])?
            .wait_with_output()
            .map_err(|_| "git interrupted")?;
        if result.status.code() != Some(1) || !result.stdout.is_empty() {
            return Err("symbolic or unreadable candidate ref".into());
        }
    }
    let rows = git(
        index,
        &[
            "for-each-ref",
            "--count=2",
            "--format=%(refname) %(objectname) %(symref)",
            reference,
            opposite,
        ],
        b"",
    )?;
    if rows.is_empty() {
        return Ok(None);
    }
    let tip = std::str::from_utf8(&rows)
        .ok()
        .and_then(|row| row.strip_prefix(reference))
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(|rest| rest.strip_suffix(" \n"))
        .filter(|id| matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("conflicting candidate or recovery ref")?;
    Ok(Some(tip.to_owned()))
}

fn finish(index: &Path, base: &str, entries: &[u8], message: &[u8]) -> Result<Published, String> {
    git(index, &["update-index", "-z", "--index-info"], entries)?;
    let tree = oid(index, &["write-tree"], b"")?;
    let branch = format!("renovo/{base}/{tree}");
    let reference = format!("refs/heads/{branch}");
    // Withdrawal is a durable hold on this base/tree pair. Keep the check
    // in both transactions so a stale publisher cannot undo recovery.
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    let absent = "0".repeat(base.len());
    let mut existing = candidate_tip(index, &reference, &recovery)?;
    if existing.is_none() {
        let commit = oid(index, &["commit-tree", &tree, "-p", base], message)?;
        let transaction = format!(
            "start\nverify HEAD {base}\nverify {recovery} {absent}\ncreate {reference} {commit}\nprepare\ncommit\n"
        );
        if git(
            index,
            &["update-ref", "--no-deref", "--stdin"],
            transaction.as_bytes(),
        )
        .is_ok()
        {
            return Ok(Published {
                branch,
                commit,
                created: true,
            });
        }
        // Another dispatcher may have completed the identical plan after
        // our initial lookup. Do not retry the write. Only acknowledge an
        // existing result after verifying both refs in one transaction.
        existing = candidate_tip(index, &reference, &recovery)?;
    }
    let commit = existing.ok_or("candidate branch unavailable")?;
    let meta = git(
        index,
        &["show", "--no-patch", "--format=%T %P", &commit],
        b"",
    )?;
    if meta.trim_ascii() != format!("{tree} {base}").as_bytes() {
        return Err("branch diverged".into());
    }
    let verify = format!(
        "start\nverify HEAD {base}\nverify {recovery} {absent}\nverify {reference} {commit}\nprepare\ncommit\n"
    );
    git(
        index,
        &["update-ref", "--no-deref", "--stdin"],
        verify.as_bytes(),
    )?;
    Ok(Published {
        branch,
        commit,
        created: false,
    })
}

/// Read only explicitly selected regular blobs. Neither the index nor dirty
/// working files participate. All paths resolve against the same revision.
pub fn capture(paths: &[String]) -> Result<(String, BTreeMap<String, String>), String> {
    if paths.is_empty() || paths.len() > 4096 {
        return Err("select 1 to 4096 manifests".into());
    }
    // These plumbing commands only consult HEAD and the object database.
    // Do not allocate a temporary directory or open the checkout index.
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    let base = oid(index, &["rev-parse", "--verify", "HEAD"], b"")?;
    let files = read_blobs(index, &base, paths, 16 * 1024 * 1024)?;
    Ok((base, files))
}

fn read_blobs(
    index: &Path,
    base: &str,
    paths: &[String],
    mut remaining: usize,
) -> Result<BTreeMap<String, String>, String> {
    use std::io::{BufRead, BufReader, Read};
    let mut files = BTreeMap::new();
    // Use a single reader with lockstep request/response. The reader sees
    // only object IDs returned by Git, never paths or revision expressions.
    let mut child = command(index, &["cat-file", "--batch"])?;
    let result = (|| -> Result<(), String> {
        let mut input = child.stdin.take().ok_or("git input unavailable")?;
        let mut reader = BufReader::new(child.stdout.take().ok_or("git output unavailable")?);
        let mut header = String::new();
        let mut pending = paths;
        while !pending.is_empty() {
            let mut args = vec!["--literal-pathspecs", "ls-tree", "-z", "-l", base, "--"];
            let mut expected = std::collections::BTreeSet::new();
            let mut bytes = 0;
            for path in pending.iter().take(128) {
                if !valid_path(path) || path.len() > 4096 || files.contains_key(path) {
                    return Err("invalid or duplicate path".into());
                }
                bytes += path.len() + 1;
                if bytes > 65536 {
                    break;
                }
                if !expected.insert(path.as_str()) {
                    return Err("invalid or duplicate path".into());
                }
                args.push(path);
            }
            pending = &pending[expected.len()..];
            let records = git(index, &args, b"")?;
            let text = std::str::from_utf8(&records).map_err(|_| "invalid inventory")?;
            for record in text
                .strip_suffix('\0')
                .ok_or("manifest not found")?
                .split('\0')
            {
                let (meta, path) = record.split_once('\t').ok_or("invalid inventory")?;
                let mut fields = meta.split_whitespace();
                let (Some("100644" | "100755"), Some("blob"), Some(hash), Some(size), None) = (
                    fields.next(),
                    fields.next(),
                    fields.next(),
                    fields.next(),
                    fields.next(),
                ) else {
                    return Err("expected a regular blob".into());
                };
                if !expected.remove(path)
                    || hash.len() != base.len()
                    || !hash.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return Err("unexpected manifest".into());
                }
                let size: usize = size.parse().map_err(|_| "invalid object size")?;
                remaining = remaining.checked_sub(size).ok_or("snapshot too large")?;
                writeln!(input, "{hash}").map_err(|_| "git input unavailable")?;
                header.clear();
                reader
                    .by_ref()
                    .take(128)
                    .read_line(&mut header)
                    .map_err(|_| "invalid blob header")?;
                if header != format!("{hash} blob {size}\n") {
                    return Err("inconsistent blob header".into());
                }
                let mut body = vec![0; size];
                let mut end = [0];
                reader
                    .read_exact(&mut body)
                    .and_then(|()| reader.read_exact(&mut end))
                    .map_err(|_| "inconsistent file length")?;
                if end != *b"\n" {
                    return Err("inconsistent file length".into());
                }
                files.insert(
                    path.to_owned(),
                    String::from_utf8(body).map_err(|_| "expected UTF-8 manifest")?,
                );
            }
            if !expected.is_empty() {
                return Err("manifest not found".into());
            }
        }
        drop(input);
        if !reader.fill_buf().map_err(|_| "git interrupted")?.is_empty() {
            return Err("unexpected blob data".into());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| "git interrupted")?;
    result?;
    if !status.success() {
        return Err("git operation rejected".into());
    }
    Ok(files)
}
pub fn valid_path(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|p| {
            !matches!(p, "" | "." | "..")
                && !p.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".git")
        })
}

/// Check the tracked base even when a submitted snapshot omits companion
/// locks. The locked resolver also calls this before it starts a worker.
/// The original npm entry point now checks mise companions as well.
pub fn check_npm_companions(patch: &VerifiedPatch) -> Result<(), String> {
    check_companion_locks(
        patch.revision(),
        patch.files().keys().map(String::as_str),
        false,
        false,
    )
}

fn check_companion_locks<'a>(
    base: &str,
    paths: impl Iterator<Item = &'a str> + Clone,
    shared_root: bool,
    require_stage_pairs: bool,
) -> Result<(), String> {
    let mise = crate::providers::mise::Targets::new(paths.clone());
    let mut targets = crate::workspace::NpmTargets::new(paths.clone());
    if targets.is_empty() && mise.is_empty() {
        return Ok(());
    }
    let mut parents = Vec::new();
    visit_tree(&["ls-tree", "-r", "-z", "--full-tree", base], |path, _| {
        let Ok(name) = std::str::from_utf8(path) else {
            return true;
        };
        if !mise.is_empty() && mise.conflicts(name) {
            return false;
        }
        if !targets.is_empty() {
            use crate::workspace::TrackedInput;
            match targets.tracked(name) {
                TrackedInput::Conflict => return false,
                TrackedInput::Parent if !(shared_root && name == "package.json") => {
                    if parents.len() >= 256 {
                        return false;
                    }
                    parents.push(name.to_owned());
                }
                TrackedInput::Parent | TrackedInput::Unrelated => {}
            }
        }
        true
    })?;
    if !parents.is_empty() {
        let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
        targets.check_parents(read_blobs(index, base, &parents, 8 * 1024 * 1024)?)?;
    }
    if require_stage_pairs {
        targets.require_stage_pairs(paths)?;
    }
    Ok(())
}

// Only a transaction changing the root lock can represent an explicit
// workspace update. Never waive checks for intermediate workspace owners.
const NPM_LOCK_ONLY: &str = "npm lock-only candidate requires reviewed local verification";

/// Preserve existing same-directory paired and root shared-workspace
/// transactions. A lock-only generic candidate cannot replay its receipt.
fn check_npm_lock_pairs<'a>(
    paths: impl Iterator<Item = &'a str> + Clone,
    shared_root: bool,
) -> Result<(), String> {
    let manifests: std::collections::BTreeSet<_> = paths
        .clone()
        .filter_map(|path| match path.rsplit_once('/') {
            Some((dir, "package.json")) => Some(dir),
            None if path == "package.json" => Some(""),
            _ => None,
        })
        .collect();
    for path in paths {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        if name.eq_ignore_ascii_case("package-lock.json")
            && !manifests.contains(dir)
            && !(path == "package-lock.json" && shared_root && !manifests.is_empty())
        {
            return Err(NPM_LOCK_ONLY.into());
        }
    }
    Ok(())
}

fn check_staged_locks<'a>(
    base: &str,
    paths: impl Iterator<Item = &'a str> + Clone,
) -> Result<(), String> {
    yarn_dedupe::check_paired(paths.clone())?;
    let shared_root = paths.clone().any(|path| path == "package-lock.json")
        && paths.clone().all(|path| {
            matches!(path, "package-lock.json" | "package.json") || path.ends_with("/package.json")
        });
    check_npm_lock_pairs(paths.clone(), shared_root)?;
    check_companion_locks(base, paths, shared_root, true)
}

/// Generic recovery historically used only raw changed paths. For a
/// same-directory Node pair, require actual content modifications of both
/// regular files. A deleted, linked, or mode-only lock is not regeneration.
fn check_recovery_node_pair_modes(text: &str) -> Result<(), String> {
    fn split(path: &str) -> (&str, &str) {
        path.rsplit_once('/').unwrap_or(("", path))
    }
    let text = text.strip_suffix('\0').unwrap_or(text);
    if text.is_empty() {
        return Ok(());
    }
    let mut fields = text.split('\0');
    let mut rows = Vec::new();
    let mut manifests = std::collections::BTreeSet::new();
    let mut locks = std::collections::BTreeSet::new();
    let mut root_lock = false;
    let mut root_scope = true;
    while let Some(header) = fields.next() {
        let path = fields.next().ok_or("unsupported staged diff")?;
        root_lock |= path == "package-lock.json";
        root_scope &=
            matches!(path, "package-lock.json" | "package.json") || path.ends_with("/package.json");
        let (dir, name) = split(path);
        if name.eq_ignore_ascii_case("package.json") {
            manifests.insert(dir);
            rows.push((dir, header));
        } else if crate::workspace::node_lock_name(name).is_some() {
            locks.insert(dir);
            rows.push((dir, header));
        }
    }
    // Match the existing shared-root workspace waiver exactly, but
    // qualify its root lock and child declarations before recovery.
    let shared_root = root_scope && root_lock && !manifests.is_empty();
    for (dir, header) in rows {
        if !shared_root && (!manifests.contains(dir) || !locks.contains(dir)) {
            continue;
        }
        let mut values = header
            .strip_prefix(':')
            .ok_or(crate::workspace::PENDING_NODE_LOCK)?
            .split(' ');
        let (Some(old_mode), Some(new_mode), Some(old_oid), Some(new_oid), Some("M"), None) = (
            values.next(),
            values.next(),
            values.next(),
            values.next(),
            values.next(),
            values.next(),
        ) else {
            return Err(crate::workspace::PENDING_NODE_LOCK.into());
        };
        if !matches!(new_mode, "100644" | "100755") || old_mode != new_mode || old_oid == new_oid {
            return Err(crate::workspace::PENDING_NODE_LOCK.into());
        }
    }
    Ok(())
}

/// Raw Git records with an actual changed regular blob and unchanged mode.
/// This is a qualified subset, not a global new restriction on unrelated
/// generic recovery formats or historical changes.
fn qualified_cargo_recovery_paths(text: &str) -> Result<std::collections::BTreeSet<&str>, String> {
    let mut qualified = std::collections::BTreeSet::new();
    let text = text.strip_suffix('\0').unwrap_or(text);
    if text.is_empty() {
        return Ok(qualified);
    }
    let mut fields = text.split('\0');
    while let Some(header) = fields.next() {
        let path = fields.next().ok_or("unsupported staged diff")?;
        let Some(header) = header.strip_prefix(':') else {
            continue;
        };
        let mut parts = header.split(' ');
        let (
            Some(old),
            Some(new @ ("100644" | "100755")),
            Some(old_oid),
            Some(new_oid),
            Some("M"),
            None,
        ) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        )
        else {
            continue;
        };
        if old == new && old_oid != new_oid {
            qualified.insert(path);
        }
    }
    Ok(qualified)
}

fn staged_diff(index: &Path, base: &str, commit: &str) -> Result<Vec<u8>, String> {
    // Bound raw diff metadata before reading any content.
    use std::io::Read;
    const MAX_DIFF: u64 = 256 * (4096 + 192);
    let mut process = command(
        index,
        &[
            "diff-tree",
            "--no-commit-id",
            "-r",
            "--no-renames",
            "--raw",
            "--no-abbrev",
            "-z",
            base,
            commit,
        ],
    )?;
    drop(process.stdin.take());
    let mut diff = Vec::new();
    let result = process
        .stdout
        .take()
        .ok_or("git output unavailable")?
        .take(MAX_DIFF + 1)
        .read_to_end(&mut diff);
    if result.is_err() || diff.len() as u64 > MAX_DIFF {
        let _ = process.kill();
        let _ = process.wait();
        return Err("unsupported staged diff".into());
    }
    if !process.wait().map_err(|_| "git interrupted")?.success() {
        return Err("git operation rejected".into());
    }
    Ok(diff)
}

/// Collect only a locally staged, approved single-parent commit. No checkout
/// or index reads, mode changes, symlinks, additions or deletions.
pub(crate) fn approved_entries(
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Vec<serde_json::Value>, String> {
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let reference = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    if candidate_tip(&index, &reference, &recovery)?.as_deref() != Some(commit)
        || git(
            &index,
            &["show", "--no-patch", "--format=%T %P", commit],
            b"",
        )?
        .trim_ascii()
            != format!("{tree} {base}").as_bytes()
    {
        return Err("local approval mismatch".into());
    }
    let diff = staged_diff(&index, base, commit)?;
    let text = std::str::from_utf8(&diff).map_err(|_| "unsupported path")?;
    let mut fields = text
        .strip_suffix('\0')
        .ok_or("empty staged diff")?
        .split('\0');
    let mut paths = Vec::new();
    let mut modes = Vec::new();
    while let Some(header) = fields.next() {
        let mut parts = header.strip_prefix(':').ok_or("invalid diff")?.split(' ');
        let (Some(old), Some(mode @ ("100644" | "100755")), Some(_), Some(_), Some("M"), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err("unsupported staged change".into());
        };
        let path = fields.next().ok_or("missing staged path")?;
        if old != mode || paths.len() >= 256 || !valid_path(path) || path.len() > 4096 {
            return Err("unsupported staged change".into());
        }
        paths.push(path.to_owned());
        modes.push(mode);
    }
    check_staged_locks(base, paths.iter().map(String::as_str))?;
    gradle_companion::check_staged(base, paths.iter().map(String::as_str))?;
    solver_companions::check_staged(base, paths.iter().map(String::as_str), None)?;
    pip_hashes::check(&index, base, commit, paths.iter().map(String::as_str))?;
    let mut files = read_blobs(&index, commit, &paths, 8 * 1024 * 1024)?;
    crate::providers::elm::check_candidate(&files)?;
    nuget::check(base, &files)?;
    go_companion::check(base, &files)?;
    terraform::check(base, &files)?;
    crate::planner::migrate::verify_staged(base, &files)?;
    let mut entries = Vec::with_capacity(paths.len());
    for (path, mode) in paths.into_iter().zip(modes) {
        let contents = files.remove(&path).ok_or("missing staged blob")?;
        if contents.contains('\0') {
            return Err("invalid staged data".into());
        }
        let mut row = serde_json::json!({"mode":mode,"type":"blob"});
        row["path"] = serde_json::Value::String(path);
        row["content"] = serde_json::Value::String(contents);
        entries.push(row);
    }
    if candidate_tip(&index, &reference, &recovery)?.as_deref() != Some(commit) {
        return Err("local candidate changed during inspection".into());
    }
    Ok(entries)
}

/// Validate even unchanged workspace member manifests against the reviewed
/// commit. Reject competing Cargo files or configuration in the project tree.
pub(crate) fn check_cargo_graph(
    base: &str,
    files: &BTreeMap<String, String>,
) -> Result<(), String> {
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    if git(index, &["rev-parse", "--show-prefix"], b"")? != b"\n" {
        return Err("expected repository root".into());
    }
    let paths = files.keys().cloned().collect::<Vec<_>>();
    let (observed, originals) = capture(&paths)?;
    if observed != base || &originals != files {
        return Err("Cargo graph snapshot mismatch".into());
    }
    let mut inventory = crate::lockfile::cargo::graph::wildcard_inventory(files)
        .ok_or("invalid Cargo workspace")?;
    let members = files
        .keys()
        .filter_map(|p| p.strip_suffix("/Cargo.toml"))
        .collect::<std::collections::BTreeSet<_>>();
    check_tree(base, |path, name, mode| {
        for prefix in &inventory.prefixes {
            if let Some(child) = path.strip_prefix(prefix) {
                match child.split_once('/') {
                    Some((dir, _)) => {
                        let member = &path[..prefix.len() + dir.len()];
                        if let Some(found) = inventory.excluded.get_mut(member) {
                            if !matches!(mode, "100644" | "100755") {
                                return false;
                            }
                            *found = true;
                        } else if !members.contains(member) {
                            return false;
                        }
                    }
                    None if matches!(mode, "100644" | "100755") => {}
                    _ => return false,
                }
            }
        }
        !path
            .split('/')
            .any(|part| part.eq_ignore_ascii_case(".cargo"))
            && (!["Cargo.toml", "Cargo.lock"]
                .iter()
                .any(|n| name.eq_ignore_ascii_case(n))
                || files.contains_key(path))
    })?;
    if inventory.excluded.values().any(|seen| !seen) {
        return Err("missing excluded Cargo directory".into());
    }
    Ok(())
}

fn check_tree(base: &str, mut accept: impl FnMut(&str, &str, &str) -> bool) -> Result<(), String> {
    visit_tree(
        &["ls-tree", "-r", "-z", "--full-tree", base],
        |path, mode| {
            let Ok(path) = std::str::from_utf8(path) else {
                return false;
            };
            let name = path.rsplit('/').next().unwrap_or(path);
            accept(path, name, mode)
        },
    )
}

fn visit_tree(args: &[&str], mut accept: impl FnMut(&[u8], &str) -> bool) -> Result<(), String> {
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    if git(index, &["rev-parse", "--show-prefix"], b"")? != b"\n" {
        return Err("expected repository root".into());
    }
    // Stream the inventory. Stop at the first conflicting path, 8 MiB
    // of names or an unusually long record, whichever comes first.
    use std::io::{BufRead, BufReader, Read};
    let mut child = command(index, args)?;
    drop(child.stdin.take());
    let valid = (|| {
        let mut reader = BufReader::new(child.stdout.take()?);
        let mut remaining = 8 * 1024 * 1024usize;
        let mut path = Vec::new();
        loop {
            path.clear();
            let n = reader
                .by_ref()
                .take(4097 + 96)
                .read_until(0, &mut path)
                .ok()?;
            if n == 0 {
                return Some(());
            }
            if path.pop() != Some(0) {
                return None;
            }
            let tab = path.iter().position(|&b| b == b'\t')?;
            let header = std::str::from_utf8(&path[..tab]).ok()?;
            let path = &path[tab + 1..];
            if header.len() > 95 || path.len() > 4096 {
                return None;
            }
            remaining = remaining.checked_sub(path.len() + 1)?;
            let (mode, _) = header.split_once(' ')?;
            if !accept(path, mode) {
                return None;
            }
        }
    })();
    if valid.is_none() {
        let _ = child.kill();
    }
    if !child.wait().is_ok_and(|status| status.success()) || valid.is_none() {
        return Err("unsupported project layout".into());
    }
    Ok(())
}

/// Check every reviewed workspace input, including unchanged members, and
/// exclude competing lock owners at the approved root and member paths.
pub(crate) fn check_workspace(
    base: &str,
    files: &BTreeMap<String, String>,
    members: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let paths = files.keys().cloned().collect::<Vec<_>>();
    let (observed, originals) = capture(&paths)?;
    if observed != base || &originals != files {
        return Err("workspace snapshot mismatch".into());
    }
    let mut controls = std::collections::BTreeSet::from([".npmrc".to_owned()]);
    for manifest in std::iter::once("package.json").chain(members.iter().map(String::as_str)) {
        let dir = manifest
            .strip_suffix("package.json")
            .ok_or("invalid member path")?;
        for name in [
            "package.json",
            "package-lock.json",
            "npm-shrinkwrap.json",
            "pnpm-lock.yaml",
            "pnpm-workspace.yaml",
            "pnpm-workspace.yml",
            "yarn.lock",
            "bun.lock",
            "bun.lockb",
        ] {
            controls.insert(format!("{dir}{name}"));
        }
    }
    // The reviewed npm paths are lowercase ASCII. Check a tracked path
    // and its directory prefixes, so an unreviewed input cannot be hidden
    // by a different spelling of a reviewed member directory or basename.
    let limit = controls.iter().map(String::len).max().unwrap_or_default();
    let mut folded = String::new();
    visit_tree(&["ls-tree", "-r", "-z", "--full-tree", base], |raw, _| {
        let path = String::from_utf8_lossy(raw);
        folded.clear();
        for part in path.split(['/', '\\']) {
            if !folded.is_empty() {
                folded.push('/');
            }
            let part = part.trim_end_matches(['.', ' ']);
            if part.is_ascii() {
                let start = folded.len();
                folded.push_str(part);
                folded[start..].make_ascii_lowercase();
            } else {
                // Also catch case mappings to ASCII such as Kelvin sign
                // and long s. This is not general Unicode normalization.
                folded.extend(
                    part.chars()
                        .flat_map(char::to_uppercase)
                        .flat_map(char::to_lowercase),
                );
            }
            if folded.len() > limit {
                break;
            }
            if controls.contains(&folded) {
                return folded.as_bytes() == raw
                    && (matches!(folded.as_str(), "package.json" | "package-lock.json")
                        || members.contains(&folded));
            }
        }
        true
    })
}

/// One previously reviewed submodule change. A Gitlink is a tree entry,
/// never the branch field in .gitmodules. No submodule is fetched or run.
pub fn gitlink(base: &str, bytes: &[u8]) -> Result<Published, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Approval<'a> {
        revision: &'a str,
        path: &'a str,
        current: &'a str,
        next: &'a str,
    }
    const ERROR: &str = "invalid submodule approval";
    if bytes.len() > 8192 {
        return Err(ERROR.into());
    }
    let Approval {
        revision,
        path,
        current,
        next,
    } = serde_json::from_slice(bytes).map_err(|_| ERROR)?;
    if revision != base
        || !matches!(base.len(), 40 | 64)
        || current == next
        || [base, current, next].iter().any(|id| {
            id.len() != base.len()
                || id.bytes().all(|c| c == b'0')
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        })
        || !valid_path(path)
        || path.len() > 1024
        || path.starts_with('-')
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_./".contains(&c))
    {
        return Err(ERROR.into());
    }
    let dir = tempfile::tempdir().map_err(|_| ERROR)?;
    let index = dir.path().join("index");
    if oid(&index, &["rev-parse", "--verify", "HEAD"], b"")? != base {
        return Err(ERROR.into());
    }
    let record = git(
        &index,
        &["--literal-pathspecs", "ls-tree", "-z", base, "--", path],
        b"",
    )?;
    if record != format!("160000 commit {current}\t{path}\0").as_bytes() {
        return Err(ERROR.into());
    }
    git(&index, &["read-tree", base], b"")?;
    let entries = format!("160000 {next}\t{path}\0");
    finish(
        &index,
        base,
        entries.as_bytes(),
        b"Update approved submodule commit\n",
    )
}

/// Only isolated root projects qualify for the leaf-only pnpm transaction.
/// Inspect the same immutable tree whose original blobs create_branch checks.
pub(crate) fn check_pnpm(base: &str) -> Result<(), String> {
    check_leaf_project(base, "pnpm-lock.yaml")
}

pub(crate) fn check_yarn(base: &str) -> Result<(), String> {
    check_leaf_project(base, "yarn.lock")
}

pub(crate) fn check_bun(base: &str) -> Result<(), String> {
    check_leaf_project(base, "bun.lock")
}

fn check_leaf_project(base: &str, lock: &str) -> Result<(), String> {
    visit_tree(&["ls-tree", "-z", "--full-tree", base], |path, _| {
        allowed_leaf_name(path, lock)
    })
}

fn allowed_leaf_name(path: &[u8], lock: &str) -> bool {
    let forbidden = [
        "pnpm-workspace.yaml",
        "pnpm-workspace.yml",
        ".npmrc",
        ".pnpmfile.cjs",
        ".pnpmfile.mjs",
        "pnpmfile.cjs",
        "pnpmfile.mjs",
        "npm-shrinkwrap.json",
        "package-lock.json",
        "yarn.lock",
        "bun.lock",
        "bun.lockb",
        "bunfig.toml",
        ".bunfig.toml",
        "pnpm-lock.yaml",
        ".yarnrc",
        ".yarnrc.yml",
        ".yarnrc.yaml",
        ".yarn",
        ".pnp.js",
        ".pnp.cjs",
        ".pnp.loader.mjs",
    ];
    !forbidden
        .iter()
        .any(|n| *n != lock && path.eq_ignore_ascii_case(n.as_bytes()))
        && !["package.json", lock]
            .iter()
            .any(|n| path != n.as_bytes() && path.eq_ignore_ascii_case(n.as_bytes()))
}

/// Move one exact local branch into recovery storage, or undo the move.
/// The operator serializes worktree administration with this operation.
pub fn move_candidate(base: &str, tree: &str, commit: &str, restore: bool) -> Result<(), String> {
    let action = if restore {
        CandidateMove::GenericRestore
    } else {
        CandidateMove::Withdraw
    };
    move_candidate_checked(base, tree, commit, action)
}

// The reviewed exception is private and cannot be constructed from a caller's
// raw file map, tree, or boolean. It must carry the sealed exact typed receipt.
enum CandidateMove<'a> {
    Withdraw,
    GenericRestore,
    ReviewedNugetRestore(&'a crate::lockfile::nuget::LeafProposal),
    ReviewedNugetGraphRestore(&'a crate::lockfile::nuget::graph::GraphProposal),
    ReviewedNugetPackageTopologyRestore(&'a crate::lockfile::nuget::graph::topology::Proposal),
    ReviewedNugetGroupedPackageTopologyRestore(
        &'a crate::lockfile::nuget::graph::topology::GroupedProposal,
    ),
    ReviewedNugetStaticPackageTopologyRestore(
        &'a crate::lockfile::nuget::graph::topology::StaticProposal,
    ),
    ReviewedNugetCpmRestore(&'a crate::lockfile::nuget::cpm::Proposal),
    ReviewedNugetCpmSharedRestore(&'a crate::lockfile::nuget::cpm::shared::Proposal),
    ReviewedNugetCpmRosterRestore(&'a crate::lockfile::nuget::cpm::roster::Proposal),
    ReviewedNugetCpmPackageGraphRestore(&'a crate::lockfile::nuget::cpm::package_graph::Proposal),
    ReviewedNugetCpmPackageTopologyRestore(
        &'a crate::lockfile::nuget::cpm::package_topology::Proposal,
    ),
    ReviewedNugetCpmGroupedPackageTopologyRestore(
        &'a crate::lockfile::nuget::cpm::grouped_package_topology::Proposal,
    ),
    ReviewedNugetCpmProjectPackageTopologyRestore(
        &'a crate::lockfile::nuget::cpm::project_package_topology::Proposal,
    ),
    ReviewedNugetCpmProjectGraphRestore(&'a crate::lockfile::nuget::cpm::project_graph::Proposal),
    ReviewedNugetCpmProjectChainRestore(&'a crate::lockfile::nuget::cpm::project_chain::Proposal),
    ReviewedNugetCpmProjectFanoutRestore(&'a crate::lockfile::nuget::cpm::project_fanout::Proposal),
    ReviewedNugetCpmRepositoryRestore(&'a crate::lockfile::nuget::cpm::repository::Proposal),
    ReviewedGoRestore(&'a crate::lockfile::go_sums::leaf::GoLeafProposal),
    ReviewedGoMvsRestore(&'a crate::lockfile::go_sums::mvs::Proposal),
    ReviewedGoMvsMultilevelRestore(&'a crate::lockfile::go_sums::mvs::multilevel::Proposal),
    ReviewedGoMvsGroupedRestore(&'a crate::lockfile::go_sums::mvs::grouped::Proposal),
    ReviewedGoMvsFanoutRestore(&'a crate::lockfile::go_sums::mvs::fanout::Proposal),
    ReviewedPipLegacyRestore(&'a crate::lockfile::pip::LegacyProposal),
    ReviewedPipHashSetRestore(&'a crate::lockfile::pip::hash_set::HashSetProposal),
    ReviewedTerraformMirrorRestore(&'a crate::lockfile::terraform::MirrorProposal),
    ReviewedPnpmWorkspaceRestore(&'a crate::publish::PnpmWorkspaceProposal),
    ReviewedGradleRestore(&'a crate::lockfile::gradle::GradleProposal),
    ReviewedCargoLockOnlyRestore(&'a crate::lockfile::cargo::graph::lock_only::Proposal),
    ReviewedCargoTransitiveRestore(&'a crate::lockfile::cargo::graph::transitive_pair::Proposal),
    ReviewedCargoTopologyRestore(
        &'a crate::lockfile::cargo::graph::transitive_pair::TopologyProposal,
    ),
    ReviewedCargoGroupedRestore(
        &'a crate::lockfile::cargo::graph::transitive_pair::grouped::Proposal,
    ),
    ReviewedCargoOverlapRestore(
        &'a crate::lockfile::cargo::graph::transitive_pair::grouped::OverlapProposal,
    ),
    ReviewedCargoSplitRestore(
        &'a crate::lockfile::cargo::graph::transitive_pair::grouped::SplitProposal,
    ),
    ReviewedBunMirrorRestore(&'a crate::lockfile::bun::mirror::Proposal),
    ReviewedUvHttpsRestore(&'a crate::lockfile::uv::https_pair::Proposal),
    ReviewedHelmHttpsRestore(&'a crate::lockfile::helm::pair::LocalProposal),
    ReviewedNpmLockOnlyRestore(&'a crate::lockfile::npm::LockOnlyProposal),
    ReviewedOriginalNodeWithdraw(&'a OriginalNodeProposal),
    ReviewedOriginalNodeRestore(&'a OriginalNodeProposal),
    ReviewedOriginalPinsWithdraw(&'a ReviewedOriginalPins),
    ReviewedOriginalPinsRestore(&'a ReviewedOriginalPins),
    ReviewedYarnDedupeRestore(&'a crate::lockfile::yarn::dedupe::DedupeProposal),
}

pub(crate) fn restore_nuget_leaf(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::LeafProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_shared(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::shared::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmSharedRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_roster(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::roster::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmRosterRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_package_graph(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_graph::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmPackageGraphRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_package_topology(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_topology::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmPackageTopologyRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_grouped_package_topology(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::grouped_package_topology::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmGroupedPackageTopologyRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_project_package_topology(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_package_topology::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmProjectPackageTopologyRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_project_graph(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_graph::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmProjectGraphRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_project_chain(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_chain::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmProjectChainRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_project_fanout(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_fanout::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmProjectFanoutRestore(proposal),
    )
}

pub(crate) fn restore_nuget_cpm_repository(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::repository::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetCpmRepositoryRestore(proposal),
    )
}

pub(crate) fn restore_nuget_graph(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::GraphProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetGraphRestore(proposal),
    )
}

pub(crate) fn restore_nuget_package_topology(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetPackageTopologyRestore(proposal),
    )
}

pub(crate) fn restore_nuget_grouped_package_topology(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::GroupedProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetGroupedPackageTopologyRestore(proposal),
    )
}

pub(crate) fn restore_nuget_static_package_topology(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::StaticProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNugetStaticPackageTopologyRestore(proposal),
    )
}

pub(crate) fn restore_go_leaf(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::leaf::GoLeafProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedGoRestore(proposal),
    )
}

pub(crate) fn restore_go_mvs(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedGoMvsRestore(proposal),
    )
}

pub(crate) fn restore_go_mvs_multilevel(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::multilevel::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedGoMvsMultilevelRestore(proposal),
    )
}

pub(crate) fn restore_go_mvs_grouped(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::grouped::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedGoMvsGroupedRestore(proposal),
    )
}

pub(crate) fn restore_go_mvs_fanout(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::fanout::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedGoMvsFanoutRestore(proposal),
    )
}

pub(crate) fn restore_pip_legacy(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::pip::LegacyProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedPipLegacyRestore(proposal),
    )
}

pub(crate) fn restore_terraform_mirror(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::terraform::MirrorProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedTerraformMirrorRestore(proposal),
    )
}

pub(crate) fn restore_pnpm_workspace(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::publish::PnpmWorkspaceProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedPnpmWorkspaceRestore(proposal),
    )
}

pub(crate) fn restore_pip_hash_set(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::pip::hash_set::HashSetProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedPipHashSetRestore(proposal),
    )
}

pub(crate) fn restore_gradle_pair(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::gradle::GradleProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedGradleRestore(proposal),
    )
}

pub(crate) fn restore_yarn_dedupe(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::yarn::dedupe::DedupeProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedYarnDedupeRestore(proposal),
    )
}

pub(crate) fn restore_npm_lock_only(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::npm::LockOnlyProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedNpmLockOnlyRestore(proposal),
    )
}

pub(crate) fn restore_helm_https(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::helm::pair::LocalProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedHelmHttpsRestore(proposal),
    )
}

pub(crate) fn restore_uv_https(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::uv::https_pair::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedUvHttpsRestore(proposal),
    )
}

pub(crate) fn restore_bun_mirror(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::bun::mirror::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedBunMirrorRestore(proposal),
    )
}

pub(crate) fn restore_cargo_transitive(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedCargoTransitiveRestore(proposal),
    )
}

pub(crate) fn restore_cargo_topology(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::TopologyProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedCargoTopologyRestore(proposal),
    )
}

pub(crate) fn restore_cargo_grouped(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedCargoGroupedRestore(proposal),
    )
}

pub(crate) fn restore_cargo_overlap(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::OverlapProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedCargoOverlapRestore(proposal),
    )
}

pub(crate) fn restore_cargo_split(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::SplitProposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedCargoSplitRestore(proposal),
    )
}

pub(crate) fn restore_cargo_lock_only(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::lock_only::Proposal,
) -> Result<(), String> {
    move_candidate_checked(
        base,
        tree,
        commit,
        CandidateMove::ReviewedCargoLockOnlyRestore(proposal),
    )
}

/// This exact original-tree path rechecks the same reviewed pair before
/// withdrawal or recovery; generic restoration remains unchanged.
pub(crate) fn move_original_pin(
    tree: &str,
    commit: &str,
    proposal: &ReviewedOriginalPins,
    restore: bool,
) -> Result<(), String> {
    let action = if restore {
        CandidateMove::ReviewedOriginalPinsRestore(proposal)
    } else {
        CandidateMove::ReviewedOriginalPinsWithdraw(proposal)
    };
    move_candidate_checked(proposal.base(), tree, commit, action)
}

fn move_candidate_checked(
    base: &str,
    tree: &str,
    commit: &str,
    action: CandidateMove<'_>,
) -> Result<(), String> {
    let restore = !matches!(
        &action,
        CandidateMove::Withdraw
            | CandidateMove::ReviewedOriginalPinsWithdraw(_)
            | CandidateMove::ReviewedOriginalNodeWithdraw(_)
    );
    if !matches!(base.len(), 40 | 64)
        || ![base, tree, commit].iter().all(|id| {
            id.len() == base.len()
                && id.bytes().any(|b| b != b'0')
                && id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
    {
        return Err("invalid candidate identity".into());
    }
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    let (from, to) = if restore {
        (&recovery, &branch)
    } else {
        (&branch, &recovery)
    };
    let checked_out = format!("branch {branch}");
    if git(&index, &["worktree", "list", "--porcelain", "-z"], b"")?
        .split(|&byte| byte == 0)
        .any(|line| line == checked_out.as_bytes())
        || candidate_tip(&index, from, to)?.as_deref() != Some(commit)
        || git(
            &index,
            &["show", "--no-patch", "--format=%T %P", commit],
            b"",
        )?
        .trim_ascii()
            != format!("{tree} {base}").as_bytes()
    {
        return Err("candidate unavailable or changed".into());
    }
    match action {
        CandidateMove::Withdraw => {}
        CandidateMove::GenericRestore => {
            // --no-renames emits one header and one pathname per raw record.
            // Withdrawal remains available for previously staged stale pairs.
            let diff = staged_diff(&index, base, commit)?;
            let text = std::str::from_utf8(&diff).map_err(|_| "unsupported path")?;
            let paths = text.split('\0').skip(1).step_by(2);
            check_staged_locks(base, paths.clone())?;
            check_recovery_node_pair_modes(text)?;
            gradle_companion::check_staged(base, paths.clone())?;
            let qualified = paths
                .clone()
                .any(crate::providers::reviewed_companions::cargo_lock_path)
                .then(|| qualified_cargo_recovery_paths(text))
                .transpose()?;
            solver_companions::check_staged(base, paths.clone(), qualified.as_ref())?;
            let elm: Vec<_> = paths
                .clone()
                .filter(|path| crate::providers::elm::manifest(path))
                .map(str::to_owned)
                .collect();
            if !elm.is_empty() {
                crate::providers::elm::check_candidate(&read_blobs(
                    &index,
                    commit,
                    &elm,
                    16 * 1024 * 1024,
                )?)?;
            }
            pip_hashes::check(&index, base, commit, paths.clone())?;
            go_companion::restore(&index, base, commit, paths.clone())?;
            nuget::restore(&index, base, commit, paths.clone())?;
            terraform::restore(&index, base, commit, paths)?;
        }
        CandidateMove::ReviewedNugetRestore(proposal) => {
            // Recheck all supplied/hidden base controls, then require the
            // entire recovered candidate to consist of the exact reviewed
            // two modifications. This proves the expected tree without
            // creating a new object or publishing a different commit.
            nuget_leaf::check(base, proposal)?;
            nuget_leaf::check_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmRestore(proposal) => {
            nuget_leaf::check_cpm(base, proposal)?;
            reviewed_stage::check_cpm_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmSharedRestore(proposal) => {
            nuget_leaf::check_cpm_shared(base, proposal)?;
            reviewed_stage::check_cpm_shared_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmRosterRestore(proposal) => {
            nuget_leaf::check_cpm_roster(base, proposal)?;
            reviewed_stage::check_cpm_roster_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmPackageGraphRestore(proposal) => {
            nuget_leaf::check_cpm_package_graph(base, proposal)?;
            reviewed_stage::check_cpm_package_graph_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmPackageTopologyRestore(proposal) => {
            nuget_leaf::check_cpm_package_topology(base, proposal)?;
            reviewed_stage::check_cpm_package_topology_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmGroupedPackageTopologyRestore(proposal) => {
            nuget_leaf::check_cpm_grouped_package_topology(base, proposal)?;
            reviewed_stage::check_cpm_grouped_package_topology_candidate(
                &index, base, commit, proposal,
            )?;
        }
        CandidateMove::ReviewedNugetCpmProjectPackageTopologyRestore(proposal) => {
            nuget_leaf::check_cpm_project_package_topology(base, proposal)?;
            reviewed_stage::check_cpm_project_package_topology_candidate(
                &index, base, commit, proposal,
            )?;
        }
        CandidateMove::ReviewedNugetCpmProjectGraphRestore(proposal) => {
            nuget_leaf::check_cpm_project_graph(base, proposal)?;
            reviewed_stage::check_cpm_project_graph_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmProjectChainRestore(proposal) => {
            nuget_leaf::check_cpm_project_chain(base, proposal)?;
            reviewed_stage::check_cpm_project_chain_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmProjectFanoutRestore(proposal) => {
            nuget_leaf::check_cpm_project_fanout(base, proposal)?;
            reviewed_stage::check_cpm_project_fanout_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetCpmRepositoryRestore(proposal) => {
            nuget_leaf::check_cpm_repository(base, proposal)?;
            reviewed_stage::check_cpm_repository_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetGraphRestore(proposal) => {
            // The graph-preserving receipt and closed original project
            // are rechecked separately from the legacy leaf authority.
            nuget_leaf::check_graph(base, proposal)?;
            reviewed_stage::check_graph_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetPackageTopologyRestore(proposal) => {
            // The topology receipt and closed original project
            // are rechecked separately from the legacy leaf authority.
            nuget_leaf::check_package_topology(base, proposal)?;
            reviewed_stage::check_package_topology_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNugetGroupedPackageTopologyRestore(proposal) => {
            // The topology receipt and closed original project
            // are rechecked separately from the legacy leaf authority.
            nuget_leaf::check_grouped_package_topology(base, proposal)?;
            reviewed_stage::check_grouped_package_topology_candidate(
                &index, base, commit, proposal,
            )?;
        }
        CandidateMove::ReviewedNugetStaticPackageTopologyRestore(proposal) => {
            // The topology receipt and closed original project
            // are rechecked separately from the legacy leaf authority.
            nuget_leaf::check_static_package_topology(base, proposal)?;
            reviewed_stage::check_static_package_topology_candidate(
                &index, base, commit, proposal,
            )?;
        }
        CandidateMove::ReviewedGoRestore(proposal) => {
            // The exact selected pair and every original tracked boundary
            // are independently reviewed again. A valid Go candidate may
            // have only one modified path if both target sums pre-existed.
            go_leaf::check(base, proposal)?;
            reviewed_stage::check_go_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedGoMvsRestore(proposal) => {
            // Both exact MVS candidate blobs and the complete original roster are rechecked.
            go_leaf::check_mvs(base, proposal)?;
            reviewed_stage::check_go_mvs_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedGoMvsMultilevelRestore(proposal) => {
            // Both exact MVS candidate blobs and the complete original roster are rechecked.
            go_leaf::check_mvs_multilevel(base, proposal)?;
            reviewed_stage::check_go_mvs_multilevel_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedGoMvsGroupedRestore(proposal) => {
            // Both exact MVS candidate blobs and the complete original roster are rechecked.
            go_leaf::check_mvs_grouped(base, proposal)?;
            reviewed_stage::check_go_mvs_grouped_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedGoMvsFanoutRestore(proposal) => {
            // Both exact MVS candidate blobs and the complete original roster are rechecked.
            go_leaf::check_mvs_fanout(base, proposal)?;
            reviewed_stage::check_go_mvs_fanout_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedPipLegacyRestore(proposal) => {
            pip_hashes::check_legacy(base, proposal)?;
            reviewed_stage::check_pip_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedPipHashSetRestore(proposal) => {
            pip_hash_set::check(base, proposal)?;
            reviewed_stage::check_pip_hash_set_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedTerraformMirrorRestore(proposal) => {
            terraform_mirror::check(base, proposal)?;
            reviewed_stage::check_terraform_mirror_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedPnpmWorkspaceRestore(proposal) => {
            if proposal.patch().revision() != base {
                return Err("pnpm workspace snapshot mismatch".into());
            }
            pnpm_workspace::check(base, proposal.originals())?;
            reviewed_stage::check_pnpm_workspace_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedGradleRestore(proposal) => {
            gradle_companion::check_reviewed(base, proposal)?;
            reviewed_stage::check_gradle_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedHelmHttpsRestore(proposal) => {
            check_helm_https_local(base, proposal)?;
            reviewed_stage::check_helm_https_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedUvHttpsRestore(proposal) => {
            check_uv_https(base, proposal)?;
            reviewed_stage::check_uv_https_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedBunMirrorRestore(proposal) => {
            check_bun_mirror(base, proposal)?;
            reviewed_stage::check_bun_mirror_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedCargoTransitiveRestore(proposal) => {
            check_cargo_transitive(base, proposal)?;
            reviewed_stage::check_cargo_transitive_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedCargoTopologyRestore(proposal) => {
            check_cargo_topology(base, proposal)?;
            reviewed_stage::check_cargo_topology_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedCargoGroupedRestore(proposal) => {
            check_cargo_grouped(base, proposal)?;
            reviewed_stage::check_cargo_grouped_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedCargoOverlapRestore(proposal) => {
            check_cargo_overlap(base, proposal)?;
            reviewed_stage::check_cargo_overlap_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedCargoSplitRestore(proposal) => {
            check_cargo_split(base, proposal)?;
            reviewed_stage::check_cargo_split_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedCargoLockOnlyRestore(proposal) => {
            check_cargo_lock_only(base, proposal)?;
            reviewed_stage::check_cargo_lock_only_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedNpmLockOnlyRestore(proposal) => {
            check_npm_lock_only(base, proposal)?;
            reviewed_stage::check_npm_lock_only_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedOriginalNodeRestore(proposal)
        | CandidateMove::ReviewedOriginalNodeWithdraw(proposal) => {
            reviewed_stage::check_original_node_candidate(&index, base, commit, proposal)?;
        }
        CandidateMove::ReviewedOriginalPinsRestore(proposal)
        | CandidateMove::ReviewedOriginalPinsWithdraw(proposal) => {
            check_original_pin_scope(proposal)?;
            if proposal.base() != base {
                return Err("original pin base mismatch".into());
            }
            if proposal.is_mixed() {
                reviewed_stage::check_original_mixed_candidate(&index, base, commit, proposal)?;
            } else {
                reviewed_stage::check_original_pin_candidate(&index, base, commit, proposal)?;
            }
        }
        CandidateMove::ReviewedYarnDedupeRestore(proposal) => {
            yarn_dedupe::check(base, proposal)?;
            reviewed_stage::check_yarn_dedupe_candidate(&index, base, commit, proposal)?;
        }
    }
    let transaction = format!(
        "start\nverify HEAD {base}\ncreate {to} {commit}\ndelete {from} {commit}\nprepare\ncommit\n"
    );
    git(
        &index,
        &["update-ref", "--no-deref", "--stdin"],
        transaction.as_bytes(),
    )?;
    Ok(())
}

/// Only fixed paths, resolved from one exact local commit. Never interpret
/// a caller-provided revision as a Git expression.
pub(crate) fn pin_head(expected: &str) -> Option<()> {
    let index = Path::new(if cfg!(windows) { "NUL" } else { "/dev/null" });
    (oid(index, &["rev-parse", "--verify", "HEAD"], b"").ok()? == expected).then_some(())
}

pub(crate) fn pin_inputs(expected: &str, lock: &str) -> Option<(String, String, String)> {
    pin_head(expected)?;
    let mut config = None;
    check_tree(expected, |path, name, mode| {
        if !matches!(mode, "100644" | "100755") {
            return false;
        }
        if matches!(path, "renovate.json" | "renovate.json5") {
            return config.replace(path.to_owned()).is_none();
        }
        let lower = name.to_ascii_lowercase();
        if lower.starts_with(".renovaterc") || lower.starts_with("renovate.json") {
            return false;
        }
        if matches!(
            lower.as_str(),
            "package.json"
                | "package-lock.json"
                | "npm-shrinkwrap.json"
                | "yarn.lock"
                | "pnpm-lock.yaml"
                | "bun.lock"
                | "bun.lockb"
                | "pnpm-workspace.yaml"
                | "pnpm-workspace.yml"
        ) {
            return path == "package.json" || path == lock;
        }
        true
    })
    .ok()?;
    // Inspect the root listing only after bounding the complete tree.
    match lock {
        "package-lock.json" => check_leaf_project(expected, lock).ok()?,
        "pnpm-lock.yaml" => check_pnpm(expected).ok()?,
        "yarn.lock" => check_yarn(expected).ok()?,
        _ => return None,
    }
    let config = config?;
    let (rev, mut files) = capture(&["package.json".into(), lock.into(), config.clone()]).ok()?;
    if rev != expected {
        return None;
    }
    Some((
        files.remove("package.json")?,
        files.remove(lock)?,
        files.remove(&config)?,
    ))
}
