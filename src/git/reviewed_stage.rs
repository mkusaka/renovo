//! Read-only local reviewed pair inspection. No GitHub approval, token,
//! remote calls, ref mutations or generic stage-policy exceptions.
use crate::lockfile::{
    bun::mirror::Proposal as BunMirrorProposal,
    cargo::graph::lock_only::Proposal as CargoLockOnlyProposal,
    go_sums::leaf::GoLeafProposal,
    gradle::GradleProposal,
    helm::pair::LocalProposal as HelmHttpsProposal,
    npm::LockOnlyProposal,
    nuget::{LeafProposal, cpm::Proposal as NugetCpmProposal, graph::GraphProposal},
    pip::{LegacyProposal, hash_set::HashSetProposal},
    terraform::MirrorProposal,
    uv::https_pair::Proposal as UvHttpsProposal,
    yarn::dedupe::DedupeProposal,
};
mod condition;
use crate::planner::operations::composite::original_tree_pins::ReviewedOriginalPins;
use crate::publish::PnpmWorkspaceProposal;
use condition::{exact_paths, expected_paths, valid_identity};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

type Files = BTreeMap<String, String>;
const BAD: &str = "reviewed local candidate mismatch";

/// Only a sealed independently verified receipt can select the typed
/// local inspection. This enum is private to the Git implementation.
pub(super) enum Pair<'a> {
    Nuget(&'a LeafProposal),
    NugetGraph(&'a GraphProposal),
    NugetPackageTopology(&'a crate::lockfile::nuget::graph::topology::Proposal),
    NugetGroupedPackageTopology(&'a crate::lockfile::nuget::graph::topology::GroupedProposal),
    NugetStaticPackageTopology(&'a crate::lockfile::nuget::graph::topology::StaticProposal),
    NugetCpm(&'a NugetCpmProposal),
    Go(&'a GoLeafProposal),
    GoMvs(&'a crate::lockfile::go_sums::mvs::Proposal),
    GoMvsMultilevel(&'a crate::lockfile::go_sums::mvs::multilevel::Proposal),
    GoMvsGrouped(&'a crate::lockfile::go_sums::mvs::grouped::Proposal),
    GoMvsFanout(&'a crate::lockfile::go_sums::mvs::fanout::Proposal),
    TerraformMirror(&'a MirrorProposal),
    Gradle(&'a GradleProposal),
    YarnDedupe(&'a DedupeProposal),
    NpmLockOnly(&'a LockOnlyProposal),
    CargoLockOnly(&'a CargoLockOnlyProposal),
    CargoTransitive(&'a crate::lockfile::cargo::graph::transitive_pair::Proposal),
    CargoTopology(&'a crate::lockfile::cargo::graph::transitive_pair::TopologyProposal),
    CargoGrouped(&'a crate::lockfile::cargo::graph::transitive_pair::grouped::Proposal),
    CargoOverlap(&'a crate::lockfile::cargo::graph::transitive_pair::grouped::OverlapProposal),
    CargoSplit(&'a crate::lockfile::cargo::graph::transitive_pair::grouped::SplitProposal),
    BunMirror(&'a BunMirrorProposal),
    OriginalPins(&'a ReviewedOriginalPins),
    UvHttps(&'a UvHttpsProposal),
    HelmHttps(&'a HelmHttpsProposal),
}

impl Pair<'_> {
    fn checked_inputs(&self, base: &str) -> Result<(&Files, &Files), String> {
        match self {
            Pair::Nuget(proposal) => {
                super::nuget_leaf::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::NugetCpm(proposal) => {
                super::nuget_leaf::check_cpm(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::NugetGraph(proposal) => {
                super::nuget_leaf::check_graph(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::NugetPackageTopology(proposal) => {
                super::nuget_leaf::check_package_topology(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::NugetGroupedPackageTopology(proposal) => {
                super::nuget_leaf::check_grouped_package_topology(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::NugetStaticPackageTopology(proposal) => {
                super::nuget_leaf::check_static_package_topology(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::Go(proposal) => {
                super::go_leaf::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::GoMvs(proposal) => {
                super::go_leaf::check_mvs(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::GoMvsMultilevel(proposal) => {
                super::go_leaf::check_mvs_multilevel(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::GoMvsGrouped(proposal) => {
                super::go_leaf::check_mvs_grouped(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::GoMvsFanout(proposal) => {
                super::go_leaf::check_mvs_fanout(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::TerraformMirror(proposal) => {
                super::terraform_mirror::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::Gradle(proposal) => {
                super::gradle_companion::check_reviewed(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::HelmHttps(proposal) => {
                super::check_helm_https_local(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::UvHttps(proposal) => {
                super::check_uv_https(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::BunMirror(proposal) => {
                super::check_bun_mirror(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::CargoTransitive(proposal) => {
                super::check_cargo_transitive(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::CargoTopology(proposal) => {
                super::check_cargo_topology(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::CargoGrouped(proposal) => {
                super::check_cargo_grouped(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::CargoOverlap(proposal) => {
                super::check_cargo_overlap(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::CargoSplit(proposal) => {
                super::check_cargo_split(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::CargoLockOnly(proposal) => {
                super::check_cargo_lock_only(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::NpmLockOnly(proposal) => {
                super::check_npm_lock_only(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::OriginalPins(proposal) => {
                if proposal.base() != base || proposal.is_mixed() {
                    return Err(BAD.into());
                }
                super::check_original_pin_tree(base, proposal.source_tree(), proposal.originals())?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::YarnDedupe(proposal) => {
                super::yarn_dedupe::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
        }
    }
}

/// Single-file components carry distinct sealed receipts.
enum Single<'a> {
    OriginalNode(&'a super::OriginalNodeProposal),
    PipLegacy(&'a LegacyProposal),
    PipHashSet(&'a HashSetProposal),
}

impl Single<'_> {
    fn checked_inputs(&self, base: &str) -> Result<(&Files, &Files), String> {
        match self {
            Self::OriginalNode(proposal) => {
                if base != proposal.base() {
                    return Err(BAD.into());
                }
                super::check_original_node_tree(
                    base,
                    proposal.source_tree(),
                    proposal.originals(),
                )?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Self::PipLegacy(proposal) => {
                super::pip_hashes::check_legacy(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Self::PipHashSet(proposal) => {
                super::pip_hash_set::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
        }
    }
}

fn exact_live(
    index: &Path,
    base: &str,
    commit: &str,
    branch: &str,
    recovery: &str,
) -> Result<(), String> {
    if super::oid(index, &["rev-parse", "--verify", "HEAD"], b"")? != base
        || super::candidate_tip(index, branch, recovery)?.as_deref() != Some(commit)
    {
        return Err(BAD.into());
    }
    Ok(())
}

fn checked_pair_bytes(
    index: &Path,
    base: &str,
    commit: &str,
    originals: &Files,
    changes: &Files,
) -> Result<usize, String> {
    let expected = expected_paths(originals, changes).ok_or(BAD)?;
    if !exact_paths(&super::staged_diff(index, base, commit)?, &expected) {
        return Err(BAD.into());
    }
    let paths = changes.keys().cloned().collect::<Vec<_>>();
    let observed = super::read_blobs(index, commit, &paths, 8 * 1024 * 1024)?;
    if &observed != changes {
        return Err(BAD.into());
    }
    Ok(expected.len())
}

pub(super) fn check_cpm_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &NugetCpmProposal,
) -> Result<(), String> {
    (checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )? == 2)
        .then_some(())
        .ok_or_else(|| BAD.into())
}

/// Complete three-file shared CPM candidate, using a sealed five-file
/// source receipt. The existing two-file check is unchanged.
pub(super) fn check_cpm_shared_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::shared::Proposal,
) -> Result<(), String> {
    use crate::lockfile::nuget::cpm::shared::{CHANGED, ORIGINALS};
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = BTreeSet::from(CHANGED);
    if originals
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        != BTreeSet::from(ORIGINALS)
        || changes.keys().map(String::as_str).collect::<BTreeSet<_>>() != paths
        || changes
            .iter()
            .any(|(path, new)| originals.get(path) == Some(new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_shared_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::shared::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_shared(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_shared_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// Candidate changed set is derived only by the sealed canonical CPM
/// proposal. Unaffected owner locks and all projects remain in its original
/// receipt but absent from the modified set. No pair/three-file exceptions.
pub(super) fn check_cpm_roster_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::roster::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_roster_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::roster::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_roster(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_roster_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

pub(super) fn check_cpm_package_graph_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_graph::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_package_graph_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_graph::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_package_graph(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_package_graph_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

pub(super) fn check_cpm_package_topology_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_topology::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::package_topology::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_package_topology(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_package_topology_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

pub(super) fn check_cpm_grouped_package_topology_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::grouped_package_topology::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_grouped_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::grouped_package_topology::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_grouped_package_topology(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_grouped_package_topology_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

pub(super) fn check_cpm_project_package_topology_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_package_topology::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_project_package_topology_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_package_topology::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_project_package_topology(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_project_package_topology_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// Candidate changed set is derived only by the sealed project graph CPM
/// proposal. Unaffected owner locks and all projects remain in its original
/// receipt but absent from the modified set. No pair/three-file exceptions.
pub(super) fn check_cpm_project_graph_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_graph::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_project_graph_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_graph::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_project_graph(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_project_graph_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// Candidate changed set is derived only by the sealed project chain CPM
/// proposal. Unaffected owner locks and all projects remain in its original
/// receipt but absent from the modified set. No pair/three-file exceptions.
pub(super) fn check_cpm_project_chain_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_chain::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_project_chain_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_chain::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_project_chain(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_project_chain_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// Candidate changed set is derived only by the sealed shared-target graph CPM
/// proposal. Unaffected owner locks and all projects remain in its original
/// receipt but absent from the modified set. No pair/three-file exceptions.
pub(super) fn check_cpm_project_fanout_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_fanout::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_project_fanout_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::project_fanout::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_project_fanout(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_project_fanout_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// Candidate changed set is derived only by the sealed ordinary repository CPM
/// proposal. Unaffected owner locks and all projects remain in its original
/// receipt but absent from the modified set. No pair/three-file exceptions.
pub(super) fn check_cpm_repository_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::repository::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = changes.keys().map(String::as_str).collect::<BTreeSet<_>>();
    if !(2..=9).contains(&paths.len())
        || !paths.contains(crate::lockfile::nuget::cpm::PROPS)
        || changes
            .iter()
            .any(|(path, new)| originals.get(path).is_none_or(|old| old == new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_cpm_repository_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::cpm::repository::Proposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::nuget_leaf::check_cpm_repository(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_cpm_repository_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// The explicit local Go recovery also consumes the same sealed receipt
/// and checks the exact expected modified set, including the case where
/// the fully verified target sum already existed. The caller checks the
/// committed roster and active recovery identity before the CAS.
pub(super) fn check_go_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &GoLeafProposal,
) -> Result<(), String> {
    checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )
    .map(|_| ())
}

pub(super) fn check_go_mvs_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::Proposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_go_mvs_multilevel_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::multilevel::Proposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_go_mvs_grouped_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::grouped::Proposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_go_mvs_fanout_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::go_sums::mvs::fanout::Proposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

/// Explicit graph-preserving recovery requires a separate sealed graph
/// proposal. The caller checks the closed committed roster and recovery
/// identity before the CAS; the candidate must change precisely both files.
pub(super) fn check_graph_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &GraphProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_package_topology_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::Proposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_grouped_package_topology_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::GroupedProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_static_package_topology_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::nuget::graph::topology::StaticProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

/// A typed single-file receipt changes exactly one file. Its
/// caller independently binds the corresponding original committed blob
/// (and the closed roster for the newer hash-set mode).
fn checked_single_bytes(
    index: &Path,
    base: &str,
    commit: &str,
    originals: &Files,
    changes: &Files,
) -> Result<(), String> {
    let (path, candidate) = changes.first_key_value().ok_or(BAD)?;
    if originals.len() != 1
        || changes.len() != 1
        || originals.get(path).is_none_or(|source| source == candidate)
        || !exact_paths(
            &super::staged_diff(index, base, commit)?,
            &BTreeSet::from([path.as_str()]),
        )
        || &super::read_blobs(index, commit, std::slice::from_ref(path), 8 * 1024 * 1024)?
            != changes
    {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_pip_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &LegacyProposal,
) -> Result<(), String> {
    checked_single_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )
}

pub(super) fn check_pip_hash_set_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &HashSetProposal,
) -> Result<(), String> {
    checked_single_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )
}

/// Observe only a live exactly reviewed single-file candidate, without
/// evaluating a package graph or granting remote authority.
fn check_single_stage(
    base: &str,
    tree: &str,
    commit: &str,
    single: Single<'_>,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    let (originals, changes) = single.checked_inputs(base)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    checked_single_bytes(&index, base, commit, originals, changes)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

pub(super) fn check_original_node_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &super::OriginalNodeProposal,
) -> Result<(), String> {
    let scope = Single::OriginalNode(proposal);
    let (originals, changes) = scope.checked_inputs(base)?;
    checked_single_bytes(index, base, commit, originals, changes)
}

pub(super) fn check_original_node_stage(
    tree: &str,
    commit: &str,
    proposal: &super::OriginalNodeProposal,
) -> Result<(), String> {
    check_single_stage(
        proposal.base(),
        tree,
        commit,
        Single::OriginalNode(proposal),
    )
}

pub(super) fn check_pip_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &LegacyProposal,
) -> Result<(), String> {
    check_single_stage(base, tree, commit, Single::PipLegacy(proposal))
}

pub(super) fn check_pip_hash_set_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &HashSetProposal,
) -> Result<(), String> {
    check_single_stage(base, tree, commit, Single::PipHashSet(proposal))
}

/// Explicit provider mirror recovery reuses the exact changed pair
/// checker after the full same sealed original mirror roster is bound.
pub(super) fn check_terraform_mirror_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &MirrorProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

/// The shared pnpm proposal contains exactly all selected member
/// manifests plus the root lock. Unchanged original marker/member
/// blobs were bound to the immutable base by the caller; the complete
/// raw diff may not alter any of those unselected paths.
pub(super) fn check_pnpm_workspace_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &PnpmWorkspaceProposal,
) -> Result<usize, String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(2..=66).contains(&changes.len())
        || !changes.contains_key("pnpm-lock.yaml")
        || changes.keys().any(|path| {
            !matches!(path.as_str(), "pnpm-lock.yaml" | "package.json")
                && !path.ends_with("/package.json")
        })
    {
        return Err(BAD.into());
    }
    let mut expected = BTreeSet::new();
    for (path, candidate) in changes {
        if originals.get(path).is_none_or(|source| source == candidate) {
            return Err(BAD.into());
        }
        expected.insert(path.as_str());
    }
    if !exact_paths(&super::staged_diff(index, base, commit)?, &expected) {
        return Err(BAD.into());
    }
    let paths = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &paths, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(expected.len())
}

/// The original Pi typed graph receipt changes only the pinned manifest
/// and shared lock; the exact source tree proves all other paths unchanged.
pub(super) fn check_original_pin_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &ReviewedOriginalPins,
) -> Result<(), String> {
    if proposal.is_mixed() {
        return Err(BAD.into());
    }
    let count = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (count == 2).then_some(()).ok_or_else(|| BAD.into())
}

/// Separately sealed original mixed component: exact root manifest/lock and
/// observed workflow literal changes. The standard pair helper is unchanged.
pub(super) fn check_original_mixed_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &ReviewedOriginalPins,
) -> Result<(), String> {
    if !proposal.is_mixed() || proposal.base() != base {
        return Err(BAD.into());
    }
    let originals = proposal.originals();
    let changes = proposal.changes();
    let paths = BTreeSet::from([".github/workflows/build.yml", "package.json", "yarn.lock"]);
    if originals
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        != paths
        || changes.keys().map(String::as_str).collect::<BTreeSet<_>>() != paths
        || changes
            .iter()
            .any(|(path, new)| originals.get(path) == Some(new))
        || !exact_paths(&super::staged_diff(index, base, commit)?, &paths)
    {
        return Err(BAD.into());
    }
    let selected = changes.keys().cloned().collect::<Vec<_>>();
    if &super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)? != changes {
        return Err(BAD.into());
    }
    Ok(())
}

/// Read-only actual live three-file candidate. The exact source-local base
/// and entire source tree are rebound independently before any state check.
pub(super) fn check_original_mixed_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &ReviewedOriginalPins,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) || !proposal.is_mixed() || proposal.base() != base {
        return Err(BAD.into());
    }
    super::check_original_mixed_pin_tree(base, proposal.source_tree(), proposal.originals())?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_original_mixed_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// Independently rebind the complete original literal pnpm workspace
/// and live exact approved candidate without changing refs or staging.
pub(super) fn check_pnpm_workspace_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &PnpmWorkspaceProposal,
) -> Result<usize, String> {
    if !valid_identity(base, tree, commit) || proposal.patch().revision() != base {
        return Err(BAD.into());
    }
    super::pnpm_workspace::check(base, proposal.originals())?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    let changed = check_pnpm_workspace_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)?;
    Ok(changed)
}

/// Recover exactly the two verified catalog and verification XML blobs
/// after the complete same sealed original Gradle receipt is checked.
pub(super) fn check_gradle_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &GradleProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

/// Dedupe is a reviewed two-input pair with exactly one modified path.
/// Both candidate blobs are read, so an unrelated manifest edit cannot
/// be laundered as a lock-only typed recovery.
pub(super) fn check_yarn_dedupe_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &DedupeProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 1).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_npm_lock_only_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &LockOnlyProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 1).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_helm_https_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &HelmHttpsProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_uv_https_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &UvHttpsProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_bun_mirror_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &BunMirrorProposal,
) -> Result<(), String> {
    checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )
    .map(|_| ())
}

pub(super) fn check_cargo_transitive_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::Proposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_cargo_topology_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::TopologyProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_cargo_grouped_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::Proposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_cargo_overlap_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::OverlapProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_cargo_split_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &crate::lockfile::cargo::graph::transitive_pair::grouped::SplitProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

pub(super) fn check_cargo_lock_only_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &CargoLockOnlyProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 1).then_some(()).ok_or_else(|| BAD.into())
}

/// Compare an exact live immutable pair against a sealed receipt. The
/// read-only result is not an authorization token or a ref/state lease.
/// A future actual publishing operation needs to redo every check within
/// its own separately authenticated authority.
pub(super) fn check(base: &str, tree: &str, commit: &str, pair: Pair<'_>) -> Result<usize, String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    let (originals, changes) = pair.checked_inputs(base)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    let changed = checked_pair_bytes(&index, base, commit, originals, changes)?;
    exact_live(&index, base, commit, &branch, &recovery)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_changed_pair_refuses_extra_paths_and_keeps_unchanged_sum_binding() {
        let originals = Files::from([
            ("go.mod".into(), "old manifest".into()),
            ("go.sum".into(), "old sum".into()),
            ("other".into(), "unchanged".into()),
        ]);
        let manifest_only = Files::from([
            ("go.mod".into(), "new manifest".into()),
            ("go.sum".into(), "old sum".into()),
        ]);
        let both = Files::from([
            ("go.mod".into(), "new manifest".into()),
            ("go.sum".into(), "new sum".into()),
        ]);
        let one = expected_paths(&originals, &manifest_only).unwrap();
        let two = expected_paths(&originals, &both).unwrap();
        let good = b":100644 100644 old new M\0go.mod\0";
        let complete = b":100644 100644 old new M\0go.mod\0:100755 100755 old new M\0go.sum\0";
        assert!(exact_paths(good, &one));
        assert!(exact_paths(complete, &two));
        assert!(!exact_paths(good, &two));
        assert!(!exact_paths(complete, &one));
        for raw in [
            &b":100644 100755 old new M\0go.mod\0"[..],
            &b":100644 100644 old new A\0go.mod\0"[..],
            &b":100644 100644 old new M\0go.mod\0:100644 100644 old new M\0other\0"[..],
            &b":100644 100644 old new M\0go.mod\0:100644 100644 old new M\0go.mod\0"[..],
            &b":100644 100644 old new M\0go.mod"[..],
        ] {
            assert!(!exact_paths(raw, &one));
        }
        let missing = Files::from([
            ("go.mod".into(), "new manifest".into()),
            ("missing".into(), "new".into()),
        ]);
        assert!(expected_paths(&originals, &missing).is_none());
        let unchanged = Files::from([
            ("go.mod".into(), "old manifest".into()),
            ("go.sum".into(), "old sum".into()),
        ]);
        assert!(expected_paths(&originals, &unchanged).is_none());
    }
}
